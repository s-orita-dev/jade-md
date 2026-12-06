//! フォーカスを戻す先の決まり。
//!
//! 上に出る画面（app/share.rs の overlays! の表のもの。Ctrl+P の欄・取込・設定・履歴・確認の画面・名前の変更など）を
//! 閉じると、その中にあったフォーカスの行き先が無くなる。GPUI はフォーカスが無いとキーを窓の根に送るので、
//! JadeApp の中の操作（Ctrl+Shift+P・Ctrl+N など）が、クリックするまで動かない。
//! 画面ごとに戻すと戻し忘れが出るので、フォーカスが無くなったとき（GPUI の on_focus_lost）に 1 か所で戻す。
//! 閉じるときに行き先を自分で決める画面（Ctrl+P の Esc で検索欄へ、確認の画面は開く前の所へ）は、それが先に効く

use super::*;

/// フォーカスの置き場所
#[derive(Debug, PartialEq, Eq)]
pub(super) enum FocusPlace {
    /// 開いているメモの本文
    Editor,
    /// 上に出ている画面の中（その画面の入力欄・ボタン）
    Own,
    /// アプリの根元（字はどこにも入らず、アプリのキーだけが効く）
    Root,
}

/// フォーカスの置き場所。`modal` は上に出ている画面の名前（app/share.rs の overlays! の modals か、タグの名前の変更の rename）
pub(super) fn focus_place(modal: Option<&str>, has_doc: bool) -> FocusPlace {
    match modal {
        None if has_doc => FocusPlace::Editor,
        None => FocusPlace::Root,
        // 自分の入力欄・ボタンを持つ画面（確認の画面・履歴・設定・タグの名前の欄）
        Some("ask" | "history" | "settings" | "rename") => FocusPlace::Own,
        // 自分のフォーカスを持たない画面（取込・処理中の箱）と、これから足す画面は、根元に置く（編集欄には置かない）
        Some(_) => FocusPlace::Root,
    }
}

impl JadeApp {
    /// フォーカスを戻す: 開いているメモがあれば本文、無ければ（ホーム画面など）アプリ全体
    pub(super) fn refocus(&self, window: &mut Window, cx: &App) {
        // 上に画面が出ている間は本文へ戻さず、その画面の中かアプリ全体に置く（裏の編集欄に字が入らないように）
        match focus_place(self.top_modal(), self.doc.is_some()) {
            FocusPlace::Editor => match &self.doc {
                Some(doc) => window.focus(&doc.editor.focus_handle(cx)),
                None => window.focus(&self.focus_handle),
            },
            FocusPlace::Own => match self.top_modal().and_then(|m| self.modal_focus(m, cx)) {
                Some(h) => window.focus(&h),
                None => window.focus(&self.focus_handle),
            },
            FocusPlace::Root => window.focus(&self.focus_handle),
        }
    }

    /// サイドバーを描かないのに、検索の欄にフォーカスがあれば、本文（メモが無ければアプリ全体）へ戻す（R99）
    pub(super) fn leave_hidden_search(&self, window: &mut Window, cx: &App) {
        let sidebar_shown = self.sidebar_drawn();
        if !sidebar_shown && self.search.focus_handle(cx).is_focused(window) {
            self.refocus(window, cx);
        }
    }

    /// いちばん上に出ている画面（overlays! の modals か、タグの名前の変更の rename）
    pub(super) fn top_modal(&self) -> Option<&'static str> {
        self.shown_modal().or_else(|| {
            self.rename
                .as_ref()
                .is_some_and(|r| r.tag.is_some())
                .then_some("rename")
        })
    }

    /// 画面の中のフォーカス（focus_place が Own の画面）
    fn modal_focus(&self, modal: &str, cx: &App) -> Option<FocusHandle> {
        match modal {
            "ask" => self.ask.as_ref().map(|a| a.focus().clone()),
            "history" => self.history.as_ref().map(|h| h.focus.clone()),
            "settings" => self.settings.as_ref().map(|s| s.focus().clone()),
            "rename" => self.rename.as_ref().map(|r| r.input.focus_handle(cx)),
            _ => None,
        }
    }

    /// 描くたびに: 上に画面が出ている間は、フォーカスをその画面の中かアプリの根元に置く（裏の編集欄・一覧の検索欄に置かない）
    pub(super) fn modal_focus_frame(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(modal) = self.top_modal() else {
            return;
        };
        let inside = match focus_place(Some(modal), self.doc.is_some()) {
            FocusPlace::Own => {
                self.modal_focus(modal, cx)
                    .is_some_and(|h| h.contains_focused(window, cx))
                    // 設定の画面の欄（Tab で移る所）。押した直後・開いた直後でまだ描いていない欄（配色の名前の欄・足した行）も、
                    //   設定の中として扱う（app/settings.rs の TabStops に先に覚えている）
                    || self.settings.as_ref().is_some_and(|s| {
                        modal == "settings" && s.tab_stops().focused(window).is_some()
                    })
            }
            _ => self.focus_handle.is_focused(window),
        };
        if !inside {
            self.refocus(window, cx);
        }
    }

    /// 窓を開いたときに 1 回呼ぶ。フォーカスのある所が無くなったら、refocus で戻す
    pub fn restore_focus_when_lost(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.focus_lost =
            Some(cx.on_focus_lost(window, |this, window, cx| this.refocus(window, cx)));
    }
}

#[cfg(test)]
mod tests {
    use super::{FocusPlace, focus_place};
    use crate::app::share::MODALS;

    #[test]
    fn 上に画面が出ている間は編集欄にフォーカスを置かない() {
        // 取込の画面を出している間に打った字が、裏の編集欄に入っていた（画面がフォーカスを取っていない）。
        // overlays! の modals のすべてと、タグの名前の変更（rename）について、編集欄を返さないこと
        for m in MODALS.iter().copied().chain(["rename"]) {
            assert_ne!(focus_place(Some(m), true), FocusPlace::Editor, "{m}");
        }
        // 自分の入力欄・ボタンを持つ画面は、その中。持たない画面は、アプリの根元
        for m in ["ask", "history", "settings", "rename"] {
            assert_eq!(focus_place(Some(m), true), FocusPlace::Own, "{m}");
        }
        for m in ["import", "busy"] {
            assert_eq!(focus_place(Some(m), true), FocusPlace::Root, "{m}");
        }
        // 画面が無ければ、本文（メモが無ければ根元）
        assert_eq!(focus_place(None, true), FocusPlace::Editor);
        assert_eq!(focus_place(None, false), FocusPlace::Root);
    }

    #[test]
    fn フォーカスが無くなったら戻す仕組みを窓に付ける() {
        // 上に出ていた画面（Ctrl+P の欄・取込・設定など）が消えて、フォーカスのある所が無くなると、
        // キーは窓の根に届き、アプリの操作（Ctrl+Shift+P など）が動かない（取込を閉じた直後に Ctrl+Shift+P が効かなかった）。
        // 画面ごとに戻すのではなく、GPUI の on_focus_lost で 1 か所にまとめて戻す
        let focus = include_str!("focus.rs");
        let main = include_str!("../main.rs");
        assert!(
            focus.contains(&["cx.on_focus_lost", "(window,"].concat()),
            "on_focus_lost で戻していない"
        );
        assert!(
            main.contains("view.restore_focus_when_lost(window, cx)"),
            "窓を開いたときに、フォーカスを戻す仕組みを付けていない"
        );
    }
}
