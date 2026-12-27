//! 表示中の表のセルでの編集（Electron 版の renderer/table.js と同じ操作）
//!
//! - セルをクリック … そのセルに入力欄を出す（Ctrl+クリックは、記号の表示に戻してそのセルから編集）
//! - Enter … 確定して下のセルへ（最後の行なら確定だけ。最後の行のどのセルも空なら、その行を消して表の下へ抜ける） / Tab・Shift+Tab … 確定して次 / 前のセルへ
//!   （最後のセルで Tab を押すと行を足す。見出しの最後のセルで Tab を押すと、記号の表示に替えて列の外へ出る） / Esc … 取り消す
//! - Shift+Alt+矢印 … 確定して列・行を足し、足したセルを続けて編集する / Ctrl+S … 確定して保存
//! - Shift+Enter … 確定して、表の下の新しい行へ抜ける
//! - ほかの所をクリック … 確定する
//!
//! 確定しても編集欄のカーソルは動かさない（表の中へ動かすと、記号の表示に戻ってしまうため）。
//! 値を変えていなければ書き直さない（列の幅のそろっていない表が整え直されて、未保存になるのを防ぐ）

use super::table_edit::{self, CellMove, TableOp};
use super::*;

/// 編集しているセル
pub(super) struct CellEdit {
    /// 表の見出しの行（行の番号）
    pub start: usize,
    /// セル（row は見出しを 0 とした表の行）
    pub row: usize,
    pub col: usize,
    /// 編集する前の値（変えたかの判定に使う）
    initial: String,
    pub input: gpui::Entity<TextInput>,
    _subscriptions: Vec<gpui::Subscription>,
}

/// 確定した後に、続けて編集するもの
#[derive(Debug, Clone, Copy)]
pub(super) enum After {
    /// 確定だけ
    Done,
    Move(CellMove),
    /// 列・行を足して、足したセルを編集する
    Op(TableOp),
    /// 表の下の新しい行へ抜ける（Shift+Enter）
    Exit,
}

/// セルの編集を終えて、カーソルを本文へ戻す所
enum Leave {
    /// 表の下の新しい行
    Below,
    /// 空の一番下の行を消して、表の下の新しい行
    DropRow,
    /// 見出しの行の列の外（表は記号の表示になる）
    OutsideHeader,
}

impl Editor {
    /// 表示中の表のセル（`line_ix` の行の `col` 列）に入力欄を出す。`caret` はマウスで押した所の、セルの文字（`\|` を `|` に
    /// したもの。入力欄の値と同じ）の中の位置で、そこにカーソルを置く（None なら末尾）
    pub(super) fn start_cell_edit(
        &mut self,
        line_ix: usize,
        col: usize,
        caret: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.readonly || self.locked {
            return;
        }
        let Some(t) = table_edit::table_at(&self.lines, line_ix, 0) else {
            return;
        };
        let k = line_ix - t.lines.start;
        if k == 1 {
            return; // 区切りの行
        }
        let row = if k == 0 { 0 } else { k - 1 };
        // 別のセルを編集していれば、確定してから開く（Electron 版の table.js の onMouseDown と同じ）。前は確定せずに置き換え、
        //   前のセルの blur の購読ごと捨てたので、打った字が黙って消えた。確定で表を書き直しても、行の数は変わらない
        if self.cell_edit.is_some() {
            self.finish_cell_edit(true, After::Done, window, cx);
        }
        self.open_cell(t.lines.start, row, col, caret, window, cx);
    }

    /// 表のセルの編集中で、セルに打った字がまだ本文に入っていない（確定で入る）か。ファイルが外で消えた・名前が変わったときに、
    /// 未保存の変更があるときと同じく、タブを閉じない（閉じると打った字が消えた。app/tab_prune.rs）
    pub fn has_pending_input(&self, cx: &gpui::App) -> bool {
        self.cell_edit
            .as_ref()
            .is_some_and(|e| e.input.read(cx).text() != e.initial)
    }

    /// 編集中のセルを、フォーカスを動かさずに確定する（窓の無い所から呼ぶ。閲覧専用に切り替える前など）。
    /// 入力欄が消えるので、次の描画で本文にフォーカスを戻す
    pub fn commit_cell_edit_now(&mut self, cx: &mut Context<Self>) {
        let Some(edit) = self.cell_edit.take() else {
            return;
        };
        self.refocus = true;
        self.settle_cell_edit(edit, true, After::Done, cx);
    }

