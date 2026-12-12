//! 画像の拡大表示（Electron 版の images.js の showLightbox と panzoom.js の buildImageStage）。
//! 画面全体に重ねて出す。ホイールでスクロール（Shift で横）、Ctrl+ホイールでマウスの位置を中心に拡大・縮小、
//! ドラッグで移動、ダブルクリックで全体 ⇔ 100%、＋ − 0 1 のキー。Esc・×・画像の外のクリックで閉じる。
//! 右クリックで「画像をコピー」「見えている範囲をコピー」「全体を表示」「元の大きさ（100%）」
//!
//! ツリーから開いた画像のファイルのタブ（Electron 版の extensions/fileviewer の画像）も、同じ画面をタブの中に描く
//!（`in_tab`。重ねて出さず、閉じない）

use crate::i18n::{n_, tr};
use std::cell::Cell;
use std::sync::atomic::{AtomicBool, Ordering};

use gpui::{MouseUpEvent, ScrollWheelEvent, Size, rgba};

use super::*;
use crate::pan_zoom::{DRAG_THRESHOLD, PanZoom, WHEEL_STEP};

/// 下の操作のボタンと説明の高さ（枠の大きさの計算に使う）
const BOTTOM: f32 = 76.;
/// ホイールが行単位で届いたときの 1 行の高さ
const LINE_PX: f32 = 16.;

/// 拡大表示を開いているか（アプリの Ctrl+ホイールの本文の拡大を止めるため。拡大表示では画像の拡大にする）
static OPEN: AtomicBool = AtomicBool::new(false);

pub fn lightbox_open() -> bool {
    OPEN.load(Ordering::Relaxed)
}

pub(super) struct Lightbox {
    path: PathBuf,
    /// 画像の説明（`![説明](…)`。下の説明の文の頭に出す）
    alt: String,
    pz: PanZoom,
    /// 左ボタンを押している間（押した位置, そのときの画像の位置, ドラッグになったか）
    press: Option<(Point<Pixels>, (f32, f32), bool)>,
    /// 右クリックのメニュー（出した位置。枠の左上から）
    menu: Option<Point<Pixels>>,
    /// タブの中に描く（ツリーから開いた画像のファイル）。重ねて出さず、閉じない
    in_tab: bool,
    /// 前の描画での、枠の左上（ウィンドウの中の位置）と大きさ。マウスの位置を枠の中の位置にするのに使う
    origin: Rc<Cell<Point<Pixels>>>,
    stage_size: Rc<Cell<Size<Pixels>>>,
}

impl Lightbox {
    fn new(path: PathBuf, alt: String, in_tab: bool) -> Self {
        let natural = crate::image_copy::natural_size(&path).unwrap_or((300., 150.));
        crate::image_stamps::remember(&path);
        Self {
            path,
            alt,
            pz: PanZoom::new(natural),
            press: None,
            menu: None,
            in_tab,
            origin: Rc::default(),
            stage_size: Rc::default(),
        }
    }

    /// ウィンドウの中の位置を、枠の中の位置にする
    fn local(&self, p: Point<Pixels>) -> (f32, f32) {
        let o = self.origin.get();
        (f32::from(p.x - o.x), f32::from(p.y - o.y))
    }
}

/// 拡大表示のときに、打った文字を倍率の操作にする（＋ − 0 1。Electron 版と同じキー）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KeyOp {
    In,
    Out,
    Fit,
    Actual,
}

fn key_op(text: &str) -> Option<KeyOp> {
    match text {
        "+" | ";" | "=" | "＋" => Some(KeyOp::In),
        "-" | "−" | "ー" => Some(KeyOp::Out),
        "0" | "０" => Some(KeyOp::Fit),
        "1" | "１" => Some(KeyOp::Actual),
        _ => None,
    }
}

/// 拡大表示の下の説明の操作の文。Electron 版の文（images.js 119 行「ホイール: 拡大・縮小　ドラッグ: 移動…」）とは、わざと違える。
/// Electron 版の動き（panzoom.js の onWheel）は、ホイールで縦スクロール・Ctrl+ホイールで拡大・縮小で、自分の説明の文と
/// 食い違っている。動きは Electron 版と同じにしてあるので、文は動きのとおりに書く（合わせると説明が嘘になる）。
/// 説明（alt）があるときだけ「説明　｜　」を付けるのは、Electron 版と同じ（`caption`）
const HINT: &str = n_(
    "ホイール: スクロール　Ctrl+ホイール: 拡大・縮小　ドラッグ: 移動　ダブルクリック: 全体 ⇔ 100%　Esc: 閉じる",
);

