//! 本文のリンクの行き先の種類と、ファイルのパスへの読み替え（GPUI に依存しない部分）。
//! Electron 版の renderer/links.js（openHref・memoHref・PATH_RE）と main/links.js（toPath・RUNNABLE）と同じ規則にする。
//! - http・https・mailto は既定のブラウザ・メールで開く
//! - ほかのメモへのリンク（`[文字](other.md#見出し)`。GitHub・VS Code の書き方）は Jade の中で開く
//! - ファイル（`file:///D:/…`・`D:\…`・`\\サーバー\…`）は既定のアプリで開く。
//!   プログラム（.exe・.bat など）は、共有フォルダのメモに仕込まれたリンクから実行されないよう、開かずにフォルダを開くだけにする

use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;

/// リンクの行き先
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Href {
    /// http・https・mailto
    Web(String),
    /// ほかのメモ（メモのフォルダからの相対パス（`/` 区切り）, 見出し（無ければ空））
    Memo { path: String, heading: String },
    /// ファイル・フォルダ
    File(PathBuf),
    /// 開けないもの
    Unknown,
}

/// 本文に書かれた Windows のパス（`D:\…`・`\\サーバー\…`）。終わりの句読点・閉じ括弧は含めない
static PATH_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?:\b[A-Za-z]:\\|\\\\[\w.$-]+\\)[^\s<>"|*?`]*[^\s<>"|*?`.,、。)）」\]]"#)
        .expect("固定の正規表現")
});

/// 開かない（実行される・設定が変わる）ファイルの拡張子（Electron 版の RUNNABLE と同じ）
const RUNNABLE: &[&str] = &[
    "exe",
    "com",
    "bat",
    "cmd",
    "ps1",
    "psm1",
    "vbs",
    "vbe",
    "js",
    "jse",
    "wsf",
    "wsh",
    "msi",
    "msp",
    "scr",
    "pif",
    "lnk",
    "reg",
    "hta",
    "cpl",
    "jar",
    "appref-ms",
    "url",
    "application",
    "gadget",
    "py",
    "pyw",
    "pyz",
    "pyc",
    "rb",
    "rbw",
    "pl",
    "sh",
    "ws",
    "chm",
    "msc",
    "xll",
    "scf",
    "inf",
    "settingcontent-ms",
    "diagcab",
    "appx",
    "appxbundle",
    "msix",
    "msixbundle",
];

/// `%20` などを戻す（UTF-8 として読めなければ元のまま）
fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && let Some(v) = s
                .get(i + 1..i + 3)
                .and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            out.push(v);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| s.to_owned())
}

/// `[a-z][a-z0-9+.-]*:` で始まる（URL の形・ドライブ名）
fn has_scheme(s: &str) -> bool {
    let Some((head, _)) = s.split_once(':') else {
        return false;
    };
    let mut cs = head.chars();
    cs.next().is_some_and(|c| c.is_ascii_alphabetic())
        && cs.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '.' | '-'))
}

/// ほかのメモへのリンクなら（相対パス, 見出し）。URL・ドライブ名・`/` で始まるもの・`.md` でないものは None
pub fn memo_href(href: &str) -> Option<(String, String)> {
    if href.is_empty() || has_scheme(href) || href.starts_with(['/', '\\']) {
        return None;
    }
    let (path, heading) = href.split_once('#').unwrap_or((href, ""));
    let path = percent_decode(path).replace('\\', "/");
    path.to_ascii_lowercase()
        .ends_with(".md")
        .then(|| (path, percent_decode(heading)))
}

/// `file:` の URL・Windows のパスを、ファイルのパスにする（ファイルの形でなければ None）
pub fn to_path(href: &str) -> Option<PathBuf> {
    let s = href.trim();
    if s.len() >= 5 && s[..5].eq_ignore_ascii_case("file:") {
        let rest = percent_decode(&s[5..]);
        // file:///D:/a → D:/a、file://サーバー/共有 → \\サーバー\共有
        let p = match rest.strip_prefix("///") {
            Some(local) => local.to_owned(),
            None => match rest.strip_prefix("//") {
                Some(unc) if !unc.is_empty() => format!(r"\\{unc}"),
                _ => return None,
            },
        };
        return Some(PathBuf::from(p.replace('/', "\\")));
    }
    let b = s.as_bytes();
    let drive = b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\';
    (drive || s.starts_with(r"\\")).then(|| PathBuf::from(s))
}

/// リンクの行き先の種類
pub fn classify(href: &str) -> Href {
    let lower = href.to_ascii_lowercase();
    if ["http://", "https://", "mailto:"]
        .iter()
        .any(|p| lower.starts_with(p))
    {
        return Href::Web(href.to_owned());
    }
    if let Some((path, heading)) = memo_href(href) {
        return Href::Memo { path, heading };
    }
    to_path(href).map_or(Href::Unknown, Href::File)
}

/// メモのフォルダ（仮想パス）からの相対パスを、仮想パスにする。開いているフォルダ（ルート）の外へ出るなら None
pub fn join_virtual(folder: &str, rel: &str) -> Option<String> {
    let mut parts: Vec<&str> = folder.split('/').filter(|p| !p.is_empty()).collect();
    for p in rel.split('/') {
        match p {
            "" | "." => {}
            ".." if parts.len() > 1 => {
                parts.pop();
            }
            ".." => return None,
            p => parts.push(p),
        }
    }
    Some(parts.join("/"))
}

/// 開かずにフォルダを開くだけにするファイルか（プログラム・スクリプト・ショートカットなど）。
/// Windows は名前の末尾の `.` と空白を落として開くので、落としてから拡張子を見る（`setup.exe.` は setup.exe）。
/// 名前に `:` がある代替データストリーム（`setup.exe::$DATA`）は、中身が読めないので開かない。
/// Electron 版 main/links.js 42 行の path.extname にも同じ穴があるが、こちらは止める
pub fn is_runnable(path: &Path) -> bool {
    let Some(name) = path.file_name().map(|n| n.to_string_lossy()) else {
        return false;
    };
    if name.contains(':') {
        return true;
    }
    Path::new(name.trim_end_matches(['.', ' ']))
        .extension()
        .is_some_and(|e| RUNNABLE.contains(&e.to_string_lossy().to_ascii_lowercase().as_str()))
}

/// 行の中の Windows のパス（行の中の範囲）
pub fn bare_paths(text: &str) -> Vec<Range<usize>> {
    PATH_RE.find_iter(text).map(|m| m.range()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_hrefs() {
        assert_eq!(classify("https://a.jp"), Href::Web("https://a.jp".into()));
        assert_eq!(classify("mailto:a@b.jp"), Href::Web("mailto:a@b.jp".into()));
        assert_eq!(
            classify("../手順%20書.md#準備-1"),
            Href::Memo {
                path: "../手順 書.md".into(),
                heading: "準備-1".into()
            }
        );
        assert_eq!(
            classify("file:///D:/資料/見積%20書.xlsx"),
            Href::File(PathBuf::from(r"D:\資料\見積 書.xlsx"))
        );
        assert_eq!(
            classify("file://srv/共有/a.docx"),
            Href::File(PathBuf::from(r"\\srv\共有\a.docx"))
        );
        assert_eq!(
            classify(r"D:\a\b.txt"),
            Href::File(PathBuf::from(r"D:\a\b.txt"))
        );
        assert_eq!(
            classify(r"\\srv\s\b.txt"),
            Href::File(PathBuf::from(r"\\srv\s\b.txt"))
        );
        // メモでない相対パス・知らない形は開けない
        assert_eq!(classify("a.txt"), Href::Unknown);
        assert_eq!(classify("javascript:alert(1)"), Href::Unknown);
        assert_eq!(classify("/etc/a.md"), Href::Unknown);
        assert_eq!(classify("D:a.md"), Href::Unknown);
    }

    #[test]
    fn joins_inside_root_only() {
        assert_eq!(
            join_virtual("仕事/会議", "../手順.md").as_deref(),
            Some("仕事/手順.md")
        );
        assert_eq!(
            join_virtual("仕事", "./a/b.md").as_deref(),
            Some("仕事/a/b.md")
        );
        // ルート（先頭のフォルダ）の外へは出ない
        assert_eq!(join_virtual("仕事", "../他/a.md"), None);
    }

    #[test]
    fn runnable_files_are_not_opened() {
        assert!(is_runnable(Path::new(r"D:\a\setup.EXE")));
        assert!(is_runnable(Path::new(r"\\srv\s\run.ps1")));
        assert!(!is_runnable(Path::new(r"D:\a\見積.xlsx")));
        assert!(!is_runnable(Path::new(r"D:\a\フォルダ")));
    }

    /// Windows は名前の末尾の `.` と空白を落として開くので、`setup.exe.` も setup.exe として扱う。
    /// 代替データストリーム（名前に `:`）も開かない
    #[test]
    fn trailing_dots_spaces_and_streams_are_not_opened() {
        for href in [
            r"file:///D:/x/setup.exe.",
            r"file:///D:/x/setup.exe%20",
            r"file:///D:/x/setup.exe.%20.",
            r"file:///D:/x/setup.EXE::$DATA",
            r"file:///D:/x/memo.txt:evil",
        ] {
            let p = to_path(href).unwrap();
            assert!(is_runnable(&p), "{href} → {}", p.display());
        }
        assert!(!is_runnable(&to_path(r"file:///D:/x/見積.xlsx.").unwrap()));
    }

    #[test]
    fn finds_bare_paths() {
        // 終わりの句読点は含めない（途中の句読点は含む。Electron 版と同じ）
        let t = r"資料は D:\共有\見積.xlsx。 と \\srv\s\a b（後ろ） を見る";
        let got: Vec<&str> = bare_paths(t).into_iter().map(|r| &t[r]).collect();
        assert_eq!(got, vec![r"D:\共有\見積.xlsx", r"\\srv\s\a"]);
    }
}
