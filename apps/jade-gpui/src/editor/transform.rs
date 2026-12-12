//! 行・テキストの変換（コマンドパレットの「行を並べ替え」「JSON を整形」など。GPUI に依存しない部分）。
//!
//! Electron 版（renderer/edittools.js）と同じく、選択があれば選択した行全体を、
//! 無ければカーソルのあるコードブロックの中身を変換する。

use crate::i18n::n_;
use std::collections::HashSet;
use std::ops::Range;

use jade_core::collate;
use jade_core::markdown::code_blocks;

/// 変換の種類
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextOp {
    SortAsc,
    SortDesc,
    Dedup,
    JsonPretty,
    JsonCompact,
}

/// 変換する範囲が無いときの知らせ（Electron 版と同じ文）
pub const NO_TARGET: &str = n_("行を選択するか、コードブロックの中にカーソルを置いてください。");

/// 変換する範囲。`sel` は選択の範囲（空ならカーソルの位置だけ）
pub fn target_range(text: &str, sel: Range<usize>) -> Option<Range<usize>> {
    if !sel.is_empty() {
        let from = line_start(text, sel.start);
        // 行頭まで選んだ選択は、その行を含めない（行を選ぶときによくある選び方）
        let last = if line_start(text, sel.end) == sel.end {
            sel.end - 1
        } else {
            sel.end
        };
        return Some(from..line_end(text, last));
    }
    let block = code_blocks(text)
        .into_iter()
        .find(|b| b.range.start <= sel.start && sel.start <= b.range.end)?;
    let mut content = block.content;
    // 中身の後ろの改行（閉じの行との間）は含めない
    if text[content.clone()].ends_with('\n') {
        content.end -= 1;
    }
    (!content.is_empty()).then_some(content)
}

fn line_start(text: &str, at: usize) -> usize {
    text[..at].rfind('\n').map_or(0, |i| i + 1)
}

fn line_end(text: &str, at: usize) -> usize {
    text[at..].find('\n').map_or(text.len(), |i| at + i)
}

/// 文字を変換する。変換できなければ理由を返す
pub fn apply(op: TextOp, text: &str) -> Result<String, String> {
    let lines = || text.split('\n');
    Ok(match op {
        TextOp::SortAsc => {
            let mut v: Vec<&str> = lines().collect();
            v.sort_by(|a, b| collate::compare(a, b));
            v.join("\n")
        }
        TextOp::SortDesc => {
            let mut v: Vec<&str> = lines().collect();
            v.sort_by(|a, b| collate::compare(b, a));
            v.join("\n")
        }
        TextOp::Dedup => {
            let mut seen = HashSet::new();
            lines()
                .filter(|l| seen.insert(*l))
                .collect::<Vec<_>>()
                .join("\n")
        }
        TextOp::JsonPretty => serde_json::to_string_pretty(&parse_json(text)?).expect("値は書ける"),
        TextOp::JsonCompact => serde_json::to_string(&parse_json(text)?).expect("値は書ける"),
    })
}

fn parse_json(text: &str) -> Result<serde_json::Value, String> {
    serde_json::from_str(text)
        .map_err(|e| crate::i18n::tf!("JSON として読めませんでした。\n{e}", e = e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selection_takes_whole_lines() {
        let t = "abc\ndef\nghi";
        // 1 行目の途中から 2 行目の途中まで → 1〜2 行目
        assert_eq!(target_range(t, 1..5), Some(0..7));
        // 2 行目の行頭まで選んだときは、2 行目を含めない
        assert_eq!(target_range(t, 0..4), Some(0..3));
    }

    #[test]
    fn caret_in_code_block_takes_its_content() {
        let t = "x\n```json\n{\"a\":1}\n```\ny";
        let content = t.find('{').unwrap()..t.find('}').unwrap() + 1;
        assert_eq!(target_range(t, 3..3), Some(content.clone())); // 開きの行
        assert_eq!(target_range(t, 12..12), Some(content));
        assert_eq!(target_range(t, 0..0), None); // コードブロックの外
        assert_eq!(target_range("```\n```", 0..0), None); // 中身が空
    }

    #[test]
    fn sorts_and_dedups() {
        assert_eq!(apply(TextOp::SortAsc, "b10\nb2\na").unwrap(), "a\nb2\nb10");
        assert_eq!(apply(TextOp::SortDesc, "a\nc\nb").unwrap(), "c\nb\na");
        assert_eq!(apply(TextOp::Dedup, "a\nb\na\nb\nc").unwrap(), "a\nb\nc");
    }

    #[test]
    fn json_keeps_key_order_and_numbers() {
        let src = r#"{"z": 1, "a": [1.50, 12345678901234567890]}"#;
        assert_eq!(
            apply(TextOp::JsonCompact, src).unwrap(),
            r#"{"z":1,"a":[1.50,12345678901234567890]}"#
        );
        assert_eq!(
            apply(TextOp::JsonPretty, r#"{"a":[1,{}]}"#).unwrap(),
            "{\n  \"a\": [\n    1,\n    {}\n  ]\n}"
        );
        assert!(
            apply(TextOp::JsonPretty, "{")
                .unwrap_err()
                .starts_with("JSON として読めませんでした。")
        );
    }
}