    /// 表（見出しの行が `start`）の (row, col) のセルに入力欄を出す。`caret` は start_cell_edit と同じ
    fn open_cell(
        &mut self,
        start: usize,
        row: usize,
        col: usize,
        caret: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(t) = table_edit::table_at(&self.lines, start, 0) else {
            return;
        };
        let Some(cells) = t.rows.get(row) else {
            return;
        };
        let value = table_edit::edit_text(cells.get(col).map_or("", String::as_str));
        // 秘密の値のセルは、伏せたまま編集する（Electron 版と同じ）
        let line_ix = start + if row == 0 { 0 } else { row + 1 };
        let secret = self
            .lines
            .get(line_ix)
            .and_then(|l| l.table.as_ref())
            .and_then(|t| t.secret.get(col).copied())
            .unwrap_or(false);
        let input = cx.new(|cx| {
            let mut i = TextInput::new("", cx);
            // 枠・地・余白はセルの側が描く（table_view.rs）。入力欄そのものには枠もフォーカスの輪も付けない
            //   （style.css 30 行の .cm-cell-input:focus { box-shadow: none }・767〜770 行。ブロックの左の帯も付けない）
            i.set_bare();
            i.set_masked(secret);
            // 表示中のセルと同じ幅で折り返す（行が 1 行に潰れない。Electron 版は 1 行の <input> だが、ユーザーの指摘でわざと
            //   違える。docs/PARITY.md）
            i.set_wrap();

            i.set_text(value.clone(), cx);
            // マウスで押したセルは、押した字の所にカーソルを置く（入力欄は、カーソルが見える所まで送るので、頭を押せば頭が
            //   見える）。Electron 版はいつも末尾（table.js 396 行）だが、長い値の頭を狙って押しても頭に置けなかったので
            //   わざと違える（2026-12-03 のユーザーの報告。docs/PARITY.md）。伏せ字のセルは、字の位置が見えないので末尾のまま
            if let Some(p) = caret.filter(|_| !secret) {
                let p = caret_in(&value, p);
                i.select_range(p..p, cx);
            }
            i
        });
        let submit = cx.subscribe_in(&input, window, |this, _, ev: &InputEvent, window, cx| {
            if *ev == InputEvent::Submitted {
                this.finish_cell_edit(true, After::Move(CellMove::Down), window, cx);
            }
        });
        // ほかの所をクリックしたら確定する
        let focus = input.read(cx).focus_handle(cx);
        let blur = cx.on_blur(&focus, window, |this, window, cx| {
            this.finish_cell_edit(true, After::Done, window, cx);
        });
        window.focus(&focus);
        self.completion = None;
        self.cell_edit = Some(CellEdit {
            start,
            row,
            col,
            initial: value,
            input,
            _subscriptions: vec![submit, blur],
        });
        cx.notify();
    }

