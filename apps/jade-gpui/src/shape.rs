//! 画面の形。角丸の 1 つの形だけを持つ（前の窓枠・ブロック・帳面は、タグ design/before-stone にある）。
//!
//! 見た目の手本は、今の主なデスクトップアプリとブラウザに共通する作り: 角丸、明暗だけの面、細い線か線なし、
//! 控えめな選択の地、強調色はほぼ無し。段は影ではなく面の濃淡で作る。
//! 角丸の目盛りは 4・6・8・12px: ボタン・入力欄・タブ・一覧の行は 8px、浮く物（メニュー・確認の画面・パレット）と箱は 12px、札は 6px。
//! 部品の寸法（ツリーの行の高さ・札の余白など）も、ここから `shape::TREE_ROW_H` のように使う。
//! 文字の段から決まる寸法（FsCalc）は style::fs_calc で px にする

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, Div, IntoElement, ParentElement, Pixels, Rgba, SharedString, Styled, div, px,
};

use crate::style::fs_xs;
use crate::theme;

// ---------- 角丸 ----------

/// ボタン・入力欄・タブ・一覧の行の角丸
pub const RADIUS: f32 = 8.;
/// 浮く物（メニュー・確認の画面・パレット）と箱の角丸
pub const RADIUS_LG: f32 = 12.;
/// 札（タグ・ステータス）の角丸
pub const RADIUS_CHIP: f32 = 6.;

/// ボタン・入力欄・タブ・一覧の行の角丸
pub fn radius() -> Pixels {
    px(RADIUS)
}

/// 浮く物と箱の角丸
pub fn radius_lg() -> Pixels {
    px(RADIUS_LG)
}

/// 札の角丸
pub fn radius_chip() -> Pixels {
    px(RADIUS_CHIP)
}

/// 浮くメニューの箱（右クリックのメニュー・選択欄の一覧など）: 浮く物の角丸・枠の線・地・影と、中の余白・字の大きさ
pub fn menu_box(d: Div) -> Div {
    use crate::style::JadeStyled as _;
    d.p(px(4.))
        .rounded(radius_lg())
        .border_1()
        .border_color(theme::border())
        .bg(theme::panel())
        .float_shadow()
        .text_size(crate::style::fs_sm())
        // 本文の行間（設定の 1.8 など）を受け継がず、画面の行間 1.6 にする
        .line_height(gpui::relative(1.6))
        .text_color(theme::text())
}

/// 浮くメニューの中の行（menu_box の中に並べる）
pub fn menu_row(d: gpui::Stateful<Div>) -> gpui::Stateful<Div> {
    use gpui::InteractiveElement as _;
    d.px(px(10.))
        .py(px(5.))
        .rounded(radius())
        .cursor_pointer()
        .hover(|s| s.bg(theme::hover_bg()))
}

// ---------- 部品の寸法 ----------

/// 式の元にする文字の段（画面の小さい文字・画面の文字）
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fs {
    Xs,
    Ui,
}

/// 文字の段から決まる寸法: max(min, 段 × k + add)（px）
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct FsCalc {
    pub base: Fs,
    pub k: f32,
    pub add: f32,
    pub min: f32,
}

/// 画面の小さい文字（件数・補足・欄の見出し）。画面の文字サイズ − 2px、12px より小さくしない
pub const FS_XS: FsCalc = FsCalc {
    base: Fs::Ui,
    k: 1.0,
    add: -2.0,
    min: 12.0,
};

/// 画面のやや小さい文字。画面の文字サイズ − 1px、12px より小さくしない
pub const FS_SM: FsCalc = FsCalc {
    base: Fs::Ui,
    k: 1.0,
    add: -1.0,
    min: 12.0,
};

/// ツリー・お気に入りの行の最小の高さ
pub const TREE_ROW_H: f32 = 30.0;

/// ツリーの 1 段の字下げ
pub const TREE_INDENT: f32 = 16.0;

/// タグ・ステータスの欄の行の最小の高さ
pub const TAG_ROW_H: f32 = 26.0;

/// 札（タグ・ステータス・「+ タグ」）の上下の余白
pub const CHIP_PAD_Y: f32 = 1.0;

/// 札の左右の余白
pub const CHIP_PAD_X: f32 = 8.0;

/// 札の中の、印と文字のすき間
pub const CHIP_GAP: f32 = 4.0;

/// ステータスの札の左の余白（印の分だけ詰める）
pub const STATUS_CHIP_PAD_LEFT: f32 = 6.0;

/// 文字数の帯の高さ
pub const STATUS_BAR_H: FsCalc = FsCalc {
    base: Fs::Xs,
    k: 1.6,
    add: 6.0,
    min: 0.0,
};

// ---------- 部品 ----------

