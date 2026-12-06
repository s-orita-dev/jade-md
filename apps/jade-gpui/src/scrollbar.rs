//! スクロールできる欄の、細いスクロールバー（Electron 版の style.css 40〜50 行）。
//!
//! Electron 版は、すべての要素に `scrollbar-width: thin` と透明の色を付け、マウスが乗っている要素だけ
//! `color-mix(in srgb, var(--sb-base) 30%, transparent)` でつまみを見せる。--sb-base はふだん文字の色、サイドバーと左端の列は
//! サイドバーの文字の色。Chromium の細いバー（Windows）は、幅 10px の帯の上下に高さ 13px の矢印の場所（幅 7px・高さ 4px の三角）、
//! その間の溝に、太さ 6px の角の丸いつまみを描く（Electron 版を動かして、拡大して測った。.audit/sb）。
//!
//! 使い方: 縦にスクロールする欄を [`scroll_y`]（`overflow_y_scroll` の div）・[`scroll_handle`]（uniform_list）・
//! [`scroll_list`]（ListState の list）で包む。スクロールできるときだけ、中身の右の余白にバーの幅を足して、その上にバーを描く
//! （Electron 版と同じく、スクロールしない欄は場所を取らない）。
//! スクロールの位置（ScrollHandle）は、div のときはこの部品が要素の状態として持つので、呼び出し側は要らない。

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, CursorStyle, DispatchPhase, Div, Element, ElementId, GlobalElementId,
    Hitbox, HitboxBehavior, InspectorElementId, IntoElement, LayoutId, ListState, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, ScrollHandle, Stateful,
    StatefulInteractiveElement, Styled, Window, point, px, size,
};

use crate::theme;

/// バーの帯の幅（Chromium の細いバー。スクロールできる欄は、この分だけ中身が狭くなる）
pub const BAR_W: f32 = 10.;
/// 上下の矢印の場所の高さ（溝はこの内側）
const ARROW_H: f32 = 13.;
/// つまみと矢印の真ん中の、帯の左からの位置（Chromium は帯の真ん中より少し左に描く）
const MID_X: f32 = 4.4;
/// つまみの太さ
const THUMB_W: f32 = 6.;
/// つまみの最小の長さ（長い一覧でも、つかめる大きさを残す。本文の印の scrollmark.js の MIN_THUMB と同じ）
pub const MIN_THUMB: f32 = 16.;
/// 矢印を押したときに動かす量（Chromium の 1 行分）
const ARROW_STEP: f32 = 40.;
/// 溝を押したときに動かす割合（Chromium の 1 画面分: 見えている高さの 87.5%）
const PAGE_FRACTION: f32 = 0.875;

/// --sb-base（つまみの色の元）。サイドバーと左端の列はサイドバーの文字の色、ほかは文字の色
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Base {
    Main,
    Side,
}

/// つまみと矢印の色（--sb-base の 30%）。テーマ（帳面など）で変えるときは、ここで決める
pub fn bar_color(base: Base) -> gpui::Rgba {
    let c = match base {
        Base::Main => theme::text(),
        Base::Side => theme::side_text(),
    };
    theme::tint(c, 30.)
}

/// つまみの、溝の頭からの位置と長さ。`track` は溝の長さ、`view` は見えている高さ、`max` はスクロールできる長さ、
/// `offset` は今のスクロール、`min` はつまみの最小の長さ。長さは 溝 × 見えている高さ ÷ 全体（Chromium と同じ）。最小の長さに伸びた分は動ける範囲から引く（末尾までスクロールしたとき、つまみが溝の下の端にそろう）
pub fn thumb(track: f32, view: f32, max: f32, offset: f32, min: f32) -> (f32, f32) {
    let h = (track * view / (view + max).max(1.)).max(min).min(track);
    let ratio = if max > 0. {
        (offset / max).clamp(0., 1.)
    } else {
        0.
    };
    ((track - h) * ratio, h)
}

/// つまみをつかんで `dy` 動かしたときのスクロール（動かした長さ × スクロールできる長さ ÷ つまみが動ける長さ）
pub fn drag_offset(start: f32, dy: f32, track: f32, h: f32, max: f32) -> f32 {
    (start + dy * max / (track - h).max(1.)).clamp(0., max)
}

