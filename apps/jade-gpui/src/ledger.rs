//! 帳面（Ledger）だけの飾り。Electron 版の themes.css の :root[data-theme="ledger"] のうち、色の変数では出せない絵
//! （点の帯・見出しの魚尾）。帳面のほかでは何もしない

use gpui::{
    App, Bounds, Div, InteractiveElement, IntoElement, ParentElement, PathBuilder, Pixels, Rgba,
    Styled, Window, canvas, div, point, px, size,
};

use crate::doc::LineKind;
use crate::style::JadeStyled;
use crate::theme;

/// 帳面のテーマか
pub fn on() -> bool {
    theme::current().key == "ledger"
}

/// 点の帯（themes.css 360〜364 行の radial-gradient: 3px おきの点（半径 .6px）を 2 段、段の間は 3px）。高さ 5px、幅いっぱい
pub fn dot_band(color: Rgba) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |b: Bounds<Pixels>, _, window: &mut Window, _: &mut App| {
            let d = px(DOT_D);
            for row in DOT_ROWS.map(px) {
                let mut x = b.origin.x + px(1.5);
                while x < b.origin.x + b.size.width {
                    let at = point(x - d / 2., b.origin.y + row - d / 2.);
                    window.paint_quad(
                        gpui::fill(Bounds::new(at, size(d, d)), color).corner_radii(d / 2.),
                    );
                    x += px(3.);
                }
            }
        },
    )
    .w_full()
    .h(px(DOT_BAND_H))
}

/// 点の大きさ（px）。Electron 版は radial-gradient の .6px の円を .9px までぼかすので、1.2px では薄く小さく見えた
const DOT_D: f32 = 1.6;
/// 点の帯の高さと、帯の上からの点の段の中心（3px の升の真ん中。2 段）
const DOT_BAND_H: f32 = 5.;
const DOT_ROWS: [f32; 2] = [1.5, 4.5];
/// 本文の見出しの点の帯を、行の下端から上げる分（themes.css 425 行の段は、下から 6.5px・3.5px が中心）
const HEADING_BAND_BOTTOM: f32 = 3.;

/// 帯を行の下端から `bottom` だけ上げたときの、点の段の中心の下端からの高さ（上の段から）
#[cfg(test)]
fn dot_rows_above(bottom: f32) -> [f32; 2] {
    DOT_ROWS.map(|r| bottom + DOT_BAND_H - r)
}

/// 欄の見出しの下の点の帯（ホームの .hs-head は themes.css 360〜364 行、設定の見出しは 574〜578 行）:
/// 下の余白を `pad` にし、下から 2px の所に、左右 `inset` を空けて墨の点の帯を引く。帳面のほかは `head` のまま
pub fn band_under(head: Div, pad: f32, inset: f32) -> Div {
    if !on() {
        return head;
    }
    head.relative().pb(px(pad)).child(
        div()
            .absolute()
            .left(px(inset))
            .right(px(inset))
            .bottom(px(2.))
            .child(dot_band(theme::text())),
    )
}

/// アウトラインの節の番号（Electron 版の infopanel.js の outlineNumbers と同じ）。`levels` は見出しの階層（1〜6）の並び。
/// 番号の段は、その見出しより浅い見出しが前にいくつ開いているかで決める（H1 の次の H3 も「1.1」。H2 から始まるメモも「1」から）
pub fn outline_numbers(levels: &[u8]) -> Vec<String> {
    let mut stack: Vec<(u8, usize)> = Vec::new();
    levels
        .iter()
        .map(|&level| {
            let mut closed = None;
            while stack.last().is_some_and(|&(l, _)| l > level) {
                closed = stack.pop();
            }
            match stack.last_mut() {
                Some((l, n)) if *l == level => *n += 1,
                _ => stack.push((level, closed.map_or(1, |(_, n)| n + 1))),
            }
            stack
                .iter()
                .map(|(_, n)| n.to_string())
                .collect::<Vec<_>>()
                .join(".")
        })
        .collect()
}

