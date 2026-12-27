//! Tab / Shift+Tab の字下げ（GPUI に依存しない部分）。
//!
//! Electron 版（renderer/lists.js と CodeMirror の indentWithTab）に合わせる。
//! - リストの項目の行: Tab で「1 つ前の項目の本文の位置」へ、Shift+Tab で「親の項目の記号の位置」へ
//!   字下げをそろえる（番号付きの下でも入れ子になるように）。項目の子（入れ子・続きの行）も一緒に動かし、
//!   番号付きの項目は移った先の並びに合わせて番号を振り直す
//! - それ以外: 選んだ行をまとめて 2 字ずつ字下げする / 戻す（カーソルの位置ではなく行頭に入れる）

use std::ops::Range;

/// 字下げ 1 段の幅（CodeMirror の indentUnit の既定と同じ）
const UNIT: usize = 2;
/// タブ文字の幅（字下げを戻すときの桁数の計算に使う）
const TAB_SIZE: usize = 4;

/// 字下げした結果。`range` を `text` に置き換え、選択を `anchor`・`head` にする
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shifted {
    pub range: Range<usize>,
    pub text: String,
    pub anchor: usize,
    pub head: usize,
}

/// 行の範囲（改行を含まない）
struct Line {
    start: usize,
    text: String,
}

fn lines_of(text: &str) -> Vec<Line> {
    let mut pos = 0;
    text.split('\n')
        .map(|t| {
            let l = Line {
                start: pos,
                text: t.to_owned(),
            };
            pos += t.len() + 1;
            l
        })
        .collect()
}

fn line_index(lines: &[Line], offset: usize) -> usize {
    lines
        .partition_point(|l| l.start <= offset)
        .saturating_sub(1)
}

fn leading_spaces(s: &str) -> usize {
    s.len() - s.trim_start_matches(' ').len()
}

/// 行頭のリストの記号（字下げは空白だけ）
#[derive(Debug, Clone, Copy)]
struct Mark {
    /// 記号の位置（行頭からの字数）
    indent: usize,
    /// 記号の終わり（`-` や `1.` の後ろ）
    end: usize,
    /// 番号付きなら番号の桁数
    digits: Option<usize>,
}

impl Mark {
    /// 項目の本文が始まる位置。記号の後ろの空白が無い・5 字以上のときは、記号の 1 字後ろ（CommonMark と同じ）
    fn content_col(&self, line: &str) -> usize {
        let spaces = leading_spaces(&line[self.end..]);
        self.end + if (1..=4).contains(&spaces) { spaces } else { 1 }
    }

    fn number(&self, line: &str) -> Option<u64> {
        let d = self.digits?;
        line[self.indent..self.indent + d].parse().ok()
    }
}

fn mark_of(line: &str) -> Option<Mark> {
    let indent = leading_spaces(line);
    let rest = &line[indent..];
    let first = rest.chars().next()?;
    let (end, digits) = if matches!(first, '-' | '*' | '+') {
        (indent + 1, None)
    } else {
        let d = rest.bytes().take_while(u8::is_ascii_digit).count();
        if d == 0 || d > 9 || !matches!(rest.as_bytes().get(d), Some(b'.' | b')')) {
            return None;
        }
        (indent + d + 1, Some(d))
    };
    // 記号の後ろは空白か行末（`-a` や `1.5` はリストではない）
    match line.as_bytes().get(end) {
        None | Some(b' ') => Some(Mark {
            indent,
            end,
            digits,
        }),
        _ => None,
    }
}

/// 項目 `ix` の最後の行（子の行・続きの行を含む。後ろの空行は含めない）
fn item_end(lines: &[Line], ix: usize, mark: Mark) -> usize {
    let content = mark.content_col(&lines[ix].text);
    let mut last = ix;
    for (j, l) in lines.iter().enumerate().skip(ix + 1) {
        if l.text.trim().is_empty() {
            continue;
        }
        if leading_spaces(&l.text) < content {
            break;
        }
        last = j;
    }
    last
}

