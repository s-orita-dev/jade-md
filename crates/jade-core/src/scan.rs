//! Vault のルート（サイドバーに開いたフォルダ）をたどり、メモ（`.md`）を読む。
//!
//! Electron 版の `main/vault.js`（`scanRoot`・`readMemo`）と同じ規則にする。
//! - `.` で始まるもの（`.git` など）、`images` フォルダ、「除外するもの」の設定（既定は `node_modules`）は見ない
//! - 拡張子が `.md`（大文字・小文字は問わない）で、5MB 以下のファイルをメモとして読む
//! - シンボリックリンクはたどらない（Node の `Dirent` と同じく、ファイルにもフォルダにも数えない）
//! - 仮想パス = `ルート名/サブフォルダ/ファイル名.md`（区切りは常に `/`）
//!
//! **Electron 版との違い**: 読めなかったフォルダ・ファイルは黙って飛ばさず、`ScanResult::errors` に理由を残す。

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::UNIX_EPOCH;

use rayon::prelude::*;
use regex::{Regex, RegexBuilder};

use crate::frontmatter;
use crate::textfile;
use crate::vault::Memo;

/// メモとして読むファイルの大きさの上限
pub const MAX_SIZE: u64 = 5 * 1024 * 1024;
/// 貼り付け画像のフォルダ（中は読まない）
pub const IMAGE_DIR: &str = "images";
/// 「除外するもの」の既定値
pub const DEFAULT_IGNORE: &str = "node_modules";

/// 読まないフォルダ・ファイルの名前（設定の「除外するもの」。1 行に 1 つ、名前か `*.log` のような形）
#[derive(Debug, Clone)]
pub struct IgnoreMatcher {
    patterns: Vec<Regex>,
}

impl IgnoreMatcher {
    /// 設定の文字から作る。空行と `#` で始まる行は無視する。`*` は任意の文字列、`?` は任意の 1 文字。
    /// 大文字・小文字は区別しない
    pub fn from_text(text: &str) -> Self {
        let patterns = text
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .map(|l| {
                let mut re = String::from("^");
                for ch in l.chars() {
                    match ch {
                        '*' => re.push_str(".*"),
                        '?' => re.push('.'),
                        c => re.push_str(&regex::escape(&c.to_string())),
                    }
                }
                re.push('$');
                RegexBuilder::new(&re)
                    .case_insensitive(true)
                    .build()
                    .expect("記号はすべてエスケープしているので、必ず正規表現になる")
            })
            .collect();
        Self { patterns }
    }

    pub fn is_ignored(&self, name: &str) -> bool {
        self.patterns.iter().any(|re| re.is_match(name))
    }
}

impl Default for IgnoreMatcher {
    fn default() -> Self {
        Self::from_text(DEFAULT_IGNORE)
    }
}

/// 読めなかったフォルダ・ファイル
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanError {
    pub path: PathBuf,
    pub message: String,
}

/// ルートを読んだ結果
#[derive(Debug, Default)]
pub struct ScanResult {
    /// 読んだメモ（仮想パスの順）
    pub memos: Vec<Memo>,
    /// フォルダの仮想パス（ルート自身は含めない。名前順）
    pub dirs: Vec<String>,
    /// 読めなかったフォルダ・ファイル
    pub errors: Vec<ScanError>,
    /// 実際に読んだファイルの数（前回の結果を使い回したものは数えない）
    pub reread: usize,
    /// メモ以外で、ツリーに出すファイル（設定の「ツリーに出す拡張子」のもの。中身は読まない。仮想パスの順）
    pub files: Vec<FileEntry>,
    /// ツリーに出していないファイル（メモでも `files` でもないもの）の拡張子（小文字・. なし）ごとの件数。
    /// 設定の「ツリーに出す拡張子」の候補に使う（Electron 版の vault.js の scanRoot の extCounts）
    pub ext_counts: std::collections::BTreeMap<String, usize>,
}

/// メモ以外のファイル（ツリーに出すだけで、中身は読まない）
#[derive(Debug, Clone, PartialEq)]
pub struct FileEntry {
    /// 仮想パス
    pub file: String,
    /// 入っているフォルダの仮想パス
    pub folder: String,
    /// ファイル名（拡張子を含む）
    pub name: String,
    pub updated_ms: f64,
}

