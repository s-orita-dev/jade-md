//! 画面の形（窓枠・ブロック・帳面）。Electron 版の shapes.css と themelist.js の SHAPES に当たる
//!
//! 形の宣言は shapes_gen.rs、形のための色（color-mix の式をテーマごとに計算したもの）は themes_gen.rs の `sh`。
//! どちらも tools/gen-themes.mjs が作る。どの部品にどの値を使うかは、描画の側（app/）で shapes.css の規則に合わせる。
//! 部品の寸法（ツリーの行の高さ・札の余白など）も shapes_gen.rs にあり、ここから `shape::TREE_ROW_H` のように使う。
//! 文字の段から決まる寸法（FsCalc）は style::fs_calc で px にする。
//! テーマと同じく、使う形は全体で 1 つなのでグローバルに持つ

use std::sync::atomic::{AtomicUsize, Ordering};

use gpui::{
    AnyElement, App, Bounds, Div, IntoElement, ParentElement, PathBuilder, Pixels, Rgba,
    SharedString, Styled, Window, canvas, div, point, px, relative, rgba,
};

use gpui::prelude::FluentBuilder;

use crate::style::{fs_calc, fs_xs};
use crate::theme;

// 形の宣言と部品の寸法（shape::TREE_ROW_H など）は、生成した表をそのまま見せる
pub use crate::shapes_gen::*;

/// 使っている形（SHAPES の位置。起動時は既定の窓枠）
static ACTIVE: AtomicUsize = AtomicUsize::new(0);

/// テーマが決めている形（Ledger の帳面）。標準テーマなら None
pub fn fixed_by(theme: &str) -> Option<&'static ShapeDef> {
    let (_, key) = FIXED_SHAPES.iter().find(|(t, _)| *t == theme)?;
    SHAPES.iter().find(|s| s.key == *key)
}

/// 画面に付ける形の位置（Electron 版の shapeKeyOf）: テーマが形を決めていればその形、
/// でなければ選んだ形（`chosen` は prefs::shape_key で標準の形にそろえたもの）
fn index_of(theme: &str, chosen: &str) -> usize {
    let key = FIXED_SHAPES
        .iter()
        .find(|(t, _)| *t == theme)
        .map_or(chosen, |(_, k)| *k);
    SHAPES.iter().position(|s| s.key == key).unwrap_or(0)
}

/// 使う形を決める（テーマを決めるたびに呼ぶ）
pub fn activate(theme: &str, chosen: &str) {
    ACTIVE.store(index_of(theme, chosen), Ordering::Relaxed);
}

/// 今の形
pub fn current() -> &'static ShapeDef {
    &SHAPES[ACTIVE.load(Ordering::Relaxed).min(SHAPES.len() - 1)]
}

/// 外枠の線（サイドバーの右・右パネルの左・タブの帯の下）を引くか。
/// 窓枠とブロック（shapes.css にある標準の形）は消し（shapes.css 65・66・117・128・424〜426 行）、帳面は罫を引く
pub fn outer_lines() -> bool {
    !STANDARD_SHAPES.contains(&current().key)
}

/// 窓枠かブロックか（shapes.css に規則のある形。帳面は themes.css の規則）
pub fn standard() -> bool {
    STANDARD_SHAPES.contains(&current().key)
}

/// 窓枠の形か（shapes.css の :root[data-shape="frame"] の規則が効く）
pub fn is_frame() -> bool {
    current().key == "frame"
}

/// ブロックの形か（shapes.css の :root[data-shape="block"] の規則が効く）
pub fn is_block() -> bool {
    current().key == "block"
}

/// --radius（ボタン・入力欄・一覧の行）
pub fn radius() -> Pixels {
    px(current().radius)
}

/// --radius-lg（ダイアログ・浮く物）
pub fn radius_lg() -> Pixels {
    px(current().radius_lg)
}

/// --radius-chip（タグ・ステータスの札。窓枠は 4px、ブロック・帳面は角）
pub fn radius_chip() -> Pixels {
    px(current().radius_chip)
}

// ---------- 形のための色（今のテーマで計算した値） ----------

