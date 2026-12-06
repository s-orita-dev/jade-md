//! CodeMirror の既定のキーの動き（R47。Electron 版の本文の defaultKeymap・historyKeymap）。GPUI に依存しない部分
//!
//! - Alt+L … 行を選ぶ（selectLine）
//! - Ctrl+] / Ctrl+[ … 選んだ行を字下げする・戻す（indentMore / indentLess）
//! - Ctrl+Shift+\ … 対の括弧へ（cursorMatchingBracket）
//! - Ctrl+/ / Shift+Alt+A … `<!-- -->` で囲む・外す（toggleComment / toggleBlockComment。Markdown は行のコメントが無い）
//! - Ctrl+U / Alt+U … 選択の取り消し・やり直し（undoSelection / redoSelection）

use std::ops::Range;
use std::time::{Duration, Instant};

use super::buffer::{Buffer, Cursors};

/// 置き換え（位置の順で重ならない）
pub type Edits = Vec<(Range<usize>, String)>;

/// 字下げの単位（CodeMirror の indentUnit の既定。Electron 版は変えていない）と、タブの幅
const INDENT_UNIT: usize = 2;
const TAB_SIZE: usize = 4;

/// Alt+L: 選んだ行（次の行の頭で終わる選択は、その行を含めない）を、次の行の頭まで選ぶ
pub fn line_block(b: &Buffer, r: Range<usize>) -> Range<usize> {
    let (first, last) = b.selected_lines(r);
    b.line_range(first).start..(b.line_range(last).end + 1).min(b.len())
}

/// Ctrl+] / Ctrl+[: 選んだ行の頭の字下げを、1 単位増やす・減らす書き換え（本文の中の位置）
pub fn reindent(b: &Buffer, r: Range<usize>, more: bool) -> Edits {
    let (first, last) = b.selected_lines(r);
    (first..=last)
        .filter_map(|l| {
            let line = b.line_range(l);
            let text = &b.text()[line.clone()];
            if more {
                return Some((line.start..line.start, " ".repeat(INDENT_UNIT)));
            }
            let space = text.len() - text.trim_start().len();
            if space == 0 {
                return None;
            }
            let col: usize = text[..space]
                .chars()
                .map(|c| if c == '\t' { TAB_SIZE } else { 1 })
                .sum();
            let insert = " ".repeat(col.saturating_sub(INDENT_UNIT));
            // 前から同じ所は残す（CodeMirror と同じく、変わった所だけを書き換える）
            let keep = text
                .bytes()
                .zip(insert.bytes())
                .take(space)
                .take_while(|(a, b)| a == b)
                .count();
            Some((
                line.start + keep..line.start + space,
                insert[keep..].to_owned(),
            ))
        })
        .collect()
}

/// 書き換えの後の位置。`after` なら、その位置に入れた文字の後ろへ（CodeMirror の mapPos の assoc = 1）
pub fn map_pos(edits: &[(Range<usize>, String)], pos: usize, after: bool) -> usize {
    let mut delta = 0isize;
    for (r, s) in edits {
        let shift = s.len() as isize - r.len() as isize;
        if pos < r.start || (pos == r.start && !after && r.is_empty()) {
            break;
        }
        // 置き換えより後ろなら、ずらす。空の挿入と同じ位置で after でないものは、上の break で前に残る
        // （前は pos > r.end でも空の挿入なら「中」と見て、挿入の頭を返していた。R157）
        if pos > r.end || (pos == r.end && !(r.is_empty() && !after)) {
            delta += shift;
            continue;
        }
        // 置き換えた所の中
        let base = r.start as isize + delta;
        return (base + if after { s.len() as isize } else { 0 }) as usize;
    }
    (pos as isize + delta) as usize
}

/// 書き換えを、1 つの範囲の置き換え（最初の書き換えの頭から最後の書き換えの末尾まで）にまとめる
pub fn merge(text: &str, edits: &[(Range<usize>, String)]) -> Option<(Range<usize>, String)> {
    let start = edits.first()?.0.start;
    let mut end = start;
    let mut out = String::new();
    for (r, s) in edits {
        out.push_str(&text[end..r.start]);
        out.push_str(s);
        end = r.end;
    }
    Some((start..end, out))
}

