//! 折りたたみの範囲（GPUI に依存しない部分）。
//!
//! Electron 版（renderer/fold.js と CodeMirror の Markdown の折りたたみ）に合わせる。
//! - 見出し: 次の同じか浅い見出しの手前までを畳む（行の左に ▾ / ▸）
//! - コールアウト: `> [!NOTE]- 題` / `> [!NOTE]+ 題` のように記号を付けたものは、題の行に ▾ / ▸ を出し、
//!   2 行目から最後までを畳む。`-` は開いたときに閉じておく
//! - キー（Ctrl+Shift+[）では、引用・コードブロック・子のあるリストの項目も畳める
//!
//! 範囲は行の番号で表す（畳んだ行の始まりの行は見せたまま、その次の行から隠す）。

use std::ops::Range;

use crate::doc::{DocLine, LineKind};

/// コールアウトの 1 行目の、折りたたみの記号（`-` 最初は閉じる / `+` 最初は開く）。記号が無ければ None
pub fn callout_mark(text: &str) -> Option<char> {
    let rest = text.trim_start().strip_prefix('>')?.trim_start();
    let rest = rest.strip_prefix("[!")?;
    let close = rest.find(']')?;
    if close == 0
        || !rest[..close]
            .chars()
            .all(|c| c.is_alphanumeric() || c == '_')
    {
        return None;
    }
    rest[close + 1..]
        .chars()
        .next()
        .filter(|c| matches!(c, '+' | '-'))
}

/// 見出しの行ごとの、畳むと隠れる行の範囲（見出しでない行・畳める行が無ければ None）。1 回で全体を求める
pub fn heading_ranges(lines: &[DocLine]) -> Vec<Option<Range<usize>>> {
    let mut out = vec![None; lines.len()];
    // まだ終わりの見つかっていない見出し（行, 深さ）
    let mut open: Vec<(usize, u8)> = Vec::new();
    let close = |out: &mut Vec<Option<Range<usize>>>, start: usize, end: usize| {
        if end > start + 1 {
            out[start] = Some(start + 1..end);
        }
    };
    for (i, l) in lines.iter().enumerate() {
        if let LineKind::Heading(level) = l.kind {
            while open.last().is_some_and(|(_, lv)| *lv >= level) {
                let (s, _) = open.pop().expect("確かめた");
                close(&mut out, s, i);
            }
            open.push((i, level));
        }
    }
    for (s, _) in open {
        close(&mut out, s, lines.len());
    }
    out
}

/// 行 `i` から畳める範囲（隠れる行）。見出し・引用（コールアウト）の 1 行目・コードブロックの開き・子のあるリストの項目
pub fn fold_range(lines: &[DocLine], i: usize) -> Option<Range<usize>> {
    let line = lines.get(i)?;
    let end = match line.kind {
        LineKind::Heading(_) => return heading_ranges(lines)[i].clone(),
        // 引用の 1 行目から、続く引用の行まで
        LineKind::Quote if i == 0 || lines[i - 1].kind != LineKind::Quote => {
            i + 1
                + lines[i + 1..]
                    .iter()
                    .take_while(|l| l.kind == LineKind::Quote)
                    .count()
        }
        // コードブロックの開きから、閉じの行まで（閉じが無ければ最後まで）
        LineKind::Fence if is_open_fence(lines, i) => {
            let mut j = i + 1;
            while j < lines.len() && lines[j].kind == LineKind::Code {
                j += 1;
            }
            if j < lines.len() && lines[j].kind == LineKind::Fence {
                j + 1
            } else {
                j
            }
        }
        LineKind::ListItem => {
            let indent = leading(&line.text);
            let mut last = i;
            for (j, l) in lines.iter().enumerate().skip(i + 1) {
                if l.text.trim().is_empty() {
                    continue;
                }
                if leading(&l.text) <= indent {
                    break;
                }
                last = j;
            }
            last + 1
        }
        _ => return None,
    };
    (end > i + 1).then_some(i + 1..end)
}

/// コードブロックの開きの行か（閉じの行と見分ける。前から開き・閉じを数える）
fn is_open_fence(lines: &[DocLine], i: usize) -> bool {
    let mut open = false;
    for l in &lines[..=i] {
        match l.kind {
            LineKind::Fence => open = !open,
            LineKind::Code => {}
            _ => open = false,
        }
    }
    open
}

fn leading(s: &str) -> usize {
    s.len() - s.trim_start_matches([' ', '\t']).len()
}

/// 開閉の印（▾ / ▸）を出す行か: 見出しと、折りたたみの記号を付けたコールアウトの題の行
pub fn has_toggle(lines: &[DocLine], i: usize, heading: &[Option<Range<usize>>]) -> bool {
    match lines[i].kind {
        LineKind::Heading(_) => heading[i].is_some(),
        LineKind::Quote => {
            (i == 0 || lines[i - 1].kind != LineKind::Quote)
                && callout_mark(&lines[i].text).is_some()
                && lines.get(i + 1).is_some_and(|l| l.kind == LineKind::Quote)
        }
        _ => false,
    }
}

