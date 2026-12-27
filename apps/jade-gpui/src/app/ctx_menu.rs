//! 右クリックのメニュー（Electron 版の renderer/ctxmenu.js、見た目は style.css 865〜885 行）。
//! メニューは項目の木（`Entry`）で組み、描くのは `render_ctx_menu` 1 か所にする。
//! 下の段（「ステータス」「このメモを出力」など）は、マウスを乗せた項目の高さに、本体の右（窓に入らなければ左）に出す。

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

// 寸法（下の段を、乗せた項目の高さに合わせて出すのにも使う）。style.css 867〜884 行

/// 項目の行の高さ（文字の行の高さ 1.6 倍と、上下の余白 5px ずつ）
fn item_h() -> f32 {
    f32::from(style::fs_sm()) * 1.6 + 10.
}

/// 区切りの高さ（上下の余白 4px ずつを含む）
fn sep_h() -> f32 {
    9.
}

/// 箱の中の余白
fn pad() -> f32 {
    4.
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
            | self.status_menu.take().is_some()
            | self.blank_menu.take().is_some();
        self.ctx_sub = None;
        open
    }

    /// 指すメモ・ファイルが一覧に無いので描いていない右クリックのメニューを閉じる（render_memo_menu などは、無ければ描かない）。
    ///   古い読み直しの結果の間は、メニューを閉じずに描かないだけにする（loading.rs の on_loaded）。描いていないメニューは、外を
    ///   受ける幕も描かないので、外を押しても閉じない。残すと、一覧の何も無い所の右クリックを止め（folder_ops.rs の open_blank_menu）、
    ///   Esc を使い（capture_menu_escape）、ほかを押した後でも、続く読み直しでメモが戻ると出直す。押したとき・Esc のときに閉じる
    pub(super) fn close_hidden_menus(&mut self) {
        let vault = self.vault.clone();
        let gone = |m: &MemoRef| vault.as_deref().is_none_or(|v| m.resolve(v).is_none());
        if self.memo_menu.as_ref().is_some_and(|(_, m)| gone(m)) {
            self.memo_menu = None;
        }
        if self.move_menu.as_ref().is_some_and(|(_, m)| gone(m)) {
            self.move_menu = None;
        }
        if let Some((_, f)) = &self.file_menu
            && !self.files.iter().any(|x| &x.file == f)
        {
            self.file_menu = None;
        }
    }

    /// Esc でメニューを閉じる（ctxmenu.js の keydown）。アプリの外側で先に受け、閉じたときだけ、
    /// 本文の検索の帯・ダイアログなどの Esc へ渡さない（メニューが無ければ、そのまま渡す）。
    /// 描いていないメニューは閉じるだけで、Esc は渡す（閉じても見えている物が変わらないのに、確認の画面の Esc が効かなかった）
    pub(super) fn capture_menu_escape(
        &mut self,
        ev: &gpui::KeyDownEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if ev.keystroke.key != "escape" {
            return;
        }
        self.close_hidden_menus();
        if self.close_menus() || self.close_modal_on_escape() {
            cx.stop_propagation();
            cx.notify();
        }
    }

    /// 画面に出ている本文（左右の段）の側のメニューを、すべて閉じる。閉じたものがあれば true
    pub(super) fn close_editor_menus(&mut self, cx: &mut Context<Self>) -> bool {
        let docs = self
            .doc
            .iter()
            .chain(self.other.as_ref().and_then(|p| p.doc.as_ref()));
        let editors: Vec<_> = docs.map(|d| d.editor.clone()).collect();
        let mut closed = false;
        for e in editors {
            closed |= e.update(cx, |e, cx| e.close_menus(cx));
        }
        closed
    }

    /// Esc で、本文の側のメニューだけを閉じる（ctxmenu.js 40 行）。閉じたときは、選択を畳む・表の外へ出るなどの Esc の働きへ渡さない。
    /// GPUI はキーの割り当ての操作を capture_key_down より先に配り、本文は Esc に操作（CloseCompletion）を割り当てているので、
    /// capture_key_down では、選択があるときなどに届かない。割り当ての前に呼ばれる横取りで受ける
    pub(super) fn close_editor_menus_on_escape(cx: &mut Context<Self>) {
        let this = cx.entity().downgrade();
        cx.intercept_keystrokes(move |event, _window, cx| {
            this.update(cx, |this, _| this.user_acted = true).ok();
            if event.keystroke.key == "escape"
                && this
                    .update(cx, |this, cx| this.close_editor_menus(cx))
                    .unwrap_or(false)
            {
                cx.stop_propagation();
            }
        })
        .detach();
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
        let has_sub = entries.iter().any(|e| matches!(e, Entry::Sub { .. }));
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
        // 下の段の無いメニュー（帯の「⋯」のタブの一覧など）は、窓の最小の高さに入る高さで止め、中をスクロールする
        //   （下の段の位置は本体の上からの高さで決めるので、下の段のあるメニューはスクロールさせない）
        let tall = !has_sub && y + pad() * 2. > MENU_MAX_H;
        let sub_of = self.ctx_sub;
        let body_w = self.ctx_body.get().size.width;
        let sub_box = self.ctx_sub_box.clone();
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
            let panel = panel()
                .id("ctx-sub")
                .min_w(px(180.))
                .max_h(px(360.))
                .overflow_y_scroll()
                .children(rows);
            // 本体の左上から、項目の高さに置く（本体の広さは変えない）。本体の幅だけ右へ置き、右に入らなければ、
            // anchored が本体の左にぴったり付け替える。窓の縦に入らなければ、上下を替えるか窓に寄せる
            let dock = div()
                .relative()
                .occlude()
                .child(super::color_box::bounds_of(sub_box))
                // 乗せている間だけ細いスクロールバー（scrollbar.rs）
                // 設定「動き」: 下の段は左から少し寄って出る（motion.css 47 行の .ctx-sub）。開く項目が替われば出し直す
                .child(crate::motion::appear(
                    crate::scrollbar::scroll_y("ctx-sub-sb", panel, crate::scrollbar::Base::Main),
                    ("ctx-sub-appear", sub_of.unwrap_or(0)),
                    crate::motion::Appear::Side,
                ));
            div()
                .absolute()
                .left_0()
                .top(px((top + pad() - 4.).max(0.)))
                .child(anchored().offset(gpui::point(body_w, px(0.))).child(dock))
        });
        let sub_box = self.ctx_sub_box.clone();
        let menu = div()
            // E2E が枠を読む（Electron 版の #ctxmenu。本体だけ。下の段は含めない）
            .id("ctxmenu")
            .relative()
            .flex()
            .items_start()
            .occlude()
            // 下の段は本体の枠の外に出るので、そこを押したのは外ではない
            .on_mouse_down_out(cx.listener(move |this, ev: &gpui::MouseDownEvent, _, cx| {
                if this.ctx_sub.is_some() && sub_box.get().contains(&ev.position) {
                    return;
                }
                close(this);
                this.ctx_sub = None;
                cx.notify();
            }))
            .child(super::color_box::bounds_of(self.ctx_body.clone()))
            .map(|d| {
                if tall {
                    // 行を縮めずにスクロールさせる（箱は flex の縦並びなので、行を 1 つずつ縮まない箱に入れる。
                    //   行ごとの箱にするのは、開くときに選んでいる行まで送るため（ScrollHandle は直の子の位置で送る））
                    let body = panel()
                        .min_w(px(200.))
                        .children(rows.into_iter().map(|r| div().flex_none().child(r)))
                        .id("ctx-body")
                        .max_h(px(MENU_MAX_H))
                        .overflow_y_scroll()
                        .track_scroll(&self.ctx_scroll);
                    d.child(crate::scrollbar::scroll_handle(
                        "ctx-body-sb",
                        body,
                        self.ctx_scroll.clone(),
                        crate::scrollbar::Base::Main,
                    ))
                } else {
                    d.child(panel().min_w(px(200.)).children(rows))
                }
            })
            .children(sub);
        // 設定「動き」: 上から少し下りてくる（motion.css の mo-drop）
        deferred(anchored().position(pos).child(crate::motion::appear(
            menu,
            "ctx-menu",
            crate::motion::Appear::Drop,
        )))
        .into_any_element()
    }
}