const BRACKETS: &str = "()[]{}";
/// 対の括弧を探す長さ（CodeMirror の maxScanDistance）
const MAX_SCAN: usize = 10000;

/// Ctrl+Shift+\: カーソルの隣の括弧の、対の括弧へ動いた位置。CodeMirror の toMatchingBracket と同じ順で、
/// 前の閉じ・後ろの開き・前の開き・後ろの閉じの括弧を見る。隣に括弧が無ければ None
/// ふつうの改行（R165）。@codemirror/commands の insertNewlineAndIndent（Markdown には字下げの決まりが無いので、
/// その行の頭の空白を列で数えて写す）: カーソルの後ろの空白は消す。カーソルの前が行の頭の空白だけなら、行の頭から置き換える。
/// 戻り値は（置き換える範囲, 入れる文字, 置いた後のカーソル）
pub fn newline_and_indent(b: &Buffer, head: usize) -> (Range<usize>, String, usize) {
    let line = b.line_range(b.line_of(head));
    let text = &b.text()[line.clone()];
    let col_of = |s: &str| -> usize {
        s.chars()
            .map(|c| if c == '\t' { TAB_SIZE } else { 1 })
            .sum()
    };
    let lead = text.len() - text.trim_start().len();
    let indent = " ".repeat(col_of(&text[..lead]));
    let mut from = head;
    let to =
        head + (text[head - line.start..].len() - text[head - line.start..].trim_start().len());
    if from > line.start && text[..head - line.start].trim().is_empty() {
        from = line.start;
    }
    let insert = format!("\n{indent}");
    let caret = from + insert.len();
    (from..to, insert, caret)
}

pub fn matching_bracket(text: &str, head: usize) -> Option<usize> {
    let before = text[..head].chars().next_back();
    let after = text[head..].chars().next();
    let at = |c: Option<char>, start: usize, forward: bool| -> Option<(usize, usize)> {
        let i = BRACKETS.find(c?)?;
        ((i % 2 == 0) == forward).then(|| scan(text, start, forward))?
    };
    let prev = before.map_or(head, |c| head - c.len_utf8());
    let (start, end) = at(before, prev, false)
        .map(|e| (prev, e))
        .or_else(|| at(after, head, true).map(|e| (head, e)))
        .or_else(|| at(before, prev, true).map(|e| (prev, e)))
        .or_else(|| at(after, head, false).map(|e| (head, e)))?;
    Some(if start == head { end.1 } else { end.0 })
}

/// `at` の括弧から、対の括弧の（始まり, 終わり）を探す。種類の違う括弧も深さに数える（CodeMirror と同じ）
fn scan(text: &str, at: usize, forward: bool) -> Option<(usize, usize)> {
    let mut depth = 0usize;
    let mut step = |j: usize, ch: char| -> Option<Option<(usize, usize)>> {
        let k = BRACKETS.find(ch)?;
        if (k % 2 == 0) == forward {
            depth += 1;
        } else if depth == 1 {
            return Some(Some((j, j + ch.len_utf8())));
        } else {
            depth = depth.saturating_sub(1);
        }
        Some(None)
    };
    if forward {
        text[at..]
            .char_indices()
            .take(MAX_SCAN)
            .find_map(|(j, ch)| step(at + j, ch).flatten())
    } else {
        let first = text[at..].chars().next()?;
        text[..at + first.len_utf8()]
            .char_indices()
            .rev()
            .take(MAX_SCAN)
            .find_map(|(j, ch)| step(j, ch).flatten())
    }
}

const OPEN: &str = "<!--";
const CLOSE: &str = "-->";
/// コメントの記号を探す、範囲の外の長さ（CodeMirror の SearchMargin）
const MARGIN: usize = 50;

