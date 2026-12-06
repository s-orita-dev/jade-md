//! 右クリックのメニュー（Electron 版の renderer/ctxmenu.js、見た目は style.css 865〜885 行）。
//! メニューは項目の木（`Entry`）で組み、描くのは `render_ctx_menu` 1 か所にする。
//! 下の段（「ステータス」「このメモを出力」など）は、マウスを乗せた項目の右に出す。

use super::*;
use crate::icons::{Icon, icon};
use gpui::{Div, Stateful};

/// メニューの 1 行
pub(super) enum Entry<A> {
    Item {
        label: String,
        icon: Icon,
        danger: bool,
        act: A,
    },
    /// 区切りの線
    Sep,
    /// 下の段を持つ項目（下の段は 1 段だけ）
    Sub {
        label: String,
        icon: Icon,
        items: Vec<Entry<A>>,
    },
}

impl<A> Entry<A> {
    pub(super) fn item(label: impl Into<String>, icon: Icon, act: A) -> Self {
        Entry::Item {
            label: label.into(),
            icon,
            danger: false,
            act,
        }
    }

    pub(super) fn danger(label: impl Into<String>, icon: Icon, act: A) -> Self {
        Entry::Item {
            label: label.into(),
            icon,
            danger: true,
            act,
        }
    }

    pub(super) fn sub(label: impl Into<String>, icon: Icon, items: Vec<Entry<A>>) -> Self {
        Entry::Sub {
            label: label.into(),
            icon,
            items,
        }
    }
}

// 形ごとの寸法（下の段を、乗せた項目の高さに合わせて出すのにも使う）。
// ふだんは style.css 867〜884 行。ブロックは shapes.css 642〜648 行（箱の余白 0・行の余白 6px 12px・区切りは面の色の 2px の帯）

/// 項目の行の高さ（文字の行の高さ 1.6 倍と、上下の余白。ふだんは 5px ずつ、ブロックは 6px ずつ）
fn item_h() -> f32 {
    f32::from(style::fs_sm()) * 1.6 + if shape::is_block() { 12. } else { 10. }
}

/// 区切りの高さ（上下の余白 4px ずつを含む）
fn sep_h() -> f32 {
    if shape::is_block() { 10. } else { 9. }
}

/// 箱の中の余白
fn pad() -> f32 {
    if shape::is_block() { 0. } else { 4. }
}

impl JadeApp {
    /// 出ている右クリックのメニューを、すべて閉じる。閉じたものがあれば true
    pub(super) fn close_menus(&mut self) -> bool {
        // 全部を閉じるため、短絡しない | でつなぐ
        let open = self.tab_menu.take().is_some()
            | self.memo_menu.take().is_some()
            | self.file_menu.take().is_some()
            | self.pane_menu.take().is_some()
            | self.folder_menu.take().is_some()
            | self.move_menu.take().is_some()
            | self.template_menu.take().is_some()
            | self.tag_menu.take().is_some()
            | self.status_menu.take().is_some();
        self.ctx_sub = None;
        open
    }

    /// Esc でメニューを閉じる（ctxmenu.js の keydown）。アプリの外側で先に受け、閉じたときだけ、
    /// 本文の検索の帯・ダイアログなどの Esc へ渡さない（メニューが無ければ、そのまま渡す）
    pub(super) fn capture_menu_escape(
        &mut self,
        ev: &gpui::KeyDownEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if ev.keystroke.key == "escape" && (self.close_menus() || self.close_modal_on_escape()) {
            cx.stop_propagation();
            cx.notify();
        }
    }

