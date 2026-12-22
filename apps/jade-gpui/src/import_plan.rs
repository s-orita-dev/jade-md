//! 取込（Electron 版の importer.js と main/files.js の readImportPaths。GPUI に依存しない部分）。
//! - .md・.txt を読み込み（どちらも .md のメモになる）、手元のメモと突き合わせて、確認の画面で選んでから取り込む
//! - タイトルはファイル名。フォルダごと取り込むと、フォルダの階層をメモのフォルダにする（`.` で始まるもの・images は見ない）
//! - 同じメモは「同じフォルダに同じタイトル」で見分ける（新規・差分あり・同一）。差分ありは、取り込む側が新しく
//!   本文が違えば「上書き」、そうでなければ「取り込まない」を既定にする
//! - 本文の `images/…`・`../images/…` の画像は、取り込み先のメモのフォルダの images にコピーし、参照を `images/名前` にそろえる

use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::UNIX_EPOCH;

use regex::Regex;

use crate::i18n::{n_, tf, tr};

/// 一度に取り込むファイルの数の上限
pub const MAX_FILES: usize = 2000;
/// 1 ファイルの大きさの上限（5MB）
pub const MAX_SIZE: u64 = 5 * 1024 * 1024;

/// 読み込んだファイル 1 件
#[derive(Debug, Clone, PartialEq)]
pub struct ImportFile {
    /// 取り込むフォルダからの階層（`a/b`。直下なら空）
    pub folder: String,
    pub title: String,
    /// frontmatter の元の文字（無ければ None）
    pub raw_frontmatter: Option<String>,
    /// 本文（画像の参照は `images/名前` にそろえたもの）
    pub body: String,
    pub updated_ms: f64,
    /// 本文が参照する画像（コピー元, ファイル名）
    pub images: Vec<(PathBuf, String)>,
}

static IMAGE_REF: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"(!\[[^\]]*\]\()((?:\.\./)*(?:\./)?images/([\p{{L}}\p{{N}}\p{{M}}_.\-]+\.(?i:{})))\)",
        crate::image_store::IMAGE_EXTS.join("|")
    ))
    .expect("固定の正規表現")
});

/// 本文の画像の参照を `images/名前` にそろえ、コピー元（ファイルのフォルダからの場所）を集める
fn import_images(body: &str, file_dir: &Path) -> (String, Vec<(PathBuf, String)>) {
    let mut images = Vec::new();
    let out = IMAGE_REF.replace_all(body, |c: &regex::Captures| {
        let (head, rel, name) = (&c[1], &c[2], &c[3]);
        let src = file_dir.join(rel);
        if src.is_file() && !images.iter().any(|(_, n): &(PathBuf, String)| n == name) {
            images.push((src, name.to_owned()));
        }
        format!("{head}images/{name})")
    });
    (out.into_owned(), images)
}

/// 取り込めるファイルか（.md・.txt）
fn is_import_file(p: &Path) -> bool {
    p.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("md") || e.eq_ignore_ascii_case("txt"))
}