/// 強調色のベタ塗り（--accent-fill。ブロックの選択中のタブ・設定の選択中）
pub fn accent_fill() -> Rgba {
    rgba(theme::current().sh.accent_fill)
}
/// 注意の色のベタ塗り（--warn-fill）: 注意の色を濃い文字の色へ寄せ、--on-accent との比を保つ
/// （Light は 4 割・ほかは 2 割。shapes.css 574・575 行。575 行の Jade は jade-rs で出さない）
pub fn warn_fill() -> Rgba {
    let k = if theme::current().key == "light" {
        60.
    } else {
        80.
    };
    theme::mix(theme::warn(), theme::text_strong(), k)
}
/// ブロックの状態の帯の、値の組の四角（帯の高さいっぱいの正方形にアイコン。shapes.css 585〜589 行）
pub fn bar_square(bg: Rgba, fg: Rgba, name: crate::icons::Icon) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(fs_calc(STATUS_BAR_H))
        .bg(bg)
        .text_color(fg)
        .child(crate::icons::icon(name, 12.))
}
/// 窓枠: 操作していない枠の線（--fr-rest）
pub fn fr_rest() -> Rgba {
    rgba(theme::current().sh.fr_rest)
}
/// 窓枠: サイドバーの枠の線（#sidebar の --fr-line）
pub fn side_fr_line() -> Rgba {
    rgba(theme::current().sh.side_fr_line)
}
/// ブロック: ボタン・札の面（--blk）
pub fn blk() -> Rgba {
    rgba(theme::current().sh.blk)
}
/// ブロック: 斜めに切った札の地（--tag。本文側）
pub fn tag() -> Rgba {
    rgba(theme::current().sh.tag)
}
/// ブロック: 本文の部品（コードの言語・コールアウトの種類）の札の地（--tag-paper）
pub fn tag_paper() -> Rgba {
    rgba(theme::current().sh.tag_paper)
}
/// ブロック: 斜めに切った札の地（--side-tag。サイドバー）
pub fn side_tag() -> Rgba {
    rgba(theme::current().sh.side_tag)
}
/// ブロック: 分割表示のもう一方のペインの、選択中のタブの地
pub fn tab_off_fill() -> Rgba {
    rgba(theme::current().sh.tab_off_fill)
}

/// サイドバーの選択中の行（一覧のメモ・絞り込み中のタグとステータス）。
/// ブロックは強調色のベタ塗りに太字（shapes.css 490・501 行の --side-fill・--on-side-fill）、ほかはテーマの選択の色
pub fn side_selected<T: Styled>(el: T) -> T {
    let s = current();
    let c = &theme::current().sh;
    let el = if s.sel_accent {
        el.bg(rgba(c.side_fill)).text_color(rgba(c.on_side_fill))
    } else {
        el.bg(theme::side_selected_bg())
            .text_color(theme::side_selected_text())
    };
    if s.sel_bold {
        el.font_weight(gpui::FontWeight::BOLD)
    } else {
        el
    }
}

/// ブロックの札の右の、斜めの切り口（札と同じ色の三角。shapes.css 457 行の clip-path: polygon(0 0, 100% 0, 1px 100%, 0 100%)）。
/// 札の高さいっぱいに置く
pub fn cut_end(color: Rgba) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds: Bounds<Pixels>, _, window: &mut Window, _: &mut App| {
            let o = bounds.origin;
            let (w, h) = (bounds.size.width, bounds.size.height);
            let mut b = PathBuilder::fill();
            b.add_polygon(
                &[
                    o,
                    point(o.x + w, o.y),
                    point(o.x + px(1.), o.y + h),
                    point(o.x, o.y + h),
                ],
                true,
            );
            if let Ok(path) = b.build() {
                window.paint_path(path, color);
            }
        },
    )
    .w(px(CUT))
    .h_full()
    .flex_none()
}

/// 欄の見出しを置く場所（色の作りが違う）
#[derive(Clone, Copy)]
pub enum Place {
    /// 左のサイドバー（--side-*）
    Side,
    /// 右の情報パネル（--bar-bg の上）
    Panel,
}

/// 窓枠の線の色・名前の後ろの地・文字の色（サイドバーと右パネルで違う。shapes.css 59・60 行の --fr-line・--fr-out）
fn frame_colors(place: Place) -> (Rgba, Rgba, Rgba) {
    match place {
        Place::Side => (side_fr_line(), theme::side_bg(), theme::side_muted()),
        Place::Panel => (fr_rest(), theme::bar_bg(), theme::muted()),
    }
}

