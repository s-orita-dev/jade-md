//! ドラッグで選ぶときの補正（Electron 版の `dragselect.js` と `reveal.js` の frozenReveal と同じ）。
//!
//! - ドラッグの間は、押す前に記号を見せていた行だけ見せ続ける（途中で行の記号が出入りして、文字が動かないように）
//! - 離したとき、記号を隠していた書式の外へはみ出して選んだなら、選択の端を隠れた記号の外まで広げる
//!   （`**太字**で始まる行` を、`**` の後ろから行末まで選んだら、行頭から選んだことにする）

use std::collections::HashSet;
use std::ops::Range;

use gpui::{
    Context, DispatchPhase, MouseButton, MouseMoveEvent, MouseUpEvent, Pixels, Point, Window,
    canvas, prelude::*, px,
};

use super::Editor;
use super::buffer::Selection;
use crate::doc::{DocLine, LineKind};
use crate::inline::Inline;

/// 書式 1 つの、開きの記号と閉じの記号（本文の位置）
struct Format {
    open: Range<usize>,
    close: Range<usize>,
}

/// 行にある書式（太字・斜体・取り消し線・コード・リンク）のうち、開きと閉じの記号が両方ある物
fn formats(line: &DocLine) -> Vec<Format> {
    line.inline
        .iter()
        .filter(|(_, k)| {
            matches!(
                k,
                Inline::Bold | Inline::Italic | Inline::Strike | Inline::Code | Inline::Link(_)
            )
        })
        .filter_map(|(content, _)| {
            // 開きの記号は中身の直前、閉じの記号は中身の直後に付く（リンクの閉じは `](url)` 全体）
            let open = line
                .inline
                .iter()
                .find(|(m, k)| *k == Inline::Marker && m.end == content.start)?
                .0
                .clone();
            let close = line
                .inline
                .iter()
                .find(|(m, k)| *k == Inline::Marker && m.start == content.end)?
                .0
                .clone();
            Some(Format {
                open: line.src + open.start..line.src + open.end,
                close: line.src + close.start..line.src + close.end,
            })
        })
        .collect()
}

/// 本文の位置がある行の番号
fn line_at(lines: &[DocLine], offset: usize) -> usize {
    lines
        .partition_point(|l| l.start <= offset)
        .saturating_sub(1)
}

/// 見出しの行頭の「## 」の長さ（行の文字の中。見出しの `#` を除いて持つ行なら 0）
fn heading_prefix(line: &DocLine) -> usize {
    let hashes = line.text.len() - line.text.trim_start_matches('#').len();
    let rest = &line.text[hashes..];
    hashes + (rest.len() - rest.trim_start().len())
}

/// 選択（`anchor` と `head` は本文の位置）の両端を、隠れた記号の外まで広げる。向きは変えない。
/// `revealed` は、押したときに記号を見せていた行（その行は広げない。記号が見えていて、選びたい所を選べるため）
pub fn widen_selection(
    lines: &[DocLine],
    anchor: usize,
    head: usize,
    revealed: &HashSet<usize>,
) -> (usize, usize) {
    let (from, to) = (anchor.min(head), anchor.max(head));
    if from == to || lines.is_empty() {
        return (anchor, head);
    }
    let mut new_from = from;
    let mut new_to = to;

    // 始まりが、開きの記号の直後にあり、終わりがその書式の閉じの記号より先
    let from_line = line_at(lines, from);
    if !revealed.contains(&from_line) {
        let line = &lines[from_line];
        // 入れ子なら、いちばん外側の書式まで広げる
        if let Some(open_start) = formats(line)
            .iter()
            .filter(|f| from == f.open.end && to > f.close.start)
            .map(|f| f.open.start)
            .min()
        {
            new_from = open_start;
        } else if matches!(line.kind, LineKind::Heading(_)) {
            // 見出し: 「## 」の直後から、行末より先まで
            let prefix = heading_prefix(line);
            if (prefix > 0 || line.src > line.start)
                && from == line.src + prefix
                && to > line.src + line.text.len()
            {
                new_from = line.start;
            }
        }
    }

    // 終わりが、閉じの記号の直前にあり、始まりがその書式の開きの記号の中身より前
    let to_line = line_at(lines, to);
    if !revealed.contains(&to_line)
        && let Some(close_end) = formats(&lines[to_line])
            .iter()
            .filter(|f| to == f.close.start && from < f.open.end)
            .map(|f| f.close.end)
            .max()
    {
        new_to = close_end;
    }

    if anchor <= head {
        (new_from, new_to)
    } else {
        (new_to, new_from)
    }
}

