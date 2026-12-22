//! メモの保存。Electron 版の `main/vault.js`（`saveMemo`・`buildFile`・`verifyWritten`）と同じ扱いにする。
//!
//! - frontmatter は読み込んだときの元の文字のまま書き戻す
//! - 改行コード（CRLF / LF）と BOM は、元のファイルに合わせる（新しいファイルは LF・BOM なし）
//! - 編集を始めた後に他のアプリで更新されていて、中身も違えば、書かずに `Conflict` を返す
//! - UTF-8 として読めないファイルは、文字化けしたまま上書きしないよう、書かない
//! - 中身が同じなら書かない。書いた後に読み戻して、書いたとおりかを確かめる
//! - 一時ファイルに書いてから置き換える（書いている途中で落ちても、元のファイルが壊れない）
//!
//! **未対応**: Electron 版の履歴（`%APPDATA%\Jade\history`）への前の版の保存。

use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use crate::i18n::{n_, tf, tr};
use crate::textfile;

#[derive(Debug, Clone, PartialEq)]
pub enum SaveError {
    /// 他のアプリで更新されている（上書きするかを利用者に確かめる）
    Conflict,
    /// UTF-8 として読めないファイルなので書かない
    Broken,
    Io(String),
}

impl std::fmt::Display for SaveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SaveError::Conflict => f.write_str(tr("ファイルが他のアプリで更新されています")),
            // Electron 版の main/vault.js 495 行の BROKEN（頭の「BROKEN: 」は画面側の目印なので除く）
            SaveError::Broken => f.write_str(tr(
                "このファイルは UTF-8 として読めない部分があります。文字化けを防ぐため保存しません（UTF-8 で保存し直してから編集してください）"
            )),
            // 書けなかった理由はそのまま。画面側が「保存できませんでした。」と改行を前に付ける（editor.js 221 行）
            SaveError::Io(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for SaveError {}

/// 保存の結果
#[derive(Debug, Clone, PartialEq)]
pub struct Saved {
    /// 保存後のファイルの更新日時（ミリ秒）。次の保存の `base_updated_ms` に使う
    pub updated_ms: f64,
    /// 実際に書いたか（中身が同じなら書かない）
    pub wrote: bool,
    /// 前の版を履歴に残せなかった理由（保存そのものは成功している。Electron 版と同じく、保存は止めない）
    pub history_error: Option<String>,
}

/// 新しいメモのファイル名（拡張子なし）を、本文の最初の空でない行から作る（Electron 版と同じく、
/// タイトルを決めずに保存すると 1 行目がタイトルになる）。見出しの `#`、リストの記号、
/// ファイル名に使えない文字（`\ / : * ? " < > |`）を除き、80 文字までにする。空なら「無題」
pub fn file_stem_from_body(body: &str) -> String {
    let line = body
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("");
    let line = line.trim_start_matches('#').trim_start();
    let line = line
        .strip_prefix("- ")
        .or_else(|| line.strip_prefix("* "))
        .unwrap_or(line);
    let cleaned: String = line
        .chars()
        .filter(|c| {
            !matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') && !c.is_control()
        })
        .take(80)
        .collect();
    // Windows は末尾の空白・ピリオドを消してしまうので、先に除く
    let cleaned = cleaned.trim().trim_end_matches('.').trim().to_owned();
    let reserved = [
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "LPT1", "LPT2", "LPT3",
    ];
    if cleaned.is_empty() || cleaned.starts_with('.') {
        tr("無題").to_owned()
    } else if reserved.iter().any(|r| r.eq_ignore_ascii_case(&cleaned)) {
        format!("{cleaned}_")
    } else {
        cleaned
    }
}

/// メモの名前（拡張子なし）として使えないときの理由。使えれば None。
/// 名前を変えるときに使う（新しいメモの名前は `file_stem_from_body` が自動で直す）
pub fn memo_name_error(name: &str) -> Option<&'static str> {
    let reserved = [
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "LPT1", "LPT2", "LPT3",
    ];
    if name.trim().is_empty() {
        Some(tr("名前を入力してください"))
    } else if name.chars().any(|c| {
        matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control()
    }) || name.ends_with('.')
        || name != name.trim()
    {
        // 使えない文字と、末尾の . ・前後の空白（Windows が消してしまう）は、Electron 版の state.js 104 行の
        // NAME_CHARS_MSG と同じ文にする（Electron 版は fileSafeName で変わる名前をこの文で断る）
        Some(tr("\\ / : * ? \" < > | は使えません（末尾の「.」も不可）"))
    } else if name.starts_with('.') {
        // . で始まる名前は読み込みの対象外になる（Electron 版には無い決まり）
        Some(tr("名前の先頭の . は使えません"))
    } else if reserved.iter().any(|r| r.eq_ignore_ascii_case(name)) {
        Some(tr("この名前は Windows で使えません"))
    } else {
        None
    }
}

