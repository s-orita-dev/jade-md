//! テンプレートから新しいメモを作る（Electron 版の templates.js の newFromTemplate・templateMenu）。
//! フォルダ・メモの右クリック →「テンプレートから新規メモ…」で、テンプレートフォルダのメモを選ぶ。
//! テンプレートフォルダは、設定の「メモとタブ」の「テンプレートフォルダ」（templateFolder。pref_items.rs）で選ぶ。
//! 選んでいないときは、一覧の代わりに、設定で選ぶ案内を出す（Electron 版は、この項目を押すと設定のメモの頁を開く。templates.js 48 行）

use super::*;
use crate::i18n::{tf, tr};
use crate::templates::{self, Vars};

impl JadeApp {
    /// テンプレートのメモ（名前の読み順）。フォルダを設定していなければ空
    pub(super) fn template_memos(&self) -> Vec<usize> {
        let (Some(dir), Some(vault)) = (crate::prefs::template_folder(), &self.vault) else {
            return Vec::new();
        };
        let mut list: Vec<usize> = (0..vault.len())
            .filter(|&i| templates::is_template(&vault.memos()[i].folder, &dir))
            .collect();
        list.sort_by(|&a, &b| tree::name_cmp(&vault.memos()[a].title, &vault.memos()[b].title));
        list
    }

    /// テンプレート（メモの番号 `t`）から、`folder` に新しいメモを作る。保存するまでは、ふつうの新規メモと同じ
    pub(super) fn new_from_template(
        &mut self,
        t: usize,
        folder: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(tm) = self.vault.as_ref().and_then(|v| v.memos().get(t)).cloned() else {
            return;
        };
        let now = crate::clock::now();
        let mut vars = Vars {
            date: now.map(|n| n.date()).unwrap_or_default(),
            time: now.map(|n| n.hm()).unwrap_or_default(),
            title: String::new(),
        };
        // frontmatter の title（例: 議事録 %date%）があれば、その名前で作る。無ければ、Ctrl+N と同じ設定の初期タイトル。
        // それも空欄の設定なら、保存のときに本文の 1 行目から決める
        let auto = now.and_then(|t| t.memo_title(&crate::prefs::new_memo_title_kind()));
        let title = templates::new_title(
            templates::title_pattern(tm.meta.get("title")).as_deref(),
            &vars,
            auto,
        );
        vars.title = title.clone().unwrap_or_default();
        let body = templates::fill(&tm.body, &vars);
        let raw = templates::meta_for(tm.meta.raw.as_deref(), &vars);
        let Some(editor) = self.create_new_editor(folder, cx) else {
            cx.notify();
            return;
        };
        editor.update(cx, |e, cx| e.start_from_template(&body, raw, title, cx));
        window.focus(&editor.focus_handle(cx));
        self.tabs.open(editor.clone(), false);
        self.doc = Some(OpenDoc {
            memo: None,
            editor,
            backlinks: Vec::new(),
            links: Vec::new(),
        });
        self.notify(tf!(
            "テンプレート「{title}」から新しいメモを作りました（保存すると確定します）",
            title = tm.title
        ));
        cx.notify();
    }

    /// 「テンプレートから新規メモ…」の一覧
    pub(super) fn render_template_menu(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let (pos, folder) = self.template_menu.clone()?;
        let mut list = div()
            .id("template-menu")
            .min_w(px(220.))
            .max_h(px(420.))
            .overflow_y_scroll()
            .occlude()
            .p_1()
            .rounded_md()
            .border_1()
            .border_color(theme::border())
            .bg(theme::bg())
            .shadow_md()
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.template_menu = None;
                cx.notify();
            }))
            .child(
                div()
                    .px_3()
                    .pt_1()
                    .text_xs()
                    .text_color(theme::muted())
                    .child(tf!(
                        "テンプレートから新規メモ（{folder} に作る）",
                        folder = folder
                    )),
            );
        let memos = self.template_memos();
        let empty_note = match (crate::prefs::template_folder(), memos.is_empty()) {
            (None, _) => Some(tr(
                "テンプレートフォルダが設定されていません（設定 → メモとタブ で選んでください）",
            )),
            (Some(_), true) => Some(tr(
                "テンプレートがありません。テンプレートフォルダにメモを置いてください",
            )),
            _ => None,
        };
        if let Some(n) = empty_note {
            list = list.child(div().px_3().py_1().text_color(theme::muted()).child(n));
        }
        let vault = self.vault.clone();
        for (i, t) in memos.into_iter().enumerate() {
            let title = vault
                .as_ref()
                .map(|v| v.memos()[t].title.clone())
                .unwrap_or_default();
            let folder = folder.clone();
            list = list.child(
                div()
                    .id(("template", i))
                    .px_3()
                    .py_1()
                    .rounded_sm()
                    .cursor_pointer()
                    .hover(|s| s.bg(theme::hover_bg()))
                    .child(title)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.template_menu = None;
                        this.new_from_template(t, folder.clone(), window, cx);
                    })),
            );
        }
        Some(
            deferred(anchored().position(pos).child(
                // 乗せている間だけ細いスクロールバー（scrollbar.rs）
                crate::scrollbar::scroll_y("template-menu-sb", list, crate::scrollbar::Base::Main),
            ))
            .into_any_element(),
        )
    }
}
