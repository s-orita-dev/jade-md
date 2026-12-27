//! 共有モード（F5 で始め、もう一度 F5 で終える）。出典は Electron 版の `share.js`。
//! - サイドバー・タブの帯・情報パネル・もう一方のペインを隠す（ほかの顧客・案件のメモ名を映さないため）
//! - 開いている編集欄をすべて閲覧専用にする（伏せ字もカーソルで外れない）。終えたら元に戻す
//! - 範囲（始めたときのメモのフォルダとその下）の外のメモは、開かない・Ctrl+P の候補に出さない・プレビューしない
//!
//! 画面の配置の記憶（サイドバーの開閉など）は書き換えない。共有モードかどうかも覚えない（再起動すると、ふつうの画面に戻る）

use super::*;
use crate::i18n::{tf, tr};

/// 上に出る画面の欄（`JadeApp` の `Option` の欄）。共有を始めるときに、ここに挙げた欄を `None` にして閉じる。
///   ほかのメモ名・フォルダ名を含むことがあり、共有中に開いたままだと、画面共有に映り、そのまま操作できるため
///   （Electron 版は share.js 45 行で右クリックのメニューを閉じ、app.js 42 行でダイアログの間は F5 を止める）。
///   `JadeApp` に `Option` の欄を足したら、ここか `NOT_OVERLAYS` に入れる（入れ忘れはテストで落ちる）。
///   `modals` は、そのうち Electron 版で <dialog> にしているもの。出している間は、アプリのキーも止める（app/modal.rs）
macro_rules! overlays {
    (menus: $($f:ident),* $(,)?; modals: $($m:ident),* $(,)?) => {
        #[cfg(test)]
        const OVERLAYS: &[&str] = &[$(stringify!($f),)* $(stringify!($m)),*];
        /// `modals` の名前（上にあるものから。app/focus.rs・app/modal.rs のテストが総なめにする）
        #[cfg(test)]
        pub(super) const MODALS: &[&str] = &[$(stringify!($m)),*];
        impl JadeApp {
            /// 出している `modals` のうち、いちばん上のものの名前
            pub(super) fn shown_modal(&self) -> Option<&'static str> {
                $( if self.$m.is_some() { return Some(stringify!($m)); } )*
                None
            }

            fn close_overlays(&mut self) {
                $( self.$f = None; )*
                $( self.$m = None; )*
            }

            /// `modals` のどれかを出しているか
            pub(super) fn modal_shown(&self) -> bool {
                false $( || self.$m.is_some() )*
            }
        }
    };
}

// 確認の画面（ask）は、捨てると答えの受け手に取り消しとして届く（`Ok(0)` のときだけ実行する作り）
overlays!(
    menus:
    quick,
    memo_menu,
    move_menu,
    template_menu,
    folder_menu,
    blank_menu,
    // 名前の変更の欄（タグの名前の変更のときは確認の画面なので、app/modal.rs の modal_open がキーも止める）
    rename,
    tag_add,
    tab_menu,
    tag_menu,
    status_menu,
    ctx_sub,
    file_menu,
    pane_menu,
    tree_input;
    // 上にあるものから並べる（処理中の箱 → 確認の画面 → ほか。shown_modal がこの順に見る）
    modals:
    // 処理中の箱（busy.rs）。処理は裏で続き、終わったときに閉じる
    busy,
    ask,
    import,
    history,
    settings,
);