/// アウトラインの行（themes.css 401〜414 行）: 字下げをやめ、左 16px に等幅の番号の列（3.5em・補助の文字の色）を置く。
/// 今いる見出し（`cur`）は面を塗らず、太字・濃い字にし、番号の列より左に朱の丸
pub fn outline_row(row: gpui::Stateful<Div>, no: &str, cur: bool) -> gpui::Stateful<Div> {
    let em = crate::style::fs_xs();
    row.relative()
        .flex()
        .pl(px(16.))
        .when(cur, |d| {
            d.text_color(theme::text_strong())
                .font_weight(gpui::FontWeight::BOLD)
                .child(
                    div()
                        .absolute()
                        .left(px(5.))
                        .top(gpui::relative(0.5))
                        .mt(px(-3.))
                        .size(px(6.))
                        .rounded_full()
                        .bg(theme::here()),
                )
        })
        .child(
            div()
                .flex_none()
                .min_w(em * 3.5)
                .mr(px(6.))
                .text_size(em)
                .font_mono()
                .font_weight(gpui::FontWeight::NORMAL)
                .text_color(theme::muted())
                .child(no.to_owned()),
        )
}

/// 本文のタグの札の地（themes.css 554 行の rgba(255, 212, 0, .21)。白い紙の上では --chip と同じ色）。帳面のほかは None
pub fn tag_bg() -> Option<Rgba> {
    on().then(theme::chip)
}

/// 本文のタグの札の枠（themes.css 554 行の 1px dotted 墨）。帳面のほかは None
pub fn tag_edge() -> Option<Rgba> {
    on().then(theme::text)
}

/// タイトルの下の札（タグ・ステータス。`filled` が偽の「+ タグ」などは点線の枠だけのまま）:
/// 点線の枠（vendor の GPUI に足した BorderStyle::Dotted）・薄い黄の地・墨の字・BIZ UDGothic（themes.css 552 行）。
/// コードブロックの言語の札（code_lang）も同じ決まり
pub fn chip(el: Div, filled: bool) -> Div {
    if !on() || !filled {
        return el;
    }
    crate::shape::tag_font(el)
        .border_dotted()
        .border_color(theme::text())
        .bg(theme::chip())
        .text_color(theme::text())
}

/// 入力欄のフォーカスの輪の広がり（px）。帳面は枠の外に強調色の輪を足し、1px の枠と合わせて 2px に見せる
/// （themes.css 226 行の --focus-ring）。ほかは None
pub fn focus_ring() -> Option<f32> {
    focus_ring_of(on())
}

fn focus_ring_of(ledger: bool) -> Option<f32> {
    ledger.then_some(crate::themes_gen::LEDGER_FOCUS_RING)
}

/// 入力欄の枠の太さ（px。輪はこの外に重ねる）
const FIELD_BORDER: f32 = 1.;

/// 輪の層を置く位置（親の枠の内側の端からの距離。負は外へ）。
/// GPUI の絶対配置は親の枠の内側から測るので、枠の太さ `border` の分も外へ出す
fn focus_ring_inset(ring: f32, border: f32) -> f32 {
    -(ring + border)
}

/// 1px の枠の外に重ねる、フォーカスの輪（`ring` は広がり）。並びの大きさは変えない
pub fn focus_ring_layer(ring: f32) -> Div {
    let inset = px(focus_ring_inset(ring, FIELD_BORDER));
    div()
        .absolute()
        .top(inset)
        .left(inset)
        .right(inset)
        .bottom(inset)
        // 輪だけ（ring）を描くと、画面の倍率 1.25 では枠と輪を別々に画素へそろえるので、下の辺に 1 画素のすき間が出た。
        // 枠の上まで含めた 1 本の線（ring + 枠）として描く
        .border(-inset)
        .border_color(theme::accent())
}