/// 項目 `ix` の前にある、同じ深さの項目（Tab で親になるもの）と、深さが浅い親の項目
fn neighbors(lines: &[Line], ix: usize, mark: Mark) -> (Option<usize>, Option<usize>) {
    let mut prev = None;
    for j in (0..ix).rev() {
        let t = &lines[j].text;
        if t.trim().is_empty() {
            continue;
        }
        match mark_of(t) {
            Some(m) if m.indent == mark.indent && prev.is_none() => prev = Some(j),
            Some(m) if m.indent < mark.indent => {
                // 自分がその項目の本文の位置より深ければ、その項目の子
                let parent = (mark.indent >= m.content_col(t)).then_some(j);
                return (prev, parent);
            }
            Some(_) => {}
            // 記号の無い行は、前の項目の続きの行でなければ、リストの外
            None if leading_spaces(t) <= mark.indent => return (prev, None),
            None => {}
        }
    }
    (prev, None)
}

/// 選んだ範囲の行の番号（`anchor`〜`head`）
fn selected_lines(lines: &[Line], anchor: usize, head: usize) -> Range<usize> {
    let (from, to) = (anchor.min(head), anchor.max(head));
    line_index(lines, from)..line_index(lines, to) + 1
}

/// 行ごとの変更（行頭からの位置, 消す字数, 入れる文字）
type LineEdit = (usize, usize, String);

/// Tab（`indent` が true）/ Shift+Tab。何もしないときは None
pub fn shift(text: &str, anchor: usize, head: usize, indent: bool) -> Option<Shifted> {
    let lines = lines_of(text);
    let edits = list_edits(&lines, anchor, head, indent)
        .or_else(|| plain_edits(&lines, anchor, head, indent))?;
    Some(build(text, &lines, edits, anchor, head))
}

/// Shift+Tab で題の欄へ移る所か: 選択が 1 行目の中にあり、戻す字下げが無い
pub fn leaves_top(text: &str, anchor: usize, head: usize) -> bool {
    !text[..anchor.max(head)].contains('\n') && shift(text, anchor, head, false).is_none()
}

/// リストの項目の字下げ。リストの行でない・動かせないときは None（ふつうの字下げにする）
fn list_edits(
    lines: &[Line],
    anchor: usize,
    head: usize,
    indent: bool,
) -> Option<Vec<(usize, LineEdit)>> {
    let sel = selected_lines(lines, anchor, head);
    let first_ix = sel.start;
    let first = &lines[first_ix].text;
    let mark = mark_of(first)?;
    let (prev, parent) = neighbors(lines, first_ix, mark);
    let delta: isize = if indent {
        let p = prev?;
        let pm = mark_of(&lines[p].text)?;
        let d = pm.content_col(&lines[p].text) as isize - mark.indent as isize;
        (d > 0).then_some(d)?
    } else {
        let p = parent?;
        let d = mark_of(&lines[p].text)?.indent as isize - mark.indent as isize;
        (d < 0).then_some(d)?
    };

    // 動かす行: 選んだ行と、そこにある項目の子（項目の終わりまで）
    let mut last = sel.end - 1;
    let mut n = first_ix;
    while n <= last {
        if let Some(m) = mark_of(&lines[n].text) {
            last = last.max(item_end(lines, n, m));
        }
        n += 1;
    }

    // 番号付きは、移った先の並びに合わせて番号を振り直す
    let mut num = mark.digits.map(|_| {
        if indent {
            next_number_in(lines, prev.expect("Tab では前の項目がある"))
        } else {
            parent
                .and_then(|p| mark_of(&lines[p].text).and_then(|m| m.number(&lines[p].text)))
                .map_or(1, |n| n + 1)
        }
    });

    let mut edits = Vec::new();
    for (ix, line) in lines.iter().enumerate().take(last + 1).skip(first_ix) {
        let t = &line.text;
        if t.trim().is_empty() {
            continue;
        }
        if delta > 0 {
            edits.push((ix, (0, 0, " ".repeat(delta as usize))));
        } else {
            let remove = (-delta as usize).min(leading_spaces(t));
            edits.push((ix, (0, remove, String::new())));
        }
        if let (Some(n), Some(m)) = (num.as_mut(), mark_of(t))
            && m.indent == mark.indent
            && let Some(d) = m.digits
        {
            edits.push((ix, (m.indent, d, n.to_string())));
            *n += 1;
        }
    }
    Some(edits)
}