    /// セルの編集を終える。`commit` なら値を書き、`after` に従って続けて編集する
    pub(super) fn finish_cell_edit(
        &mut self,
        commit: bool,
        after: After,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // 2 回目（入力欄が消えて blur が届いたときなど）は何もしない
        let Some(edit) = self.cell_edit.take() else {
            return;
        };
        // 編集欄へ戻す。ほかの所をクリックして確定したとき（入力欄からフォーカスが外れた後）は、
        // そのクリックした所のフォーカスを奪わない
        let input_focused = edit.input.read(cx).focus_handle(cx).is_focused(window);
        let back_to_editor = move |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
            if input_focused {
                window.focus(&this.focus_handle);
            }
            cx.notify();
        };
        let start = edit.start;
        match self.settle_cell_edit(edit, commit, after, cx) {
            // キーで移ったセルは、これまでどおり末尾
            Some((r, c)) => self.open_cell(start, r, c, None, window, cx),
            None => back_to_editor(self, window, cx),
        }
    }

    /// セルの編集の終わり方（確定・捨てる・窓の無い所から閉じる）のすべてが通る所。`commit` なら値を書き、続けて編集する
    /// セル（`after` の移る先・表の操作の後のセル）を返す。待たせた読み直しの印は、セルを変えたなら外し、変えずに
    /// 編集が終わったなら当てる（apply_reload_after_cell）。前は窓の無い所からの確定（閲覧専用の切り替え・Ctrl+W・
    /// アプリを閉じる）が別の道で、印を片付けず、後で別のセルを変えずにやめると、打った字を黙って消した
    fn settle_cell_edit(
        &mut self,
        edit: CellEdit,
        commit: bool,
        after: After,
        cx: &mut Context<Self>,
    ) -> Option<(usize, usize)> {
        let t = commit
            .then(|| table_edit::table_at(&self.lines, edit.start, 0))
            .flatten();
        let Some(mut t) = t else {
            self.apply_reload_after_cell(cx);
            return None;
        };
        let value = edit.input.read(cx).text().to_owned();
        let (rows, cols) = t.size();
        let changed = value != edit.initial;
        // カーソルを本文へ戻して終わる移り方（記号の表示の Tab・Enter・Shift+Enter と同じ所へ移る）
        let leave = match after {
            After::Exit => Some(Leave::Below),
            After::Move(CellMove::Down) if edit.row > 0 && edit.row + 1 == rows => {
                let mut left = t.clone();
                left.set_cell(edit.row, edit.col, &value);
                left.drop_empty_last_row().then_some(Leave::DropRow)
            }
            // 記号の表示では秘密の値が見えてしまうので、伏せたセルのある表では出ない（次の行へ移る）
            After::Move(CellMove::Next)
                if edit.row == 0
                    && edit.col + 1 == cols
                    && !table_edit::has_secret(&self.lines[t.lines.clone()]) =>
            {
                Some(Leave::OutsideHeader)
            }
            _ => None,
        };
        if let Some(leave) = leave {
            if changed {
                self.reload_after_cell = None;
                t.set_cell(edit.row, edit.col, &value);
            }
            let lines = t.lines.clone();
            match leave {
                Leave::Below => {
                    let text = changed.then(|| t.format(0, 0).text);
                    self.exit_table(lines, text.as_deref(), cx);
                }
                Leave::DropRow => {
                    t.drop_empty_last_row();
                    let text = t.format(0, 0).text;
                    self.exit_table(lines, Some(&text), cx);
                }
                // 値を変えていなければ、カーソルだけ動かす（表を整え直して未保存にしない）
                Leave::OutsideHeader => {
                    match table_edit::outside_of(&self.lines[lines.start].text) {
                        Some(at) if !changed => {
                            let start = self.buffer.line_range(lines.start).start;
                            self.move_to(start + at, false, cx);
                        }
                        _ => self.write_table(lines, t.caret_outside_header(), cx),
                    }
                }
            }
            // 本文を変えていなければ、待たせた読み直しを当てる（変えていれば、版が違うので当たらない）
            self.apply_reload_after_cell(cx);
            return None;
        }
        // 続けて編集するセル（行を足すかも）
        let target = match after {
            After::Move(mv) => table_edit::next_target(rows, cols, edit.row, edit.col, mv),
            _ => None,
        };
        let append = target.is_some_and(|(_, _, a)| a);
        let untouched = !changed && !append && !matches!(after, After::Op(_));
        let mut next = target.map(|(r, c, _)| (r, c));
        if !untouched {
            // セルを変えたので、ふつうの「未保存＋外で更新」（帯は残し、保存のときに上書きを確かめる）
            self.reload_after_cell = None;
            t.set_cell(edit.row, edit.col, &value);
            if append {
                t.push_row();
            }
            if let After::Op(op) = after {
                (t.row, t.col) = (edit.row, edit.col);
                next = t.apply_cell(op);
            }
            self.rewrite_table_keep_caret(&t, cx);
        }
        if next.is_none() {
            self.apply_reload_after_cell(cx);
        }
        next
    }

    /// セルの編集を変えずにやめた: セルの編集中だったために待たせた、ほかのアプリの書き換えを当てる（ユーザーの未保存の変更は
    /// 無いので、帯だけを残して古い本文を見せ続けない。何も変えていない人が「上書きする」で外の新しい中身を消さないように）
    /// 当てる前に、本文が印を付けたときの版から変わっていないかを確かめる（変わっていれば、当てずに帯のまま。印が古く残っても、
    /// 打った字を潰さないための二重の守り）
    fn apply_reload_after_cell(&mut self, cx: &mut Context<Self>) {
        if self.cell_edit.is_some() {
            return;
        }
        if let Some(v) = self.reload_after_cell.take()
            && self.buffer.version() == v
        {
            self.reload_outdated(cx);
        }
    }

    /// 表を書き直す。編集欄のカーソルは表の外のまま（表より後ろなら、変わった長さの分だけずらす）
    fn rewrite_table_keep_caret(&mut self, t: &table_edit::Table, cx: &mut Context<Self>) {
        let from = self.buffer.line_range(t.lines.start).start;
        let to = self.buffer.line_range(t.lines.end - 1).end;
        let f = t.format(0, 0);
        if self.buffer.text()[from..to] == f.text {
            return;
        }
        let delta = f.text.len() as isize - (to - from) as isize;
        let shift = |p: usize| {
            if p >= to {
                (p as isize + delta) as usize
            } else if p > from {
                from // 表の中にあれば（ふつうは無い）、表の先頭へ
            } else {
                p
            }
        };
        let after = Selection {
            anchor: shift(self.selection.anchor),
            head: shift(self.selection.head),
        };
        self.edit_with(from..to, &f.text, after, EditKind::Other, cx);
    }
}

/// 入力欄の値 `value` の中で、`p`（押した所から読んだ位置）に近い、字の境目の位置（値の長さを超えれば末尾）
fn caret_in(value: &str, p: usize) -> usize {
    let mut p = p.min(value.len());
    while !value.is_char_boundary(p) {
        p -= 1;
    }
    p
}

impl Editor {
    /// 編集しているセルの行の番号（描くときに、入力欄を出す行）
    pub(super) fn cell_edit_line(&self) -> Option<(usize, usize)> {
        let e = self.cell_edit.as_ref()?;
        let line = if e.row == 0 {
            e.start
        } else {
            e.start + e.row + 1
        };
        Some((line, e.col))
    }
}

#[cfg(test)]
mod tests {
    use super::caret_in;

    #[test]
    fn caret_stays_on_a_char_boundary_inside_the_value() {
        let v = "abcあいdef";
        assert_eq!(caret_in(v, 0), 0);
        assert_eq!(caret_in(v, 3), 3);
        // 「あ」の途中（4）は、その字の前（3）
        assert_eq!(caret_in(v, 4), 3);
        // 値より後ろは末尾
        assert_eq!(caret_in(v, 99), v.len());
        assert_eq!(caret_in("", 5), 0);
    }
}
