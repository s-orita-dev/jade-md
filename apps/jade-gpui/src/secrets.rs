//! 秘密の値（パスワード・トークンなど）の見つけ出し（Electron 版の renderer/secrets.js と同じ規則）。
//!
//! 「項目: 値」「項目：値」の行（箇条書きも可）で、項目名がパスワード等なら、値を秘密の値とする。
//! 編集欄では、カーソルのない行の値を ●●● で隠す（ライブプレビュー）。
//! 表は、見出し・項目名がパスワード等の列・行のセルを秘密の値とする（`secret_cells`）。

use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;

static SECRET_KEY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)pass|パスワード|パスフレーズ|暗証|\bpw\b|pwd|token|トークン|secret|シークレット|api[ _-]?key|apiキー|秘密鍵|private[ _-]?key|credential",
    )
    .expect("固定の正規表現")
});

// 「項目：値」の行（行頭の箇条書きの記号も許す）
static KV: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(\s*(?:[-*+]\s+|・\s*|\d+\.\s+)?)([^：:|\n]{1,40}?)(\s*[：:]\s*)(\S.*?)\s*$")
        .expect("固定の正規表現")
});

// 見出しの行（Electron 版の secrets.js 79 行の /^(#{1,6}\s|■)/。行頭から。秘密の値の対象にしない）
static HEADING: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(#{1,6}\s|■)").expect("固定の正規表現"));

/// 強調の記号（`*` `_` `` ` `` `#`）を除いた項目名がパスワード等か
pub fn is_secret_key(key: &str) -> bool {
    let k: String = key.chars().filter(|c| !"*_`#".contains(*c)).collect();
    let k = k.trim();
    !k.is_empty() && k.chars().count() <= 40 && SECRET_KEY.is_match(k)
}

/// 「項目: 値」とみなさない行（URL の「https:」、時刻の「10:00」など）
fn not_field(key: &str, value: &str) -> bool {
    let k: String = key.chars().filter(|c| !"*_`".contains(*c)).collect();
    let k = k.trim();
    matches!(
        k.to_ascii_lowercase().as_str(),
        "http" | "https" | "ftp" | "file"
    ) || (!k.is_empty() && k.bytes().all(|b| b.is_ascii_digit()))
        || value.starts_with("//")
}

/// 伏せた値の見え方（Electron 版の -webkit-text-security: disc。style.css 803・815 行）: 値の 1 文字を「•」1 つにする
pub fn mask(value: &str) -> String {
    "•".repeat(value.chars().count())
}

/// 行の中の伏せる範囲 `r` を、1 文字ずつ「•」に置き換える範囲にする（記号を隠す表示の preview::conceal に渡す）
pub fn mask_ranges(text: &str, r: Range<usize>) -> Vec<(Range<usize>, &'static str)> {
    text[r.clone()]
        .char_indices()
        .map(|(i, c)| (r.start + i..r.start + i + c.len_utf8(), "•"))
        .collect()
}

/// 行の中の秘密の値の範囲。値を囲む強調の記号（`abc`・**abc**）は含めない。
/// 見出しの行（`## …`・`■ …`）は対象にしない（Electron 版の secrets.js 79 行）
pub fn secret_value(line: &str) -> Option<Range<usize>> {
    if HEADING.is_match(line) {
        return None;
    }
    let c = KV.captures(line)?;
    let (key, value) = (c.get(2)?, c.get(4)?);
    if not_field(key.as_str(), value.as_str()) || !is_secret_key(key.as_str()) {
        return None;
    }
    let mut r = value.range();
    // 前後の同じ強調の記号を除く
    let v = &line[r.clone()];
    let lead = v.len() - v.trim_start_matches(['`', '*', '_']).len();
    if lead > 0 && v.len() > 2 * lead && v[v.len() - lead..] == v[..lead] {
        r = r.start + lead..r.end - lead;
    }
    Some(r)
}

/// 強調の記号を除いた文字（項目名・見出しの判定用）
fn plain(s: &str) -> String {
    s.chars()
        .filter(|c| !"*_`".contains(*c))
        .collect::<String>()
        .trim()
        .to_owned()
}

/// 「項目 | 値」の形の表の、項目の列の見出し・値の列の見出し（Electron 版と同じ）
static KEY_HEADER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(項目|項目名|設定項目|キー|key|名前|name)$").expect("固定の正規表現")
});
static VALUE_HEADER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(値|value|内容|設定値|設定|データ)?$").expect("固定の正規表現")
});

