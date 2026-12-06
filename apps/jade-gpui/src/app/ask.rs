//! 確認の画面（Electron 版の dialogs.js の choose・ask と style.css 888〜892・1168〜1170 行）。
//!
//! 前は OS の確認の窓（window.prompt。Windows の TaskDialog）を使っていた。その窓が開いている間に本体の窓へキーが
//! 届くと（呼び出しのキーで本体を前に出したときなど）、窓の側のメッセージの回し手と GPUI の両方が文字を作り、
//! その後の文字が 2 回ずつ入った（GPUI は WM_KEYDOWN を自分で TranslateMessage する。events.rs の translate_message）。
//! Electron 版と同じく、アプリの中の画面にして、OS の回し手を使わないようにした。

use super::*;
use crate::style::JadeStyled;
use futures::channel::oneshot;

/// 開いている確認の画面
pub(super) struct Ask {
    message: String,
    /// 題（Electron 版の dialogs.js 12 行の choose の title。空なら題を出さない）
    title: Option<String>,
    buttons: Vec<String>,
    /// 最初のボタンが元に戻せない操作（赤で示し、Enter では取り消しを押す）
    danger: bool,
    /// Enter で押すボタン（Tab・←→ で動かす）
    focused: usize,
    tx: Option<oneshot::Sender<usize>>,
    focus: FocusHandle,
    /// 開く前にフォーカスがあった所（答えたら戻す）
    prev: Option<FocusHandle>,
}

impl Ask {
    /// 確認の画面のフォーカス（app/focus.rs が、出ている間はここに置く）
    pub(super) fn focus(&self) -> &FocusHandle {
        &self.focus
    }
}

/// 確認の画面の題（形ごと。app/rename.rs のタグの名前の変更の題と同じ作り）
fn ask_title(text: &str, head: crate::shape::Head) -> AnyElement {
    match head {
        crate::shape::Head::Line => div()
            .absolute()
            .top_0()
            .left(px(18.))
            .h(px(16.))
            .px(px(5.))
            .flex()
            .items_center()
            .bg(theme::panel())
            .text_size(crate::style::fs_xs())
            .child(text.to_owned())
            .into_any_element(),
        crate::shape::Head::Cut => div()
            .mb(px(8.))
            .flex()
            .child(super::settings::cut_tag(
                text,
                theme::mix(theme::text(), theme::panel(), 26.0),
                crate::style::fs_ui() + px(3.),
                1.7,
                // ダイアログの題の太さは --weight-title（style.css 890 行）
                crate::style::weight_title(),
            ))
            .into_any_element(),
        // 帳面: 箱の余白（上 16px・左右 20px）を打ち消して、上の端の幅いっぱいに伸ばす
        _ if crate::ledger::on() => crate::ledger::dialog_title(text, 16., 20.)
            .mb(px(8.))
            .into_any_element(),
        _ => div()
            .mb(px(8.))
            .text_size(crate::style::fs_ui() + px(3.))
            .font_weight(FontWeight::SEMIBOLD)
            .child(text.to_owned())
            .into_any_element(),
    }
}

/// Enter で最初に押すボタン（Electron 版: 元に戻せない操作は、うっかり実行しないよう取り消し。ほかは主のボタン）
fn default_button(count: usize, danger: bool) -> usize {
    if danger { count.saturating_sub(1) } else { 0 }
}

/// Tab・←→ で、押すボタンを隣へ動かす（端で反対側へ回る）
fn step_button(focused: usize, count: usize, forward: bool) -> usize {
    if count == 0 {
        return 0;
    }
    if forward {
        (focused + 1) % count
    } else {
        (focused + count - 1) % count
    }
}

