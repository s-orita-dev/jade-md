//! 紙の頭（題とタグの欄）を、本文と一緒にスクロールさせる（Electron 版の index.html 150〜159 行。
//! .e-scroll の中に .e-title・.e-tags・.e-body が並び、1 枚の紙として一緒に流れる）。
//!
//! 本文は見えている行だけを描く一覧（gpui の list）なので、題とタグの欄は一覧の外（app/render.rs）で描き、
//! 一覧の 1 行目の上に欄の高さの余白を取って、欄をその余白に重ねる。欄の位置は、一覧のスクロールの量から決める。

use gpui::ListOffset;

/// 一覧の上の余白（editor/render.rs の list の py_2）。この余白はスクロールしない
pub const LIST_PAD_TOP: f32 = 8.;

/// 紙の頭の、一覧の上端からの位置（px）。1 行目が見えていなければ、頭は上へ流れて見えないので None
pub fn head_top(scroll: ListOffset) -> Option<f32> {
    (scroll.item_ix == 0).then(|| LIST_PAD_TOP - f32::from(scroll.offset_in_item))
}

/// 本文の下の空き（px）。Electron 版の .e-page の padding-bottom: 30vh（style.css 446 行）。`window_h` は窓の中の高さ。
/// 紙の頭のある編集欄（メモのタブ）だけに付ける（ヘルプは 40px の別の決まり、リンクのプレビューには空きが無い）
pub fn tail_space(window_h: f32, has_head: bool) -> f32 {
    if has_head { window_h * 3. / 10. } else { 0. }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::px;

    #[test]
    fn 本文の下に窓の高さの_30_パーセントの空き() {
        assert_eq!(tail_space(800., true), 240.);
        assert_eq!(tail_space(1000., true), 300.);
        // 紙の頭の無い編集欄（ヘルプ・リンクのプレビュー）には付けない
        assert_eq!(tail_space(800., false), 0.);
    }

    #[test]
    fn 頭は本文と一緒に上へ流れる() {
        // 先頭にいるときは、一覧の上の余白のすぐ下
        let top = ListOffset {
            item_ix: 0,
            offset_in_item: px(0.),
        };
        assert_eq!(head_top(top), Some(LIST_PAD_TOP));
        // 1 行目の中まで流したら、その分だけ上へ
        let some = ListOffset {
            item_ix: 0,
            offset_in_item: px(30.),
        };
        assert_eq!(head_top(some), Some(LIST_PAD_TOP - 30.));
        // 2 行目より先まで流したら、頭は見えない
        let past = ListOffset {
            item_ix: 3,
            offset_in_item: px(0.),
        };
        assert_eq!(head_top(past), None);
    }
}