/// Ctrl+/ で囲む範囲: 選んだ行の、字下げの後ろから行末まで（隣り合う選択はまとめる）。CodeMirror の selectedLineRanges
pub fn comment_line_ranges(b: &Buffer, sels: &[Range<usize>]) -> Vec<Range<usize>> {
    let mut out: Vec<Range<usize>> = Vec::new();
    for r in sels {
        let (first, last) = b.selected_lines(r.clone());
        let from_line = b.line_range(first);
        let to = b.line_range(last).end;
        match out.last_mut() {
            Some(prev) if prev.end > from_line.start => prev.end = to,
            _ => {
                let text = &b.text()[from_line.clone()];
                let indent = text.len() - text.trim_start().len();
                out.push(from_line.start + indent..to);
            }
        }
    }
    out
}

/// 範囲が `<!-- -->` で囲まれていれば、外す 2 つの範囲（開き, 閉じ。空白 1 つまで含む）
fn find_comment(text: &str, r: &Range<usize>) -> Option<(Range<usize>, Range<usize>)> {
    let floor = |i: usize| {
        (0..=i)
            .rev()
            .find(|&j| text.is_char_boundary(j))
            .unwrap_or(0)
    };
    let ceil = |i: usize| {
        (i..=text.len())
            .find(|&j| text.is_char_boundary(j))
            .unwrap_or(text.len())
    };
    // 範囲の外の前後に記号がある
    let before = &text[floor(r.start.saturating_sub(MARGIN))..r.start];
    let after = &text[r.end..ceil((r.end + MARGIN).min(text.len()))];
    let space_before = before.len() - before.trim_end().len();
    let space_after = after.len() - after.trim_start().len();
    let open_end = r.start - space_before;
    let close_start = r.end + space_after;
    if text[..open_end].ends_with(OPEN) && text[close_start..].starts_with(CLOSE) {
        let open = open_end - OPEN.len()..open_end + usize::from(space_before > 0);
        let close = close_start - usize::from(space_after > 0)..close_start + CLOSE.len();
        return Some((open, close));
    }
    // 範囲の中の頭と末尾に記号がある
    let inner = &text[r.clone()];
    let lead = inner.len() - inner.trim_start().len();
    let trail = inner.len() - inner.trim_end().len();
    let body = inner.trim();
    if body.len() >= OPEN.len() + CLOSE.len() && body.starts_with(OPEN) && body.ends_with(CLOSE) {
        let o = r.start + lead + OPEN.len();
        let c = r.end - trail - CLOSE.len();
        let o_margin = usize::from(text[o..].starts_with(char::is_whitespace));
        let c_margin = usize::from(text[..c].ends_with(char::is_whitespace));
        return Some((o - OPEN.len()..o + o_margin, c - c_margin..c + CLOSE.len()));
    }
    None
}

/// Ctrl+/・Shift+Alt+A: どれかの範囲が囲まれていなければ、囲まれていない範囲を `<!-- ` ` -->` で囲む。
/// すべて囲まれていれば、記号を外す（CodeMirror の changeBlockComment の Toggle）
pub fn toggle_block_comment(text: &str, ranges: &[Range<usize>]) -> Edits {
    let found: Vec<_> = ranges.iter().map(|r| find_comment(text, r)).collect();
    let mut edits: Edits = if found.iter().all(Option::is_some) {
        found
            .into_iter()
            .flatten()
            .flat_map(|(o, c)| [(o, String::new()), (c, String::new())])
            .collect()
    } else {
        ranges
            .iter()
            .zip(&found)
            .filter(|(_, f)| f.is_none())
            .flat_map(|(r, _)| {
                [
                    (r.start..r.start, format!("{OPEN} ")),
                    (r.end..r.end, format!(" {CLOSE}")),
                ]
            })
            .collect()
    };
    edits.sort_by_key(|(r, _)| (r.start, r.end));
    edits
}

/// 選択の動きを、これより短い間に続けて同じ形で動かしたら、1 つにまとめる（CodeMirror の newGroupDelay）
const GROUP_WITHIN: Duration = Duration::from_millis(500);

/// Ctrl+U / Alt+U の、選択の履歴。本文を書き換えたら、それより前の選択は忘れる
/// （その先の Ctrl+U は、本文の取り消しになる。CodeMirror の undoSelection と同じ）
#[derive(Debug, Default)]
pub struct SelectionHistory {
    done: Vec<Cursors>,
    undone: Vec<Cursors>,
    last: Option<Cursors>,
    version: u64,
    time: Option<Instant>,
}

