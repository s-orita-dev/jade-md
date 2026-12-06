//! 欄に収まらない 1 行の文字を、端で「…」を付けて切る部品（Electron 版の `text-overflow: ellipsis`）。
//!
//! GPUI 0.2.2 の `truncate()`（`text_ellipsis`）は、文字の寸法を 1 フレームの中で最初に測った値のまま使い回す
//! （`elements/text.rs` の TextLayout::layout。折り返さない文字は、幅が決まった後の計測でも最初の大きさを返す）。
//! 横に並べた欄では最初の計測が「幅の決まっていない、中身の最大幅」なので、切る位置が決まらず、
//! `overflow_hidden` で字の途中から隠れるだけになる。この部品は、計測では幅を使い回さず、描くときに
//! 決まった幅で切る。使い方: `div().min_w_0().child(ellipsis(名前))`（親の欄の幅で切る）。

use std::ops::Range;

use gpui::{
    App, AvailableSpace, Bounds, Element, ElementId, GlobalElementId, HighlightStyle,
    InspectorElementId, IntoElement, LayoutId, Pixels, SharedString, Style, TextRun, TextStyle,
    Window, px, relative, size,
};

/// 切るときに後ろへ付ける文字
pub const ELLIPSIS: &str = "…";

/// GPUI の `truncate_line` で切った後（`cut` は `line` の頭に「…」を付けたもの。`runs` は切った後の区切り）の切り口を、
/// 書記素（見た目の 1 文字）の境目まで戻す
fn snap_to_grapheme(line: &str, cut: SharedString, runs: &mut Vec<TextRun>) -> SharedString {
    use unicode_segmentation::UnicodeSegmentation;
    let Some(keep) = cut.len().checked_sub(ELLIPSIS.len()) else {
        return cut;
    };
    // 切った位置より手前で、最後の書記素の境目
    let at = line
        .grapheme_indices(true)
        .map(|(i, _)| i)
        .chain(std::iter::once(line.len()))
        .take_while(|&i| i <= keep)
        .last()
        .unwrap_or(0);
    if at == keep {
        return cut;
    }
    // 戻した分だけ、後ろの区切りから減らす（「…」は最後の区切りの続きのまま）
    let mut drop = keep - at;
    while drop > 0 {
        let n = runs.len();
        let Some(last) = runs.last_mut() else {
            break;
        };
        let body = last.len.saturating_sub(ELLIPSIS.len());
        if body > drop || n == 1 {
            last.len -= drop.min(body);
            break;
        }
        // 最後の区切りの文字がすべて消える: その区切りを捨て、「…」を 1 つ前の区切りに付ける
        drop -= body;
        runs.pop();
        if let Some(prev) = runs.last_mut() {
            prev.len += ELLIPSIS.len();
        }
    }
    format!("{}{ELLIPSIS}", &line[..at]).into()
}

/// 1 行（`lines` で決めた行数まで）の文字。収まらなければ端で「…」を付けて切る
pub struct Ellipsis {
    text: SharedString,
    highlights: Vec<(Range<usize>, HighlightStyle)>,
    /// 何行まで出すか（1 なら折り返さない）
    max_lines: usize,
}

/// `text` を 1 行で出し、欄に収まらなければ端で「…」を付けて切る。改行は空白にする
pub fn ellipsis(text: impl Into<SharedString>) -> Ellipsis {
    let text: SharedString = text.into();
    let text = if text.contains(['\n', '\r']) {
        text.replace(['\n', '\r'], " ").into()
    } else {
        text
    };
    Ellipsis {
        text,
        highlights: Vec::new(),
        max_lines: 1,
    }
}

impl Ellipsis {
    /// 一部の文字の見た目を変える（検索の一致など。`StyledText::with_highlights` と同じ）
    pub fn with_highlights(
        mut self,
        highlights: impl IntoIterator<Item = (Range<usize>, HighlightStyle)>,
    ) -> Self {
        self.highlights = highlights.into_iter().collect();
        self
    }

    /// 欄の幅で折り返し、`n` 行まで出す（`-webkit-line-clamp: n` と同じ。収まらなければ最後の行の端に「…」）
    pub fn lines(mut self, n: usize) -> Self {
        self.max_lines = n.max(1);
        self
    }
}