/// スクロールの量を読み書きする先
#[derive(Clone)]
enum Source {
    Handle(ScrollHandle),
    List(ListState),
}

impl Source {
    /// （見えている高さ, スクロールできる長さ, 今のスクロール）。どれも 0 以上
    fn metrics(&self, bounds: Bounds<Pixels>) -> (f32, f32, f32) {
        match self {
            Source::Handle(h) => (
                f32::from(bounds.size.height),
                f32::from(h.max_offset().height).max(0.),
                f32::from(-h.offset().y).max(0.),
            ),
            Source::List(l) => list_metrics(l),
        }
    }

    fn set(&self, offset: f32) {
        match self {
            Source::Handle(h) => {
                let x = h.offset().x;
                h.set_offset(point(x, px(-offset)));
            }
            Source::List(l) => list_set(l, offset),
        }
    }
}

/// ListState の一覧の（見えている高さ, スクロールできる長さ, 今のスクロール）。GPUI の一覧は、まだ描いていない行の高さを
/// 数えない（スクロールできる長さが小さく出て、つまみが長くなる）。全部の行を組むと大きいメモで重いので、CodeMirror と同じく、
/// 見えている行の高さの平均から、全体の長さと今の位置を見積もる
pub fn list_metrics(l: &ListState) -> (f32, f32, f32) {
    let view = f32::from(l.viewport_bounds().size.height);
    let top = l.logical_scroll_top();
    let Some(rows) = Measured::read(l) else {
        return (
            view,
            f32::from(l.max_offset_for_scrollbar().height).max(0.),
            f32::from(-l.scroll_px_offset_for_scrollbar().y).max(0.),
        );
    };
    rows.estimate(
        view,
        l.item_count(),
        top.item_ix,
        f32::from(top.offset_in_item),
    )
}

/// 見積もった位置 `offset` へスクロールする（行の番号と、その行の中の位置に直す）
pub fn list_set(l: &ListState, offset: f32) {
    let Some(rows) = Measured::read(l) else {
        l.set_offset_from_scrollbar(point(px(0.), px(-offset)));
        return;
    };
    let (item_ix, in_item) = locate(offset, rows.median, l.item_count());
    l.scroll_to(gpui::ListOffset {
        item_ix,
        offset_in_item: px(in_item),
    });
}

/// 測ってある行（見えている行と、その下に先に組んである行）の高さの合計・数・中央値
struct Measured {
    sum: f32,
    n: usize,
    median: f32,
}

impl Measured {
    /// 数える行の上限（大きいメモでも、描くたびの手間を抑える）
    const MAX_ROWS: usize = 400;

    fn read(l: &ListState) -> Option<Self> {
        let mut heights = Vec::new();
        let mut ix = l.logical_scroll_top().item_ix;
        while ix < l.item_count() && heights.len() < Self::MAX_ROWS {
            let Some(b) = l.bounds_for_item(ix) else {
                break;
            };
            heights.push(f32::from(b.size.height));
            ix += 1;
        }
        Self::from_heights(&heights)
    }

    fn from_heights(heights: &[f32]) -> Option<Self> {
        let sum: f32 = heights.iter().sum();
        if heights.is_empty() || sum <= 0. {
            return None;
        }
        let mut sorted = heights.to_vec();
        sorted.sort_by(f32::total_cmp);
        Some(Self {
            sum,
            n: heights.len(),
            median: sorted[sorted.len() / 2],
        })
    }

    /// （見えている高さ, スクロールできる長さ, 今のスクロール）。測ってある行はその高さで、測っていない行（上と下）は
    /// 中央値の高さで数える（平均だと、先頭の高い段落（タグの並びなど）に引っぱられて大きく出た）
    fn estimate(&self, view: f32, count: usize, top_ix: usize, in_item: f32) -> (f32, f32, f32) {
        let below = count.saturating_sub(top_ix + self.n) as f32;
        let total = top_ix as f32 * self.median + self.sum + below * self.median;
        let max = (total - view).max(0.);
        let offset = (top_ix as f32 * self.median + in_item).clamp(0., max);
        (view, max, offset)
    }
}