/// サイドバーの右の端（`side` はサイドバー、`width` はその幅）。帳面は、サイドバーと本文の境に朱の二重罫
/// （themes.css 503〜505 行の #splitter: 幅 7px、左右に 1px の朱の罫、間は紙の色。サイドバーの右の黒い罫は引かない）。
/// 罫の分だけサイドバーを 7px 広げ、中身の幅は変えない。ほかのテーマは、外枠の線があれば右に罫を引く（帳面のほかには無い）
/// 朱の二重罫の幅（themes.css 505 行の #splitter の width: 7px）
pub const SIDE_RULE_W: f32 = 7.;

pub fn sidebar_edge(side: Div, width: f32) -> Div {
    if !on() {
        return side.when(crate::shape::outer_lines(), |d| {
            d.border_r_1().border_color(theme::side_border())
        });
    }
    const SPLIT: f32 = SIDE_RULE_W;
    side.relative().w(px(width + SPLIT)).pr(px(SPLIT)).child(
        div()
            .absolute()
            .top_0()
            .bottom_0()
            .right_0()
            .w(px(SPLIT))
            .border_l_1()
            .border_r_1()
            .border_color(theme::shu())
            .bg(theme::bg()),
    )
}

/// コールアウトの罫と札の色（themes.css 608・609 行の --co）: 注意・警告の類は朱、ほかは墨
fn callout_color(kind: crate::callout::CalloutKind) -> Rgba {
    use crate::callout::CalloutKind as K;
    match kind {
        K::Warning | K::Danger => theme::shu(),
        _ => theme::text(),
    }
}

/// コールアウトの行（themes.css 603〜612 行）: 面は塗らず、左は引用と同じ子持ち罫（外に 3px・すき間 3px・内に 1px）
pub fn callout_row(row: Div, kind: crate::callout::CalloutKind) -> Div {
    let c = callout_color(kind);
    row.border_l(px(3.)).border_color(c).pl(px(17.)).child(
        div()
            .absolute()
            .left(px(3.))
            .top_0()
            .bottom_0()
            .w(px(1.))
            .bg(c),
    )
}

/// コールアウトの題の行（themes.css 622〜628 行）: 頭に種類の名前の札（点線の枠と薄い黄、字と枠は罫の色）、題はいちばん濃い字。
/// 絵文字は出さない。`em` は本文の文字の大きさ（px）
pub fn callout_head(
    kind: crate::callout::CalloutKind,
    em: f32,
    title: gpui::AnyElement,
) -> gpui::AnyElement {
    let c = callout_color(kind);
    div()
        .flex()
        .items_center()
        .child(
            div()
                .flex_none()
                .mr(px(0.6 * em))
                .px(px(6.))
                .border_1()
                .border_dotted()
                .border_color(c)
                .bg(theme::chip())
                .text_color(c)
                .text_size(crate::style::fs_xs())
                .font_weight(gpui::FontWeight::NORMAL)
                .line_height(gpui::relative(1.5))
                .child(kind.label()),
        )
        .child(
            div()
                .min_w_0()
                .text_color(theme::text_strong())
                .child(title),
        )
        .into_any_element()
}

/// 帳面の枠のあるボタン（themes.css 366・367 行。設定の行・ダイアログの下のボタンなど）: ぼかさないずらした影
/// （右下へ 2px・灰）で、押せることを示す。押している間は影を消し、右下へ 1px ずらして押し込んだように見せる
/// （367 行の transform: translate(1px, 1px)。位置の top・left なので、隣の部品は動かない）。帳面のほかはそのまま
pub fn raised(el: gpui::Stateful<Div>) -> gpui::Stateful<Div> {
    raised_when(el, on())
}

