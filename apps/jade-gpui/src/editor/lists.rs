//! リストの行で Enter を押したときの、次の行の記号（GPUI に依存しない部分）
//!
//! - `- a` → 次の行に `- `（`*` `+` も同じ。字下げもそろえる）
//! - `1. a` → `2. `（`1)` も同じ）
//! - `- [x] a` → `- [ ] `（チェックは外した形で続ける）
//! - 記号だけの行（中身が空）で Enter → 記号を消してリストを終える
//! - `> a` → 次の行に `> `（引用・コールアウト。引用の中のリストは `> - ` と両方を続ける）
//! - 空の `> ` の行が 2 つ続いたら、両方の記号を消して引用を終える
//!
//! Electron 版は CodeMirror の `insertNewlineContinueMarkupCommand`（`renderer/mdsyntax.js:30`）。決まりはそれに合わせる

use std::ops::Range;

use crate::doc::{DocLine, LineKind};

/// 行の字下げとリストの記号（`- ` `1. ` `- [ ] ` など）。リストの行でなければ None。
/// 戻り値: (字下げ, 記号（後ろの空白を含む）, 次の行の記号)
fn parse(line: &str) -> Option<(&str, &str, String)> {
    let indent_len = line.len() - line.trim_start_matches([' ', '\t']).len();
    let (indent, rest) = line.split_at(indent_len);
    let (marker_len, next) =
        if let Some(c) = rest.chars().next().filter(|c| matches!(c, '-' | '*' | '+')) {
            if !rest[1..].starts_with(' ') {
                return None;
            }
            (2, format!("{c} "))
        } else {
            let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
            if digits == 0 || digits > 9 {
                return None;
            }
            let delim = rest[digits..]
                .chars()
                .next()
                .filter(|c| matches!(c, '.' | ')'))?;
            if !rest[digits + 1..].starts_with(' ') {
                return None;
            }
            let n: u64 = rest[..digits].parse().ok()?;
            (digits + 2, format!("{}{delim} ", n + 1))
        };
    // チェックリスト（- [ ] / - [x]）は、外した形で続ける
    let after = &rest[marker_len..];
    let check = ["[ ] ", "[x] ", "[X] "]
        .iter()
        .find(|c| after.starts_with(**c));
    let (marker, next) = match check {
        Some(c) => (&rest[..marker_len + c.len()], format!("{next}[ ] ")),
        None => (&rest[..marker_len], next),
    };
    Some((indent, marker, next))
}

/// 記号を隠して描くリストの行の、記号の代わりに描くもの
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ListMark {
    /// 箇条書き（- * +）
    Bullet,
    /// チェックリスト（付いているか）
    Task(bool),
    /// 番号付き（「1.」「2)」など、書いたままの番号）
    Ordered(String),
}

/// リストの行の記号の種類と、隠す範囲の終わり（行頭の字下げから、記号の後ろの空白まで。行の中のバイト位置）
pub fn mark(line: &str) -> Option<(ListMark, usize)> {
    let (indent, marker, _) = parse(line)?;
    let end = indent.len() + marker.len();
    let kind = if let Some((_, checked)) = checkbox(line) {
        ListMark::Task(checked)
    } else if marker.starts_with(|c: char| c.is_ascii_digit()) {
        ListMark::Ordered(marker.trim_end().to_owned())
    } else {
        ListMark::Bullet
    };
    Some((kind, end))
}

/// チェックリストの行の、チェックの印（`[ ]` / `[x]`）の中の 1 文字の位置（行の中のバイト位置）と、付いているか。
/// チェックリストでなければ None
pub fn checkbox(line: &str) -> Option<(usize, bool)> {
    let (indent, marker, _) = parse(line)?;
    let at = indent.len() + marker.len();
    // parse は記号の後ろの「[ ] 」まで含めて marker にする。印の中の文字は、その 4 文字の 2 文字目
    let tail = &line[indent.len()..at];
    let open = tail.rfind('[')?;
    let ch = tail[open + 1..].chars().next()?;
    match ch {
        ' ' => Some((indent.len() + open + 1, false)),
        'x' | 'X' => Some((indent.len() + open + 1, true)),
        _ => None,
    }
}

/// 行の頭の書式（見出し・リスト）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineFormat {
    /// 見出し（1〜6）。0 は本文に戻す
    Heading(u8),
    Bullet,
    Numbered,
    Check,
}