impl Editor {
    /// 左ボタンを押した。ドラッグの間、今記号を見せている行（カーソルのある行。表ならその表の全行）だけ見せ続ける。
    /// フォーカスの無い欄をクリックしたときは、どの行も隠して描いていたので、隠したままにする
    pub(super) fn freeze_reveal(&mut self) {
        let lines: HashSet<usize> = if self.drawn_focused {
            std::iter::once(&self.selection)
                .chain(self.extra.iter())
                .flat_map(|s| {
                    let l = self.buffer.line_of(s.head);
                    super::block_nav::table_range(&self.lines, l).unwrap_or(l..l + 1)
                })
                .collect()
        } else {
            HashSet::new()
        };
        self.frozen_reveal = Some(lines);
    }

    /// ドラッグの間、ウィンドウのどこでボタンを離しても受ける（選択の補正のため）
    pub(super) fn render_drag_select(&self, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        self.frozen_reveal.as_ref()?;
        let weak = cx.weak_entity();
        let painted = self.drag_painted.clone();
        Some(
            canvas(
                |_, _, _| (),
                move |_, _, window, _| {
                    painted.set(true);
                    let w = weak.clone();
                    window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                        if phase != DispatchPhase::Bubble {
                            return;
                        }
                        let _ = w.update(cx, |this, cx| this.finish_drag_select(cx));
                    });
                    // ウィンドウの外で離したなどで離したことを受け損ねても、ボタンを押さずに動かしたら終える
                    // （固定が残ると、キーでカーソルを動かしても記号が出なくなるため）。
                    // 押したまま動かしたときは、行の外（本文の欄の右の余白・スクロールバーの上など）でも選択を付いてこさせる
                    // （CodeMirror はドラッグの間、どこで動かしても posAtCoords で選択を伸ばす。前は文字の欄より右へ出ると
                    // 行が動きを受けず、選択が止まった）。行の上なら、行の受け口が後から正しい位置に置き直す
                    // （この受け口は行より後に描くので、先に呼ばれる）
                    let w = weak.clone();
                    window.on_mouse_event(move |ev: &MouseMoveEvent, phase, window, cx| {
                        if phase != DispatchPhase::Bubble {
                            return;
                        }
                        let _ = w.update(cx, |this, cx| {
                            if ev.pressed_button == Some(MouseButton::Left) {
                                let at = this.offset_at_height(ev.position.x, ev.position.y);
                                this.mouse_drag(at, cx);
                                if this.drag_moved(ev.position) {
                                    this.drag_autoscroll(ev.position, window, cx);
                                }
                            } else {
                                this.finish_drag_select(cx);
                            }
                        });
                    });
                },
            )
            .absolute()
            .size_0()
            .into_any_element(),
        )
    }

    /// ボタンを離した。記号の見せ方を元に戻し、選択を隠れた記号の外まで広げる
    pub(super) fn finish_drag_select(&mut self, cx: &mut Context<Self>) {
        let Some(revealed) = self.frozen_reveal.take() else {
            return;
        };
        self.drag_scroll = None;
        self.drag_motion = None;
        let widen = |s: Selection| {
            let (anchor, head) = widen_selection(&self.lines, s.anchor, s.head, &revealed);
            Selection { anchor, head }
        };
        let main = widen(self.selection);
        let extra: Vec<Selection> = self.extra.iter().map(|s| widen(*s)).collect();
        self.selection = main;
        self.extra = extra;
        cx.notify();
    }
}

/// ドラッグで選ぶ間に、押した所から動いたか（自動スクロールを始めてよいか）
pub(super) enum DragMotion {
    /// まだ DRAG_START より動いていない（押した所。編集欄の根の capture_any_mouse_down が note_press で入れる）
    Near(Point<Pixels>),
    /// 動いた
    Moved,
}

/// 押した後、この距離（px。縦横の大きい方）より動いたら、ドラッグで選んでいるとみなし、端での自動スクロールを始める。
/// Windows は、動かさなくても同じ位置の動いた知らせを送ることがある（窓の下の物が変わったときなど）ので、押しただけで端の
/// 近くを押したときに送らない（「押しただけでは縦に送らない」2026-12-04 の決め）。CodeMirror 6 は、どの動いた知らせでも
/// 送り始める（@codemirror/view の MouseSelection.move）。4 は Windows のドラッグの始まりの既定（SM_CXDRAG・SM_CYDRAG）
const DRAG_START: f32 = 4.;