/// 拡大表示の下の説明の文（`alt` は画像の説明）
fn caption(alt: &str) -> String {
    if alt.is_empty() {
        tr(HINT).to_owned()
    } else {
        crate::i18n::tf!("{alt}　｜　{hint}", alt = alt, hint = tr(HINT))
    }
}

impl Editor {
    pub(super) fn open_lightbox(
        &mut self,
        path: PathBuf,
        alt: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // 画像のタブでは、本文の画像の拡大表示は開かない（タブの画面がもう拡大表示なので）
        if self.is_image_tab() {
            return;
        }
        self.image_ui.menu = None;
        self.lightbox = Some(Lightbox::new(path, alt, false));
        OPEN.store(true, Ordering::Relaxed);
        window.focus(&self.focus_handle);
        cx.notify();
    }

    /// ツリーから開いた画像のファイルを、このタブに描く（本文の代わりに、拡大・移動できる画面にする）
    pub fn open_image_tab(&mut self, path: PathBuf) {
        self.lightbox = Some(Lightbox::new(path, String::new(), true));
    }

    /// 画像のファイルのタブか（メモではない。保存・下書きの対象にしない）
    pub fn is_image_tab(&self) -> bool {
        self.lightbox.as_ref().is_some_and(|l| l.in_tab)
    }

    pub(super) fn close_lightbox(&mut self, cx: &mut Context<Self>) {
        if self.is_image_tab() {
            return;
        }
        if self.lightbox.take().is_some() {
            OPEN.store(false, Ordering::Relaxed);
            // SVG の粗い絵と細かい絵（svg_tiles.rs）と、見ていた写真の元の大きさ（scaled_images.rs。R127）を捨てる
            self.svg_tiles.update(cx, |t, cx| t.clear(cx));
            self.scaled_images.update(cx, |s, cx| s.close_viewer(cx));
            cx.notify();
        }
    }

    /// 拡大表示を開いているとき、打った文字（＋ − 0 1）を倍率の操作にする。開いていれば true（文字は本文に入れない）
    pub(super) fn lightbox_text(&mut self, text: &str, cx: &mut Context<Self>) -> bool {
        let Some(lb) = &mut self.lightbox else {
            return false;
        };
        match key_op(text) {
            Some(KeyOp::In) => lb.pz.zoom_by(WHEEL_STEP, None),
            Some(KeyOp::Out) => lb.pz.zoom_by(1. / WHEEL_STEP, None),
            Some(KeyOp::Fit) => lb.pz.fit(),
            Some(KeyOp::Actual) => lb.pz.actual(None),
            None => {}
        }
        cx.notify();
        true
    }

    fn lightbox_wheel(&mut self, ev: &ScrollWheelEvent, cx: &mut Context<Self>) {
        let Some(lb) = &mut self.lightbox else {
            return;
        };
        // GPUI は奥へ回すと正、ブラウザは手前へ回すと正。ブラウザの向きにそろえる
        let d = ev.delta.pixel_delta(px(LINE_PX));
        let (dx, dy) = (-f32::from(d.x), -f32::from(d.y));
        if ev.modifiers.control {
            if dy != 0. {
                let at = lb.local(ev.position);
                let f = if dy < 0. { WHEEL_STEP } else { 1. / WHEEL_STEP };
                lb.pz.zoom_by(f, Some(at));
            }
        } else if ev.modifiers.shift && dx == 0. {
            lb.pz.scroll_by(dy, 0.);
        } else {
            lb.pz.scroll_by(dx, dy);
        }
        cx.notify();
    }

    fn lightbox_down(&mut self, ev: &gpui::MouseDownEvent, cx: &mut Context<Self>) {
        let Some(lb) = &mut self.lightbox else {
            return;
        };
        lb.menu = None;
        if ev.click_count >= 2 {
            lb.press = None;
            let at = lb.local(ev.position);
            lb.pz.toggle(at);
        } else {
            lb.press = Some((ev.position, (lb.pz.x, lb.pz.y), false));
        }
        cx.notify();
    }