/// 行の頭の書式を変えた行を返す。同じ書式がすでに付いていれば外す（もう一度押すと外れる）。
/// 字下げは残す。見出しとリストは入れ替わる
pub fn apply_line_format(line: &str, format: LineFormat) -> String {
    let indent_len = line.len() - line.trim_start_matches([' ', '\t']).len();
    let (indent, rest) = line.split_at(indent_len);
    // 今付いている頭の記号を外した中身と、今の書式
    let hashes = rest.len() - rest.trim_start_matches('#').len();
    let (current, content) = if (1..=6).contains(&hashes) && rest[hashes..].starts_with(' ') {
        (
            Some(LineFormat::Heading(hashes as u8)),
            rest[hashes..].trim_start(),
        )
    } else if let Some((_, marker, _)) = parse(rest) {
        let kind = if marker.ends_with("] ") {
            LineFormat::Check
        } else if marker.starts_with(|c: char| c.is_ascii_digit()) {
            LineFormat::Numbered
        } else {
            LineFormat::Bullet
        };
        (Some(kind), &rest[marker.len()..])
    } else {
        (None, rest)
    };
    let prefix = match format {
        _ if current == Some(format) => String::new(),
        LineFormat::Heading(0) => String::new(),
        LineFormat::Heading(n) => format!("{} ", "#".repeat(n as usize)),
        LineFormat::Bullet => "- ".into(),
        LineFormat::Numbered => "1. ".into(),
        LineFormat::Check => "- [ ] ".into(),
    };
    // 見出しは字下げしない（字下げした # は見出しにならない）
    let indent = if matches!(format, LineFormat::Heading(n) if n > 0) && !prefix.is_empty() {
        ""
    } else {
        indent
    };
    format!("{indent}{prefix}{content}")
}

/// 入れ子のリストの案内線（Electron 版 `lists.js` の guideStyle と同じ）。
/// 各行について、線を引く列（祖先の項目の記号がある列）を左から返す。リストの項目でない行は空。
/// 列は行頭からのバイト数で数える（タブも 1 と数える。字下げの空白は隠れないので表示の列にそのまま使える）
pub fn guide_columns(lines: &[DocLine]) -> Vec<Vec<usize>> {
    // 今いる項目の字下げの並び（浅い順）
    let mut stack: Vec<usize> = Vec::new();
    lines
        .iter()
        .map(|line| match line.kind {
            LineKind::ListItem => {
                let indent = line.text.len() - line.text.trim_start_matches([' ', '\t']).len();
                // 同じ深さか浅い項目が来たら、深い祖先は終わり
                while stack.last().is_some_and(|&top| top >= indent) {
                    stack.pop();
                }
                let guides = stack.clone();
                stack.push(indent);
                guides
            }
            // 空行・コードブロックでは、入れ子を続ける（線は引かない）
            LineKind::Blank | LineKind::Code | LineKind::Fence => Vec::new(),
            // 字下げのない段落・見出し・引用などで、リストは終わる（字下げした続きの行は、入れ子を続ける）
            _ => {
                if !line.text.starts_with([' ', '\t']) {
                    stack.clear();
                }
                Vec::new()
            }
        })
        .collect()
}

/// 行頭の引用の記号（`> ` `> > ` など）の終わりと、いちばん内側の `>` の位置（行の中のバイト位置）。
/// 引用でなければ (0, None)。行頭の字下げは記号に含める（CodeMirror は落とすが、字下げした引用が崩れないよう残す）
fn quote_prefix(line: &str) -> (usize, Option<usize>) {
    let (mut end, mut last) = (0, None);
    loop {
        let spaces = line[end..].len() - line[end..].trim_start_matches(' ').len();
        if !line[end + spaces..].starts_with('>') {
            return (end, last);
        }
        last = Some(end + spaces);
        end += spaces + 1;
        if line[end..].starts_with(' ') {
            end += 1;
        }
    }
}