/// `JadeApp` の `Option` の欄のうち、上に出る画面ではないもの（共有を始めても閉じない）
#[cfg(test)]
const NOT_OVERLAYS: &[&str] = &[
    "vault",
    // 共有モード中の本文の倍率（画面ではなく、覚えておく値）
    "share_zoom",
    // 一覧で選んだファイル（画面ではなく行の印。範囲の外のファイルは一覧に出ないので、印も出ない）
    "picked_file",
    // 書いている途中に求められた終わり・書けなかった知らせ（write_jobs.rs・quit.rs）
    "pending_quit",
    "pending_report",
    // 「再読み込み」を押した後の、読み直しの終わりに出す知らせ（画面ではなく、覚えておく値。loading.rs）
    "reload_notice",
    // 見せてよいメモだけの Vault（共有の開始と終了で、rebuild_shown が作り直す）
    "shown_vault",
    "hidden_problems",
    "doc",
    // お知らせは、Electron 版と同じく閉じない（右下の小さい知らせ。「元に戻す」・お知らせのボタンは Vec の欄で、ここには載らない）
    "notice",
    "update_ready",
    "update_manual",
    "opened_root",
    "resident",
    "watcher",
    // pane_menu を「⋯」から出したときの、たたんだ物（画面ではなく pane_menu の中身の印。pane_menu を閉じれば使わない）
    "pane_more",
    // 絞り込むために押した行（検索が変わるまでの間だけ持つ。画面には出ない）
    "side_pressed",
    "fav_drop",
    "ui_path",
    "ui_roots",
    "other",
    "pane_ratio",
    "side_w",
    "side_drag",
    "pending_drafts",
    "window_rect",
    "side_hover",
    "pending_open",
    "auto_save",
    // 「#」の見出しの候補（読み込んだ中身から作ったもの。画面ではない）
    "heading_cache",
    // フォーカスを戻す仕組み（app/focus.rs。画面ではない）
    "focus_lost",
];

impl JadeApp {
    pub(super) fn toggle_share(&mut self, cx: &mut Context<Self>) {
        if crate::share::is_sharing() {
            self.stop_share(cx);
        } else {
            self.start_share(cx);
        }
    }

    fn start_share(&mut self, cx: &mut Context<Self>) {
        let scope = self.doc.as_ref().and_then(|d| {
            let e = d.editor.read(cx);
            if help::is_help(&e.file) {
                return None;
            }
            match self.memo_of(d) {
                Some(m) => Some(m.folder.clone()),
                // 画像のファイル・保存前の新しいメモは、置き場所のフォルダ
                None => Some(e.folder.clone()).filter(|f| !f.is_empty()),
            }
        });
        let Some(scope) = scope else {
            self.notify(tr("メモか画像を開いてから、共有モードを始めてください").into());
            cx.notify();
            return;
        };
        // 閉じる前に、後始末の要る画面の分を覚えておく（設定画面での読み直し・一覧の名前の欄）
        let rescan = self.settings.as_ref().is_some_and(|b| b.rescan);
        let had_tree_input = self.tree_input.is_some();
        self.close_overlays();
        if had_tree_input && let Some(vault) = self.vault.clone() {
            self.rebuild_tree(&vault);
        }
        // 共有を始める前から開いていた検索の欄（伏せ字の値が平文で入っていることがある）を閉じる（share.js 58 行）
        let editors: Vec<Entity<Editor>> =
            self.editors.values().map(|o| o.editor.clone()).collect();
        for e in &editors {
            e.update(cx, |e, cx| e.close_find(cx));
        }
        // 本文を編集できるか（設定は始めたときに読む。共有中に変わることはない）
        let edit_body = crate::prefs::get("shareEdit").is_some_and(|v| v.as_str() == Some("body"));
        crate::share::set_scope(Some(scope.clone()), edit_body);
        // 本文を共有モード用の倍率（既定 150%）で出す（share.js 44 行の applyZoom）
        self.apply_zoom(cx);
        // 入力候補とタグ・ステータスの集計も、範囲の中のメモだけにする
        self.rebuild_shown(cx);
        for e in editors {
            self.lock_for_share(&e, cx);
        }
        if rescan {
            self.start_loading(cx);
        }
        self.focus_doc = true;
        self.hide_loose_places();
        self.notify(tf!(
            "共有モードを始めました（F5 で終了）。表示するメモは「{scope}」の中だけです{edit}",
            scope = loose::folder_name(&scope),
            edit = if edit_body {
                tr("。本文は編集できます")
            } else {
                ""
            }
        ));
        cx.notify();
    }

    fn stop_share(&mut self, cx: &mut Context<Self>) {
        crate::share::set_scope(None, false);
        // ふだんの倍率に戻す
        self.apply_zoom(cx);
        self.rebuild_shown(cx);
        for e in std::mem::take(&mut self.share_locked) {
            e.update(cx, |e, cx| e.set_locked(false, cx));
        }
        // 共有中の読み直しでは、もう一方のペインを開き直していない（メモの番号が古いかもしれない）
        self.refresh_other_pane(cx);
        self.focus_doc = true;
        self.notify(tr("共有モードを終了しました").into());
        cx.notify();
    }

