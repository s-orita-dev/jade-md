//! 本文の横のスクロール（設定「長い行を折り返さない」。手本は CodeMirror 6 から EditorView.lineWrapping を外した動き）。
//!
//! 折り返さないときは、本文の全体（表のソースの行も含む）を 1 枚で横に動かす。行番号の欄とタイトルの欄は動かさない。
//! ここは画面に触らない計算だけを置く（カーソルを追う量・横に動ける幅の覚え方・座標の換算・ホイールの振り分け）。
//!
//! 座標は 2 つある:
//! - 窓の座標: 描いた位置（TextLayout の位置。横にずらした後の位置）
//! - 本文の座標: 行の字の頭を 0 とした、ずらす前の位置（上下の移動で保つ列の x・カーソルを追う計算に使う）

use std::ops::Range;

/// 横に動ける幅の覚え（CodeMirror 6 の DocView の minWidth・minWidthFrom・minWidthTo。@codemirror/view の
/// measureVisibleLineHeights）。描いた行の一番広い幅と、その行の番号を覚える。縦に動いてその行が見えなくなっても
/// 幅を保ち（横のスクロールの範囲が急に縮まない）、その行に編集が触れたら忘れる。
/// CodeMirror 6 は本文の範囲（文字の位置）で覚えるが、ここでは行の番号で覚える（本文の変わる道はすべて行の組み直し
/// 〔line_edit.rs の relayout〕を通り、そこで変わった行の範囲が分かるため）
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Widest {
    /// 一番広い行の幅（px。本文の座標で、行の尻の x）
    pub width: f32,
    /// その行の番号
    pub line: usize,
}

impl Widest {
    /// 描いた `line` 行目の幅を見せる。今の覚えより広ければ、その行を覚える
    pub fn observe(&mut self, width: f32, line: usize) {
        if width > self.width {
            *self = Widest { width, line };
        }
    }

    /// `old` の行を `new_count` 行に組み直した。覚えた行が `old` の中なら忘れ（その行は短くなったかもしれない）、
    /// 後ろにあれば、増えた・減った行の分だけ番号をずらす（CodeMirror 6 は、変わった範囲が覚えた範囲に触れれば
    /// minWidth を 0 に戻し、触れなければ位置を写す）
    pub fn map_lines(&mut self, old: Range<usize>, new_count: usize) {
        if self.width <= 0. || self.line < old.start {
            return;
        }
        if self.line >= old.end {
            self.line = self.line - old.len() + new_count;
        } else {
            *self = Widest::default();
        }
    }
}

/// ずらせる一番大きな量。中身の幅が見せる幅に収まれば 0
pub fn max_offset(content_w: f32, view_w: f32) -> f32 {
    (content_w - view_w).max(0.)
}

/// 一番広い行の尻の後ろに足す幅（px）。CodeMirror 6 は中身の幅を一番広い行の尻より 2px 広くとるので、横に送り切ると、
/// 行の尻は見える所の右の端から 2px の所に来る（cm-parity の ?nowrap=1 で、End の後のカーソルが右の端から 2px）
pub const END_PAD: f32 = 2.;

/// 本文のずらせる一番大きな量。一番広い行の尻（`widest`）とカーソル（`caret`。まだ測っていない行にあることがある）の
/// 右の方に END_PAD を足した幅が、見せる幅 `view_w` を越えた分
pub fn body_max(widest: f32, caret: f32, view_w: f32) -> f32 {
    max_offset(widest.max(caret) + END_PAD, view_w)
}

/// カーソルが見えるよう、最小だけ動かしたずらす量（CodeMirror 6 の scrollRectIntoView の x と同じ。見えていれば動かさない）。
/// `caret_x` はカーソルの本文の座標、`margin` は端に残す余白、`view_w` は見せる幅。0 より左へは行かない
pub fn follow(offset: f32, caret_x: f32, margin: f32, view_w: f32) -> f32 {
    if caret_x - offset > view_w - margin {
        caret_x + margin - view_w
    } else if caret_x - offset < margin {
        (caret_x - margin).max(0.)
    } else {
        offset
    }
}