/// 選ばれたファイル・フォルダを読み込む。フォルダは階層をたどり、フォルダ名をメモのフォルダにする。
/// 戻り値: （読んだファイル, 読めなかったファイルの理由）
pub fn read_paths(paths: &[PathBuf]) -> (Vec<ImportFile>, Vec<String>) {
    let mut targets: Vec<(PathBuf, String)> = Vec::new();
    let mut errors = Vec::new();
    fn walk(dir: &Path, folder: &str, out: &mut Vec<(PathBuf, String)>, errors: &mut Vec<String>) {
        let entries = match std::fs::read_dir(dir) {
            Ok(e) => e,
            Err(e) => return errors.push(tf!("{label}（{e}）", label = dir.display(), e = e)),
        };
        let mut entries: Vec<_> = entries.flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            let p = e.path();
            if p.is_dir() {
                // 画像のフォルダはメモではない
                if name != crate::image_store::IMAGE_DIR {
                    let sub = if folder.is_empty() {
                        name
                    } else {
                        format!("{folder}/{name}")
                    };
                    walk(&p, &sub, out, errors);
                }
            } else if is_import_file(&p) && out.len() < MAX_FILES {
                out.push((p, folder.to_owned()));
            }
        }
    }
    for p in paths {
        if p.is_dir() {
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            walk(p, &name, &mut targets, &mut errors);
        } else if is_import_file(p) && targets.len() < MAX_FILES {
            targets.push((p.clone(), String::new()));
        }
    }
    let mut files = Vec::new();
    for (path, folder) in targets {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let meta = match std::fs::metadata(&path) {
            Ok(m) => m,
            Err(e) => {
                errors.push(tf!("{label}（{e}）", label = name, e = e));
                continue;
            }
        };
        if meta.len() > MAX_SIZE {
            errors.push(tf!("{name}（大きすぎます）", name = name));
            continue;
        }
        let bytes = match std::fs::read(&path) {
            Ok(b) => b,
            Err(e) => {
                errors.push(tf!("{label}（{e}）", label = name, e = e));
                continue;
            }
        };
        let decoded = jade_core::textfile::decode(&bytes);
        // UTF-8 でないファイルは、化けた中身で手元のメモを作る・上書きしないよう、取り込まない
        //   （Electron 版は化けたまま取り込む: main/files.js 74 行）
        if decoded.broken {
            errors.push(tf!("{name}（UTF-8 でないため取り込みません）", name = name));
            continue;
        }
        let text = decoded.text;
        let (fm, body) = jade_core::frontmatter::parse(&text);
        let dir = path.parent().unwrap_or(Path::new(""));
        let (body, images) = import_images(body, dir);
        files.push(ImportFile {
            folder,
            title: path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default(),
            raw_frontmatter: fm.raw,
            body,
            updated_ms: meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map_or(0.0, |d| d.as_secs_f64() * 1000.0),
            images,
        });
    }
    (files, errors)
}

/// 突き合わせの結果
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    New,
    Diff,
    Same,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::New => tr("新規"),
            Kind::Diff => tr("差分あり"),
            Kind::Same => tr("同一"),
        }
    }

    /// 選べる取り込み方
    pub fn choices(self) -> &'static [Action] {
        match self {
            Kind::New => &[Action::Add, Action::Skip],
            Kind::Diff => &[Action::Overwrite, Action::Rename, Action::Skip],
            Kind::Same => &[Action::Skip],
        }
    }
}

/// 取り込み方
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Add,
    Overwrite,
    /// 別名で追加
    Rename,
    Skip,
}

impl Action {
    pub fn label(self) -> &'static str {
        match self {
            Action::Add => tr("追加"),
            Action::Overwrite => tr("上書き"),
            Action::Rename => tr("別名で追加"),
            Action::Skip => tr("取り込まない"),
        }
    }
}

/// 手元の同じメモ（突き合わせに使うもの）
#[derive(Debug, Clone, PartialEq)]
pub struct Existing {
    /// 手元のメモの仮想パス（取込の確認の画面を出している間に読み直しがあっても、番号と違ってずれない）
    pub file: String,
    pub body: String,
    pub raw_frontmatter: Option<String>,
    pub updated_ms: f64,
}

/// 取り込みの計画 1 件
#[derive(Debug, Clone, PartialEq)]
pub struct PlanItem {
    pub file: ImportFile,
    /// 取り込み先のフォルダ（仮想パス）
    pub folder: String,
    pub existing: Option<Existing>,
    pub kind: Kind,
    pub action: Action,
    /// 差分ありのときの説明（何が違うか・どちらが新しいか）
    pub note: String,
}

