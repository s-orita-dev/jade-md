//! 書式の色の色選び（設定 → 外観 → 書式の色の、色の四角を押すと出る箱）。
//! Electron 版の `<input type="color">` を押すと出る Chromium の色選びと同じく、アプリの中の小さな箱にする
//! （OS の色の画面はテーマと見た目が合わず、出ている間はアプリが止まるため）。
//! 中身: 彩度と明るさの四角（ドラッグ）・今の色の丸と色相の帯（ドラッグ）・`#rrggbb` の欄。
//! 動かしている間も本文の色をすぐ変える（Electron 版の input イベント）。外をクリック・Esc で閉じる。
//! Chromium の箱にあるスポイトと、R・G・B / HSL の欄の切り替えは無い（`#rrggbb` の欄だけ）

use std::cell::Cell;
use std::rc::Rc;

use super::*;
use crate::color::{Format, Hsv, format_fields, from_hsv, parse_fields, to_hsv};
use crate::i18n::tr;
use gpui::{
    Bounds, MouseDownEvent, MouseMoveEvent, MouseUpEvent, linear_color_stop, linear_gradient,
};

/// 箱の幅と、彩度と明るさの四角の高さ（Chromium の色選びと同じ大きさ。.audit/electron-color.png）
const BOX_W: f32 = 232.;
const SV_H: f32 = 136.;
const HUE_H: f32 = 12.;

/// ドラッグしている所
#[derive(Clone, Copy, PartialEq)]
enum Part {
    Sv,
    Hue,
}

/// 開いている色の箱
pub(super) struct ColorBox {
    /// 書式の色の項目（MD_KEYS のキー）と、開いたときのテーマ（途中でテーマを変えても、そのテーマの色にする）
    key: &'static str,
    theme: String,
    hsv: Hsv,
    /// 箱の左上の位置（窓の中。色の四角の左下）
    pos: Point<Pixels>,
    /// 値の欄（HEX は 1 つ目だけを使う）と、その形
    inputs: [Entity<TextInput>; 3],
    _subs: Vec<Subscription>,
    format: Format,
    drag: Option<Part>,
    sv_bounds: Rc<Cell<Bounds<Pixels>>>,
    hue_bounds: Rc<Cell<Bounds<Pixels>>>,
}

impl JadeApp {
    /// 色の箱を開く（`initial` は 0xRRGGBB、`pos` は箱の左上）
    pub(super) fn open_color_box(
        &mut self,
        key: &'static str,
        initial: u32,
        pos: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let inputs = [0, 1, 2].map(|_| cx.new(|cx| TextInput::new("", cx)));
        // 打った値は外から入る値なので、その形で読めて範囲の中のときだけ使う（途中の値は無視する）
        let subs = inputs
            .iter()
            .map(|input| {
                cx.subscribe_in(input, window, |this, _, e: &InputEvent, _, cx| {
                    if let InputEvent::Changed(_) = e {
                        this.color_fields_changed(cx);
                    }
                })
            })
            .collect();
        let b = ColorBox {
            key,
            theme: crate::prefs::theme_key(),
            hsv: to_hsv(initial),
            pos,
            inputs,
            _subs: subs,
            format: Format::Hex,
            drag: None,
            sv_bounds: Rc::default(),
            hue_bounds: Rc::default(),
        };
        self.set_color_box(Some(b));
        self.sync_color_fields(cx);
        cx.notify();
    }

    /// 値の欄の文字を、箱の色にそろえる
    fn sync_color_fields(&mut self, cx: &mut Context<Self>) {
        let Some(b) = self.color_box_mut() else {
            return;
        };
        let texts = format_fields(b.format, from_hsv(b.hsv));
        let inputs = b.inputs.clone();
        for (input, text) in inputs.iter().zip(texts) {
            if input.read(cx).text() != text {
                input.update(cx, |i, cx| i.set_text(text, cx));
            }
        }
    }