/// 文字の見た目の区切り（`highlights` の範囲で見た目を変える）。範囲は重ならず、文字の区切りにあること
pub fn runs_of(
    text: &str,
    style: &TextStyle,
    highlights: &[(Range<usize>, HighlightStyle)],
) -> Vec<TextRun> {
    let mut sorted: Vec<&(Range<usize>, HighlightStyle)> = highlights
        .iter()
        .filter(|(r, _)| r.start < r.end && r.end <= text.len())
        .collect();
    sorted.sort_by_key(|(r, _)| r.start);
    let mut runs = Vec::new();
    let mut at = 0;
    for (r, h) in sorted {
        if r.start < at {
            continue; // 重なった範囲は、前のものだけ
        }
        if r.start > at {
            runs.push(style.to_run(r.start - at));
        }
        runs.push(style.clone().highlight(*h).to_run(r.end - r.start));
        at = r.end;
    }
    if at < text.len() || runs.is_empty() {
        runs.push(style.to_run(text.len() - at));
    }
    runs
}

/// 描くのに要るもの（計測のときに作る）
pub struct Layout {
    style: TextStyle,
    runs: Vec<TextRun>,
    font_size: Pixels,
    line_height: Pixels,
    max_lines: usize,
    /// 切らずに 1 行に組んだときの幅
    full: Pixels,
}

impl IntoElement for Ellipsis {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for Ellipsis {
    type RequestLayoutState = Layout;
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        _cx: &mut App,
    ) -> (LayoutId, Layout) {
        let style = window.text_style();
        let font_size = style.font_size.to_pixels(window.rem_size());
        let line_height = style
            .line_height
            .to_pixels(font_size.into(), window.rem_size());
        let runs = runs_of(&self.text, &style, &self.highlights);
        let full = window
            .text_system()
            .shape_line(self.text.clone(), font_size, &runs, None)
            .width;
        // 中身の幅は文字の幅のまま（短い名前は詰める）。欄が狭ければ縮み、描くときに切る
        let mut layout_style = Style::default();
        layout_style.min_size.width = px(0.).into();
        layout_style.max_size.width = relative(1.).into();
        let (text, measure_runs, max_lines) = (self.text.clone(), runs.clone(), self.max_lines);
        let id =
            window.request_measured_layout(layout_style, move |known, available, window, _| {
                let width = measured_width(known.width, available.width, full);
                // 折り返すときは、その幅で何行になるか（max_lines まで）
                let n = if max_lines > 1 && width < full {
                    line_count(window, &text, font_size, &measure_runs, width).min(max_lines)
                } else {
                    1
                };
                size(width, line_height * n as f32)
            });
        (
            id,
            Layout {
                style,
                runs,
                font_size,
                line_height,
                max_lines: self.max_lines,
                full,
            },
        )
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _layout: &mut Layout,
        _window: &mut Window,
        _cx: &mut App,
    ) {
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        layout: &mut Layout,
        _prepaint: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        if layout.max_lines > 1 {
            return paint_lines(&self.text, layout, bounds, window, cx);
        }
        // 欄の幅で切る（収まれば、そのまま）
        let (text, runs) = if needs_cut(layout.full, bounds.size.width) {
            cut_line(
                &self.text,
                layout,
                &self.highlights,
                bounds.size.width,
                window,
            )
        } else {
            (self.text.clone(), layout.runs.clone())
        };
        let line = window
            .text_system()
            .shape_line(text, layout.font_size, &runs, None);
        // 一致した所の地の色など（runs の背景）を先に塗る（StyledText と同じ順）
        let painted = line
            .paint_background(bounds.origin, layout.line_height, window, cx)
            .and_then(|()| line.paint(bounds.origin, layout.line_height, window, cx));
        if let Err(e) = painted {
            crate::errlog::record("error", &format!("文字を描けません: {e}"));
        }
    }
}

/// 置かれた幅のずれ（画面の画素に合わせて置くと、幅が 1 画素未満狭くなる）として許す幅
const SNAP_SLACK: f32 = 1.;