/// 件数（見出しの右端。shapes.css 52・475 行の .n）
fn count_label(count: SharedString, place: Place) -> Div {
    let side = matches!(place, Place::Side);
    div()
        .ml_auto()
        .flex_none()
        .font_weight(gpui::FontWeight::NORMAL)
        .text_color(if side {
            theme::side_muted()
        } else {
            theme::muted()
        })
        .child(count)
}

/// 欄の見出し（named_box の上の行。畳んだ欄はこれだけ）。窓枠は名前を 1px の線の上に乗せ（線は名前の後ろだけ地を塗って切る）、
/// ブロックは端を斜めに切った札、帳面は文字だけ（サイドバーの欄は上に破線）。`count` は右端の件数
fn head(place: Place, label: AnyElement, count: Option<SharedString>) -> Div {
    let side = matches!(place, Place::Side);
    match current().head {
        Head::Line => {
            let (line, out, fg) = frame_colors(place);
            div()
                .relative()
                .mx(px(8.))
                .mt(px(14.))
                .mb(px(4.))
                .h(px(16.))
                .flex()
                .items_center()
                .text_xs()
                .text_color(fg)
                // 線（名前の後ろの地が、線を切る）
                .child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .top(px(8.))
                        .h(px(1.))
                        .bg(line),
                )
                .child(
                    div()
                        .ml(px(7.))
                        .px(px(3.))
                        .bg(out)
                        .flex()
                        .gap_1()
                        .child(label),
                )
                .when_some(count, |d, n| {
                    d.child(
                        count_label(n, place)
                            .mr(px(FRAME_HEAD_PAD_X))
                            .px(px(FRAME_COUNT_PAD_X))
                            .bg(out),
                    )
                })
        }
        Head::Cut => {
            let fill = if side { side_tag() } else { tag() };
            tag_font(div())
                .mt(px(10.))
                .mb(px(4.))
                .h(px(24.))
                .flex()
                .text_xs()
                .font_weight(gpui::FontWeight::BOLD)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .pl(px(8.))
                        .pr(px(4.))
                        .bg(fill)
                        .text_color(theme::text_strong())
                        .child(label),
                )
                .child(cut_end(fill))
                .when_some(count, |d, n| {
                    d.child(count_label(n, place).flex().items_center().pr_3())
                })
        }
        // 帳面の畳んだ欄: 黒い帯を横に寝かせる（themes.css 467・488 行。見出しの行のまま、白い字・字の間は .12em）
        // 欄の上の区切りは、外枠（--side-line）より一段薄い --side-line-soft（style.css 100・179 行。帳面は破線: themes.css 351 行）
        Head::Band => div()
            .when(side, |d| {
                d.border_t_1()
                    .border_dashed()
                    .border_color(theme::side_line_soft())
            })
            .px_3()
            .py_1()
            .flex()
            .items_center()
            .gap_1()
            .text_xs()
            .font_weight(gpui::FontWeight::BOLD)
            .bg(theme::text_strong())
            .text_color(band_text())
            .child(label)
            .when_some(count, |d, n| d.child(div().ml_auto().flex_none().child(n))),
        Head::Plain => div()
            .when(side && outer_lines(), |d| {
                d.border_t_1()
                    .border_dashed()
                    .border_color(theme::side_line_soft())
            })
            .px_3()
            .py_1()
            .flex()
            .gap_1()
            .text_xs()
            .font_weight(gpui::FontWeight::BOLD)
            .text_color(if side {
                theme::side_muted()
            } else {
                theme::muted()
            })
            .child(label)
            .when_some(count, |d, n| d.child(count_label(n, place))),
    }
}

