//! Electron 版の selection.test.js を書き起こしたケース（tools/e2e/cases/selection.test.mjs）が使う、状態と命令。
//! 足し方は tools/e2e/README.md の「状態の出口を足す」。
//!
//! Electron 版のケースは、画面を撮って、決めた点の画素の色を見る。jade-rs の E2E は窓を隠して描くので、撮った画面は無い。
//! 代わりに、前の描画で描いた四角（GPUI の painted_quads。描いた順）の地の色を、その点で描いた順に重ねて色を求める。
//! 字（glyph）・画像（図・数式）・線の形（path）・影・すりガラスの透け（OS が重ねる）は入らないので、文字の無い所の、四角の地だけを見る

use super::prelude::*;
use gpui::point;

/// 状態の `selection` の段: `selection`: 選択の色 [r, g, b]（0〜255。Electron 版の var(--selection)）
pub(super) fn state(
    _app: &mut JadeApp,
    _window: &mut Window,
    _cx: &mut Context<JadeApp>,
) -> Option<Value> {
    let c = crate::theme::selection();
    Some(json!({ "selection": rgb(c.r, c.g, c.b) }))
}

/// `selection.<名前>` の命令（知らない名前なら None）
///   - `colors` {points: [[x, y], …]}: 点ごとの、描いた四角の地を描いた順に重ねた色 [r, g, b]（ウィンドウの中の論理ピクセル）。
///     下地は、すりガラスの DWM の Acrylic が前面でないとき・描かれないときに戻る単色（明 #f3f3f3 / 暗 #202020。themes.css 306〜308 行。glass.rs）。
///     すりガラスで窓が透ける所の実際の色は OS が後ろを重ねて決めるので分からないが、黒にすると、半透明の地の重なりが
///     1 枚違うだけで色が大きく沈み、画面とかけ離れた（R92。窓枠でバーの色の二重塗りを外したとき）。すりガラスでなければ地は不透明なので、下地は効かない。
///     `base`: [r, g, b] を渡すと、その色を下地にする（後ろが黒・白のときの見え方。地の重なりの数を比べるため。glass.test.mjs）
pub(super) fn command(
    _app: &mut JadeApp,
    name: &str,
    req: &Value,
    window: &mut Window,
    _cx: &mut Context<JadeApp>,
) -> Option<Result<Value, String>> {
    if name != "colors" {
        return None;
    }
    let base: Option<[f32; 3]> = req
        .get("base")
        .and_then(|b| serde_json::from_value(b.clone()).ok());
    let points: Vec<[f32; 2]> = req
        .get("points")
        .and_then(|p| serde_json::from_value(p.clone()).ok())
        .unwrap_or_default();
    let mut quads = window.painted_quads();
    quads.sort_by_key(|q| q.order);
    let out: Vec<Value> = points
        .iter()
        .map(|&[x, y]| {
            let at = point(px(x), px(y));
            let (mut r, mut g, mut b) = match base {
                Some([r, g, b]) => (r / 255., g / 255., b / 255.),
                None => {
                    let v = if crate::theme::is_dark() { 0x20 } else { 0xf3 } as f32 / 255.;
                    (v, v, v)
                }
            };
            for q in quads.iter().filter(|q| q.visible.contains(&at)) {
                // 枠線の内側なら地の色、枠線の上なら枠線の色（角の丸みは見ない）
                let (bx, w) = (q.bounds, q.border_widths);
                let on_border = x < f32::from(bx.left() + w.left)
                    || x >= f32::from(bx.right() - w.right)
                    || y < f32::from(bx.top() + w.top)
                    || y >= f32::from(bx.bottom() - w.bottom);
                let fill = if on_border {
                    Some(q.border_color)
                } else {
                    q.background
                };
                let Some(fill) = fill else { continue };
                let c = gpui::Rgba::from(fill);
                r = c.r * c.a + r * (1. - c.a);
                g = c.g * c.a + g * (1. - c.a);
                b = c.b * c.a + b * (1. - c.a);
            }
            rgb(r, g, b)
        })
        .collect();
    Some(Ok(json!(out)))
}

fn rgb(r: f32, g: f32, b: f32) -> Value {
    json!([r, g, b].map(|v| (v.clamp(0., 1.) * 255.).round() as u8))
}
