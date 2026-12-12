//! 一番上の段（アプリバーを無くした形。2026-12-02 のユーザーの決め「Claude デスクトップに倣う」。Electron 版の #titlebar とはわざと違える。
//! docs/PARITY.md）。一番上の段は 1 本で、その上に「持ち場」を 3 つだけ置く:
//!   左の持ち場 = サイドバーのトグル（サイドバーを開いても閉じても同じ位置。render_top_corner）
//!   ペインの持ち場 = ペインごとのタブの段（[タブ…][＋] …空き… [鍵][分割]。狭いときは「…」。app/panes.rs の render_tabs）
//!   窓の持ち場 = [目次] 4px [—][□][×]（段と同じ地の上に平らに置く。render_top_controls）
//! 部品は自分の持ち場の外に描かず、押せない。窓の持ち場に接するペインは、鍵・分割を窓の持ち場の ZONE_GAP 左に寄せ（目次と窓の
//! ボタンと 1 列に並べる。2026-12-02 のユーザーの決め）、その左に何も置かない掴み代を取る（タブが一杯でも窓を運べる）。
//! 約束は tools/e2e/topbar.mjs（cases/topbar.test.mjs）。開いているメモの場所（パンくず）は、タブの段の下の細い行（render_path_row）。
//!
//! 窓の操作は OS に任せる。何も無い所を「つかんで動かす所」（HTCAPTION）、3 つのボタンを OS の最小化・最大化・閉じるの
//! ボタン（HTMINBUTTON など）として GPUI に知らせるだけで、ドラッグ・ダブルクリックの最大化・Aero スナップ・
//! Windows 11 のスナップレイアウト・× の WM_CLOSE（常駐ならトレイに隠す）は OS と GPUI が行う。
//! 上の縁・角で大きさを変えるのは、vendor/gpui の handle_hit_test_msg（縁の帯を、つかんで動かす所より先に答える。JADE.md）

use gpui::{
    AnyElement, Context, Hsla, InteractiveElement, IntoElement, ParentElement, Rgba,
    StatefulInteractiveElement, Styled, Window, WindowControlArea, div, prelude::FluentBuilder, px,
    rgba,
};

use super::{JadeApp, OpenQuick, TogglePanel};
use crate::i18n::tr;
use crate::icons::{Icon, icon};
use crate::titlebar_gen::{self as tb, LOOKS, Look};
use crate::tooltip::tip;
use crate::{shape, style, theme};

/// 今の形の見た目（パレットの入力欄の形と、パレットを重ねる帯の高さに使う。LOOKS に無い形は無いが、無ければ先頭の窓枠）
fn look() -> &'static Look {
    let key = shape::current().key;
    LOOKS.iter().find(|l| l.shape == key).unwrap_or(&LOOKS[0])
}

/// 一番上の段の高さ（窓の持ち場・左上のトグル・タブの段の高さ）
pub(crate) const TOP_H: f32 = 36.;
/// サイドバーの頭の行（トグルの持ち場・歯車）の高さ。検索の欄はこのすぐ下から始まり、窓枠の形では、本文の枠の上の線もこの高さを
///   通る（2026-12-02 のユーザーの決め「検索窓の上部線と高さを一致」。タブの段の高さ app/panes.rs の TOPBAR_H をこの値から出し、
///   枠はタブの段のすぐ下から始まる。片方だけ動いてずれないように、どちらもこの値から出す）
pub(crate) const SIDE_HEAD_H: f32 = TOP_H;
/// アイコンのボタンの押せる範囲（一辺）と、絵の大きさ
pub(crate) const ICON_HIT: f32 = 28.;
pub(crate) const ICON_SIZE: f32 = 16.;
/// 窓の持ち場の、目次と窓のボタンの間
pub(crate) const ZONE_GAP: f32 = 4.;
/// 窓の持ち場に接するペインの、タブの並び（＋）と道具の組の間の掴み代（下限）。タブが一杯でも、ここをつかんで窓を運べる。
///   窓のボタンの幅（46px）より広くして、つかめる所と分かる幅にする（前は道具と窓の持ち場の間に取ったが、ユーザーの決め
///   「右に寄せて整列」で、道具は窓の持ち場の隣へ寄せ、掴み代はその左へ移した。2026-12-02）
pub(crate) const GRIP: f32 = 56.;
const _: () = assert!(GRIP > tb::WIN_BTN_W);
/// 左の持ち場: トグルの左の余白と、トグルの後の空き（サイドバーを閉じたとき、最初のタブはここから始まる）
pub(crate) const CORNER_PAD: f32 = 8.;
pub(crate) const CORNER_GAP: f32 = 12.;
/// タブの段の下の、場所（パンくず）の行の高さ
pub(crate) const PATH_ROW_H: f32 = 26.;

