//! 押した点から求めた位置を、書記素（見た目の 1 文字）の境目にそろえる。本文（editor/render.rs）と入力欄（text_input.rs）で使う。
//!
//! GPUI の closest_index_for_x は字形（glyph）ごとに近い方の境目を返す。国旗・か＋結合の濁点・e＋結合のアクセントのように、
//! 1 つの書記素が 2 つ以上の字形で描かれると、書記素の途中を返すことがある。また DirectWrite は「か＋゛」の 2 つの字形の
//! どちらにも書記素の頭の位置を付けるので、右半分を押しても書記素の頭（境目）が返る。CodeMirror（Electron 版）の
//! posAtCoords は点に近い方の書記素の境目を返すので、返った位置のまわりの書記素の境目から、点に近いものを選び直す

use unicode_segmentation::GraphemeCursor;

/// GPUI が返した位置 `ix`（`text` の中のバイトの位置）のまわりの書記素の境目（`ix` の前の境目・その前・その次）から、
/// 点の横の位置 `x` にいちばん近いものを返す。`x_of(i)` は境目 `i` を描く横の位置（押した段に描かない境目・求められない
/// 境目は None で、選ばない）。どれも求められなければ、`ix` の前の境目
pub fn round_to_grapheme(
    text: &str,
    ix: usize,
    x: f32,
    x_of: impl Fn(usize) -> Option<f32>,
) -> usize {
    let mut ix = ix.min(text.len());
    while !text.is_char_boundary(ix) {
        ix -= 1;
    }
    // ix のまわりの書記素の境目だけを求める（行の頭から数えると、長い 1 行でドラッグの動きごとに行の長さだけかかる）
    let len = text.len();
    let step = |from: usize, forward: bool| {
        let mut c = GraphemeCursor::new(from, len, true);
        let next = if forward {
            c.next_boundary(text, 0)
        } else {
            c.prev_boundary(text, 0)
        };
        next.ok().flatten()
    };
    let floor = if GraphemeCursor::new(ix, len, true)
        .is_boundary(text, 0)
        .unwrap_or(true)
    {
        ix
    } else {
        step(ix, false).unwrap_or(0)
    };
    let near: Vec<(usize, f32)> = [step(floor, false), Some(floor), step(floor, true)]
        .into_iter()
        .flatten()
        .filter_map(|b| x_of(b).map(|bx| (b, (bx - x).abs())))
        .collect();
    let Some(min) = near.iter().map(|&(_, d)| d).min_by(f32::total_cmp) else {
        return floor;
    };
    // 同じ近さなら、前の境目。CodeMirror の posAtCoords は、x が字の真ん中より右のときだけ後ろに着く
    //   （@codemirror/view dist/index.js 4019 行）。↑↓ の横の位置は窓と本文の座標を行き来して求めるので、字のちょうど
    //   真ん中に来ても f32 の端数で後ろの方がわずかに近く出る（表の本文で 3e-5。窓の大きさしだいで前にも後ろにもなった）。
    //   その端数より大きく、画面で見分けられる差より小さい幅（Chromium の配置の最小の単位、1/64px）までを同じ近さとみる
    const TIE: f32 = 1. / 64.;
    near.iter()
        .find(|&&(_, d)| d - min <= TIE)
        .map_or(floor, |&(b, _)| b)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 字ごとに 10px の幅で描くとみた、境目の横の位置（書記素の中の字形は、書記素の頭からの字の数で並べる）
    fn x_of(text: &str) -> impl Fn(usize) -> Option<f32> + '_ {
        move |i| Some(text[..i].chars().count() as f32 * 10.)
    }

    #[test]
    fn 書記素の途中なら近い方の境目() {
        // 行の終わりの国旗（🇺🇸 は字 2 つ。x の 30〜50 に描く）
        let t = "x🇯🇵🇺🇸";
        let us = t.find("🇺🇸").unwrap();
        let mid = us + "🇺".len();
        assert_eq!(
            round_to_grapheme(t, mid, 45., x_of(t)),
            t.len(),
            "国旗の 3/4 の所"
        );
        assert_eq!(
            round_to_grapheme(t, mid, 48., x_of(t)),
            t.len(),
            "国旗の右端の近く"
        );
        assert_eq!(round_to_grapheme(t, mid, 35., x_of(t)), us, "国旗の左 1/4");
        // 国旗が 2 つ続く行の途中（🇯🇵 の右半分）
        let jp_mid = 1 + "🇯".len();
        assert_eq!(
            round_to_grapheme(t, jp_mid, 26., x_of(t)),
            us,
            "続く国旗の途中"
        );
        // か＋結合の濁点（U+3099）・e＋結合のアクセント（U+0301）
        let t = "xか\u{3099}y";
        let mid = 1 + "か".len();
        assert_eq!(
            round_to_grapheme(t, mid, 25., x_of(t)),
            mid + "\u{3099}".len(),
            "が の右半分"
        );
        assert_eq!(round_to_grapheme(t, mid, 12., x_of(t)), 1, "が の左半分");
        let t = "e\u{301}";
        assert_eq!(round_to_grapheme(t, 1, 15., x_of(t)), t.len(), "é の右半分");
        // ZWJ の家族・肌の色（書記素の途中に当たったとき）
        let t = "a👨‍👩‍👧";
        assert_eq!(
            round_to_grapheme(t, 1 + "👨".len(), 50., x_of(t)),
            t.len(),
            "家族の後ろの方"
        );
        let t = "a👍🏽";
        assert_eq!(
            round_to_grapheme(t, 1 + "👍".len(), 22., x_of(t)),
            t.len(),
            "肌の色の右の方"
        );
        // DirectWrite は「か＋゛」の 2 つの字形に、どちらも書記素の頭の位置を付ける。GPUI は書記素の頭（境目）を返すので、
        // 境目でも、隣の書記素の境目の方が点に近ければそちらへ
        let t = "xがy";
        assert_eq!(
            round_to_grapheme(t, 1, 25., x_of(t)),
            1 + "が".len(),
            "が の右半分（境目が来たとき）"
        );
        assert_eq!(
            round_to_grapheme(t, 1, 12., x_of(t)),
            1,
            "が の左半分（境目が来たとき）"
        );
        // 求められない境目（ほかの段に描く所）は比べない
        let row = |i: usize| if i <= 2 { Some(i as f32 * 10.) } else { None };
        assert_eq!(
            round_to_grapheme("abcdef", 2, 29., row),
            2,
            "ほかの段の境目は選ばない"
        );
        // 書記素の境目で、点もその境目なら、そのまま（行の外の位置は行の終わり）
        assert_eq!(round_to_grapheme("abc", 2, 20., x_of("abc")), 2);
        assert_eq!(round_to_grapheme("abc", 9, 30., x_of("abc")), 3);
    }

    #[test]
    fn 字のちょうど真ん中なら前の境目() {
        // 表の本文で、区切りの行の尻から ↓ を押したときに測った値（隠した記法を除いた行「| 1 | 太 |」。2026-12-12）。
        //   399.2 は「太」の左 392.0・右 406.4 のちょうど真ん中だが、f32 では右の方が 3e-5 だけ近く出る。
        //   CodeMirror の posAtCoords は x が真ん中より右のときだけ後ろに着く（@codemirror/view dist/index.js 4019 行）
        let t = "| 1 | 太 |";
        let tai = t.find('太').unwrap();
        let x_of = |i: usize| {
            Some(match i {
                i if i == tai => 392.0,
                i if i == tai + '太'.len_utf8() => 406.4,
                i => 392.0 + (i as f32 - tai as f32) * 7.2,
            })
        };
        // GPUI が後ろの境目を返しても、前の境目を返しても、前の境目に着く
        assert_eq!(
            round_to_grapheme(t, tai + '太'.len_utf8(), 399.2, x_of),
            tai
        );
        assert_eq!(round_to_grapheme(t, tai, 399.2, x_of), tai);
        // 真ん中より目に見えて右なら、後ろ
        assert_eq!(
            round_to_grapheme(t, tai, 399.3, x_of),
            tai + '太'.len_utf8()
        );
    }
}