/// 選択の形（カーソルの数と、それぞれが空か）
fn shape(c: &Cursors) -> Vec<bool> {
    std::iter::once(&c.main)
        .chain(&c.extra)
        .map(|s| s.is_empty())
        .collect()
}

impl SelectionHistory {
    /// 今の選択と本文の版を伝える（描くたびに呼ぶ）。選択だけが変わっていれば、前の選択を覚える
    pub fn observe(&mut self, now: &Cursors, version: u64, at: Instant) {
        if version != self.version {
            *self = Self {
                version,
                last: Some(now.clone()),
                ..Self::default()
            };
            return;
        }
        let Some(prev) = self.last.replace(now.clone()) else {
            return;
        };
        if &prev == now {
            return;
        }
        let quick = self
            .time
            .is_some_and(|t| at.duration_since(t) < GROUP_WITHIN);
        self.time = Some(at);
        self.undone.clear();
        if quick && !self.done.is_empty() && shape(&prev) == shape(now) {
            return;
        }
        self.done.push(prev);
    }

    /// Ctrl+U: 1 つ前の選択（無ければ None）
    pub fn undo(&mut self, current: &Cursors) -> Option<Cursors> {
        let back = self.done.pop()?;
        self.undone.push(current.clone());
        self.last = Some(back.clone());
        self.time = None;
        Some(back)
    }