/// 窓の持ち場の幅（目次・すき間・窓のボタン 3 つ）
pub(crate) fn zone_w() -> f32 {
    let drawn = ZONE_W.with(|c| c.get());
    if drawn > 0. {
        drawn
    } else {
        ICON_HIT + ZONE_GAP + tb::WIN_BTN_W * 3.
    }
}

thread_local! {
    /// 前のコマで描いた窓の持ち場の幅（0 ならまだ描いていない）。共有中は、目次の代わりの「共有中 ― 終了」のボタンの分だけ
    ///   広く、その幅は字の大きさで変わるので、描いた幅で測る（前は目次の幅で決め打ちにして、窓枠の上の線がボタンの下を通った）
    static ZONE_W: std::cell::Cell<f32> = const { std::cell::Cell::new(0.) };
}

/// 左の持ち場の幅（サイドバーを閉じたとき、最初のペインの段はここから使える）
pub(crate) fn corner_w() -> f32 {
    CORNER_PAD + ICON_HIT + CORNER_GAP
}

/// 一番上の段の、28×28 のアイコンのボタン（トグル・目次・サイドバーの頭の行の設定）。ふだんは `color`、乗せたときに字の色。
///   色は前の作り（Electron 版）と同じ: 目次は薄い字の色（.tb-actions .iconbtn）、サイドバーのトグルは開いている間だけ濃い色、
///   設定は左端の列の薄い色（#rail の .iconbtn。左端の列を無くしても、同じ部品の色のまま。字の突き合わせ）
pub(super) fn top_icon(
    id: &'static str,
    name: Icon,
    color: gpui::Rgba,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .group(id)
        // つかんで動かす所の上に置くので、後ろの帯を隠す（隠さないと、押しても窓が動く）
        .occlude()
        .flex_none()
        .size(px(ICON_HIT))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .rounded(shape::radius())
        // 乗せたときの色は 0.09 秒かけて移す（設定「動き」。motion.css の --mo-colors）
        .map(|d| crate::motion::hover_bg(d, id, theme::hover_bg()))
        .child(
            icon(name, ICON_SIZE)
                .text_color(color)
                .group_hover(id, |s| s.text_color(theme::text())),
        )
}

