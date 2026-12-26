//! 上に出す画面（確認の画面・設定・履歴・取込・タグの名前の変更）を出している間の、アプリのキーの扱い。
//! 出典は Electron 版 `app.js` 42 行「ダイアログ表示中は無効」。

use super::*;

/// 上に出す画面がある間の、キーに割り当てた操作の扱い
#[derive(Debug, PartialEq, Eq)]
enum ModalKey {
    /// 止める（裏のメモ・タブに効かせない）
    Block,
    /// 通す（上に出している画面そのものを閉じるキーなど）
    Pass,
}

/// 上に出ている画面で Esc を押したときの扱い（Electron 版の <dialog> は Esc で閉じる）
#[derive(Debug, PartialEq, Eq)]
pub(super) enum ModalEsc {
    /// 閉じる
    Close,
    /// 取り消しとして答える（確認の画面）
    Cancel,
    /// 閉じない（処理中の箱。処理が終わったときに閉じる）
    Keep,
}

/// 画面ごとの Esc の扱い（`modal` は overlays! の modals か、タグの名前の変更の rename）
pub(super) fn modal_escape(modal: &str) -> ModalEsc {
    match modal {
        "ask" => ModalEsc::Cancel,
        "import" | "history" | "settings" | "rename" => ModalEsc::Close,
        _ => ModalEsc::Keep,
    }
}

/// 操作ごとの扱い（表に無い操作は None。テストが、キーの割り当てのすべてが表にあることを確かめる）。
/// キーの文字ではなく、キーに割り当てた操作で決める（同じ操作に別のキーを足しても同じに扱う）
fn modal_rule(action: &dyn gpui::Action) -> Option<ModalKey> {
    use ModalKey::{Block, Pass};
    use std::any::{Any, TypeId};
    let rules = [
        // 上に出している画面そのものを閉じる・やめる Esc（それぞれの画面の中だけで効く）
        (TypeId::of::<CloseHistory>(), Pass),
        (TypeId::of::<CloseSettings>(), Pass),
        (TypeId::of::<CloseSelect>(), Pass),
        // 設定の画面の中の Tab・Shift+Tab（設定の画面の中だけで効く）
        (TypeId::of::<SettingsTabNext>(), Pass),
        (TypeId::of::<SettingsTabPrev>(), Pass),
        (TypeId::of::<CloseQuick>(), Pass),
        (TypeId::of::<CancelTagAdd>(), Pass),
        // ほかは、Electron 版と同じくすべて止める（タブ・ペイン・戻る進む・新規・保存・検索・パレット・拡大・ヘルプ・共有モードなど）
        (TypeId::of::<CreateFromQuick>(), Block),
        (TypeId::of::<FocusSearch>(), Block),
        (TypeId::of::<SelectNext>(), Block),
        (TypeId::of::<SelectPrev>(), Block),
        (TypeId::of::<NewMemo>(), Block),
        (TypeId::of::<OpenQuick>(), Block),
        (TypeId::of::<OpenPalette>(), Block),
        (TypeId::of::<ZoomIn>(), Block),
        (TypeId::of::<ZoomOut>(), Block),
        (TypeId::of::<ZoomReset>(), Block),
        (TypeId::of::<ToggleSidebar>(), Block),
        (TypeId::of::<TogglePanel>(), Block),
        (TypeId::of::<NavBack>(), Block),
        (TypeId::of::<NavForward>(), Block),
        (TypeId::of::<CloseTab>(), Block),
        (TypeId::of::<NextTab>(), Block),
        (TypeId::of::<PrevTab>(), Block),
        (TypeId::of::<Tab1>(), Block),
        (TypeId::of::<Tab2>(), Block),
        (TypeId::of::<Tab3>(), Block),
        (TypeId::of::<Tab4>(), Block),
        (TypeId::of::<Tab5>(), Block),
        (TypeId::of::<Tab6>(), Block),
        (TypeId::of::<Tab7>(), Block),
        (TypeId::of::<Tab8>(), Block),
        (TypeId::of::<TabLast>(), Block),
        (TypeId::of::<ToggleLock>(), Block),
        (TypeId::of::<CopyRich>(), Block),
        (TypeId::of::<SplitRight>(), Block),
        (TypeId::of::<PaneLeft>(), Block),
        (TypeId::of::<PaneRight>(), Block),
        (TypeId::of::<OpenSettings>(), Block),
        (TypeId::of::<OpenHelp>(), Block),
        (TypeId::of::<ToggleShare>(), Block),
        (TypeId::of::<FindInMemo>(), Block),
        (TypeId::of::<ReplaceInMemo>(), Block),
        (TypeId::of::<SaveMemo>(), Block),
    ];
    let id = Any::type_id(action.as_any());
    rules.into_iter().find(|(t, _)| *t == id).map(|(_, r)| r)
}