/// Tab で `prev` の下に入れ子にしたときの番号（その下にすでに番号付きの入れ子があれば続きの番号。無ければ 1）
fn next_number_in(lines: &[Line], prev: usize) -> u64 {
    let pm = mark_of(&lines[prev].text).expect("前の項目は記号のある行");
    let col = pm.content_col(&lines[prev].text);
    let end = item_end(lines, prev, pm);
    let last_child = (prev + 1..=end)
        .rev()
        .filter_map(|j| {
            mark_of(&lines[j].text)
                .filter(|m| m.indent == col)
                .map(|m| (j, m))
        })
        .next();
    match last_child {
        Some((j, m)) => m.number(&lines[j].text).map_or(1, |n| n + 1),
        None => 1,
    }
}

/// ふつうの字下げ（CodeMirror の indentMore / indentLess と同じ）
fn plain_edits(
    lines: &[Line],
    anchor: usize,
    head: usize,
    indent: bool,
) -> Option<Vec<(usize, LineEdit)>> {
    let (from, to) = (anchor.min(head), anchor.max(head));
    let mut range = selected_lines(lines, from, to);
    // 次の行の行頭まで選んだときは、その行を含めない
    if to > from && range.end - 1 > range.start && lines[range.end - 1].start == to {
        range.end -= 1;
    }
    let mut edits = Vec::new();
    for ix in range {
        let t = &lines[ix].text;
        if indent {
            edits.push((ix, (0, 0, " ".repeat(UNIT))));
            continue;
        }
        let space = t.len() - t.trim_start_matches([' ', '\t']).len();
        if space == 0 {
            continue;
        }
        let col: usize = t[..space].chars().fold(0, |c, ch| {
            if ch == '\t' {
                c + TAB_SIZE - c % TAB_SIZE
            } else {
                c + 1
            }
        });
        let want = " ".repeat(col.saturating_sub(UNIT));
        // 同じ文字のままの先頭は残す
        let keep = t[..space]
            .bytes()
            .zip(want.bytes())
            .take_while(|(a, b)| a == b)
            .count();
        edits.push((ix, (keep, space - keep, want[keep..].to_owned())));
    }
    (!edits.is_empty()).then_some(edits)
}

