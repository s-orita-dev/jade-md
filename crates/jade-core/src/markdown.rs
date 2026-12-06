//! 本文の中のコード（コードブロック・インラインコード）の位置。
//!
//! タグ・`[[リンク]]` はコードの中では数えないため、コードの部分を空白に置き換えた文字（`mask_code`）を使う。
//!
//! **Electron 版との違い**: Electron 版の `maskCode`（`renderer/tags.js`）は、正規表現の `$` が
//! 複数行モードで「行末」に一致するため、コードブロックの 1 行目しか空白にならず、閉じの ``` の
//! 次の行を誤って空白にする（2026-11-26 に Node で確認）。ここでは行ごとに囲みを追って、
//! 開きから閉じまでを正しく空白にする。開きの判定は Electron 版と同じく、行頭の空白・タブ・`>`
//! （引用）の後に ``` か ~~~ が 3 つ以上続く行とする。閉じは同じ記号で、開き以上の長さ、後ろに空白のみの行。

use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;

static INLINE_CODE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"`[^`\n]*`").expect("固定の正規表現"));

/// コードブロック 1 つ
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeBlock {
    /// 開きの ``` の後ろに書いた言語名（無ければ `None`）。書いたままの文字
    pub lang: Option<String>,
    /// 開きの行の先頭から、閉じの行の末尾まで（閉じが無ければ本文の末尾まで）。バイト位置
    pub range: Range<usize>,
    /// 中身（開き・閉じの行を除く）。バイト位置
    pub content: Range<usize>,
}

/// 行頭の空白・タブ・引用の `>` を除いた後が囲み（``` / ~~~ が 3 つ以上）なら、記号・長さ・残りを返す
fn fence(line: &str) -> Option<(char, usize, &str)> {
    let s = line.trim_start_matches([' ', '\t', '>']);
    // リストの項目の記号（- * + 1. 1)）の後ろの囲みも、項目の中のコードブロック（lezer と同じ）
    let s = list_marker_len(s).map_or(s, |n| s[n..].trim_start_matches([' ', '\t']));
    let ch = s.chars().next().filter(|c| *c == '`' || *c == '~')?;
    let n = s.len() - s.trim_start_matches(ch).len();
    (n >= 3).then(|| (ch, n, &s[n..]))
}

/// 囲みの行（``` / ~~~）なら、記号の後ろの文字（言語名など）。囲みでなければ None
pub fn fence_info(line: &str) -> Option<&str> {
    fence(line).map(|(_, _, rest)| rest)
}

/// 行頭のリストの項目の記号（`- ` `* ` `+ ` `1. ` `1) `。後ろに空白が要る）の長さ（空白 1 つを含む）
fn list_marker_len(s: &str) -> Option<usize> {
    let digits = s.bytes().take_while(u8::is_ascii_digit).count();
    let mark = match s.as_bytes().first()? {
        b'-' | b'*' | b'+' => 1,
        _ if (1..=9).contains(&digits) && matches!(s.as_bytes().get(digits), Some(b'.' | b')')) => {
            digits + 1
        }
        _ => return None,
    };
    s[mark..].starts_with([' ', '\t']).then_some(mark + 1)
}

/// 行頭の引用の段の数（空白・タブ・`>` の並びの中の `>` の数）
fn quote_depth(line: &str) -> usize {
    let prefix = &line[..line.len() - line.trim_start_matches([' ', '\t', '>']).len()];
    prefix.matches('>').count()
}

/// 本文のコードブロックの一覧（本文の順）
pub fn code_blocks(text: &str) -> Vec<CodeBlock> {
    struct Open {
        ch: char,
        len: usize,
        start: usize,
        content_start: usize,
        lang: Option<String>,
        /// 開きの行の引用の段の数
        depth: usize,
    }
    let mut blocks = Vec::new();
    let mut open: Option<Open> = None;
    let mut pos = 0;
    for line in text.split('\n') {
        let line_start = pos;
        let line_end = pos + line.len();
        pos = line_end + 1;
        // 引用の中のブロックは、引用の段が開きの行より浅くなった行の手前で終わる（閉じていないまま。
        // lezer の Markdown と同じく、コードブロックには引用の記号を省いた続きの行が無い）
        if let Some(o) = open.take_if(|o| o.depth > 0 && quote_depth(line) < o.depth) {
            let end = line_start - 1;
            blocks.push(CodeBlock {
                lang: o.lang,
                range: o.start..end,
                content: o.content_start.min(end)..end,
            });
        }
        let Some((ch, len, rest)) = fence(line) else {
            continue;
        };
        match &open {
            None => {
                // ```a``` のように、同じ行に ` を含むものは囲みではない（CommonMark と同じ）
                if ch == '`' && rest.contains('`') {
                    continue;
                }
                open = Some(Open {
                    ch,
                    len,
                    start: line_start,
                    content_start: (line_end + 1).min(text.len()),
                    lang: rest.split_whitespace().next().map(str::to_owned),
                    depth: quote_depth(line),
                });
            }
            Some(o) if ch == o.ch && len >= o.len && rest.trim().is_empty() => {
                let content_end = if line_start > o.content_start {
                    line_start - 1
                } else {
                    o.content_start
                };
                blocks.push(CodeBlock {
                    lang: o.lang.clone(),
                    range: o.start..line_end,
                    content: o.content_start..content_end,
                });
                open = None;
            }
            Some(_) => {}
        }
    }
    // 閉じていないコードブロックは、本文の末尾までとする
    if let Some(o) = open {
        blocks.push(CodeBlock {
            lang: o.lang,
            range: o.start..text.len(),
            content: o.content_start..text.len(),
        });
    }
    blocks
}