/// 窓の座標 `window_x` を、本文の座標にする。`text_left` はずらす前の字の頭の窓の座標、`offset` は今のずらす量
pub fn to_content(window_x: f32, text_left: f32, offset: f32) -> f32 {
    window_x - text_left + offset
}

/// 本文の座標 `content_x` を、今のずらす量で描いたときの窓の座標にする（to_content の逆）
pub fn to_window(content_x: f32, text_left: f32, offset: f32) -> f32 {
    content_x - offset + text_left
}

/// カーソルを追うときに、見える所の左右の端に残す余白（px。CodeMirror 6 の scrollIntoView の xMargin の既定の 5。
/// cm-parity の ?nowrap=1 で、Home の後のカーソルが欄の左から 5px に来ることを確かめた）
pub const MARGIN: f32 = 5.;

/// ドラッグで選ぶ間、見える所の端からこの内側（px）にマウスがあれば送る（@codemirror/view の dragScrollMargin）
pub const DRAG_MARGIN: f32 = 6.;
/// ドラッグで選ぶ間に送る間隔（ms。@codemirror/view の MouseSelection.setScrollSpeed の setInterval）
pub const DRAG_TICK_MS: u64 = 50;

/// ドラッグで選ぶ間に、1 回（DRAG_TICK_MS ごと）に送る量（正なら右・下へ。0 なら送らない）。横と縦の両方に使う
/// （drag_select.rs の drag_autoscroll）。`x` はマウスの窓の座標、`left`・`right` は見える所の端（縦なら上と下）。
/// 端から DRAG_MARGIN の内側に入れば 8px、外へはみ出せば、はみ出した量の 0.7 倍を足す（@codemirror/view の
/// MouseSelection.move と dragScrollSpeed）
pub fn drag_speed(x: f32, left: f32, right: f32) -> f32 {
    let speed = |outside: f32| outside.max(0.) * 0.7 + 8.;
    if x <= left + DRAG_MARGIN {
        -speed(left - x)
    } else if x >= right - DRAG_MARGIN {
        speed(x - right)
    } else {
        0.
    }
}

/// 描いたときの本文の横のスクロール。行の配置（TextLayout の位置）はこのときの位置なので、窓の座標と本文の座標を
/// 行き来するのは、今のずらす量ではなく、この描いたときの量で計る
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Painted {
    /// 見える所（行を切る箱）の左の端の窓の座標
    pub left: f32,
    /// 見える所の幅（0 なら、まだ折り返さない形で描いていない）
    pub width: f32,
    /// そのときのずらす量
    pub offset: f32,
}

/// ホイールの横の動きを、どこへ渡すか
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Wheel {
    /// 本文の横のスクロール（折り返さないとき）。量はブラウザの向き（正なら右へ）
    Body(f32),
    /// カーソルのある表のソースの横のスクロール（折り返すとき。table_scroll.rs）
    Table(f32),
    /// 横には動かさない（縦のスクロールに任せる）
    Vertical,
}