/// 見積もった位置を、行の番号とその行の中の位置に直す（行の高さは中央値で数える）
fn locate(offset: f32, avg: f32, count: usize) -> (usize, f32) {
    let ix = ((offset.max(0.) / avg) as usize).min(count.saturating_sub(1));
    (ix, (offset - ix as f32 * avg).max(0.))
}

/// つかんでいる間の状態（つかんだときのマウスの縦の位置と、そのときのスクロール）
type Drag = Rc<Cell<Option<(f32, f32)>>>;

/// 中身を作る（`reserve` なら右にバーの幅を空ける。div のときは、この部品が持つスクロールの位置を付ける）
type Build = Box<dyn FnOnce(bool, &ScrollHandle) -> AnyElement>;

/// バーの場所を空けているか。描くたびに出たり消えたりしないよう、続けて切り替わった回数を数える
#[derive(Default)]
struct Reserve {
    on: Cell<bool>,
    flips: Cell<u8>,
}

/// 中身の右の余白に、バーの幅を足す（Electron 版は、スクロールできる欄だけバーの分だけ中身が狭くなる）
fn reserve_right<E: Styled>(mut el: E, on: bool) -> E {
    if on {
        use gpui::{AbsoluteLength as A, DefiniteLength as D};
        let pr = &mut el.style().padding.right;
        *pr = Some(match *pr {
            Some(D::Absolute(A::Pixels(p))) => px(f32::from(p) + BAR_W).into(),
            Some(D::Absolute(A::Rems(r))) => px(r.0 * 16. + BAR_W).into(),
            Some(other) => other,
            None => px(BAR_W).into(),
        });
    }
    el
}

/// 欄を包んで、乗せている間だけ細いバーを重ねる要素
pub struct Scrollbars {
    id: ElementId,
    build: Option<Build>,
    source: Option<Source>,
    base: Base,
}

/// `overflow_y_scroll` の div を包む（スクロールの位置は、この部品が持つ）
pub fn scroll_y(id: impl Into<ElementId>, child: Stateful<Div>, base: Base) -> Scrollbars {
    Scrollbars {
        id: id.into(),
        build: Some(Box::new(move |reserve, handle| {
            reserve_right(child, reserve)
                .track_scroll(handle)
                .into_any_element()
        })),
        source: None,
        base,
    }
}

/// スクロールの位置を自分で持つ欄（uniform_list の base_handle など）を包む
pub fn scroll_handle(
    id: impl Into<ElementId>,
    child: impl IntoElement + Styled + 'static,
    handle: ScrollHandle,
    base: Base,
) -> Scrollbars {
    Scrollbars {
        id: id.into(),
        build: Some(Box::new(move |reserve, _| {
            reserve_right(child, reserve).into_any_element()
        })),
        source: Some(Source::Handle(handle)),
        base,
    }
}

/// ListState の list（本文・検索の結果）を包む
pub fn scroll_list(
    id: impl Into<ElementId>,
    child: impl IntoElement + Styled + 'static,
    list: ListState,
    base: Base,
) -> Scrollbars {
    Scrollbars {
        id: id.into(),
        build: Some(Box::new(move |reserve, _| {
            reserve_right(child, reserve).into_any_element()
        })),
        source: Some(Source::List(list)),
        base,
    }
}

impl IntoElement for Scrollbars {
    type Element = Self;
    fn into_element(self) -> Self::Element {
        self
    }
}

pub struct Layout {
    child: AnyElement,
    source: Source,
    drag: Drag,
    reserve: Rc<Reserve>,
}

pub struct Prepaint {
    /// 欄の全体（乗せているかを見る）と、バーの帯（スクロールできるときだけ）
    area: Hitbox,
    bar: Option<Hitbox>,
}