/// 名前の乗った箱（サイドバーのお気に入り・ステータス・タグの欄、右パネルの節）。
/// `label` は矢印と名前、`count` は右端の件数、`body` は中身（None は畳んだ欄）。
/// - 窓枠: 1px の線の箱。見出しの行の真ん中から線が始まり（上の線と左右の角）、名前と件数が地を塗って線を切る。
///   中身は左右と下の線で閉じる（shapes.css 42〜60・85〜87 行）。畳んだ欄は名前の乗った 1 本の線だけ。
///   中身の余白は欄ごとに違うので、置く側が付ける
/// - ブロック: 斜めに切った札の見出しと、枠の無い中身（462〜476 行）
/// - 帳面: 文字の見出しと、枠の無い中身
pub fn named_box(
    place: Place,
    label: impl IntoElement,
    count: Option<SharedString>,
    body: Option<AnyElement>,
) -> Div {
    let label = label.into_any_element();
    let Some(body) = body else {
        return head(place, label, count);
    };
    if current().head == Head::Band {
        return band_box(place, label, count, body);
    }
    if current().head != Head::Line {
        return div()
            .min_h_0()
            .flex()
            .flex_col()
            .child(head(place, label, count).flex_none())
            .child(body);
    }
    let (line, out, fg) = frame_colors(place);
    let r = px(FRAME_BOX_RADIUS);
    div()
        .mx(px(FRAME_BOX_MARGIN_X))
        .mt(px(FRAME_BOX_MARGIN_Y))
        .min_h_0()
        .flex()
        .flex_col()
        .child(
            div()
                .relative()
                .flex_none()
                .h(fs_calc(FRAME_HEAD_H))
                .px(px(FRAME_HEAD_PAD_X))
                .flex()
                .items_center()
                .text_size(fs_xs())
                .text_color(fg)
                // 上の線と左右の角（行の下半分。名前と件数の地が線を切る）
                .child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .top(relative(0.5))
                        .bottom_0()
                        .border_t_1()
                        .border_l_1()
                        .border_r_1()
                        .border_color(line)
                        .rounded_tl(r)
                        .rounded_tr(r),
                )
                .child(
                    div()
                        .relative()
                        .px(px(FRAME_LABEL_PAD_X))
                        .bg(out)
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(label),
                )
                .when_some(count, |d, n| {
                    d.child(
                        count_label(n, place)
                            .relative()
                            .px(px(FRAME_COUNT_PAD_X))
                            .bg(out),
                    )
                }),
        )
        .child(
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .border_l_1()
                .border_r_1()
                .border_b_1()
                .border_color(line)
                .rounded_bl(r)
                .rounded_br(r)
                .child(body),
        )
}

/// 帳面の一覧の行の罫（themes.css 356 行。帳簿の行）: 行ごとに下へ薄い罫を引く。選択中のメモ（黒地）とフォルダの位置の枠（`on`）には引かない。
/// ほかの形は何もしない
pub fn row_rule<T: Styled>(el: T, on: bool) -> T {
    if current().head == Head::Band && !on {
        el.border_b_1().border_color(theme::hover_bg())
    } else {
        el
    }
}

/// 入力欄の枠の色とフォーカスの印（style.css 29 行の input:focus。`rest` はフォーカスの無いときの枠の色）。
/// 窓枠は枠の線を強調色にするだけ（shapes.css 29 行の --focus-ring: none）。
/// ブロックは枠を透明のまま、左に強調色の 3px の帯を出す（shapes.css 403 行の inset 3px 0 0・443 行）。
/// 帳面は強調色の枠の外に 1px の輪を足して、2px の枠に見せる（themes.css 226 行）
pub fn input_frame(el: Div, focused: bool, rest: Rgba) -> Div {
    if !focused {
        return el.border_color(rest);
    }
    if is_block() {
        return el.relative().border_color(gpui::transparent_black()).child(
            div()
                .absolute()
                .left_0()
                .top_0()
                .bottom_0()
                .w(px(3.))
                .bg(theme::accent()),
        );
    }
    let el = el.border_color(theme::accent());
    if current().key == "ledger" {
        // GPUI はぼかし 0 の影を描かないので、ぼかしを 0.5px にする
        el.shadow(vec![gpui::BoxShadow {
            color: theme::accent().into(),
            offset: point(px(0.), px(0.)),
            blur_radius: px(0.5),
            spread_radius: px(1.),
        }])
    } else {
        el
    }
}