    fn lightbox_move(&mut self, ev: &gpui::MouseMoveEvent, cx: &mut Context<Self>) {
        let Some(lb) = &mut self.lightbox else {
            return;
        };
        let Some((start, at, moved)) = &mut lb.press else {
            return;
        };
        // 離した知らせが来なかった（Alt+Tab で窓を離れて離した、など）。押していないのに動いたら、ドラッグを終える
        if ev.pressed_button != Some(MouseButton::Left) {
            lb.press = None;
            cx.notify();
            return;
        }
        let d = ev.position - *start;
        let (dx, dy) = (f32::from(d.x), f32::from(d.y));
        if !*moved {
            if dx.hypot(dy) < DRAG_THRESHOLD {
                return;
            }
            *moved = true;
        }
        lb.pz.drag(*at, (dx, dy));
        cx.notify();
    }

    /// 枠の外でボタンを離した: ドラッグを終えるだけ（閉じない）
    fn lightbox_release(&mut self, cx: &mut Context<Self>) {
        if let Some(lb) = &mut self.lightbox
            && lb.press.take().is_some()
        {
            cx.notify();
        }
    }

    /// ボタンを離した: ドラッグでなく、画像の外を押していたなら閉じる
    fn lightbox_up(&mut self, ev: &MouseUpEvent, cx: &mut Context<Self>) {
        let Some(lb) = &mut self.lightbox else {
            return;
        };
        let Some((_, _, moved)) = lb.press.take() else {
            return;
        };
        let (w, h) = lb.pz.size();
        let (x, y) = lb.local(ev.position);
        let on_image = x >= lb.pz.x && x <= lb.pz.x + w && y >= lb.pz.y && y <= lb.pz.y + h;
        if !moved && !on_image && !lb.in_tab {
            self.close_lightbox(cx);
        }
    }

    /// 見えている範囲をコピーするときの切り出し（全体表示・画像が枠の外なら None）
    fn lightbox_crop(&self, window: &Window) -> Option<crate::image_copy::Crop> {
        let lb = self.lightbox.as_ref()?;
        if lb.pz.fitted {
            return None;
        }
        let (sx, sy, sw, sh) = lb.pz.visible()?;
        Some(crate::image_copy::Crop {
            sx,
            sy,
            sw,
            sh,
            scale: lb.pz.scale * window.scale_factor(),
        })
    }