/// Enter でリスト・引用の記号を続ける編集。`text` は本文全体、`caret` はカーソルの位置。
/// 番号付きの項目では、続く項目の番号も振り直す（`renumber` が false なら振り直さない）。
/// 戻り値は（置き換える範囲, 入れる文字, 入れた後のカーソルの、範囲の頭からの位置）。記号の行でなければ None
pub fn on_enter(text: &str, caret: usize, renumber: bool) -> Option<(Range<usize>, String, usize)> {
    let start = text[..caret].rfind('\n').map_or(0, |i| i + 1);
    let end = text[caret..].find('\n').map_or(text.len(), |i| caret + i);
    let before = &text[start..caret];
    // カーソルの後ろに文字があれば、空の項目ではない（記号を消さずに行を割る）
    let rest_blank = text[caret..end].trim().is_empty();
    let (quote_end, inner_gt) = quote_prefix(before);
    if let Some((indent, marker, next)) = parse(&before[quote_end..]) {
        let marker_end = quote_end + indent.len() + marker.len();
        // 番号付きなら、続く項目の番号を、足すときは 1 つ上げ、抜けるときは 1 つ下げる
        let number = marker
            .split(['.', ')'])
            .next()
            .and_then(|d| d.parse::<u64>().ok());
        let fix = |delta: i64| match number.filter(|_| renumber) {
            Some(n) => renumber_after(text, end + 1, &before[..quote_end], indent, n, delta),
            None => Vec::new(),
        };
        if rest_blank && before[marker_end..].trim().is_empty() {
            let quote = &before[..quote_end];
            // 入れ子の空の項目: 1 段浅い親の記号に入れ替える（番号は親の続き。親のリストの後ろも振り直す）
            if let Some((p_indent, p_next, p_number)) =
                parent_item(text, start, quote, indent.len())
            {
                let after = match p_number.filter(|_| renumber) {
                    Some(n) => renumber_after(text, end + 1, quote, &p_indent, n, 1),
                    None => Vec::new(),
                };
                let insert = format!("{p_indent}{p_next}");
                return Some(merge(text, start + quote_end..caret, insert, after));
            }
            // 空の項目: リストの記号を消してリストを終える（引用の中なら、引用の記号は残す）
            return Some(merge(
                text,
                start + quote_end..caret,
                String::new(),
                fix(-1),
            ));
        }
        let prefix = format!("{}{indent}{next}", &before[..quote_end]);
        let (range, insert) = continue_line(text, start, caret, prefix);
        return Some(merge(text, range, insert, fix(1)));
    }
    let (range, insert) = match inner_gt {
        Some(gt) => on_quote_enter(text, start, end, caret, before, gt)?,
        // 記号の無い続きの行: 上の引用・リストの項目の続きなら、その記号（字下げ）を続ける
        None => continue_line(text, start, caret, continuation_prefix(text, start, end)?),
    };
    let n = insert.len();
    Some((range, insert, n))
}

/// 記号の無い行（`start..end`）が、上の引用の段落・リストの項目の続きの行なら、次の行に入れる記号。
/// 引用なら引用の記号、リストの項目なら記号の幅の字下げ（行の字下げが記号の幅より浅ければ None）。
/// CodeMirror が構文木の Blockquote・ListItem から決めるのを、上の行を空行・見出しまで戻って決める
fn continuation_prefix(text: &str, start: usize, end: usize) -> Option<String> {
    let line = &text[start..end];
    if line.trim().is_empty() {
        return None;
    }
    let indent = line.len() - line.trim_start_matches([' ', '\t']).len();
    let mut prev_end = start.checked_sub(1)?;
    loop {
        let prev_start = text[..prev_end].rfind('\n').map_or(0, |i| i + 1);
        let prev = &text[prev_start..prev_end];
        let trimmed = prev.trim_start();
        // 空行・見出し・コードブロックの囲みで、段落は終わる
        if trimmed.is_empty()
            || heading_marker_len(trimmed).is_some()
            || trimmed.starts_with("```")
            || trimmed.starts_with("~~~")
        {
            return None;
        }
        let (quote_end, gt) = quote_prefix(prev);
        if let Some(gt) = gt {
            // 引用の段落の続き（引用の記号だけの行・引用の中のリストは、続きにしない）
            let body = &prev[quote_end..];
            if body.trim().is_empty() || parse(body).is_some() {
                return None;
            }
            let space = if prev[gt + 1..].starts_with(' ') {
                " "
            } else {
                ""
            };
            return Some(format!("{}>{space}", &prev[..gt]));
        }
        if let Some((p_indent, marker, _)) = parse(prev) {
            let width = p_indent.len() + marker.len();
            return (indent >= width).then(|| " ".repeat(width));
        }
        prev_end = prev_start.checked_sub(1)?;
    }
}

