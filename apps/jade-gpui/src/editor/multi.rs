//! 複数カーソル（Electron 版の renderer/edittools.js と同じ操作）
//!
//! - Ctrl+D … 同じ文字の次の出現を選択に足す / Ctrl+Shift+L … 同じ文字をすべて選択
//! - Alt+クリック … カーソルを足す（足したカーソルの上なら外す） / Ctrl+Alt+↑↓ … 上下の行にカーソルを足す
//! - Shift+Alt+ドラッグ … 矩形選択
//! - Esc … 主のカーソルだけにする

use super::*;
use unicode_segmentation::UnicodeSegmentation;

impl Editor {
    /// 位置を含む単語の範囲（単語の文字でなければ None）
    fn word_at(&self, at: usize) -> Option<Range<usize>> {
        let line = self.buffer.line_range(self.buffer.line_of(at));
        let text = self.buffer.text();
        let is_word = |c: char| c.is_alphanumeric() || c == '_';
        let start = text[line.start..at]
            .char_indices()
            .rev()
            .take_while(|(_, c)| is_word(*c))
            .last()
            .map_or(at, |(i, _)| line.start + i);
        let end = text[at..line.end]
            .char_indices()
            .find(|(_, c)| !is_word(*c))
            .map_or(line.end, |(i, _)| at + i);
        (start < end).then_some(start..end)
    }

    /// Ctrl+D: 最後に足した選択の後ろから、同じ文字の次の出現を探して選択に足す（末尾まで行ったら先頭から）。
    /// 選択が無ければ、カーソルの単語を選ぶだけ
    pub(super) fn select_next_occurrence(&mut self, cx: &mut Context<Self>) {
        let main = self.selection;
        if main.is_empty() {
            if let Some(w) = self.word_at(main.head) {
                self.selection = Selection {
                    anchor: w.start,
                    head: w.end,
                };
                cx.notify();
            }
            return;
        }
        let needle = self.buffer.text()[main.range()].to_owned();
        let (all, _) = self.cursors().sorted();
        let taken = |i: usize| all.iter().any(|s| s.range().start == i);
        let doc = self.buffer.text();
        let from = main.range().end;
        let found = doc[from..]
            .match_indices(&needle)
            .map(|(i, _)| from + i)
            .chain(doc[..from].match_indices(&needle).map(|(i, _)| i))
            .find(|i| !taken(*i));
        if let Some(i) = found {
            // 足した選択を主にする（次の Ctrl+D は、その後ろから探す）
            self.extra.push(main);
            self.selection = Selection {
                anchor: i,
                head: i + needle.len(),
            };
            self.reveal_caret();
            cx.notify();
        }
    }

    /// Ctrl+Shift+L: 同じ文字の出現をすべて選択する（選択が無ければ、カーソルの単語）
    pub(super) fn select_all_occurrences(&mut self, cx: &mut Context<Self>) {
        let main = self.selection;
        let Some(word) = (if main.is_empty() {
            self.word_at(main.head)
        } else {
            Some(main.range())
        }) else {
            return;
        };
        let needle = &self.buffer.text()[word.clone()];
        let ranges: Vec<Selection> = self
            .buffer
            .text()
            .match_indices(needle)
            .map(|(i, _)| Selection {
                anchor: i,
                head: i + needle.len(),
            })
            .collect();
        let Some(main_ix) = ranges.iter().position(|s| s.anchor == word.start) else {
            return;
        };
        let mut extra = ranges;
        let main = extra.remove(main_ix);
        self.set_cursors(Cursors { main, extra });
        cx.notify();
    }

    /// Ctrl+Alt+↑↓: すべてのカーソルの上（下）の行の同じ列に、カーソルを足す
    pub(super) fn add_cursor_vertical(&mut self, down: bool, cx: &mut Context<Self>) {
        let c = self.cursors();
        let moved = |s: &Selection| {
            let line = self.buffer.line_of(s.head);
            let col = self.buffer.column_of(s.head);
            match (down, line) {
                (false, 0) => None,
                (true, l) if l + 1 >= self.buffer.line_count() => None,
                (false, l) => Some(self.buffer.offset_in_line(l - 1, col)),
                (true, l) => Some(self.buffer.offset_in_line(l + 1, col)),
            }
            .map(Selection::caret)
        };
        let added: Vec<Selection> = std::iter::once(&c.main)
            .chain(&c.extra)
            .filter_map(moved)
            .collect();
        let Some(new_main) = moved(&c.main) else {
            return;
        };
        let mut extra = c.extra.clone();
        extra.push(c.main);
        extra.extend(added.into_iter().filter(|s| *s != new_main));
        self.set_cursors(Cursors {
            main: new_main,
            extra,
        });
        self.reveal_caret();
        cx.notify();
    }

