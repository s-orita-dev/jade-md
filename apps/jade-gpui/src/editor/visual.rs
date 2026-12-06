//! 折り返した行の中での上下移動（見た目の行単位）の計算

use gpui::{Pixels, px};
use std::ops::Range;

/// 上下キーで動いた先が、同じ論理行の中か、前後の論理行か
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Step {
    /// 同じ論理行の、この高さの見た目の行へ
    Within(Pixels),
    /// 前の論理行の、最後の見た目の行へ
    PrevLine,
    /// 次の論理行の、最初の見た目の行へ
    NextLine,
}

/// カーソルの上端 `caret_top` から 1 行上か下へ動いた先を決める。
/// `top`・`bottom` は、その論理行（折り返しを含む）の上端と下端。
pub fn step(
    caret_top: Pixels,
    line_height: Pixels,
    top: Pixels,
    bottom: Pixels,
    down: bool,
) -> Step {
    // 見た目の行の真ん中を狙う（境目ちょうどだと、どちらの行か揺れるため）
    let mid = caret_top + line_height / 2.;
    let y = if down {
        mid + line_height
    } else {
        mid - line_height
    };
    if y < top {
        Step::PrevLine
    } else if y >= bottom {
        Step::NextLine
    } else {
        Step::Within(y)
    }
}

/// PageUp / PageDown で 1 回に動く高さ。CodeMirror の pageInfo と同じく、見えている高さから 5px を引く（1 行より小さくしない）
pub fn page_height(viewport: Pixels, line_height: Pixels) -> Pixels {
    (viewport - px(5.)).max(line_height)
}

/// 画面の高さ `y` にある行（PageUp / PageDown の行き先）
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PageHit {
    /// この行の、この高さ（行の中に収めた高さ）
    Row(usize, Pixels),
    /// 描いたどの行よりも上。いちばん上に描いた行の番号
    Above(usize),
    /// 描いたどの行よりも下。いちばん下に描いた行の番号
    Below(usize),
}

/// 描いた行（行の番号, 上端, 下端。上から順）から、高さ `y` にある行を選ぶ。
/// 行と行の間（段落の間・図の所）なら、近い方の行に寄せる。描いた行が無ければ None
pub fn page_hit(rows: &[(usize, Pixels, Pixels)], y: Pixels) -> Option<PageHit> {
    let &(first, first_top, _) = rows.first()?;
    let &(last, _, last_bottom) = rows.last()?;
    if y < first_top {
        return Some(PageHit::Above(first));
    }
    if y >= last_bottom {
        return Some(PageHit::Below(last));
    }
    let distance = |&(_, top, bottom): &(usize, Pixels, Pixels)| -> f32 {
        f32::from(top - y).max(f32::from(y - bottom)).max(0.)
    };
    let &(line, top, bottom) = rows
        .iter()
        .min_by(|a, b| distance(a).total_cmp(&distance(b)))?;
    Some(PageHit::Row(line, y.max(top).min(bottom - px(1.))))
}

/// カーソルの四角の上下に取る余白（@codemirror/view の scrollIntoView の yMargin: 5）
pub const CARET_MARGIN: f32 = 5.;

/// 画面（上端, 下端）とカーソル（上端, 下端）から、カーソルを見せるのに送る量（正は下へ。0 なら送らない）。
/// CodeMirror 6 の scrollIntoView（y: nearest、yMargin 5）と同じく、カーソルの上下に 5px の余白が取れていれば送らず、
/// 取れていなければ近い方の端に余白を残して合わせる。行（項目）の全部は見せない: 行の全部を見せると、見出しの上の余白が
/// 切れているだけで余白の分だけ送り、下で切れた段落へ入ると段落の全部が見えるまで送った（2026-12-04。cases/key-reveal-row.test.mjs）。
/// 1 画面より高い行でも、カーソルの所だけを見せる（行の頭へ戻さない）
pub fn reveal(viewport: (Pixels, Pixels), caret: (Pixels, Pixels)) -> Pixels {
    let m = px(CARET_MARGIN);
    if caret.0 < viewport.0 + m {
        caret.0 - (viewport.0 + m)
    } else if caret.1 > viewport.1 - m {
        caret.1 - (viewport.1 - m)
    } else {
        px(0.)
    }
}