/// サイドバーの選択中の行（一覧のメモ・絞り込み中のタグとステータス）。テーマの選択の地と字の色
pub fn side_selected<T: Styled>(el: T) -> T {
    el.bg(theme::side_selected_bg())
        .text_color(theme::side_selected_text())
}

/// 欄の見出しを置く場所（字の色が違う）
#[derive(Clone, Copy)]
pub enum Place {
    /// 左のサイドバー
    Side,
    /// 右の情報パネル
    Panel,
}

fn muted_of(place: Place) -> Rgba {
    match place {
        Place::Side => theme::side_muted(),
        Place::Panel => theme::muted(),
    }
}

/// 欄の見出し（named_box の上の行。畳んだ欄はこれだけ）: 控えめな色の小さな字だけ。`count` は右端の件数
fn head(place: Place, label: AnyElement, count: Option<SharedString>) -> Div {
    let fg = muted_of(place);
    div()
        .px_3()
        .pt(px(10.))
        .pb_1()
        .flex()
        .items_center()
        .gap_1()
        .text_size(fs_xs())
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(fg)
        .child(label)
        .when_some(count, |d, n| {
            d.child(
                div()
                    .ml_auto()
                    .flex_none()
                    .font_weight(gpui::FontWeight::NORMAL)
                    .child(n),
            )
        })
}

/// 見出しの付いた欄（サイドバーのお気に入り・ステータス・タグの欄、右パネルの節）。
/// `label` は矢印と名前、`count` は右端の件数、`body` は中身（None は畳んだ欄）。枠の線は引かない
pub fn named_box(
    place: Place,
    label: impl IntoElement,
    count: Option<SharedString>,
    body: Option<AnyElement>,
) -> Div {
    let head = head(place, label.into_any_element(), count);
    let Some(body) = body else {
        return head;
    };
    div()
        .min_h_0()
        .flex()
        .flex_col()
        .child(head.flex_none())
        .child(body)
}

/// 開いた named_box の、中身の上と下に付く高さ（見出しの行）。中身の高さに足すと欄の高さになる
pub fn named_box_chrome() -> (Pixels, Pixels) {
    // head の上 10px・下 4px と、字の行の高さ
    (fs_xs() * 1.6 + px(14.), px(0.))
}

/// 欄の名前（開閉の矢印・`extra`（お気に入りの星など）・名前）
pub fn head_label(open: bool, extra: Option<Div>, name: &str) -> Div {
    div()
        .flex()
        .items_center()
        .gap_1()
        .child(crate::icons::icon(
            if open {
                crate::icons::Icon::ChevronDown
            } else {
                crate::icons::Icon::ChevronRight
            },
            14.,
        ))
        .children(extra)
        .child(name.to_owned())
}

/// 入力欄の枠の色（`rest` はフォーカスの無いときの枠の色）。
/// フォーカスのある欄だけ、枠を濃い灰色（theme::focus_border）にする
pub fn input_frame(el: Div, focused: bool, rest: Rgba) -> Div {
    el.border_color(if focused { theme::focus_border() } else { rest })
}

/// 主ボタンの地と字の色。`danger` は危険なボタン
pub fn primary_colors(danger: bool) -> (Rgba, Rgba) {
    if danger {
        (theme::error(), theme::ink_on(theme::error()))
    } else {
        (theme::accent(), theme::on_accent())
    }
}

/// 入力候補の行。`on` は選んでいる行（控えめな選択の地）
pub fn complete_row(d: gpui::Stateful<Div>, on: bool) -> gpui::Stateful<Div> {
    d.rounded(radius()).when(on, |d| d.bg(theme::hover_bg()))
}

/// 入力候補の行の説明の字の色
pub fn complete_sub() -> Rgba {
    theme::muted()
}

/// サイドバーの一番下のフルパスの余白
pub fn side_path_box(d: Div) -> Div {
    d.px_3().py_1()
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::Styled;

    /// 形は 1 つ: ボタン・入力欄・タブ・選んだ行は 8px、浮く物と箱は 12px の角丸。札はその間
    #[test]
    fn stone_has_one_rounded_shape() {
        assert_eq!(radius(), px(8.));
        assert_eq!(radius_lg(), px(12.));
    }

    /// 入力欄の枠は、フォーカスのある間だけ濃い灰色。ほかは渡した線の色のまま
    #[test]
    fn input_frame_is_darker_only_while_focused() {
        let rest = theme::border();
        // 枠の色は Hsla で持つので、比べる側も Hsla にする
        let color = |focused| input_frame(gpui::div(), focused, rest).style().border_color;
        assert_eq!(color(true), Some(gpui::Hsla::from(theme::focus_border())));
        assert_eq!(color(false), Some(gpui::Hsla::from(rest)));
    }
}