impl Element for Scrollbars {
    type RequestLayoutState = Layout;
    type PrepaintState = Prepaint;

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Layout) {
        let id = id.expect("Scrollbars には id がある");
        // 描くたびに作り直す要素なので、スクロールの位置とつかんでいる状態は、要素の状態として引き継ぐ
        type State = (ScrollHandle, Drag, Rc<Reserve>);
        let (handle, drag, reserve) = window.with_element_state(id, |state: Option<State>, _| {
            let state = state.unwrap_or_default();
            (state.clone(), state)
        });
        let build = self
            .build
            .take()
            .expect("scroll_y・scroll_handle・scroll_list で作る");
        let mut child = build(reserve.on.get(), &handle);
        let source = self.source.take().unwrap_or(Source::Handle(handle));
        let layout_id = child.request_layout(window, cx);
        (
            layout_id,
            Layout {
                child,
                source,
                drag,
                reserve,
            },
        )
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        layout: &mut Layout,
        window: &mut Window,
        cx: &mut App,
    ) -> Prepaint {
        layout.child.prepaint(window, cx);
        // 欄の全体の当たりは中身の後（上）に置く。Normal の当たりは下の当たりを隠さないので中身の操作は邪魔せず、
        // 中身がマウスを通さない当たり（本文の編集欄など）を持っていても、乗っていると分かる。後から描く浮く物（メニュー）の下には隠れる
        let area = window.insert_hitbox(bounds, HitboxBehavior::Normal);
        let (_, max, _) = layout.source.metrics(bounds);
        // バーの帯は中身より後に置く（中身の右端の上でも、帯を押せばバーが受ける）
        let bar =
            (max > 1.).then(|| window.insert_hitbox(bar_bounds(bounds), HitboxBehavior::Normal));
        Prepaint { area, bar }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        layout: &mut Layout,
        prepaint: &mut Prepaint,
        window: &mut Window,
        cx: &mut App,
    ) {
        layout.child.paint(window, cx);
        // スクロールできるようになった・できなくなったら、次の描画で中身の右の場所を空ける・戻す
        let scrollable = prepaint.bar.is_some();
        let r = &layout.reserve;
        if r.on.get() == scrollable {
            r.flips.set(0);
        } else if r.flips.get() < 4 {
            r.on.set(scrollable);
            r.flips.set(r.flips.get() + 1);
            window.refresh();
        }
        let Some(bar) = prepaint.bar.clone() else {
            // つまみをつかんでいる間に中身が縮み、スクロールできなくなった: つかみを終える。
            //   バーが無いとボタンを放したときの受け口を置かないので、つかんだまま残り、
            //   またスクロールできるようになると、マウスを動かしただけでスクロールしていた
            layout.drag.set(None);
            return;
        };
        let source = layout.source.clone();
        let drag = layout.drag.clone();
        let (view, max, offset) = source.metrics(bounds);
        let bar_box = bar.bounds;
        let track_top = bar_box.top() + px(ARROW_H);
        let track = (f32::from(bar_box.size.height) - 2. * ARROW_H).max(0.);
        let (top, h) = thumb(track, view, max, offset, MIN_THUMB);
        let thumb_box = Bounds::new(
            point(
                bar_box.left() + px(MID_X - THUMB_W / 2.),
                track_top + px(top),
            ),
            size(px(THUMB_W), px(h)),
        );
        let hovered = prepaint.area.is_hovered(window) || bar.is_hovered(window);
        let dragging = drag.get().is_some();
        if hovered || dragging {
            let color = bar_color(self.base);
            window.paint_quad(gpui::fill(thumb_box, color).corner_radii(px(THUMB_W / 2.)));
            paint_arrow(window, bar_box, true, color);
            paint_arrow(window, bar_box, false, color);
        }
        window.set_cursor_style(CursorStyle::Arrow, &bar);

        // 乗せた・離したときに描き直す（GPUI はマウスを動かしただけでは描き直さない）
        let area = prepaint.area.clone();
        window.on_mouse_event({
            let (drag, source, bar) = (drag.clone(), source.clone(), bar.clone());
            move |e: &MouseMoveEvent, phase, window, _| {
                if phase != DispatchPhase::Bubble {
                    return;
                }
                if let Some((y0, start)) = drag.get() {
                    let to = drag_offset(start, f32::from(e.position.y) - y0, track, h, max);
                    source.set(to);
                    window.refresh();
                } else if area.is_hovered(window) || bar.is_hovered(window) {
                    if !hovered {
                        window.refresh();
                    }
                } else if hovered {
                    window.refresh();
                }
            }
        });
        window.on_mouse_event({
            let (drag, source) = (drag.clone(), source.clone());
            move |e: &MouseDownEvent, phase, window, cx| {
                if phase != DispatchPhase::Bubble
                    || e.button != MouseButton::Left
                    || !bar.is_hovered(window)
                {
                    return;
                }
                cx.stop_propagation();
                let y = e.position.y;
                if thumb_box.contains(&e.position) {
                    drag.set(Some((f32::from(y), offset)));
                } else if y < track_top {
                    source.set((offset - ARROW_STEP).max(0.));
                } else if y >= track_top + px(track) {
                    source.set((offset + ARROW_STEP).min(max));
                } else if y < thumb_box.top() {
                    source.set((offset - view * PAGE_FRACTION).max(0.));
                } else {
                    source.set((offset + view * PAGE_FRACTION).min(max));
                }
                window.refresh();
            }
        });
        window.on_mouse_event(move |_: &MouseUpEvent, phase, window, _| {
            if phase != DispatchPhase::Bubble || drag.get().is_none() {
                return;
            }
            drag.set(None);
            window.refresh();
        });
    }
}

