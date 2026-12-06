//! 折り返さないときの、本文の下の横のスクロールバー（CodeMirror 6 の .cm-scroller の横のバー。ずらす量の計算は hscroll.rs）。
//!
//! はみ出す行があるとき（ずらせる量が 0 より大きいとき）だけ、行を切る箱の幅で、本文の入れ物の下の端に出す。
//! 溝を押すと押した側へ 1 画面分、つまみはドラッグで動かす（表の下のバー〔table_scroll.rs〕と同じ寸法・同じ作り）

use gpui::{DispatchPhase, MouseMoveEvent, MouseUpEvent};

use super::table_scroll::{BAR_H, PAGE_FRACTION, THUMB_H};
use super::*;
use crate::scrollbar;

impl Editor {
    /// 本文の横のスクロールバー。折り返すとき・はみ出す行が無いときは出さない
    pub(super) fn render_body_bar(&self, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        let p = self.body_paint.get();
        if self.wraps() || p.width <= 0. {
            return None;
        }
        let max = self.body_max_offset();
        if max <= 0. {
            return None;
        }
        let (pos, len) = scrollbar::thumb(
            p.width,
            p.width,
            max,
            self.hscroll.get(),
            scrollbar::MIN_THUMB,
        );
        let color = scrollbar::bar_color(scrollbar::Base::Main);
        let (track_weak, thumb_weak) = (cx.weak_entity(), cx.weak_entity());
        Some(
            div()
                .id("body-hbar")
                .absolute()
                .left(px(p.left - self.body_root_left.get()))
                .w(px(p.width))
                .bottom_0()
                .h(px(BAR_H))
                .on_mouse_down(MouseButton::Left, move |ev, _, cx| {
                    // 行のクリック（カーソルを置く）にはしない。押した側へ 1 画面分動かす（Chromium と同じ）
                    cx.stop_propagation();
                    let _ = track_weak.update(cx, |this, cx| {
                        let p = this.body_paint.get();
                        let x = f32::from(ev.position.x) - p.left;
                        let now = this.hscroll.get();
                        let page = p.width * PAGE_FRACTION;
                        let to = if x < pos {
                            now - page
                        } else if x > pos + len {
                            now + page
                        } else {
                            now
                        };
                        if this.set_body_x(to) {
                            cx.notify();
                        }
                    });
                })
                .child(
                    div()
                        .id("body-hbar-thumb")
                        .absolute()
                        .left(px(pos))
                        .w(px(len))
                        .top(px((BAR_H - THUMB_H) / 2.))
                        .h(px(THUMB_H))
                        .rounded(px(THUMB_H / 2.))
                        .bg(color)
                        .on_mouse_down(MouseButton::Left, move |ev, _, cx| {
                            cx.stop_propagation();
                            let _ = thumb_weak.update(cx, |this, cx| {
                                this.body_bar_drag =
                                    Some((f32::from(ev.position.x), this.hscroll.get()));
                                cx.notify();
                            });
                        }),
                )
                .into_any_element(),
        )
    }

    /// つまみをドラッグしている間の、ウィンドウ全体のマウスの動き（table_scroll.rs の render_table_bar_drag と同じ作り）
    pub(super) fn render_body_bar_drag(&self, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        self.body_bar_drag?;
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
                            let Some((x0, start)) = this.body_bar_drag else {
                                return;
                            };
                            let width = this.body_paint.get().width;
                            let max = this.body_max_offset();
                            let (_, h) =
                                scrollbar::thumb(width, width, max, start, scrollbar::MIN_THUMB);
                            let dx = f32::from(ev.position.x) - x0;
                            if this.set_body_x(scrollbar::drag_offset(start, dx, width, h, max)) {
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
                            this.body_bar_drag = None;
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
