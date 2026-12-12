//! タイトルの下の札の並び（Electron 版の tagfield.js）。
//! - 先頭にステータスの札（クリックで次のステータスへ）
//! - frontmatter の tags を札で出し、× で外す・「+ タグ」で付ける。変えたらすぐファイルへ書く
//!   （本文の未保存の変更には触れない。frontmatter のほかの項目と書いた形は崩さず、tags の行だけを書き換える）
//! - 本文の #タグ は本文で書く・消すので、ここには出さない
//! - 閲覧専用のタブ・UTF-8 として読めないメモ・共有モード中は、タグは出さない（ステータスの札は見せる。Electron 版と同じ）
//! - タグの札の右クリックで「#タグ で絞り込む」「タグの名前を変える…」（Electron 版の tagMenuItems）

use super::*;
use crate::i18n::{tf, tr};

/// 「+ タグ」の入力欄
pub(super) struct TagAdd {
    input: Entity<TextInput>,
    /// タグを付けるメモ（読み直しで番号が変わっても追えるよう、仮想パスで持つ）
    file: String,
    /// 使えない名前を入れた（説明を出す）
    bad: bool,
    _subscriptions: Vec<Subscription>,
}

impl TagAdd {
    /// 入れている文字（E2E の状態の出口 app/e2e/areas/status.rs が読む）
    pub(super) fn e2e_text(&self, cx: &App) -> String {
        self.input.read(cx).text().to_owned()
    }
}

impl JadeApp {
    fn open_tag_add(&mut self, idx: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(file) = self
            .vault
            .as_ref()
            .and_then(|v| v.memos().get(idx))
            .map(|m| m.file.clone())
        else {
            return;
        };
        // 枠は外の箱が描く（style.css 501 行）。案内は Electron 版と同じ「タグ名」（幅 10em に収まるように）
        let input = cx.new(|cx| {
            let mut i = TextInput::new(tr("タグ名"), cx);
            i.set_bare();
            i
        });
        let focus = input.focus_handle(cx);
        let submitted =
            cx.subscribe_in(&input, window, |this, _, event: &InputEvent, window, cx| {
                match event {
                    InputEvent::Submitted => this.finish_tag_add(true, window, cx),
                    // 入れ直したら、使えない名前の説明は消す
                    InputEvent::Changed(_) => {
                        if let Some(t) = &mut this.tag_add {
                            t.bad = false;
                        }
                    }
                }
            });
        // ほかの所を押して入力欄から離れたら、入れた名前で付ける（Electron 版と同じ）
        let blurred = cx.on_blur(&focus, window, |this, window, cx| {
            this.finish_tag_add(true, window, cx)
        });
        window.focus(&focus);
        self.tag_add = Some(TagAdd {
            input,
            file,
            bad: false,
            _subscriptions: vec![submitted, blurred],
        });
        cx.notify();
    }

    pub(super) fn cancel_tag_add(
        &mut self,
        _: &CancelTagAdd,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.finish_tag_add(false, window, cx);
    }

    /// 入力欄を閉じる。`add` なら入れた名前のタグを付ける（使えない名前なら、説明を出して欄を残す）
    fn finish_tag_add(&mut self, add: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(t) = &self.tag_add else {
            return;
        };
        let name = t.input.read(cx).text().trim();
        let name = name.strip_prefix('#').unwrap_or(name).to_owned();
        let idx = self.vault.as_ref().and_then(|v| v.find(&t.file));
        if add && !name.is_empty() {
            if !jade_core::tags::is_tag_name(&name) {
                if let Some(t) = &mut self.tag_add {
                    t.bad = true;
                }
                cx.notify();
                return;
            }
            if let Some(idx) = idx {
                let mut tags = self.meta_tags_of(idx);
                if !tags.iter().any(|x| x.to_lowercase() == name.to_lowercase()) {
                    tags.push(name);
                    self.tag_add = None;
                    self.set_meta_tags(idx, tags, cx);
                }
            }
        }
        self.tag_add = None;
        // 本文の編集に戻る
        if let Some(doc) = &self.doc {
            window.focus(&doc.editor.focus_handle(cx));
        }
        cx.notify();
    }

    /// × を押した: そのタグを外す
    fn remove_meta_tag(&mut self, idx: usize, tag: &str, cx: &mut Context<Self>) {
        let tags: Vec<String> = self
            .meta_tags_of(idx)
            .into_iter()
            .filter(|t| t != tag)
            .collect();
        self.set_meta_tags(idx, tags, cx);
    }