/// `raised` を、帳面かどうかを渡して付ける（テストで帳面の見た目を作るため）
pub fn raised_when(el: gpui::Stateful<Div>, ledger: bool) -> gpui::Stateful<Div> {
    if !ledger {
        return el;
    }
    let (x, y, color) = crate::themes_gen::LEDGER_RAISED;
    // GPUI は影の矩形を箱の下に丸ごと塗る（CSS は箱の下を塗らない）ので、箱の地を塗って影を隠す（ボタンの地 --btn-bg）
    el.bg(theme::btn_bg())
        .shadow(vec![gpui::BoxShadow {
            color: gpui::rgba(color).into(),
            offset: point(px(x), px(y)),
            blur_radius: px(0.),
            spread_radius: px(0.),
        }])
        .active(|s| s.shadow(Vec::new()).top(px(1.)).left(px(1.)))
}

/// 帳面の選択中の行（themes.css 588〜599 行。パレット・入力候補・履歴の選択、設定の現在地 571 行）: 一覧の選択と同じ黒地に白。
/// `on` が偽か、帳面のほかはそのまま
pub fn pick<T: Styled>(el: T, on: bool) -> T {
    if !(self::on() && on) {
        return el;
    }
    el.bg(theme::text_strong())
        .text_color(crate::shape::band_text())
}

/// ダイアログの題（themes.css 633〜636 行）: 上の端の幅いっぱいの黒い帯（白い太字・高さ 28px・字の間 .12em）。
/// 書体は札と同じ BIZ UDGothic（themes.css 637 行の font。帳面の本文の BIZ UDPGothic ではない）。
/// `top`・`side` は置く箱の上と左右の余白（負の余白で打ち消して、帯を端まで伸ばす）
pub fn dialog_title(text: &str, top: f32, side: f32) -> Div {
    crate::shape::tag_font(div())
        .mt(px(-top))
        .mx(px(-side))
        .px(px(20.))
        .h(px(28.))
        .flex()
        .items_center()
        .bg(theme::text_strong())
        .text_color(crate::shape::band_text())
        .text_size(crate::style::fs_sm())
        .font_weight(gpui::FontWeight::BOLD)
        .child(text.to_owned())
}

/// 設定のテーマの表（themes.css 579 行の .theme-table）: 灰の 1px の枠に左だけ太い罫、右下へずらした薄い影（--hover）。
/// 影は箱の下に丸ごと塗られるので、地を塗って隠す
pub fn theme_table(table: Div) -> Div {
    if !on() {
        return table;
    }
    let (line, left) = crate::themes_gen::LEDGER_TABLE;
    table
        .border_1()
        .border_l(px(left))
        .border_color(gpui::rgba(line))
        .bg(theme::panel())
        .shadow(vec![gpui::BoxShadow {
            color: theme::hover_bg().into(),
            offset: point(px(2.), px(2.)),
            blur_radius: px(0.),
            spread_radius: px(0.),
        }])
}

/// 情報パネルの節の区切り（themes.css 351 行の .ip-sec + .ip-sec）: 2 つ目からの節（`after_first`）の上に破線。
/// 色は外枠（--line）より一段薄い --line-soft（style.css 295 行）
pub fn section_rule(sec: Div, after_first: bool) -> Div {
    sec.when(on() && after_first, |d| {
        d.border_t_1()
            .border_dashed()
            .border_color(theme::line_soft())
    })
}

/// 傾けた角印の SVG の置き場（GPUI の AssetSource。icons.rs が渡す）
const SEAL_OUTLINE: &str = "ledger/seal-done.svg";
const SEAL_FILL: &str = "ledger/seal-fill.svg";

/// 置き場の名前から、角印の SVG（tools/gen-themes.mjs が themes.css の .st・.st-done から作ったもの）
pub fn seal_asset(path: &str) -> Option<&'static str> {
    match path {
        SEAL_OUTLINE => Some(crate::themes_gen::LEDGER_SEAL_OUTLINE_SVG),
        SEAL_FILL => Some(crate::themes_gen::LEDGER_SEAL_FILL_SVG),
        _ => None,
    }
}