/// フォルダの中で重ならないメモのファイルの場所（「名前.md」「名前 (2).md」…）。
/// 大文字・小文字だけが違う名前も重なりとみなす（Windows のファイル名と同じ）
pub fn unique_memo_path(dir: &Path, stem: &str) -> PathBuf {
    // フォルダを読む前に、遅いディスクの見せかけ（E2E のときだけ。save-prep-stall.test.mjs）
    crate::slow_io::pause();
    let taken = |name: &str| {
        fs::read_dir(dir).is_ok_and(|entries| {
            entries
                .filter_map(|e| e.ok()?.file_name().into_string().ok())
                .any(|n| n.eq_ignore_ascii_case(name) || n.to_lowercase() == name.to_lowercase())
        })
    };
    let mut name = format!("{stem}.md");
    let mut n = 2;
    while taken(&name) {
        name = format!("{stem} ({n}).md");
        n += 1;
    }
    dir.join(name)
}

/// frontmatter（元の文字）と本文から、ファイルの中身（LF）を作る
pub fn build_file(raw_frontmatter: Option<&str>, body: &str) -> String {
    match raw_frontmatter {
        Some(raw) => format!("---\n{raw}\n---\n{body}"),
        None => body.to_owned(),
    }
}

fn mtime_ms(path: &Path) -> Result<f64, SaveError> {
    let modified = fs::metadata(path)
        .and_then(|m| m.modified())
        .map_err(|e| SaveError::Io(e.to_string()))?;
    Ok(modified
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64() * 1000.0))
}

/// ディスクにある今のメモ（frontmatter の元の文字・本文・更新日時）
#[derive(Debug, PartialEq)]
pub struct OnDisk {
    pub raw: Option<String>,
    pub body: String,
    pub updated_ms: f64,
}

/// ファイルの今の更新日時（ms）。中身を読む前に、使うかどうかを決めるため
pub fn disk_updated_ms(path: &Path) -> Result<f64, SaveError> {
    mtime_ms(path)
}

/// ファイルの今の中身を、読み込み（scan.rs の read_memo）と同じ分け方で読む。
/// 書いた直後は一覧（Vault）の読み直しが終わっていないので、「その後に変えられたか」はこれで見る（元に戻すとき）
pub fn read_on_disk(path: &Path) -> Result<OnDisk, SaveError> {
    let bytes = fs::read(path).map_err(|e| SaveError::Io(e.to_string()))?;
    let decoded = textfile::decode(&bytes);
    if decoded.broken {
        return Err(SaveError::Broken);
    }
    let (meta, body) = crate::frontmatter::parse(&decoded.text);
    Ok(OnDisk {
        raw: meta.raw,
        body: body.to_owned(),
        updated_ms: mtime_ms(path)?,
    })
}

/// メモを保存する。`base_updated_ms` は編集を始めた時点のファイルの更新日時（新しいメモは None）。
/// `force` なら、他のアプリでの更新があっても上書きする
pub fn save_memo(
    path: &Path,
    raw_frontmatter: Option<&str>,
    body: &str,
    base_updated_ms: Option<f64>,
    force: bool,
) -> Result<Saved, SaveError> {
    save_memo_with_history(path, raw_frontmatter, body, base_updated_ms, force, None)
}