impl JadeApp {
    /// 確認の画面を出し、押したボタンの番号を返す（Esc・幕の外を押したときは最後のボタン＝取り消し）。
    /// `message` の改行はそのまま改行にする。`buttons` の最初が主のボタン、最後が取り消し
    pub(super) fn ask(
        &mut self,
        message: impl Into<String>,
        buttons: &[&str],
        danger: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> oneshot::Receiver<usize> {
        self.ask_titled(message, None, buttons, danger, window, cx)
    }

    /// 題のある確認の画面（Electron 版の choose(message, buttons, { title })。題は、形ごとの題の形で、文の上に出す）
    pub(super) fn ask_titled(
        &mut self,
        message: impl Into<String>,
        title: Option<String>,
        buttons: &[&str],
        danger: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> oneshot::Receiver<usize> {
        // 前の確認が開いたままなら、取り消しとして答えてから入れ替える
        if let Some(old) = self.ask.take() {
            answer(old, None, window);
        }
        // 本文の側の浮く物（補完・メニューなど）は閉じる。確認の上に残ると、ボタンを覆って押した点を受け取った（R191）
        let editors: Vec<_> = self.editors.values().map(|o| o.editor.clone()).collect();
        for e in editors {
            e.update(cx, |e, cx| e.close_popups(cx));
        }
        let (tx, rx) = oneshot::channel();
        let focus = cx.focus_handle();
        let prev = window.focused(cx);
        window.focus(&focus);
        self.ask = Some(Ask {
            message: message.into(),
            title: title.filter(|t| !t.is_empty()),

            buttons: buttons.iter().map(|b| b.to_string()).collect(),
            danger,
            focused: default_button(buttons.len(), danger),
            tx: Some(tx),
            focus,
            prev,
        });
        cx.notify();
        rx
    }

    /// 答える（`i` が None なら取り消し＝最後のボタン）
    fn answer_ask(&mut self, i: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(a) = self.ask.take() {
            answer(a, i, window);
            cx.notify();
        }
    }

    pub(super) fn render_ask(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let a = self.ask.as_ref()?;
        let head = crate::shape::current().head;
        let frame = head == crate::shape::Head::Line;
        let block = head == crate::shape::Head::Cut;
        let count = a.buttons.len();
        let ledger = theme::current().key == "ledger";
        let buttons = a.buttons.iter().enumerate().map(|(i, label)| {
            let primary = i == 0 && count > 1;
            let button = if primary {
                super::settings::primary_button(("ask-button", i), label.clone(), a.danger)
            } else {
                super::settings::button(("ask-button", i), label.clone())
            };
            button
                // E2E テストのときだけ、ボタンの枠を覚える（tools/e2e がクリックする）
                .when_some(super::e2e::target(|| format!("ask:{label}")), |d, t| {
                    d.relative().child(t)
                })
                // 帳面は、右下 2px にぼかさない灰色の影（themes.css 367 行）
                .when(ledger, |d| {
                    d.shadow(vec![gpui::BoxShadow {
                        color: gpui::rgb(0xc4c4c4).into(),
                        offset: gpui::point(px(2.), px(2.)),
                        // GPUI はぼかし 0 の影を描かないので、ほぼぼかさない 0.5px にする
                        blur_radius: px(0.5),
                        spread_radius: px(0.),
                    }])
                })
                // Enter で押すボタン（フォーカスの印。style.css 1173 行の outline: 2px solid var(--accent)・outline-offset: 1px）
                .when(i == a.focused, |d| {
                    d.relative().child(super::dialog_box::focus_ring())
                })
                .on_click(
                    cx.listener(move |this, _, window, cx| this.answer_ask(Some(i), window, cx)),
                )
        });
        let card = div()
            .id("ask")
            .key_context("AskDialog")
            .track_focus(&a.focus)
            .on_key_down(cx.listener(|this, ev: &gpui::KeyDownEvent, window, cx| {
                let Some(a) = &mut this.ask else {
                    return;
                };
                let k = &ev.keystroke;
                let count = a.buttons.len();
                match k.key.as_str() {
                    "enter" | "space" => {
                        let i = a.focused;
                        this.answer_ask(Some(i), window, cx);
                    }
                    "escape" => this.answer_ask(None, window, cx),
                    "tab" => {
                        a.focused = step_button(a.focused, count, !k.modifiers.shift);
                        cx.notify();
                    }
                    "right" | "left" => {
                        a.focused = step_button(a.focused, count, k.key == "right");
                        cx.notify();
                    }
                    _ => return,
                }
                cx.stop_propagation();
            }))
            .occlude()
            .relative()
            .w(px(480.))
            .max_w(gpui::relative(0.9))
            .flex()
            .flex_col()
            .bg(theme::panel())
            .text_color(theme::text())
            .text_size(crate::style::fs_ui())
            .float_shadow()
            .map(|d| {
                if frame {
                    // 窓枠: 透明な 9px の枠と 16px の余白。線の箱は縁から 8px 内に引く（shapes.css 315〜331 行）。
                    //   題があれば、上の線に乗せ、その下は 24px（app/rename.rs と同じ）
                    d.rounded(px(crate::shape::FRAME_BOX_RADIUS))
                        .p(px(9. + 16.))
                        .when(a.title.is_some(), |d| d.pt(px(9. + 24.)))
                        .child(
                            div()
                                .absolute()
                                .top(px(8.))
                                .left(px(8.))
                                .right(px(8.))
                                .bottom(px(8.))
                                .border_1()
                                .border_color(crate::shape::fr_rest())
                                .rounded(px(crate::shape::FRAME_BOX_RADIUS)),
                        )
                } else {
                    d.rounded(crate::shape::radius_lg())
                        .py(px(16.))
                        .px(px(20.))
                        .border_1()
                        .border_color(if block {
                            gpui::transparent_black().into()
                        } else {
                            theme::border()
                        })
                }
            })
            // 題（dialog > h2。dialogs.js 17 行）。窓枠は上の線に乗せる小さい文字、ブロックは斜めに切った札、
            //   帳面は上の端の幅いっぱいの黒い帯（themes.css 633〜644 行。ledger.rs）、ほかは大きい文字（style.css 890 行）
            .children(a.title.as_ref().map(|t| ask_title(t, head)))
            // 文（.ask-msg: 改行はそのまま、行の高さ 1.7）
            .child(
                div()
                    .id("ask-msg")
                    .mt(px(4.))
                    .mb(px(8.))
                    .line_height(gpui::relative(1.7))
                    .children(a.message.lines().map(|l| div().child(l.to_owned()))),
            )
            // ボタンの並び（.dlg-foot: 右寄せ、間 8px）。文の下 8px と上 12px の余白は重なって 12px になる（ブロックの縦の余白の相殺）
            .child(
                div()
                    .mt(px(12. - 8.))
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap(px(8.))
                    .children(buttons),
            );
        // 窓の真ん中に、暗い幕（--backdrop）の上に出す。幕を押したら取り消し（Electron 版は dialog の外を押しても閉じないが、
        // OS の窓のときと同じく、閉じられたら取り消しとして答える）
        // 設定「動き」: 箱は少し下から浮かび上がり、幕は薄い所から濃くなる（motion.css 51・52 行）
        Some(crate::motion::dialog(
            div()
                .id("ask-backdrop")
                .absolute()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(theme::backdrop())
                .occlude(),
            card,
            "ask-dialog",
        ))
    }
}

/// 答えを返し、開く前のフォーカスへ戻す
fn answer(mut a: Ask, i: Option<usize>, window: &mut Window) {
    let cancel = a.buttons.len().saturating_sub(1);
    if let Some(tx) = a.tx.take() {
        let _ = tx.send(i.unwrap_or(cancel));
    }
    if let Some(prev) = &a.prev {
        window.focus(prev);
    }
}

impl Ask {
    /// E2E テストの状態の書き出し（app/e2e）に渡す、文とボタンの名前
    pub(super) fn e2e_view(&self) -> (&str, &[String]) {
        (&self.message, &self.buttons)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 主のボタンを作っても落ちない（GPUI の hover は 1 つの要素に 2 回付けると debug 版で止まる。div.rs 670〜675 行）
    #[cfg(debug_assertions)]
    #[test]
    fn primary_button_builds_in_debug() {
        for danger in [false, true] {
            let _ = super::super::settings::primary_button("ask-test", "押す", danger);
        }
    }

    #[test]
    fn enter_presses_primary_unless_danger() {
        assert_eq!(default_button(2, false), 0);
        // 元に戻せない操作は、Enter で取り消し（Electron 版の choose）
        assert_eq!(default_button(2, true), 1);
        assert_eq!(default_button(3, true), 2);
    }

    #[test]
    fn tab_moves_and_wraps() {
        assert_eq!(step_button(0, 2, true), 1);
        assert_eq!(step_button(1, 2, true), 0);
        assert_eq!(step_button(0, 3, false), 2);
    }

    /// OS の確認の窓（window.prompt）を使わない。開いている間に本体の窓へキーが届くと、文字が 2 回ずつ入るため（このファイルの説明）
    #[test]
    fn no_os_prompt_in_sources() {
        // このテスト自身の行に当たらないよう、つないで作る
        let pat = ["window", ".prompt("].concat();
        let mut found = Vec::new();
        let mut dirs = vec![std::path::PathBuf::from(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src"
        ))];
        while let Some(dir) = dirs.pop() {
            for entry in std::fs::read_dir(&dir).expect("src を読める") {
                let path = entry.expect("項目を読める").path();
                if path.is_dir() {
                    dirs.push(path);
                } else if path.extension().is_some_and(|e| e == "rs") {
                    let text = std::fs::read_to_string(&path).expect("読める");
                    for (i, line) in text.lines().enumerate() {
                        let code = line.split("//").next().unwrap_or("");
                        if code.contains(&pat) {
                            found.push(format!("{}:{}", path.display(), i + 1));
                        }
                    }
                }
            }
        }
        assert!(
            found.is_empty(),
            "OS の確認の窓の代わりに JadeApp::ask を使う: {found:#?}"
        );
    }
}