/// 漢数字（CSS の counter(…, japanese-informal) と同じ書き方: 1→一、10→十、11→十一、20→二十、105→百五）
pub fn kanji_number(n: usize) -> String {
    const DIGITS: [&str; 10] = ["〇", "一", "二", "三", "四", "五", "六", "七", "八", "九"];
    if n == 0 {
        return DIGITS[0].to_owned();
    }
    let mut out = String::new();
    for (unit, name) in [(1000, "千"), (100, "百"), (10, "十")] {
        let d = n / unit % 10;
        if d > 0 {
            if d > 1 {
                out.push_str(DIGITS[d]);
            }
            out.push_str(name);
        }
    }
    if !n.is_multiple_of(10) {
        out.push_str(DIGITS[n % 10]);
    }
    out
}

/// 帳面のタブの通し番号の箱（themes.css 340〜346 行）: タブの左に、右の罫で区切った箱。番号は並びの順の漢数字。
/// 選択中は黒地に白、ほかは紙の地に墨。帳面のほかでは出さない
pub fn tab_number(n: usize, on: bool) -> Option<Div> {
    (current().tab == TabLook::Ledger).then(|| {
        div()
            .h_full()
            .flex_none()
            .min_w(px(22.))
            .px(px(4.))
            .flex()
            .items_center()
            .justify_center()
            .border_r_1()
            .border_color(theme::border())
            .text_size(fs_xs())
            .map(|d| {
                if on {
                    d.bg(theme::text_strong()).text_color(theme::bg())
                } else {
                    d.bg(theme::bg()).text_color(theme::text())
                }
            })
            .child(kanji_number(n))
    })
}

/// 主ボタン（button.primary。style.css 17 行）の地と字の色。`danger` は危険なボタン（button.primary.danger-primary）。
/// ブロックは強調色のベタ塗り（--accent-fill）、危険なボタンの字は --on-accent（shapes.css 436・439 行）。ほかは --accent と白
pub fn primary_colors(danger: bool) -> (Rgba, Rgba) {
    match (is_block(), danger) {
        (true, false) => (accent_fill(), theme::on_accent()),
        (true, true) => (theme::error(), theme::on_accent()),
        (false, false) => (theme::accent(), theme::on_accent()),
        (false, true) => (theme::error(), rgba(0xffffffff)),
    }
}

/// お知らせ（#toast .toast-item）の形。`error` は失敗の知らせ
/// - 窓枠（shapes.css 372〜377 行）: 上の線に「お知らせ」（失敗は「エラー」）の名前を乗せる。字は強調色（危険の色）を
///   お知らせの字の色へ 4 割寄せた色（暗い地で読めるように）。名前の分、上を 8px 空ける
/// - ブロック（657・658 行）: 線を消し、左に 4px の強調色（失敗は危険の色）の帯
pub fn toast_shape(d: gpui::Stateful<Div>, error: bool) -> gpui::Stateful<Div> {
    let hue = if error {
        theme::error()
    } else {
        theme::accent()
    };
    if is_frame() {
        return d.relative().mt(px(8.)).child(
            div()
                .absolute()
                .top(px(-8.))
                .left(px(10.))
                .px(px(5.))
                .text_size(fs_xs())
                .line_height(px(16.))
                .bg(theme::toast_bg())
                .text_color(theme::mix(hue, theme::toast_text(), 60.))
                .child(if error {
                    crate::i18n::tr("エラー")
                } else {
                    crate::i18n::tr("お知らせ")
                }),
        );
    }
    if is_block() {
        return d.relative().border_color(gpui::transparent_black()).child(
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .left_0()
                .w(px(4.))
                .bg(hue),
        );
    }
    d
}

/// 入力候補（.cm-tooltip-autocomplete）の行。`on` は選んでいる行
/// - ブロック（shapes.css 649〜651 行）: 余白 5px 12px、選んでいる行は強調色のベタ塗り・太字
/// - 帳面（themes.css 588 行）: 選んでいる行は黒地に白
pub fn complete_row(d: gpui::Stateful<Div>, on: bool) -> gpui::Stateful<Div> {
    if is_block() {
        return d.px(px(12.)).py(px(5.)).when(on, |d| {
            d.bg(accent_fill())
                .text_color(theme::on_accent())
                .font_weight(gpui::FontWeight::BOLD)
        });
    }
    crate::ledger::pick(d, on)
}

/// 入力候補の行の説明の字の色（選んでいる行の上では、行の字の色にそろえる。shapes.css 651 行・themes.css 596 行）
pub fn complete_sub(on: bool) -> Rgba {
    match (on, is_block(), crate::ledger::on()) {
        (true, true, _) => theme::on_accent(),
        (true, false, true) => band_text(),
        _ => theme::muted(),
    }
}