/// 「済」の角印（themes.css 386 行の .st-done: 朱の枠と朱の字で、判を押したように rotate(-4deg)）。
/// GPUI の div は回せないので、枠と字を SVG（字は入っている BIZ UDPGothic で描く）にして、svg() の with_transformation で回す。
/// `size` は角印の大きさ（px）、`bg` は地（黒地の行では白）、`line` は枠と字の色
pub fn seal_done(size: f32, bg: Rgba, line: Rgba) -> Div {
    let turn = || {
        gpui::Transformation::rotate(gpui::radians(
            crate::themes_gen::LEDGER_SEAL_DEG.to_radians(),
        ))
    };
    div()
        .relative()
        .flex_none()
        .size(px(size))
        .when(bg.a > 0., |d| {
            d.child(
                gpui::svg()
                    .path(SEAL_FILL)
                    .absolute()
                    .size_full()
                    .text_color(bg)
                    .with_transformation(turn()),
            )
        })
        .child(
            gpui::svg()
                .path(SEAL_OUTLINE)
                .absolute()
                .size_full()
                .text_color(line)
                .with_transformation(turn()),
        )
}

/// 帳面の状態の帯の上の子持ち罫（themes.css 429 行）: 細い罫の下のすき間と、その下の太い罫の太さ
const RULE_GAP: f32 = 2.;
const RULE_THICK: f32 = 3.;

/// 帳面の状態の帯が、ほかの形より高い分（子持ち罫のすき間と太い罫）
pub fn status_bar_extra() -> Pixels {
    px(if on() { RULE_GAP + RULE_THICK } else { 0. })
}

/// 状態の帯の角印の一辺と字の大きさ（UI の字の大きさから。themes.css 397 行）
fn seal_metrics(fs_ui: f32) -> (f32, f32) {
    ((fs_ui + 2.).max(16.), (fs_ui * 0.75).max(10.5))
}

/// コードブロックの見出しの帯の高さ（themes.css 558 行の calc(var(--fs-xs) * 1.5 + 6px)）。
/// 中身の 1 行目は、その下 6px から（padding-top の calc(var(--fs-xs) * 1.5 + 12px)）
fn code_band(fs_xs: f32) -> f32 {
    fs_xs * 1.5 + 6.
}

/// 帳面の状態の帯（themes.css 397〜434 行）。`bar` は形で共通の帯（下の端・高さ・字の大きさ）。
/// - 上は子持ち罫: 細い墨の罫（枠線）、すき間 2px、太い罫 3px。帯はその分 5px 高い
/// - 項目の間（文字数のほか）に灰の縦の罫
/// - 「編集」「閲覧専用」の前に角印（編は強調色の塗りに白、閲は墨の枠）。字は等幅
pub fn status_bar(
    bar: Div,
    locked: bool,
    mode_text: &'static str,
    save: Div,
    zoom: Option<Div>,
    stats: Div,
) -> Div {
    let sep = |d: Div| d.px(px(8.)).border_r_1().border_color(theme::line_soft());
    let (size, font) = seal_metrics(f32::from(crate::style::fs_ui()));
    let (fill, line, fg) = if locked {
        (theme::bg(), theme::text(), theme::text())
    } else {
        (theme::accent(), theme::accent(), crate::shape::band_text())
    };
    let seal = crate::style::with_fonts(div(), &["BIZ UDPGothic", "Yu Gothic UI"])
        .flex_none()
        .size(px(size))
        .flex()
        .items_center()
        .justify_center()
        .border(px(1.5))
        .border_color(line)
        .bg(fill)
        .text_color(fg)
        .text_size(px(font))
        .line_height(px(font))
        .font_weight(gpui::FontWeight::BOLD)
        .child(if locked { "閲" } else { "編" });
    bar.left_0()
        .right_0()
        .h(crate::style::fs_calc(crate::shape::STATUS_BAR_H) + status_bar_extra())
        .pt(px(RULE_GAP + RULE_THICK))
        .px(px(2.))
        .border_t_1()
        .border_color(theme::border())
        .bg(theme::bar_bg())
        .font_mono()
        .child(
            div()
                .absolute()
                .top(px(RULE_GAP))
                .left_0()
                .right_0()
                .h(px(RULE_THICK))
                .bg(theme::border()),
        )
        .child(
            sep(div()
                .h_full()
                .flex()
                .items_center()
                .gap(px(6.))
                .text_color(theme::text())
                .child(seal)
                .child(mode_text))
            .id("e-mode"),
        )
        .child(sep(save.h_full().flex().items_center()).id("e-save"))
        .child(div().flex_1())
        .children(zoom.map(|z| sep(z.h_full().flex().items_center()).id("e-zoom")))
        .child(stats.px(px(8.)).id("e-count"))
}