/// 行ごとの変更から、置き換える範囲・文字と、動かした後の選択を作る
fn build(
    text: &str,
    lines: &[Line],
    edits: Vec<(usize, LineEdit)>,
    anchor: usize,
    head: usize,
) -> Shifted {
    // 本文の位置の変更（位置, 消す長さ, 入れる文字）。位置の順
    let mut abs: Vec<(usize, usize, String)> = edits
        .into_iter()
        .map(|(ix, (at, del, ins))| (lines[ix].start + at, del, ins))
        .collect();
    abs.sort_by_key(|e| e.0);
    let first = abs.first().expect("変更がある");
    let last = abs.last().expect("変更がある");
    let range = first.0..last.0 + last.1;
    let mut out = String::new();
    let mut pos = range.start;
    for (at, del, ins) in &abs {
        out.push_str(&text[pos..*at]);
        out.push_str(ins);
        pos = at + del;
    }
    out.push_str(&text[pos..range.end]);
    let map = |p: usize| {
        let mut shift: isize = 0;
        for (at, del, ins) in &abs {
            // 位置より前の変更（行頭に入れた字下げも含む）の分だけずらす
            if at + del <= p {
                shift += ins.len() as isize - *del as isize;
            } else if *at < p {
                // 消した中の位置は、消した所へ
                return (*at as isize + shift) as usize;
            }
        }
        (p as isize + shift) as usize
    };
    Shifted {
        range,
        text: out,
        anchor: map(anchor),
        head: map(head),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `|` をカーソル、`[` `]` を選択の端として、Tab / Shift+Tab した後の本文
    fn run(src: &str, indent: bool) -> String {
        let (text, anchor, head) = parse(src);
        match shift(&text, anchor, head, indent) {
            Some(s) => {
                let mut t = text.clone();
                t.replace_range(s.range, &s.text);
                t
            }
            None => text,
        }
    }

    fn parse(src: &str) -> (String, usize, usize) {
        if let Some(i) = src.find('|') {
            return (src.replacen('|', "", 1), i, i);
        }
        let a = src.find('[').unwrap();
        let without = src.replacen('[', "", 1);
        let h = without.find(']').unwrap();
        (without.replacen(']', "", 1), a, h)
    }

    #[test]
    fn tab_nests_under_previous_item_content() {
        assert_eq!(run("- a\n- |b", true), "- a\n  - b");
        // 番号付きの下は 3 字（1. の本文の位置）
        assert_eq!(run("1. a\n2. |b", true), "1. a\n   1. b");
        assert_eq!(run("10. a\n- |b", true), "10. a\n    - b");
    }

    #[test]
    fn first_item_and_plain_lines_indent_by_two() {
        assert_eq!(run("- |a", true), "  - a");
        assert_eq!(run("本|文", true), "  本文");
        assert_eq!(run("[a\nb\n]c", true), "  a\n  b\nc"); // 行頭まで選んだ行は含めない
    }

    #[test]
    fn children_move_together() {
        assert_eq!(
            run("- a\n- |b\n  - c\n  続き\n- d", true),
            "- a\n  - b\n    - c\n    続き\n- d"
        );
    }

    #[test]
    fn renumbers_ordered_items() {
        // 入れ子の最初は 1 から、続く項目は続きの番号
        assert_eq!(run("1. a\n2. [b\n3. c]", true), "1. a\n   1. b\n   2. c");
        // すでに入れ子があれば、その続きの番号
        assert_eq!(run("1. a\n   1. x\n2. |b", true), "1. a\n   1. x\n   2. b");
        // 戻すと親の番号の次
        assert_eq!(run("1. a\n   1. |b", false), "1. a\n2. b");
    }

    #[test]
    fn outdent() {
        assert_eq!(run("- a\n  - |b", false), "- a\n- b");
        assert_eq!(run("   |x", false), " x");
        assert_eq!(run("\t|x", false), "  x");
        assert_eq!(run("|x", false), "x");
        // いちばん外の項目は、ふつうの字下げの戻し
        assert_eq!(run("  - |a", false), "- a");
    }

    #[test]
    fn shift_tab_leaves_the_first_line_only_when_nothing_to_outdent() {
        let leaves = |src: &str| {
            let (text, anchor, head) = parse(src);
            leaves_top(&text, anchor, head)
        };
        assert!(leaves("|"));
        assert!(leaves("本|文\n  二"));
        assert!(leaves("[本文]\n二"));
        assert!(leaves("- |項目\n  - 子"));
        // 戻す字下げがある
        assert!(!leaves("  本|文"));
        assert!(!leaves("\t- |項目"));
        // 2 行目・2 行にわたる選択
        assert!(!leaves("一\n|二"));
        assert!(!leaves("[一\n二]"));
    }

    #[test]
    fn selection_follows_text() {
        let s = shift("- a\n- b", 6, 6, true).unwrap();
        assert_eq!(s.head, 8);
        let s = shift("  ab", 3, 3, false).unwrap();
        assert_eq!(s.head, 1);
        let s = shift(" ab", 0, 0, false).unwrap();
        assert_eq!(s.head, 0);
    }
}
