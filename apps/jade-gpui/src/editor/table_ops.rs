//! 表の編集を編集欄につなぐ（キー・コマンドパレット・貼り付け）。表の操作そのものは table_edit.rs

use super::table_edit::{self, Formatted, Table, TableOp};
use super::*;
use crate::i18n::{n_, tr};
use crate::style::JadeStyled as _;

/// 作りかけの表に表の情報を付けた、描くための行の覚え（lines_to_draw）
pub(super) struct LooseLines {
    /// 元の行と本文の版・カーソル（行と、行の中の位置）
    of: Rc<Vec<DocLine>>,
    version: u64,
    caret: (usize, usize),
    drawn: Rc<Vec<DocLine>>,
}

impl Editor {
    /// 主のカーソルのある表（表の外・編集できないときは None）
    fn table_here(&self) -> Option<Table> {
        if self.readonly || self.locked {
            return None;
        }
        let head = self.selection.head;
        let line = self.buffer.line_of(head);
        let start = self.buffer.line_range(line).start;
        table_edit::table_at(&self.lines, line, head - start)
    }

    /// カーソルが、1 行目から始まる表の最初のセルにあるか（Shift+Tab で移る前のセルが無い）
    pub(super) fn at_first_cell_of_top_table(&self) -> bool {
        self.table_here()
            .is_some_and(|t| t.lines.start == 0 && (t.row, t.col) == (0, 0))
    }

    /// カーソルが表の中にあるか（コマンドパレットの表の操作を出すかに使う）
    pub fn in_table(&self) -> bool {
        self.table_here().is_some()
    }

    /// 表の行（`lines`）を書き直した文字にし、カーソルを置く。中身が同じならカーソルだけ動かす（未保存にしない）
    pub(super) fn write_table(
        &mut self,
        lines: Range<usize>,
        f: Formatted,
        cx: &mut Context<Self>,
    ) {
        let from = self.buffer.line_range(lines.start).start;
        let to = if lines.is_empty() {
            from
        } else {
            self.buffer.line_range(lines.end - 1).end
        };
        let caret = Selection::caret(from + f.caret);
        if self.buffer.text()[from..to] == f.text {
            self.extra.clear();
            self.selection = caret;
            self.reveal_caret();
            cx.notify();
            return;
        }
        self.edit_with(from..to, &f.text, caret, EditKind::Other, cx);
    }

    /// 見出しの行の列の外に打った文字で、列を足した表（当てはまらなければ None）
    pub(super) fn table_outside_here(&self) -> Option<Table> {
        if self.readonly || self.locked || self.has_extra() || !self.selection.is_empty() {
            return None;
        }
        let head = self.selection.head;
        let line = self.buffer.line_of(head);
        let start = self.buffer.line_range(line).start;
        table_edit::table_with_outside_cell(&self.lines, line, head - start)
    }

    /// 描く行。作りかけの表（見出しと区切りの行のセルの数が違う）があれば、表の行の情報を付けた写し（ふだんは今の行そのもの）
    pub(super) fn lines_to_draw(&mut self) -> Rc<Vec<DocLine>> {
        let head = self.selection.head;
        let line = self.buffer.line_of(head);
        let caret = (line, head - self.buffer.line_range(line).start);
        let version = self.buffer.version();
        // 写しは、本文とカーソルが同じ間は使い回す（スクロールのコマごとに全部の行を写さない）
        if let Some(d) = &self.loose_lines
            && d.version == version
            && d.caret == caret
            && Rc::ptr_eq(&d.of, &self.lines)
        {
            return d.drawn.clone();
        }
        self.loose_lines =
            table_edit::lines_with_loose_tables(&self.lines, caret).map(|drawn| LooseLines {
                of: self.lines.clone(),
                version,
                caret,
                drawn: Rc::new(drawn),
            });
        self.loose_lines
            .as_ref()
            .map_or_else(|| self.lines.clone(), |d| d.drawn.clone())
    }