/// ドラッグで選ぶ間の自動スクロール（@codemirror/view の MouseSelection の scrollSpeed）
pub(super) struct DragScroll {
    /// 1 回に送る量（px。x は正なら右へ、y は正なら下へ。render/hscroll.rs の drag_speed）
    speed: (f32, f32),
    /// 最後のマウスの位置（窓の座標。送った後に、この下の字まで選択を伸ばす）
    pos: Point<Pixels>,
    /// 始めたときの本文の版（ドラッグの間に本文が変われば止める。CodeMirror 6 も打つと止める）
    version: u64,
    /// 始めた回の番号（Editor::drag_scroll_gen）
    generation: u64,
}

impl Editor {
    /// 左ボタンを押した所を覚える（ドラッグで選ぶ間の自動スクロールは、ここから DRAG_START より動いてから始める）
    pub(super) fn note_press(&mut self, pos: Point<Pixels>) {
        self.drag_motion = Some(DragMotion::Near(pos));
    }

    /// ドラッグで選ぶ間のマウスの位置が、押した所から DRAG_START より動いたか（一度動けば、離すまで true）。押した所を
    /// 覚えていない（編集欄の外で押した）ときは、最初の動いた知らせの位置から数える
    fn drag_moved(&mut self, pos: Point<Pixels>) -> bool {
        match self.drag_motion {
            Some(DragMotion::Moved) => true,
            Some(DragMotion::Near(from)) => {
                let d = f32::from((pos.x - from.x).abs()).max(f32::from((pos.y - from.y).abs()));
                if d >= DRAG_START {
                    self.drag_motion = Some(DragMotion::Moved);
                }
                d >= DRAG_START
            }
            None => {
                self.drag_motion = Some(DragMotion::Near(pos));
                false
            }
        }
    }

    /// ドラッグで選ぶ間のマウスの位置から、自動スクロールを始める・量を変える・止める。縦は本文の一覧の見える所の上・下の端、
    /// 横は折り返さないときの見える所の左・右の端から 6px の内側か外にあれば、50ms ごとに送り、送った後のマウスの下の字まで
    /// 選択を伸ばす（マウスを動かさなくても続ける。@codemirror/view の MouseSelection.move・scroll）
    pub(super) fn drag_autoscroll(
        &mut self,
        pos: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use super::render::hscroll::drag_speed;
        let p = self.body_paint.get();
        let sx = if self.wraps() || p.width <= 0. {
            0.
        } else {
            drag_speed(pos.x.into(), p.left, p.left + p.width)
        };
        // 縦は、題と本文が一緒に流れる一覧の見える所（Electron 版の .e-scroll。CodeMirror の scrollParents.y）
        let vp = self.list_state.viewport_bounds();
        let sy = if vp.size.height <= px(0.) {
            0.
        } else {
            drag_speed(pos.y.into(), vp.top().into(), vp.bottom().into())
        };
        if sx == 0. && sy == 0. {
            self.drag_scroll = None;
            return;
        }
        if let Some(d) = &mut self.drag_scroll {
            d.speed = (sx, sy);
            d.pos = pos;
            return;
        }
        self.drag_scroll_gen += 1;
        let generation = self.drag_scroll_gen;
        self.drag_scroll = Some(DragScroll {
            speed: (sx, sy),
            pos,
            version: self.buffer.version(),
            generation,
        });
        // 後のコマで選択を変えるが、ドラッグの間（frozen_reveal がある）で、本文の版が始めたときと同じときだけ（drag_scroll_tick）
        cx.spawn_in(window, async move |this, cx| {
            // 刻みは、始めた時から 50ms ごとの期限で数える（Windows の時計の粒は約 15.6ms なので、毎回 50ms 待つと 62.5ms ごとに
            //   なり、1 秒に送る量が CodeMirror の 8 割になった。setInterval も期限で刻む）。遅れた分は、まとめて取り戻さない
            let tick = std::time::Duration::from_millis(super::render::hscroll::DRAG_TICK_MS);
            let mut next = std::time::Instant::now() + tick;
            loop {
                let now = std::time::Instant::now();
                if next > now {
                    cx.background_executor().timer(next - now).await;
                }
                let go = this
                    .update_in(cx, |this, window, cx| {
                        this.drag_scroll_tick(generation, window, cx)
                    })
                    .unwrap_or(false);
                if !go {
                    break;
                }
                next = (next + tick).max(std::time::Instant::now());
            }
        })
        .detach();
    }