    pub(super) fn render_lightbox(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<gpui::AnyElement> {
        let vp = window.viewport_size();
        let crop = self.lightbox_crop(window);
        let source = self.lightbox_source()?;
        {
            let lb = self.lightbox.as_mut().filter(|l| !l.in_tab)?;
            lb.origin.set(point(px(0.), px(0.)));
            lb.pz
                .set_stage(f32::from(vp.width), (f32::from(vp.height) - BOTTOM).max(1.));
        }
        // 枠の大きさを決めた後で、画像の要素を作る（SVG の絵は、枠に合わせて作るため）
        let picture = self.lightbox_picture(source, window, cx)?;
        let lb = self.lightbox.as_mut()?;
        let pz = lb.pz;
        let dragging = lb.press.is_some_and(|(_, _, m)| m);
        let alt = lb.alt.clone();
        let stage = div()
            .id("lightbox-stage")
            .relative()
            .w_full()
            .h(px(f32::from(vp.height) - BOTTOM))
            .overflow_hidden()
            .when(dragging, |d| d.cursor_grabbing())
            .when(!dragging, |d| d.cursor_grab())
            .child(picture)
            .on_scroll_wheel(
                cx.listener(|this, ev: &ScrollWheelEvent, _, cx| this.lightbox_wheel(ev, cx)),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev, _, cx| this.lightbox_down(ev, cx)),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, ev: &gpui::MouseDownEvent, _, cx| {
                    if let Some(lb) = &mut this.lightbox {
                        let (x, y) = lb.local(ev.position);
                        lb.menu = Some(point(px(x), px(y)));
                        cx.notify();
                    }
                }),
            );
        let button = |id: &'static str, label: &'static str| {
            div()
                .id(id)
                .px_2()
                .py(px(2.))
                .rounded_sm()
                .cursor_pointer()
                .border_1()
                .border_color(rgba(0xffffff40))
                .hover(|s| s.bg(rgba(0xffffff20)))
                .child(label)
        };
        let tools = div()
            .flex()
            .justify_center()
            .items_center()
            .gap_2()
            .pt_2()
            .text_color(rgba(0xddddddff))
            .text_size(px(13.))
            .child(
                button("lb-out", "−").on_click(cx.listener(|this, _, _, cx| {
                    this.lightbox_text("-", cx);
                })),
            )
            .child(
                div()
                    .min_w(px(48.))
                    .flex()
                    .justify_center()
                    .child(format!("{}%", (pz.scale * 100.).round())),
            )
            .child(
                button("lb-in", "＋").on_click(cx.listener(|this, _, _, cx| {
                    this.lightbox_text("+", cx);
                })),
            )
            .child(
                button("lb-fit", tr("全体")).on_click(cx.listener(|this, _, _, cx| {
                    this.lightbox_text("0", cx);
                })),
            )
            .child(
                button("lb-actual", "100%").on_click(cx.listener(|this, _, _, cx| {
                    this.lightbox_text("1", cx);
                })),
            );
        let caption = div()
            .flex()
            .justify_center()
            .pt_1()
            .text_color(rgba(0xddddddff))
            .text_size(px(12.))
            .child(caption(&alt));
        let close = button("lb-close", "×")
            .absolute()
            // 一番上の段（窓のボタンの段）の下に、前と同じ 8px（top_2）空けて置く。窓の上の端に置くと、窓の × と重なった（見た目の点検 19）
            .top(px(crate::app::TOP_H + 8.))
            .right_3()
            .text_color(rgba(0xddddddff))
            .text_size(px(16.))
            .on_click(cx.listener(|this, _, window, cx| {
                this.close_lightbox(cx);
                window.focus(&this.focus_handle);
            }));
        let menu = lb.menu.map(|pos| self.render_lightbox_menu(pos, crop, cx));
        let root = div()
            .occlude()
            .w(vp.width)
            .h(vp.height)
            .bg(rgba(0x000000d1))
            .flex()
            .flex_col()
            .child(stage)
            .child(tools)
            .child(caption)
            .child(close)
            .children(menu)
            // 枠の外で離しても、ドラッグを終える
            .on_mouse_move(cx.listener(|this, ev, _, cx| this.lightbox_move(ev, cx)))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, ev, _, cx| this.lightbox_up(ev, cx)),
            )
            // 窓の外で離しても、ドラッグを終える（panzoom.js は window で受ける）
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.lightbox_release(cx)),
            );
        // 設定「動き」: 薄い所から出す（motion.css 53 行の .lightbox）
        let root = crate::motion::fade_in(root, "lightbox", crate::motion::Appear::Fade);
        Some(
            deferred(anchored().position(point(px(0.), px(0.))).child(root))
                .with_priority(2)
                .into_any_element(),
        )
    }

    /// 画像のファイルのタブの中身（拡大表示と同じ操作。下に − 倍率 ＋ 全体 100% のボタン）
    pub(super) fn render_image_tab(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let crop = self.lightbox_crop(window);
        let entity = cx.entity();
        let Some(source) = self.lightbox_source() else {
            return div().into_any_element();
        };
        {
            let Some(lb) = self.lightbox.as_mut() else {
                return div().into_any_element();
            };
            // 枠の大きさは前の描画のもの（大きさが変わったら、描き直す）
            let size = lb.stage_size.get();
            lb.pz.set_stage(
                f32::from(size.width).max(1.),
                f32::from(size.height).max(1.),
            );
        }
        // 枠の大きさを決めた後で、画像の要素を作る（SVG の絵は、枠に合わせて作るため）
        let Some(picture) = self.lightbox_picture(source, window, cx) else {
            return div().into_any_element();
        };
        let Some(lb) = self.lightbox.as_mut() else {
            return div().into_any_element();
        };
        let pz = lb.pz;
        let dragging = lb.press.is_some_and(|(_, _, m)| m);
        let (origin, stage_size) = (lb.origin.clone(), lb.stage_size.clone());
        let stage = div()
            .id("image-tab-stage")
            .relative()
            .flex_1()
            .min_h(px(0.))
            .w_full()
            .overflow_hidden()
            .when(dragging, |d| d.cursor_grabbing())
            .when(!dragging, |d| d.cursor_grab())
            // 枠の位置と大きさを覚える（マウスの位置の計算・全体表示の倍率に使う）
            .child(
                canvas(
                    move |b, window, _| {
                        origin.set(b.origin);
                        if stage_size.get() != b.size {
                            stage_size.set(b.size);
                            window.refresh();
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full(),
            )
            .child(picture)
            .on_scroll_wheel(
                cx.listener(|this, ev: &ScrollWheelEvent, _, cx| this.lightbox_wheel(ev, cx)),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev, window, cx| {
                    window.focus(&this.focus_handle);
                    this.lightbox_down(ev, cx)
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, ev: &gpui::MouseDownEvent, _, cx| {
                    if let Some(lb) = &mut this.lightbox {
                        let (x, y) = lb.local(ev.position);
                        lb.menu = Some(point(px(x), px(y)));
                        cx.notify();
                    }
                }),
            )
            .on_mouse_move(cx.listener(|this, ev, _, cx| this.lightbox_move(ev, cx)))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, ev, _, cx| this.lightbox_up(ev, cx)),
            )
            // 枠の外（タブの帯・一覧・窓の外）で離しても、ドラッグを終える（panzoom.js は window で受ける）
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.lightbox_release(cx)),
            );
        let button = |id: &'static str, label: &'static str| {
            div()
                .id(id)
                .px_2()
                .py(px(2.))
                .rounded_sm()
                .cursor_pointer()
                .border_1()
                .border_color(theme::border())
                .hover(|s| s.bg(theme::hover_bg()))
                .child(label)
        };
        let tools = div()
            .flex()
            .justify_center()
            .items_center()
            .gap_2()
            .py_1()
            .text_size(px(13.))
            .border_t_1()
            .border_color(theme::border())
            .child(button("it-out", "−").on_click(cx.listener(|this, _, _, cx| {
                this.lightbox_text("-", cx);
            })))
            .child(
                div()
                    .min_w(px(48.))
                    .flex()
                    .justify_center()
                    .child(format!("{}%", (pz.scale * 100.).round())),
            )
            .child(button("it-in", "＋").on_click(cx.listener(|this, _, _, cx| {
                this.lightbox_text("+", cx);
            })))
            .child(button("it-fit", tr("全体")).on_click(cx.listener(|this, _, _, cx| {
                this.lightbox_text("0", cx);
            })))
            .child(button("it-actual", "100%").on_click(cx.listener(|this, _, _, cx| {
                this.lightbox_text("1", cx);
            })))
            .child(
                div()
                    .text_xs()
                    .text_color(theme::muted())
                    .child(tr("ホイール: スクロール　Ctrl+ホイール: 拡大・縮小　ドラッグ: 移動　ダブルクリック: 全体 ⇔ 100%")),
            );
        let menu = lb.menu.map(|pos| self.render_lightbox_menu(pos, crop, cx));
        div()
            .key_context("ImageTab")
            .track_focus(&self.focus_handle)
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .bg(theme::code_bg())
            .child(stage)
            .child(tools)
            .children(menu)
            // ＋ − 0 1 のキーは、打った文字で受ける（拡大表示と同じ）
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, window, cx| {
                        // reentry-lint: 描く所（paint の閉じた関数。編集欄の update の外）
                        let focus = entity.read(cx).focus_handle.clone();
                        window.handle_input(
                            &focus,
                            ElementInputHandler::new(bounds, entity.clone()),
                            cx,
                        );
                    },
                )
                .absolute()
                .size_full(),
            )
            .into_any_element()
    }

    fn close_lightbox_menu(this: &mut Self) {
        if let Some(lb) = &mut this.lightbox {
            lb.menu = None;
        }
    }

    fn render_lightbox_menu(
        &self,
        pos: Point<Pixels>,
        crop: Option<crate::image_copy::Crop>,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let item = |id: usize, label: &'static str| {
            div()
                .id(("lightbox-menu", id))
                .px_3()
                .py_1()
                .rounded_sm()
                .cursor_pointer()
                .hover(|s| s.bg(theme::hover_bg()))
                .child(label)
        };
        let path = self.lightbox.as_ref().map(|lb| lb.path.clone());
        let path2 = path.clone();
        let in_tab = self.lightbox.as_ref().is_some_and(|lb| lb.in_tab);
        // Box Drive の中なら、Box の項目も出す（app/menus.rs の place_items と同じ）
        let boxed = in_tab && path.as_deref().is_some_and(crate::box_link::is_in_box);
        div()
            .absolute()
            .left(pos.x)
            .top(pos.y)
            .min_w(px(200.))
            .occlude()
            .p_1()
            .rounded_md()
            .border_1()
            .border_color(theme::border())
            .bg(theme::bg())
            .text_color(theme::text())
            .shadow_md()
            .text_size(px(13.))
            .child(
                item(0, tr("画像をコピー")).on_click(cx.listener(move |this, _, _, cx| {
                    Self::close_lightbox_menu(this);
                    if let Some(p) = path.clone() {
                        this.copy_image(p, None, cx);
                    }
                    cx.notify();
                })),
            )
            .when_some(crop, |d, crop| {
                d.child(item(1, tr("見えている範囲をコピー")).on_click(cx.listener(
                    move |this, _, _, cx| {
                        Self::close_lightbox_menu(this);
                        if let Some(p) = path2.clone() {
                            this.copy_image(p, Some(crop), cx);
                        }
                        cx.notify();
                    },
                )))
            })
            .child(div().my_1().h(px(1.)).bg(theme::border()))
            .child(
                item(2, tr("全体を表示")).on_click(cx.listener(|this, _, _, cx| {
                    Self::close_lightbox_menu(this);
                    this.lightbox_text("0", cx);
                })),
            )
            .child(
                item(3, tr("元の大きさ（100%）")).on_click(cx.listener(|this, _, _, cx| {
                    Self::close_lightbox_menu(this);
                    this.lightbox_text("1", cx);
                })),
            )
            // 画像のタブでは、区切りの後ろにファイルの項目を並べる（Electron 版の fileviewer/view.js 67〜74 行）。
            //   タブに出しているので「開く」は出さない（fileviewer/index.js 125 行）
            .when(in_tab, |d| {
                let file_item = |id: usize, label: &'static str, act: ImageFileAct| {
                    item(id, label).on_click(cx.listener(move |this, _, _, cx| {
                        Self::close_lightbox_menu(this);
                        cx.emit(EditorEvent::ImageFileAct(act));
                        cx.notify();
                    }))
                };
                d.child(div().my_1().h(px(1.)).bg(theme::border()))
                    .child(file_item(
                        4,
                        tr("既定のアプリで開く"),
                        ImageFileAct::OpenExternal,
                    ))
                    .child(file_item(
                        5,
                        tr("エクスプローラーで表示"),
                        ImageFileAct::Reveal,
                    ))
                    .when(boxed, |d| {
                        d.child(file_item(6, tr("Box.com で表示"), ImageFileAct::BoxOpen))
                            .child(file_item(
                                7,
                                tr("Box のリンクをコピー"),
                                ImageFileAct::BoxCopy,
                            ))
                    })
                    .child(file_item(8, tr("パスのコピー"), ImageFileAct::CopyPath))
            })
            .into_any_element()
    }
}