/// 入力候補の箱。窓枠は線を操作していない枠の色にし、上の線に「入力候補」の名前を乗せる（上の余白 10px。shapes.css 379・380 行）。
/// ブロックは線を消し、余白も無くす（643 行の padding: 0）
pub fn complete_box(d: Div) -> Div {
    if is_frame() {
        return d.relative().pt(px(10.)).border_color(fr_rest()).child(
            div()
                .absolute()
                .top(px(-8.))
                .left(px(10.))
                .px(px(5.))
                .text_size(fs_xs())
                .line_height(px(16.))
                .bg(theme::panel())
                .text_color(theme::accent_text())
                .child(crate::i18n::tr("入力候補")),
        );
    }
    if is_block() {
        return d.p_0().border_color(gpui::transparent_black());
    }
    d
}

/// サイドバーの一番下のフルパス（#sidepath）の余白と上の線。style.css の 12px・4px と上の線が土台で、
/// 窓枠は左右 8px 内に寄せ、上に 6px 空ける（shapes.css 114 行）。ブロックは線を引かない（427 行）。帳面は破線（themes.css 351 行）
pub fn side_path_box(d: Div) -> Div {
    let d = if is_frame() {
        d.mx(px(8.)).mt(px(6.)).px(px(4.)).pt(px(4.))
    } else {
        d.px_3().py_1()
    };
    if is_block() {
        return d;
    }
    // 上の線は、外枠より一段薄い --side-line-soft（style.css 174 行の #sidepath）
    d.border_t_1()
        .when(current().head == Head::Band, |d| d.border_dashed())
        .border_color(theme::side_line_soft())
}

/// 状態の印の後ろの丸（ブロックの塗った行。shapes.css 494・502 行の border-radius 50%・背景 --side-bg・2px の縁）。
/// `on` が偽か、ブロックのほかはそのまま
pub fn mark_backdrop(icon: Div, on: bool) -> Div {
    if !(on && is_block()) {
        return icon;
    }
    // 丸は印の外へ 2px はみ出させ、行の並びは変えない（CSS の box-shadow と同じく、場所を取らない）
    div()
        .relative()
        .flex_none()
        .child(
            div()
                .absolute()
                .top(px(-2.))
                .left(px(-2.))
                .right(px(-2.))
                .bottom(px(-2.))
                .rounded_full()
                .bg(theme::side_bg()),
        )
        .child(icon)
}

/// ブロックの斜めに切った札の書体（shapes.css 464・616・623 行の "BIZ UDGothic"。字の幅がそろう）。
/// 字の間 .02em は、GPUI に字間の指定が無いので付けない
pub fn tag_font<E: Styled>(el: E) -> E {
    crate::style::with_fonts(el, &["BIZ UDGothic", theme::UI_FONT])
}

/// 帳面の縦書きの欄名の帯の幅（themes.css 468 行の grid-template-columns: 22px）
pub const BAND_W: f32 = 22.;

/// 帳面の帯の上の字の色（themes.css 471 行の #ffffff）
pub fn band_text() -> Rgba {
    rgba(0xffffffff)
}

/// 帳面の縦書きの欄名の帯（themes.css 461〜483 行。帳簿の科目の欄）: 黒い帯に白い太字で、名前を上から縦に並べ、件数をその下に置く。
/// 帯は中身の高さまで伸び、名前が中身より長いときは下を切る（overflow hidden）
pub fn band(label: impl IntoElement, count: Option<SharedString>) -> Div {
    div()
        .w(px(BAND_W))
        .flex_none()
        .py(px(8.))
        .flex()
        .flex_col()
        .items_center()
        .overflow_hidden()
        .bg(theme::text_strong())
        .text_color(band_text())
        .text_size(fs_xs())
        .font_weight(gpui::FontWeight::BOLD)
        .child(label)
        // 件数（縦中横。名前から 4px 空ける）
        .when_some(count, |d, n| {
            d.child(
                div()
                    .mt(px(4.))
                    .line_height(fs_xs())
                    .font_weight(gpui::FontWeight::NORMAL)
                    .child(n),
            )
        })
}