    /// Tab / Shift+Tab: 表の中なら次 / 前のセルへ（最後のセルで Tab を押すと行を足す）。
    /// 見出しの行の列の外に文字を打って Tab なら、列を足してまた列の外へ。表の外なら false
    pub(super) fn table_tab(&mut self, forward: bool, cx: &mut Context<Self>) -> bool {
        let Some(t) = self.table_here() else {
            let Some(t) = self.table_outside_here() else {
                return false;
            };
            let lines = t.lines.clone();
            let f = if forward {
                t.caret_outside_header()
            } else {
                t.prev_cell()
            };
            self.write_table(lines, f, cx);
            return true;
        };
        let lines = t.lines.clone();
        let f = if forward {
            t.next_cell()
        } else {
            t.prev_cell()
        };
        self.write_table(lines, f, cx);
        true
    }

    /// Shift+Tab: 表の下の空の行（Enter・Shift+Enter で抜けた所）から、表の最後のセルへ戻る。当てはまらなければ false。
    /// 伏せたセルのある表は、値が見えないように、罫線付きの表示のままセルを編集する
    pub(super) fn table_back(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.readonly || self.locked || self.has_extra() || !self.selection.is_empty() {
            return false;
        }
        let line = self.buffer.line_of(self.selection.head);
        let Some((last, col, at)) = table_edit::last_cell_above(&self.lines, line) else {
            return false;
        };
        let secret = table_edit::table_at(&self.lines, last, 0)
            .is_some_and(|t| table_edit::has_secret(&self.lines[t.lines]));
        if secret {
            self.start_cell_edit(last, col, None, window, cx);
        } else {
            self.move_to(self.buffer.line_range(last).start + at, false, cx);
        }
        true
    }

    /// Enter: 表の中なら下の行の同じ列へ。一番下の行なら、表の下へ抜ける（空の行なら消す）。見出しの行の列の外に打った文字は、列にして 2 行目へ。
    /// 「| 項目 | 値 |」だけの行の末尾なら、区切りの行と空の行を足して表にする。どちらでもなければ false
    pub(super) fn table_enter(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.selection.is_empty() || self.has_extra() || self.readonly || self.locked {
            return false;
        }
        if let Some(mut t) = self.table_here().or_else(|| self.table_outside_here()) {
            let lines = t.lines.clone();
            // 区切りの行は、見出しの行と同じく 1 行目のデータの行へ（table_at は 1 行目のデータの行とみなす）
            let on_separator = self.buffer.line_of(self.selection.head) == lines.start + 1;
            if on_separator {
                t.row = 0;
            }
            if t.at_last_row() {
                t.drop_empty_last_row();
                let text = t.format(0, 0).text;
                self.exit_table(lines, Some(&text), cx);
                return true;
            }
            self.write_table(lines, t.next_row(), cx);
            return true;
        }
        let head = self.selection.head;
        let line_ix = self.buffer.line_of(head);
        let range = self.buffer.line_range(line_ix);
        let in_code = matches!(
            self.lines.get(line_ix).map(|l| &l.kind),
            Some(LineKind::Code | LineKind::Fence)
        );
        if head != range.end || in_code {
            return false;
        }
        let Some(f) = table_edit::header_enter(&self.buffer.text()[range]) else {
            return false;
        };
        self.write_table(line_ix..line_ix + 1, f, cx);
        true
    }

    /// Alt+↑↓: 表の中なら行を入れ替える（端・見出しでは何もしない）。表の外なら false
    pub(super) fn table_move_row(&mut self, down: bool, cx: &mut Context<Self>) -> bool {
        let Some(t) = self.table_here() else {
            return false;
        };
        let lines = t.lines.clone();
        if let Some(f) = t.move_row(down) {
            self.write_table(lines, f, cx);
        }
        true
    }