/// 切るか。組んだ幅が、置かれた幅より SNAP_SLACK を超えて大きいときだけ切る。
/// 部品は自分の幅を文字の幅（例 21.01px）で答えるが、GPUI は画素の格子に切り下げて置く（拡大率 125% で 20.8px）ので、
/// 置かれた幅と比べると、ちょうど収まる文字まで切ってしまう（「メモ」が「…」に、「見積」が「見…」になっていた）
fn needs_cut(full: Pixels, width: Pixels) -> bool {
    full > width + px(SNAP_SLACK)
}

/// 切る位置（残す字の終わりのバイト）。`lefts` は字ごとの (始まりのバイト, 字の左端の位置)、`suffix` は「…」の幅。
/// 「…」を付けて `width` に収まる、いちばん長い頭を残す（Chrome の text-overflow: ellipsis と同じ。
/// GPUI の truncate_line は「より小さい」ときだけ残すので、ちょうど収まる頭が消えていた）。
/// 置いた幅の 1 画素未満のずれは、切るかの判断（needs_cut）と同じく許す
fn cut_index(lefts: &[(usize, f32)], suffix: f32, width: f32) -> usize {
    lefts
        .iter()
        .take_while(|&&(_, x)| x + suffix <= width + SNAP_SLACK)
        .last()
        .map_or(0, |&(ix, _)| ix)
}

/// 切ってよい位置（書記素＝見た目の 1 文字の始まり）と、そこまでの幅。結合の濁点や ZWJ でつないだ絵文字の
/// 途中では切らない（複数行で使う snap_to_grapheme と同じ決まり。レビュー 7 の 12）
fn grapheme_lefts(text: &str, x_of: impl Fn(usize) -> f32) -> Vec<(usize, f32)> {
    use unicode_segmentation::UnicodeSegmentation;
    text.grapheme_indices(true)
        .map(|(ix, _)| (ix, x_of(ix)))
        .collect()
}

/// `text` を `width` に収まるよう切り、後ろに「…」を付ける（見た目の区切りも、切った文字に合わせる）
fn cut_line(
    text: &SharedString,
    layout: &Layout,
    highlights: &[(Range<usize>, HighlightStyle)],
    width: Pixels,
    window: &mut Window,
) -> (SharedString, Vec<TextRun>) {
    let shaped =
        window
            .text_system()
            .shape_line(text.clone(), layout.font_size, &layout.runs, None);
    let lefts = grapheme_lefts(text, |ix| f32::from(shaped.x_for_index(ix)));
    let suffix_runs = [layout.style.to_run(ELLIPSIS.len())];
    let suffix = window
        .text_system()
        .shape_line(ELLIPSIS.into(), layout.font_size, &suffix_runs, None)
        .width;
    let ix = cut_index(&lefts, f32::from(suffix), f32::from(width));
    let cut: SharedString = format!("{}{ELLIPSIS}", &text[..ix]).into();
    // 強調の範囲は、残した頭の中だけ（「…」はふつうの見た目）
    let kept: Vec<(Range<usize>, HighlightStyle)> = highlights
        .iter()
        .filter(|(r, _)| r.start < ix)
        .map(|(r, h)| (r.start..r.end.min(ix), *h))
        .collect();
    let runs = runs_of(&cut, &layout.style, &kept);
    (cut, runs)
}

/// 計測で答える幅。決まった幅があればそれ、無ければ欄の幅までの文字の幅。
/// 切れる文字なので、最小の幅は 0（包む欄に min_w_0 が無くても縮められる）
fn measured_width(known: Option<Pixels>, available: AvailableSpace, full: Pixels) -> Pixels {
    known.unwrap_or(match available {
        AvailableSpace::Definite(w) => full.min(w),
        AvailableSpace::MinContent => px(0.),
        AvailableSpace::MaxContent => full,
    })
}

/// `width` で折り返したときの行数
fn line_count(
    window: &mut Window,
    text: &SharedString,
    font_size: Pixels,
    runs: &[TextRun],
    width: Pixels,
) -> usize {
    window
        .text_system()
        .shape_text(text.clone(), font_size, runs, Some(width), None)
        .map_or(1, |lines| {
            lines.iter().map(|l| l.wrap_boundaries().len() + 1).sum()
        })
}