/// 欄の名前（開閉の矢印・`extra`（お気に入りの星など）・名前）。帳面の開いた欄は縦書きの帯に入れるので、矢印の下に名前を 1 字ずつ縦に積む
/// （GPUI には writing-mode が無いため。字の間は .25em。themes.css 476 行）。ほかの形と畳んだ欄は横に並べる
/// `band_spaced`: 帳面の畳んだ欄で字の間を空けるか（ステータス・タグの欄と情報パネルの節だけ。themes.css 489 行）
pub fn head_label(open: bool, extra: Option<Div>, name: &str, band_spaced: bool) -> Div {
    let chevron = crate::icons::icon(
        if open {
            crate::icons::Icon::ChevronDown
        } else {
            crate::icons::Icon::ChevronRight
        },
        14.,
    );
    if !(open && current().head == Head::Band) {
        // 帳面の畳んだ欄（横の黒い帯）は、字の間を .12em 空ける（themes.css 489 行の letter-spacing。
        // GPUI に字間の指定が無いので、1 字ずつ並べて間を空ける）
        let spaced = band_spaced && current().head == Head::Band;
        return div()
            .flex()
            .items_center()
            .gap_1()
            .child(chevron)
            .children(extra)
            .map(|d| {
                if spaced {
                    d.child(
                        div()
                            .flex()
                            .gap(fs_xs() * 0.12)
                            .children(name.chars().map(|c| div().child(c.to_string()))),
                    )
                } else {
                    d.child(name.to_owned())
                }
            });
    }
    div()
        .flex()
        .flex_col()
        .items_center()
        // 矢印・印・名前の間は 4px（themes.css 476 行の gap）
        .gap(px(4.))
        .child(chevron)
        .children(extra)
        .child(band_name(name))
}

/// 縦書きの名前（1 字ずつ縦に積む。字の間は .25em）
pub fn band_name(name: &str) -> Div {
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(fs_xs() * 0.25)
        // 縦書きの字送りは 1em（行の高さを字の大きさにそろえる。前は行の高さのままで、帯が 1.5 倍ほど長かった）
        .children(
            name.chars()
                .map(|c| div().line_height(fs_xs()).child(c.to_string())),
        )
}

/// 帳面の開いた欄の、縦書きの名前の帯の長さ（帳面でなければ None）。Electron 版は、欄の高さをふだん帯の長さ以上にする
/// （themes.css 465 行。帯が中身の高さに数えられる。#tagpane の max-height: max-content）。式は Electron 版の帯の中身:
/// 上下の余白 8px（476 行）・開閉の矢印 14px・間 4px・名前 1 字ごとに 1em と字間 .25em（letter-spacing は最後の字の後にも付く）・
/// 件数の要素（`count`。ステータスの欄には無く None。タグの欄は件数が 0 でも空の要素を出す。tags.js 191 行）があれば、間 4px・
/// 上の余白 4px（486 行）と、件数があれば縦中横の 1em（桁が増えても 1em。text-combine-upright: all）。
/// Electron 版で測った帳面のタグの欄は、0 種類 72.4px・1〜2 種類 84.4px（R190）
pub fn band_len(name: &str, count: Option<usize>) -> Option<Pixels> {
    (current().head == Head::Band).then(|| {
        let xs = fs_xs();
        let name_len = xs * 1.25 * name.chars().count() as f32;
        let count = match count {
            // 件数の要素が無いと、名前の最後の字の後の字間（.25em）が付かない（Electron 版で測ったステータスの欄の帯は 106.5px）
            None => -(xs * 0.25),
            Some(0) => px(8.),
            Some(_) => px(8.) + xs,
        };
        px(8. + 14. + 4.) + name_len + count + px(8.)
    })
}

/// 帳面の開いた欄: 左に縦書きの帯、右に中身（.ip-list の上の余白 6px。themes.css 482 行）。
/// サイドバーの欄は上に破線を引いて区切る（351 行）
fn band_box(place: Place, label: AnyElement, count: Option<SharedString>, body: AnyElement) -> Div {
    let side = matches!(place, Place::Side);
    div()
        .min_h_0()
        .flex()
        // 欄の上の区切りは、外枠より一段薄い --side-line-soft（style.css 100・179 行）
        .when(side, |d| {
            d.border_t_1()
                .border_dashed()
                .border_color(theme::side_line_soft())
        })
        .child(band(label, count))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .flex()
                .flex_col()
                .when(!side, |d| d.pt(px(6.)))
                .child(body),
        )
}