    /// Alt+クリック: カーソルを足す（足したカーソルの上なら外す）
    pub(super) fn toggle_cursor_at(&mut self, offset: usize, cx: &mut Context<Self>) {
        self.completion = None;
        self.rect_anchor = None;
        let c = self.cursors();
        let hit = |s: &Selection| s.range().contains(&offset) || s.head == offset;
        if self.has_extra() && (hit(&c.main) || c.extra.iter().any(hit)) {
            let (mut all, _) = c.sorted();
            all.retain(|s| !hit(s));
            let main = all.pop().expect("2 つ以上あったので残る");
            self.set_cursors(Cursors { main, extra: all });
        } else {
            let mut extra = c.extra;
            extra.push(c.main);
            self.set_cursors(Cursors {
                main: Selection::caret(offset),
                extra,
            });
        }
        cx.notify();
    }

    /// Shift+Alt+クリック: 矩形選択を始める
    pub(super) fn rect_start(&mut self, offset: usize, cx: &mut Context<Self>) {
        let line = self.buffer.line_of(offset);
        self.rect_anchor = Some((line, self.buffer.column_of(offset)));
        self.completion = None;
        self.extra.clear();
        self.selection = Selection::caret(offset);
        cx.notify();
    }

    /// Shift+Alt+ドラッグ: 始めた位置から今の位置までの矩形を、行ごとの選択にする。
    /// 始めの列に届かない短い行は飛ばす（始めと終わりの行は残す。CodeMirror と同じ）
    pub(super) fn rect_drag(&mut self, offset: usize, cx: &mut Context<Self>) {
        let Some((a_line, a_col)) = self.rect_anchor else {
            return;
        };
        let h_line = self.buffer.line_of(offset);
        let h_col = self.buffer.column_of(offset);
        let (lo, hi) = (a_line.min(h_line), a_line.max(h_line));
        let mut sels = Vec::new();
        for l in lo..=hi {
            let len = self.buffer.text()[self.buffer.line_range(l)]
                .graphemes(true)
                .count();
            if a_col.min(h_col) > len && l != a_line && l != h_line {
                continue;
            }
            sels.push(Selection {
                anchor: self.buffer.offset_in_line(l, a_col),
                head: self.buffer.offset_in_line(l, h_col),
            });
        }
        // 今マウスのある行の選択を主にする
        let main_ix = if h_line >= a_line { sels.len() - 1 } else { 0 };
        let main = sels.remove(main_ix);
        self.set_cursors(Cursors { main, extra: sels });
        cx.notify();
    }

    /// 足したカーソルがあるときに打った文字を、すべてのカーソルに入れる（括弧は閉じる記号も入れる）
    pub(super) fn type_each(&mut self, text: &str, cx: &mut Context<Self>) {
        // すべての選択がコードの外で、囲む記号なら、どれも囲んで中身を選んだままにする
        let wrap = {
            let (all, _) = self.cursors().sorted();
            let in_code = all.iter().any(|s| {
                matches!(
                    self.lines
                        .get(self.buffer.line_of(s.range().start))
                        .map(|l| &l.kind),
                    Some(LineKind::Code)
                )
            });
            let selected: Vec<&str> = all.iter().map(|s| &self.buffer.text()[s.range()]).collect();
            (!in_code)
                .then(|| autopair::wrap_all(text, &selected))
                .flatten()
        };
        if let Some(close) = wrap {
            return self.edit_all(EditKind::Typing, cx, |e, s| {
                let r = s.range();
                let inner = &e.buffer.text()[r.clone()];
                let start = r.start + text.len();
                let after = Selection {
                    anchor: start,
                    head: start + inner.len(),
                };
                Some((r, format!("{text}{inner}{close}"), after))
            });
        }
        self.edit_each(EditKind::Typing, true, cx, |b, s| {
            let next = b.text()[s.range().end..].chars().next();
            let prev = b.text()[..s.range().start].chars().next_back();
            Some(match autopair::on_type(text, prev, next, !s.is_empty()) {
                // すぐ後ろの同じ閉じる記号を飛び越える（同じ文字で置き換える）
                autopair::OnType::Skip => {
                    let n = text.len();
                    (s.head..s.head + n, text.to_owned(), n)
                }
                autopair::OnType::Pair(close) => {
                    let inner = &b.text()[s.range()];
                    let t = format!("{text}{inner}{close}");
                    (s.range(), t, text.len() + inner.len())
                }
                autopair::OnType::Plain => (s.range(), text.to_owned(), text.len()),
            })
        });
    }
}

/// `at` より後ろの選択を `delta` だけずらす（主のカーソルだけを編集したときの、足したカーソル）
pub(super) fn shift_after(sels: Vec<Selection>, at: usize, delta: isize) -> Vec<Selection> {
    let shift = |p: usize| {
        if p >= at {
            (p as isize + delta) as usize
        } else {
            p
        }
    };
    sels.into_iter()
        .map(|s| Selection {
            anchor: shift(s.anchor),
            head: shift(s.head),
        })
        .collect()
}
