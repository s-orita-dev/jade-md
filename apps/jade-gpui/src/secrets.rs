//! 秘密の値（パスワード・トークンなど）の見つけ出し（Electron 版の renderer/secrets.js と同じ規則）。
//!
//! 「項目: 値」「項目：値」の行（箇条書きも可）で、項目名がパスワード等なら、値を秘密の値とする。
//! 編集欄では、カーソルのない行の値を ●●● で隠す（ライブプレビュー）。
//! 表は、見出し・項目名がパスワード等の列・行のセルを秘密の値とする（`secret_cells`）。
//!
//! 文字列を範囲の添字（`s[a..b]`）で切らない（clippy::string_slice を止める）。ここは行を描くたびに呼ばれ、
//! 字の途中を指して落ちると、起動のたびに落ちる（R221）。バイトで比べるか、`get` で切る
#![deny(clippy::string_slice)]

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
    text.char_indices()
        .filter(|(i, _)| r.contains(i))
        .map(|(i, c)| (i..i + c.len_utf8(), "•"))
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
    let r = value.range();
    let k = mark_len(value.as_str());
    Some(r.start + k..r.end - k)
}

/// 値を囲む強調の記号（`abc`・**abc**）の、片側のバイト数。囲んでいなければ 0。
/// Electron 版の trimMarks（secrets.js 21〜24 行）の /^([`*_]*)([\s\S]*?)\1$/ と同じ: 頭の記号を長い方から縮め、
/// 尻が同じ並びになる最初の長さ k を探し、中身が空でなければ k を外す。
/// バイトで比べる。尻を字（str）で切ると、尻が多バイトの字のとき字の途中を指して落ちる（R221。2.11.0 で起動のたびに落ちた）。
/// 頭の k バイトは ASCII の記号なので、尻の k バイトがそれと同じなら、尻も字の境目で切れる
fn mark_len(v: &str) -> usize {
    let b = v.as_bytes();
    let lead = b.iter().take_while(|c| b"`*_".contains(c)).count();
    (1..=lead)
        .rev()
        .find(|&k| b.len() >= 2 * k && b.ends_with(&b[..k]))
        .filter(|&k| b.len() > 2 * k)
        .unwrap_or(0)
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
    let b = text.as_bytes();
    let lead = b.iter().take_while(|c| b"`*_".contains(c)).count();
    // 末尾は日本語の文字の途中かもしれないので、バイトで比べる（同じなら ASCII の記号なので、字の境目で切れる）
    if lead > 0 && b.len() >= 2 * lead && b.ends_with(&b[..lead]) {
        text.get(lead..text.len() - lead).unwrap_or(text)
    } else {
        text
    }
}
#[cfg(test)]
#[allow(
    clippy::string_slice,
    reason = "テストは返した範囲で切って見る（落ちればテストが落ちる）"
)]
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

    /// 値の頭が強調の記号（ASCII）で、尻が多バイトの字のとき、尻を頭と同じバイト数で切って字の途中を指し、
    /// 起動のたびに落ちた（R221。2.11.0。前回のタブを戻して描くたびに呼ばれる）。
    /// 結果は Electron 版の trimMarks（secrets.js 21〜24 行）と同じ: 前後に同じ記号が無ければ、値の全体を伏せる
    #[test]
    fn 記号で始まり多バイトの字で終わる値で落ちず_値の全体を伏せる() {
        let cases = [
            // 頭が 1 つの記号・尻が全角
            ("パスワード: *あ", "*あ"),
            ("token: _abc（メモ）", "_abc（メモ）"),
            ("pass: `x`（仮）", "`x`（仮）"),
            // 頭が 2 つ・3 つの記号
            ("password: **あ", "**あ"),
            ("token: ***あa", "***あa"),
            ("token: ***a😀", "***a😀"),
            // 尻の記号だけが多バイトの字に挟まる
            ("パスワード: **値*あ", "**値*あ"),
            ("secret: _あ_い", "_あ_い"),
            // 全角のコロン・箇条書き
            ("パスワード：*あ", "*あ"),
            ("- token: _abc（メモ）", "_abc（メモ）"),
            ("・パスワード：`x`（仮）", "`x`（仮）"),
            ("1. pwd: *e\u{301}", "*e\u{301}"),
        ];
        let bad: Vec<String> = cases
            .iter()
            .filter_map(|&(line, want)| {
                match std::panic::catch_unwind(|| value(line).map(str::to_owned)) {
                    Err(_) => Some(format!("{line}: 落ちた")),
                    Ok(got) if got.as_deref() != Some(want) => Some(format!("{line}: {got:?}")),
                    Ok(_) => None,
                }
            })
            .collect();
        assert!(bad.is_empty(), "{bad:#?}");
    }

    /// 前後の記号の数が違うときは、Electron 版の正規表現（/^([`*_]*)([\s\S]*?)\1$/）が頭の記号を短くして
    /// 尻と合う所を探すのと同じに、合う長さだけ外す（secrets.js 22 行）
    #[test]
    fn 前後の記号の数が違えば_合う長さだけ外す() {
        assert_eq!(value("pass: **abc*"), Some("*abc"));
        assert_eq!(value("pass: *_abc_*"), Some("_abc_"));
        assert_eq!(value("pass: **`x`**"), Some("`x`"));
        assert_eq!(value("pass: ***x*"), Some("**x"));
        // 中身が空になるなら外さない（m[2] が空）
        assert_eq!(value("pass: ****"), Some("****"));
        assert_eq!(value("pass: *"), Some("*"));
    }

    /// Electron 版の正規表現 /^([`*_]*)([\s\S]*?)\1$/ を、試す順番のとおりに書き写した物（比べる相手）:
    /// 頭の記号を長い方から 1 つずつ縮め、尻（$ の手前）が頭と同じになる最初の長さ。字（char）の単位で数える。
    /// 返すのは、頭と尻から外す字の数
    fn electron_trim(v: &str) -> usize {
        let chars: Vec<char> = v.chars().collect();
        let lead_max = chars.iter().take_while(|c| "`*_".contains(**c)).count();
        for k in (0..=lead_max).rev() {
            if chars.len() >= 2 * k && chars[chars.len() - k..] == chars[..k] {
                // m[1] と m[2] の両方が空でないときだけ外す
                return if k > 0 && chars.len() > 2 * k { k } else { 0 };
            }
        }
        unreachable!("k = 0 で必ず合う")
    }

    /// 無作為に作った行で、落ちず、返す範囲の両端が字の境目で、伏せる範囲を作るのも落ちず、
    /// 外す記号が Electron 版と同じ（R221。ASCII・強調の記号・全角・4 バイトの絵文字・結合文字を混ぜる）
    #[test]
    fn 無作為の行で落ちず_範囲が字の境目で_electron_版と同じに外す() {
        const BULLETS: &[&str] = &["", "- ", "* ", "1. ", "・", "  - [ ] ", "> "];
        const KEYS: &[&str] = &[
            "パスワード",
            "password",
            "**token**",
            "`api key`",
            "_secret_",
            "PW",
            "暗証番号😀",
            "pass\u{301}",
            "ユーザー",
        ];
        const SEPS: &[&str] = &[": ", "：", " : ", "：　", ":"];
        const PIECES: &[&str] = &[
            "a",
            "Z9",
            "-",
            " ",
            "*",
            "**",
            "_",
            "`",
            "あ",
            "（",
            "）",
            "漢字",
            "😀",
            "👍🏽",
            "e\u{301}",
            "か\u{3099}",
            "／",
            "@",
        ];
        jade_core::seeded::for_each_seed(0, 3000, |r| {
            let mut line = format!("{}{}{}", r.pick(BULLETS), r.pick(KEYS), r.pick(SEPS));
            for _ in 0..1 + r.below(8) {
                line.push_str(r.pick(PIECES));
            }
            let got = std::panic::catch_unwind(|| secret_value(&line))
                .map_err(|_| format!("secret_value が落ちた: {line:?}"))?;
            let Some(range) = got else { return Ok(()) };
            if !line.is_char_boundary(range.start) || !line.is_char_boundary(range.end) {
                return Err(format!("範囲が字の境目でない: {line:?} {range:?}"));
            }
            std::panic::catch_unwind(|| mask_ranges(&line, range.clone()))
                .map_err(|_| format!("mask_ranges が落ちた: {line:?} {range:?}"))?;
            // KV の値の全体（尻の空白を除く）から、Electron 版の外し方で外した範囲と同じ
            let whole = KV.captures(&line).and_then(|c| c.get(4)).map(|m| m.range());
            let Some(whole) = whole else {
                return Err(format!("値の無い行で範囲を返した: {line:?}"));
            };
            let v = &line[whole.clone()];
            let k = electron_trim(v);
            let head_bytes: usize = v.chars().take(k).map(char::len_utf8).sum();
            let tail_bytes: usize = v.chars().rev().take(k).map(char::len_utf8).sum();
            let want = whole.start + head_bytes..whole.end - tail_bytes;
            if range != want {
                return Err(format!(
                    "外し方が Electron 版と違う: {line:?} {range:?} != {want:?}"
                ));
            }
            Ok(())
        });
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