    /// 共有モードの間、編集欄を閲覧専用にする（もともと閲覧専用のものは、終えた後もそのまま）。
    /// 設定で「本文だけ編集できる」にしていれば、本文は閲覧専用にしない（タイトル・タグは `meta_locked_reason` が止める）
    pub(super) fn lock_for_share(&mut self, editor: &Entity<Editor>, cx: &mut Context<Self>) {
        if !crate::share::is_sharing() || crate::share::edit_body() || editor.read(cx).is_locked() {
            return;
        }
        editor.update(cx, |e, cx| e.set_locked(true, cx));
        self.share_locked.push(editor.clone());
    }

    /// 共有モード中に、範囲の外のメモを開こうとした（開かずに知らせる）
    pub(super) fn refuse_out_of_share(&mut self, folder: &str) -> bool {
        if crate::share::allows(folder) {
            return false;
        }
        self.notify(
            // Electron 版の nav.js 96 行と同じ文
            tr("共有範囲外のメモは、共有モード中は開けません（F5 で共有モードを終了します）")
                .into(),
        );
        true
    }
}

/// 共有モード中のキーの扱い
#[derive(Debug, PartialEq, Eq)]
enum ShareKey {
    /// 止める（本文の編集欄にも渡さない）
    Block,
    /// 代わりに Ctrl+P（見せる範囲のメモだけを候補に出す）を開く
    Quick,
}

/// 共有モード中に、キーで来たら止める操作の一覧（Electron 版 `app.js` の共有モードの分）。
/// キーの文字ではなく、キーに割り当てた操作で決める（同じ操作に別のキーを足しても止まる）
fn share_rule(action: &dyn gpui::Action) -> Option<ShareKey> {
    use std::any::{Any, TypeId};
    let rules = [
        // メモを作らない（Ctrl+N）
        (TypeId::of::<NewMemo>(), ShareKey::Block),
        // 閲覧専用を外させない（Ctrl+Shift+E）
        (TypeId::of::<ToggleLock>(), ShareKey::Block),
        // 設定の画面を出さない（Ctrl+,）
        (TypeId::of::<OpenSettings>(), ShareKey::Block),
        // ほかのメモ名が映るサイドバー・情報パネルを出さない（Ctrl+Shift+B / O。開閉の記憶も書き換えない）
        (TypeId::of::<ToggleSidebar>(), ShareKey::Block),
        (TypeId::of::<TogglePanel>(), ShareKey::Block),
        // 画面を分けない（Ctrl+\）
        (TypeId::of::<SplitRight>(), ShareKey::Block),
        // 一覧の検索（Ctrl+Shift+F・Ctrl+K）の代わりに、見せる範囲だけを候補に出す Ctrl+P
        (TypeId::of::<FocusSearch>(), ShareKey::Quick),
    ];
    let id = Any::type_id(action.as_any());
    rules.into_iter().find(|(t, _)| *t == id).map(|(_, r)| r)
}