    /// 値の欄に打った: 読めれば箱の色にする
    fn color_fields_changed(&mut self, cx: &mut Context<Self>) {
        let Some(b) = self.color_box_mut() else {
            return;
        };
        let texts: Vec<String> = b
            .inputs
            .iter()
            .take(b.format.labels().len())
            .map(|i| i.read(cx).text().to_owned())
            .collect();
        // 箱の中から書き換えた文字（今の色を表す文字）なら何もしない。知らせは書き換えの後で届くので、文字で見分ける
        if texts == format_fields(b.format, from_hsv(b.hsv)) {
            return;
        }
        let fields: Vec<&str> = texts.iter().map(String::as_str).collect();
        let Some(rgb) = parse_fields(b.format, &fields) else {
            return;
        };
        // 同じ色なら、色相を保つために何もしない
        if from_hsv(b.hsv) == rgb {
            return;
        }
        b.hsv = to_hsv(rgb);
        self.apply_color_box(true, cx);
    }

    /// ⇕: 値の欄の形を HEX → R・G・B → H・S・L と切り替える
    fn next_color_format(&mut self, cx: &mut Context<Self>) {
        if let Some(b) = self.color_box_mut() {
            b.format = b.format.next();
        }
        self.sync_color_fields(cx);
        cx.notify();
    }

    /// 色の箱を閉じる（開いていれば true）
    pub(super) fn close_color_box(&mut self, cx: &mut Context<Self>) -> bool {
        if self.color_box_mut().is_none() {
            return false;
        }
        self.set_color_box(None);
        self.save_ui(cx);
        cx.notify();
        true
    }

    /// 箱の色を書式の色に入れ、本文の色を変える（`save` なら覚える。ドラッグの途中は覚えない）
    fn apply_color_box(&mut self, save: bool, cx: &mut Context<Self>) {
        let Some(b) = self.color_box_mut() else {
            return;
        };
        let rgb = from_hsv(b.hsv);
        let (theme, key) = (b.theme.clone(), b.key);
        crate::prefs::set_md_color(&theme, key, Some(rgb));
        // ドラッグで変えたときは欄の文字も変える（打っている最中の欄は書き換えない）
        if !save {
            self.sync_color_fields(cx);
        }
        super::settings::activate_theme();
        if save {
            self.save_ui(cx);
        }
        self.redraw_editors(cx);
        cx.notify();
    }

    /// ドラッグの位置から色を決める
    fn drag_color_box(&mut self, part: Part, at: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(b) = self.color_box_mut() else {
            return;
        };
        let bounds = match part {
            Part::Sv => b.sv_bounds.get(),
            Part::Hue => b.hue_bounds.get(),
        };
        let fx = ratio(at.x - bounds.origin.x, bounds.size.width);
        match part {
            Part::Sv => {
                b.hsv.s = fx;
                b.hsv.v = 1. - ratio(at.y - bounds.origin.y, bounds.size.height);
            }
            // 360 にすると 0 と同じ赤になる。右の端も赤として見せる
            Part::Hue => b.hsv.h = fx * 359.9,
        }
        self.apply_color_box(false, cx);
    }