impl Editor {
    /// 拡大表示・画像のタブに描く画像。写真（PNG・JPEG・BMP）は、scaled_images.rs の入れ物の「見ている写真」で元の大きさに
    /// 解く: EXIF の向きを当てる（gpui::img(パス) は向きを見ないので、縦の写真が横に倒れる）、1 辺が GPU のテクスチャの上限を
    /// 超える物は収まる大きさに縮める（fit_width）、見えていないタブの写真は縮めて持つ（R125）、拡大表示を閉じたら捨てる
    /// （R127。gpui::img(パス) は本文の編集欄の入れ物に入り、メモのタブを閉じるまで持った）。動く GIF・WebP は、今までどおりパスで読む
    fn lightbox_source(&self) -> Option<gpui::ImageSource> {
        let lb = self.lightbox.as_ref()?;
        let path = lb.path.clone();
        let in_tab = lb.in_tab;
        if !super::scaled_images::scalable(&path) {
            return Some(path.into());
        }
        let size = crate::image_copy::raster_size(&path);
        let (nw, nh) = size.unwrap_or((1., 1.));
        let width = nw.ceil() as u32;
        // 見えていないときに縮める幅: 枠に収めた大きさ × 画面の倍率（THUMB_MAX 画素まで。全体表示のまま戻ればくっきり）
        let (sw, sh) = lb.pz.stage();
        let fit = (sw / nw.max(1.)).min(sh / nh.max(1.)).min(1.);
        let cap = (super::svg_tiles::THUMB_MAX / (nw * nh).max(1.)).sqrt();
        let scaled = self.scaled_images.clone();
        Some(gpui::ImageSource::Custom(std::sync::Arc::new(
            move |window, cx| {
                scaled.update(cx, |s, cx| {
                    if in_tab {
                        let k = (fit * window.scale_factor()).min(cap).min(1.);
                        let small = ((nw * k).ceil() as u32).max(1);
                        s.viewer_drawn(&path, small, window, cx);
                    }
                    s.load_viewer(&path, width, window, cx)
                })
            },
        )))
    }