impl JadeApp {
    /// 共有モード中のキーを、割り当ての操作が動く前に止める（`share_rule`）。
    /// GPUI はキーの割り当てを押したキーの受け手より先に動かすので、割り当ての前に呼ばれる横取りで止める
    pub(super) fn guard_keys_in_share(cx: &mut Context<Self>) {
        let this = cx.entity().downgrade();
        cx.intercept_keystrokes(move |event, window, cx| {
            if !crate::share::is_sharing() {
                return;
            }
            let keymap = cx.key_bindings();
            let (bindings, _) = keymap
                .borrow()
                .bindings_for_input(std::slice::from_ref(&event.keystroke), &event.context_stack);
            let Some(rule) = bindings.first().and_then(|b| share_rule(b.action())) else {
                return;
            };
            cx.stop_propagation();
            if rule == ShareKey::Quick {
                let _ = this.update(cx, |this, cx| this.open_quick(&OpenQuick, window, cx));
            }
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Keymap, Keystroke};

    /// アプリのキーの割り当てで、そのキーが共有モード中にどう扱われるか
    fn rule_of(key: &str) -> Option<ShareKey> {
        let keymap = Keymap::new(key_bindings());
        let (bindings, _) =
            keymap.bindings_for_input(&[Keystroke::parse(key).expect("キーの書き方")], &[]);
        bindings.first().and_then(|b| share_rule(b.action()))
    }

    /// `JadeApp` の `Option` の欄の名前（mod.rs の構造体の定義を読む）
    fn option_fields() -> Vec<String> {
        let src = include_str!("mod.rs");
        // 改行が CRLF でも読めるように、行で区切る
        src.lines()
            .skip_while(|l| l.trim_end() != "pub struct JadeApp {")
            .skip(1)
            .take_while(|l| l.trim_end() != "}")
            .filter_map(|l| {
                let (name, ty) = l.strip_prefix("    ")?.split_once(": ")?;
                (ty.starts_with("Option<") && !name.starts_with(['/', ' ']))
                    .then(|| name.to_owned())
            })
            .collect()
    }

    #[test]
    fn 上に出る画面は_modals_の順に上から描く() {
        // GPUI は後に描いたものを上に重ねる。mod.rs の render で、modals の下のもの（設定）ほど先に描く。
        //   確認の画面を設定より先に描いていて、設定を開いている間の確認（配色の削除など）を押せなかった
        let src = include_str!("mod.rs");
        let body = &src[src.find("fn render(&mut self").expect("render が無い")..];
        let at = |m: &str| {
            body.find(&format!("self.render_{m}("))
                .unwrap_or_else(|| panic!("mod.rs の render に render_{m} が無い"))
        };
        let order: Vec<_> = MODALS.iter().map(|m| (*m, at(m))).collect();
        for w in order.windows(2) {
            assert!(
                w[0].1 > w[1].1,
                "{} は {} より上に出すので、mod.rs の render で後に描く",
                w[0].0,
                w[1].0
            );
        }
    }

    #[test]
    fn 上に出る画面はすべて共有を始めるときに閉じる() {
        let fields = option_fields();
        assert!(fields.len() > 20, "欄を読めていない: {fields:?}");
        let unlisted: Vec<_> = fields
            .iter()
            .filter(|f| !OVERLAYS.contains(&f.as_str()) && !NOT_OVERLAYS.contains(&f.as_str()))
            .collect();
        assert!(
            unlisted.is_empty(),
            "共有を始めるときに閉じるか（overlays!）、閉じないか（NOT_OVERLAYS）が決まっていない欄: {unlisted:?}"
        );
        for f in OVERLAYS.iter().chain(NOT_OVERLAYS) {
            assert!(fields.iter().any(|x| x == f), "JadeApp に無い欄: {f}");
        }
    }

    #[test]
    fn 共有モード中に止めるキーの一覧() {
        // Electron 版 app.js の共有モードの分（Ctrl+N・Ctrl+Shift+E・Ctrl+Shift+B / O・Ctrl+\）と、設定（Ctrl+,）
        for key in [
            "ctrl-n",
            "ctrl-shift-e",
            "ctrl-,",
            "ctrl-shift-b",
            "ctrl-shift-o",
            "ctrl-\\",
        ] {
            assert_eq!(rule_of(key), Some(ShareKey::Block), "{key}");
        }
        // 一覧の検索は、Ctrl+P にする
        assert_eq!(rule_of("ctrl-shift-f"), Some(ShareKey::Quick));
        assert_eq!(rule_of("ctrl-k"), Some(ShareKey::Quick));
        // 見せる範囲の中で使えるもの（Ctrl+P・タブ・戻る / 進む・拡大・ヘルプ・共有モードの終了）は止めない
        for key in [
            "ctrl-p",
            "ctrl-shift-p",
            "ctrl-w",
            "ctrl-tab",
            "ctrl-1",
            "alt-left",
            "ctrl-=",
            "f1",
            "f5",
        ] {
            assert_eq!(rule_of(key), None, "{key}");
        }
    }
}