    /// 色の箱（設定画面の上に重ねる）
    pub(super) fn render_color_box(&self, b: &ColorBox, cx: &mut Context<Self>) -> AnyElement {
        let hsv = b.hsv;
        let rgb = from_hsv(hsv);
        let hue = gpui::rgb(from_hsv(Hsv {
            h: hsv.h,
            s: 1.,
            v: 1.,
        }));
        let white = gpui::white();
        let black = gpui::black();
        let clear = |c: gpui::Hsla| gpui::Hsla { a: 0., ..c };
        // 彩度と明るさの四角: 色相の地に、左から白、上から黒を重ねる
        let sv_cell = b.sv_bounds.clone();
        let sv = div()
            .id("color-sv")
            .relative()
            .w(px(BOX_W))
            .h(px(SV_H))
            .bg(hue)
            .cursor_crosshair()
            .child(div().absolute().size_full().bg(linear_gradient(
                90.,
                linear_color_stop(white, 0.),
                linear_color_stop(clear(white), 1.),
            )))
            .child(div().absolute().size_full().bg(linear_gradient(
                180.,
                linear_color_stop(clear(black), 0.),
                linear_color_stop(black, 1.),
            )))
            .child(knob(
                px(hsv.s * BOX_W - 6.),
                px((1. - hsv.v) * SV_H - 6.),
                12.,
                gpui::rgb(rgb),
            ))
            .child(bounds_of(sv_cell))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                    if let Some(b) = this.color_box_mut() {
                        b.drag = Some(Part::Sv);
                    }
                    this.drag_color_box(Part::Sv, ev.position, cx);
                }),
            );
        // 色相の帯（赤→黄→緑→水→青→紫→赤。GPUI の線の色の移り変わりは 2 色までなので、6 つに分けて並べる）
        const STOPS: [u32; 7] = [
            0xff0000, 0xffff00, 0x00ff00, 0x00ffff, 0x0000ff, 0xff00ff, 0xff0000,
        ];
        let hue_w = BOX_W - 24. - 32. - 12.;
        let hue_bar = div()
            .id("color-hue")
            .relative()
            .w(px(hue_w))
            .h(px(HUE_H))
            .flex()
            .cursor_pointer()
            .children(STOPS.windows(2).map(|p| {
                div().flex_1().h_full().bg(linear_gradient(
                    90.,
                    linear_color_stop(gpui::rgb(p[0]), 0.),
                    linear_color_stop(gpui::rgb(p[1]), 1.),
                ))
            }))
            .child(knob(
                px(hsv.h / 360. * hue_w - 8.),
                px(HUE_H / 2. - 8.),
                16.,
                hue,
            ))
            .child(bounds_of(b.hue_bounds.clone()))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                    if let Some(b) = this.color_box_mut() {
                        b.drag = Some(Part::Hue);
                    }
                    this.drag_color_box(Part::Hue, ev.position, cx);
                }),
            );
        let weak = cx.weak_entity();
        // ドラッグは箱の外まで追う（窓のマウスの動きを受ける）。離したら覚える
        let tracker = gpui::canvas(
            |_, _, _| (),
            move |_, _, window, _| {
                let w = weak.clone();
                window.on_mouse_event(move |ev: &MouseMoveEvent, phase, _, cx| {
                    if phase != DispatchPhase::Bubble
                        || ev.pressed_button != Some(MouseButton::Left)
                    {
                        return;
                    }
                    let _ = w.update(cx, |this, cx| {
                        if let Some(part) = this.color_box_mut().and_then(|b| b.drag) {
                            this.drag_color_box(part, ev.position, cx);
                        }
                    });
                });
                let w = weak.clone();
                window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                    if phase != DispatchPhase::Bubble {
                        return;
                    }
                    let _ = w.update(cx, |this, cx| {
                        if let Some(b) = this.color_box_mut().filter(|b| b.drag.is_some()) {
                            b.drag = None;
                            this.save_ui(cx);
                        }
                    });
                });
            },
        )
        .absolute()
        .size_0();
        let panel = div()
            .id("color-box")
            .occlude()
            .w(px(BOX_W + 2.))
            .flex()
            .flex_col()
            .bg(theme::panel())
            .border_1()
            .border_color(theme::border())
            .text_size(crate::style::fs_sm())
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                // ドラッグを箱の外で離したときは閉じない
                if this.color_box_mut().is_some_and(|b| b.drag.is_none()) {
                    this.close_color_box(cx);
                }
            }))
            .child(tracker)
            .child(sv)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .px(px(12.))
                    .pt(px(12.))
                    .child(
                        div()
                            .flex_none()
                            .size(px(32.))
                            .rounded_full()
                            .bg(gpui::rgb(rgb)),
                    )
                    .child(hue_bar),
            )
            .child(
                div()
                    .flex()
                    .px(px(12.))
                    .py(px(10.))
                    .child(self.render_color_fields(b, cx)),
            );
        deferred(anchored().position(b.pos).child(panel)).into_any_element()
    }
}

