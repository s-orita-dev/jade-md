//! リンクの書き方（GPUI に依存しない部分）
//! - Ctrl+K のリンクの挿入（Electron 版の format.js の insertLink と同じ）
//! - 文字を選んで URL を貼るとリンクにする（format.js の pasteLink と同じ）
//! - ドロップしたファイルへのリンク（links.js の fileLinkText と同じ）

use std::ops::Range;

/// 文字を選んで URL を貼ったときの、置き換える文字（`[選んだ文字](URL)`）。
/// 貼ったのが URL 1 つだけで、選んだ文字が 1 行の中にあり、選んだ文字が URL でないときだけ。
/// それ以外は None（ふつうの貼り付け）
pub fn paste_url_over(sel: &str, pasted: &str) -> Option<String> {
    let url = pasted.trim();
    let only_url = |s: &str| is_url(s) && !s.contains(['<', '>']);
    if sel.is_empty() || sel.contains('\n') || !only_url(url) || only_url(sel.trim()) {
        return None;
    }
    // 括弧が URL の終わりと読まれないように、符号にする
    let href = url.replace('(', "%28").replace(')', "%29");
    Some(format!("[{sel}]({href})"))
}

/// ファイルのパスを、本文に入れるリンクにする（例: `[見積書.xlsx](<file:///D:/資料/見積書.xlsx>)`）。
/// `< >` で囲むと、パスに空白があっても 1 つのリンクになる
pub fn file_link_text(path: &str) -> String {
    let name = path
        .rsplit(['\\', '/'])
        .next()
        .filter(|n| !n.is_empty())
        .unwrap_or(path);
    let slashed = path.replace('\\', "/");
    let url = if path.starts_with(r"\\") {
        format!("file:{slashed}")
    } else {
        format!("file:///{slashed}")
    };
    let name = name.replace('[', r"\[").replace(']', r"\]");
    format!("[{name}](<{url}>)")
}

/// 選んだ文字から、置き換える文字と、その中で選ぶ範囲を作る。
/// - 選んだのが URL なら `[](URL)` にし、表示名の位置にカーソルを置く
/// - それ以外は `[文字](url)` にし、`url` の部分を選ぶ（続けて URL を打てるように）
pub fn insert_link(sel: &str) -> (String, Range<usize>) {
    if is_url(sel) {
        (format!("[]({sel})"), 1..1)
    } else {
        let start = sel.len() + 3;
        (format!("[{sel}](url)"), start..start + 3)
    }
}

/// `https?://` で始まり、空白を含まない
fn is_url(s: &str) -> bool {
    (s.starts_with("http://") || s.starts_with("https://"))
        && s.len() > s.find("//").unwrap_or(0) + 2
        && !s.chars().any(char::is_whitespace)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 選んだ文字にurlを貼るとリンク() {
        assert_eq!(
            paste_url_over("資料", " https://a.jp/x(1) ").as_deref(),
            Some("[資料](https://a.jp/x%281%29)")
        );
        // 選んでいない・複数行・URL でない・URL を選んでいる ときは、ふつうの貼り付け
        assert_eq!(paste_url_over("", "https://a.jp"), None);
        assert_eq!(paste_url_over("a\nb", "https://a.jp"), None);
        assert_eq!(paste_url_over("資料", "a.jp"), None);
        assert_eq!(paste_url_over("資料", "https://a.jp b"), None);
        assert_eq!(paste_url_over("https://b.jp", "https://a.jp"), None);
    }

    #[test]
    fn ファイルへのリンク() {
        assert_eq!(
            file_link_text(r"D:\資料\見積 書.xlsx"),
            "[見積 書.xlsx](<file:///D:/資料/見積 書.xlsx>)"
        );
        assert_eq!(
            file_link_text(r"\\srv\共有\[案]a.docx"),
            r"[\[案\]a.docx](<file://srv/共有/[案]a.docx>)"
        );
    }

    #[test]
    fn 文字を選んでいればurlの部分を選ぶ() {
        let (text, sel) = insert_link("資料");
        assert_eq!(text, "[資料](url)");
        assert_eq!(&text[sel], "url");
    }

    #[test]
    fn 何も選んでいなければ空のリンク() {
        let (text, sel) = insert_link("");
        assert_eq!(text, "[](url)");
        assert_eq!(&text[sel], "url");
    }

    #[test]
    fn urlを選んでいれば表示名の位置へ() {
        let (text, sel) = insert_link("https://example.com/a");
        assert_eq!(text, "[](https://example.com/a)");
        assert_eq!(sel, 1..1);
        // 空白を含むもの・スキームだけのものは URL と見なさない
        assert_eq!(insert_link("https://a b").0, "[https://a b](url)");
        assert_eq!(insert_link("https://").0, "[https://](url)");
    }
}