    /// タグの札の右クリックのメニュー（Electron 版 tagrename.js の tagMenuItems）
    pub(super) fn render_tag_menu(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let (pos, tag) = self.tag_menu.clone()?;
        let entries = tag_menu_items(&tag, crate::share::is_sharing())
            .into_iter()
            .map(|(kind, label)| {
                let icon = match kind {
                    TagMenu::Filter => Icon::Search,
                    TagMenu::Rename => Icon::Edit,
                };
                super::ctx_menu::Entry::item(label, icon, kind)
            })
            .collect();
        Some(self.render_ctx_menu(
            pos,
            entries,
            |this, kind, window, cx| {
                let Some((_, tag)) = this.tag_menu.clone() else {
                    return;
                };
                match kind {
                    TagMenu::Filter => this.search_tag(&tag, cx),
                    TagMenu::Rename => this.open_tag_rename(tag, window, cx),
                }
            },
            |this| this.tag_menu = None,
            cx,
        ))
    }

    /// タイトルの下のステータスの札のメニュー（tagfield.js 57 行。4 つと「なし」、今のものに ✓）
    pub(super) fn render_status_menu(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let (pos, file) = self.status_menu.clone()?;
        let vault = self.vault.as_ref()?;
        let cur = vault.status_of(vault.find(&file)?);
        Some(self.render_ctx_menu(
            pos,
            super::menus::status_entries(cur, |s| s),
            |this, s, _, cx| {
                let Some((_, file)) = this.status_menu.clone() else {
                    return;
                };
                if let Some(idx) = this.vault.as_ref().and_then(|v| v.find(&file)) {
                    this.set_status(idx, s, cx);
                }
            },
            |this| this.status_menu = None,
            cx,
        ))
    }

    /// タイトルの下の札の並び（ステータスとタグ）
    pub(super) fn render_tag_field(&self, idx: usize, cx: &mut Context<Self>) -> gpui::Div {
        let Some(vault) = &self.vault else {
            return div();
        };
        let status = vault.status_of(idx);
        let uses_status = self.status_counts.iter().any(|(_, n)| *n > 0);
        let locked = self.meta_locked_reason(idx, cx).is_some();
        let adding = self
            .tag_add
            .as_ref()
            .filter(|t| vault.find(&t.file) == Some(idx));
        let tags = if locked {
            Vec::new()
        } else {
            self.meta_tags_of(idx)
        };
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(6.))
            // ステータスの札。クリックで 4 つと「なし」のメニューを、札の左下に出す（tagfield.js 57 行の openContextMenu）。
            // ステータスを使っていない Vault では「+ ステータス」を出さない（Electron 版と同じ）
            .when(status.is_some() || (uses_status && !locked), |d| {
                let c = match status {
                    Some(s) => chip(ChipKind::Status(s), s.display()),
                    None => chip(ChipKind::Add, tr("+ ステータス")),
                };
                d.child(
                    c.id("status-chip")
                        .when(!locked, |c| {
                            c.cursor_pointer().hover(if status.is_some() {
                                chip_hover
                            } else {
                                add_hover
                            })
                        })
                        .when(!locked, |c| {
                            let file = vault.memos().get(idx).map(|m| m.file.clone());
                            // 札ごとに枠を覚える（分割表示では札が 2 つあり、アプリに 1 つの入れ物だと後から描いた方が残った）
                            let at: std::rc::Rc<std::cell::Cell<gpui::Bounds<Pixels>>> = Default::default();
                            let at_click = at.clone();
                            c.child(
                                canvas(move |b, _, _| at.set(b), |_, _, _, _| {})
                                    .absolute()
                                    .size_full(),
                            )
                            .relative()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let Some(file) = file.clone() else {
                                    return;
                                };
                                // 札の左下の 2px 下（tagfield.js 57 行の r.left, r.bottom + 2）
                                let b = at_click.get();
                                this.close_menus();
                                this.status_menu =
                                    Some((gpui::point(b.left(), b.bottom() + px(2.)), file));
                                cx.notify();
                            }))
                        }),
                )
            })
            // frontmatter のタグ。札のクリックでそのタグで絞り込み、× で外す
            .children(tags.into_iter().map(|t| {
                let (q, r) = (t.clone(), t.clone());
                chip(ChipKind::Tag, format!("#{t}"))
                    .id(("tag", stable_id(&t)))
                    .flex()
                    .items_center()
                    .gap_1()
                    .cursor_pointer()
                    .on_mouse_down(MouseButton::Right, {
                        let tag = t.clone();
                        cx.listener(move |this, e: &gpui::MouseDownEvent, _, cx| {
                            this.tag_menu = Some((e.position, tag.clone()));
                            cx.notify();
                        })
                    })
                    .on_click(cx.listener(move |this, _, _, cx| this.search_tag(&q, cx)))
                    // 外すボタン（.e-tag-x。札の文字の色で薄く、乗せると濃く）。札の右の余白は詰める
                    .pr(px(3.))
                    .child(
                        div()
                            .id(("tag-x", stable_id(&t)))
                            .p(px(1.))
                            .rounded(crate::shape::radius_chip())
                            .opacity(0.6)
                            .hover(|s| s.opacity(1.).bg(theme::tint(theme::accent(), 22.)))
                            .child(icon(Icon::X, 12.))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.remove_meta_tag(idx, &r, cx);
                            })),
                    )
            }))
            .when(!locked, |d| match adding {
                // 幅 10em・余白 1px 8px・小さい字の 1 つの枠（style.css 501 行の .e-tag-input）。
                // 入れている間はフォーカスの印、使えない名前なら枠を赤に（502 行の .bad）
                Some(t) => d.child(
                    crate::shape::input_frame(
                        div()
                            .key_context("TagAdd")
                            .w(crate::style::fs_xs() * 10.)
                            .px(px(8.))
                            .py(px(1.))
                            .text_size(crate::style::fs_xs())
                            .rounded(crate::shape::radius_chip())
                            // 入力欄の地（style.css 27 行の input の background）
                            .bg(theme::input_bg())
                            .border_1(),
                        true,
                        theme::border(),
                    )
                    .when(t.bad, |d| d.border_color(theme::error()))
                    .child(t.input.clone()),
                ),
                None => d.child(
                    chip(ChipKind::Add, tr("+ タグ"))
                        .id("tag-add")
                        .cursor_pointer()
                        .hover(add_hover)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.open_tag_add(idx, window, cx)
                        })),
                ),
            })
            .when(adding.is_some_and(|t| t.bad), |d| {
                d.child(div().w_full().text_xs().text_color(theme::error()).child(
                    tr("空白・記号（, . # | など）は使えません。数字だけ・色コードの形（fff など）もタグになりません"),
                ))
            })
    }
}