/// `start` の行（字下げ `indent` の項目）の、1 段浅い親の項目の（字下げ, 次の項目の記号, 番号）。
/// 上の行を、同じ引用の中で、字下げが浅い行まで戻って探す。親がリストの項目でなければ None
fn parent_item(
    text: &str,
    start: usize,
    quote: &str,
    indent: usize,
) -> Option<(String, String, Option<u64>)> {
    let mut line_end = start.checked_sub(1)?;
    loop {
        let line_start = text[..line_end].rfind('\n').map_or(0, |i| i + 1);
        let rest = text[line_start..line_end].strip_prefix(quote)?;
        let ind = rest.len() - rest.trim_start_matches([' ', '\t']).len();
        if !rest.trim().is_empty() && ind < indent {
            let (p_indent, marker, next) = parse(rest)?;
            let number = marker
                .split(['.', ')'])
                .next()
                .and_then(|d| d.parse::<u64>().ok());
            return Some((p_indent.to_owned(), next, number));
        }
        line_end = line_start.checked_sub(1)?;
    }
}

/// 1 つ目の編集と、その後ろの編集（位置の順）を、1 つの置き換えにまとめる。カーソルは 1 つ目の編集の後ろ
fn merge(
    text: &str,
    range: Range<usize>,
    insert: String,
    after: Vec<(Range<usize>, String)>,
) -> (Range<usize>, String, usize) {
    let caret = insert.len();
    let (mut end, mut out) = (range.end, insert);
    for (r, s) in after {
        out.push_str(&text[end..r.start]);
        out.push_str(&s);
        end = r.end;
    }
    (range.start..end, out, caret)
}

/// `from`（行の頭）から後ろの、同じ引用・同じ字下げの番号付きの項目の番号を、連番が続く間 `delta` ずらす
/// 書き換え（CodeMirror の renumberList）。`prev` は直前の項目の番号。入れ子の行・空の行は飛ばす
fn renumber_after(
    text: &str,
    from: usize,
    quote: &str,
    indent: &str,
    mut prev: u64,
    delta: i64,
) -> Vec<(Range<usize>, String)> {
    let mut out = Vec::new();
    let mut pos = from;
    while pos < text.len() {
        let end = text[pos..].find('\n').map_or(text.len(), |i| pos + i);
        let Some(rest) = text[pos..end].strip_prefix(quote) else {
            break;
        };
        let ind = rest.len() - rest.trim_start_matches([' ', '\t']).len();
        if ind > indent.len() || rest.trim().is_empty() {
            pos = end + 1;
            continue;
        }
        let body = &rest[ind..];
        let digits = body.bytes().take_while(u8::is_ascii_digit).count();
        let numbered = ind == indent.len()
            && digits > 0
            && matches!(body.as_bytes().get(digits), Some(b'.' | b')'));
        let Some(m) = numbered
            .then(|| body[..digits].parse::<u64>().ok())
            .flatten()
            .filter(|&m| m == prev + 1)
        else {
            break;
        };
        let at = pos + quote.len() + ind;
        out.push((at..at + digits, m.saturating_add_signed(delta).to_string()));
        prev = m;
        pos = end + 1;
    }
    out
}

/// 引用の行の Enter（リストでない行）。（置き換える範囲, 入れる文字）
fn on_quote_enter(
    text: &str,
    start: usize,
    end: usize,
    caret: usize,
    before: &str,
    gt: usize,
) -> Option<(Range<usize>, String)> {
    let rest_blank = text[caret..end].trim().is_empty();
    let quote_end = quote_prefix(before).0;
    let line = &text[start..end];
    if rest_blank && before[quote_end..].trim().is_empty() && start > 0 {
        // 空の引用の行が 2 つ続き、記号の位置がそろっていたら、両方の記号を消して引用を終える
        let prev_start = text[..start - 1].rfind('\n').map_or(0, |i| i + 1);
        let prev = text[prev_start..start - 1].trim_end();
        if prev.ends_with('>') && prev.len() - 1 == gt {
            return Some((prev_start + gt..end, format!("\n{}", &line[..gt])));
        }
    }
    // 外側の記号はそのまま、いちばん内側は「>」と、元の行にあれば空白 1 つ
    let space = if line[gt + 1..].starts_with(' ') {
        " "
    } else {
        ""
    };
    let prefix = format!("{}>{space}", &line[..gt]);
    Some(continue_line(text, start, caret, prefix))
}

