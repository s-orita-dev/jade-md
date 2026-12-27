//! 一番上の段（アプリバーを無くした形。2026-12-02 のユーザーの決め「Claude デスクトップに倣う」。Electron 版の #titlebar とはわざと違える。
//! docs/PARITY.md）。一番上の段は 1 本で、その上に「持ち場」を 3 つだけ置く:
//!   左の持ち場 = サイドバーのトグル（サイドバーを開いても閉じても同じ位置。render_top_corner）
//!   ペインの持ち場 = ペインごとのタブの段（[タブ…][＋] …空き… [鍵][分割]。狭いときは「…」。app/panes.rs の render_tabs）
//!   窓の持ち場 = [目次] 4px [—][□][×]（段と同じ地の上に平らに置く。render_top_controls）
//! 部品は自分の持ち場の外に描かず、押せない。窓の持ち場に接するペインは、鍵・分割を窓の持ち場の ZONE_GAP 左に寄せ（目次と窓の
//! ボタンと 1 列に並べる。2026-12-02 のユーザーの決め）、その左に何も置かない掴み代を取る（タブが一杯でも窓を運べる）。
//! 約束は tools/e2e/topbar.mjs（cases/topbar.test.mjs）。開いているメモの場所（フォルダ）は、題の上の小さな行（render_path_row）。
//!
//! 窓の操作は OS に任せる。何も無い所を「つかんで動かす所」（HTCAPTION）、3 つのボタンを OS の最小化・最大化・閉じるの
//! ボタン（HTMINBUTTON など）として GPUI に知らせるだけで、ドラッグ・ダブルクリックの最大化・Aero スナップ・
//! Windows 11 のスナップレイアウト・× の WM_CLOSE（常駐ならトレイに隠す）は OS と GPUI が行う。
//! 上の縁・角で大きさを変えるのは、vendor/gpui の handle_hit_test_msg（縁の帯を、つかんで動かす所より先に答える。JADE.md）

use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, Window, WindowControlArea, div, prelude::FluentBuilder, px,
    rgba,
};

use super::{JadeApp, OpenQuick, TogglePanel};
use crate::i18n::{tf, tr};
use crate::icons::{Icon, icon};
use crate::titlebar_dims as tb;
use crate::tooltip::tip;
use crate::{shape, style, theme};

/// 一番上の段の高さ（窓の持ち場・左上のトグル・タブの段の高さ）
pub(crate) const TOP_H: f32 = 40.;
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
                        .border_color(theme::border_strong())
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

    /// 題の上の、メモのフォルダの小さな行（「仕事 / 手順」）。メモの名前は、題とタブに出ているので出さない。
    /// ルートのすぐ下のメモなど、出すフォルダが無ければ、行の高さだけ取る（題の位置を、どのメモでも同じにする）。
    /// 押すとメモの検索（Ctrl+P）
    pub(super) fn render_path_row(
        &self,
        doc: &super::OpenDoc,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let folder = match self.memo_of(doc) {
            Some(m) => m.folder.clone(),
            // 保存前のメモ: 作るフォルダ
            None => doc.editor.read(cx).folder.clone(),
        };
        let place = match crate::vpath::loose_path(&folder) {
            // 共有モードでは、ユーザー名などの入った場所を人に見せない（フォルダの名前だけにする）
            Some(_) if crate::share::is_sharing() => tf!(
                "フォルダの外: {path}",
                path = super::loose::folder_name(&folder)
            ),
            // フォルダの外のメモは、実際の場所を全部出す（どこに保存されるかが分かるように）
            Some(dir) => tf!("フォルダの外: {path}", path = dir.display()),
            None => self.place_label(&folder),
        };
        let active = self.doc.as_ref().is_some_and(|d| d.editor == doc.editor);
        div()
            // id は E2E が場所の行を探すため（操作中のペイン・もう一方のペイン）
            .id(if active { "path-row" } else { "path-row-2" })
            .mb(px(6.))
            .max_w_full()
            .h(style::fs_xs() * 1.6)
            .flex()
            .when(!place.is_empty(), |d| {
                d.child(
                    div()
                        .id("path-place")
                        .min_w_0()
                        .truncate()
                        .cursor_pointer()
                        .text_size(style::fs_xs())
                        .line_height(style::fs_xs() * 1.6)
                        .text_color(theme::muted())
                        .hover(|s| s.text_color(theme::text()))
                        .tooltip(tip(tr("メモを検索 (Ctrl+P) / コマンド (Ctrl+Shift+P)")))
                        .on_click(cx.listener(|_, _, window, cx| {
                            window.dispatch_action(Box::new(OpenQuick), cx)
                        }))
                        .child(crate::ellipsis::ellipsis(place)),
                )
            })
            .into_any_element()
    }

    /// 画面に出すフォルダの場所（「仕事 / 手順」）。開いているルートが 1 つだけなら、どのメモでも同じルートの名前は省く
    pub(super) fn place_label(&self, folder: &str) -> String {
        place_label(folder, self.roots.len())
    }
}

/// フォルダの仮想パス（「メモ/仕事/手順」）を、画面に出す形（「仕事 / 手順」）にする。ルートが 2 つ以上なら、ルートの名前から出す
fn place_label(folder: &str, roots: usize) -> String {
    let skip = usize::from(roots <= 1);
    let parts: Vec<&str> = folder.split('/').filter(|d| !d.is_empty()).collect();
    parts.get(skip..).unwrap_or_default().join(" / ")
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
mod tests {
    use super::*;

    #[test]
    fn 場所は_ルートが_1_つなら_その中のフォルダだけを出す() {
        assert_eq!(place_label("メモ/仕事/手順", 1), "仕事 / 手順");
        assert_eq!(place_label("メモ", 1), "");
        assert_eq!(place_label("メモ/仕事", 2), "メモ / 仕事");
        assert_eq!(place_label("", 1), "");
    }

    #[test]
    fn 窓の持ち場は_目次と窓のボタン_3_つの幅() {
        // 掴み代が窓のボタンの幅より広いことは、GRIP の後の const の assert で、組み立てのときに見る
        assert_eq!(zone_w(), ICON_HIT + ZONE_GAP + tb::WIN_BTN_W * 3.);
    }
}