/// ステータスの札に乗せたとき: 文字を濃く、枠を強調色にする（style.css 506 行の button.e-stchip:hover）。
/// ブロックは枠の線を消したまま（shapes.css 708 行が 506 行に勝つ）
fn chip_hover(s: gpui::StyleRefinement) -> gpui::StyleRefinement {
    let s = s.text_color(theme::text());
    if crate::shape::is_block() {
        s
    } else {
        s.border_color(theme::accent())
    }
}

/// 「+ タグ」「+ ステータス」に乗せたとき: ふだんはステータスの札と同じ（style.css 500 行の .e-tag-add:hover）。
/// ブロックは、塗らない札を面の札（--blk）にする（shapes.css 713・714 行）
fn add_hover(s: gpui::StyleRefinement) -> gpui::StyleRefinement {
    if crate::shape::is_block() {
        s.bg(crate::shape::blk()).text_color(theme::text())
    } else {
        chip_hover(s)
    }
}

/// タグの札の右クリックの項目
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TagMenu {
    Filter,
    Rename,
}

/// タグの札の右クリックの項目と文言（Electron 版 tagrename.js の tagMenuItems）。
/// 共有モード中は「名前を変える」を出さない（確認の画面に共有範囲の外のメモ名が並び、範囲の外のメモも書き換えるため）
fn tag_menu_items(tag: &str, sharing: bool) -> Vec<(TagMenu, String)> {
    let mut items = vec![(TagMenu::Filter, tf!("#{tag} で絞り込む", tag = tag))];
    if !sharing {
        items.push((TagMenu::Rename, tr("タグの名前を変える…").to_owned()));
    }
    items
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn タグの札の右クリックは絞り込みと名前の変更() {
        assert_eq!(
            tag_menu_items("案件/A", false),
            [
                (TagMenu::Filter, "#案件/A で絞り込む".to_owned()),
                (TagMenu::Rename, "タグの名前を変える…".to_owned()),
            ]
        );
        // 共有モード中は、名前の変更を出さない
        assert_eq!(
            tag_menu_items("案件/A", true),
            [(TagMenu::Filter, "#案件/A で絞り込む".to_owned())]
        );
    }
}