    /// 自動スクロールの 1 回。続けるなら true
    fn drag_scroll_tick(
        &mut self,
        generation: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(d) = self
            .drag_scroll
            .as_ref()
            .filter(|d| d.generation == generation)
        else {
            return false;
        };
        if self.frozen_reveal.is_none() || d.version != self.buffer.version() {
            self.drag_scroll = None;
            return false;
        }
        let ((sx, sy), pos) = (d.speed, d.pos);
        let moved_x = sx != 0. && self.scroll_body_x(sx);
        let moved_y = sy != 0. && self.scroll_body_y(sy);
        // 本文の端で送れなければ、描き直さない（置いたままの間、時計だけが回る）
        if moved_x || moved_y {
            cx.notify();
            self.drag_painted.set(false);
            // 送った先の行は描くまで配置が無いので、その場で描き直してから、マウスの下の字まで選択を伸ばす（page と同じ）。
            //   マウスが見える所の外なら、offset_at_height は描いた端の行の字を返す
            self.draw_now(window, cx, move |this, _, cx| {
                // 描き直しで、この編集欄の受け口を描かなかった（隠れた）なら、離した知らせはもう届かないので、ここで終える
                //   （フォーカスが外れたときは on_blur で終える。こちらはフォーカスを残したまま隠れたときの守り）
                if !this.drag_painted.get() {
                    return this.finish_drag_select(cx);
                }
                let at = this.offset_at_height(pos.x, pos.y);
                this.mouse_drag(at, cx);
            });
        }
        true
    }

    /// 本文を縦に `dy`（正なら下へ）だけ送る。本文の頭と、測った行の高さの和の尻で止まる。動かしたら true
    fn scroll_body_y(&self, dy: f32) -> bool {
        let now = -f32::from(self.list_state.scroll_px_offset_for_scrollbar().y);
        let max = f32::from(self.list_state.max_offset_for_scrollbar().height);
        let to = (now + dy).clamp(0., max.max(now));
        if (to - now).abs() < 0.5 {
            return false;
        }
        self.list_state.scroll_by(px(to - now));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::layout_with;

    fn widen(body: &str, anchor: usize, head: usize, revealed: &[usize]) -> (usize, usize) {
        let lines = layout_with(body, false);
        widen_selection(&lines, anchor, head, &revealed.iter().copied().collect())
    }

    #[test]
    fn widens_start_across_opening_mark() {
        let body = "**太字**で始まる行";
        // `**` の後ろから行末まで → 行頭から
        assert_eq!(widen(body, 2, body.len(), &[]), (0, body.len()));
    }

    #[test]
    fn text_inside_format_is_unchanged() {
        let body = "**太字**で始まる行";
        // 「太字」だけ（閉じの記号の手前まで）
        assert_eq!(widen(body, 2, 2 + "太字".len(), &[]), (2, 2 + 6));
    }

    #[test]
    fn revealed_line_is_unchanged() {
        let body = "**太字**で始まる行";
        assert_eq!(widen(body, 2, body.len(), &[0]), (2, body.len()));
    }

    #[test]
    fn widens_end_across_closing_mark() {
        let body = "前の文 **太字**";
        let close = body.len() - 2;
        // 行頭から閉じの記号の手前まで → 閉じの記号の後ろまで
        assert_eq!(widen(body, 0, close, &[]), (0, body.len()));
    }

    #[test]
    fn widens_start_when_end_is_on_next_line() {
        // 終わりが次の行にあるとき、開始側の行の書式を見て広げる
        let body = "**太字**あ\n次の行";
        assert_eq!(widen(body, 2, body.len(), &[]), (0, body.len()));
    }

    #[test]
    fn heading_prefix_is_widened() {
        let body = "## 見出し\n本文";
        // `## ` の後ろから次の行まで → 行頭から
        assert_eq!(widen(body, 3, body.len(), &[]), (0, body.len()));
        // 見出しの中だけ
        let end = "## 見出し".len();
        assert_eq!(widen(body, 3, end, &[]), (3, end));
        // 見せていた行は広げない
        assert_eq!(widen(body, 3, body.len(), &[0]), (3, body.len()));
    }

    #[test]
    fn link_is_widened_with_whole_closing_mark() {
        let body = "[文字](https://example.com) の後";
        // `[` の後ろから行末まで → 行頭から
        assert_eq!(widen(body, 1, body.len(), &[]), (0, body.len()));
        // 行頭から「文字」の終わり（`](url)` の手前）まで → `](url)` の後ろまで
        let close_start = 1 + "文字".len();
        let close_end = "[文字](https://example.com)".len();
        assert_eq!(widen(body, 0, close_start, &[]), (0, close_end));
    }

    #[test]
    fn reversed_direction_is_kept() {
        let body = "**太字**で始まる行";
        // anchor が行末、head が `**` の後ろ（右から左へドラッグ）
        assert_eq!(widen(body, body.len(), 2, &[]), (body.len(), 0));
    }

    #[test]
    fn caret_is_unchanged() {
        let body = "**太字**";
        assert_eq!(widen(body, 2, 2, &[]), (2, 2));
    }
}
