//! 変数付きコピーの小さな窓（Electron 版の vars.js の askVars）。
//! コピーする文字に `{{変数}}` があれば、変数ごとの入力欄（選択肢があれば選ぶ札）と、埋めた結果の見本を出す。
//! Enter（「コピー」）で値を埋めてコピー、「変数のままコピー」でそのまま、Esc（「やめる」）で閉じる。Tab で次の欄へ。
//! パスワードなどの変数は入力を伏せ字にし、値を覚えない

use crate::i18n::{n_, tr};
use gpui::{Entity, Subscription};

use super::*;
use crate::style::JadeStyled;
use crate::vars::{self, Var};

pub(super) struct VarsDialog {
    text: String,
    vars: Vec<Var>,
    /// 選択肢の無い変数の入力欄（`vars` と同じ並び。選択肢のある変数は None）
    inputs: Vec<Option<Entity<TextInput>>>,
    /// 選択肢のある変数の、選んだ番号
    picked: Vec<usize>,
    /// 選択肢のある変数の欄のフォーカス（`vars` と同じ並び。入力欄の変数は None）。
    /// Tab で止まり、矢印で選び直せるようにする（Electron 版の <select> と同じ）
    choice_focus: Vec<Option<FocusHandle>>,
    _subscriptions: Vec<Subscription>,
}

/// 選択肢の `cur` 番目から `delta` だけ動かした番号（`len` 個。端では止まる）
fn step_choice(cur: usize, len: usize, delta: isize) -> usize {
    cur.saturating_add_signed(delta).min(len.saturating_sub(1))
}

/// 閉じ方
#[derive(Clone, Copy, PartialEq, Eq)]
enum Finish {
    /// 値を埋めてコピー
    Fill,
    /// 変数のままコピー
    Raw,
    /// やめる
    Cancel,
}

impl VarsDialog {
    /// 変数の値（入力欄の文字・選んだ選択肢）
    fn value(&self, i: usize, cx: &App) -> String {
        match &self.inputs[i] {
            Some(input) => input.read(cx).text().to_owned(),
            None => self.vars[i]
                .choices
                .get(self.picked[i])
                .cloned()
                .unwrap_or_default(),
        }
    }

    fn values(&self, cx: &App) -> Vec<(String, String)> {
        (0..self.vars.len())
            .map(|i| (self.vars[i].name.clone(), self.value(i, cx)))
            .collect()
    }
}