/// 印（Icon::Check）の付いた行の位置（「⋯」のタブの一覧の、選んでいるタブ）
pub(super) fn checked_row<A>(entries: &[Entry<A>]) -> Option<usize> {
    entries.iter().position(|e| {
        matches!(
            e,
            Entry::Item {
                icon: Icon::Check,
                ..
            }
        )
    })
}

/// 印の付いた行がスクロールするメニューの真ん中に来る送りの量（上へ送る px。印が無い・送らなくても見えるなら 0）。
///   ScrollHandle::scroll_to_item は、開いた最初のコマでは箱の位置がまだ無く効かないので、行の高さから決める
pub(super) fn checked_scroll<A>(entries: &[Entry<A>]) -> f32 {
    let Some(ix) = checked_row(entries) else {
        return 0.;
    };
    let top: f32 = entries[..ix]
        .iter()
        .map(|e| {
            if matches!(e, Entry::Sep) {
                sep_h()
            } else {
                item_h()
            }
        })
        .sum();
    (top + item_h() / 2. - MENU_MAX_H / 2.).max(0.)
}

/// スクロールさせるメニューの高さ（窓の最小の高さ 480px に、上下の余白を残して入る）
const MENU_MAX_H: f32 = 440.;

/// 浮く箱（#ctxmenu・.ctx-sub）
fn panel() -> Div {
    div()
        .flex()
        .flex_col()
        .p(px(pad()))
        .bg(theme::panel())
        .border_1()
        .border_color(theme::border())
        .rounded(shape::radius_lg())
        .shadow(theme::shadow())
        .text_size(style::fs_sm())
}