/// `save_memo` と同じで、書き換える前の中身を `history_root`（Electron 版と同じ履歴の置き場所）に残す
pub fn save_memo_with_history(
    path: &Path,
    raw_frontmatter: Option<&str>,
    body: &str,
    base_updated_ms: Option<f64>,
    force: bool,
    history_root: Option<&Path>,
) -> Result<Saved, SaveError> {
    save_memo_keeping(
        path,
        raw_frontmatter,
        body,
        base_updated_ms,
        force,
        true,
        |before| history_root.and_then(|root| crate::history::snapshot(root, path, before).err()),
    )
}

/// `save_memo` と同じで、書き換える前の中身を、ファイルを書く前に `keep_before` に渡す（前の版を残す仕方は、呼ぶ側が決める。
/// jade-gpui は、画面のスレッドの外で履歴に残す。history_move.rs）。`keep_before` が返した理由は `Saved::history_error` に入る
pub fn save_memo_keeping(
    path: &Path,
    raw_frontmatter: Option<&str>,
    body: &str,
    base_updated_ms: Option<f64>,
    force: bool,
    create: bool,
    keep_before: impl FnOnce(&str) -> Option<String>,
) -> Result<Saved, SaveError> {
    let text = build_file(raw_frontmatter, body);
    let current = match fs::read(path) {
        Ok(bytes) => Some(textfile::decode(&bytes)),
        Err(e) if e.kind() == ErrorKind::NotFound => None,
        Err(e) => return Err(SaveError::Io(e.to_string())),
    };
    // 作ってよいのは新しいメモの最初の保存だけ（create）。ほかで無ければ、移動・削除されたので書かない（古い場所に作り直さない）
    if current.is_none() && !create {
        return Err(SaveError::Io(missing_text().to_owned()));
    }
    if current.as_ref().is_some_and(|c| c.broken) {
        return Err(SaveError::Broken);
    }
    // 食い違いを確かめた時のファイルの更新日時（書く直前にもう一度比べる。下の write_atomic_checked）
    let mut seen_ms = None;
    if let (Some(cur), Some(base)) = (&current, base_updated_ms) {
        let now = mtime_ms(path)?;
        seen_ms = Some(now);
        let changed = (now - base).abs() > 1.0;
        // 更新日時が変わっていても、中身が保存しようとしている内容と同じなら食い違いはない
        if changed && !force && cur.text != text {
            return Err(SaveError::Conflict);
        }
    }
    if current.as_ref().is_some_and(|c| c.text == text) {
        return Ok(Saved {
            updated_ms: mtime_ms(path)?,
            wrote: false,
            history_error: None,
        });
    }
    // 書き換える前の中身を、履歴に残す（残せなくても保存は続ける）
    let history_error = current.as_ref().and_then(|cur| keep_before(&cur.text));
    let (bom, crlf) = current.as_ref().map_or((false, false), |c| (c.bom, c.crlf));
    // 入れ替える直前に、確かめた後でほかのアプリが書き換えていないかを、もう一度比べる（遅いディスクでは、一時ファイルを書いて
    //   sync する間が長い。その間の書き換えを踏みつぶさない。R162 の 3）。中身が書こうとしている内容と同じなら食い違いはない
    write_atomic_checked(
        path,
        textfile::encode(&text, bom, crlf).as_bytes(),
        create,
        || {
            let Some(seen) = seen_ms.filter(|_| !force) else {
                return Ok(());
            };
            if (mtime_ms(path)? - seen).abs() <= 1.0 {
                return Ok(());
            }
            let now = fs::read(path)
                .map(|b| textfile::decode(&b).text)
                .unwrap_or_default();
            if now == text {
                Ok(())
            } else {
                Err(SaveError::Conflict)
            }
        },
    )?;

    // 読み戻して、書いたとおりかを確かめる（文字コード・改行の変換の誤りや、同期ツールとのぶつかりに早く気づくため）
    let back =
        fs::read(path).map_err(|e| SaveError::Io(readback_failed_text(path, &e.to_string())))?;
    if textfile::decode(&back).text != text {
        return Err(SaveError::Io(
            tr("保存した内容を読み戻すと食い違いました").to_owned(),
        ));
    }
    Ok(Saved {
        updated_ms: mtime_ms(path)?,
        wrote: true,
        history_error,
    })
}