/// ホイールの動き（GPUI の向き。`dx`・`dy`）を振り分ける。横の量は table_scroll::wheel_dx と同じく、横のホイール、
/// 無ければ Shift+ホイールの縦の量（GPUI は Windows で Shift+ホイールを、もう横の量にして渡す）。
/// 折り返さないとき（`nowrap`）は本文へ、折り返すときは表のソースの上（`on_table`）だけ表へ
pub fn route_wheel(dx: f32, dy: f32, shift: bool, nowrap: bool, on_table: bool) -> Wheel {
    let h = super::table_scroll::wheel_dx(dx, dy, shift);
    if h == 0. {
        Wheel::Vertical
    } else if nowrap {
        Wheel::Body(h)
    } else if on_table {
        Wheel::Table(h)
    } else {
        Wheel::Vertical
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 見えているカーソルでは動かさず_はみ出したら余白の内側まで動かす() {
        // 見えている所のカーソルでは動かさない（ホイールでずらした位置を保つ）
        assert_eq!(follow(100., 300., 5., 400.), 100.);
        // 右にはみ出したら、右端から余白の内側に来るまで
        assert_eq!(follow(0., 500., 5., 400.), 105.);
        // 左にはみ出したら、左端から余白の内側に来るまで。0 より左へは行かない
        assert_eq!(follow(300., 200., 5., 400.), 195.);
        assert_eq!(follow(300., 3., 5., 400.), 0.);
    }

    #[test]
    fn ずらせる量は中身が見せる幅を越えた分だけ() {
        assert_eq!(max_offset(1000., 400.), 600.);
        assert_eq!(max_offset(300., 400.), 0.);
    }

    #[test]
    fn 一番広い行を覚え_狭い行では変えない() {
        let mut w = Widest::default();
        w.observe(800., 1);
        w.observe(500., 3);
        assert_eq!(
            w,
            Widest {
                width: 800.,
                line: 1
            }
        );
        w.observe(900., 5);
        assert_eq!((w.width, w.line), (900., 5));
    }

    #[test]
    fn 覚えた行に編集が触れたら忘れ_前の編集では番号をずらす() {
        let mut w = Widest {
            width: 800.,
            line: 10,
        };
        // 前の 2 行を 5 行に: 3 行後ろへ
        w.map_lines(2..4, 5);
        assert_eq!((w.width, w.line), (800., 13));
        // 前の 3 行を 1 行に: 2 行前へ
        w.map_lines(0..3, 1);
        assert_eq!((w.width, w.line), (800., 11));
        // 後ろの編集では変えない
        w.map_lines(20..21, 3);
        assert_eq!((w.width, w.line), (800., 11));
        // 覚えた行を組み直したら忘れる（その行は短くなったかもしれない）
        w.map_lines(11..12, 1);
        assert_eq!(w, Widest::default());
        // 覚えた行を含む範囲を消しても忘れる
        let mut w = Widest {
            width: 800.,
            line: 10,
        };
        w.map_lines(8..12, 1);
        assert_eq!(w.width, 0.);
    }

    #[test]
    fn ずらせる量は_広い方の尻の後ろに2pxを足した幅が見せる幅を越えた分() {
        // 一番広い行の尻が 1000px、見せる幅が 400px: 尻が右の端から 2px の所に来るまで
        assert_eq!(body_max(1000., 0., 400.), 602.);
        // まだ測っていない行のカーソルの方が右なら、カーソルまで
        assert_eq!(body_max(0., 700., 400.), 302.);
        // 収まれば 0
        assert_eq!(body_max(300., 100., 400.), 0.);
    }

    #[test]
    fn ドラッグの横の送りは_端から6pxの内側で8px_外ではみ出した分の0点7倍を足す() {
        // 見える所が 100〜500
        assert_eq!(drag_speed(300., 100., 500.), 0.);
        assert_eq!(drag_speed(494., 100., 500.), 8.);
        assert_eq!(drag_speed(510., 100., 500.), 15.);
        assert_eq!(drag_speed(106., 100., 500.), -8.);
        assert_eq!(drag_speed(80., 100., 500.), -22.);
    }

    #[test]
    fn 窓の座標と本文の座標は_ずらす量を挟んで行き来する() {
        // 字の頭が窓の 50px、40px だけ左へずらしている: 窓の 70px は本文の 60px
        assert_eq!(to_content(70., 50., 40.), 60.);
        assert_eq!(to_window(60., 50., 40.), 70.);
        // 上下の移動で保つ列: ずらす量が変わっても、同じ本文の x は、ずらした分だけ窓の上で動く
        let goal = to_content(70., 50., 40.);
        assert_eq!(to_window(goal, 50., 100.), 10.);
    }

    #[test]
    fn ホイールは_折り返さないときは本文へ_折り返すときは表のソースの上だけ表へ() {
        // 折り返さない: 横のホイール・Shift+ホイールは本文へ（表のソースの上でも）
        assert_eq!(route_wheel(-30., 0., false, true, false), Wheel::Body(30.));
        assert_eq!(route_wheel(0., -40., true, true, true), Wheel::Body(40.));
        // 縦のホイールは縦のまま
        assert_eq!(route_wheel(0., -40., false, true, false), Wheel::Vertical);
        // 折り返す: 表のソースの上だけ表へ。ほかでは横に動かさない
        assert_eq!(route_wheel(-30., 0., false, false, true), Wheel::Table(30.));
        assert_eq!(route_wheel(-30., 0., false, false, false), Wheel::Vertical);
    }
}