/// Home / End の行き先（CodeMirror の moveByLineBoundary）。まず見た目の行（折り返した段）の端へ動き、
/// すでにそこにいれば論理行の端へ。Home が論理行の頭に来たときは、字下げの後ろへ（すでにそこにいれば頭のまま）。
/// `line` は論理行、`row` はカーソルのある見た目の行の（頭, 終わり）、`indent` は字下げの長さ（すべて本文の位置）
pub fn line_boundary(
    head: usize,
    line: Range<usize>,
    row: Range<usize>,
    indent: usize,
    forward: bool,
) -> usize {
    let (row_edge, line_edge) = if forward {
        (row.end, line.end)
    } else {
        (row.start, line.start)
    };
    let moved = if row_edge == head {
        line_edge
    } else {
        row_edge
    };
    // 論理行の頭に来たら、字下げの後ろへ（すでにそこにいれば頭のまま）
    if !forward && moved == line.start && indent > 0 && head != line.start + indent {
        return line.start + indent;
    }
    moved
}
#[cfg(test)]
mod tests {
    use super::*;

    // カーソルを見せる量: カーソルの上下に 5px の余白（CodeMirror 6 の yMargin。tools/cm-parity の Electron 版の欄で測った値）
    #[test]
    fn カーソルの上下に余白を取って見せる() {
        let vp = (px(100.), px(500.));
        // 余白が取れていれば送らない（行の上の余白・下の段が画面の外に切れていても、カーソルの段だけを見る）
        assert_eq!(reveal(vp, (px(105.), px(134.))), px(0.));
        assert_eq!(reveal(vp, (px(466.), px(495.))), px(0.));
        // 上の端に 2px・0px・-3px: 上から 5px の所まで戻す
        assert_eq!(reveal(vp, (px(102.), px(131.))), px(-3.));
        assert_eq!(reveal(vp, (px(100.), px(129.))), px(-5.));
        assert_eq!(reveal(vp, (px(97.), px(126.))), px(-8.));
        // 下の端に 2px・0px・-3px: 下から 5px の所まで送る
        assert_eq!(reveal(vp, (px(469.), px(498.))), px(3.));
        assert_eq!(reveal(vp, (px(471.), px(500.))), px(5.));
        assert_eq!(reveal(vp, (px(474.), px(503.))), px(8.));
        // 遠く外れていても、近い方の端に余白を残して合わせる（R138: 打った字で折り返した後の段が、画面の下へはみ出した）
        assert_eq!(reveal(vp, (px(600.), px(629.))), px(134.));
        assert_eq!(reveal(vp, (px(-100.), px(-71.))), px(-205.));
    }

    // レビュー 2 の細かい 11: Home・End は、折り返した見た目の行の端へ（CodeMirror の moveByLineBoundary）
    #[test]
    fn 折り返した行の_home_end() {
        // 30 字の論理行が段に折り返す（段の範囲は、呼ぶ側の visual_row が描いた配置から求める）
        let line = 0..30;
        assert_eq!(line_boundary(15, line.clone(), 10..19, 0, false), 10);
        assert_eq!(line_boundary(15, line.clone(), 10..19, 0, true), 19);
        // すでに段の端にいれば、論理行の端へ
        assert_eq!(line_boundary(10, line.clone(), 10..19, 0, false), 0);
        assert_eq!(line_boundary(19, line.clone(), 10..19, 0, true), 30);
        // 最後の段の End は論理行の末尾
        assert_eq!(line_boundary(25, line.clone(), 20..30, 0, true), 30);
        // 字下げ: 最初の段の Home は字下げの後ろへ、そこにいれば頭へ
        assert_eq!(line_boundary(5, line.clone(), 0..9, 2, false), 2);
        assert_eq!(line_boundary(2, line.clone(), 0..9, 2, false), 0);
        // 2 段目の頭から Home: 論理行の頭に来るので、字下げの後ろへ
        assert_eq!(line_boundary(10, line, 10..19, 2, false), 2);
    }

    #[test]
    fn 一画面の高さ() {
        assert_eq!(page_height(px(600.), px(20.)), px(595.));
        // 画面が 1 行より低くても、1 行は動く
        assert_eq!(page_height(px(10.), px(20.)), px(20.));
    }