    /// メニューを `pos` に出す。項目を押したら `run` を呼んでから `close` で閉じる（`run` は、閉じる前の状態から対象を読める）。外を押しても閉じる
    pub(super) fn render_ctx_menu<A: Clone + 'static>(
        &self,
        pos: Point<Pixels>,
        entries: Vec<Entry<A>>,
        run: fn(&mut JadeApp, A, &mut Window, &mut Context<JadeApp>),
        close: fn(&mut JadeApp),
        cx: &Context<Self>,
    ) -> AnyElement {
        let mut rows = Vec::new();
        let mut sub_panel = None;
        let mut y = 0.;
        for (i, e) in entries.into_iter().enumerate() {
            match e {
                Entry::Sep => {
                    rows.push(sep().into_any_element());
                    y += sep_h();
                }
                Entry::Item {
                    label,
                    icon: ic,
                    danger,
                    act,
                } => {
                    rows.push(
                        row(("ctx-item", i), &label, ic, danger, false)
                            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                                if *hovered && this.ctx_sub.take().is_some() {
                                    cx.notify();
                                }
                            }))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                run(this, act.clone(), window, cx);
                                close(this);
                                this.ctx_sub = None;
                                cx.notify();
                            }))
                            .into_any_element(),
                    );
                    y += item_h();
                }
                Entry::Sub {
                    label,
                    icon: ic,
                    items,
                } => {
                    if self.ctx_sub == Some(i) {
                        sub_panel = Some((y, items));
                    }
                    rows.push(
                        row(("ctx-item", i), &label, ic, false, true)
                            .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                                if *hovered && this.ctx_sub != Some(i) {
                                    this.ctx_sub = Some(i);
                                    cx.notify();
                                }
                            }))
                            .into_any_element(),
                    );
                    y += item_h();
                }
            }
        }
        let sub_of = self.ctx_sub;
        let sub = sub_panel.map(|(top, items)| {
            let rows = items.into_iter().enumerate().map(|(j, e)| match e {
                Entry::Item {
                    label,
                    icon: ic,
                    danger,
                    act,
                } => row(("ctx-sub-item", j), &label, ic, danger, false)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        run(this, act.clone(), window, cx);
                        close(this);
                        this.ctx_sub = None;
                        cx.notify();
                    }))
                    .into_any_element(),
                // 下の段の中の下の段は作らない
                Entry::Sep | Entry::Sub { .. } => sep().into_any_element(),
            });
            // Electron 版は下の段を、乗せた項目の 4px 上から出す（.ctx-sub の top: -4px）。ふだんは中の余白 4px と合わせて、
            // 1 行目が項目の高さにそろう。ブロックは余白が 0 なので、4px 上にずれる（1 行目なら箱の上端にそろえる）
            panel()
                .id("ctx-sub")
                .mt(px((top + pad() - 4.).max(0.)))
                .min_w(px(180.))
                .max_h(px(360.))
                .overflow_y_scroll()
                .children(rows)
        });
        let menu = div()
            // E2E が枠を読む（Electron 版の #ctxmenu）
            .id("ctxmenu")
            .flex()
            .items_start()
            .occlude()
            .on_mouse_down_out(cx.listener(move |this, _, _, cx| {
                close(this);
                this.ctx_sub = None;
                cx.notify();
            }))
            .child(panel().min_w(px(200.)).children(rows))
            // 乗せている間だけ細いスクロールバー（scrollbar.rs）
            // 設定「動き」: 下の段は左から少し寄って出る（motion.css 47 行の .ctx-sub）。開く項目が替われば出し直す
            .children(sub.map(|s| {
                crate::motion::appear(
                    crate::scrollbar::scroll_y("ctx-sub-sb", s, crate::scrollbar::Base::Main),
                    ("ctx-sub-appear", sub_of.unwrap_or(0)),
                    crate::motion::Appear::Side,
                )
            }));
        // 設定「動き」: 上から少し下りてくる（motion.css の mo-drop）
        deferred(anchored().position(pos).child(crate::motion::appear(
            menu,
            "ctx-menu",
            crate::motion::Appear::Drop,
        )))
        .into_any_element()
    }
}

/// 浮く箱（#ctxmenu・.ctx-sub）。窓枠は線を操作していない枠の色に、ブロックは線を引かない（shapes.css 303・642 行）
fn panel() -> Div {
    let line = if shape::is_block() {
        gpui::transparent_black().into()
    } else if shape::is_frame() {
        shape::fr_rest()
    } else {
        theme::border()
    };
    div()
        .flex()
        .flex_col()
        .p(px(pad()))
        .bg(theme::panel())
        .border_1()
        .border_color(line)
        .rounded(shape::radius_lg())
        .shadow(theme::shadow())
        .text_size(style::fs_sm())
}

/// 区切り（.ctx-sep）。ブロックは面の色の 2px の帯を端まで、帳面は薄い破線（themes.css 353 行）
fn sep() -> Div {
    let line = div().w_full();
    let line = if shape::is_block() {
        line.h(px(2.)).bg(shape::blk())
    } else if theme::current().key == "ledger" {
        line.h(px(0.))
            .border_t_1()
            .border_dashed()
            .border_color(theme::line_soft())
    } else {
        line.h(px(1.)).bg(theme::border())
    };
    div()
        .h(px(sep_h()))
        .flex()
        .items_center()
        .when(!shape::is_block(), |d| d.px(px(6.)))
        .child(line)
}

/// 項目の行（.ctx-item）。`has_sub` なら右端に矢印
fn row(
    id: impl Into<gpui::ElementId>,
    label: &str,
    ic: Icon,
    danger: bool,
    has_sub: bool,
) -> Stateful<Div> {
    let color = if danger {
        theme::error()
    } else {
        theme::muted()
    };
    let block = shape::is_block();
    div()
        .id(id)
        .h(px(item_h()))
        .flex()
        .items_center()
        .gap(px(8.))
        .px(px(if block { 12. } else { 10. }))
        .rounded(shape::radius())
        .cursor_pointer()
        .whitespace_nowrap()
        // 乗せたときの地の色は 0.09 秒かけて移す（設定「動き」。motion.css の --mo-colors）
        .map(|d| {
            let c = if block {
                shape::blk()
            } else {
                theme::hover_bg()
            };
            crate::motion::hover_bg(d, format!("ctx:{label}"), c)
        })
        .when(danger, |d| d.text_color(theme::error()))
        .child(icon(ic, 16.).flex_none().text_color(color))
        .child(div().flex_1().child(label.to_owned()))
        // E2E テストのときだけ、項目の枠を覚える（tools/e2e がクリックする）
        .when_some(super::e2e::target(|| format!("menu:{label}")), |d, t| {
            d.relative().child(t)
        })
        .when(has_sub, |d| {
            d.child(
                icon(Icon::ChevronRight, 14.)
                    .flex_none()
                    .text_color(theme::muted()),
            )
        })
}

/// テスト用: ラベルの木を、Electron 版から取り出した JSON（tools/menus/electron-menus.json）と同じ形にする
#[cfg(test)]
pub(super) fn labels<A>(entries: &[Entry<A>]) -> serde_json::Value {
    use serde_json::{Value, json};
    Value::Array(
        entries
            .iter()
            .map(|e| match e {
                Entry::Item { label, .. } => json!(label),
                Entry::Sep => json!("-"),
                Entry::Sub { label, items, .. } => json!({ "label": label, "sub": labels(items) }),
            })
            .collect(),
    )
}