/// メモを開いたときに閉じておく行（`-` を付けたコールアウトの題の行）
pub fn initial_folds(lines: &[DocLine]) -> Vec<usize> {
    let heading = Vec::new();
    (0..lines.len())
        .filter(|&i| {
            lines[i].kind == LineKind::Quote
                && has_toggle(lines, i, &heading)
                && callout_mark(&lines[i].text) == Some('-')
        })
        .collect()
}

fn range_of(lines: &[DocLine], heading: &[Option<Range<usize>>], f: usize) -> Option<Range<usize>> {
    match lines.get(f).map(|l| &l.kind) {
        Some(LineKind::Heading(_)) => heading[f].clone(),
        Some(_) => fold_range(lines, f),
        None => None,
    }
}

/// `line_ixs` のどれかを隠している折りたたみを開く（カーソル・検索の一致が中へ移ったとき。CodeMirror と同じ）。
/// 開いたら true
pub fn unfold_containing(lines: &[DocLine], folds: &mut Vec<usize>, line_ixs: &[usize]) -> bool {
    let heading = heading_ranges(lines);
    let before = folds.len();
    folds.retain(|&f| {
        range_of(lines, &heading, f).is_none_or(|r| !line_ixs.iter().any(|l| r.contains(l)))
    });
    folds.len() != before
}

/// 畳めるものをすべて畳む（外側のものだけ。CodeMirror の foldAll と同じ）
pub fn fold_all(lines: &[DocLine]) -> Vec<usize> {
    let heading = heading_ranges(lines);
    let mut out = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        match range_of(lines, &heading, i) {
            Some(r) => {
                out.push(i);
                i = r.end;
            }
            None => i += 1,
        }
    }
    out
}

/// 畳んだ行（始まりの行）から、隠す行の印を作る。畳めなくなったものは `folds` から外す
/// （描くときは、範囲も使うので hidden_ranges と mark_lines を呼ぶ）
#[cfg(test)]
pub fn hidden_lines(lines: &[DocLine], folds: &mut Vec<usize>) -> Vec<bool> {
    mark_lines(lines.len(), &hidden_ranges(lines, folds))
}

/// 畳んだ行（始まりの行）から、隠す行の範囲を作る（畳んだ順。入れ子なら重なる）。畳めなくなったものは `folds` から外す
pub fn hidden_ranges(lines: &[DocLine], folds: &mut Vec<usize>) -> Vec<Range<usize>> {
    let heading = heading_ranges(lines);
    let mut out = Vec::new();
    folds.retain(|&f| match range_of(lines, &heading, f) {
        Some(r) => {
            out.push(r);
            true
        }
        None => false,
    });
    out
}

/// `n` 行のうち、`ranges` の中の行に印を付ける
pub fn mark_lines(n: usize, ranges: &[Range<usize>]) -> Vec<bool> {
    let mut hidden = vec![false; n];
    for r in ranges {
        hidden[r.clone()].iter_mut().for_each(|h| *h = true);
    }
    hidden
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::layout_with;

    fn lines(s: &str) -> Vec<DocLine> {
        layout_with(s, false)
    }

    #[test]
    fn heading_sections() {
        let l = lines("# A\na\n## B\nb\n\n# C\nc");
        let h = heading_ranges(&l);
        assert_eq!(h[0], Some(1..5)); // # A は # C の手前まで（## B を含む）
        assert_eq!(h[2], Some(3..5));
        assert_eq!(h[5], Some(6..7));
        assert_eq!(h[1], None);
        // 中身の無い見出しは畳めない
        assert_eq!(heading_ranges(&lines("# A\n# B"))[0], None);
    }

    #[test]
    fn callout_marks() {
        assert_eq!(callout_mark("> [!NOTE]- 題"), Some('-'));
        assert_eq!(callout_mark(">[!tip]+"), Some('+'));
        assert_eq!(callout_mark("> [!NOTE] 題"), None);
        assert_eq!(callout_mark("> 引用"), None);
    }

    #[test]
    fn other_blocks() {
        let l = lines("> [!NOTE]- 題\n> 本文\n> 2\n\n```\nx\ny\n```\nz\n- a\n  - b\n  c\n- d");
        assert_eq!(fold_range(&l, 0), Some(1..3));
        assert_eq!(fold_range(&l, 4), Some(5..8)); // 中身と閉じの行
        assert_eq!(fold_range(&l, 7), None); // 閉じの行からは畳まない
        assert_eq!(fold_range(&l, 9), Some(10..12)); // 子のある項目
        assert_eq!(fold_range(&l, 12), None);
        assert_eq!(initial_folds(&l), vec![0]);
    }

    #[test]
    fn hidden_and_stale_folds() {
        let l = lines("# A\na\nb\n# B\nc");
        let mut folds = vec![0, 4];
        let hidden = hidden_lines(&l, &mut folds);
        assert_eq!(hidden, [false, true, true, false, false]);
        assert_eq!(folds, vec![0]); // 畳めない行は外す
        // カーソルが中へ移ったら開く
        assert!(unfold_containing(&l, &mut folds, &[2]));
        assert!(folds.is_empty());
        // すべて畳むのは外側だけ
        assert_eq!(fold_all(&lines("# A\n## B\nb\n# C\nc")), vec![0, 3]);
    }
}
