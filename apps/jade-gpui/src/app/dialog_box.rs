//! ダイアログの題と箱の形（Electron 版の dialog と dialog > h2:first-child）。タグの名前の変更・履歴が使う。
//! 箱は style.css 888 行（地・枠・角丸・余白）、題は style.css 890 行

use super::*;
use crate::style::JadeStyled;
use gpui::Div;

/// 題。`below` は題の下の余白（style.css 890 行は 8px、タグの名前の変更は 14px。style.css 961 行）
pub(super) fn title(text: &str, below: f32) -> Div {
    div()
        .mb(px(below))
        .text_size(crate::style::fs_ui() + px(3.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(text.to_owned())
}

/// 箱の地・影・枠と余白
pub(super) fn card(d: Div) -> Div {
    d.relative()
        .flex()
        .flex_col()
        .bg(theme::panel())
        .text_color(theme::text())
        .text_size(crate::style::fs_ui())
        .float_shadow()
        .rounded(crate::shape::radius_lg())
        .py(px(16.))
        .px(px(20.))
        .border_1()
        .border_color(theme::border())
}

/// ボタンのフォーカスの印: ボタンの 2px 外に、濃い灰色（theme::focus_border）の 1px の線（style.css 1173 行の button:focus-visible の outline。
/// Electron 版はオレンジの 2px。強調色をほぼ使わない見た目に合わせ、灰色の細い線にする）。
/// GPUI はぼかし 0 の影を描かないので、ボタンの外へはみ出す線の枠を重ねる（並びの大きさは変えない）。
/// 付けるボタンは relative にして、これを子に足す
pub(super) fn focus_ring() -> Div {
    const OUT: f32 = 2.;
    div()
        .absolute()
        .top(px(-OUT))
        .left(px(-OUT))
        .right(px(-OUT))
        .bottom(px(-OUT))
        .border_1()
        // キーで動かしたフォーカスの在りかは、入力欄のフォーカスと同じ線で示す
        .border_color(theme::focus_border())
        .rounded(crate::shape::radius() + px(OUT))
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