/// コードブロックの行の箱（themes.css 556〜565 行）: --code-bg の面。言語の名前があるときは、最初の行の上に、
/// 灰の地と下の罫の帯（札とコピーのボタンを並べる見出しの帯）を作り、中身はその下から
pub fn code_box(d: Div, begin: bool, end: bool, lang: bool) -> Div {
    let band = px(code_band(f32::from(crate::style::fs_xs())));
    d.bg(theme::code_block_bg())
        .when(begin && lang, |d| {
            d.pt(band + px(6.)).child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .h(band)
                    .bg(theme::hover_bg())
                    .border_b_1()
                    .border_color(theme::border()),
            )
        })
        .when(begin && !lang, |d| d.pt(px(6.)))
        .when(end, |d| d.pb(px(6.)))
}

/// コードブロックの言語の札（themes.css 552・562 行）: 見出しの帯の左上（上 2px・左 8px）に、点線の枠と薄い黄の札
pub fn code_lang(lang: String) -> gpui::AnyElement {
    div()
        .absolute()
        .top(px(2.))
        .left(px(8.))
        .px(px(6.))
        .text_size(crate::style::fs_xs())
        .line_height(gpui::relative(1.5))
        .border_1()
        .map(|d| chip(d, true))
        .child(lang)
        .into_any_element()
}

/// 本文の見出しの行に、帳面の飾りを付ける（`row` は style::line_container の行）。
/// - 魚尾（themes.css 517〜534 行）: 行の左を 1em 広げ、H1 は黒く塗った魚尾の形、H2 以下は白抜きの四角を、1 行目の真ん中に置く。
///   タイトルと同じ先頭の見出し（`title_echo`）と、記号を常に表示する設定（# が印になる）では出さない
/// - 点の帯（508〜513 行）: H1・H2 の下の余白を 10px 広げ、下から 2px・5px の所に点の帯を 2 段
pub fn heading(row: Div, kind: &LineKind, title_echo: bool, always_marks: bool, zoom: f32) -> Div {
    let LineKind::Heading(level) = *kind else {
        return row;
    };
    if !on() || title_echo {
        return row;
    }
    let (em, top, _) = crate::style::heading_em(level);
    let font = 14. * em * zoom;
    let color = gpui::rgba(theme::md().heading);
    let band = level <= 2;
    let row = row.when(band, |d| {
        d.pb(px(0.1 * font + 10.)).child(
            div()
                .absolute()
                .left(px(crate::style::LINE_PAD_L))
                .right(px(crate::style::LINE_PAD_R))
                .bottom(px(HEADING_BAND_BOTTOM))
                .child(dot_band(color)),
        )
    });
    if always_marks {
        return row;
    }
    // 魚尾の縦の位置: 見出しの上の余白 ＋ 1 行目の真ん中（行の高さ 1.4 の半分 = .7em）から、印の高さの半分を引く
    let (w, h) = if level == 1 { (0.48, 0.52) } else { (0.4, 0.4) };
    let y = font * top + font * 0.7 - font * h / 2.;
    // id は E2E が魚尾を探すため（tools/e2e の shape-ledger）
    let mark = div()
        .id("gyobi")
        .absolute()
        .left(px(6.))
        .top(px(y))
        .w(px(font * w))
        .h(px(font * h));
    let mark = if level == 1 {
        // clip-path: polygon(0 0, 100% 0, 100% 100%, 50% 62%, 0 100%)
        mark.child(
            canvas(
                |_, _, _| (),
                move |b: Bounds<Pixels>, _, window: &mut Window, _: &mut App| {
                    let (o, s) = (b.origin, b.size);
                    let mut p = PathBuilder::fill();
                    p.add_polygon(
                        &[
                            o,
                            point(o.x + s.width, o.y),
                            point(o.x + s.width, o.y + s.height),
                            point(o.x + s.width * 0.5, o.y + s.height * 0.62),
                            point(o.x, o.y + s.height),
                        ],
                        true,
                    );
                    if let Ok(path) = p.build() {
                        window.paint_path(path, color);
                    }
                },
            )
            .size_full(),
        )
    } else {
        mark.border_1().border_color(color)
    };
    row.pl(px(6.) + px(font)).child(mark)
}