impl Editor {
    /// 文字をコピーする。`{{変数}}` があれば、値を聞く窓を出してから（Electron 版と同じ）
    pub(super) fn copy_with_vars(
        &mut self,
        text: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !vars::has_vars(&text) {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
            cx.emit(EditorEvent::Notice(tr("コピーしました").into()));
            return;
        }
        let list = vars::parse_vars(&text);
        let mut inputs = Vec::new();
        let mut picked = Vec::new();
        let mut choice_focus = Vec::new();
        let mut subs = Vec::new();
        for v in &list {
            let initial = Some(vars::remembered(&v.name))
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| v.default.clone());
            if v.choices.is_empty() {
                let secret = vars::is_secret(&v.name);
                let input = cx.new(|cx| {
                    let mut input =
                        TextInput::new(crate::i18n::tf!("{name} の値", name = v.name), cx);
                    input.set_masked(secret);
                    input.set_text(initial, cx);
                    input
                });
                subs.push(cx.subscribe_in(
                    &input,
                    window,
                    |this, _, ev: &InputEvent, window, cx| {
                        match ev {
                            InputEvent::Submitted => this.finish_vars(Finish::Fill, window, cx),
                            // 見本を描き直す
                            InputEvent::Changed(_) => cx.notify(),
                        }
                    },
                ));
                inputs.push(Some(input));
                picked.push(0);
                choice_focus.push(None);
            } else {
                inputs.push(None);
                picked.push(v.choices.iter().position(|c| *c == initial).unwrap_or(0));
                choice_focus.push(Some(cx.focus_handle()));
            }
        }
        // 未入力の欄があればそこから、すべて埋まっていれば最初の欄から（Enter だけでコピーできる）
        let first = inputs
            .iter()
            .flatten()
            .find(|i| i.read(cx).text().is_empty())
            .map(|i| i.focus_handle(cx))
            .or_else(|| {
                inputs
                    .iter()
                    .zip(&choice_focus)
                    .find_map(|(i, c)| i.as_ref().map(|i| i.focus_handle(cx)).or(c.clone()))
            });
        self.vars_dialog = Some(VarsDialog {
            text,
            vars: list,
            inputs,
            picked,
            choice_focus,
            _subscriptions: subs,
        });
        match first {
            Some(f) => window.focus(&f),
            None => window.focus(&self.focus_handle),
        }
        cx.notify();
    }

    fn finish_vars(&mut self, how: Finish, window: &mut Window, cx: &mut Context<Self>) {
        let Some(d) = self.vars_dialog.take() else {
            return;
        };
        let text = match how {
            Finish::Fill => {
                let values = d.values(cx);
                vars::remember(&values);
                cx.emit(EditorEvent::RememberUi);
                Some(vars::fill(
                    &d.text,
                    |n| {
                        values
                            .iter()
                            .find(|(k, _)| k == n)
                            .map(|(_, v)| v.clone())
                            .unwrap_or_default()
                    },
                    |_| false,
                ))
            }
            Finish::Raw => Some(d.text.clone()),
            Finish::Cancel => None,
        };
        if let Some(t) = text {
            cx.write_to_clipboard(ClipboardItem::new_string(t));
            cx.emit(EditorEvent::Notice(tr("コピーしました").into()));
        }
        window.focus(&self.focus_handle);
        cx.notify();
    }

    pub(super) fn on_vars_cancel(
        &mut self,
        _: &VarsCancel,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.finish_vars(Finish::Cancel, window, cx);
    }

    /// Tab・Shift+Tab: 次・前の欄へ（入力欄と選択肢の欄を、並びの順に回る）
    fn vars_focus_step(&mut self, step: isize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(d) = &self.vars_dialog else {
            return;
        };
        let fields: Vec<FocusHandle> = d
            .inputs
            .iter()
            .zip(&d.choice_focus)
            .filter_map(|(i, c)| i.as_ref().map(|i| i.focus_handle(cx)).or(c.clone()))
            .collect();
        if fields.is_empty() {
            return;
        }
        let cur = fields
            .iter()
            .position(|f| f.is_focused(window))
            .unwrap_or(0) as isize;
        let next = (cur + step).rem_euclid(fields.len() as isize) as usize;
        window.focus(&fields[next]);
    }

    /// 選択肢の欄でのキー: ←↑・→↓ で選び直し、Enter でコピーする
    fn vars_choice_key(
        &mut self,
        i: usize,
        ev: &gpui::KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let delta = match ev.keystroke.key.as_str() {
            "left" | "up" => -1,
            "right" | "down" => 1,
            "enter" => return self.finish_vars(Finish::Fill, window, cx),
            _ => return,
        };
        if let Some(d) = &mut self.vars_dialog {
            d.picked[i] = step_choice(d.picked[i], d.vars[i].choices.len(), delta);
            cx.stop_propagation();
            cx.notify();
        }
    }

    pub(super) fn on_vars_next(
        &mut self,
        _: &VarsNext,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.vars_focus_step(1, window, cx);
    }

    pub(super) fn on_vars_prev(
        &mut self,
        _: &VarsPrev,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.vars_focus_step(-1, window, cx);
    }

    pub(super) fn render_vars_dialog(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<gpui::AnyElement> {
        let d = self.vars_dialog.as_ref()?;
        let vp = window.viewport_size();
        let values = d.values(cx);
        let preview = vars::fill(
            &d.text,
            |n| {
                values
                    .iter()
                    .find(|(k, _)| k == n)
                    .map(|(_, v)| v.clone())
                    .unwrap_or_default()
            },
            vars::is_secret,
        );
        let button = |id: &'static str, label: &'static str, primary: bool| {
            div()
                .id(id)
                .px_3()
                .py_1()
                .rounded_sm()
                .cursor_pointer()
                .border_1()
                .border_color(if primary {
                    theme::accent()
                } else {
                    theme::border()
                })
                .when(primary, |b| b.text_color(theme::accent_text()))
                .hover(|s| s.bg(theme::hover_bg()))
                .child(label)
        };
        let rows = d.vars.iter().enumerate().map(|(i, v)| {
            let field: gpui::AnyElement = match &d.inputs[i] {
                // 値の欄は等幅（style.css 980 行）
                Some(input) => div()
                    .flex_1()
                    .min_w(px(0.))
                    .font_mono()
                    .px_1()
                    .rounded_sm()
                    .border_1()
                    .border_color(theme::border())
                    .child(input.clone())
                    .into_any_element(),
                // 選択肢は札で選ぶ。欄にフォーカスがあれば、枠を強調色にする
                None => div()
                    .flex_1()
                    .flex()
                    .flex_wrap()
                    .gap_1()
                    .p(px(2.))
                    .rounded_sm()
                    .border_1()
                    .border_color(gpui::transparent_black())
                    .when_some(d.choice_focus[i].as_ref(), |el, f| {
                        el.track_focus(f)
                            .key_context("VarsChoice")
                            .when(f.is_focused(window), |el| el.border_color(theme::accent()))
                            .on_key_down(cx.listener(
                                move |this, ev: &gpui::KeyDownEvent, window, cx| {
                                    this.vars_choice_key(i, ev, window, cx)
                                },
                            ))
                    })
                    .children(v.choices.iter().enumerate().map(|(c, label)| {
                        let on = d.picked[i] == c;
                        div()
                            .id(("var-choice", i * 1000 + c))
                            .px_2()
                            .rounded_sm()
                            .cursor_pointer()
                            .border_1()
                            .border_color(if on { theme::accent() } else { theme::border() })
                            .when(on, |b| {
                                b.text_color(theme::accent_text()).bg(theme::selected_bg())
                            })
                            .child(label.clone())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(d) = &mut this.vars_dialog {
                                    d.picked[i] = c;
                                    cx.notify();
                                }
                            }))
                    }))
                    .into_any_element(),
            };
            div()
                .flex()
                .items_center()
                .gap_2()
                // 変数の名前（style.css 979 行）: 幅 130px・等幅・--fs-sm
                .child(
                    div()
                        .flex_none()
                        .w(px(130.))
                        .font_mono()
                        .text_size(style::fs_sm())
                        .text_color(theme::muted())
                        .child(v.name.clone()),
                )
                .child(field)
        });
        // 中身（題・欄・見本・ボタン）。箱が窓より高くなると、箱の中でスクロールする（下の card）
        let head = crate::shape::current().head;
        let frame = head == crate::shape::Head::Line;
        let block = head == crate::shape::Head::Cut;
        // 見出しは Electron 版の index.html 288 行と同じ
        const TITLE: &str = n_("変数を入れてコピー");
        let body = div()
            .flex()
            .flex_col()
            .gap_2()
            // 余白: 窓枠は線の内側から 16px（題の下は 24px）、ほかは 16px 20px（style.css 888 行の dialog。shapes.css 315 行）
            .map(|d| {
                if frame {
                    d.pt(px(24.)).px(px(16.)).pb(px(16.))
                } else {
                    d.py(px(16.)).px(px(20.))
                }
            })
            // 題（dialog h2）。窓枠は線の上に乗せる（下の card）、帳面は上の端の幅いっぱいの黒い帯（ledger.rs）
            .map(|d| {
                if frame {
                    d
                } else if crate::ledger::on() {
                    d.child(crate::ledger::dialog_title(tr(TITLE), 16., 20.).mb(px(6.)))
                } else {
                    d.child(
                        div()
                            .text_size(style::fs_ui() + px(3.))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .child(tr(TITLE)),
                    )
                }
            })
            .children(rows)
            .child(
                div()
                    .text_xs()
                    .text_color(theme::muted())
                    .child(tr("コピーする文字")),
            )
            // コピーする文字の見本（#vars-preview。style.css 981 行）: 上 10px・下 4px、内側 8px 12px、
            // 高さは画面の 30% まで（超えたらスクロール）、等幅・--fs-sm・行の高さ 1.6、折り返す
            .child(crate::scrollbar::scroll_y(
                "vars-preview-sb",
                div()
                    .id("vars-preview")
                    .mt(px(6.))
                    .px(px(12.))
                    .py(px(8.))
                    .rounded(crate::shape::radius())
                    .bg(theme::code_bg())
                    .text_color(theme::code_text())
                    .font_mono()
                    .text_size(style::fs_sm())
                    .line_height(gpui::relative(1.6))
                    .max_h(vp.height * 0.3)
                    .overflow_y_scroll()
                    .child(preview),
                crate::scrollbar::Base::Main,
            ))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .items_center()
                    .gap_2()
                    // 説明（Electron 版の index.html 292 行の .dlg-foot .hint: 残りの幅・補助の色・小さい字）
                    .child(
                        div()
                            .flex_1()
                            // 狭いときは折り返す（指定が無いと 1 行のまま縮まず、箱の左端からはみ出した）
                            .min_w(px(0.))
                            .text_size(crate::style::fs_xs())
                            .text_color(theme::muted())
                            .child(tr("Enter: コピー　空欄の変数は {{名前}} のまま残ります")),
                    )
                    .child(
                        button("vars-cancel", tr("やめる（Esc）"), false).on_click(cx.listener(
                            |this, _, window, cx| this.finish_vars(Finish::Cancel, window, cx),
                        )),
                    )
                    .child(
                        button("vars-raw", tr("変数のままコピー"), false)
                            .tooltip(crate::tooltip::tip(tr(
                                "{{変数}} を埋めずに、そのままコピー",
                            )))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.finish_vars(Finish::Raw, window, cx)
                            })),
                    )
                    .child(
                        button("vars-ok", tr("コピー（Enter）"), true).on_click(cx.listener(
                            |this, _, window, cx| this.finish_vars(Finish::Fill, window, cx),
                        )),
                    ),
            );
        // 箱（Electron 版の #vars-dialog）: 地はパネルの色で箱の縁まで（style.css 888 行の dialog）。
        //   窓枠は、透明な 9px の枠の内側を中身にし、線の箱を縁から 8px 内に引いて、題をその上の線に乗せる（shapes.css 315〜331 行）。
        //   ブロックは枠の線を引かない（shapes.css 642 行）。ほかはテーマの線の色の 1px の枠
        // 箱は窓の高さまで。欄が多くて超えたら、中身をスクロールする（Electron 版は <dialog> の既定の max-height と overflow: auto）。
        //   地・線の箱・題はスクロールする中身の外に置くので、中身と一緒に流れず、見えている範囲を覆う
        let inset = if frame { 9. } else { 1. };
        let scroll = crate::scrollbar::scroll_y(
            "vars-dialog-sb",
            div()
                .id("vars-scroll")
                .max_h((dialog_max_h(vp.height) - px(inset * 2.)).max(px(0.)))
                .overflow_y_scroll()
                .child(body),
            crate::scrollbar::Base::Main,
        );
        // id は E2E が箱を測るため（tools/e2e）
        let card = div()
            .id("vars-dialog")
            .relative()
            .w(dialog_width(vp.width))
            .occlude()
            .bg(theme::panel())
            .text_color(theme::text())
            .text_size(px(13.))
            .float_shadow()
            .map(|d| {
                if frame {
                    d.rounded(px(crate::shape::FRAME_BOX_RADIUS)).p(px(inset))
                } else {
                    d.rounded(crate::shape::radius_lg())
                        .border_1()
                        .border_color(if block {
                            gpui::transparent_black().into()
                        } else {
                            theme::border()
                        })
                }
            })
            .child(scroll)
            .when(frame, |d| {
                d.child(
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
                // 題: 上の線（縁から 8px）に、真ん中が乗る高さ 16px の札（地で線を切る。app/rename.rs と同じ）
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .left(px(18.))
                        .h(px(16.))
                        .px(px(5.))
                        .flex()
                        .items_center()
                        .bg(theme::panel())
                        .text_size(style::fs_xs())
                        .child(tr(TITLE)),
                )
            });

        let root = div()
            .w(vp.width)
            .h(vp.height)
            .bg(theme::backdrop())
            .flex()
            .justify_center()
            // 箱の高さは中身の分（伸ばすと、窓の下端まで空の箱が伸びた）
            .items_start()
            .pt(px(DIALOG_TOP))
            .occlude()
            .child(card);
        Some(
            deferred(anchored().position(point(px(0.), px(0.))).child(root))
                .with_priority(2)
                .into_any_element(),
        )
    }
}

