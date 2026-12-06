//! 記号のまま出す表の横のスクロール（regressions.md の R78）。
//!
//! 表の行は折り返さない（style.css 725 行）。Electron 版は、はみ出した分を本文のスクロール（.e-scroll）を横に動かして
//! 見せる（726 行）。GPUI の本文は横に動かないので、カーソルのある表だけ、表のすべての行を同じだけ左へずらす。
//! ずらす量は覚えておき、カーソルが動いたときだけ、カーソルが見える所まで動かす（CodeMirror の scrollIntoView と同じ
//! 最小の動き）。横のホイール・Shift+ホイール・表の下のスクロールバーでも動かせる

/// カーソルのある表の横のスクロール（Editor が持つ）
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TableScroll {
    /// 表の最初の行の番号（別の表に移ったら 0 から始める）
    pub start: usize,
    /// 左へずらす量（px）
    pub offset: f32,
    /// ずらせる一番大きな量（px）
    pub max: f32,
    /// 前に見たカーソルの位置（本文の位置。動いたときだけカーソルを追う）
    pub head: usize,
    /// 文字を見せる幅（px。スクロールバーの溝の長さ）
    pub visible: f32,
}

/// カーソルが見えるよう、最小だけ動かしたずらす量。`caret_x` はカーソルの行頭からの位置、`font` は表の字の大きさ
/// （左右に 1 字分〔半角 2 字〕の余裕を残す）、`visible` は文字を見せる幅
pub fn follow(offset: f32, caret_x: f32, font: f32, visible: f32) -> f32 {
    // 本文の横のスクロールと同じ最小の動き（余白は 1 字分）
    super::hscroll::follow(offset, caret_x, font, visible)
}

/// 表の一番長い行の幅（px）。表の字体（BIZ UDGothic）は、半角が .5em・全角が 1em
pub fn content_width<'a>(rows: impl IntoIterator<Item = &'a str>, font: f32) -> f32 {
    rows.into_iter()
        .map(|r| crate::table::display_width(r) as f32 * 0.5 * font)
        .fold(0., f32::max)
}

/// ずらせる一番大きな量。一番長い行の右端の後ろに 1 字分の余裕を残す
pub fn max_offset(content_w: f32, font: f32, visible: f32) -> f32 {
    (content_w + font - visible).max(0.)
}

/// ホイールの横の量（ブラウザの向き: 正なら右へ）。横のホイールはそのまま、無ければ Shift+ホイールの縦の量を横にする
/// （Chromium と同じ）。どちらでもなければ 0（縦のスクロールに任せる）。`dx`・`dy` は GPUI の向き（奥へ回すと正）
pub fn wheel_dx(dx: f32, dy: f32, shift: bool) -> f32 {
    if dx != 0. {
        -dx
    } else if shift {
        -dy
    } else {
        0.
    }
}

use gpui::{DispatchPhase, MouseMoveEvent, MouseUpEvent};

use super::*;
use crate::scrollbar;

/// 表の下のスクロールバーの帯の高さ（つまみは太さ 6px。scrollbar.rs の縦のバーと同じ寸法）
pub(super) const BAR_H: f32 = scrollbar::BAR_W;
/// つまみの太さ
pub(super) const THUMB_H: f32 = 6.;
/// 溝を押したときに動かす割合（Chromium の 1 画面分。scrollbar.rs と同じ）
pub(super) const PAGE_FRACTION: f32 = 0.875;

impl Editor {
    /// 主のカーソルのある表の、横のスクロールを今の本文に合わせる（カーソルが動いたときだけ追う）。
    /// カーソルが表の外なら None。`head` は主のカーソルの行と位置、`text_w` は本文の文字の幅
    pub(super) fn update_table_scroll(
        &mut self,
        head: (usize, usize),
        zoom: f32,
        text_w: f32,
    ) -> Option<TableScroll> {
        let lines = self.lines.clone();
        let Some(range) = block_nav::table_range(&lines, head.0) else {
            self.table_scroll = None;
            return None;
        };
        let font = 14. * style::TABLE_EM * zoom;
        // 行番号の欄の分も狭い（with_gutter の min-width 2.5em）
        let gutter = if preview::line_numbers() {
            14. * zoom * GUTTER_EM * 2.5
        } else {
            0.
        };
        let visible = (text_w - style::LINE_PAD_L - style::LINE_PAD_R - gutter).max(1.);
        let max = max_offset(
            content_width(range.clone().map(|l| lines[l].text.as_str()), font),
            font,
            visible,
        );
        let mut s = match self.table_scroll {
            Some(s) if s.start == range.start => s,
            _ => TableScroll {
                start: range.start,
                offset: 0.,
                max,
                head: usize::MAX,
                visible,
            },
        };
        if s.head != head.1 {
            let line = &lines[head.0];
            let col = head.1.saturating_sub(line.src).min(line.text.len());
            let before = line.text.get(..col).unwrap_or(&line.text);
            let caret_x = crate::table::display_width(before) as f32 * 0.5 * font;
            s.offset = follow(s.offset, caret_x, font, visible);
            s.head = head.1;
        }
        s.offset = s.offset.clamp(0., max);
        s.max = max;
        s.visible = visible;
        self.table_scroll = Some(s);
        Some(s)
    }

    /// `ix` 行目の表を、横に `dx` だけ動かす（主のカーソルのある表だけ）。動かしたら true
    pub(super) fn scroll_table_by(&mut self, ix: usize, dx: f32, cx: &mut Context<Self>) -> bool {
        let start = block_nav::table_range(&self.lines, ix).map(|r| r.start);
        match &mut self.table_scroll {
            Some(s) if Some(s.start) == start && s.max > 0. => {
                s.offset = (s.offset + dx).clamp(0., s.max);
                cx.notify();
                true
            }
            _ => false,
        }
    }