    /// この編集欄が描いた画像のファイル（本文の画像のパスの覚えと、拡大表示・画像のタブ。書き換わったかを見比べる元）
    pub fn image_files(&self) -> Vec<std::path::PathBuf> {
        let mut files: Vec<_> = self
            .image_cache
            .borrow()
            .values()
            .flatten()
            .cloned()
            .collect();
        files.extend(self.lightbox.as_ref().map(|lb| lb.path.clone()));
        files
    }

    /// 拡大表示・画像のタブの画像の要素（枠の中の、今の倍率と位置の所に置く）。透明な PNG・SVG が暗い幕・暗いテーマに
    /// 溶けないよう、後ろに白い地を敷く（style.css 705 行 .pz-img）。SVG は、粗い絵と、見えている範囲の細かい絵の 2 枚で
    /// 描く（svg_tiles.rs。できるまでは白い枠だけ）。ほかの画像は、今までどおり 1 枚で
    fn lightbox_picture(
        &mut self,
        source: gpui::ImageSource,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<gpui::AnyElement> {
        let lb = self.lightbox.as_ref()?;
        let pz = lb.pz;
        let (w, h) = pz.size();
        if !super::scaled_images::is_svg(&lb.path) {
            return Some(
                gpui::img(source)
                    .absolute()
                    .left(px(pz.x))
                    .top(px(pz.y))
                    .w(px(w))
                    .h(px(h))
                    .bg(gpui::white())
                    .into_any_element(),
            );
        }
        let path = lb.path.clone();
        let view = super::svg_tiles::View {
            natural: pz.natural(),
            stage: pz.stage(),
            scale: pz.scale,
            x: pz.x,
            y: pz.y,
            window_scale: window.scale_factor(),
        };
        // 押したまま動かしている間（ドラッグ）は、細かい絵を作り直さない（svg_tiles.rs）
        let held = lb.press.is_some_and(|(_, _, moved)| moved);
        let (base, detail) = self
            .svg_tiles
            .update(cx, |t, cx| t.frame(&path, view, held, window, cx));
        // 絵を、枠の中の図の上の範囲 rect（図の単位）に伸ばして置く
        let place = |tile: super::svg_tiles::Tile, rect: [f32; 4]| {
            let image = tile.image;
            gpui::img(gpui::ImageSource::Custom(std::sync::Arc::new(
                move |_, _| Some(Ok(image.clone())),
            )))
            .absolute()
            .left(px(rect[0] * pz.scale))
            .top(px(rect[1] * pz.scale))
            .w(px(rect[2] * pz.scale))
            .h(px(rect[3] * pz.scale))
            .object_fit(gpui::ObjectFit::Fill)
        };
        let natural = pz.natural();
        Some(
            div()
                .absolute()
                .left(px(pz.x))
                .top(px(pz.y))
                .w(px(w))
                .h(px(h))
                .overflow_hidden()
                .bg(gpui::white())
                .children(base.map(|t| place(t, [0., 0., natural.0, natural.1])))
                .children(detail.map(|t| {
                    let rect = t.rect;
                    place(t, rect)
                }))
                .into_any_element(),
        )
    }

    /// ほかのアプリで書き換わった画像のファイル（image_stamps.rs）。次に描くときに、解いたものを捨てて解き直す
    pub fn images_changed(&mut self, paths: &[std::path::PathBuf], cx: &mut Context<Self>) {
        self.stale_images.extend_from_slice(paths);
        cx.notify();
    }

    /// 書き換わった画像を、この編集欄の入れ物から外す（外すには window が要るので、描くときに行う）。
    /// 拡大表示・画像のタブは、倍率と位置をそのままに、元の大きさだけを読み直す（Electron 版と同じ）
    pub(super) fn drop_stale_images(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for path in std::mem::take(&mut self.stale_images) {
            let resource = gpui::Resource::Path(path.clone().into());
            self.decoded_images
                .update(cx, |c, cx| c.remove(&resource, window, cx));
            self.scaled_images
                .update(cx, |s, cx| s.forget(&path, window, cx));
            if let Some(lb) = self.lightbox.as_mut().filter(|lb| lb.path == path) {
                // SVG の粗い絵・細かい絵と図形の木も、読み直す
                self.svg_tiles.update(cx, |t, cx| t.clear(cx));
                if let Some(natural) = crate::image_copy::natural_size(&path) {
                    lb.pz.set_natural(natural);
                }
            }
        }
    }

    /// E2E の状態の出口（app/e2e/areas/viewer.rs）: この編集欄の入れ物に読み込んだ画像の数（render.rs の decoded_images。
    /// 0 なら、本文の画像はアプリ全体の読み込みに落ちていて、タブを閉じても捨てない）
    pub fn e2e_cached_images(&self, cx: &App) -> usize {
        self.decoded_images.read(cx).len()
    }

    /// E2E の状態の出口（app/e2e/areas/viewer.rs）: 描く大きさに縮めて解いた画像の幅（[ファイル名, 画素]。scaled_images.rs）
    pub fn e2e_scaled_widths(&self, cx: &App) -> Vec<(String, u32)> {
        self.scaled_images.read(cx).e2e_widths()
    }

    /// E2E の状態の出口（app/e2e/areas/viewer.rs）: 縮めて解いた画像の、実際の画素の大きさ（[ファイル名, 幅, 高さ]）
    pub fn e2e_scaled_sizes(&self, cx: &App) -> Vec<(String, i32, i32)> {
        self.scaled_images.read(cx).e2e_sizes()
    }

    /// E2E の状態の出口（app/e2e/areas/viewer.rs）: 縮めて解く入れ物で、同時に解いた数の最大（scaled_images.rs の MAX_DECODES）
    pub fn e2e_decode_peak(&self, cx: &App) -> usize {
        self.scaled_images.read(cx).e2e_decode_peak()
    }

    /// E2E の状態の出口（app/e2e/areas/viewer.rs）: 拡大表示・画像のタブの倍率と位置（Electron 版の shownFileState）。
    /// 開いていなければ None。`w`・`h` は描いている画像の大きさ、`stage_w`・`stage_h` は枠の大きさ（前の描画のもの）
    pub fn e2e_lightbox(&self) -> Option<serde_json::Value> {
        let lb = self.lightbox.as_ref()?;
        let (w, h) = lb.pz.size();
        let stage = lb.stage_size.get();
        Some(serde_json::json!({
            "in_tab": lb.in_tab,
            "path": lb.path.display().to_string(),
            "scale": lb.pz.scale,
            "x": lb.pz.x,
            "y": lb.pz.y,
            "fitted": lb.pz.fitted,
            "w": w,
            "h": h,
            "stage_w": f32::from(stage.width),
            "stage_h": f32::from(stage.height),
            "menu": lb.menu.is_some(),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 説明の文は、画像の説明（alt）があるときだけ「説明　｜　」を前に付ける（Electron 版の images.js 119 行。ファイル名は出さない）
    #[test]
    fn caption_shows_alt_only_when_present() {
        assert_eq!(caption(""), HINT);
        assert_eq!(caption("構成図"), format!("構成図　｜　{HINT}"));
    }

    #[test]
    fn keys_for_zoom() {
        assert_eq!(key_op("+"), Some(KeyOp::In));
        assert_eq!(key_op(";"), Some(KeyOp::In));
        assert_eq!(key_op("-"), Some(KeyOp::Out));
        assert_eq!(key_op("0"), Some(KeyOp::Fit));
        assert_eq!(key_op("１"), Some(KeyOp::Actual));
        assert_eq!(key_op("a"), None);
    }
}