/// 書こうとしたメモのファイル（かフォルダ）が無いときの文（移動・削除された。作るのは新しいメモの最初の保存だけ）
const MISSING_TEXT: &str = n_("このメモのファイルが見つかりません（移動・削除されました）");

/// 今の言語の `MISSING_TEXT`（表は jade-core の物なので、jade-gpui の tr では引けない。呼ぶ側はこの関数を使う）
pub fn missing_text() -> &'static str {
    tr(MISSING_TEXT)
}

/// 保存した後に読み戻せなかったときの文（main/vault.js 541 行）
fn readback_failed_text(path: &Path, e: &str) -> String {
    tf!(
        "保存した内容を読み戻せませんでした: {path}: {e}",
        path = path.display(),
        e = e
    )
}

/// 同じフォルダの一時ファイルに書いて sync してから、置き換える。置き換える直前に `before_replace` で確かめる（誤りなら置き換えない）
fn write_atomic_checked(
    path: &Path,
    bytes: &[u8],
    make_dirs: bool,
    before_replace: impl FnOnce() -> Result<(), SaveError>,
) -> Result<(), SaveError> {
    crate::slow_io::pause();
    let dir = path
        .parent()
        .ok_or_else(|| SaveError::Io(tr("保存先のフォルダがありません").to_owned()))?;
    // フォルダを作るのは、新しいメモの最初の保存だけ（消した・名前を変えたフォルダを作り直さない）
    if make_dirs {
        fs::create_dir_all(dir).map_err(|e| SaveError::Io(e.to_string()))?;
    } else if !dir.is_dir() {
        return Err(SaveError::Io(missing_text().to_owned()));
    }
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("memo");
    let tmp = dir.join(format!(".{name}.{}.tmp", std::process::id()));
    let io = |e: std::io::Error| SaveError::Io(e.to_string());
    let result = (|| {
        let mut f = fs::File::create(&tmp).map_err(io)?;
        f.write_all(bytes).map_err(io)?;
        f.sync_all().map_err(io)?;
        drop(f);
        before_replace()?;
        // Windows の rename は、置き換え先があっても置き換える（MOVEFILE_REPLACE_EXISTING）
        fs::rename(&tmp, path).map_err(io)
    })();
    if let Err(e) = result {
        // 一時ファイルの片付けに失敗しても、元のエラーを返す（片付けの失敗は記録だけ）
        if let Err(rm) = fs::remove_file(&tmp)
            && rm.kind() != ErrorKind::NotFound
        {
            eprintln!("一時ファイルを消せませんでした: {} ({rm})", tmp.display());
        }
        return Err(e);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// 260 文字を超える深いパスのメモでも、保存と履歴が書ける（レビュー 1-data の未確認の疑い 4。一時フォルダの中だけを書く）
    #[test]
    fn saves_and_keeps_history_under_a_long_path() {
        let base = std::env::temp_dir().join(format!("jade-long-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let mut dir = base.join("vault");
        while dir.to_string_lossy().chars().count() < 300 {
            dir = dir.join("とても長いフォルダの名前_abcdefghij");
        }
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("長いパスのメモ.md");
        assert!(file.to_string_lossy().chars().count() > 280);
        let history = base.join("history");
        let first = save_memo_with_history(
            &file,
            None,
            "一つ目
",
            None,
            false,
            Some(&history),
        )
        .unwrap();
        save_memo_with_history(
            &file,
            None,
            "二つ目
",
            Some(first.updated_ms),
            false,
            Some(&history),
        )
        .unwrap();
        assert_eq!(
            fs::read_to_string(&file).unwrap(),
            "二つ目
"
        );
        // 前の版が履歴に残る
        let versions: Vec<_> = walk(&history);
        assert!(
            versions
                .iter()
                .any(|p| fs::read_to_string(p).is_ok_and(|t| t.contains("一つ目")))
        );
        let _ = fs::remove_dir_all(&base);
    }

    fn walk(dir: &Path) -> Vec<PathBuf> {
        let Ok(rd) = fs::read_dir(dir) else {
            return Vec::new();
        };
        rd.flatten()
            .flat_map(|e| {
                let p = e.path();
                if p.is_dir() { walk(&p) } else { vec![p] }
            })
            .collect()
    }

    /// 保存の失敗の理由の文は、Electron 版の main/vault.js 495 行の BROKEN と同じ（頭の「BROKEN: 」は画面側の目印なので除く）。
    /// 書けなかった理由は、そのまま出す（画面側が「保存できませんでした。」と改行を前に付ける。editor.js 221 行）
    #[test]
    fn save_error_text_follows_electron() {
        assert_eq!(
            SaveError::Broken.to_string(),
            "このファイルは UTF-8 として読めない部分があります。文字化けを防ぐため保存しません（UTF-8 で保存し直してから編集してください）"
        );
        assert_eq!(
            SaveError::Io("ディスクがいっぱいです".into()).to_string(),
            "ディスクがいっぱいです"
        );
    }

    #[test]
    fn memo_name_rules() {
        assert_eq!(memo_name_error("作業手順"), None);
        assert_eq!(memo_name_error("a (2)"), None);
        assert!(memo_name_error("").is_some());
        assert!(memo_name_error("  ").is_some());
        assert!(memo_name_error("a/b").is_some());
        assert!(memo_name_error("a:b").is_some());
        assert!(memo_name_error(".hidden").is_some());
        assert!(memo_name_error("end.").is_some());
        assert!(memo_name_error(" a").is_some());
        assert!(memo_name_error("con").is_some());
    }

    #[test]
    fn 使えない文字と末尾の点の文は_electron_版と同じ() {
        // state.js 104 行の NAME_CHARS_MSG（fileSafeName で変わる名前: 使えない文字・末尾の . と空白・前後の空白）
        let msg = Some("\\ / : * ? \" < > | は使えません（末尾の「.」も不可）");
        for name in ["a/b", "a:b", "a|b", "end.", "end. ", " a", "a "] {
            assert_eq!(memo_name_error(name), msg, "{name}");
        }
    }

    #[test]
    fn 読み戻せなかった文は_electron_版と同じ() {
        // main/vault.js 541 行
        assert_eq!(
            readback_failed_text(Path::new(r"C:\V\メモ.md"), "使用中です"),
            r"保存した内容を読み戻せませんでした: C:\V\メモ.md: 使用中です"
        );
    }

    /// テストの一時フォルダー。Drop で消える（OS の一時フォルダーに残さない。tools\temp-leak-check.mjs が、残した物を名指しで落とす）。
    /// 失敗したテストの中身を見たいときは、`tempfile::TempDir::keep` で残す
    struct TestDir(tempfile::TempDir);

    impl std::ops::Deref for TestDir {
        type Target = Path;
        fn deref(&self) -> &Path {
            self.0.path()
        }
    }

    impl AsRef<Path> for TestDir {
        fn as_ref(&self) -> &Path {
            self.0.path()
        }
    }

    fn dir(name: &str) -> TestDir {
        let d = tempfile::Builder::new()
            .prefix(&format!("jade-core-save-{name}-"))
            .tempdir()
            .unwrap();
        TestDir(d)
    }

    #[test]
    fn builds_file_with_raw_frontmatter() {
        assert_eq!(build_file(Some("a: 1"), "b"), "---\na: 1\n---\nb");
        assert_eq!(build_file(None, "b"), "b");
    }

    #[test]
    fn new_file_is_lf_without_bom() {
        let d = dir("new");
        let p = d.join("sub").join("n.md");
        let s = save_memo(&p, None, "a\nb", None, false).unwrap();
        assert!(s.wrote);
        assert_eq!(fs::read(&p).unwrap(), b"a\nb");
        // 一時ファイルが残っていない
        assert_eq!(fs::read_dir(d.join("sub")).unwrap().count(), 1);
    }

    #[test]
    fn keeps_crlf_and_bom() {
        let d = dir("style");
        let p = d.join("m.md");
        fs::write(&p, "\u{feff}---\r\nx: 1\r\n---\r\nold\r\n").unwrap();
        let base = mtime_ms(&p).unwrap();
        save_memo(&p, Some("x: 1"), "new\nline\n", Some(base), false).unwrap();
        assert_eq!(
            fs::read_to_string(&p).unwrap(),
            "\u{feff}---\r\nx: 1\r\n---\r\nnew\r\nline\r\n"
        );
    }

    #[test]
    fn same_content_is_not_written() {
        let d = dir("same");
        let p = d.join("m.md");
        fs::write(&p, "a").unwrap();
        let base = mtime_ms(&p).unwrap();
        let s = save_memo(&p, None, "a", Some(base), false).unwrap();
        assert!(!s.wrote);
    }

    #[test]
    fn read_on_disk_splits_like_scan() {
        let d = dir("ondisk");
        let p = d.join("m.md");
        // 書いた形（build_file）を読むと、書いた frontmatter と本文がそのまま返る（CRLF でも LF にそろえる）
        save_memo(&p, Some("title: a\nstatus: done"), "本文\n", None, false).unwrap();
        let got = read_on_disk(&p).unwrap();
        assert_eq!(got.raw.as_deref(), Some("title: a\nstatus: done"));
        assert_eq!(got.body, "本文\n");
        assert_eq!(got.updated_ms, mtime_ms(&p).unwrap());
        fs::write(&p, "---\r\nstatus: active\r\n---\r\n本文\r\n").unwrap();
        let got = read_on_disk(&p).unwrap();
        assert_eq!(
            (got.raw.as_deref(), got.body.as_str()),
            (Some("status: active"), "本文\n")
        );
        // frontmatter の無いメモ
        fs::write(&p, "本文だけ\n").unwrap();
        assert_eq!(read_on_disk(&p).unwrap().raw, None);
    }

    #[test]
    fn conflict_when_changed_elsewhere() {
        let d = dir("conflict");
        let p = d.join("m.md");
        fs::write(&p, "a").unwrap();
        let base = mtime_ms(&p).unwrap() - 10_000.0; // 編集を始めた後に更新されたことにする
        assert_eq!(
            save_memo(&p, None, "mine", Some(base), false),
            Err(SaveError::Conflict)
        );
        assert_eq!(fs::read_to_string(&p).unwrap(), "a");
        // 中身が同じなら食い違いではない
        assert!(save_memo(&p, None, "a", Some(base), false).is_ok());
        // 上書きを選べば書く
        assert!(save_memo(&p, None, "mine", Some(base), true).unwrap().wrote);
        assert_eq!(fs::read_to_string(&p).unwrap(), "mine");
    }

    #[test]
    fn stems_from_first_line() {
        assert_eq!(
            file_stem_from_body("\n\n# 議事録 11/26\n本文"),
            "議事録 1126"
        );
        assert_eq!(file_stem_from_body("- a:b*c?.  "), "abc");
        assert_eq!(file_stem_from_body("   \n"), "無題");
        assert_eq!(file_stem_from_body("..."), "無題");
        assert_eq!(file_stem_from_body("con"), "con_");
        assert_eq!(file_stem_from_body(&"あ".repeat(100)).chars().count(), 80);
    }

    #[test]
    fn unique_paths() {
        let d = dir("unique");
        assert_eq!(unique_memo_path(&d, "a"), d.join("a.md"));
        fs::write(d.join("A.md"), "").unwrap();
        assert_eq!(unique_memo_path(&d, "a"), d.join("a (2).md"));
        fs::write(d.join("a (2).md"), "").unwrap();
        assert_eq!(unique_memo_path(&d, "a"), d.join("a (3).md"));
    }

    #[test]
    fn previous_version_goes_to_history() {
        let d = dir("history");
        let p = d.join("m.md");
        let root = d.join("history-root");
        fs::write(&p, "old\r\n").unwrap();
        let base = mtime_ms(&p).unwrap();
        let s = save_memo_with_history(&p, None, "new", Some(base), false, Some(&root)).unwrap();
        assert!(s.wrote && s.history_error.is_none());
        let versions = crate::history::list(&root, &p);
        assert_eq!(versions.len(), 1);
        // 履歴には LF にそろえた、書き換える前の中身を残す（Electron 版と同じ）
        let v = fs::read_to_string(crate::history::dir_of(&root, &p).join(&versions[0])).unwrap();
        assert_eq!(v, "old\n");
        // 新しいファイルには前の版が無いので、履歴は増えない
        let n = d.join("n.md");
        save_memo_with_history(&n, None, "x", None, false, Some(&root)).unwrap();
        assert!(crate::history::list(&root, &n).is_empty());
    }

    #[test]
    fn broken_file_is_not_overwritten() {
        let d = dir("broken");
        let p = d.join("m.md");
        fs::write(&p, [b'a', 0x82, 0xA0]).unwrap();
        assert_eq!(save_memo(&p, None, "x", None, true), Err(SaveError::Broken));
        assert_eq!(fs::read(&p).unwrap(), [b'a', 0x82, 0xA0]);
    }

    // ---- 性質（docs/parity-random.md。Electron 版の soak の「保存したらファイルが同じ」と textfile の往復を、保存の道で見る） ----

    /// frontmatter の元の文字（無いこともある）。`---` で始まる行は入れない（閉じの `---` と見分けられないのは
    /// Electron 版と同じ決まり）
    fn raw_frontmatter(r: &mut crate::seeded::Rng) -> Option<String> {
        if r.one_in(3) {
            return None;
        }
        const LINES: &[&str] = &[
            "title: 議事録",
            "status: active",
            "tags: [a, b]",
            "tags:",
            "  - x",
            "  - \"引用\"",
            "tag: 単独",
            "date: 2026-11-30",
            "url: https://example.com/a:b",
            "空: 値",
            "",
            "# コメント",
            "key_with-dash: v",
        ];
        Some(
            (0..r.below(5))
                .map(|_| *r.pick(LINES))
                .collect::<Vec<_>>()
                .join("\n"),
        )
    }

    /// 本文（LF。\r と先頭の U+FEFF は入れない）
    fn body_text(r: &mut crate::seeded::Rng) -> String {
        const PIECES: &[&str] = &[
            "a",
            "あ",
            "𠮷",
            "\n",
            "\n\n",
            "---",
            "# 見出し",
            "**太**",
            "#タグ",
            "[[メモ]]",
            " ",
            "\u{feff}",
            ":",
        ];
        let b: String = (0..r.below(20)).map(|_| *r.pick(PIECES)).collect();
        b.trim_start_matches('\u{feff}').to_owned()
    }

    #[test]
    fn 保存して読み戻すと_frontmatter_と本文が同じで_ファイルの形も保ち_同じ中身なら書かない() {
        let d = dir("random");
        crate::seeded::for_each_seed(0, 300, |r| {
            let raw = raw_frontmatter(r);
            let body = body_text(r);
            // frontmatter が無いのに本文が `---` の行で始まると、読み戻すと frontmatter になる（Electron 版も同じ）。その形は作らない
            if raw.is_none() && body.starts_with("---\n") {
                return Ok(());
            }
            let p = d.join(format!("m{}.md", r.next_u64()));
            // 前からあるファイル（無いこともある）。その BOM・改行コードを、保存しても保つ
            let old = (!r.one_in(3)).then(|| (r.one_in(2), r.one_in(2)));
            if let Some((bom, crlf)) = old {
                fs::write(&p, textfile::encode("前の\n中身\n", bom, crlf))
                    .map_err(|e| e.to_string())?;
            }
            let s =
                save_memo(&p, raw.as_deref(), &body, None, false).map_err(|e| format!("{e:?}"))?;
            let on = read_on_disk(&p).map_err(|e| format!("{e:?}"))?;
            if (on.raw.as_deref(), on.body.as_str()) != (raw.as_deref(), body.as_str()) {
                return Err(format!(
                    "{raw:?}・{body:?} を保存して読み戻すと {:?}・{:?} になった",
                    on.raw, on.body
                ));
            }
            let bytes = fs::read(&p).map_err(|e| e.to_string())?;
            let shape = textfile::decode(&bytes);
            let (bom, crlf) = old.unwrap_or((false, false));
            let text = build_file(raw.as_deref(), &body);
            // 改行の無い中身は、改行コードを読み取れない（どちらでも同じバイトになる）
            if shape.bom != bom || (text.contains('\n') && shape.crlf != crlf) {
                return Err(format!(
                    "前のファイルの形（bom {bom}・crlf {crlf}）が bom {}・crlf {} になった: {text:?}",
                    shape.bom, shape.crlf
                ));
            }
            if !s.wrote {
                return Err(format!("中身が変わったのに書かなかった: {text:?}"));
            }
            let again = save_memo(&p, raw.as_deref(), &body, Some(s.updated_ms), false)
                .map_err(|e| format!("{e:?}"))?;
            if again.wrote || fs::read(&p).map_err(|e| e.to_string())? != bytes {
                return Err(format!(
                    "同じ中身をもう一度保存したら、ファイルが書き換わった: {text:?}"
                ));
            }
            fs::remove_file(&p).map_err(|e| e.to_string())
        });
    }
    #[test]
    fn 確かめた後で書く前に外で書き換わったら_置き換えずに食い違いにする() {
        // 保存のスレッドで並んで待つ間・一時ファイルを書く間の、ほかのアプリでの書き換えを踏みつぶさない（R162 の 3）
        let d = dir("race");
        let p = d.join("m.md");
        fs::write(&p, "元").unwrap();
        let base = mtime_ms(&p).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        // 前の中身を渡された時（食い違いを確かめた後・書く前）に、外で書き換える
        let r = save_memo_keeping(&p, None, "新", Some(base), false, true, |_| {
            fs::write(&p, "外").unwrap();
            None
        });
        assert!(matches!(r, Err(SaveError::Conflict)), "{r:?}");
        assert_eq!(fs::read_to_string(&p).unwrap(), "外");
        // 一時ファイルは残さない
        assert_eq!(fs::read_dir(&d).unwrap().count(), 1);
        // 上書き（force）なら書く
        let r = save_memo_keeping(&p, None, "新", Some(base), true, true, |_| None);
        assert!(r.is_ok());
        assert_eq!(fs::read_to_string(&p).unwrap(), "新");
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn 作ってよいとき以外は_無いファイルもフォルダも作らない() {
        // 移動・削除された後に書くと、古い場所に作り直していた（保存を裏へ出した後のレビュー。R162 の 3）
        let d = dir("missing");
        let p = d.join("消えた").join("m.md");
        let r = save_memo_keeping(&p, None, "本文", Some(1.0), false, false, |_| None);
        assert!(
            matches!(&r, Err(SaveError::Io(e)) if e == missing_text()),
            "{r:?}"
        );
        assert!(!d.join("消えた").exists(), "消えたフォルダが作り直された");
        // 新しいメモの最初の保存は作る
        assert!(save_memo_keeping(&p, None, "本文", None, false, true, |_| None).is_ok());
        assert_eq!(fs::read_to_string(&p).unwrap(), "本文");
        fs::remove_dir_all(&d).unwrap();
    }
}