/// 窓の幅（#vars-dialog の width: min(640px, 92vw)。style.css 978 行）
fn dialog_width(viewport_w: Pixels) -> Pixels {
    px(640.).min(viewport_w * 0.92)
}

/// 箱の高さの上限: 窓の高さから、上の空き（DIALOG_TOP）と下の空き（16px）を引いた高さ
fn dialog_max_h(viewport_h: Pixels) -> Pixels {
    (viewport_h - px(DIALOG_TOP + 16.)).max(px(0.))
}

/// 箱の上の端の、窓の上からの距離
const DIALOG_TOP: f32 = 80.;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 箱は窓の高さから上下の空きを引いた高さまで() {
        assert_eq!(dialog_max_h(px(800.)), px(704.));
        assert_eq!(dialog_max_h(px(50.)), px(0.));
    }

    #[test]
    fn 窓の幅は_640px_か画面の_92_パーセント() {
        assert_eq!(dialog_width(px(1280.)), px(640.));
        assert_eq!(dialog_width(px(500.)), px(460.));
    }

    // Electron 版は選択肢を <select> で出すので、矢印で選び直せて、端では止まる
    #[test]
    fn 矢印で選択肢を選び直し端で止まる() {
        assert_eq!(step_choice(0, 3, 1), 1);
        assert_eq!(step_choice(2, 3, 1), 2);
        assert_eq!(step_choice(1, 3, -1), 0);
        assert_eq!(step_choice(0, 3, -1), 0);
    }
}