    /// Alt+U: 取り消した選択に戻る（無ければ None）
    pub fn redo(&mut self, current: &Cursors) -> Option<Cursors> {
        let fwd = self.undone.pop()?;
        self.done.push(current.clone());
        self.last = Some(fwd.clone());
        self.time = None;
        Some(fwd)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::buffer::Selection;

    fn apply(text: &str, edits: &[(Range<usize>, String)]) -> String {
        let mut out = text.to_owned();
        for (r, s) in edits.iter().rev() {
            out.replace_range(r.clone(), s);
        }
        out
    }

    #[test]
    fn 行を選ぶ() {
        let b = Buffer::new("ab\ncd\nef");
        assert_eq!(line_block(&b, 1..1), 0..3);
        assert_eq!(line_block(&b, 1..4), 0..6);
        // 次の行の頭で終わる選択は、その行を含めない。最後の行は末尾まで
        assert_eq!(line_block(&b, 0..3), 0..3);
        assert_eq!(line_block(&b, 7..7), 6..8);
    }

    #[test]
    fn 選んだ行を字下げする・戻す() {
        let b = Buffer::new("a\n   b\n\tc");
        let more = reindent(&b, 0..3, true);
        assert_eq!(apply(b.text(), &more), "  a\n     b\n\tc");
        let less = reindent(&b, 0..b.len(), false);
        assert_eq!(apply(b.text(), &less), "a\n b\n  c");
        // カーソルは行の頭の字下げの後ろへ
        assert_eq!(map_pos(&more, 0, true), 2);
        assert_eq!(map_pos(&more, 3, true), 7);
    }

    #[test]
    fn 対の括弧へ動く() {
        let t = "f(a[b]c)d";
        // 前が閉じ: 対の開きの前へ
        assert_eq!(matching_bracket(t, 8), Some(1));
        // 後ろが開き: 対の閉じの後ろへ
        assert_eq!(matching_bracket(t, 1), Some(8));
        // 前が開き: 対の閉じの前へ
        assert_eq!(matching_bracket(t, 4), Some(5));
        // 後ろが閉じ: 対の開きの後ろへ
        assert_eq!(matching_bracket(t, 7), Some(2));
        assert_eq!(matching_bracket("abc", 1), None);
        assert_eq!(matching_bracket("(ab", 0), None);
    }

    #[test]
    fn コメントで囲む・外す() {
        let b = Buffer::new("  a\nb\nc");
        let ranges = comment_line_ranges(&b, std::slice::from_ref(&(0..5)));
        assert_eq!(ranges, vec![2..5]);
        let on = toggle_block_comment(b.text(), &ranges);
        let commented = apply(b.text(), &on);
        assert_eq!(commented, "  <!-- a\nb -->\nc");
        let b2 = Buffer::new(commented.clone());
        let ranges2 = comment_line_ranges(&b2, std::slice::from_ref(&(0..b2.line_range(1).end)));
        let off = toggle_block_comment(&commented, &ranges2);
        assert_eq!(apply(&commented, &off), "  a\nb\nc");
        // 選んだ範囲を囲む（Shift+Alt+A）・囲んだ範囲の中を選んで外す
        let on = toggle_block_comment("xyz", std::slice::from_ref(&(1..2)));
        assert_eq!(apply("xyz", &on), "x<!-- y -->z");
        let off = toggle_block_comment("x<!-- y -->z", std::slice::from_ref(&(6..7)));
        assert_eq!(apply("x<!-- y -->z", &off), "xyz");
    }

    #[test]
    fn 改行は_カーソルの後ろの空白を消して_その行の字下げを入れる() {
        let run = |text: &str, head: usize| {
            let b = Buffer::new(text);
            let (r, s, caret) = newline_and_indent(&b, head);
            let mut out = text.to_owned();
            out.replace_range(r, &s);
            (out, caret)
        };
        // 期待値は Electron 版の編集欄で同じ操作をした結果（tools/cm-parity の場面の表。R165）
        // 入れ子の箇条書きの行の頭: 字下げを 2 倍にしない
        assert_eq!(
            run("- 項目\n  - 入れ子\n", 9),
            ("- 項目\n\n  - 入れ子\n".to_owned(), 12)
        );
        // 引用の行の頭: 記号を足さず、空の行を前に入れる
        assert_eq!(run("a\n> 引用\n", 2), ("a\n\n> 引用\n".to_owned(), 3));
        // 空白の前: 空白を次の行へ持っていかない
        assert_eq!(run("と ~~消し~~", 3), ("と\n~~消し~~".to_owned(), 4));
        // 字下げした行の尻（Shift+Enter）: 字下げを写す
        assert_eq!(run("  - 入れ子\n", 13), ("  - 入れ子\n  \n".to_owned(), 16));
        // 行の頭が空白だけなら、行の頭から（空白も次の行へ）
        assert_eq!(run("a\n  b", 4), ("a\n\n  b".to_owned(), 5));
    }

    // R157: 範囲を `<!-- -->` で囲んだ後も、中身を選んだまま（CodeMirror の SelectionRange.map）。前は、前にある空の挿入
    // （頭の `<!-- `）を越えた範囲の尻を、挿入の中と見て 0 にしていた（範囲が 5〜0 の後ろ向きになった）
    #[test]
    fn 囲んだ後の範囲は中身を選ぶ() {
        let edits = toggle_block_comment("abc", std::slice::from_ref(&(0..3)));
        assert_eq!(map_pos(&edits, 0, true), 5);
        assert_eq!(map_pos(&edits, 3, false), 8);
        // 空の挿入より後ろの位置は、after に関わらずずれる
        assert_eq!(map_pos(&[(0..0, "xx".to_owned())], 2, false), 4);
        // 挿入と同じ位置は、after で前・後ろを決める
        assert_eq!(map_pos(&[(2..2, "xx".to_owned())], 2, false), 2);
        assert_eq!(map_pos(&[(2..2, "xx".to_owned())], 2, true), 4);
    }

    #[test]
    fn 選択の取り消しとやり直し() {
        let c = |a: usize| Cursors::from(Selection::caret(a));
        let t0 = Instant::now();
        let mut h = SelectionHistory::default();
        h.observe(&c(0), 1, t0);
        h.observe(&c(5), 1, t0 + Duration::from_secs(1));
        // 続けて同じ形で動いた分（5 → 6）はまとめる
        h.observe(&c(6), 1, t0 + Duration::from_millis(1100));
        h.observe(&c(9), 1, t0 + Duration::from_secs(3));
        assert_eq!(h.undo(&c(9)), Some(c(6)));
        assert_eq!(h.undo(&c(6)), Some(c(0)));
        assert_eq!(h.undo(&c(0)), None);
        assert_eq!(h.redo(&c(0)), Some(c(6)));
        // 本文を書き換えたら、前の選択は忘れる
        h.observe(&c(5), 2, t0 + Duration::from_secs(5));
        assert_eq!(h.undo(&c(5)), None);
    }
}