impl PlanItem {
    /// 差分の画面で比べる（手元, 取込側）の文字。新規なら手元は空。
    /// frontmatter（タグ・ステータス）も、ファイルに書く形（`---` で囲んだ行）で含める。「frontmatter が違う」の行で、
    /// 何が違うかを見られるように（Electron 版も、取り込むファイルの frontmatter を本文の行として差分に出す。
    /// main/files.js 74 行・importer.js 100 行）
    pub fn diff_texts(&self) -> (String, String) {
        let old = self.existing.as_ref().map_or(String::new(), |e| {
            jade_core::save::build_file(e.raw_frontmatter.as_deref(), &e.body)
        });
        let new =
            jade_core::save::build_file(self.file.raw_frontmatter.as_deref(), &self.file.body);
        (old, new)
    }
}

/// 取り込むファイルを選ぶ窓の種類の絞り込み（表示名, 拡張子のパターン。Electron 版の main/files.js 92 行）
/// 表示名は n_ の鍵（窓に渡す所で tr を引く）
pub const IMPORT_FILTER: Option<(&str, &str)> =
    Some((n_("メモ（Markdown・テキスト）"), "*.md;*.txt"));

/// 取り込むメモと手元のメモのタイトルが同じか。前後の空白と大文字・小文字は区別しない
/// （Electron 版の state.js 96 行の sameTitle。Windows のファイル名も大文字・小文字を区別しない）
pub fn same_title(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

/// 「上書き」で書く frontmatter。`local` は手元のメモのもの。
///   替えるのは本文だけで、手元のタグ・ステータス・ほかのアプリの項目はいつも残す（Electron 版の importer.js 113 行）。
///   取り込む側の frontmatter は差分の画面で見せるだけで、上書きでは入れ替えない（Electron 版も手元の meta を残す）
pub fn overwrite_frontmatter(local: Option<&str>) -> Option<&str> {
    local
}

/// 取り込むメモを、手元のメモと突き合わせる。`target` は取り込み先のフォルダ（仮想パス）、
/// `find(folder, title)` は手元の同じメモを探す
pub fn plan(
    files: Vec<ImportFile>,
    target: &str,
    find: impl Fn(&str, &str) -> Option<Existing>,
) -> Vec<PlanItem> {
    files
        .into_iter()
        .map(|f| {
            let folder = if f.folder.is_empty() {
                target.to_owned()
            } else {
                format!("{target}/{}", f.folder)
            };
            let existing = find(&folder, &f.title);
            let (kind, action, note) = match &existing {
                None => (Kind::New, Action::Add, String::new()),
                Some(e) if e.body == f.body && e.raw_frontmatter == f.raw_frontmatter => {
                    (Kind::Same, Action::Skip, String::new())
                }
                Some(e) => {
                    // 履歴は持たないので、更新日時が新しい方を推奨にする。本文が同じなら、既定は取り込まない
                    let newer = f.updated_ms > e.updated_ms && f.body != e.body;
                    // 英語は語の順が違うので、組み合わせごとに 1 つの文にする（本文が同じなら、取込側が新しいことは無い）
                    let note = tr(if e.body != f.body {
                        if newer {
                            n_("本文が違う / 取込側が新しい")
                        } else {
                            n_("本文が違う / 手元が新しい")
                        }
                    } else {
                        n_("frontmatterが違う / 手元が新しい")
                    })
                    .to_owned();
                    let action = if newer {
                        Action::Overwrite
                    } else {
                        Action::Skip
                    };
                    (Kind::Diff, action, note)
                }
            };
            PlanItem {
                file: f,
                folder,
                existing,
                kind,
                action,
                note,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 差分の画面に、frontmatter（タグ・ステータス）の違いも出す。前は本文だけを比べたので、「frontmatter が違う」と
    /// 出ても、何が違うかが差分に出なかった（Electron 版は取り込むファイルの frontmatter も本文の行として差分に出す。
    /// main/files.js 74 行・importer.js 100 行）
    #[test]
    fn diff_shows_frontmatter() {
        let file = ImportFile {
            folder: String::new(),
            title: "a".into(),
            body: "本文\n".into(),
            raw_frontmatter: Some("tags: [x]\nstatus: done".into()),
            updated_ms: 2.,
            images: Vec::new(),
        };
        let existing = Existing {
            file: "V/a.md".into(),
            body: "本文\n".into(),
            raw_frontmatter: Some("tags: [x]".into()),
            updated_ms: 1.,
        };
        let item = plan(vec![file.clone()], "V", |_, _| Some(existing.clone())).remove(0);
        assert_eq!(item.kind, Kind::Diff);
        let (old, new) = item.diff_texts();
        assert_eq!(old, "---\ntags: [x]\n---\n本文\n");
        assert_eq!(new, "---\ntags: [x]\nstatus: done\n---\n本文\n");
        // frontmatter の無い側は本文だけ
        let none = plan(
            vec![ImportFile {
                raw_frontmatter: None,
                ..file
            }],
            "V",
            |_, _| None,
        )
        .remove(0);
        assert_eq!(none.diff_texts(), (String::new(), "本文\n".into()));
    }

    /// 取り込むファイルを選ぶ窓は、Electron 版の main/files.js 92 行と同じく .md・.txt に絞る
    #[test]
    fn import_picker_filters_like_electron() {
        assert_eq!(
            IMPORT_FILTER,
            Some(("メモ（Markdown・テキスト）", "*.md;*.txt"))
        );
    }

    /// 書き出した写し（memo.md）を手元の Memo.md に取り込むと、同じメモとして突き合わせる
    /// （Electron 版の state.js の sameTitle は、前後の空白と大文字・小文字を区別しない）
    #[test]
    fn titles_match_ignoring_case_and_outer_spaces() {
        assert!(same_title("Memo", "memo"));
        assert!(same_title(" 手順 ", "手順"));
        assert!(!same_title("手順", "手順書"));
    }

    /// 取り込む側に frontmatter が無いファイルで「上書き」しても、手元のタグ・ステータスは残る
    /// （Electron 版の importer.js 113 行は、手元の meta を残して本文だけを替える）
    #[test]
    fn overwrite_keeps_local_frontmatter_when_incoming_has_none() {
        let dir = std::env::temp_dir().join(format!("jade-gpui-imp-fm-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("手順.md");
        let local = "tags: [infra]\nstatus: active";
        let base = jade_core::save::save_memo_with_history(
            &path,
            Some(local),
            "古い本文\n",
            None,
            false,
            None,
        )
        .unwrap()
        .updated_ms;
        // app/import.rs の「上書き」と同じ引数で書く
        let raw = overwrite_frontmatter(Some(local));
        jade_core::save::save_memo_with_history(
            &path,
            raw,
            "新しい本文\n",
            Some(base),
            false,
            None,
        )
        .unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(
            text,
            "---\ntags: [infra]\nstatus: active\n---\n新しい本文\n"
        );
    }

    /// 取り込む側に別のタグ・ステータスがあっても、「上書き」の後に手元のものが残る（替えるのは本文だけ）。
    /// 上書きでは、取り込む側の frontmatter に入れ替えない（Electron 版の importer.js 113 行）
    #[test]
    fn overwrite_keeps_local_frontmatter_even_when_incoming_has_one() {
        let dir = std::env::temp_dir().join(format!("jade-gpui-imp-fm2-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("手順.md");
        let local = "tags: [infra]\nstatus: active";
        let base = jade_core::save::save_memo_with_history(
            &path,
            Some(local),
            "古い本文\n",
            None,
            false,
            None,
        )
        .unwrap()
        .updated_ms;
        // app/import.rs の「上書き」と同じ引数で書く
        // 取り込む側の frontmatter は "tags: [other]\nstatus: done"
        let raw = overwrite_frontmatter(Some(local));
        jade_core::save::save_memo_with_history(
            &path,
            raw,
            "新しい本文\n",
            Some(base),
            false,
            None,
        )
        .unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(
            text,
            "---\ntags: [infra]\nstatus: active\n---\n新しい本文\n"
        );
    }

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("jade-gpui-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn reads_files_and_folders() {
        let d = temp("import-read");
        std::fs::create_dir_all(d.join("src").join("sub").join("images")).unwrap();
        std::fs::create_dir_all(d.join("src").join(".git")).unwrap();
        std::fs::write(d.join("src").join("sub").join("images").join("a.png"), b"a").unwrap();
        std::fs::write(
            d.join("src").join("sub").join("b.md"),
            "---\ntags: [x]\n---\n![図](images/a.png)\r\n",
        )
        .unwrap();
        std::fs::write(d.join("src").join("c.txt"), "\u{feff}テキスト").unwrap();
        std::fs::write(d.join("src").join("d.pdf"), b"x").unwrap();
        std::fs::write(d.join("src").join(".git").join("e.md"), b"x").unwrap();
        std::fs::write(d.join("one.md"), "一つ").unwrap();
        let (files, errors) = read_paths(&[d.join("src"), d.join("one.md")]);
        assert!(errors.is_empty());
        let names: Vec<(&str, &str)> = files
            .iter()
            .map(|f| (f.folder.as_str(), f.title.as_str()))
            .collect();
        assert_eq!(names, [("src", "c"), ("src/sub", "b"), ("", "one")]);
        assert_eq!(files[0].body, "テキスト");
        let b = &files[1];
        assert_eq!(b.raw_frontmatter.as_deref(), Some("tags: [x]"));
        assert_eq!(b.body, "![図](images/a.png)\n");
        assert_eq!(b.images.len(), 1);
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// UTF-8 でないファイル（Shift_JIS のメモ帳の .txt など）は、化けたまま取り込まず、読めなかったファイルとして知らせる
    #[test]
    fn non_utf8_file_is_not_imported() {
        let d = temp("import-sjis");
        std::fs::create_dir_all(&d).unwrap();
        // 「議事録」の Shift_JIS のバイト
        std::fs::write(d.join("議事録.txt"), [0x8b, 0x63, 0x8e, 0x96, 0x98, 0x5e]).unwrap();
        let (files, errors) = read_paths(&[d.join("議事録.txt")]);
        std::fs::remove_dir_all(&d).unwrap();
        assert!(
            files.is_empty(),
            "化けたまま取り込んだ: {:?}",
            files.first().map(|f| &f.body)
        );
        assert_eq!(errors, ["議事録.txt（UTF-8 でないため取り込みません）"]);
    }

    #[test]
    fn plans_against_existing() {
        let f = |title: &str, body: &str, updated: f64| ImportFile {
            folder: String::new(),
            title: title.into(),
            raw_frontmatter: None,
            body: body.into(),
            updated_ms: updated,
            images: Vec::new(),
        };
        let files = vec![
            f("新", "a", 1.0),
            f("同", "b", 1.0),
            f("違う", "new", 9.0),
            f("古い", "old", 1.0),
        ];
        let items = plan(files, "V", |folder, title| {
            assert_eq!(folder, "V");
            let e = |body: &str| Existing {
                file: "V/x.md".into(),
                body: body.into(),
                raw_frontmatter: None,
                updated_ms: 5.0,
            };
            match title {
                "同" => Some(e("b")),
                "違う" | "古い" => Some(e("手元")),
                _ => None,
            }
        });
        let k: Vec<(Kind, Action)> = items.iter().map(|i| (i.kind, i.action)).collect();
        assert_eq!(
            k,
            [
                (Kind::New, Action::Add),
                (Kind::Same, Action::Skip),
                (Kind::Diff, Action::Overwrite),
                (Kind::Diff, Action::Skip),
            ]
        );
        assert_eq!(items[2].note, "本文が違う / 取込側が新しい");
        assert_eq!(items[3].note, "本文が違う / 手元が新しい");
    }
}