/// 区切り（.ctx-sep）
fn sep() -> Div {
    div()
        .h(px(sep_h()))
        .flex()
        .items_center()
        .px(px(6.))
        .child(div().w_full().h(px(1.)).bg(theme::border()))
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
    div()
        .id(id)
        .h(px(item_h()))
        .flex()
        .items_center()
        .gap(px(8.))
        .px(px(10.))
        .rounded(shape::radius())
        .cursor_pointer()
        .whitespace_nowrap()
        // 乗せたときの地の色は 0.09 秒かけて移す（設定「動き」。motion.css の --mo-colors）
        .map(|d| crate::motion::hover_bg(d, format!("ctx:{label}"), theme::hover_bg()))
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

#[cfg(test)]
mod close_menus_tests {
    /// `<名前>_menu: Option<` の形の欄の名前を、`mod.rs` の `JadeApp` から全部拾う
    fn menu_fields(src: &str) -> Vec<String> {
        const TAIL: &str = ": Option<";
        src.lines()
            .filter_map(|l| {
                let name = l
                    .trim()
                    .strip_prefix("pub ")
                    .unwrap_or(l.trim())
                    .split(TAIL)
                    .next()?;
                let is_menu = l.contains(TAIL)
                    && name.ends_with("_menu")
                    && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
                is_menu.then(|| name.to_string())
            })
            .collect()
    }

    #[test]
    fn close_menus_は_メニューの欄を全部閉じる() {
        let fields = menu_fields(include_str!("mod.rs"));
        assert!(
            !fields.is_empty(),
            "メニューの欄を 1 つも拾えませんでした（拾い方が壊れています）"
        );
        let src = include_str!("ctx_menu.rs");
        let start = src
            .find("fn close_menus(")
            .expect("close_menus が見つかりません");
        let body = &src[start..];
        let body = &body[..body
            .find("\n    }")
            .expect("close_menus の終わりが見つかりません")];
        let missing: Vec<_> = fields
            .iter()
            .filter(|f| !body.contains(&format!("self.{f}.take()")))
            .collect();
        assert!(
            missing.is_empty(),
            "close_menus が閉じていないメニューの欄: {missing:?}"
        );
    }
}