    /// 行・列の操作（Shift+Alt+矢印・Shift+Alt+F・コマンドパレット）。表の外なら false
    pub fn table_op(&mut self, op: TableOp, cx: &mut Context<Self>) -> bool {
        let Some(t) = self.table_here() else {
            return false;
        };
        let lines = t.lines.clone();
        if let Some(f) = t.apply(op) {
            self.write_table(lines, f, cx);
        }
        true
    }

    /// Esc: 表の中なら、表の直後の行へカーソルを出す（表は罫線付きの表示に戻る）。表が文末・表の外なら false
    pub(super) fn leave_table(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.selection.is_empty() {
            return false;
        }
        let Some(t) = self.table_here() else {
            return false;
        };
        if t.lines.end >= self.buffer.line_count() {
            return false;
        }
        self.move_to(self.buffer.line_range(t.lines.end).start, false, cx);
        true
    }

    /// Shift+Enter: 表を終えて、表の後ろの新しい行へ移る（表との間に空行を 1 行はさむ）。表の外なら false
    pub(super) fn exit_table_below(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(t) = self.table_here() else {
            return false;
        };
        self.exit_table(t.lines, None, cx);
        true
    }

    /// 表（`lines` の行）の下の新しい行へカーソルを移す。`rewritten` なら、表をその文字に書き直すのと合わせて 1 回で戻せる
    pub(super) fn exit_table(
        &mut self,
        lines: Range<usize>,
        rewritten: Option<&str>,
        cx: &mut Context<Self>,
    ) {
        let table =
            self.buffer.line_range(lines.start).start..self.buffer.line_range(lines.end - 1).end;
        let e = table_edit::exit_below(self.buffer.text(), table, rewritten);
        if e.range.is_empty() && e.text.is_empty() {
            self.move_to(e.caret, false, cx);
        } else {
            let caret = Selection::caret(e.caret);
            self.edit_with(e.range, &e.text, caret, EditKind::Other, cx);
        }
    }

    /// 貼り付け: Excel・スプレッドシートからコピーしたセル（タブ区切りで 2 行以上・同じ列数）なら表にして入れる。
    /// 表にしなければ false（ふだんの貼り付け）
    pub(super) fn paste_table(&mut self, text: &str, cx: &mut Context<Self>) -> bool {
        if !text.contains('\t') || self.has_extra() || self.table_here().is_some() {
            return false;
        }
        let line_ix = self.buffer.line_of(self.selection.head);
        if matches!(
            self.lines.get(line_ix).map(|l| &l.kind),
            Some(LineKind::Code | LineKind::Fence)
        ) {
            return false;
        }
        let rows = table_edit::parse_delimited(text, '\t');
        if !table_edit::is_grid(&rows) {
            return false;
        }
        self.insert_table(table_edit::table_text(rows, true), cx);
        true
    }

    /// カーソルの位置に表を入れる。カーソルの行が空ならその行に、文字があれば次の行に入れる。
    /// 前後に文字の行が続くときは空行を挟む（段落とくっつくと表にならないため）
    pub(super) fn insert_table(&mut self, f: Formatted, cx: &mut Context<Self>) {
        let line_ix = self.buffer.line_of(self.selection.head);
        let range = self.buffer.line_range(line_ix);
        let text_of = |l: usize| {
            self.buffer.text()[self.buffer.line_range(l)]
                .trim()
                .to_owned()
        };
        let empty = text_of(line_ix).is_empty();
        let prev_text = line_ix > 0 && !text_of(line_ix - 1).is_empty();
        let next_text = line_ix + 1 < self.buffer.line_count() && !text_of(line_ix + 1).is_empty();
        let before = match (empty, prev_text) {
            (true, true) => "\n",
            (true, false) => "",
            (false, _) => "\n\n",
        };
        let insert = format!("{before}{}{}", f.text, if next_text { "\n" } else { "" });
        let from = if empty { range.start } else { range.end };
        let caret = from + before.len() + f.caret;
        self.edit_with(
            from..range.end,
            &insert,
            Selection::caret(caret),
            EditKind::Other,
            cx,
        );
    }