/// 表のデータの行の、秘密の値のセル（Electron 版の secretCells と同じ規則）。
/// - 「項目 | 値」の形の表（1 列目の見出しが「項目」など、または 2 列で 2 列目の見出しが「値」など）:
///   1 列目の項目名がパスワード等の行の値の列と、見出しがパスワード等の列
/// - それ以外の表: 見出しがパスワード等の列と、左のセルがパスワード等のセル
pub fn secret_cells(header: &[&str], cells: &[&str]) -> Vec<bool> {
    let h: Vec<String> = header.iter().map(|s| plain(s)).collect();
    let head = |i: usize| h.get(i).map_or("", String::as_str);
    let key_value =
        KEY_HEADER.is_match(head(0)) || (h.len() == 2 && VALUE_HEADER.is_match(head(1)));
    // 値の列（見出しが「値」など、または見出しの無い列）。値らしい見出しが無ければ、1 列目より後ろをすべて値とみなす
    let value_cols: Vec<usize> = (1..cells.len())
        .filter(|&i| VALUE_HEADER.is_match(head(i)))
        .collect();
    let is_value_col = |i: usize| value_cols.is_empty() || value_cols.contains(&i);
    (0..cells.len())
        .map(|i| {
            if cells[i].is_empty() {
                return false;
            }
            if key_value {
                i > 0 && ((is_secret_key(cells[0]) && is_value_col(i)) || is_secret_key(head(i)))
            } else {
                is_secret_key(head(i)) || (i > 0 && is_secret_key(cells[i - 1]))
            }
        })
        .collect()
}

/// 値を囲む強調の記号（`abc`・**abc**）を外した文字（表のセルのコピーボタンでコピーする値）
pub fn plain_value(text: &str) -> &str {
    let lead = text.len() - text.trim_start_matches(['`', '*', '_']).len();
    // 末尾は日本語の文字の途中かもしれないので、get で切る（文字の境目でなければ、囲みの記号ではない）
    if lead > 0 && text.len() >= 2 * lead && text.get(text.len() - lead..) == Some(&text[..lead]) {
        &text[lead..text.len() - lead]
    } else {
        text
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    /// 見出しの行は対象にしない（Electron 版の secrets.js 79 行）。行頭の # の後ろに空白が要る（#タグは見出しでない）
    #[test]
    fn heading_lines_are_not_secrets() {
        assert_eq!(secret_value("## password: abc"), None);
        assert_eq!(secret_value("■ password: abc"), None);
        assert!(secret_value("password: abc").is_some());
        assert!(secret_value("- [ ] password: abc").is_some());
    }

    #[test]
    fn mask_is_one_disc_per_char() {
        assert_eq!(mask("hunter2"), "•••••••");
        assert_eq!(mask("秘密"), "••");
        assert_eq!(mask(""), "");
    }

    fn value(line: &str) -> Option<&str> {
        secret_value(line).map(|r| &line[r])
    }

    #[test]
    fn 記号で始まり日本語で終わるセルで落ちない() {
        assert_eq!(plain_value("`code1`（例）"), "`code1`（例）");
        assert_eq!(plain_value("**太字**"), "太字");
    }

    #[test]
    fn finds_secret_values() {
        assert_eq!(value("パスワード: hunter2"), Some("hunter2"));
        assert_eq!(value("- API Key：abc-123"), Some("abc-123"));
        assert_eq!(value("**token**: `xyz`"), Some("xyz"));
        assert_eq!(value("  1. password : p@ss word "), Some("p@ss word"));
    }

    #[test]
    fn ignores_other_lines() {
        assert_eq!(value("ユーザー: admin"), None);
        assert_eq!(value("https://example.com/password"), None);
        assert_eq!(value("10:00 password 変更"), None);
        assert_eq!(value("パスワードは別途"), None);
    }

    #[test]
    fn secret_table_cells() {
        // 項目 | 値 の表: 項目名がパスワード等の行の値
        assert_eq!(
            secret_cells(&["項目", "値"], &["パスワード", "p@ss"]),
            [false, true]
        );
        assert_eq!(
            secret_cells(&["項目", "値"], &["ユーザー", "admin"]),
            [false, false]
        );
        // 値の列だけ（備考は伏せない）
        assert_eq!(
            secret_cells(&["項目", "値", "備考"], &["token", "abc", "メモ"]),
            [false, true, false]
        );
        // 列ごとに見出しがある表: 見出しがパスワード等の列
        assert_eq!(
            secret_cells(&["ホスト", "ユーザー", "パスワード"], &["srv", "root", "x"]),
            [false, false, true]
        );
        // 空のセルは伏せない
        assert_eq!(
            secret_cells(&["ホスト", "パスワード"], &["srv", ""]),
            [false, false]
        );
        assert_eq!(plain_value("`abc`"), "abc");
        assert_eq!(plain_value("**a**"), "a");
        assert_eq!(plain_value("a*"), "a*");
    }
}