use gpui::StatefulInteractiveElement;

use gpui::prelude::FluentBuilder;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seal_assets_are_the_generated_svgs() {
        // 済の字を SVG の text で描き、左へ傾ける（themes.css の .st-done の rotate(-4deg)）
        let outline = seal_asset(SEAL_OUTLINE).unwrap();
        assert!(outline.contains(">済</text>") && outline.contains("BIZ UDPGothic"));
        assert!(seal_asset(SEAL_FILL).unwrap().contains("<rect"));
        assert!(seal_asset("icons/x.svg").is_none());
        const { assert!(crate::themes_gen::LEDGER_SEAL_DEG < 0.) };
    }

    /// 帳面の入力欄のフォーカスは、1px の枠の外に強調色の 1px の輪（themes.css 226 行の --focus-ring: 0 0 0 1px）を足して 2px に見せる。
    /// ほかのテーマは足さない
    #[test]
    fn focus_ring_adds_one_px_only_on_ledger() {
        assert_eq!(focus_ring_of(true), Some(1.));
        assert_eq!(focus_ring_of(false), None);
    }

    /// 輪は 1px の枠に重ねず、その外に置く（V13: 重なって 1px のままに見えた）
    #[test]
    fn focus_ring_sits_outside_the_field_border() {
        assert_eq!(focus_ring_inset(1., 1.), -2.);
        assert_eq!(focus_ring_inset(1., 0.), -1.);
    }

    /// 見出しの下の点の帯は、行の下端から 6.5px・3.5px の所が点の段の中心（themes.css 425 行の
    /// background-position: 0 calc(100% - 5px), 0 calc(100% - 2px)。3px の升の真ん中に点）。点は 1.6px（.6px の円の縁を .9px までぼかした見え方）
    #[test]
    fn heading_dot_rows_sit_like_themes_css() {
        assert_eq!(dot_rows_above(HEADING_BAND_BOTTOM), [6.5, 3.5]);
        assert_eq!(DOT_D, 1.6);
    }

    #[test]
    fn seal_and_code_band_sizes_follow_themes_css() {
        // 角印は 16px 以上で、UI の字より 2px 大きい。字は 10.5px 以上で、UI の字の 3/4
        assert_eq!(seal_metrics(13.), (16., 10.5));
        assert_eq!(seal_metrics(16.), (18., 12.));
        // 見出しの帯の高さは、字の大きさの 1.5 倍に 6px（字 12px で 24px、14px で 27px）
        assert_eq!(code_band(12.), 24.);
        assert_eq!(code_band(14.), 27.);
    }

    #[test]
    fn outline_numbers_follow_electron() {
        assert_eq!(
            outline_numbers(&[1, 2, 2, 1, 2]),
            ["1", "1.1", "1.2", "2", "2.1"]
        );
        // H1 の次の H3 は「1.1」、その後の H2 は「1.2」（飛ばした階層の 0 は付かない）
        assert_eq!(outline_numbers(&[1, 3, 2]), ["1", "1.1", "1.2"]);
        // H2 から始まっても「1」から
        assert_eq!(outline_numbers(&[2, 3, 2]), ["1", "1.1", "2"]);
    }
}