    // ---------- /表 の大きさの選択 ----------

    /// `/表`: カーソルの下にマス目を出す（矢印キーかマウスで大きさを選び、Enter かクリックで入れる）
    pub(super) fn open_table_pick(&mut self, cx: &mut Context<Self>) {
        self.table_pick = Some((2, 2));
        cx.notify();
    }

    /// マス目の大きさを変える（列・データ行とも 1〜8）
    pub(super) fn table_pick_move(&mut self, dc: isize, dr: isize, cx: &mut Context<Self>) {
        if let Some((c, r)) = &mut self.table_pick {
            let clamp = |v: usize, d: isize| {
                (v as isize + d).clamp(1, table_edit::PICK_MAX as isize) as usize
            };
            *c = clamp(*c, dc);
            *r = clamp(*r, dr);
            cx.notify();
        }
    }

    /// 選んだ大きさの空の表を入れる（カーソルは見出しの最初のセル）
    pub(super) fn table_pick_enter(&mut self, cx: &mut Context<Self>) {
        if let Some((c, r)) = self.table_pick.take() {
            self.insert_table(table_edit::empty_table(c, r), cx);
        }
    }

    /// マス目を描く（出していなければ None）
    pub(super) fn render_table_pick(&self, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        let (cols, rows) = self.table_pick?;
        let caret = self.caret_bounds(self.selection.head)?;
        let max = table_edit::PICK_MAX;
        let mut grid = div().flex().flex_col().gap(px(2.));
        // 1 段目は見出しの行、2 段目からがデータ行
        for r in 0..=max {
            let mut line = div().flex().gap(px(2.));
            for c in 1..=max {
                let on = c <= cols && r <= rows;
                line = line.child(
                    div()
                        .id(("pick", r * 16 + c))
                        .size(px(14.))
                        .cursor_pointer()
                        .border_1()
                        .border_color(theme::border())
                        .when(on, |d| {
                            d.bg(theme::selected_bg()).border_color(theme::accent())
                        })
                        .when(r == 0 && on, |d| d.bg(theme::accent()))
                        .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                            if *hovered && this.table_pick.is_some() {
                                this.table_pick = Some((c, r.max(1)));
                                cx.notify();
                            }
                        }))
                        .on_click(cx.listener(|this, _, _, cx| this.table_pick_enter(cx))),
                );
            }
            grid = grid.child(line);
        }
        let menu = div()
            .key_context("TablePick")
            .occlude()
            .p_2()
            .flex()
            .flex_col()
            .gap_1()
            // 箱（.tbl-picker。style.css 872 行）: 地はパネルの色、角丸は浮く物の角丸、影は浮く物の影。
            .rounded(crate::shape::radius_lg())
            .border_1()
            .border_color(theme::border())
            .bg(theme::panel())
            .float_shadow()
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.table_pick = None;
                cx.notify();
            }))
            .child(grid)
            .child(
                div()
                    .text_xs()
                    .text_color(theme::muted())
                    .child(crate::i18n::tf!(
                        "{cols} 列 × {rows} 行（見出しを除く）",
                        cols = cols,
                        rows = rows
                    )),
            );
        let pos = point(caret.left(), caret.bottom() + px(2.));
        Some(deferred(anchored().position(pos).child(menu)).into_any_element())
    }

    // ---------- 表の右クリックのメニュー ----------

    /// 表の上で右クリック: そのセル（本文の位置 `offset`）にカーソルを置いて、表の操作のメニューを出す
    pub(super) fn open_table_menu(
        &mut self,
        offset: usize,
        pos: gpui::Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        if self.readonly || self.locked {
            return;
        }
        self.table_menu = Some((pos, offset));
        cx.notify();
    }

    pub(super) fn render_table_menu(&self, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        let (pos, offset) = self.table_menu?;
        use table_edit::TableOp as T;
        let items = table_menu_items();
        let mut menu = div()
            .min_w(px(260.))
            .occlude()
            .map(crate::shape::menu_box)
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.table_menu = None;
                cx.notify();
            }));
        for (i, item) in items.iter().enumerate() {
            menu = match item {
                None => menu.child(div().my_1().h(px(1.)).bg(theme::border())),
                Some((label, op)) => {
                    let op = *op;
                    let danger = matches!(op, T::DeleteRow | T::DeleteCol);
                    menu.child(
                        div()
                            .id(("table-menu", i))
                            .map(crate::shape::menu_row)
                            .when(danger, |d| d.text_color(theme::error()))
                            .child(tr(label))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.table_menu = None;
                                // そのセルにカーソルを置いてから操作する（Electron 版と同じ）
                                // 本文の中の字の境に収める（本文が変わるとメニューは閉じるが、二重に守る）
                                this.move_to(this.buffer.fit(offset), false, cx);
                                this.table_op(op, cx);
                                window.focus(&this.focus_handle);
                            })),
                    )
                }
            };
        }
        Some(deferred(anchored().position(pos).child(menu)).into_any_element())
    }

    /// 選んだ行（タブ・カンマ区切り）を表にする。表にできない形なら理由を返す
    pub fn selection_to_table(&mut self, cx: &mut Context<Self>) -> Result<(), String> {
        if self.readonly || self.locked {
            return Ok(());
        }
        let r = self.selection.range();
        let from = self.buffer.line_range(self.buffer.line_of(r.start)).start;
        let to = self.buffer.line_range(self.buffer.line_of(r.end)).end;
        let text = &self.buffer.text()[from..to];
        let sep = if text.contains('\t') { '\t' } else { ',' };
        let rows = table_edit::parse_delimited(text, sep);
        if r.is_empty() || !table_edit::is_grid(&rows) {
            return Err(
                tr("表にできる形ではありません（タブかカンマで区切った 2 行以上の文字を選んでください）")
                    .into(),
            );
        }
        let f = table_edit::table_text(rows, true);
        self.edit_with(
            from..to,
            &f.text,
            Selection::caret(from + f.caret),
            EditKind::Other,
            cx,
        );
        Ok(())
    }
}