impl JadeApp {
    /// 窓の持ち場（目次・最小化・最大化・閉じる）。窓の右上の角に、段と同じ地の上に平らに置く（別の板を敷かない）。
    /// 共有中は目次の代わりに「共有中 ― 終了」（情報パネルは隠していて、押すと開閉の記憶だけが変わるので、目次は出さない。
    /// index.html 26 行の #btn-share-stop と style.css 287〜293 行・284 行の #btn-info）
    pub(super) fn render_top_controls(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (glyph, label) = if window.is_maximized() {
            (Icon::WinRestore, tr("元のサイズに戻す"))
        } else {
            (Icon::WinMax, tr("最大化"))
        };
        let sharing = crate::share::is_sharing();
        div()
            .id("win-zone")
            .absolute()
            .top_0()
            .right_0()
            .h(px(TOP_H))
            .flex()
            .items_center()
            // 描いた幅を覚える（zone_w。変わったら、もう 1 コマ描いて、ペインの段の右の空きを合わせる）
            .child(
                gpui::canvas(
                    |bounds, window, _| {
                        let w = f32::from(bounds.size.width);
                        if (ZONE_W.with(|c| c.get()) - w).abs() > 0.5 {
                            ZONE_W.with(|c| c.set(w));
                            window.refresh();
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            )
            .when(sharing, |d| {
                d.child(
                    div()
                        .id("share-stop")
                        .occlude()
                        .h(px(24.))
                        .px(px(10.))
                        .mr(px(ZONE_GAP))
                        .flex()
                        .items_center()
                        .gap(px(5.))
                        .flex_none()
                        .border_1()
                        .border_color(theme::accent())
                        .rounded(shape::radius_chip())
                        .text_color(theme::accent_text())
                        .text_size(style::fs_xs())
                        .whitespace_nowrap()
                        .cursor_pointer()
                        .hover(|s| s.bg(theme::hover_bg()))
                        .tooltip(tip(tr("共有モードを終了 (F5)")))
                        .child(icon(Icon::Present, 14.))
                        .child(tr("共有中"))
                        .child(div().opacity(0.6).child("―"))
                        .child(tr("終了"))
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_share(cx))),
                )
            })
            .when(!sharing, |d| {
                d.child(
                    top_icon("tb-info", Icon::Panel, theme::muted())
                        .tooltip(tip(tr("アウトライン・バックリンク・タグ (Ctrl+Shift+O)")))
                        .on_click(cx.listener(|_, _, window, cx| {
                            window.dispatch_action(Box::new(TogglePanel), cx)
                        })),
                )
                .child(div().flex_none().w(px(ZONE_GAP)))
            })
            .child(win_button(
                "win-min",
                Icon::WinMin,
                WindowControlArea::Min,
                tr("最小化"),
                false,
            ))
            .child(win_button(
                "win-max",
                glyph,
                WindowControlArea::Max,
                label,
                false,
            ))
            .child(win_button(
                "win-close",
                Icon::WinClose,
                WindowControlArea::Close,
                tr("閉じる"),
                true,
            ))
            .into_any_element()
    }

    /// 左の持ち場（サイドバーのトグル）。サイドバーを開いても閉じても同じ位置（id は前の左端の列のボタンと同じ。E2E が押す）
    pub(super) fn render_top_corner(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .id("top-corner")
            .absolute()
            .top_0()
            .left(px(CORNER_PAD))
            .h(px(TOP_H))
            .flex()
            .items_center()
            .child(
                top_icon(
                    "rail-sidebar",
                    Icon::Sidebar,
                    if self.sidebar_drawn() {
                        theme::side_text()
                    } else {
                        theme::side_muted()
                    },
                )
                .tooltip(tip(tr("サイドバーの開閉 (Ctrl+Shift+B)")))
                .on_click(cx.listener(|_, _, window, cx| {
                    window.dispatch_action(Box::new(super::ToggleSidebar), cx)
                })),
            )
            .into_any_element()
    }

    /// タブの段の下・本文の上の、場所の細い行（nav.js の renderCrumb の中身。フォルダ › … › メモ名・未保存の印。メモを開いていなければ
    /// 「メモを検索・コマンドを実行」）。押すとメモの検索（Ctrl+P）。操作中のペインでパレットを開いている間は、行は空けておき、
    /// パレットをペインの上に重ねる（render_pane_palette）
    pub(super) fn render_path_row(
        &self,
        doc: Option<&super::OpenDoc>,
        active: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if active && self.quick.is_some() {
            return div().flex_none().h(px(PATH_ROW_H)).into_any_element();
        }
        let place = doc.and_then(|d| self.crumb_place_of(d, cx));
        div()
            // id は E2E が場所の行を探すため（操作中のペイン・もう一方のペイン）
            .id(if active { "path-row" } else { "path-row-2" })
            .flex_none()
            .h(px(PATH_ROW_H))
            .px(px(14.))
            .flex()
            .items_center()
            .cursor_pointer()
            .tooltip(tip(tr("メモを検索 (Ctrl+P) / コマンド (Ctrl+Shift+P)")))
            .on_click(
                cx.listener(|_, _, window, cx| window.dispatch_action(Box::new(OpenQuick), cx)),
            )
            .child(path_items(place))
            .into_any_element()
    }

    /// パレットを開いている間、前のタイトルバーと同じ高さ・地の帯を、場所の行の所から本文の上へ重ねる（入力欄の上下の空き・
    ///   窓枠の名前の札の置き場を、前のタイトルバーの中と同じにする。場所の行の 26px に押し込むと、札と打った字がタブの段に
    ///   くっついた。試作の見立て）。本文より後に描くので、ペインの子の最後に置く（render_pane）。`top` は場所の行の、
    ///   ペインの上の端からの位置。`inset` は左右の空き（窓枠は枠の線の内側）
    pub(super) fn render_pane_palette(
        &self,
        top: f32,
        inset: f32,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let palette = self.render_palette(look().crumb, window, cx)?;
        Some(
            div()
                .id("palette-band")
                .absolute()
                .top(px(top))
                .left(px(inset))
                .right(px(inset))
                .h(px(look().height))
                .px(px(10.))
                .flex()
                .items_center()
                .bg(theme::bar_bg())
                .occlude()
                .child(div().flex_1().max_w(px(tb::CENTER_MAX)).child(palette))
                .into_any_element(),
        )
    }

    /// 場所の行に出す場所（フォルダの仮想パス・メモ名・未保存か）。メモを開いていなければ None
    fn crumb_place_of(
        &self,
        doc: &super::OpenDoc,
        cx: &Context<Self>,
    ) -> Option<(String, String, bool)> {
        let e = doc.editor.read(cx);
        if !crumb_shows_place(e.is_image_tab(), super::help::is_help(&e.file)) {
            return None;
        }
        let dirty = e.is_dirty();
        Some(match self.memo_of(doc) {
            Some(m) => (m.folder.clone(), m.title.clone(), dirty),
            // 保存前のメモ: 作るフォルダと、タブと同じ名前（題の欄の文字か「無題 N」）
            None => (e.folder.clone(), self.tab_name(&doc.editor, cx), dirty),
        })
    }
}

/// 場所の並び（フォルダ › … › メモ名・未保存の点）。無ければ検索の案内
fn path_items(place: Option<(String, String, bool)>) -> gpui::Div {
    let sub = theme::muted();
    let el = div()
        .min_w(px(0.))
        .flex()
        .items_center()
        .gap(px(tb::CRUMB_GAP))
        .overflow_hidden()
        .whitespace_nowrap()
        .text_size(style::fs_xs())
        .text_color(sub);
    let Some((folder, title, dirty)) = place else {
        return el
            .child(icon(Icon::Search, 12.).text_color(sub))
            .child(crate::ellipsis::ellipsis(tr("メモを検索・コマンドを実行")))
            .child(div().ml(px(tb::KBD_GAP)).opacity(0.8).child("Ctrl+P"));
    };
    let mut el = el.child(icon(Icon::Folder, 12.).text_color(sub));
    for d in folder.split('/').filter(|d| !d.is_empty()) {
        el = el
            .child(
                div()
                    .min_w(px(0.))
                    .truncate()
                    .child(crate::ellipsis::ellipsis(d.to_owned())),
            )
            .child(sep(sub));
    }
    el.child(
        div()
            .min_w(px(0.))
            .truncate()
            .text_color(theme::text())
            .child(crate::ellipsis::ellipsis(title)),
    )
    .when(dirty, |d| {
        d.child(icon(Icon::Dot, 12.).text_color(theme::accent_text()))
    })
}

/// 場所の行に場所を出すか（Electron 版 nav.js 289〜302 行の renderCrumb。編集画面でない画像のタブ・ヘルプは、検索の案内を出す）
fn crumb_shows_place(image: bool, help: bool) -> bool {
    !image && !help
}

/// 場所の区切り（›。.sep は不透明度 .7）
fn sep(color: Rgba) -> impl IntoElement {
    let c: Hsla = color.into();
    icon(Icon::ChevronRight, 12.).text_color(c.opacity(0.7))
}

/// 窓の操作ボタン（Windows 11 と同じ幅・配置。絵は 24px の枠の 1px の線で、上から WIN_ICON_TOP の整数の位置）。
/// 押したときの動きは OS のボタンと同じ（GPUI が HTMINBUTTON などとして扱う）。絵は、ほかの段のアイコンと同じく、
/// ふだんは薄く、乗せたときに濃く（閉じるは赤の地に白）
fn win_button(
    id: &'static str,
    name: Icon,
    area: WindowControlArea,
    label: &'static str,
    close: bool,
) -> impl IntoElement {
    let glyph = icon(name, 24.).text_color(theme::text());
    div()
        .id(id)
        .group(id)
        .occlude()
        .tooltip(tip(label))
        .window_control_area(area)
        .w(px(tb::WIN_BTN_W))
        .h_full()
        .pt(px(tb::WIN_ICON_TOP))
        .flex()
        .justify_center()
        .items_start()
        .map(|d| {
            if close {
                crate::motion::hover_bg(d, id, rgba(tb::CLOSE_HOVER_BG))
                    .child(glyph.group_hover(id, |s| s.text_color(rgba(tb::CLOSE_HOVER_TEXT))))
            } else {
                crate::motion::hover_bg(d, id, theme::hover_bg())
                    .child(glyph.group_hover(id, |s| s.text_color(theme::text())))
            }
        })
}

#[cfg(test)]
mod crumb_tests {
    use super::*;

    #[test]
    fn 画像とヘルプのタブではパンくずに検索の案内を出す() {
        // 画像・ヘルプのタブでも「📁 新しいメモ」と出ていた（レビュー 6 の 11）
        assert!(!crumb_shows_place(true, false));
        assert!(!crumb_shows_place(false, true));
        assert!(crumb_shows_place(false, false));
    }

    #[test]
    fn 窓の持ち場は_目次と窓のボタン_3_つの幅() {
        // 掴み代が窓のボタンの幅より広いことは、GRIP の後の const の assert で、組み立てのときに見る
        assert_eq!(zone_w(), ICON_HIT + ZONE_GAP + tb::WIN_BTN_W * 3.);
    }
}