/// 開いた named_box の、中身の上と下に付く高さ（見出し・余白・線と、窓枠の箱の上の外の余白）。
/// 中身の高さに足すと箱の高さになる（タグ欄の高さを中身より大きくしないため）
pub fn named_box_chrome() -> (Pixels, Pixels) {
    match current().head {
        Head::Line => (px(FRAME_BOX_MARGIN_Y) + fs_calc(FRAME_HEAD_H), px(1.)),
        Head::Cut => (
            px(BLOCK_HEAD_MARGIN_TOP + BLOCK_HEAD_H + BLOCK_HEAD_MARGIN_BOTTOM),
            px(0.),
        ),
        // 帳面: 見出しの行は無く（帯は中身の左）、上の破線だけ
        Head::Band => (px(1.), px(0.)),
        // 文字の見出し（head の py_1 と、文字の高さ）と、上の破線
        Head::Plain => (fs_xs() * 1.6 + px(9.), px(0.)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(theme: &str, chosen: &str) -> &'static str {
        SHAPES[index_of(theme, chosen)].key
    }

    #[test]
    fn kanji_numbers_follow_japanese_informal() {
        let got: Vec<String> = [1, 9, 10, 11, 20, 21, 99, 100, 105]
            .map(kanji_number)
            .into();
        assert_eq!(
            got,
            [
                "一",
                "九",
                "十",
                "十一",
                "二十",
                "二十一",
                "九十九",
                "百",
                "百五"
            ]
        );
    }

    #[test]
    fn standard_theme_uses_chosen_shape() {
        assert_eq!(key("dark", "frame"), "frame");
        assert_eq!(key("solarized-osaka", "block"), "block");
    }

    #[test]
    fn ledger_theme_fixes_ledger_shape() {
        // 選んだ形によらず帳面（Electron 版の shapeKeyOf と同じ）
        assert_eq!(key("ledger", "block"), "ledger");
        assert_eq!(key("ledger", "frame"), "ledger");
        assert_eq!(fixed_by("ledger").map(|s| s.key), Some("ledger"));
        assert!(fixed_by("dark").is_none());
    }

    #[test]
    fn three_shapes_in_electron_order() {
        let keys: Vec<&str> = SHAPES.iter().map(|s| s.key).collect();
        assert_eq!(keys, ["frame", "block", "ledger"]);
        assert_eq!(STANDARD_SHAPES, ["frame", "block"]);
        // 帳面は選べない（標準の形に入らない）
        assert!(!STANDARD_SHAPES.contains(&"ledger"));
    }

    #[test]
    fn shape_declarations_match_electron_look() {
        let by = |k: &str| SHAPES.iter().find(|s| s.key == k).unwrap();
        let (frame, block, ledger) = (by("frame"), by("block"), by("ledger"));
        assert_eq!(frame.radius, 4.0);
        assert_eq!((block.radius, ledger.radius), (0.0, 0.0));
        assert!(frame.pane_frame && !block.pane_frame);
        assert!(block.sel_accent && block.sel_bold && !frame.sel_accent);
        assert_eq!(
            (frame.tab, block.tab, ledger.tab),
            (TabLook::Outline, TabLook::Fill, TabLook::Ledger)
        );
        assert_eq!((frame.head, block.head), (Head::Line, Head::Cut));
        assert!(ledger.seal && ledger.hard_shadow);
    }

    #[test]
    fn shape_colors_follow_css_formulas() {
        use crate::themes_gen::THEMES;
        for t in &THEMES {
            let ch = |c: u32, i: u32| ((c >> (24 - 8 * i)) & 0xff) as f32;
            // --accent-fill: color-mix(in srgb, var(--accent) 80%, var(--text-strong))
            for i in 0..3 {
                let want = (ch(t.c.accent, i) * 0.8 + ch(t.c.text_strong, i) * 0.2).round();
                assert_eq!(ch(t.sh.accent_fill, i), want, "{} accent_fill", t.key);
            }
        }
        let dark = THEMES.iter().find(|t| t.key == "dark").unwrap();
        assert_eq!(dark.sh.side_fill, dark.sh.accent_fill);
    }
}