    /// つまみをドラッグしている間の、ウィンドウ全体のマウスの動き（image_view.rs の render_image_drag と同じ作り）
    pub(super) fn render_table_bar_drag(&self, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        self.table_bar_drag?;
        let weak = cx.weak_entity();
        Some(
            canvas(
                |_, _, _| (),
                move |_, _, window, _| {
                    let w = weak.clone();
                    window.on_mouse_event(move |ev: &MouseMoveEvent, phase, _, cx| {
                        if phase != DispatchPhase::Bubble {
                            return;
                        }
                        let _ = w.update(cx, |this, cx| {
                            if let (Some((x0, start)), Some(s)) =
                                (this.table_bar_drag, this.table_scroll.as_mut())
                            {
                                let (_, h) = bar_thumb(s);
                                let dx = f32::from(ev.position.x) - x0;
                                s.offset = scrollbar::drag_offset(start, dx, s.visible, h, s.max);
                                cx.notify();
                            }
                        });
                    });
                    let w = weak.clone();
                    window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                        if phase != DispatchPhase::Bubble {
                            return;
                        }
                        let _ = w.update(cx, |this, cx| {
                            this.table_bar_drag = None;
                            cx.notify();
                        });
                    });
                },
            )
            .absolute()
            .size_0()
            .into_any_element(),
        )
    }
}

/// つまみの溝の頭からの位置と長さ
fn bar_thumb(s: &TableScroll) -> (f32, f32) {
    scrollbar::thumb(s.visible, s.visible, s.max, s.offset, scrollbar::MIN_THUMB)
}

/// 表の最後の行の下に置く、横のスクロールバー（溝を押すと 1 画面分、つまみはドラッグで動かす）
pub(super) fn table_bar(s: TableScroll, ix: usize, weak: WeakEntity<Editor>) -> gpui::AnyElement {
    let (pos, len) = bar_thumb(&s);
    let color = scrollbar::bar_color(scrollbar::Base::Main);
    let track_weak = weak.clone();
    // 溝の左端（ウィンドウの中の x）。押した所がつまみの左か右かを決めるのに使う
    let origin = std::rc::Rc::new(std::cell::Cell::new(0f32));
    let origin_paint = origin.clone();
    div()
        .id(("table-hbar", ix))
        .absolute()
        .left(px(style::LINE_PAD_L))
        .w(px(s.visible))
        .bottom_0()
        .h(px(BAR_H))
        .child(
            canvas(
                move |b, _, _| origin_paint.set(f32::from(b.origin.x)),
                |_, _, _, _| {},
            )
            .absolute()
            .size_full(),
        )
        .on_mouse_down(MouseButton::Left, move |ev, _, cx| {
            // 行のクリック（カーソルを置く）にはしない。押した側へ 1 画面分動かす（Chromium と同じ）
            cx.stop_propagation();
            let x = f32::from(ev.position.x) - origin.get();
            let _ = track_weak.update(cx, |this, cx| {
                if let Some(s) = &mut this.table_scroll {
                    let (pos, len) = bar_thumb(s);
                    let page = s.visible * PAGE_FRACTION;
                    if x < pos {
                        s.offset = (s.offset - page).max(0.);
                    } else if x > pos + len {
                        s.offset = (s.offset + page).min(s.max);
                    }
                    cx.notify();
                }
            });
        })
        .child(
            div()
                .id(("table-hbar-thumb", ix))
                .absolute()
                .left(px(pos))
                .w(px(len))
                .top(px((BAR_H - THUMB_H) / 2.))
                .h(px(THUMB_H))
                .rounded(px(THUMB_H / 2.))
                .bg(color)
                .on_mouse_down(MouseButton::Left, move |ev, _, cx| {
                    cx.stop_propagation();
                    let _ = weak.update(cx, |this, cx| {
                        if let Some(s) = this.table_scroll {
                            this.table_bar_drag = Some((f32::from(ev.position.x), s.offset));
                            cx.notify();
                        }
                    });
                }),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_caret_only_as_far_as_needed() {
        // 見えている所のカーソルでは動かさない（ホイールでずらした位置を保つ）
        assert_eq!(follow(100., 300., 12., 400.), 100.);
        // 右にはみ出したら、右端から 1 字分の内側に来るまで
        assert_eq!(follow(0., 500., 12., 400.), 112.);
        // 左にはみ出したら、左端から 1 字分の内側に来るまで（0 より左へは行かない）
        assert_eq!(follow(300., 200., 12., 400.), 188.);
        assert_eq!(follow(300., 5., 12., 400.), 0.);
    }

    #[test]
    fn content_and_max() {
        // 全角は半角 2 字分。"| ああ |" は半角 8 字分（8 × .5em × 10px）
        assert_eq!(content_width(["| a |", "| ああ |"], 10.), 40.);
        assert_eq!(max_offset(1000., 10., 400.), 610.);
        // 収まる表はずらさない
        assert_eq!(max_offset(300., 10., 400.), 0.);
    }

    #[test]
    fn wheel_maps_to_horizontal() {
        // 横のホイール（GPUI は右へ回すと負）
        assert_eq!(wheel_dx(-30., 0., false), 30.);
        // Shift+ホイール（手前へ回すと右へ）
        assert_eq!(wheel_dx(0., -40., true), 40.);
        // ふつうの縦のホイールは、横にしない
        assert_eq!(wheel_dx(0., -40., false), 0.);
    }
}
