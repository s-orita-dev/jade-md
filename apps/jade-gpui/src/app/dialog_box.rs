//! ダイアログの題と箱の形（Electron 版の dialog と dialog > h2:first-child）。タグの名前の変更・履歴が使う。
//! 箱は style.css 888 行（地・枠・角丸・余白）と shapes.css 315〜342 行（窓枠の線の箱）、
//! 題は style.css 890 行・shapes.css 335〜342 行（窓枠）・451 行（ブロック）・themes.css 641 行（帳面）

use super::*;
use crate::style::JadeStyled;
use gpui::Div;

/// 題。窓枠は線の箱の上の線に乗せる小さい文字、ブロックは斜めに切った札、帳面は上の端の幅いっぱいの黒い帯、
/// ほかは大きい文字。`id` は E2E が題の札の色を測るため、`below` は題の下の余白（style.css 890 行は 8px、
/// タグの名前の変更は 14px。style.css 961 行）
pub(super) fn title(text: &str, id: &'static str, below: f32) -> Div {
    match crate::shape::current().head {
        crate::shape::Head::Line => div()
            .absolute()
            .top_0()
            .left(px(18.))
            .h(px(16.))
            .px(px(5.))
            .flex()
            .items_center()
            .bg(theme::panel())
            .text_size(crate::style::fs_xs())
            .child(text.to_owned()),
        crate::shape::Head::Cut => {
            div()
                .mb(px(below))
                .flex()
                .child(div().id(id).child(super::settings::cut_tag(
                    text,
                    theme::mix(theme::text(), theme::panel(), 26.0),
                    crate::style::fs_ui() + px(3.),
                    1.7,
                    // ダイアログの題の太さは --weight-title（style.css 890 行）
                    crate::style::weight_title(),
                )))
        }
        _ if crate::ledger::on() => crate::ledger::dialog_title(text, 16., 20.).mb(px(below)),
        _ => div()
            .mb(px(below))
            .text_size(crate::style::fs_ui() + px(3.))
            .font_weight(FontWeight::SEMIBOLD)
            .child(text.to_owned()),
    }
}

/// 箱の地・影・枠と余白。窓枠は透明な 9px の枠と 16px の余白（`top` は上の余白。タグの名前の変更は題の下が広いので 24px。
/// shapes.css 334 行）で、線の箱を縁から 8px 内に引く。ブロックは枠の線を引かない
pub(super) fn card(d: Div, top: f32) -> Div {
    let d = d
        .relative()
        .flex()
        .flex_col()
        .bg(theme::panel())
        .text_color(theme::text())
        .text_size(crate::style::fs_ui())
        .float_shadow();
    match crate::shape::current().head {
        crate::shape::Head::Line => d
            .rounded(px(crate::shape::FRAME_BOX_RADIUS))
            .pt(px(9. + top))
            .px(px(9. + 16.))
            .pb(px(9. + 16.))
            .child(
                div()
                    .absolute()
                    .top(px(8.))
                    .left(px(8.))
                    .right(px(8.))
                    .bottom(px(8.))
                    .border_1()
                    .border_color(crate::shape::fr_rest())
                    .rounded(px(crate::shape::FRAME_BOX_RADIUS)),
            ),
        head => d
            .rounded(crate::shape::radius_lg())
            .py(px(16.))
            .px(px(20.))
            .border_1()
            .border_color(if head == crate::shape::Head::Cut {
                gpui::transparent_black().into()
            } else {
                theme::border()
            }),
    }
}

/// ボタンのフォーカスの印: ボタンの 1px 外に、強調色の 2px の線（style.css 1173 行の button:focus-visible の outline）。
/// GPUI はぼかし 0 の影を描かないので、ボタンの外へはみ出す線の枠を重ねる（並びの大きさは変えない）。
/// 付けるボタンは relative にして、これを子に足す
pub(super) fn focus_ring() -> Div {
    const OUT: f32 = 3.;
    div()
        .absolute()
        .top(px(-OUT))
        .left(px(-OUT))
        .right(px(-OUT))
        .bottom(px(-OUT))
        .border_2()
        .border_color(theme::accent())
        // 角丸のボタンは線も同じだけ丸め、角のボタン（ブロック・帳面）は角のまま
        .rounded(if crate::shape::radius() > px(0.) {
            crate::shape::radius() + px(OUT)
        } else {
            px(0.)
        })
}

/// Tab（`forward`）・Shift+Tab で、フォーカスを隣の押せるボタンへ動かす。端では反対側へ回り、押せないボタン
/// （`enabled` が false。Electron 版の disabled）は飛ばす。押せるボタンが 1 つも無ければ、そのまま
pub(super) fn step_focus(focused: usize, enabled: &[bool], forward: bool) -> usize {
    let n = enabled.len();
    (1..=n)
        .map(|k| {
            if forward {
                (focused + k) % n
            } else {
                (focused + n * k - k) % n
            }
        })
        .find(|&i| enabled[i])
        .unwrap_or(focused)
}

#[cfg(test)]
mod tests {
    use super::step_focus;

    #[test]
    fn tab_skips_disabled_buttons_and_wraps() {
        // 閉じる・この版に戻す: Tab で戻すへ、もう一度で閉じるへ回る
        assert_eq!(step_focus(0, &[true, true], true), 1);
        assert_eq!(step_focus(1, &[true, true], true), 0);
        assert_eq!(step_focus(0, &[true, true], false), 1);
        // この版に戻すが押せない（版が無い・閲覧専用）: 閉じるのまま
        assert_eq!(step_focus(0, &[true, false], true), 0);
        assert_eq!(step_focus(0, &[true, false], false), 0);
        assert_eq!(step_focus(1, &[true, false, true], false), 0);
        assert_eq!(step_focus(0, &[false, false], true), 0);
    }
}