impl JadeApp {
    /// Esc で、自分では Esc を受けない上の画面を閉じる（取込の画面はフォーカスを持たない）。
    /// ほかの画面は自分で受ける: 確認の画面は on_key_down（ask.rs）、履歴・設定・タグの名前の欄は Esc の割り当て
    pub(super) fn close_modal_on_escape(&mut self) -> bool {
        match self.top_modal() {
            Some("import") if modal_escape("import") == ModalEsc::Close => {
                self.import = None;
                true
            }
            _ => false,
        }
    }

    /// 上に出す画面（Electron 版で <dialog> にしているもの）を出しているか
    /// （一覧は app/share.rs の overlays! の modals。共有を始めるときに閉じる一覧と同じ表）
    fn modal_open(&self) -> bool {
        // タグの名前の変更は、名前の変更の欄（rename）に確認の画面として出す（Electron 版の tagrename-dialog）
        self.modal_shown() || self.rename.as_ref().is_some_and(|r| r.tag.is_some())
    }

    /// 上に出す画面の間、アプリのキーを割り当ての操作が動く前に止める（`modal_rule`）。
    /// GPUI はキーの割り当てを、フォーカスのある所の key_down より先に動かすので、確認の画面の側では止められない
    pub(super) fn guard_keys_under_modal(cx: &mut Context<Self>) {
        let this = cx.entity().downgrade();
        cx.intercept_keystrokes(move |event, _window, cx| {
            if !this.upgrade().is_some_and(|a| a.read(cx).modal_open()) {
                return;
            }
            let keymap = cx.key_bindings();
            let (bindings, _) = keymap
                .borrow()
                .bindings_for_input(std::slice::from_ref(&event.keystroke), &event.context_stack);
            if bindings
                .first()
                .is_some_and(|b| modal_rule(b.action()) == Some(ModalKey::Block))
            {
                cx.stop_propagation();
            }
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{KeyContext, Keymap, Keystroke};

    /// アプリのキーの割り当てで、そのキーが上に出す画面の間にどう扱われるか（`context` はフォーカスのある所の文脈）
    fn rule_of(key: &str, context: &[&str]) -> Option<ModalKey> {
        let keymap = Keymap::new(key_bindings());
        let stack: Vec<KeyContext> = context
            .iter()
            .map(|c| KeyContext::parse(c).expect("文脈の書き方"))
            .collect();
        let (bindings, _) =
            keymap.bindings_for_input(&[Keystroke::parse(key).expect("キーの書き方")], &stack);
        bindings.first().and_then(|b| modal_rule(b.action()))
    }

    #[test]
    fn 上に出る画面はエスケープで閉じる() {
        // 取込の画面が Esc で閉じなかった（Electron 版の import-dialog は Esc で閉じる）
        assert_eq!(modal_escape("import"), ModalEsc::Close);
        assert_eq!(modal_escape("history"), ModalEsc::Close);
        assert_eq!(modal_escape("settings"), ModalEsc::Close);
        assert_eq!(modal_escape("rename"), ModalEsc::Close);
        // 確認の画面は取り消し、処理中の箱は閉じない
        assert_eq!(modal_escape("ask"), ModalEsc::Cancel);
        assert_eq!(modal_escape("busy"), ModalEsc::Keep);
        // overlays! の modals に画面を足したら、ここで扱いを決める（処理中の箱のほかは、閉じるか取り消す）
        for m in crate::app::share::MODALS {
            assert!(*m == "busy" || modal_escape(m) != ModalEsc::Keep, "{m}");
        }
    }

    #[test]
    fn キーの割り当てのすべてが表にある() {
        // 割り当てを足したら、上に出す画面の間に止めるかを決める
        for b in key_bindings() {
            assert!(
                modal_rule(b.action()).is_some(),
                "表に無い操作: {}",
                b.action().name()
            );
        }
    }

    #[test]
    fn 上に出す画面の間はアプリのキーを止める() {
        // レビュー 6 の 4: 確認の画面で Ctrl+Tab を押すと、裏のメモに本文のフォーカスが移り、続く Enter がそのメモに入った
        for key in [
            "ctrl-tab",
            "ctrl-shift-tab",
            "ctrl-1",
            "ctrl-9",
            "ctrl-w",
            "ctrl-n",
            "ctrl-s",
            "ctrl-p",
            "ctrl-shift-p",
            "ctrl-alt-left",
            "ctrl-alt-right",
            "alt-left",
            "alt-right",
            "ctrl-\\",
            "ctrl-shift-e",
            "ctrl-=",
            "f1",
            "f5",
        ] {
            assert_eq!(rule_of(key, &[]), Some(ModalKey::Block), "{key}");
        }
        // 設定の入力欄の上下で、裏の一覧の選択を動かさない
        assert_eq!(rule_of("down", &["TextInput"]), Some(ModalKey::Block));
    }

    #[test]
    fn 上に出している画面を閉じるキーは通す() {
        assert_eq!(rule_of("escape", &["HistoryBox"]), Some(ModalKey::Pass));
        assert_eq!(rule_of("escape", &["SettingsBox"]), Some(ModalKey::Pass));
        assert_eq!(
            rule_of("escape", &["SettingsBox", "TextInput"]),
            Some(ModalKey::Pass)
        );
    }
}