/// 折り返して `max_lines` 行までで描く。収まらなければ、収まるまで後ろを削って「…」を付ける
/// （GPUI の line_clamp は、行の幅の合計で切るので、折り返しの余りで 3 行目に「…」が落ちて見えなくなる）
fn paint_lines(
    text: &SharedString,
    layout: &Layout,
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let width = bounds.size.width;
    let mut wrapper = cx
        .text_system()
        .line_wrapper(layout.style.font(), layout.font_size);
    let mut limit = width * layout.max_lines as f32;
    let (shown, runs) = loop {
        // 1 行に収まる文字は、折り返しも切りもしない
        if !needs_cut(layout.full, width) {
            break (text.clone(), layout.runs.clone());
        }
        let mut runs = layout.runs.clone();
        let t = wrapper.truncate_line(text.clone(), limit, ELLIPSIS, &mut runs);
        let t = snap_to_grapheme(text, t, &mut runs);
        let fits = line_count(window, &t, layout.font_size, &runs, width) <= layout.max_lines;
        if fits || limit <= width {
            break (t, runs);
        }
        limit -= width * 0.05;
    };
    let painted = window
        .text_system()
        .shape_text(
            shown,
            layout.font_size,
            &runs,
            Some(width),
            Some(layout.max_lines),
        )
        .and_then(|lines| {
            let mut origin = bounds.origin;
            for line in &lines {
                line.paint_background(
                    origin,
                    layout.line_height,
                    gpui::TextAlign::Left,
                    Some(bounds),
                    window,
                    cx,
                )?;
                line.paint(
                    origin,
                    layout.line_height,
                    gpui::TextAlign::Left,
                    Some(bounds),
                    window,
                    cx,
                )?;
                origin.y += layout.line_height * (line.wrap_boundaries().len() + 1) as f32;
            }
            Ok(())
        });
    if let Err(e) = painted {
        crate::errlog::record("error", &format!("文字を描けません: {e}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 結合の濁点や ZWJ でつないだ絵文字の途中では切らない（CSS の text-overflow と同じく書記素の単位。レビュー 7 の 12）
    #[test]
    fn 書記素の途中では切らない() {
        let style = TextStyle::default();
        let h = HighlightStyle {
            font_weight: Some(gpui::FontWeight::BOLD),
            ..Default::default()
        };
        // GPUI が切った形（line の頭 `keep` バイトに「…」）と、切った後の区切りを作る
        let cut = |line: &str, keep: usize, hl: &[(Range<usize>, HighlightStyle)]| {
            let mut runs = runs_of(line, &style, hl);
            let mut rest = keep;
            for i in 0..runs.len() {
                if runs[i].len <= rest {
                    rest -= runs[i].len;
                } else {
                    runs[i].len = rest + ELLIPSIS.len();
                    runs.truncate(i + 1);
                    break;
                }
            }
            let t = snap_to_grapheme(
                line,
                format!("{}{ELLIPSIS}", &line[..keep]).into(),
                &mut runs,
            );
            let lens: Vec<usize> = runs.iter().map(|r| r.len).collect();
            (t.to_string(), lens)
        };
        // 「か」＋結合の濁点（NFD）の、濁点の前で切られた
        let nfd = "あがき";
        assert_eq!(cut(nfd, 6, &[]), (format!("あ{ELLIPSIS}"), vec![3 + 3]));
        // 家族の絵文字（ZWJ でつないだ並び）の途中で切られた
        let family = "a👨‍👩‍👧b";
        assert_eq!(cut(family, 5, &[]), (format!("a{ELLIPSIS}"), vec![1 + 3]));
        // 区切りが複数あっても、残る分の長さに合わせる（太字の範囲の中で戻る）
        assert_eq!(
            cut(nfd, 6, &[(3..9, h)]),
            (format!("あ{ELLIPSIS}"), vec![3 + 3])
        );
        // 書記素の境目で切られていれば、そのまま
        assert_eq!(cut(nfd, 3, &[]), (format!("あ{ELLIPSIS}"), vec![6]));
        assert_eq!(cut("abc", 2, &[]), (format!("ab{ELLIPSIS}"), vec![5]));
    }

    #[test]
    fn 自前の切り方も書記素の途中で切らない() {
        // 1 バイトを 1px、「…」を 1px とみなす。書記素の途中の位置は、切る候補にしない（上の snap_to_grapheme と同じ例）
        let x = |ix: usize| ix as f32;
        // 「か」＋結合の濁点（NFD）: 濁点の前（6 バイト目）では切らない
        let nfd = "あか\u{3099}き";
        let starts: Vec<usize> = grapheme_lefts(nfd, x).iter().map(|l| l.0).collect();
        assert_eq!(starts, [0, 3, 9]);
        assert_eq!(cut_index(&grapheme_lefts(nfd, x), 1., 8.), 3);
        // 家族の絵文字（ZWJ でつないだ並び）の途中では切らない
        let family = "a👨‍👩‍👧b";
        assert_eq!(cut_index(&grapheme_lefts(family, x), 1., 6.), 1);
        // 書記素の境目でちょうど収まれば、そこまで残す
        assert_eq!(cut_index(&grapheme_lefts("abc", x), 1., 3.), 2);
    }

    #[test]
    fn 頭と三点がちょうど収まれば頭を残す() {
        // 「三段目」（1 字 13px）を、「三…」とちょうど同じ 26px の段に出す。Chrome の text-overflow は「三…」にするが、
        // GPUI の truncate_line は「…」だけにしていた（パンくずの短い段の頭が残らない。レビュー 9 の V06）
        let lefts = [(0, 0.), (3, 13.), (6, 26.)];
        assert_eq!(cut_index(&lefts, 13., 26.), 3);
        // 1 画素未満狭い（画素に合わせて置いたずれ）ときも同じ
        assert_eq!(cut_index(&lefts, 13., 25.5), 3);
        // 2 字分の幅なら 2 字
        assert_eq!(cut_index(&lefts, 13., 39.), 6);
        // 「…」も入らなければ、頭は残さない
        assert_eq!(cut_index(&lefts, 13., 20.), 0);
    }

    #[test]
    fn 見た目の区切りは強調の範囲で分ける() {
        let style = TextStyle::default();
        let h = HighlightStyle {
            font_weight: Some(gpui::FontWeight::BOLD),
            ..Default::default()
        };
        let lens = |runs: Vec<TextRun>| runs.iter().map(|r| r.len).collect::<Vec<_>>();
        assert_eq!(lens(runs_of("abcdef", &style, &[])), [6]);
        assert_eq!(lens(runs_of("abcdef", &style, &[(2..4, h)])), [2, 2, 2]);
        assert_eq!(lens(runs_of("abcdef", &style, &[(0..6, h)])), [6]);
        // 重なった範囲は前のものだけ、外にはみ出す範囲は使わない
        assert_eq!(
            lens(runs_of(
                "abcdef",
                &style,
                &[(1..3, h), (2..5, h), (4..9, h)]
            )),
            [1, 2, 3]
        );
        // 空の文字でも区切りを 1 つ作る（描くときに要る）
        assert_eq!(lens(runs_of("", &style, &[])), [0]);
    }

    #[test]
    fn 収まる文字は画素の丸めがあっても切らない() {
        // release 版で測った数（組んだ幅, 置かれた幅）。どれも切ってはいけない
        for (full, placed) in [
            (21.013672, 20.8),
            (29.0, 28.8),
            (45.680664, 45.6),
            (100.0, 100.0),
        ] {
            assert!(!needs_cut(px(full), px(placed)), "{full} / {placed}");
        }
        // 太字・字体が混ざって幅が端数でも、ずれが 1 画素までなら切らない
        assert!(!needs_cut(px(57.99), px(57.0)));
        // 本当に収まらない文字は切る
        assert!(needs_cut(px(120.0), px(80.0)));
        assert!(needs_cut(px(30.5), px(28.8)));
    }

    #[test]
    fn 計測の幅は最小なら0で_欄の幅を越えない() {
        let full = px(300.);
        assert_eq!(
            measured_width(None, AvailableSpace::MinContent, full),
            px(0.)
        );
        assert_eq!(measured_width(None, AvailableSpace::MaxContent, full), full);
        assert_eq!(
            measured_width(None, AvailableSpace::Definite(px(120.)), full),
            px(120.)
        );
        assert_eq!(
            measured_width(None, AvailableSpace::Definite(px(500.)), full),
            full
        );
        assert_eq!(
            measured_width(Some(px(80.)), AvailableSpace::MaxContent, full),
            px(80.)
        );
    }

    #[test]
    fn 改行は空白にして1行で出す() {
        assert_eq!(ellipsis("a\nb\r\nc").text.as_ref(), "a b  c");
    }
}
