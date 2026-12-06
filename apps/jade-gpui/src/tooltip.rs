//! マウスを乗せたときの説明（Electron 版の title 属性の吹き出し）。
//! 使い方: id を付けた要素に `.tooltip(tooltip::tip("設定"))`。出るまでの待ちと位置は GPUI に任せる。
//! 見た目は Windows の吹き出しに近い、線 1 本の箱に小さい文字だけ（影・飾りは付けない）

use gpui::{
    AnyView, App, AppContext, Context, InteractiveElement, IntoElement, ParentElement, Render,
    SharedString, Styled, Window, div, px,
};

use crate::{style, theme};

struct Tip(SharedString);

impl Render for Tip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            // E2E テストが、出ている吹き出しとその文字を描いた要素の id で読む（tools/e2e の app.tooltip）
            .id(SharedString::from(format!("tooltip:{}", self.0)))
            // 吹き出しは、マウスの位置の少し下・右に出る（GPUI がマウスの位置に置く）
            .ml(px(10.))
            .mt(px(18.))
            .max_w(px(420.))
            .px(px(6.))
            .py(px(2.))
            // 吹き出しは親の文字の設定を受け継がないので、ここで決める
            .font_family(theme::UI_FONT)
            .bg(theme::panel())
            .border_1()
            .border_color(theme::border())
            .text_color(theme::text())
            .text_size(style::fs_xs())
            .child(self.0.clone())
    }
}

/// `.tooltip(..)` に渡す説明を作る
pub fn tip(text: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let text = text.into();
    move |_, cx| cx.new(|_| Tip(text.clone())).into()
}