    #[test]
    fn 高さから行を選ぶ() {
        let rows = [
            (3, px(0.), px(20.)),
            (4, px(30.), px(90.)),
            (6, px(100.), px(120.)),
        ];
        assert_eq!(page_hit(&rows, px(50.)), Some(PageHit::Row(4, px(50.))));
        // 行の間は近い方の行の端へ
        assert_eq!(page_hit(&rows, px(24.)), Some(PageHit::Row(3, px(19.))));
        assert_eq!(page_hit(&rows, px(97.)), Some(PageHit::Row(6, px(100.))));
        // 描いた行の外
        assert_eq!(page_hit(&rows, px(-5.)), Some(PageHit::Above(3)));
        assert_eq!(page_hit(&rows, px(120.)), Some(PageHit::Below(6)));
        assert_eq!(page_hit(&[], px(0.)), None);
    }

    #[test]
    fn 折り返した行の中で上下に動く() {
        // 3 段に折り返した行（高さ 20 × 3）
        let (top, bottom, lh) = (px(100.), px(160.), px(20.));
        assert_eq!(
            step(px(100.), lh, top, bottom, true),
            Step::Within(px(130.))
        );
        assert_eq!(
            step(px(120.), lh, top, bottom, true),
            Step::Within(px(150.))
        );
        assert_eq!(
            step(px(140.), lh, top, bottom, false),
            Step::Within(px(130.))
        );
        assert_eq!(
            step(px(120.), lh, top, bottom, false),
            Step::Within(px(110.))
        );
    }

    #[test]
    fn 端の段からは前後の行へ() {
        let (top, bottom, lh) = (px(100.), px(160.), px(20.));
        assert_eq!(step(px(140.), lh, top, bottom, true), Step::NextLine);
        assert_eq!(step(px(100.), lh, top, bottom, false), Step::PrevLine);
        // 折り返していない行
        assert_eq!(step(px(0.), lh, px(0.), px(20.), true), Step::NextLine);
        assert_eq!(step(px(0.), lh, px(0.), px(20.), false), Step::PrevLine);
    }

    /// 字の頭の x（`starts`）と、字ごとのバイト数（`bytes`）から、1 つの字形の並びの行を組む
    fn shaped(starts: &[f32], bytes: usize, width: f32) -> gpui::LineLayout {
        gpui::LineLayout {
            font_size: px(14.),
            width: px(width),
            ascent: px(10.),
            descent: px(4.),
            runs: vec![gpui::ShapedRun {
                font_id: gpui::FontId(0),
                glyphs: starts
                    .iter()
                    .enumerate()
                    .map(|(i, &x)| gpui::ShapedGlyph {
                        id: gpui::GlyphId::default(),
                        position: gpui::point(px(x), px(0.)),
                        index: i * bytes,
                        is_emoji: false,
                    })
                    .collect(),
            }],
            len: starts.len() * bytes,
        }
    }

    /// クリック・↑↓の行き先は、点に近い方の字の境目（GPUI の LineLayout::closest_index_for_x。CodeMirror の posAtCoords）。
    /// 行の最後の字の左半分なら、その字の前（上流の GPUI は、行の最後の字の上では行の終わりを返していた。レビュー 14 の 1）
    #[test]
    fn 点に近い方の字の境目() {
        // 全角 3 字（各 14px、3 バイト）
        let l = shaped(&[0., 14., 28.], 3, 42.);
        let at = |x: f32| l.closest_index_for_x(px(x));
        // 行の頭の字の左 1/4・右 1/4、真ん中の字
        assert_eq!(at(3.5), 0);
        assert_eq!(at(10.5), 3);
        assert_eq!(at(17.5), 3);
        assert_eq!(at(24.5), 6);
        // 行の最後の字の左 1/4・右 1/4
        assert_eq!(at(31.5), 6);
        assert_eq!(at(38.5), 9);
        // 行の左・右の外（右の余白）
        assert_eq!(at(-5.), 0);
        assert_eq!(at(100.), 9);
        // 半角 3 字（各 7px）の最後の字
        let l = shaped(&[0., 7., 14.], 1, 21.);
        assert_eq!(l.closest_index_for_x(px(15.5)), 2);
        assert_eq!(l.closest_index_for_x(px(19.5)), 3);
        // 1 字だけの行
        let l = shaped(&[0.], 3, 14.);
        assert_eq!(l.closest_index_for_x(px(3.)), 0);
        assert_eq!(l.closest_index_for_x(px(11.)), 3);
        // 空の行
        let l = shaped(&[], 1, 0.);
        assert_eq!(l.closest_index_for_x(px(5.)), 0);
    }
}