/// 設定の「ツリーに出す拡張子」（`svg png pdf` のように空白・カンマで区切る）を、小文字の拡張子（`.` なし）にする。
/// `*.pdf`・`.pdf` の形も読む。メモの `md` と、記号を含むものは除く（Electron 版の extraExts と同じ）
pub fn parse_exts(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for s in text.split([' ', '\t', '\n', '\r', ',', ';']) {
        let e = s
            .trim_start_matches('*')
            .trim_start_matches('.')
            .to_lowercase();
        let ok = !e.is_empty()
            && e.chars()
                .all(|c| c.is_alphanumeric() || c == '_' || c == '-');
        if ok && e != "md" && !out.contains(&e) {
            out.push(e);
        }
    }
    out
}

/// ファイルの更新日時と大きさ。両方が前回と同じなら、中身は変わっていないとみなす（Electron 版と同じ）
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stamp {
    pub updated_ms: f64,
    pub size: u64,
}

/// 前回読んだメモ（仮想パス → 更新日時・大きさ・メモ）。読み直すときに、変わっていないファイルを読まずに済ませる。
/// メモ以外のファイル（`files`）も持つ。起動の 1 段目と、届かないルートの一覧に、画像などのファイルも出すため
#[derive(Debug, Default, Clone)]
pub struct ScanCache {
    entries: HashMap<String, (Stamp, Memo)>,
    files: Vec<FileEntry>,
}

impl ScanCache {
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty() && self.files.is_empty()
    }

    /// 前回見つけた、メモ以外のファイル（仮想パスの順）
    pub fn files(&self) -> &[FileEntry] {
        &self.files
    }

    /// メモ以外のファイルを持たせる（ファイルから読んだ前回の結果）
    pub fn with_files(mut self, files: Vec<FileEntry>) -> Self {
        self.files = files;
        self
    }

    /// `vpath` の覚えを古いことにし、次の読み直しで必ず読ませる（このアプリが書いたファイル。R86）。
    /// 覚えのメモは消さない（起動の 1 段目は、控えのメモで一覧とタブを出す。消すと、書いた直後に控えを書いて終わったとき、
    /// 次の起動でそのメモのタブが「無くなった」として捨てられる）。大きさを、どのファイルとも合わない値にする
    pub fn mark_stale(&mut self, vpath: &str) {
        if let Some((stamp, _)) = self.entries.get_mut(vpath) {
            stamp.size = u64::MAX;
        }
    }

    /// 中身（仮想パス, 更新日時・大きさ, メモ）。ファイルに保存するときに使う
    pub fn entries(&self) -> impl Iterator<Item = (&str, &Stamp, &Memo)> {
        self.entries.iter().map(|(k, (s, m))| (k.as_str(), s, m))
    }

    /// ファイルから読んだ中身で作る（前回の起動の結果）
    pub fn from_entries(entries: impl IntoIterator<Item = (Stamp, Memo)>) -> Self {
        Self {
            entries: entries
                .into_iter()
                .map(|(s, m)| (m.file.clone(), (s, m)))
                .collect(),
            files: Vec::new(),
        }
    }
}

/// 読む候補のファイル
struct Found {
    vpath: String,
    full: PathBuf,
    stamp: Stamp,
}

/// ルートをたどり、メモを読む。`root_name` は仮想パスの先頭（サイドバーの表示名）
pub fn scan_root(root_dir: &Path, root_name: &str, ignore: &IgnoreMatcher) -> ScanResult {
    scan_root_cached(root_dir, root_name, ignore, &ScanCache::default()).0
}

/// 前回の結果（`cache`）を使ってルートを読み直す。更新日時と大きさが前回と同じファイルは読まない。
/// 戻り値の 2 つ目は、次に読み直すときに渡す結果
pub fn scan_root_cached(
    root_dir: &Path,
    root_name: &str,
    ignore: &IgnoreMatcher,
    cache: &ScanCache,
) -> (ScanResult, ScanCache) {
    scan_root_progress(
        root_dir,
        root_name,
        ignore,
        cache,
        &[],
        &AtomicUsize::new(0),
    )
}