/// メモの紙（題・タグ欄・本文）。Electron 版は題も本文と一緒にスクロールする欄（.e-scroll）なので、バーとその場所は紙全体に取り、
/// つまみの比は本文の行の一覧から求める。窓枠の形は枠の線の上の印（app/panes.rs の scroll_mark。shapes.css 156〜171 行）なので包まない
pub fn page(page: gpui::Div, editor: &gpui::Entity<crate::editor::Editor>, cx: &App) -> AnyElement {
    if crate::shape::current().pane_frame {
        return page.into_any_element();
    }
    let list = editor.read(cx).list_state();
    scroll_list("page-sb", page, list, Base::Main).into_any_element()
}

/// バーの帯（欄の右端の幅 10px）
fn bar_bounds(bounds: Bounds<Pixels>) -> Bounds<Pixels> {
    Bounds::new(
        point(bounds.right() - px(BAR_W), bounds.top()),
        size(px(BAR_W), bounds.size.height),
    )
}

/// 上下の矢印の場所の、小さな三角（幅 7px・高さ 4px。Electron 版を拡大して測った）
fn paint_arrow(window: &mut Window, bar: Bounds<Pixels>, up: bool, color: gpui::Rgba) {
    let cx = bar.left() + px(MID_X);
    let cy = if up {
        bar.top() + px(ARROW_H / 2.)
    } else {
        bar.bottom() - px(ARROW_H / 2.)
    };
    let (w, h) = (px(3.6), px(2.));
    let (tip, base) = if up {
        (cy - h, cy + h)
    } else {
        (cy + h, cy - h)
    };
    let mut b = gpui::PathBuilder::fill();
    b.move_to(point(cx, tip));
    b.line_to(point(cx + w, base));
    b.line_to(point(cx - w, base));
    b.close();
    if let Ok(path) = b.build() {
        window.paint_path(path, color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thumb_follows_scroll() {
        // 全体が溝の 2 倍: つまみは溝の半分、末尾までスクロールすると下の端にそろう
        assert_eq!(thumb(400., 400., 400., 0., MIN_THUMB), (0., 200.));
        assert_eq!(thumb(400., 400., 400., 200., MIN_THUMB), (100., 200.));
        assert_eq!(thumb(400., 400., 400., 400., MIN_THUMB), (200., 200.));
    }

    #[test]
    fn thumb_keeps_min_length() {
        assert_eq!(
            thumb(400., 400., 100_000., 100_000., MIN_THUMB),
            (400. - MIN_THUMB, MIN_THUMB)
        );
        // スクロールできないとき（0 で割らない）
        assert_eq!(thumb(400., 400., 0., 0., MIN_THUMB), (0., 400.));
    }

    #[test]
    fn drag_scrolls_by_ratio() {
        // 溝 400・つまみ 200・スクロールできる長さ 400: つまみを 1px 動かすと 2px スクロールする
        assert_eq!(drag_offset(0., 50., 400., 200., 400.), 100.);
        assert_eq!(drag_offset(300., 500., 400., 200., 400.), 400.);
        assert_eq!(drag_offset(100., -500., 400., 200., 400.), 0.);
    }

    #[test]
    fn bar_sits_on_right_edge() {
        let b = bar_bounds(Bounds::new(
            point(px(10.), px(20.)),
            size(px(200.), px(300.)),
        ));
        assert_eq!(b.left(), px(210. - BAR_W));
        assert_eq!(b.size.height, px(300.));
    }

    /// スクロールできる欄だけ、中身の右の余白にバーの幅を足す（Electron 版は、スクロールできる欄だけバーの分だけ狭くなる）
    #[test]
    fn reserve_adds_bar_width_to_right_padding() {
        use gpui::{AbsoluteLength as A, DefiniteLength as D, Styled};
        let pr = |mut d: gpui::Div| d.style().padding.right;
        assert_eq!(pr(reserve_right(gpui::div(), false)), None);
        assert_eq!(
            pr(reserve_right(gpui::div(), true)),
            Some(D::Absolute(A::Pixels(px(BAR_W))))
        );
        assert_eq!(
            pr(reserve_right(gpui::div().pr(px(8.)), true)),
            Some(D::Absolute(A::Pixels(px(8. + BAR_W))))
        );
    }

    /// 描いていない行も、見えている行の平均の高さで数える（100 行・平均 20px・見えている高さ 400px）
    #[test]
    fn list_estimate_counts_unrendered_rows() {
        // 測ってある 5 行（1 行だけ高い 200px の段落）。測っていない行は中央値 20px で数える
        let rows = Measured::from_heights(&[200., 20., 20., 20., 20.]).unwrap();
        assert_eq!(rows.median, 20.);
        // 100 行・上に 30 行: 30×20 + 280 + 65×20 = 2180、見えている高さ 400
        let (view, max, offset) = rows.estimate(400., 100, 30, 5.);
        assert_eq!((view, max, offset), (400., 1780., 605.));
        // 末尾より先にはならない
        assert_eq!(
            rows.estimate(400., 100, 99, 0.).2,
            rows.estimate(400., 100, 99, 0.).1
        );
        // 見積もった位置は、行の番号とその行の中の位置に戻る
        assert_eq!(locate(605., 20., 100), (30, 5.));
        assert_eq!(locate(99_999., 20., 100), (99, 99_999. - 99. * 20.));
        assert!(Measured::from_heights(&[]).is_none());
    }

    /// スクロールできる欄（overflow_y_scroll）を作るファイルは、どれもこの部品で包んでいる（バーの無い欄を増やさない）。
    /// 1 つのファイルの中で、包む呼び出しの数が欄の数より少なければ落ちる
    #[test]
    fn every_scroll_area_has_scrollbars() {
        let src = std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/src"));
        let pat = ["overflow_y", "_scroll()"].concat();
        let mut missing = Vec::new();
        let mut dirs = vec![src];
        while let Some(dir) = dirs.pop() {
            for entry in std::fs::read_dir(&dir).expect("src を読める") {
                let path = entry.expect("項目を読める").path();
                if path.is_dir() {
                    dirs.push(path);
                    continue;
                }
                if path.extension().is_none_or(|e| e != "rs") || path.ends_with("scrollbar.rs") {
                    continue;
                }
                let text = std::fs::read_to_string(&path).expect("読める");
                let areas = text.matches(&pat).count();
                let wrapped = text.matches("scrollbar::scroll_").count();
                if wrapped < areas {
                    missing.push(format!("{}（欄 {areas}・包む {wrapped}）", path.display()));
                }
            }
        }
        assert!(
            missing.is_empty(),
            "スクロールできる欄を scrollbar::scroll_y などで包む: {missing:#?}"
        );
    }
}