impl JadeApp {
    /// 値の欄（形ごとに 1 つか 3 つ。下に名前）と、形を切り替える ⇕（Chromium の色選びと同じ並び）
    fn render_color_fields(&self, b: &ColorBox, cx: &mut Context<Self>) -> impl IntoElement {
        let labels = b.format.labels();
        let w = if labels.len() == 1 { 150. } else { 54. };
        div()
            .w_full()
            .flex()
            .items_end()
            .justify_center()
            .gap(px(8.))
            .children(b.inputs.iter().zip(labels).map(|(input, label)| {
                div()
                    .w(px(w))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(4.))
                    .child(
                        div()
                            .w_full()
                            .child(input.clone())
                            // E2E テストのときだけ、値の欄を名前（HEX など）で覚える（tools/e2e/cases/settings.test.mjs）
                            .when_some(
                                super::e2e::target(|| format!("color-field:{label}")),
                                |d, t| d.relative().child(t),
                            ),
                    )
                    .child(div().text_color(theme::muted()).child(*label))
            }))
            .child(
                div()
                    .id("color-format")
                    .mb(px(2.))
                    .px(px(4.))
                    .cursor_pointer()
                    .text_color(theme::muted())
                    .hover(|s| s.text_color(theme::text()))
                    .tooltip(crate::tooltip::tip(tr(
                        "値の形を切り替える（HEX・R G B・H S L）",
                    )))
                    .child("⇕")
                    .on_click(cx.listener(|this, _, _, cx| this.next_color_format(cx))),
            )
    }
}

/// 0〜1 に収めた割合
fn ratio(x: Pixels, w: Pixels) -> f32 {
    if w <= px(0.) {
        return 0.;
    }
    (f32::from(x) / f32::from(w)).clamp(0., 1.)
}

/// つまみ（白い縁の丸。中は今の色）
fn knob(left: Pixels, top: Pixels, size: f32, fill: gpui::Rgba) -> gpui::Div {
    div()
        .absolute()
        .left(left)
        .top(top)
        .size(px(size))
        .rounded_full()
        .border_2()
        .border_color(gpui::white())
        .shadow_sm()
        .bg(fill)
}

/// 置かれた場所の大きさを `cell` に書く（ドラッグの位置を割合にするため）
pub(super) fn bounds_of(cell: Rc<Cell<Bounds<Pixels>>>) -> impl IntoElement {
    gpui::canvas(move |bounds, _, _| cell.set(bounds), |_, _, _, _| ())
        .absolute()
        // 位置が無いと、親の余白の内側から始まり、余白の分だけずれる
        .top_0()
        .left_0()
        .size_full()
}

impl ColorBox {
    /// 値の欄のうち、フォーカスのあるものの位置（E2E の状態の出口 app/e2e/areas/settings.rs が読む）
    pub(super) fn e2e_focused_field(&self, window: &Window, cx: &App) -> Option<usize> {
        self.inputs
            .iter()
            .position(|i| i.focus_handle(cx).is_focused(window))
    }

    /// Tab・Shift+Tab: 出している値の欄（HEX は 1 つ、R G B・H S L は 3 つ）の中を回る（設定の画面の Tab。app/settings.rs）
    pub(super) fn cycle_focus(&self, back: bool, window: &mut Window, cx: &App) {
        let n = self.format.labels().len();
        let at = self.e2e_focused_field(window, cx).filter(|&i| i < n);
        let to = match (at, back) {
            (Some(i), false) => (i + 1) % n,
            (Some(i), true) => (i + n - 1) % n,
            (None, _) => 0,
        };
        window.focus(&self.inputs[to].focus_handle(cx));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ratio_clamps() {
        assert_eq!(ratio(px(50.), px(100.)), 0.5);
        assert_eq!(ratio(px(-5.), px(100.)), 0.);
        assert_eq!(ratio(px(150.), px(100.)), 1.);
        assert_eq!(ratio(px(5.), px(0.)), 0.);
    }
}