/// コードの部分を空白に置き換えた文字。位置（バイト）は元の文字と同じ。改行は残す
pub fn mask_code(text: &str) -> String {
    let mut buf = text.as_bytes().to_vec();
    for block in code_blocks(text) {
        for b in &mut buf[block.range] {
            if *b != b'\n' {
                *b = b' ';
            }
        }
    }
    // インラインコードは、コードブロックを空白にした後の文字で探す（Electron 版と同じ順）
    let masked = String::from_utf8(buf).expect("文字単位で空白にしているので UTF-8 のまま");
    let mut buf = masked.clone().into_bytes();
    for m in INLINE_CODE.find_iter(&masked) {
        buf[m.range()].fill(b' ');
    }
    String::from_utf8(buf).expect("文字単位で空白にしているので UTF-8 のまま")
}

#[cfg(test)]
mod tests {
    use super::*;

    // レビュー 3 の疑い 4: lezer（Electron 版）は、リストの記号の後ろの ``` を、項目の中のコードブロックと読む
    #[test]
    fn リストの記号の後ろの囲みもコードブロック() {
        let text = "- ```\n  x\n  ```\n後";
        let blocks = code_blocks(text);
        assert_eq!(blocks.len(), 1);
        assert_eq!(&text[blocks[0].content.clone()], "  x");
    }

    #[test]
    fn masks_whole_block_and_keeps_following_lines() {
        // Electron 版では line2 が残り、after が消えていた
        let s = "#a\n```js\nline1 #b\nline2 #c\n```\nafter #d\n";
        let m = mask_code(s);
        assert_eq!(m.len(), s.len());
        assert!(!m.contains("#b") && !m.contains("#c"));
        assert!(m.contains("#a") && m.contains("after #d"));
    }

    #[test]
    fn block_ranges_and_lang() {
        let s = "x\n```Rust title\nfn main() {}\n```\ny";
        let b = code_blocks(s);
        assert_eq!(b.len(), 1);
        assert_eq!(b[0].lang.as_deref(), Some("Rust"));
        assert_eq!(&s[b[0].content.clone()], "fn main() {}");
        assert_eq!(&s[b[0].range.clone()], "```Rust title\nfn main() {}\n```");
    }

    #[test]
    fn tilde_block_and_longer_closing() {
        let s = "~~~\na\n~~~~\nb";
        let b = code_blocks(s);
        assert_eq!(b.len(), 1);
        assert_eq!(&s[b[0].content.clone()], "a");
    }

    #[test]
    fn different_fence_does_not_close() {
        let s = "````\n```\ninner\n```\n````\nout";
        let b = code_blocks(s);
        assert_eq!(b.len(), 1);
        assert_eq!(&s[b[0].content.clone()], "```\ninner\n```");
    }

    #[test]
    fn unclosed_block_runs_to_end() {
        let s = "a\n```\ncode #x";
        let b = code_blocks(s);
        assert_eq!(b[0].range.end, s.len());
        assert!(!mask_code(s).contains("#x"));
    }

    #[test]
    fn empty_block() {
        let s = "```\n```\nz";
        let b = code_blocks(s);
        assert_eq!(b.len(), 1);
        assert!(b[0].content.is_empty());
    }

    #[test]
    fn quoted_block() {
        let s = "> ```\n> #x\n> ```\n#y";
        let m = mask_code(s);
        assert!(!m.contains("#x") && m.contains("#y"));
    }

    /// 引用の中で閉じていないコードブロックは、引用といっしょに終わる（lezer の Markdown と同じ。
    /// コードブロックには、引用の記号を省いた続きの行が無い）
    #[test]
    fn unclosed_quoted_block_ends_with_the_quote() {
        let s = "> ```\n> code\n\n後の段落 #y\n\n# 見出し";
        let b = code_blocks(s);
        assert_eq!(b.len(), 1);
        assert_eq!(&s[b[0].range.clone()], "> ```\n> code");
        assert_eq!(&s[b[0].content.clone()], "> code");
        assert!(mask_code(s).contains("#y"));
        // 入れ子の引用の中のブロックは、外の段に戻った所で終わる
        let s = "> > ```\n> > a\n> b";
        assert_eq!(&s[code_blocks(s)[0].range.clone()], "> > ```\n> > a");
        // 引用の段が同じか深いうちは続く
        let s = "> ```\n>\n> > x\n> ```\nz";
        assert_eq!(
            &s[code_blocks(s)[0].range.clone()],
            "> ```\n>\n> > x\n> ```"
        );
    }

    #[test]
    fn inline_code_is_masked_with_same_length() {
        let s = "a `#日本` b";
        let m = mask_code(s);
        assert_eq!(m.len(), s.len());
        assert!(!m.contains('#'));
        assert!(m.starts_with("a ") && m.ends_with(" b"));
    }

    #[test]
    fn backtick_line_with_closing_is_not_a_fence() {
        let s = "```inline``` #t";
        assert!(code_blocks(s).is_empty());
    }
}
