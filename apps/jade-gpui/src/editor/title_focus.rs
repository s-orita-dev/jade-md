//! 本文の 1 行目の Shift+Tab で、題の欄（app/render.rs の render_title_field）へ移る。
//! Electron 版では、本文の Shift+Tab は字下げを戻すだけで、題へは移れない。ユーザーの頼みで足した（2026-12-27）。
//! 題から本文へ戻るのは、Enter・↓。

use super::*;

impl Editor {
    /// Shift+Tab で、字下げを戻す代わりに題へ移る所か。戻す字下げ・前のセルがあれば、そちらが先
    pub(super) fn outdent_leaves_top(&self) -> bool {
        if self.has_extra() || self.marked.is_some() {
            return false;
        }
        let s = self.selection;
        // 表の行に Shift+Tab を押すと前のセルへ移るので、最初のセルだけ（表の中かは選択の先頭で決まるので、選択が
        //   1 行目に収まっているかも見る）
        if self.in_table() {
            return self.buffer.line_of(s.anchor) == 0 && self.at_first_cell_of_top_table();
        }
        // 見出しの列の外に文字を打っている間は、まだ表の行とみなされないが、見出しの最後のセルへ戻る（table_ops.rs の table_tab）
        if self.table_outside_here().is_some() {
            return false;
        }
        indent::leaves_top(self.buffer.text(), s.anchor, s.head)
    }

    /// 題の欄へ移り、カーソルを題の末尾に置く。題の欄が無い（書き留め窓・ヘルプ・プレビュー）・書き換えられないときは、
    /// 何もせず false（入力欄を描いていないので、フォーカスを移すとキーの行き先が無くなる）
    pub(super) fn focus_title(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        // 紙の頭を描いた編集欄だけが、頭の高さを持つ（page_head.rs）
        let has_head = self.head_h.get() > 0.;
        let fixed = self.readonly || crate::vpath::is_loose(&self.file);
        if !has_head || !crate::app::title_editable(fixed, self.locked, crate::share::is_sharing())
        {
            return false;
        }
        // 1 行目が長いと、題は上へ流れていることがある
        self.list_state.scroll_to(ListOffset {
            item_ix: 0,
            offset_in_item: px(0.),
        });
        self.title_input.update(cx, |i, cx| {
            let end = i.text().len();
            i.select_range(end..end, cx);
        });
        window.focus(&self.title_input.focus_handle(cx));
        cx.notify();
        true
    }
}