/// `scan_root_cached` の、見つけたメモの数を `progress` に足していく版（読み込み中の件数の表示に使う）。
/// `extra_exts` の拡張子のファイル（メモ以外）も、名前と更新日時だけ集める（`parse_exts` の形）
pub fn scan_root_progress(
    root_dir: &Path,
    root_name: &str,
    ignore: &IgnoreMatcher,
    cache: &ScanCache,
    extra_exts: &[String],
    progress: &AtomicUsize,
) -> (ScanResult, ScanCache) {
    let mut result = ScanResult::default();
    let mut found = Vec::new();
    let ctx = WalkCtx {
        ignore,
        extra_exts,
        progress,
    };
    walk(root_dir, root_name, &ctx, &mut found, &mut result);

    let mut next = ScanCache::default();
    let mut to_read = Vec::new();
    for f in found {
        match cache.entries.get(&f.vpath) {
            Some((stamp, memo)) if *stamp == f.stamp => {
                result.memos.push(memo.clone());
                next.entries.insert(f.vpath, (f.stamp, memo.clone()));
            }
            _ => to_read.push(f),
        }
    }
    result.reread = to_read.len();

    // 読み込みと解析は並列に行う（ファイル数が多い Vault で効く）
    let read: Vec<(Stamp, Result<Memo, ScanError>)> = to_read
        .into_par_iter()
        .map(|f| (f.stamp, read_memo(f)))
        .collect();
    for (stamp, r) in read {
        match r {
            Ok(memo) => {
                next.entries
                    .insert(memo.file.clone(), (stamp, memo.clone()));
                result.memos.push(memo);
            }
            Err(e) => result.errors.push(e),
        }
    }
    result.memos.sort_by(|a, b| a.file.cmp(&b.file));
    result.files.sort_by(|a, b| a.file.cmp(&b.file));
    result.dirs.sort();
    next.files = result.files.clone();
    (result, next)
}

/// たどるときに変わらないもの
struct WalkCtx<'a> {
    ignore: &'a IgnoreMatcher,
    extra_exts: &'a [String],
    progress: &'a AtomicUsize,
}

fn walk(dir: &Path, vdir: &str, ctx: &WalkCtx, found: &mut Vec<Found>, result: &mut ScanResult) {
    let (ignore, progress) = (ctx.ignore, ctx.progress);
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) => {
            result.errors.push(ScanError {
                path: dir.to_owned(),
                message: format!("フォルダを読めませんでした: {e}"),
            });
            return;
        }
    };
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(e) => {
                result.errors.push(ScanError {
                    path: dir.to_owned(),
                    message: format!("フォルダの項目を読めませんでした: {e}"),
                });
                continue;
            }
        };
        let name = entry.file_name();
        // Windows のファイル名は UTF-16 なので、まれに UTF-8 にできない名前がある。仮想パスにできないので飛ばして記録する
        let Some(name) = name.to_str() else {
            result.errors.push(ScanError {
                path: entry.path(),
                message: "名前を文字列にできないため読みませんでした".to_owned(),
            });
            continue;
        };
        if name.starts_with('.') || ignore.is_ignored(name) {
            continue;
        }
        let file_type = match entry.file_type() {
            Ok(t) => t,
            Err(e) => {
                result.errors.push(ScanError {
                    path: entry.path(),
                    message: format!("種類を調べられませんでした: {e}"),
                });
                continue;
            }
        };
        let vpath = format!("{vdir}/{name}");
        if file_type.is_dir() {
            if name == IMAGE_DIR {
                continue;
            }
            result.dirs.push(vpath.clone());
            walk(&entry.path(), &vpath, ctx, found, result);
        } else if file_type.is_file() && is_memo_name(name) {
            match entry.metadata() {
                Ok(meta) if meta.len() <= MAX_SIZE => {
                    progress.fetch_add(1, Ordering::Relaxed);
                    found.push(Found {
                        vpath,
                        full: entry.path(),
                        stamp: Stamp {
                            updated_ms: meta
                                .modified()
                                .ok()
                                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                                .map_or(0.0, |d| d.as_secs_f64() * 1000.0),
                            size: meta.len(),
                        },
                    })
                }
                Ok(_) => {} // 大きすぎるファイルはメモとして読まない（Electron 版と同じ）
                Err(e) => result.errors.push(ScanError {
                    path: entry.path(),
                    message: format!("ファイルの情報を読めませんでした: {e}"),
                }),
            }
        } else if file_type.is_file() && is_extra(name, ctx.extra_exts) {
            // メモ以外でツリーに出すファイルは、名前と更新日時だけ（中身は読まない）
            let updated_ms = entry
                .metadata()
                .ok()
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map_or(0.0, |d| d.as_secs_f64() * 1000.0);
            result.files.push(FileEntry {
                folder: vdir.to_owned(),
                name: name.to_owned(),
                updated_ms,
                file: vpath,
            });
        } else if file_type.is_file()
            && let Some(ext) = countable_ext(name)
        {
            *result.ext_counts.entry(ext).or_default() += 1;
        }
    }
}