/// カーソルの前の空白を消して、改行と記号を入れる（CodeMirror と同じく、行末に空白を残さない）
fn continue_line(text: &str, start: usize, caret: usize, prefix: String) -> (Range<usize>, String) {
    let from = start + text[start..caret].trim_end().len();
    (from..caret, format!("\n{prefix}"))
}

/// 見出しの行の記号（`## ` まで）の長さ。記号の後ろに文字が無い（空の見出し）・見出しでなければ None。
/// 記号の直後で Enter を押したとき、見出しの上に空の行を足すのに使う（Electron 版の mdsyntax.js の headingEnter）
pub fn heading_marker_len(line: &str) -> Option<usize> {
    let hashes = line.bytes().take_while(|&b| b == b'#').count();
    if !(1..=6).contains(&hashes) {
        return None;
    }
    let spaces = line[hashes..].bytes().take_while(|&b| b == b' ').count();
    let len = hashes + spaces;
    (spaces > 0 && len < line.len()).then_some(len)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Electron 版の headingEnter: 「## 」の直後の Enter は、見出しを壊さずに上へ空の行を足す
    #[test]
    fn 見出しの記号の長さ() {
        assert_eq!(heading_marker_len("## 見出し"), Some(3));
        assert_eq!(heading_marker_len("#  a"), Some(3));
        // 空の見出し・記号の後ろに空白が無い・7 個以上・見出しでない行
        assert_eq!(heading_marker_len("## "), None);
        assert_eq!(heading_marker_len("##見出し"), None);
        assert_eq!(heading_marker_len("####### a"), None);
        assert_eq!(heading_marker_len("本文"), None);
    }

    #[test]
    fn mark_kinds_and_hidden_end() {
        assert_eq!(mark("- 項目"), Some((ListMark::Bullet, 2)));
        assert_eq!(mark("  + a"), Some((ListMark::Bullet, 4)));
        assert_eq!(mark("- [ ] やる"), Some((ListMark::Task(false), 6)));
        assert_eq!(mark("  * [x] 済み"), Some((ListMark::Task(true), 8)));
        assert_eq!(mark("12. 番号"), Some((ListMark::Ordered("12.".into()), 4)));
        assert_eq!(mark("3) 番号"), Some((ListMark::Ordered("3)".into()), 3)));
        assert_eq!(mark("ふつう"), None);
        assert_eq!(mark("-なし"), None);
    }

    fn guides(body: &str) -> Vec<Vec<usize>> {
        guide_columns(&crate::doc::layout(body))
    }

    #[test]
    fn flat_list_has_no_guides() {
        assert_eq!(guides("- a\n- b\n- c"), vec![Vec::<usize>::new(); 3]);
    }

    #[test]
    fn nested_list_guides_follow_ancestors() {
        assert_eq!(
            guides("- a\n  - b\n    - c\n  - d"),
            vec![vec![], vec![0], vec![0, 2], vec![0]]
        );
    }

    #[test]
    fn numbered_parent_guide() {
        assert_eq!(guides("1. a\n   - b"), vec![vec![], vec![0]]);
    }

    #[test]
    fn paragraph_resets_nesting() {
        // 字下げのない段落でリストは終わる。その後の字下げした項目には祖先が無い
        assert_eq!(
            guides("- a\n  - b\n本文\n  - c"),
            vec![vec![], vec![0], vec![], vec![]]
        );
    }

    #[test]
    fn continuation_and_blank_keep_nesting() {
        assert_eq!(
            guides("- a\n  続き\n\n  - b"),
            vec![vec![], vec![], vec![], vec![0]]
        );
    }

    /// `text` の `caret` で Enter を押した後の本文と、カーソルの位置。記号を続けなければ None
    fn enter(text: &str, caret: usize) -> Option<(String, usize)> {
        let (range, insert, at) = on_enter(text, caret, true)?;
        let mut out = text.to_owned();
        out.replace_range(range.clone(), &insert);
        Some((out, range.start + at))
    }

    /// 本文の末尾で Enter を押した後の本文
    fn after(text: &str) -> Option<String> {
        enter(text, text.len()).map(|(t, _)| t)
    }

    #[test]
    fn 記号の直後の_enter_は空の項目にしない() {
        // CodeMirror と同じく、記号の後ろに文字があれば、上に空の項目を足してリストを続ける
        assert_eq!(enter("- 項目", 2), Some(("-\n- 項目".into(), 4)));
        assert_eq!(enter("1. a", 3), Some(("1.\n2. a".into(), 6)));
        assert_eq!(enter("- [ ] a", 6), Some(("- [ ]\n- [ ] a".into(), 12)));
    }

    // CodeMirror の renumberList: 続く項目の番号が連番の間、振り直す
    #[test]
    fn 番号付きの項目を足すと後ろの番号を繰り上げる() {
        assert_eq!(enter("1. a\n2. b", 4), Some(("1. a\n2. \n3. b".into(), 8)));
        // 連番でなくなった所で止める
        assert_eq!(
            enter("1. a\n2. b\n5. c", 4).map(|r| r.0).as_deref(),
            Some("1. a\n2. \n3. b\n5. c")
        );
        // 入れ子の行は飛ばす
        assert_eq!(
            enter("1. a\n2. b\n   - x\n3. c", 4).map(|r| r.0).as_deref(),
            Some("1. a\n2. \n3. b\n   - x\n4. c")
        );
        // 引用の中
        assert_eq!(
            enter("> 1. a\n> 2. b", 6).map(|r| r.0).as_deref(),
            Some("> 1. a\n> 2. \n> 3. b")
        );
    }

    #[test]
    fn 空の番号付きの項目で抜けると後ろの番号を繰り下げる() {
        assert_eq!(
            enter("1. a\n2. \n3. b", 8),
            Some(("1. a\n\n2. b".into(), 5))
        );
    }

    // CodeMirror: 入れ子の空の項目では、1 段浅い親の記号に入れ替える（番号は親の続き）
    #[test]
    fn 入れ子の空の項目は_1_段戻る() {
        assert_eq!(enter("- a\n  - ", 8), Some(("- a\n- ".into(), 6)));
        assert_eq!(
            enter("1. a\n   - \n2. b", 10),
            Some(("1. a\n2. \n3. b".into(), 8))
        );
        assert_eq!(enter("> - a\n>   - ", 12), Some(("> - a\n> - ".into(), 10)));
    }

    // R80: CodeMirror は、記号の無い続きの行も、引用・リストの項目の中と見て記号を続ける
    #[test]
    fn 記号の無い続きの行でも引用とリストを続ける() {
        assert_eq!(enter("> a\nb", 5), Some(("> a\nb\n> ".into(), 8)));
        assert_eq!(
            enter("> > a\nb\nc", 9),
            Some(("> > a\nb\nc\n> > ".into(), 14))
        );
        // リストの項目の続きの行は、字下げを続ける
        assert_eq!(enter("- a\n  b", 7), Some(("- a\n  b\n  ".into(), 10)));
        assert_eq!(enter("1. a\n   b", 9), Some(("1. a\n   b\n   ".into(), 13)));
        // 空の引用の行・空行・見出しの後ろの行は、続きの行ではない
        assert_eq!(enter("> a\n>\nb", 7), None);
        assert_eq!(enter("> a\n\nb", 6), None);
        assert_eq!(enter("# h\nb", 5), None);
        assert_eq!(enter("a\nb", 3), None);
    }

    #[test]
    fn continues_lists() {
        assert_eq!(after("- a").as_deref(), Some("- a\n- "));
        assert_eq!(after("  * 入れ子").as_deref(), Some("  * 入れ子\n  * "));
        assert_eq!(after("9. a").as_deref(), Some("9. a\n10. "));
        assert_eq!(after("3) a").as_deref(), Some("3) a\n4) "));
        assert_eq!(after("- [x] 済").as_deref(), Some("- [x] 済\n- [ ] "));
        assert_eq!(after("1. [ ] a").as_deref(), Some("1. [ ] a\n2. [ ] "));
        assert_eq!(after("本文\n- b").as_deref(), Some("本文\n- b\n- "));
        // カーソルは入れた記号の後ろ
        assert_eq!(enter("- a", 3), Some(("- a\n- ".into(), 6)));
    }

    #[test]
    fn empty_item_ends_list() {
        assert_eq!(after("- ").as_deref(), Some(""));
        assert_eq!(after("  - [ ] ").as_deref(), Some(""));
        assert_eq!(after("12. ").as_deref(), Some(""));
        assert_eq!(after("- a\n- ").as_deref(), Some("- a\n"));
    }

    // R61: 引用・コールアウトの行で Enter を押すと、次の行に「> 」が続く（Electron 版の insertNewlineContinueMarkup）
    #[test]
    fn 引用の記号が続く() {
        assert_eq!(after("> 引用").as_deref(), Some("> 引用\n> "));
        assert_eq!(
            after("> [!note] メモ").as_deref(),
            Some("> [!note] メモ\n> ")
        );
        // 記号の後ろに空白が無ければ、続ける記号にも付けない
        assert_eq!(after(">引用").as_deref(), Some(">引用\n>"));
        // 入れ子の引用・字下げした引用
        assert_eq!(after("> > 深い").as_deref(), Some("> > 深い\n> > "));
        assert_eq!(after("  > a").as_deref(), Some("  > a\n  > "));
        // 行末の空白は消してから改行する
        assert_eq!(after("> a  ").as_deref(), Some("> a\n> "));
        // 行の途中で押すと、後ろの文字は記号の後ろへ送る
        assert_eq!(enter("> ab", 3), Some(("> a\n> b".into(), 6)));
    }

    #[test]
    fn 引用の中のリストは両方の記号が続く() {
        assert_eq!(after("> - a").as_deref(), Some("> - a\n> - "));
        assert_eq!(after("> 1. a").as_deref(), Some("> 1. a\n> 2. "));
        assert_eq!(after("> - [x] a").as_deref(), Some("> - [x] a\n> - [ ] "));
        // 空の項目では、リストの記号だけを消して引用に残る
        assert_eq!(after("> - a\n> - ").as_deref(), Some("> - a\n> "));
    }

    #[test]
    fn 空の引用の行が続くと引用を終える() {
        // 1 つ目の空の行では、もう 1 行「> 」を続ける（記号の後ろの空白は消す）
        assert_eq!(after("> a\n> ").as_deref(), Some("> a\n>\n> "));
        // 空の行が 2 つ続いたら、両方の記号を消す（カーソルは 2 つ目の行）
        assert_eq!(enter("> a\n>\n> ", 8), Some(("> a\n\n".into(), 5)));
        assert_eq!(after("> a\n> \n> ").as_deref(), Some("> a\n\n"));
        // 入れ子なら、内側の 1 段だけを終える
        assert_eq!(after("> > a\n> >\n> > ").as_deref(), Some("> > a\n> \n> "));
        // 本文の最初の行の空の引用は、記号を続ける
        assert_eq!(after("> ").as_deref(), Some(">\n> "));
        // 記号の位置がそろっていなければ、続ける
        assert_eq!(after(" >\n> ").as_deref(), Some(" >\n>\n> "));
    }

    #[test]
    fn line_formats() {
        use LineFormat::*;
        assert_eq!(apply_line_format("手順", Heading(2)), "## 手順");
        assert_eq!(apply_line_format("## 手順", Heading(2)), "手順"); // 同じなら外す
        assert_eq!(apply_line_format("## 手順", Heading(1)), "# 手順");
        assert_eq!(apply_line_format("## 手順", Heading(0)), "手順");
        assert_eq!(apply_line_format("a", Bullet), "- a");
        assert_eq!(apply_line_format("- a", Bullet), "a");
        assert_eq!(apply_line_format("  - a", Numbered), "  1. a");
        assert_eq!(apply_line_format("3. a", Check), "- [ ] a");
        assert_eq!(apply_line_format("- [x] a", Check), "a");
        assert_eq!(apply_line_format("- a", Heading(3)), "### a");
        assert_eq!(apply_line_format("", Bullet), "- ");
    }

    #[test]
    fn checkboxes() {
        assert_eq!(checkbox("- [ ] a"), Some((3, false)));
        assert_eq!(checkbox("  - [x] a"), Some((5, true)));
        assert_eq!(checkbox("1. [X] a"), Some((4, true)));
        assert_eq!(checkbox("- a"), None);
        assert_eq!(checkbox("[ ] a"), None);
    }

    #[test]
    fn not_lists() {
        assert_eq!(after("-a"), None);
        assert_eq!(after("--- "), None);
        assert_eq!(after("本文"), None);
        assert_eq!(after("2026.11.26 日付"), None);
        assert_eq!(after(""), None);
        assert_eq!(after("a > b"), None);
    }
}