/// 表の右クリックのメニューの項目（None は区切り）。E2E（editor/e2e.rs）も、これで項目の名前を読む
pub(super) fn table_menu_items() -> &'static [Option<(&'static str, TableOp)>] {
    use table_edit::Align as A;
    use table_edit::TableOp as T;
    const {
        &[
            Some((n_("上に行を追加  Shift+Alt+↑"), T::RowAbove)),
            Some((n_("下に行を追加  Shift+Alt+↓"), T::RowBelow)),
            Some((n_("左に列を追加  Shift+Alt+←"), T::ColLeft)),
            Some((n_("右に列を追加  Shift+Alt+→"), T::ColRight)),
            None,
            Some((n_("列を左へ移動"), T::ColMoveLeft)),
            Some((n_("列を右へ移動"), T::ColMoveRight)),
            Some((n_("この列で並べ替え（昇順・小さい順・あ→ん）"), T::SortAsc)),
            Some((n_("この列で並べ替え（降順・大きい順・ん→あ）"), T::SortDesc)),
            None,
            Some((n_("この行を削除"), T::DeleteRow)),
            Some((n_("この列を削除"), T::DeleteCol)),
            None,
            Some((n_("列の寄せ方: 指定なし"), T::Align(A::None))),
            Some((n_("列の寄せ方: 左寄せ"), T::Align(A::Left))),
            Some((n_("列の寄せ方: 中央"), T::Align(A::Center))),
            Some((n_("列の寄せ方: 右寄せ"), T::Align(A::Right))),
            Some((n_("表を整える（列の幅をそろえる）  Shift+Alt+F"), T::Format)),
        ]
    }
}