/// 候補に数える拡張子（小文字・. なし）。Electron 版の vault.js の EXT_RE（`^\.[\w-]{1,16}$`）と同じく、
/// 英数字・_・- の 1〜16 字だけ（長すぎるもの・記号を含むもの・拡張子の無いものは数えない）
fn countable_ext(name: &str) -> Option<String> {
    let (stem, ext) = name.rsplit_once('.')?;
    let ok = !stem.is_empty()
        && (1..=16).contains(&ext.len())
        && ext
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
    ok.then(|| ext.to_ascii_lowercase())
}

/// ツリーに出す拡張子のファイルか
fn is_extra(name: &str, exts: &[String]) -> bool {
    !exts.is_empty()
        && Path::new(name)
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| exts.iter().any(|x| x.eq_ignore_ascii_case(e)))
}

/// メモとして読む名前か（拡張子が `.md`。大文字・小文字は問わない）
fn is_memo_name(name: &str) -> bool {
    Path::new(name)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("md"))
}

fn read_memo(f: Found) -> Result<Memo, ScanError> {
    let bytes = fs::read(&f.full).map_err(|e| ScanError {
        path: f.full.clone(),
        message: format!("ファイルを読めませんでした: {e}"),
    })?;
    let decoded = textfile::decode(&bytes);
    let (meta, body) = frontmatter::parse(&decoded.text);
    let (folder, file_name) = f
        .vpath
        .rsplit_once('/')
        .expect("仮想パスは必ずルート名/… の形");
    // Node の path.basename(full, path.extname(full)) と同じく、最後の拡張子だけを除く
    let title = Path::new(file_name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(file_name)
        .to_owned();
    Ok(Memo {
        folder: folder.to_owned(),
        title,
        body: body.to_owned(),
        meta,
        updated_ms: f.stamp.updated_ms,
        broken: decoded.broken,
        file: f.vpath,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ignore_patterns() {
        let m = IgnoreMatcher::from_text("node_modules\n# コメント\n\n*.log\nbuild?\n a+b ");
        assert!(m.is_ignored("node_modules"));
        assert!(m.is_ignored("NODE_MODULES"));
        assert!(m.is_ignored("x.LOG"));
        assert!(m.is_ignored("build1"));
        assert!(!m.is_ignored("build12"));
        assert!(m.is_ignored("a+b")); // 記号はそのままの文字として扱う
        assert!(!m.is_ignored("aab"));
        assert!(!m.is_ignored("# コメント"));
    }

    /// 更新日時の目盛りが粗いドライブ（FAT・exFAT は 2 秒）では、同じ目盛りの中で同じ大きさに書き換えると、更新日時も
    /// 大きさも前と同じになり、読み直しはキャッシュの古いメモを使う。このアプリが書いたファイルは mark_stale で必ず読ませる（R86）
    #[test]
    fn stale_mark_rereads_a_file_with_the_same_stamp() {
        let dir = std::env::temp_dir().join(format!("jade-core-forget-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let p = dir.join("a.md");
        fs::write(&p, "本文 #old\n").unwrap();
        let ignore = IgnoreMatcher::default();
        let (_, cache) = scan_root_cached(&dir, "V", &ignore, &ScanCache::default());
        // 同じ大きさに書き換え、更新日時を前と同じに戻す（同じ目盛りに入った、の真似）
        let at = fs::metadata(&p).unwrap().modified().unwrap();
        fs::write(&p, "本文 #new\n").unwrap();
        fs::File::options()
            .write(true)
            .open(&p)
            .unwrap()
            .set_modified(at)
            .unwrap();
        let (stale, mut cache) = scan_root_cached(&dir, "V", &ignore, &cache);
        assert_eq!(
            stale.memos[0].body, "本文 #old\n",
            "キャッシュのメモを使う（前提）"
        );
        cache.mark_stale("V/a.md");
        // 覚えのメモは残す。起動の 1 段目（控えだけの一覧）は、これで一覧とタブを出す。消すと、書いた直後に控えを書いて
        //   終わったとき、次の起動でそのメモのタブが「無くなった」として捨てられる
        assert!(
            cache
                .entries()
                .any(|(f, _, m)| f == "V/a.md" && m.body == "本文 #old\n"),
            "覚えのメモを消した（次の起動の 1 段目に出ない）"
        );
        let (fresh, _) = scan_root_cached(&dir, "V", &ignore, &cache);
        assert_eq!(
            fresh.memos[0].body, "本文 #new\n",
            "古い印のファイルを読み直していない"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn memo_names() {
        assert!(is_memo_name("a.md"));
        assert!(is_memo_name("README.MD"));
        assert!(!is_memo_name("a.markdown"));
        assert!(!is_memo_name("md"));
    }
}
