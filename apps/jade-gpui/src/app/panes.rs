//! タブと分割表示

use super::*;
use crate::i18n::{tf, tr};
use crate::shape::{self, TabLook};
use crate::style::JadeStyled;
use crate::tooltip::tip;
use gpui::{Div, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Stateful};

/// もう一方のペインへ移るキーを押したときの動き
#[derive(Debug, PartialEq, Eq)]
enum PaneMove {
    /// 移る
    Move,
    /// 移る先が無い（分割していない・もう端のペイン）。何もしない
    Stay,
    /// 移らずに、この文を知らせる
    Refuse(&'static str),
}

/// もう一方のペインへ移るか（Electron 版 panes.js 107〜115 行の focusPane）。`left` は移る向き
fn pane_move(split: bool, active_left: bool, left: bool, sharing: bool) -> PaneMove {
    if !split || active_left == left {
        return PaneMove::Stay;
    }
    // 共有モード中は、もう一方のペインを隠しているので移らない（共有範囲の外のメモが出ていることがあるため）
    if sharing {
        return PaneMove::Refuse(tr(
            "共有モード中は、ほかのペインに移れません（F5 で共有モードを終了します）",
        ));
    }
    PaneMove::Move
}

/// そのペインのタブに `editor` があるか
fn has_tab(tabs: &crate::tabs::Tabs<Entity<Editor>>, editor: &Entity<Editor>) -> bool {
    tabs.items().iter().any(|t| &t.id == editor)
}

/// 共有モード中に、Vault に無いタブ（画像・保存前のメモ・ヘルプ）の中身を出してよいか。`folder` は、画像の入っているフォルダか、保存前のメモを作るフォルダ
/// （Electron 版の share.js 26〜38 行の scopeOf。ヘルプは範囲に関わらず出す）
fn shows_in_share(file: &str, folder: &str) -> bool {
    help::is_help(file) || crate::share::allows(folder)
}

impl JadeApp {
    /// タブのメモを開く（タブをクリックしたときなど。仮開きを外す）
    pub(super) fn activate_tab(&mut self, editor: Entity<Editor>, cx: &mut Context<Self>) {
        // 編集欄は、どちらか一方のペインのタブにだけ置く。もう一方のペインのタブなら、そのペインへ移ってから開く（ここで今のペインに
        //   足すと、保存前のメモ・画像・ヘルプ（一覧に無いので open_memo がペインを見ない）は、同じ編集欄が両方のペインに入り、
        //   両方にカーソルが出た。2026-12-02 のユーザーの試し「無題 4 が両方にある」。main にもある）
        let has =
            |tabs: &crate::tabs::Tabs<Entity<Editor>>| tabs.items().iter().any(|t| t.id == editor);
        if !has(&self.tabs) && self.other.as_ref().is_some_and(|o| has(&o.tabs)) {
            self.switch_pane(cx);
        }
        self.tabs.pin(&editor);
        let file = editor.read(cx).file.clone();
        // 一覧のメモとして開くのは、そのファイルの名前で覚えている編集欄が、このタブの編集欄のときだけ。外で消されたメモの
        //   未保存のタブ（同じ名前の新しいメモを保存したので「（消されたメモ n）」に付け替えた。open.rs の rekey_saved_editor）は、
        //   ファイルの名前で探すと新しいメモが出てしまうので、このタブの編集欄をそのまま出す
        let own = self.editors.get(&file).is_some_and(|o| o.editor == editor);
        let idx = own
            .then(|| self.vault.as_ref().and_then(|v| v.find(&file)))
            .flatten();
        match idx {
            Some(idx) => self.open_memo(idx, Jump::Keep, cx),
            // 画像・保存前の新しいメモ・ヘルプ。共有モード中は、範囲の外なら出さない（メモは open_memo_as が止める）
            None => {
                let e = editor.read(cx);
                if !shows_in_share(&e.file, &e.folder) {
                    self.refuse_out_of_share(&e.folder);
                    cx.notify();
                    return;
                }
                self.tabs.open(editor.clone(), false);
                self.doc = Some(OpenDoc {
                    memo: None,
                    editor,
                    backlinks: Vec::new(),
                    links: Vec::new(),
                });
            }
        }
        self.focus_doc = true;
        cx.notify();
    }

    /// タブに出す名前（tab_title）。保存前のメモで題が空なら、開いている間は変わらない通し番号で「無題 N」
    pub(super) fn tab_name(&self, editor: &Entity<Editor>, cx: &App) -> String {
        let e = editor.read(cx);
        let typed = e.title_input().read(cx).text().to_owned();
        let untitled = if e.file.is_empty() && typed.trim().is_empty() {
            let (seq, nos) = &mut *self.untitled.borrow_mut();
            *nos.entry(editor.entity_id()).or_insert_with(|| {
                *seq += 1;
                *seq
            })
        } else {
            0
        };
        tab_title(&e.file, &typed, untitled)
    }

    /// タブを閉じる。未保存の変更があれば、先に確かめる
    pub(super) fn close_tab(
        &mut self,
        editor: Entity<Editor>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(answer) = self.ask_close_tab(&editor, window, cx) else {
            return;
        };
        cx.spawn(async move |this, cx| {
            if let Ok(0) = answer.await {
                let _ = this.update(cx, |this, cx| this.discard_tab(&editor, cx));
            }
        })
        .detach();
    }

    /// タブをまとめて閉じる（1 つずつ。未保存のタブは、前の答えを待ってから、それぞれ確かめる）。
    /// 続けて close_tab を呼ぶと、確認の画面は前の確認を取り消しとして答えて入れ替わるので、最後のタブしか聞けない
    /// （Electron 版 nav.js 359〜361 行の closeTabs）
    pub(super) fn close_tabs(
        &mut self,
        tabs: Vec<Entity<Editor>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.spawn_in(window, async move |this, cx| {
            for editor in tabs {
                let asked = this.update_in(cx, |this, window, cx| {
                    // 答えを待つ間に閉じられたタブは飛ばす
                    let open = has_tab(&this.tabs, &editor)
                        || this
                            .other
                            .as_ref()
                            .is_some_and(|p| has_tab(&p.tabs, &editor));
                    open.then(|| this.ask_close_tab(&editor, window, cx))
                        .flatten()
                });
                let Ok(asked) = asked else {
                    return; // 窓が閉じられた
                };
                if let Some(answer) = asked
                    && let Ok(0) = answer.await
                {
                    let _ = this.update(cx, |this, cx| this.discard_tab(&editor, cx));
                }
            }
        })
        .detach();
    }

    /// 未保存の変更が無ければ、すぐに閉じて None。あれば、破棄してよいかを聞き、その答えを返す
    fn ask_close_tab(
        &mut self,
        editor: &Entity<Editor>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<futures::channel::oneshot::Receiver<usize>> {
        // 表のセルに打った、まだ確定していない字は、先に本文へ入れる（未保存として確かめる。黙って捨てない）
        editor.update(cx, |e, cx| e.commit_cell_edit_now(cx));
        // 保存を裏で書いている途中なら、書き終えてから閉じる（画面のスレッドは塞がない。R162 の 3）。書き終えて未保存が無ければ、
        //   聞かずに閉じる。待つ間に打った・書けなかったなら、今と同じく破棄するかを聞く。待つ間にもう一度閉じるを頼まれても、1 回だけ
        //   待つのは編集欄の書き終わり（新しいメモは、書き終えるまでファイルの名前が決まらないので、名前では待たない）
        if let Some(saved) = editor.update(cx, |e, _| e.when_saved()) {
            if self.closing_after_save.insert(editor.entity_id()) {
                let editor = editor.clone();
                cx.spawn_in(window, async move |this, cx| {
                    let _ = saved.await;
                    let _ = this.update_in(cx, |this, window, cx| {
                        this.closing_after_save.remove(&editor.entity_id());
                        if this.tab_open(&editor) {
                            this.close_tab(editor, window, cx);
                        }
                    });
                })
                .detach();
            }
            return None;
        }
        if !editor.read(cx).is_dirty() {
            self.discard_tab(editor, cx);
            return None;
        }
        let name = self.tab_name(editor, cx);
        // Electron 版の nav.js 337 行と同じ文とボタン（保存して閉じるは無い）
        Some(self.ask(
            tf!(
                "「{name}」の変更は保存されていません。
破棄してタブを閉じますか？",
                name = name
            ),
            &[tr("破棄して閉じる"), tr("キャンセル")],
            true,
            window,
            cx,
        ))
    }

    /// どちらかのペインに、この編集欄のタブがあるか
    pub(super) fn tab_open(&self, editor: &Entity<Editor>) -> bool {
        has_tab(&self.tabs, editor)
            || self
                .other
                .as_ref()
                .is_some_and(|p| has_tab(&p.tabs, editor))
    }

    /// タブを閉じ、その編集欄（未保存の変更も）を捨てる。今のタブなら隣のタブへ移る
    pub(super) fn discard_tab(&mut self, editor: &Entity<Editor>, cx: &mut Context<Self>) {
        // 確かめている間に操作するペインが替わっていても、タブのある方のペインで閉じる（Electron 版 nav.js 338〜341 行）。
        //   今のペインだけを見ると、タブはもう一方のペインに残り、編集欄の一覧からだけ外れる
        let in_other = !has_tab(&self.tabs, editor)
            && self
                .other
                .as_ref()
                .is_some_and(|p| has_tab(&p.tabs, editor));
        if in_other {
            self.switch_pane(cx);
        }
        self.discard_tab_here(editor, cx);
        if in_other {
            self.switch_pane(cx);
        }
    }

    /// 今のペインのタブを閉じる（discard_tab の本体）
    fn discard_tab_here(&mut self, editor: &Entity<Editor>, cx: &mut Context<Self>) {
        self.editors.retain(|_, e| &e.editor != editor);
        let next = self.tabs.close(editor);
        if self.doc.as_ref().is_some_and(|d| &d.editor == editor) {
            self.doc = None;
            // 閉じた編集欄にあったフォーカスを、次のタブ（無ければアプリ全体）へ戻す。
            //   戻さないと、最後のタブを閉じた後は、クリックするまで F1・Ctrl+N などのキーが効かない
            self.focus_doc = true;
            if let Some(next) = next {
                self.activate_tab(next, cx);
            }
        }
        self.close_empty_pane(cx);
        self.save_ui(cx);
        cx.notify();
    }

    pub(super) fn close_active_tab(
        &mut self,
        _: &CloseTab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(e) = self.tabs.active().cloned() {
            self.close_tab(e, window, cx);
        }
    }

    /// Ctrl+Shift+E: 今のタブを閲覧専用にする・編集できるようにする
    pub(super) fn toggle_lock(&mut self, _: &ToggleLock, _: &mut Window, cx: &mut Context<Self>) {
        let Some(doc) = &self.doc else {
            return;
        };
        let editor = doc.editor.clone();
        let broken = self.memo_idx(doc).is_some_and(|i| self.memo_broken(i));
        self.toggle_lock_of(editor, broken, cx);
    }

    /// 閲覧専用のお知らせの「編集できるようにする」: お知らせを出したときのタブの鍵を切り替える（押すまでに別のメモを
    /// 開いていても、今のタブではなく。Electron 版の lock.js 92 行の run: () => toggleLock(key)）。
    /// そのタブをもう閉じていれば何もしない（Electron 版は閉じたタブの印を renderTabs で捨てる。nav.js 247 行）
    pub(super) fn unlock_from_notice(
        &mut self,
        editor: &gpui::WeakEntity<Editor>,
        cx: &mut Context<Self>,
    ) {
        let Some(editor) = editor.upgrade() else {
            return;
        };
        // タブの有無は、左右のペインのタブの並びで見る（close_tabs と同じ形）。編集欄の控え（editors）では見ない:
        //   仮開きのタブは一覧で別のメモを開くと入れ替わって閉じる（tabs.rs の open）が、編集欄は控えに残る
        let open = has_tab(&self.tabs, &editor)
            || self
                .other
                .as_ref()
                .is_some_and(|p| has_tab(&p.tabs, &editor));
        if !open {
            return;
        }
        let file = editor.read(cx).file.clone();
        let broken = self
            .vault
            .as_ref()
            .and_then(|v| v.find(&file))
            .is_some_and(|i| self.memo_broken(i));
        self.toggle_lock_of(editor, broken, cx);
    }

    /// `editor` のタブを閲覧専用にする・編集できるようにする（`broken` は、文字コードが読めないメモか）
    fn toggle_lock_of(&mut self, editor: Entity<Editor>, broken: bool, cx: &mut Context<Self>) {
        let e = editor.read(cx);
        let (image, help) = (e.is_image_tab(), help::is_help(&e.file));
        if !can_toggle_lock(image, help, broken) {
            if let Some(text) = lock_refusal(image, help, broken, crate::share::is_sharing()) {
                self.notify_error(text);
                cx.notify();
            }
            return;
        }
        let locked = !editor.read(cx).is_locked();
        editor.update(cx, |e, cx| e.set_locked(locked, cx));
        // 閲覧専用は、再起動後も残す（保存前の新しいメモは覚えない）
        let file = editor.read(cx).file.clone();
        if !file.is_empty() {
            if locked {
                self.locked_files.insert(file);
            } else {
                self.locked_files.remove(&file);
            }
            self.save_ui(cx);
        }
        self.tabs.pin(&editor);
        self.notify(if locked {
            tr("このタブを閲覧専用にしました（Ctrl+Shift+E で戻す）").into()
        } else {
            tr("このタブを編集できるようにしました").into()
        });
        cx.notify();
    }

    pub(super) fn go_tab(&mut self, editor: Option<Entity<Editor>>, cx: &mut Context<Self>) {
        if let Some(e) = editor {
            self.activate_tab(e, cx);
        }
    }

    /// タブの帯（Electron 版の .topbar）: タブの並び、新規メモの「＋」、右端に閲覧専用の切り替えと分割を閉じる。
    /// `doc` はそのペインで出しているメモ、`pane_tabs` はそのペインのタブ。
    /// `inactive` なら操作中でない方のペイン（押すと、先にそちらへ移ってから動く。render_pane）
    pub(super) fn render_tabs(
        &self,
        doc: Option<&OpenDoc>,
        pane_tabs: &crate::tabs::Tabs<Entity<Editor>>,
        inactive: bool,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        // 共有モード中は、ほかのメモ名が出るタブの帯を隠す
        if crate::share::is_sharing() {
            return None;
        }
        let look = shape::current().tab;
        let active = pane_tabs.active();
        // 左右どちらのペインか（操作中のペインは、押した瞬間に入れ替わるので、ドラッグの行き先は左右で決める）
        let left = inactive != self.active_left;
        let split = self.other.is_some();
        let items = pane_tabs.items();
        let titles: Vec<String> = items.iter().map(|t| self.tab_name(&t.id, cx)).collect();
        let dirs: Vec<Option<String>> = items
            .iter()
            .map(|t| memo_folder(&t.id.read(cx).file).map(str::to_owned))
            .collect();
        let hints = tab_hints(
            &titles
                .iter()
                .zip(&dirs)
                .map(|(t, d)| d.as_deref().map(|d| (t.as_str(), d)))
                .collect::<Vec<_>>(),
        );
        let end_mark = dragging_tab(cx)
            .is_some()
            .then(|| {
                let (over_bar, over_strip) = TAB_DROP_END.with(|c| c.get()[usize::from(left)]);
                end_drop_mark(over_bar, over_strip, items.len())
            })
            .flatten();
        let tabs = items.iter().enumerate().map(|(i, t)| {
            let title: gpui::SharedString = titles[i].clone().into();
            let hint = hints[i].clone();
            let e = t.id.read(cx);
            let (dirty, locked) = (e.is_dirty(), e.is_locked());
            let tab_tip = tab_tip(&e.file, dirty, locked, t.preview);
            let on = active == Some(&t.id);
            // ブロックの、操作中のペインの選択中のタブは強調色のベタ塗りなので、鍵と閉じるボタンは文字の色に従う（shapes.css 561・562 行）
            let on_fill = look == TabLook::Fill && on && !inactive;
            let (open, close) = (t.id.clone(), t.id.clone());
            div()
                .id((if left { "tab-l" } else { "tab-r" }, i))
                .flex()
                .flex_none()
                .items_center()
                .max_w(px(280.))
                .text_size(style::fs_sm())
                .cursor_pointer()
                .map(|d| {
                    let key = format!("{}-{i}", if left { "tab-l" } else { "tab-r" });
                    tab_look(d, key, on, inactive, split, i == 0)
                })
                // 右クリックのメニューを出している間は、説明を出さない（メニューの 1 行目に重なるため）
                .when(self.tab_menu.is_none(), |d| d.tooltip(tip(tab_tip)))
                // ドラッグ中は、つかんでいるタブを薄くする（style.css 375 行 .tab.dragging）
                .when(dragging_tab(cx) == Some(t.id.entity_id()), |d| {
                    d.opacity(DRAGGING_TAB_OPACITY)
                })
                // 帯の空き所に運んでいる間は、最後のタブの右に入る線（style.css 376〜380 行 .tab.drop-after::after）。
                //   右に 1px はみ出す Electron 版の線は、並びの箱の端で半分切れるので、タブの内側の右端に置く
                .when(end_mark == Some(i), |d| {
                    d.relative().child(
                        div()
                            .absolute()
                            .top(px(4.))
                            .bottom(px(4.))
                            .right_0()
                            .w(px(2.))
                            .bg(theme::accent()),
                    )
                })
                .on_click(cx.listener(move |this, _, _, cx| this.activate_tab(open.clone(), cx)))
                .on_drag(
                    DraggedTab {
                        editor: t.id.clone(),
                        title: title.clone(),
                    },
                    |d, _, _, cx| {
                        cx.new(|_| DraggedTabView {
                            title: d.title.clone(),
                        })
                    },
                )
                .drag_over::<DraggedTab>(|s, _, _, _| s.border_l_2().border_color(theme::accent()))
                .on_drop(cx.listener({
                    let before = t.id.clone();
                    move |this, d: &DraggedTab, _, cx| {
                        this.drop_tab(d.editor.clone(), left, Some(before.clone()), cx)
                    }
                }))
                // 中クリックで閉じる（ピン留めは閉じない）。右クリックでメニュー
                .when(!t.pinned, |d| {
                    d.on_mouse_down(
                        gpui::MouseButton::Middle,
                        cx.listener({
                            let e = t.id.clone();
                            move |this, _, window, cx| this.close_tab(e.clone(), window, cx)
                        }),
                    )
                })
                .on_mouse_down(
                    gpui::MouseButton::Right,
                    cx.listener({
                        let e = t.id.clone();
                        move |this, ev: &gpui::MouseDownEvent, _, cx| {
                            // タブの帯の空き所のメニュー（下）を出さない
                            cx.stop_propagation();
                            this.tab_menu = Some((ev.position, e.clone()));
                            cx.notify();
                        }
                    }),
                )
                // 帳面は、左に通し番号の箱（themes.css 340 行）
                .children(shape::tab_number(i + 1, on))
                // 閲覧専用のタブは、名前の前に鍵（style.css 333 行。名前との間は 2px）。
                // 仮開きは斜体（Electron 版と同じ）
                // 名前は縮めて「…」で切り、閉じるボタンをタブの中に残す（.tab .name）
                .child(
                    div()
                        .min_w_0()
                        .flex()
                        .items_center()
                        .gap(px(2.))
                        .when(locked, |d| {
                            d.child(
                                icon(Icon::Lock, 12.)
                                    .when(!on_fill, |d| d.text_color(theme::accent_text())),
                            )
                        })
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                // 斜体は最後の字が右上へはみ出し、truncate の切り取りで右端が切れるので、
                                //   右に 0.2em の余白を取り、同じ幅の負のマージンで並びの幅は変えない（style.css 369 行）
                                .when(t.preview, |d| {
                                    let slant = style::fs_sm() * 0.2;
                                    d.italic().pr(slant).mr(-slant)
                                })
                                .child(crate::ellipsis::ellipsis(title)),
                        ),
                )
                // 同じ名前のタブの見分けに、フォルダ名（style.css 356 行 .tab .dir）。
                //   Electron 版と同じく縮む物にする（.dir は flex の既定の 0 1 auto。タブが最大の幅に達したら、名前と一緒に縮む）。
                //   縮まない物（flex_none）に負の余白を付けると、taffy が帯（横にスクロールする並び）の中でタブの幅を
                //   「見分けの幅 × 2 − 2」だけ小さく計り、題が潰れ、閉じるボタンがタブの外に出た（R121。tools/flex-margin-lint.mjs）
                .children(hint.map(|h| {
                    div()
                        .ml(px(-2.))
                        .max_w(px(120.))
                        .text_size(style::fs_xs())
                        // ブロックの強調色のタブの上では、字の色に従う（shapes.css 561 行。鍵と同じ。R124）
                        .when(!on_fill, |d| d.text_color(theme::muted()))
                        .truncate()
                        .child(crate::ellipsis::ellipsis(h))
                }))
                .child(
                    tab_close_button(t.pinned, dirty, on_fill)
                        .id((if left { "tab-close-l" } else { "tab-close-r" }, i))
                        .tooltip(tip(if t.pinned {
                            tr("ピン留めを外す")
                        } else {
                            tr("閉じる")
                        }))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            if this.tabs.is_pinned(&close) {
                                this.tabs.toggle_pin(&close);
                                this.save_ui(cx);
                                cx.notify();
                            } else {
                                this.close_tab(close.clone(), window, cx)
                            }
                        })),
                )
        });
        let id = |name: &'static str| (name, usize::from(left));
        // 帯が狭いときは、＋・鍵・分割を「…」1 つにたたむ（閲覧専用の間は、鍵の印だけ残す）。幅は前のコマの帯の幅と、
        //   タブの並びの中身の幅・選んだタブの幅（measure）
        let side = usize::from(!left);
        // タブが 1 枚も無ければ、並びに残す幅は 0（＋を段の左の端に置く。2026-12-02 のユーザーの決め「＋は普通ここ」。
        //   前は、測った幅が 0 のときの決め打ちの幅 TAB_ROOM を残して、＋が 120px 右に離れた）
        let keep = if items.is_empty() {
            0.
        } else {
            strip_keep(STRIP_W.with(|c| c.get()[side]))
        };
        // 閲覧専用の切り替え（メモを編集画面で出しているときだけ。lock.js。画像のタブには出さない）: (吹き出し, 押せるか, 閲覧専用か)。
        //   出ない画面（画像のタブ・ホーム・読めないファイル）では、「…」にたたむかの見積もりにも鍵の幅を数えない
        let lock_info = doc
            .filter(|d| !d.editor.read(cx).is_image_tab())
            .and_then(|d| {
                let e = d.editor.read(cx);
                let locked = e.is_locked();
                let help = super::help::is_help(&e.file);
                // 読めないファイルかは、メモの一覧の印で決める（タブの右クリックの memo_broken と同じ）
                let broken = self.memo_idx(d).is_some_and(|idx| self.memo_broken(idx));
                let (title, enabled) = lock_button(help, broken, locked)?;
                Some((title, enabled, locked))
            });
        // ＋の幅（タブが無いときは、ブロック・帳面の左の外の余白 4px を消す。下の new_tab）
        let new_tab_w = topbar_button_w(look, false)
            - if items.is_empty() && look != TabLook::Outline {
                4.
            } else {
                0.
            };
        let fold = self.top_row_folds(
            look,
            left,
            split,
            TAB_BAR_W.with(|c| c.get()[side].0),
            keep,
            (new_tab_w, lock_info.is_some()),
        );
        let new_tab = (!fold).then(|| {
            topbar_button(id("tab-new"), Icon::Plus, look)
                // タブが無いときは、＋の箱の左の端を、最初のタブが始まる所にそろえる（ブロック・帳面のボタンは左に 4px の外の余白を
                //   持つので消す。2026-12-02 のユーザーの決め「＋は普通ここ」）
                .when(items.is_empty(), |d| d.ml(px(0.)))
                .tooltip(tip(tr("新規メモ (Ctrl+N)")))
                .on_click(
                    cx.listener(|_, _, window, cx| window.dispatch_action(Box::new(NewMemo), cx)),
                )
        });
        // たたんだ間は、閲覧専用のときだけ鍵の印を出す
        let lock =
            lock_info
                .filter(|&(_, _, locked)| !fold || locked)
                .map(|(title, enabled, locked)| {
                    topbar_button(
                        id(if fold { "tab-lock-mark" } else { "tab-lock" }),
                        if locked { Icon::Lock } else { Icon::LockOpen },
                        look,
                    )
                    .when(locked, |d| d.text_color(theme::accent_text()))
                    .tooltip(tip(title))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if enabled {
                            this.toggle_lock(&ToggleLock, window, cx)
                        }
                    }))
                });
        // 分割を閉じる（分割しているときだけ。タブはもう一方のペインへ移る）
        let close_pane = (split && !fold).then(|| {
            topbar_button(id("tab-close-pane"), Icon::ClosePane, look)
                .tooltip(tip(tr("分割を閉じる（タブはもう一方のペインへ移ります）")))
                .on_click(cx.listener(|this, _, _, cx| this.close_split(cx)))
        });
        // たたんだ「…」: 押すと、新規メモ・閲覧専用・分割を閉じる のメニュー（menus.rs の more_entries）
        let more = fold.then(|| {
            topbar_button_el(id("tab-more"), more_dots(), look, false)
                .tooltip(tip(tr("その他の操作")))
                .on_click(cx.listener(|this, ev: &gpui::ClickEvent, _, cx| {
                    this.pane_menu = Some(ev.position());
                    this.pane_more = true;
                    cx.notify();
                }))
        });
        // 選んだタブが変わったら（選んだ・開いた）、帯の見える所へ流す（R161。Electron 版にも無い動き）。運んでいる途中は流さない
        //   （運び終えてから、その時の選んだタブへ流す）。毎回ではなく、選んだタブが変わったときだけ。流し終えた印（tab_revealed）は、
        //   帯の配置が決まった後の measure が、選んだタブが欠けずに見えたのを確かめてから付ける（ここで付けると、起動した直後の
        //   最初のコマは帯の幅がまだ決まらず広く、選んだタブが見えていることになって流さず、次のコマで帯が縮むと、選んだタブが
        //   帯の外に隠れたままだった。分割の右のペイン。docs/ui-findings.md の 22）
        let strip_scroll = self.tab_strip_scroll[side].clone();
        let revealed = self.tab_revealed[side].clone();
        let active_id = active.map(|e| e.entity_id());
        let active_ix = active.and_then(|a| items.iter().position(|t| &t.id == a));
        if dragging_tab(cx).is_none()
            && revealed.get() != active_id
            && let Some(ix) = active_ix
        {
            strip_scroll.scroll_to_item(ix);
        }
        // タブの段の、マウスを後ろへ通さない物（帯・タブの並び・＋・道具）を押したら、先にこのペインを操作中にする。ペインの
        //   capture_any_mouse_down は、ペインが「乗っている」ときだけ届き、段の物が occlude で後ろを隠すと届かなかった。操作中でない
        //   ペインのタブを押すと、ペインが替わらないまま押したタブを開き（保存前のメモは同じ編集欄が両方のペインに入った）、右クリックの
        //   メニューは出なかった（2026-12-03。cases/pane-drag.test.mjs）
        let strip = div()
            .id(if left { "tab-strip-l" } else { "tab-strip-r" })
            // 帯（つかんで動かす所）の上で、タブの並びは帯を隠す。タブごとに隠すと、ホイールが並びに届かず横に送れなかった
            .occlude()
            .capture_any_mouse_down(Self::to_side(left, cx))
            .flex()
            .overflow_x_scroll()
            .track_scroll(&strip_scroll)
            .on_drag_move(
                cx.listener(move |_, e: &gpui::DragMoveEvent<DraggedTab>, _, cx| {
                    set_tab_drop_end(left, None, Some(e.bounds.contains(&e.event.position)), cx)
                }),
            )
            .children(tabs);
        // 一番上の段のタブの帯（app/titlebar.rs の持ち場の決まり）。帯の何も無い所をつかんで窓を動かす（ダブルクリックで最大化）。
        //   タブの並び・ボタンは occlude で帯の上を隠す。帯が occlude するので、帯の空き所に落としたタブはペインの on_drop に届かない。
        //   ここで受けて最後へ移す。空き所（とボタン）の右クリック: 新規メモを追加・分割を閉じる（nav.js 545〜553 行）
        let bar = div()
            .flex()
            .flex_none()
            .items_center()
            .occlude()
            .capture_any_mouse_down(Self::to_side(left, cx))
            .window_control_area(gpui::WindowControlArea::Drag)
            .on_drop(cx.listener(move |this, d: &DraggedTab, _, cx| {
                this.drop_tab(d.editor.clone(), left, None, cx)
            }))
            .on_mouse_down(gpui::MouseButton::Right, Self::pane_menu_at(cx))
            .on_drag_move(
                cx.listener(move |_, e: &gpui::DragMoveEvent<DraggedTab>, _, cx| {
                    set_tab_drop_end(left, Some(e.bounds.contains(&e.event.position)), None, cx)
                }),
            );
        // 横にスクロールするタブの並びは、包む箱に入れて置く。帯の直接の子にすると、後ろの伸びる空き（flex_1）に幅を取られ、
        //   並びの幅が 0 になってタブが見えなかった（帳面・ブロック）。包む箱の幅は中身の幅で、狭ければ縮む
        let wrap =
            |strip: gpui::Stateful<Div>| div().flex().min_w(px(0.)).h_full().child(strip.h_full());
        let strip_el = match look {
            // 窓枠: 22px のタブを段の縦の真ん中に並べる（2026-12-02 のユーザーの決め「窓枠も上にそろえてブロック型と統一」。
            //   Electron 版は帯の真ん中を編集欄の枠の上の線に重ね、線を切る地を敷く。shapes.css 186〜197 行。わざと違える）
            TabLook::Outline => wrap(strip.items_center().gap(px(2.))).into_any_element(),
            TabLook::Fill => wrap(strip).into_any_element(),
            TabLook::Ledger => wrap(strip).pt(px(4.)).into_any_element(),
        };
        let shell = match look {
            // 窓枠: 地を塗らない帯（後ろの #main がバーの色。塗ると、すりガラスの間に地が重なる。R92）
            TabLook::Outline => bar.h(px(TOPBAR_H)),
            // ブロック: 線を引かない帯（shapes.css 424 行）
            TabLook::Fill => bar.h(px(TOPBAR_H)).bg(theme::bar_bg()),
            // 帳面: 罫の箱を下の罫に並べる（themes.css 334・335 行）。下の罫は帯の枠線ではなく、タブの後ろに敷く 1px の線で描き、
            //   帯の下の端まで伸びた選択中のタブの紙の地が、その罫を消す（本文の紙とつながる）
            TabLook::Ledger => bar.h(px(TOPBAR_H)).bg(theme::bar_bg()).pl(px(8.)).child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .h(px(1.))
                    .bg(theme::border()),
            ),
        };
        // 帯の幅が変わったとき（窓を狭めた・サイドバーや情報パネルを開いた・分割の比を変えた）に、選んだタブが帯の外へ押し出されたら
        //   流し直す（R185。選んだとき・開いたときだけだと、狭めた帯の外に選んだタブが残った）。流すのは「幅が変わる前は欠けずに
        //   見えていて、幅の変化で見えなくなった」ときだけ。自分で帯を流して選んだタブを外へ出した後は、幅が変わっても流した位置のまま
        //   （幅が変わるたびに流すと、窓を 1px 狭めただけで選んだタブへ戻された。R185 のレビュー）。
        //   判断は、このコマの配置が決まった後（タブの並びの後に置いた、描く物の無い canvas の prepaint）に、並びの見えている所で行う
        let measure = {
            let strip_scroll = strip_scroll.clone();
            let n_tabs = items.len();
            gpui::canvas(
                move |bounds, window, cx| {
                    let w = f32::from(bounds.size.width);
                    // タブの並びの中身の幅（全部のタブを並べた幅）と、選んだタブの幅（「…」にたたむかを決める。top_row_folds）
                    let item_w = |ix: usize| {
                        strip_scroll
                            .bounds_for_item(ix)
                            .map(|b| f32::from(b.size.width))
                    };
                    let content = match (
                        n_tabs
                            .checked_sub(1)
                            .and_then(|l| strip_scroll.bounds_for_item(l)),
                        strip_scroll.bounds_for_item(0),
                    ) {
                        (Some(last), Some(first)) => f32::from(last.right() - first.left()),
                        _ => 0.,
                    };
                    let strip = (content, active_ix.and_then(item_w).unwrap_or(0.));
                    let old = STRIP_W.with(|c| c.get()[side]);
                    // 変わったら、もう 1 コマ描く（0.5px 未満の揺れでは描き直さない）
                    if (old.0 - strip.0).abs() > 0.5 || (old.1 - strip.1).abs() > 0.5 {
                        STRIP_W.with(|c| {
                            let mut all = c.get();
                            all[side] = strip;
                            c.set(all);
                        });
                        window.refresh();
                    }
                    // 選んだタブが、並びの見えている所に欠けずに入っているか（子の枠は流す前の位置。流した分を足して比べる）
                    let shown = active_ix
                        .and_then(|ix| strip_scroll.bounds_for_item(ix))
                        .map(|b| {
                            let view = strip_scroll.bounds();
                            let off = strip_scroll.offset().x;
                            b.left() + off >= view.left() - px(0.5)
                                && b.right() + off <= view.right() + px(0.5)
                        });
                    let (old_w, was_shown) = TAB_BAR_W.with(|c| c.get()[side]);
                    let mut now_shown = shown.unwrap_or(false);
                    // 幅が変わったら、もう 1 コマ描く（「…」にたたむかは、この幅で決める。top_row_folds）
                    if (old_w - w).abs() > 0.5 {
                        window.refresh();
                    }
                    let dragging = dragging_tab(cx).is_some();
                    // 選んだタブへまだ流し終えていない: 欠けずに見えたら印を付ける。見えていなければ、次のコマでもう一度流す
                    //   （帯が選んだタブより狭くて欠けずには入らないときは、1 回流して印を付ける。描き直しを続けないため）
                    if !dragging && revealed.get() != active_id {
                        match (active_ix, shown) {
                            (Some(ix), Some(false)) => {
                                strip_scroll.scroll_to_item(ix);
                                window.refresh();
                                let view_w = strip_scroll.bounds().size.width;
                                if active_ix
                                    .and_then(item_w)
                                    .is_none_or(|t| px(t) > view_w + px(0.5))
                                {
                                    revealed.set(active_id);
                                }
                                now_shown = true;
                            }
                            (_, None) if active_ix.is_some() => {}
                            _ => revealed.set(active_id),
                        }
                    }
                    // 帯の見える幅が変わった（窓・サイドバー・分割の比、「…」にたたむ・戻すで並びが縮んだ・広がった）ときの押し出し。
                    //   帯の幅は変わらなくても、並びの幅だけが変わることがある（3 段の縮み方）ので、並びの見える幅で見る
                    let view_w = f32::from(strip_scroll.bounds().size.width);
                    let old_view = STRIP_VIEW_W.with(|c| c.get()[side]);
                    STRIP_VIEW_W.with(|c| {
                        let mut all = c.get();
                        all[side] = view_w;
                        c.set(all);
                    });
                    let resized = old_view > 0. && (old_view - view_w).abs() > 0.5;
                    let push_out = resized && was_shown && shown == Some(false);
                    if let Some(ix) = active_ix.filter(|_| push_out && !dragging) {
                        strip_scroll.scroll_to_item(ix);
                        // 流すのは次のコマの並びの prepaint なので、描き直しを頼む
                        window.refresh();
                        now_shown = true;
                    }
                    TAB_BAR_W.with(|c| {
                        let mut all = c.get();
                        all[side] = (w, now_shown);
                        c.set(all);
                    });
                },
                |_, _, _, _| {},
            )
            .absolute()
            .inset_0()
        };
        // 道具の組の右の端の外の余白（最後のボタンの外の余白。閲覧専用の切り替えだけ狭い。窓枠のボタンは外の余白を持たないので 0）
        let lock_last = close_pane.is_none() && more.is_none() && lock.is_some();
        let fixed = new_tab.as_ref().map_or(0., |_| new_tab_w)
            + tools_w(
                look,
                usize::from(lock.is_some()),
                usize::from(close_pane.is_some()) + usize::from(more.is_some()),
            );
        let tools: Vec<_> = lock
            .into_iter()
            .chain(close_pane)
            .chain(more)
            .map(|d| d.capture_any_mouse_down(Self::to_side(left, cx)))
            .collect();
        let new_tab = new_tab.map(|d| d.capture_any_mouse_down(Self::to_side(left, cx)));
        let trail = match look {
            // 窓枠のボタンは外の余白を持たない
            TabLook::Outline => 0.,
            _ if tools.is_empty() => 0.,
            _ if lock_last => 2.,
            _ => 4.,
        };
        Some(self.top_row_bar(
            TopRowParts {
                shell,
                strip: strip_el,
                measure: measure.into_any_element(),
                new_tab,
                tools,
                trail,
                fixed,
                keep,
            },
            look,
            left,
            split,
        ))
    }

    /// ペインの持ち場（一番上の段のタブの帯。app/titlebar.rs の持ち場の決まり）:
    ///   [左の持ち場の分の空き][タブ…][＋] …空き（下限 16px）… [鍵][分割]（右端から 8px 内側）
    ///   窓の持ち場に接するペインは、空きの下限を掴み代（56px）にして、道具を窓の持ち場の 4px 左（目次と窓のボタンと同じ間）に寄せる:
    ///   [タブ…][＋] …掴み代（下限 56px）… [鍵][分割] 4px [窓の持ち場の分の空き]（2026-12-02 のユーザーの決め「右に寄せて整列」）
    ///   部品は内の箱に入れて、はみ出したら箱で切る（窓の持ち場・掴み代・左の持ち場へは、どの幅でも出ない）。足りなければタブの並びが
    ///   先に縮んで流れ、＋と道具は大きさを保つ。どの形も、帯は一番上の段にあり（窓枠も。2026-12-02 のユーザーの決め）、本文の枠の
    ///   上の線はその下を通るので、線を切る地も枠の引っ込みも無い
    fn top_row_bar(
        &self,
        parts: TopRowParts,
        look: TabLook,
        left: bool,
        split: bool,
    ) -> AnyElement {
        let TopRowParts {
            shell,
            strip,
            measure,
            new_tab,
            tools,
            trail,
            fixed,
            keep,
        } = parts;
        let res_l = self.top_left_reserve(look, left, split);
        let res_r = self.top_right_reserve(look, left, split, trail);
        let spacer = self.top_row_spacer(left, split);
        // 足りないときの縮み方（3 段。fold_mins）: タブの並びは選んだタブ 1 枚まで、空き（掴み代）は SPACER_MIN まで。幅は前のコマの帯の幅と
        //   タブの並びの幅で決める（まだ測っていなければ、どちらも 0 まで縮める）
        let side = usize::from(!left);
        let bar_w = TAB_BAR_W.with(|c| c.get()[side].0);
        let (strip_min, spacer_min) = if bar_w > 0. {
            fold_mins(
                self.top_row_room(look, left, split, bar_w, trail) - fixed,
                keep,
            )
        } else {
            (0., 0.)
        };
        // 道具の組（鍵・分割）。組の中は詰める
        let tools = div()
            .relative()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(TOOLS_GAP))
            .children(tools.into_iter().map(|d| d.occlude()));
        let inner = div()
            .flex()
            .flex_1()
            .min_w(px(0.))
            .h_full()
            .items_center()
            .overflow_hidden()
            .when(res_l > 0., |d| d.child(div().flex_none().w(px(res_l))))
            .child(
                div()
                    .flex()
                    .min_w(px(strip_min))
                    .h_full()
                    .items_center()
                    // 足りないときは、タブの並びが先に縮む（空きの縮みの 1000 倍。並びが strip_min になってから空きが縮み、道具は切れない）
                    .map(|mut d| {
                        d.style().flex_shrink = Some(1000.);
                        d
                    })
                    .child(strip),
            )
            .children(new_tab.map(|d| d.occlude()))
            // 空き（窓の持ち場に接するなら掴み代）。ふだんは `spacer` 以上に広がり、タブの並びが選んだタブ 1 枚まで縮んでも入らない
            //   ときだけ、spacer_min まで縮む
            .child(
                div()
                    .flex_grow()
                    .flex_shrink()
                    .flex_basis(px(spacer))
                    .min_w(px(spacer_min)),
            )
            .child(tools);
        shell
            .relative()
            .child(inner)
            .child(div().flex_none().w(px(res_r)))
            // 測る canvas は、タブの並びより後に置く（prepaint は子の順に回るので、並びの配置が決まった後に測る。R185）
            .child(measure)
            .into_any_element()
    }

    /// このペインの帯の左が、左の持ち場（トグル）に接するか・右が窓の持ち場に接するか
    fn top_row_open(&self, left: bool, split: bool) -> (bool, bool) {
        let sharing = crate::share::is_sharing();
        let rightmost = !left || !split;
        (
            left && (!self.sidebar_drawn() || sharing),
            rightmost && (!self.show_panel || sharing),
        )
    }

    /// 操作中のメモの閲覧専用を切り替えられるなら、今の閲覧専用か（たたんだ「…」のメニュー。帯の鍵のボタンと同じ決まり）
    pub(super) fn lock_state(&self, cx: &App) -> Option<bool> {
        let d = self.doc.as_ref()?;
        let e = d.editor.read(cx);
        if e.is_image_tab() {
            return None;
        }
        let broken = self.memo_idx(d).is_some_and(|idx| self.memo_broken(idx));
        let locked = e.is_locked();
        let (_, enabled) = lock_button(super::help::is_help(&e.file), broken, locked)?;
        enabled.then_some(locked)
    }

    /// 右の空き: 窓の持ち場に接するなら、道具の組の最後のボタンが窓の持ち場の ZONE_GAP 左に来る分（`trail` は道具の組の右の端の
    ///   外の余白。top_row_bar）。でなければ、右端の道具を帯の右の端から 8px 内側に置く分
    fn top_right_reserve(&self, look: TabLook, left: bool, split: bool, trail: f32) -> f32 {
        use super::titlebar::{ZONE_GAP, zone_w};
        let (edge, _, pad_r) = top_row_edges(look);
        if self.top_row_open(left, split).1 {
            (zone_w() + ZONE_GAP - edge - pad_r - trail).max(0.)
        } else {
            (8. - pad_r).max(0.)
        }
    }

    /// タブの並びと道具の間の空きの下限。窓の持ち場に接するなら掴み代（タブが一杯でも窓を運べる）
    fn top_row_spacer(&self, left: bool, split: bool) -> f32 {
        if self.top_row_open(left, split).1 {
            super::titlebar::GRIP
        } else {
            SPACER_MIN
        }
    }

    /// 帯の中の、タブの並び・＋・空き・道具を並べられる幅（帯の幅 `bar_w` から、帯の余白と左右の持ち場の分の空きを引く）
    fn top_row_room(&self, look: TabLook, left: bool, split: bool, bar_w: f32, trail: f32) -> f32 {
        let (_, pad_l, pad_r) = top_row_edges(look);
        bar_w
            - pad_l
            - pad_r
            - self.top_left_reserve(look, left, split)
            - self.top_right_reserve(look, left, split, trail)
    }

    /// 帯の幅 `bar_w`（前のコマ。0 ならまだ測っていない）と、タブの並びの（中身の幅, 選んだタブの幅）`strip` で、
    ///   ＋・鍵・分割を「…」にたたむか。足りないときは 3 段で縮む（2026-12-02 のユーザーの決め「もうちょっとギリギリまで」と親の頼み）:
    ///   ① タブの並びが選んだタブ 1 枚まで縮む → ② 空き（掴み代）が SPACER_MIN まで縮む → ③ それでも入らないときだけたたむ。
    ///   なので、たたむかは、空きを SPACER_MIN と数えて、選んだタブ 1 枚（`keep`。strip_keep。タブが無ければ 0）が入るかで決める
    fn top_row_folds(
        &self,
        look: TabLook,
        left: bool,
        split: bool,
        bar_w: f32,
        keep: f32,
        (new_tab_w, has_lock): (f32, bool),
    ) -> bool {
        if bar_w <= 0. {
            return false;
        }
        // たたまないときの道具の組（閲覧専用の切り替えは、出る画面のときだけ数える）と、組の右の端の外の余白（窓枠のボタンは外の
        //   余白を持たない。ほかは、最後のボタンが分割していれば分割を閉じる、でなければ閲覧専用。ボタンの外の余白は
        //   topbar_button_w に入っている）。new_tab_w は＋の幅（タブが無いときは左の外の余白の分だけ狭い）
        let trail = match (look, split, has_lock) {
            (TabLook::Outline, _, _) => 0.,
            (_, true, _) => 4.,
            (_, false, true) => 2.,
            _ => 0.,
        };
        let room = self.top_row_room(look, left, split, bar_w, trail);
        let tools = tools_w(look, usize::from(has_lock), usize::from(split));
        let need = new_tab_w + SPACER_MIN + tools;
        room - need < keep - 0.5
    }

    /// 左の持ち場の分の空き（サイドバーを閉じたとき、トグルの後 12px から最初のタブが始まる）
    fn top_left_reserve(&self, look: TabLook, left: bool, split: bool) -> f32 {
        let (edge, pad_l, _) = top_row_edges(look);
        if self.top_row_open(left, split).0 {
            (super::titlebar::corner_w() - edge - pad_l).max(0.)
        } else {
            0.
        }
    }

    /// タブの帯の空き所・メモを開いていない画面の右クリックで、メニューを出す
    fn pane_menu_at(
        cx: &mut Context<Self>,
    ) -> impl Fn(&gpui::MouseDownEvent, &mut Window, &mut App) + 'static {
        cx.listener(|this, ev: &gpui::MouseDownEvent, _, cx| {
            this.pane_menu = Some(ev.position);
            this.pane_more = false;
            cx.notify();
        })
    }

    /// 分割を閉じる: 今のペインのタブを、もう一方のペインの後ろへ移し、もう一方のペインだけにする（Electron 版の panes.js removePane）。
    /// 残ったペインは、出していたメモをそのまま出す
    pub(super) fn close_split(&mut self, cx: &mut Context<Self>) {
        let Some(mut rest) = self.other.take() else {
            return;
        };
        // 残るペインが何も出していなければ、閉じるペインで出していたメモを出す
        let keep_rest = rest.doc.is_some();
        let shown = if keep_rest {
            rest.tabs.active().cloned()
        } else {
            self.tabs.active().cloned()
        };
        for t in self.tabs.items() {
            rest.tabs.insert_before(t.id.clone(), t.pinned, None);
        }
        // 移したタブが今のタブにならないよう、出していたタブへ戻す
        if let Some(shown) = shown {
            rest.tabs.open(shown, true);
        }
        if keep_rest {
            self.doc = rest.doc;
        }
        self.tabs = rest.tabs;
        self.active_left = true;
        self.focus_doc = true;
        self.save_ui(cx);
        cx.notify();
    }

    // ---------- 画面の分割 ----------

    /// 1 つのペイン（タブの帯と本文）を描く。`inactive` なら操作中でない方
    pub(super) fn render_pane(
        &self,
        doc: Option<&OpenDoc>,
        pane_tabs: &crate::tabs::Tabs<Entity<Editor>>,
        inactive: bool,
        focus_aside: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let framed = shape::current().pane_frame;
        let topbar = self.render_tabs(doc, pane_tabs, inactive, cx);
        div()
            .id(if inactive != self.active_left {
                "pane-l"
            } else {
                "pane-r"
            })
            .relative()
            .flex_1()
            .min_w(px(0.))
            .h_full()
            .flex()
            .flex_col()
            // ペインには地を塗らない。窓枠は枠の外がバーの色（shapes.css 151 行の #main。render_panes_area が塗る）、
            // ほかはタブの帯（バーの色）と本文の欄（本文の地。pane_frame が塗る。themes.css の .content）に任せる。
            // すりガラスの間は地が半透明なので、ここでも塗ると、塗った上に重ねた帯・本文の欄だけ濃くなり、後ろが透けなかった（R92）
            // 操作中でない方をクリックしたら、先にそちらへ移る（中のクリックは、そのまま届く）。「入れ替え」でなく「この側を操作中に
            //   する」（何回届いても同じ）。描き直す前の古い画面に押しが 2 回届くと、入れ替えでは行って戻り、その後のタブの押しが、
            //   押したタブのペインでない方で開いて、同じ無題が両方のペインに入った（2026-12-02 のユーザーの試し）
            .when(inactive, |d| {
                let left = inactive != self.active_left;
                d.capture_any_mouse_down(
                    cx.listener(move |this, _, _, cx| this.set_active_pane(left, cx)),
                )
            })
            .on_drop(cx.listener({
                let left = inactive != self.active_left;
                move |this, d: &DraggedTab, _, cx| this.drop_tab(d.editor.clone(), left, None, cx)
            }))
            // タブの帯は、どの形も一番上の段に、枠（本文の欄）の上に並べる（2026-12-02 のユーザーの決め「窓枠も、上にそろえて
            //   ブロック型と統一」。前の窓枠は、帯の真ん中を枠の上の線に重ねていた）。窓枠は枠と同じだけ内に寄せる
            //   共有中はタブの帯を出さない。窓枠は一番上の段を空けておく（枠の上の線を窓のボタンの下に通さず、検索の欄の上の端の高さの
            //   まま）。ブロック・帳面は前と同じく本文を一番上から始める（Electron 版の共有中と同じ並び）
            .children(match topbar {
                Some(bar) => Some(div().when(framed, |d| d.mx(px(PANE_MX))).child(bar)),
                None => framed.then(|| div().flex_none().h(px(TOPBAR_H))),
            })
            .child(pane_frame(
                div()
                    .flex_1()
                    .min_h(px(0.))
                    .flex()
                    .flex_col()
                    // タブの段の下・本文の上に、開いているメモの場所の細い行（前のタイトルバーの真ん中のパンくず。app/titlebar.rs）。
                    //   前のパンくずと同じく、共有中も出す（出しているメモの場所だけで、ほかのメモ名は出ない）
                    .child(self.render_path_row(doc, !inactive, cx))
                    // 状態の帯の分だけ編集欄を縮め、本文の最後の行に帯を重ねない（Electron 版は帯を編集欄の下に並べる）
                    .when_some(doc.and_then(|d| status_bar_room(d, cx)), |d, room| {
                        d.pb(room)
                    })
                    // 書式ツールバーは題の上（Electron 版の section.edit の先頭）。押す処理は編集欄のもの
                    .children(
                        doc.and_then(|d| d.editor.update(cx, |e, cx| e.render_format_bar(cx))),
                    )
                    .children(doc.and_then(|d| self.render_outdated_bar(&d.editor, inactive, cx)))
                    .child(
                        div()
                            .flex_1()
                            .min_h(px(0.))
                            .flex()
                            // メモを開いていない画面の右クリックも同じメニュー（メモを出している間は、本文のメニュー）
                            .when(doc.is_none(), |d| {
                                d.on_mouse_down(gpui::MouseButton::Right, Self::pane_menu_at(cx))
                            })
                            .child(self.render_main(doc, cx)),
                    )
                    .relative()
                    .children(self.render_drop_zones(pane_tabs, inactive, cx)),
                frame_accent(inactive, focus_aside),
            ))
            // 印は枠の右の線の上に乗るので、枠の切り抜きの外（ペイン）に置く
            .when(framed, |d| {
                d.children(
                    doc.map(|d| scroll_mark(d.editor.read(cx).list_state(), inactive, focus_aside)),
                )
            })
            // 右下の表示は、窓枠では枠の下の線に乗るので、枠の切り抜きの外（ペイン）に置く
            .children(doc.and_then(|d| {
                let st = self
                    .memo_idx(d)
                    .and_then(|i| self.vault.as_ref()?.status_of(i));
                render_doc_footer(d, (self.cur_zoom(), self.default_zoom()), st, cx)
            }))
            // パレットは、本文より後に、場所の行の所へ前のタイトルバーと同じ高さで重ねる（app/titlebar.rs の render_pane_palette）。
            //   タブの段の下。窓枠は枠の中（上の線の下）
            .when(!inactive, |d| {
                let (top, inset) = if framed {
                    (TOPBAR_H + 1., PANE_MX + 1.)
                } else {
                    (TOPBAR_H, 0.)
                };
                d.children(self.render_pane_palette(top, inset, window, cx))
            })
            .into_any_element()
    }

    /// タブをドラッグ中の、本文の上の落とす先の面（Electron 版の nav.js dropZoneOf と style.css 338〜341 行の .drop-zone）。
    /// 分割していなければ左半分・右半分（落とすと、その側に分割してタブを移す）、
    /// 分割中は、もう一方のペインから運んできたときにペイン全体（落とすと、このペインへ移す）。
    /// 面は、乗せている間だけ強調色を薄く敷いて 2px の枠で囲む。
    /// タブを運んでいる間は、本文の全体を覆う層の上に面を置く。本文はボタンを押したままの移動を文字の選択と受け取るので、
    /// 層で本文にマウスを渡さない（Electron 版の HTML のドラッグでは、運ぶ途中に文字が選ばれない）。
    /// 層の上の、面の外に落としたタブは何もしない（Electron 版も、本文では面のある所だけ受ける）
    fn render_drop_zones(
        &self,
        pane_tabs: &crate::tabs::Tabs<Entity<Editor>>,
        inactive: bool,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        // タブを運んでいない間は置かない（ファイルのドロップなど、ほかのドラッグは本文が受ける）
        if dragging_tab(cx).is_none() || crate::share::is_sharing() {
            return None;
        }
        let left = inactive != self.active_left;
        let mine: std::rc::Rc<[gpui::EntityId]> =
            pane_tabs.items().iter().map(|t| t.id.entity_id()).collect();
        let zones: &[DropZone] = match drop_zones(self.other.is_some(), mine.len()) {
            Some(DropKind::Halves) => &[DropZone::Left, DropZone::Right],
            Some(DropKind::Into) => &[DropZone::Into],
            None => &[],
        };
        let zones = zones.iter().map(|&zone| {
            let (mine, mine_drop) = (mine.clone(), mine.clone());
            let el = div()
                .id(zone.id(left))
                .absolute()
                .top(px(4.))
                .bottom(px(4.));
            let el = match zone {
                DropZone::Left => el.left(px(4.)).right(gpui::relative(0.5)),
                DropZone::Right => el.left(gpui::relative(0.5)).right(px(4.)),
                DropZone::Into => el.left(px(4.)).right(px(4.)),
            };
            el.rounded(shape::radius_lg())
                .border_2()
                .border_color(gpui::transparent_black())
                .drag_over::<DraggedTab>(move |s, d, _, _| {
                    // 分割中は、もう一方のペインから運んできたときだけ（同じペインの本文に落としても何もしない）
                    let from_here = mine.contains(&d.editor.entity_id());
                    if zone == DropZone::Into && from_here {
                        return s;
                    }
                    s.bg(theme::tint(theme::accent(), 18.))
                        .border_color(theme::tint(theme::accent(), 55.))
                })
                .on_drop(cx.listener(move |this, d: &DraggedTab, _, cx| {
                    // ペインの on_drop（タブの帯の空き所に落としたときの、最後へ移す）に渡さない
                    cx.stop_propagation();
                    match zone {
                        DropZone::Into if mine_drop.contains(&d.editor.entity_id()) => {}
                        DropZone::Into => this.drop_tab(d.editor.clone(), left, None, cx),
                        side => {
                            this.activate_tab(d.editor.clone(), cx);
                            this.split_tab(side == DropZone::Left, cx);
                        }
                    }
                }))
                .into_any_element()
        });
        Some(
            div()
                .id(("drop-layer", usize::from(left)))
                .absolute()
                .inset_0()
                .occlude()
                .on_drop(cx.listener(|_, _: &DraggedTab, _, cx| cx.stop_propagation()))
                .children(zones)
                .into_any_element(),
        )
    }

    /// 編集欄の上の帯: 未保存の編集中に、ほかのアプリでファイルが更新された（Electron 版の outdated.js）。
    ///   差分を見る・読み直す・このまま編集、から選ぶ。もう一方のペインの帯は、押すとそのペインへ移ってから動く
    fn render_outdated_bar(
        &self,
        editor: &Entity<Editor>,
        inactive: bool,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        editor.read(cx).outdated()?;
        let warn = crate::callout::CalloutKind::Warning;
        let button = |id: &'static str, label: &'static str| {
            div()
                .id((id, usize::from(inactive)))
                .px_2()
                .py(px(2.))
                .rounded(shape::radius())
                .border_1()
                .border_color(theme::border())
                .bg(theme::bg())
                .cursor_pointer()
                .hover(|s| s.bg(theme::hover_bg()))
                .child(label)
        };
        let (diff, reload, dismiss) = (editor.clone(), editor.clone(), editor.clone());
        Some(
            div()
                .px_3()
                .py_1()
                .flex()
                .items_center()
                .gap_2()
                .text_sm()
                .bg(theme::tint(theme::callout(warn), 10.))
                .border_b_1()
                .border_color(theme::callout(warn))
                .child(div().text_color(theme::callout(warn)).child("ⓘ"))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .truncate()
                        .child(crate::ellipsis::ellipsis(tr(
                            "他のアプリで更新されました。表示中は未保存の編集内容です",
                        ))),
                )
                .child(button("od-diff", tr("差分を見る")).on_click(cx.listener(
                    move |this, _, window, cx| this.open_outdated_diff(diff.clone(), window, cx),
                )))
                .child(button("od-reload", tr("読み直す")).on_click(cx.listener(
                    move |this, _, window, cx| {
                        this.confirm_reload_outdated(reload.clone(), window, cx)
                    },
                )))
                .child(
                    button("od-dismiss", tr("このまま編集"))
                        // index.html 148 行の title
                        .tooltip(tip(tr(
                            "帯を閉じて編集を続けます（保存時に、上書きするか確認します）",
                        )))
                        .on_click(cx.listener(move |_, _, _, cx| {
                            dismiss.update(cx, |e, cx| e.dismiss_outdated(cx))
                        })),
                )
                .into_any_element(),
        )
    }

    /// 本文の場所。分割していれば左右に 2 つのペインを並べる。
    /// 窓枠は並びの左右に 4px 空け、そこもバーの色にする（shapes.css 152 行の #panes）
    /// `focus_aside` は、フォーカスがサイドバー・情報パネル・パレットの中にあるか（focus_aside。窓枠の枠の色に使う）
    pub(super) fn render_panes_area(
        &self,
        focus_aside: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let area = div()
            // E2E が枠を読む（Electron 版の #main）
            .id("main")
            .flex_1()
            .min_w(px(0.))
            .h_full()
            .flex()
            .when(shape::current().pane_frame, |d| {
                d.px(px(PANES_PX)).bg(theme::bar_bg())
            });
        // サイドバーの仕切りは、本文の場所の左端に重ねる（サイドバーと本文の両方の上に描くため、本文の後に置く）
        let area = area.relative();
        let splitter = self.render_side_splitter(cx);
        let active = self.render_pane(
            self.doc.as_ref(),
            &self.tabs,
            false,
            focus_aside,
            window,
            cx,
        );
        // 共有モード中は、操作中のペインだけを出す（もう一方に、範囲の外のメモが出ていることがある）
        let Some(other) = self.other.as_ref().filter(|_| !crate::share::is_sharing()) else {
            return area.child(active).children(splitter).into_any_element();
        };
        let other = self.render_pane(
            other.doc.as_ref(),
            &other.tabs,
            true,
            focus_aside,
            window,
            cx,
        );
        let (left, right) = if self.active_left {
            (active, other)
        } else {
            (other, active)
        };
        let ratio = self.pane_ratio.unwrap_or(0.5);
        // 仕切り: 幅 6px を左右のペインに 3px ずつ重ねる（並びの幅を取らない。shapes.css 174 行の #pane-divider）。
        // 線は真ん中の 2px（175 行）で、マウスを乗せると強調色。ドラッグで幅を変え、ダブルクリックで半分ずつに戻す（panes.js と同じ）
        const GROUP: &str = "pane-divider";
        let divider = div()
            .id("pane-divider")
            .group(GROUP)
            .absolute()
            .top_0()
            .bottom_0()
            .left(gpui::relative(ratio))
            .ml(px(-3.))
            .w(px(6.))
            .cursor(gpui::CursorStyle::ResizeColumn)
            .tooltip(tip(tr(
                "ドラッグで幅を変更（ダブルクリックで半分ずつに戻す）",
            )))
            .child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(px(2.))
                    .right(px(2.))
                    .bg(divider_color())
                    .group_hover(GROUP, |s| s.bg(divider_hover_color())),
            )
            .on_drag(DraggedDivider, |_, _, _, cx| cx.new(|_| DraggedDivider))
            .on_click(cx.listener(|this, e: &gpui::ClickEvent, _, cx| {
                if e.click_count() == 2 {
                    this.pane_ratio = None;
                    this.save_ui(cx);
                    cx.notify();
                }
            }));
        area.child(
            div()
                .id("panes")
                .relative()
                .size_full()
                .flex()
                .on_drag_move(cx.listener(
                    |this, e: &gpui::DragMoveEvent<DraggedDivider>, _, cx| {
                        let b = e.bounds;
                        let r = f32::from(e.event.position.x - b.left()) / f32::from(b.size.width);
                        this.pane_ratio = Some(crate::ui_state::clamp_ratio(r));
                        cx.notify();
                    },
                ))
                .on_drop(cx.listener(|this, _: &DraggedDivider, _, cx| this.save_ui(cx)))
                .child(
                    div()
                        .h_full()
                        .min_w(px(0.))
                        .flex_none()
                        .w(gpui::relative(ratio))
                        .flex()
                        .child(left),
                )
                .child(div().h_full().min_w(px(0.)).flex_1().flex().child(right))
                // ペインの上に重ねるので、ペインの後に描く
                .child(divider),
        )
        .children(splitter)
        .into_any_element()
    }

    /// タブを落とした: 同じペインなら並べ替え、もう一方のペインなら移して開く。
    /// `left` は落としたペインが左か、`before` は落としたタブ（その前に入れる。None なら最後）
    pub(super) fn drop_tab(
        &mut self,
        editor: Entity<Editor>,
        left: bool,
        before: Option<Entity<Editor>>,
        cx: &mut Context<Self>,
    ) {
        let has =
            |tabs: &crate::tabs::Tabs<Entity<Editor>>| tabs.items().iter().any(|t| t.id == editor);
        let to_active = self.other.is_none() || left == self.active_left;
        let in_active = has(&self.tabs);
        let in_other = self.other.as_ref().is_some_and(|o| has(&o.tabs));
        match (to_active, in_active, in_other) {
            (true, true, _) => self.tabs.move_before(&editor, before.as_ref()),
            (false, _, true) => {
                if let Some(o) = self.other.as_mut() {
                    o.tabs.move_before(&editor, before.as_ref());
                }
            }
            (true, false, true) | (false, true, false) => {
                if !to_active {
                    self.switch_pane(cx);
                }
                let pinned = self.take_from_other(&editor, cx);
                self.tabs
                    .insert_before(editor.clone(), pinned, before.as_ref());
                self.activate_tab(editor, cx);
                self.focus_doc = true;
            }
            _ => return,
        }
        self.save_ui(cx);
        cx.notify();
    }

    /// もう一方のペインからタブを外す。外したタブを出していたら残りのタブを出し、タブが無くなれば分割を閉じる。
    /// 戻り値は、外したタブがピン留めだったか
    fn take_from_other(&mut self, editor: &Entity<Editor>, cx: &mut Context<Self>) -> bool {
        let Some(other) = self.other.as_mut() else {
            return false;
        };
        let pinned = other.tabs.is_pinned(editor);
        let shown = other.doc.as_ref().is_some_and(|d| &d.editor == editor);
        let next = other.tabs.close(editor);
        if other.tabs.items().is_empty() {
            self.other = None;
            self.active_left = true;
            return pinned;
        }
        if shown {
            other.doc = None;
            if let Some(next) = next.or_else(|| other.tabs.active().cloned()) {
                self.switch_pane(cx);
                self.activate_tab(next, cx);
                self.switch_pane(cx);
            }
        }
        pinned
    }

    /// メモのタブがもう一方のペインにあれば Some(true)、今のペインにあれば Some(false)
    pub(super) fn pane_of_file(&self, file: &str, cx: &App) -> Option<bool> {
        let has = |tabs: &crate::tabs::Tabs<Entity<Editor>>| {
            tabs.items().iter().any(|t| t.id.read(cx).file == file)
        };
        if has(&self.tabs) {
            Some(false)
        } else if self.other.as_ref().is_some_and(|p| has(&p.tabs)) {
            Some(true)
        } else {
            None
        }
    }

    /// 読み直した後: もう一方のペインのメモを、新しい番号で開き直す（番号は読み直しで変わるため）
    pub(super) fn refresh_other_pane(&mut self, cx: &mut Context<Self>) {
        let _span = crate::jank::span("読み直し: もう一方のペイン");
        // 共有モード中は、もう一方のペインを出さないので開き直さない（範囲の外のメモだと開けない）。終えたときに開き直す
        if crate::share::is_sharing() {
            return;
        }
        let Some(file) = self
            .other
            .as_ref()
            .and_then(|p| p.doc.as_ref())
            .map(|d| d.editor.read(cx).file.clone())
        else {
            return;
        };
        let Some(idx) = self.vault.as_ref().and_then(|v| v.find(&file)) else {
            // ファイルが無くなった: 新しいメモ扱いで残す（保存すれば作り直せる）
            if let Some(d) = self.other.as_mut().and_then(|p| p.doc.as_mut()) {
                d.memo = None;
            }
            return;
        };
        let navigating = std::mem::replace(&mut self.navigating, true);
        let focus = self.focus_doc;
        self.switch_pane(cx);
        self.open_memo(idx, Jump::Keep, cx);
        self.switch_pane(cx);
        self.navigating = navigating;
        self.focus_doc = focus;
    }

    /// タブの段の物を押したときに、`left` の側のペインを操作中にする聞き手（render_tabs）
    fn to_side(
        left: bool,
        cx: &Context<Self>,
    ) -> impl Fn(&gpui::MouseDownEvent, &mut Window, &mut App) + 'static {
        cx.listener(move |this, _: &gpui::MouseDownEvent, _, cx| this.set_active_pane(left, cx))
    }

    /// `left` の側のペインを操作中にする（分割していない・もうその側なら何もしない。何回呼んでも同じ）
    pub(super) fn set_active_pane(&mut self, left: bool, cx: &mut Context<Self>) {
        if self.other.is_some() && self.active_left != left {
            self.switch_pane(cx);
        }
    }

    /// 操作するペインを入れ替える
    pub(super) fn switch_pane(&mut self, cx: &mut Context<Self>) {
        let Some(other) = &mut self.other else {
            return;
        };
        std::mem::swap(&mut self.doc, &mut other.doc);
        std::mem::swap(&mut self.tabs, &mut other.tabs);
        self.active_left = !self.active_left;
        cx.notify();
    }

    /// Ctrl+\: 今のタブを右に分けて開く（分割していれば、今のタブをもう一方のペインへ移す）
    pub(super) fn split_right(&mut self, _: &SplitRight, _: &mut Window, cx: &mut Context<Self>) {
        self.split_tab(false, cx);
    }

    /// 今のタブを新しいペイン（`left` なら左、でなければ右）へ分けて開く（タブの右クリックの「右に分割して移動」「左に分割して移動」）
    pub(super) fn split_tab(&mut self, left: bool, cx: &mut Context<Self>) {
        // タブが 1 つ以下なら、最後のタブは移さず、右に空のペインを作るだけ（Electron 版の panes.js splitWith）
        if self.other.is_none() && self.tabs.items().len() < 2 {
            self.split_empty_right(cx);
            return;
        }
        let Some(editor) = self.tabs.active().cloned() else {
            return;
        };
        let moving = self.doc.take();
        // 今のペインから外し、残ったタブがあれば隣を開く
        let next = self.tabs.close(&editor);
        if let Some(next) = next {
            self.activate_tab(next, cx);
        }
        let rest = Pane {
            doc: self.doc.take(),
            tabs: std::mem::take(&mut self.tabs),
        };
        match self.other.take() {
            // まだ分割していない: 新しいペイン（操作するのはこちら）を `left` の側に、今のペインを反対の側に置く
            None => {
                self.other = Some(rest);
                self.active_left = left;
            }
            // 分割している: もう一方のペインへ移る
            Some(other) => {
                self.doc = other.doc;
                self.tabs = other.tabs;
                self.other = (!rest.tabs.items().is_empty()).then_some(rest);
                self.active_left = !self.active_left;
            }
        }
        self.tabs.open(editor.clone(), false);
        self.doc = moving;
        self.focus_doc = true;
        self.save_ui(cx);
        cx.notify();
    }

    /// 今のペインを左に残し、右にタブの無いペインを作って、そちらを操作する
    fn split_empty_right(&mut self, cx: &mut Context<Self>) {
        self.other = Some(Pane {
            doc: self.doc.take(),
            tabs: std::mem::take(&mut self.tabs),
        });
        self.active_left = false;
        self.focus_doc = true;
        self.save_ui(cx);
        cx.notify();
    }

    /// Ctrl+Alt+← / →: 左右のペインへ移る
    pub(super) fn focus_pane(&mut self, left: bool, cx: &mut Context<Self>) {
        match pane_move(
            self.other.is_some(),
            self.active_left,
            left,
            crate::share::is_sharing(),
        ) {
            PaneMove::Move => {
                self.switch_pane(cx);
                self.focus_doc = true;
            }
            PaneMove::Refuse(text) => {
                self.notify(text.into());
                cx.notify();
            }
            PaneMove::Stay => {}
        }
    }

    /// 今のペインのタブが無くなったら、分割を閉じてもう一方のペインだけにする
    pub(super) fn close_empty_pane(&mut self, cx: &mut Context<Self>) {
        if self.tabs.items().is_empty()
            && let Some(other) = self.other.take()
        {
            self.doc = other.doc;
            self.tabs = other.tabs;
            self.active_left = true;
            self.focus_doc = true;
            cx.notify();
        }
    }

    // ---------- 履歴 ----------
}

/// 本文の倍率（100% 以外のときだけ。クリックで 100% に戻す。Electron 版の zoom.js の renderZoomBadge）
/// `zoom` は（今の倍率, 既定の倍率）。既定（ふだんは 100%、共有モード中は 150%）と違うときだけ出す（zoom.js 43〜52 行）
fn zoom_badge(zoom: (f32, f32), cx: &mut Context<JadeApp>) -> Option<Div> {
    let (zoom, default) = zoom;
    let pct = (zoom * 100.0).round();
    (pct != (default * 100.0).round()).then(|| {
        div().child(
            div()
                .id("zoom-badge")
                .cursor_pointer()
                .text_color(theme::link())
                .tooltip(crate::tooltip::tip(tr(
                    "本文の倍率（クリックで 100% に戻す。Ctrl+0 でも）",
                )))
                .child(format!("{pct}%"))
                .on_click(cx.listener(|this, _, _, cx| this.set_zoom(this.default_zoom(), cx))),
        )
    })
}

/// 右下の表示（Electron 版の .e-status）: 保存の状態と、倍率（100% 以外のとき）と、文字数・行数（選んでいれば選んだ文字数も）。
/// ペインの右下に重ねて置く。設定「状態の帯」がオンなら、ペインの下の端の帯にする（render_status_bar）。
/// 画像のファイルのタブには出さない
fn render_doc_footer(
    doc: &OpenDoc,
    // （今の倍率, 既定の倍率）
    zoom: (f32, f32),
    memo_status: Option<Status>,
    cx: &mut Context<JadeApp>,
) -> Option<AnyElement> {
    use crate::doc_stats::{Tone, save_status};
    let e = doc.editor.read(cx);
    if e.is_image_tab() {
        return None;
    }
    let (chars, lines, selected) = e.doc_stats();
    let status = save_status(e.is_new, e.is_dirty(), e.last_save.as_ref());
    // マウスを乗せたときの説明（savestatus.js 35〜39 行の title）
    let status_tip =
        crate::doc_stats::save_status_tip(e.is_new, e.is_dirty(), e.last_save.as_ref());
    if crate::prefs::status_bar() {
        let locked = e.is_locked();
        let pairs = block_pairs(memo_status, &e.list_state());
        return Some(render_status_bar(
            locked,
            status,
            status_tip,
            zoom_badge(zoom, cx),
            stats_view(chars, lines, selected, pairs.hide_lines),
            pairs,
        ));
    }
    // 閲覧専用のタブは「閲覧専用 ・ 状態」にする（帯では添えない。帯の左端の札に出す）
    let (status, status_tip) = crate::doc_stats::with_lock(status, status_tip, e.is_locked());
    // 中身は style.css 459・462〜464 行（未保存はリンクの色、閲覧専用だけなら強調色、失敗は危険の色、ほかは補助の文字の色）
    let items = status
        .map(|(text, tone)| {
            div().child(
                div()
                    .id("save-status")
                    .text_color(match tone {
                        Tone::Saved => theme::muted().into(),
                        Tone::Dirty => theme::link(),
                        Tone::Error => theme::error().into(),
                        Tone::Locked => theme::accent_text().into(),
                    })
                    .when_some(status_tip, |d, t| d.tooltip(tip(t)))
                    .child(text),
            )
        })
        .into_iter()
        .chain(zoom_badge(zoom, cx))
        .chain([stats_view(chars, lines, selected, false)]);
    let bar = div()
        .absolute()
        .flex()
        .items_center()
        .gap(px(12.))
        .text_size(style::fs_xs())
        .text_color(theme::muted());
    let bar = match shape::current().tab {
        // 窓枠: 枠の下の線の上に、右から 14px で乗せる。後ろに、線を切る地（上の半分が本文の地、下の半分がバーの色）を敷く
        // （shapes.css 30・31・208 行。帯の高さは --st-h で、上下 4px は塗らない）
        TabLook::Outline => bar
            .bottom_0()
            .right(px(PANE_MX + 1. + 14.))
            .h(style::fs_calc(shape::STATUS_BAR_H))
            .px(px(6.))
            .child(line_cut(4., theme::ground(), theme::bar_bg())),
        // ブロック: 右下の角に、面の色の札。左の端を斜めに切る（shapes.css 565・566 行）
        TabLook::Fill => bar
            .bottom_0()
            .right_0()
            .h(style::fs_calc(shape::STATUS_BAR_H))
            .pl(px(6.))
            .pr(px(10.))
            .bg(shape::blk())
            .child(cut_start(shape::blk())),
        // 帳面: 右下から 14px・6px に、罫の小さな箱で、等幅の字（style.css 459 行、themes.css 370 行）
        TabLook::Ledger => bar
            .bottom(px(6.))
            .right(px(14.))
            .px(px(8.))
            .py(px(1.))
            .rounded(shape::radius())
            .border_1()
            .border_color(theme::line_soft())
            .bg(theme::tint(theme::bg(), 85.))
            .font_mono(),
    };
    // id は E2E が右下の札を測るため（tools/e2e。Electron 版の .e-status）
    Some(bar.id("e-status").children(items).into_any_element())
}

/// 状態の帯が編集欄の中に入る高さ（帯を出さないなら None）。帯はペインの下の端に置くので、
/// 窓枠は枠の下の線より上の分（帯の半分）、ほかの形は帯の高さそのもの
fn status_bar_room(doc: &OpenDoc, cx: &App) -> Option<Pixels> {
    if !crate::prefs::status_bar() || doc.editor.read(cx).is_image_tab() {
        return None;
    }
    // 帳面は上の子持ち罫の分だけ高い（ledger.rs）
    let h = style::fs_calc(shape::STATUS_BAR_H) + crate::ledger::status_bar_extra();
    Some(if shape::current().pane_frame {
        h / 2. + px(0.5)
    } else {
        h
    })
}

/// 状態の帯（設定「状態の帯」。Electron 版の :root[data-status-bar] .e-status。style.css 474〜489 行）:
/// ペインの下の端の帯の、左に編集できるか（編集・閲覧専用）と保存の状態（無ければ「保存済み」）、右に倍率と文字数・行数。
/// 窓枠は枠の下の線の上に、項目ごとに線を切る地を敷いて乗せる（shapes.css 209〜211 行）。
/// ブロックは、左の札を強調色のベタ塗り（閲覧専用は注意の色）、右の札を面の色にし、端を斜めに切る（shapes.css 568〜580 行）
fn render_status_bar(
    locked: bool,
    status: Option<(String, crate::doc_stats::Tone)>,
    status_tip: Option<String>,
    zoom: Option<Div>,
    stats: Div,
    pairs: BarPairs,
) -> AnyElement {
    use crate::doc_stats::Tone;
    let look = shape::current().tab;
    let (text, tone) = status.unwrap_or_else(|| (tr("保存済み").into(), Tone::Saved));
    let save = div()
        .relative()
        .flex_shrink()
        .min_w(px(0.))
        .truncate()
        .text_color(match tone {
            Tone::Saved => theme::muted().into(),
            Tone::Dirty => theme::link(),
            Tone::Error => theme::error().into(),
            Tone::Locked => theme::accent_text().into(),
        })
        .child(crate::ellipsis::ellipsis(text))
        .child(
            // 吹き出しは、文字の上に重ねた透明の箱で受ける（帯の項目は Div のまま並べるため）
            div()
                .id("save-status")
                .absolute()
                .inset_0()
                .when_some(status_tip, |d, t| d.tooltip(tip(t))),
        );
    let mode_text = if locked {
        tr("閲覧専用")
    } else {
        tr("編集")
    };
    let h = style::fs_calc(shape::STATUS_BAR_H);
    // 窓枠: 項目ごとに、枠の下の線を切る地（上の半分が本文の地、下の半分がバーの色）を敷く
    let on_line = |d: Div| {
        div()
            .relative()
            .flex()
            .items_center()
            .h_full()
            .px(px(8.))
            .child(line_cut(4., theme::ground(), theme::bar_bg()))
            .child(d.relative())
    };
    let bar = div()
        .absolute()
        .bottom_0()
        .flex()
        .items_center()
        .h(h)
        .whitespace_nowrap()
        .overflow_hidden()
        .text_size(style::fs_xs())
        .text_color(theme::muted());
    let bar = match look {
        TabLook::Outline => bar
            .left(px(PANE_MX + 1. + 12.))
            .right(px(PANE_MX + 1. + 12.))
            .child(
                on_line(
                    div()
                        .text_color(if locked {
                            theme::accent_text()
                        } else {
                            theme::text()
                        })
                        .child(mode_text),
                )
                .id("e-mode"),
            )
            .child(on_line(save).flex_shrink().min_w(px(0.)).id("e-save"))
            .child(div().flex_1())
            .children(zoom.map(|z| on_line(z).id("e-zoom")))
            .child(on_line(stats).id("e-count")),
        TabLook::Fill => {
            let mode_fill = if locked {
                shape::warn_fill()
            } else {
                shape::accent_fill()
            };
            bar.left_0()
                .right_0()
                .bg(theme::bar_bg())
                .child(
                    div()
                        .flex()
                        .h_full()
                        .child(
                            div()
                                // id は E2E が札の色を測るため（tools/e2e。Electron 版の .e-mode）
                                .id("e-mode")
                                .flex()
                                .items_center()
                                .pl(px(10.))
                                .pr(px(8.))
                                .bg(mode_fill)
                                .text_color(theme::on_accent())
                                .font_weight(FontWeight::BOLD)
                                .child(mode_text)
                                .id("e-mode"),
                        )
                        .child(shape::cut_end(mode_fill)),
                )
                .child(save.px(px(8.)).id("e-save"))
                .child(div().flex_1())
                .children(zoom.map(|z| z.px(px(8.)).id("e-zoom")))
                .children(pairs.st)
                // 帯の文字数の札は左の余白なし（四角を切り口に付ける。shapes.css 597 行）
                .child(
                    div()
                        // id は E2E が文字数の組を測るため（tools/e2e。Electron 版の .e-count）
                        .id("e-count")
                        .relative()
                        .flex()
                        .items_center()
                        .h_full()
                        .ml(px(shape::CUT))
                        .pr(px(10.))
                        .bg(shape::blk())
                        .child(cut_start(shape::blk()))
                        .child(stats.id("e-count")),
                )
                .children(pairs.pct)
        }
        // 帳面は子持ち罫・項目の間の罫・編と閲の角印（ledger.rs）
        TabLook::Ledger => crate::ledger::status_bar(bar, locked, mode_text, save, zoom, stats),
    };
    // 帯と中の項目の id（e-status・e-mode・e-save・e-zoom・e-count）は、E2E が枠を読むため（Electron 版の .e-status の中の要素）
    bar.id("e-status").into_any_element()
}

/// 文字数・行数（選んでいれば選んだ文字数も）。組の間は全角の空白の幅。
/// ブロックは、組ごとに強調色の四角いアイコンを前に付ける（docstats.js の pair、shapes.css 583〜589 行）
/// `hide_lines`: 狭い帯では行数を省く（shapes.css 608 行）
fn stats_view(chars: usize, lines: usize, selected: usize, hide_lines: bool) -> Div {
    use crate::doc_stats::{Stat, stats_parts, stats_text};
    if !shape::is_block() {
        return div().child(stats_text(chars, lines, selected));
    }
    div().flex().h_full().gap(style::fs_xs()).children(
        stats_parts(chars, lines, selected)
            .into_iter()
            .filter(|(kind, _)| !(hide_lines && matches!(kind, Stat::Lines)))
            .map(|(kind, text)| {
                let name = match kind {
                    Stat::Selected => Icon::CheckSquare,
                    Stat::Chars => Icon::Edit,
                    Stat::Lines => Icon::List,
                };
                div()
                    .flex()
                    .items_center()
                    .h_full()
                    .gap(px(6.))
                    .child(shape::bar_square(
                        shape::accent_fill(),
                        theme::on_accent(),
                        name,
                    ))
                    .child(text)
            }),
    )
}

/// ブロックの状態の帯にだけ出す、メモのステータスの組と本文の位置の組（ほかの形は空）
struct BarPairs {
    st: Option<Div>,
    pct: Option<Div>,
    /// 編集画面が 400px 以下: 行数を省く
    hide_lines: bool,
}

/// 組は面の札に並べ、組の間は帯の地のすき間（tagfield.js の renderBarStatus、docstats.js の renderPos。
/// shapes.css 583〜608 行）。編集画面が 680px 以下なら、位置を省き、ステータスは四角だけにする
fn block_pairs(status: Option<Status>, list: &gpui::ListState) -> BarPairs {
    if !shape::is_block() {
        return BarPairs {
            st: None,
            pct: None,
            hide_lines: false,
        };
    }
    let fit = BarFit::of(f32::from(list.viewport_bounds().size.width));
    let pair = |sq: Div, text: Option<String>| {
        div()
            .flex()
            .items_center()
            .h_full()
            .gap(px(6.))
            .ml(px(6.))
            .when(text.is_some(), |d| d.pr(px(10.)))
            .bg(shape::blk())
            .child(sq)
            .children(text)
    };
    let st = status.map(|s| {
        // 保留は注意の色、完了・中止は面の札の色（shapes.css 590・591 行）
        let (bg, fg) = match s {
            Status::Active => (shape::accent_fill(), theme::on_accent()),
            Status::OnHold => (shape::warn_fill(), theme::on_accent()),
            Status::Done | Status::Dropped => (shape::blk(), theme::muted()),
        };
        let label = fit.status_name.then(|| s.display().to_owned());
        pair(shape::bar_square(bg, fg, status_icon(s)), label)
    });
    let (_, max, top) = crate::scrollbar::list_metrics(list);
    let pct = crate::doc_stats::scroll_position(top, max)
        .filter(|_| fit.pos)
        .map(|text| {
            pair(
                shape::bar_square(shape::accent_fill(), theme::on_accent(), Icon::Eye),
                Some(text),
            )
        });
    BarPairs {
        st,
        pct,
        hide_lines: !fit.lines,
    }
}

/// 状態の帯の幅に合わせて出すもの（shapes.css 600〜608 行のコンテナークエリ）。
/// 編集画面が 680px 以下なら位置とステータスの名前を、400px 以下なら行数も省く
#[derive(Debug, PartialEq)]
struct BarFit {
    pos: bool,
    status_name: bool,
    lines: bool,
}

impl BarFit {
    fn of(width: f32) -> Self {
        // 測る前（最初の描画）は幅 0 なので、広いものとして扱う
        let wider = |max: f32| width <= 0. || width > max;
        Self {
            pos: wider(680.),
            status_name: wider(680.),
            lines: wider(400.),
        }
    }
}

/// タブの段の高さ（どの形も。Electron 版の窓枠は 28px の帯の真ん中を編集欄の枠の上の線に重ねる。shapes.css 186 行。わざと違える）。サイドバーの頭の行と同じ（窓枠の本文の枠の上の線が、タブの段の下＝サイドバーの検索の欄の上の端を通る。
///   2026-12-02 のユーザーの決め「検索窓の上部線と高さを一致」。片方だけ動いてずれないように、同じ値から出す）
const TOPBAR_H: f32 = super::titlebar::SIDE_HEAD_H;
/// 窓枠: 編集欄の枠とタブの帯の、ペインの左右の端からの離れ（shapes.css 153・186 行の margin）
const PANE_MX: f32 = 4.;
/// 窓枠: ペインの並びの左右の余白（shapes.css 152 行）。ペインの離れと合わせて、枠は窓の端・隣の枠から 8px
const PANES_PX: f32 = 4.;

/// タブに出す名前（Electron 版 nav.js 193〜202 行の tabTitle）。`typed` は題の欄の文字、`untitled` は保存前のメモの通し番号
pub(super) fn tab_title(file: &str, typed: &str, untitled: usize) -> String {
    match (file.rsplit('/').next(), typed.trim()) {
        // ヘルプの file は鍵（editor::HELP_KEY）なので、名前は訳を引く（英語の画面で「ヘルプ」のままにしない）
        _ if super::help::is_help(file) => crate::i18n::tr(crate::editor::HELP_KEY).to_owned(),
        // 保存したメモはファイルの名前、画像はファイル名（拡張子付き）
        (Some(n), _) if !n.is_empty() => n.trim_end_matches(".md").to_owned(),
        (_, "") => tf!("無題 {untitled}", untitled = untitled),
        (_, t) => t.to_owned(),
    }
}

/// メモのタブなら、入っているフォルダの仮想パス（ルートの直下でも、ルート名が入る）。保存前のメモ・画像・ヘルプは None
fn memo_folder(file: &str) -> Option<&str> {
    if !file.ends_with(".md") || super::help::is_help(file) {
        return None;
    }
    Some(file.rsplit_once('/').map_or("", |(dir, _)| dir))
}

/// 同じ名前のタブに添えるフォルダ名（nav.js 165〜182 行の tabHints。VS Code と同じ考え方）。
/// `tabs` はタブごとの（名前, フォルダの仮想パス）で、メモでないタブは None。
/// 名前が重なるタブだけに、フォルダのパスの末尾から、見分けられる段数までを返す
fn tab_hints(tabs: &[Option<(&str, &str)>]) -> Vec<Option<String>> {
    let mut groups: std::collections::BTreeMap<String, Vec<usize>> = Default::default();
    for (i, t) in tabs.iter().enumerate() {
        if let Some((title, _)) = t {
            groups
                .entry(title.trim().to_lowercase())
                .or_default()
                .push(i);
        }
    }
    let mut hints = vec![None; tabs.len()];
    for group in groups.values().filter(|g| g.len() > 1) {
        let segs: Vec<Vec<&str>> = group
            .iter()
            .filter_map(|&i| tabs[i])
            .map(|(_, dir)| {
                if dir.is_empty() {
                    vec![]
                } else {
                    dir.split('/').collect()
                }
            })
            .collect();
        let max_depth = segs.iter().map(Vec::len).max().unwrap_or(0).max(1);
        let suffix = |s: &[&str], k: usize| {
            if s.is_empty() {
                tr("(フォルダなし)").to_owned()
            } else {
                s[s.len().saturating_sub(k)..].join("/")
            }
        };
        let distinct = |k: usize| {
            segs.iter()
                .map(|s| suffix(s, k))
                .collect::<std::collections::HashSet<_>>()
                .len()
        };
        let mut k = 1;
        while k < max_depth && distinct(k) < group.len() {
            k += 1;
        }
        for (&i, s) in group.iter().zip(&segs) {
            hints[i] = Some(suffix(s, k));
        }
    }
    hints
}

/// 帯の空き所に運んでいるときに、入る線を出すタブ（最後のタブ）。タブの上なら、そのタブの左の線（drag_over）が出る
fn end_drop_mark(over_bar: bool, over_strip: bool, tabs: usize) -> Option<usize> {
    (over_bar && !over_strip)
        .then(|| tabs.checked_sub(1))
        .flatten()
}

/// タブの説明（nav.js の tabHtml の title と同じ文言）: 場所と名前、続けて未保存・閲覧専用・仮開きの印
fn tab_tip(file: &str, dirty: bool, locked: bool, preview: bool) -> String {
    let mut s = match file.strip_suffix(".md").unwrap_or(file) {
        "" => tr("新しいメモ").to_owned(),
        name => name.to_owned(),
    };
    for (on, mark) in [
        (dirty, tr("（未保存）")),
        (locked, tr("（閲覧専用）")),
        (
            preview,
            tr("（仮開き: クリック・編集で開いたままにします）"),
        ),
    ] {
        if on {
            s.push_str(mark);
        }
    }
    s
}

/// 帳面の、分割表示で操作中のペインの選択中のタブの上の線の太さ（themes.css 349 行）
const LEDGER_ACTIVE_MARK_H: f32 = 3.;

/// タブ 1 つの形。`on` は選択中、`other_pane` は操作中でない方のペイン、`split` は分割表示中、`first` は並びの先頭
/// `key` は乗せたときの色の移り変わりで、タブを見分ける名前
fn tab_look(
    d: Stateful<Div>,
    key: String,
    on: bool,
    other_pane: bool,
    split: bool,
    first: bool,
) -> Stateful<Div> {
    match shape::current().tab {
        // 窓枠: 選択中は線で囲んだ小さな箱。操作中のペインは強調色、もう一方は操作していない枠の線（shapes.css 193〜197 行）。
        // Electron 版の線は内側の影で幅を取らないので、線の 1px を左右の余白（9px・4px）から引く。
        // 線の幅で字がずれないよう、選んでいないタブにも透明の線を引く
        TabLook::Outline => {
            let d = d
                .h(px(22.))
                .pl(px(8.))
                .pr(px(3.))
                .gap(px(6.))
                .rounded(shape::radius())
                .border_1();
            match (on, other_pane) {
                (true, false) => d
                    .bg(theme::bar_bg())
                    .text_color(theme::text_strong())
                    .border_color(theme::accent()),
                (true, true) => d
                    .bg(theme::bar_bg())
                    .text_color(theme::text())
                    .border_color(shape::fr_rest()),
                // 乗せたときの色は 0.09 秒かけて移す（設定「動き」。motion.css の .tab）
                _ => crate::motion::hover_bg(
                    d.border_color(gpui::transparent_black())
                        .text_color(theme::muted()),
                    key,
                    theme::hover_bg(),
                ),
            }
        }
        // ブロック: 選択中は強調色のベタ塗りに太字。もう一方のペインは本文とバーの間の色（559・563 行）
        TabLook::Fill => {
            let d = d.h_full().pl(px(18.)).pr(px(10.)).gap(px(8.));
            match (on, other_pane) {
                (true, false) => d
                    .bg(shape::accent_fill())
                    .text_color(theme::on_accent())
                    .font_weight(FontWeight::BOLD),
                (true, true) => d.bg(shape::tab_off_fill()).text_color(theme::text()),
                _ => crate::motion::hover_bg(d.text_color(theme::muted()), key, theme::hover_bg()),
            }
        }
        // 帳面: 1px の罫の箱を、隣と罫を重ねて並べる。ほかは薄い灰、選択中は紙の色で 4px 高く、下の罫を開ける（themes.css 336〜339 行）。
        //   Electron 版は左の罫を -1px ずらして隣と重ねるが、横にスクロールする並びの中で負の余白を付けると、タブが見えなくなった。
        //   そこで、左の罫は先頭のタブだけが引き、ほかは右の罫を隣との境にする（見た目は同じ 1 本）。
        //   左の余白は 0（番号の箱が端に付く。themes.css 336 行）。高さは帯いっぱい（並びの上の余白 4px の下から）
        TabLook::Ledger => {
            let d = d
                .h_full()
                .pr(px(10.))
                .gap(px(8.))
                .border_t_1()
                .border_r_1()
                .border_b_1()
                .when(first, |d| d.border_l_1())
                .border_color(theme::border());
            if on {
                d.border_b_0()
                    .bg(theme::bg())
                    .text_color(theme::text_strong())
                    // 分割表示では、操作中のペインの選択中のタブの上に強調色の線を引く（themes.css 349 行の inset 0 3px 0）。
                    // 下線を引かないので、これが無いと両方のペインの選択中のタブが同じ見た目になる
                    .when(split && !other_pane, |d| {
                        d.relative().child(
                            div()
                                .absolute()
                                .top_0()
                                .left_0()
                                .right_0()
                                .h(px(LEDGER_ACTIVE_MARK_H))
                                .bg(theme::accent()),
                        )
                    })
            } else {
                d.mt(px(4.))
                    .bg(theme::hover_bg())
                    .text_color(theme::muted())
            }
        }
    }
}

/// タブの閉じるボタン（style.css 362〜372 行）。ピン留めはピン（押すと外す）、未保存は点（マウスを乗せると閉じる・ピンに戻る）。
/// `on_fill` はブロックの強調色のタブの上（地を白く混ぜ、文字の色のまま。shapes.css 562 行）
fn tab_close_button(pinned: bool, dirty: bool, on_fill: bool) -> Div {
    const GROUP: &str = "tab-x";
    div()
        .group(GROUP)
        .relative()
        .flex_none()
        .p(px(1.))
        .rounded(shape::radius())
        .opacity(if dirty {
            1.
        } else if pinned {
            0.9
        } else {
            0.7
        })
        .hover(move |s| {
            let s = s.opacity(1.);
            if on_fill {
                s.bg(theme::tint(theme::on_accent(), 20.))
            } else {
                s.bg(theme::hover_bg()).text_color(if pinned {
                    theme::accent_text()
                } else {
                    theme::error()
                })
            }
        })
        .child(
            icon(if pinned { Icon::Pin } else { Icon::X }, 14.).when(dirty, |d| {
                d.opacity(0.).group_hover(GROUP, |s| s.opacity(1.))
            }),
        )
        .when(dirty, |d| {
            d.child(
                icon(Icon::Dot, 14.)
                    .absolute()
                    .top(px(1.))
                    .left(px(1.))
                    .group_hover(GROUP, |s| s.opacity(0.)),
            )
        })
}

/// タブの帯の上のボタン（＋・閲覧専用・分割を閉じる。style.css 53・54 行の .iconbtn）。
/// 窓枠は 22px の箱で、後ろに線を切る地を敷き、マウスを乗せたときだけ箱いっぱいを塗る（shapes.css 201・202 行）
fn topbar_button(id: (&'static str, usize), name: Icon, look: TabLook) -> Stateful<Div> {
    topbar_button_el(
        id,
        icon(name, 16.),
        look,
        name == Icon::Lock || name == Icon::LockOpen,
    )
}

/// 帯のボタンの幅（topbar_button の外の余白も入れる）。`lock` は閲覧専用の切り替え（外の余白が狭い）
fn topbar_button_w(look: TabLook, lock: bool) -> f32 {
    match look {
        TabLook::Outline => 16. + 5. * 2.,
        _ => 16. + 6. * 2. + if lock { 2. } else { 4. } * 2.,
    }
}

/// たたまずに並べるとき、タブの並びに残す幅（タブ 1 枚分の目安。まだ測っていないときだけ使う）
const TAB_ROOM: f32 = 120.;

/// 帯が足りないときにも、タブの並びに残す幅（選んだタブ 1 枚。タブを全部並べてもそれより狭ければ、全部の幅）。
///   `strip` は前のコマの（タブの並びの中身の幅, 選んだタブの幅）。まだ測っていなければ TAB_ROOM
fn strip_keep(strip: (f32, f32)) -> f32 {
    let (content, active) = strip;
    match (content > 0., active > 0.) {
        (true, true) => content.min(active),
        (true, false) => content.min(TAB_ROOM),
        _ => TAB_ROOM,
    }
}

/// タブの並びと空き（掴み代）の下限（3 段の縮み方の ①・②。top_row_folds が ③）。`avail` は帯の中の幅から＋と道具の組を引いた幅、
///   `keep` は並びに残す幅（strip_keep）。並びは keep まで、空きは SPACER_MIN まで縮む。たたんだ後もまだ入らないほど狭いときは、
///   空きが 0 まで、並びが 0 まで縮み、道具（閲覧専用の鍵の印）は切れない
fn fold_mins(avail: f32, keep: f32) -> (f32, f32) {
    let strip_min = keep.min((avail - SPACER_MIN).max(0.));
    let spacer_min = SPACER_MIN.min((avail - strip_min).max(0.));
    (strip_min, spacer_min)
}

/// 帯の道具の組の幅（`lock` は閲覧専用の切り替え・鍵の印の数、`other` は分割を閉じる・「…」の数）
fn tools_w(look: TabLook, lock: usize, other: usize) -> f32 {
    let n = lock + other;
    let gaps = n.saturating_sub(1) as f32 * TOOLS_GAP;
    lock as f32 * topbar_button_w(look, true) + other as f32 * topbar_button_w(look, false) + gaps
}
/// 右端の道具の間
const TOOLS_GAP: f32 = 4.;

/// たたんだ「…」の絵（Electron 版の絵の一覧に無いので、16px の枠に 3 つの点を描く）
fn more_dots() -> Div {
    div()
        .size(px(16.))
        .flex()
        .items_center()
        .justify_center()
        .gap(px(2.))
        .children((0..3).map(|_| div().size(px(3.)).rounded_full().bg(theme::muted())))
}

/// 帯のボタンの形（中身は `content`）。`narrow` は外の余白を狭くする（閲覧専用の切り替え。style.css 327 行）
fn topbar_button_el(
    id: (&'static str, usize),
    content: impl IntoElement,
    look: TabLook,
    narrow: bool,
) -> Stateful<Div> {
    const GROUP: &str = "topbar-btn";
    let d = div()
        .id(id)
        .group(GROUP)
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .cursor_pointer()
        .text_color(theme::muted())
        .hover(|s| s.bg(theme::hover_bg()).text_color(theme::text()));
    match look {
        TabLook::Outline => d
            .h(px(22.))
            .px(px(5.))
            .rounded(shape::radius())
            .child(content),
        // 帯の右端の 3 つの余白（style.css 323・327・184 行。＋と分割を閉じるは左右 4px、閲覧専用は 2px）
        _ => d
            .mx(px(if narrow { 2. } else { 4. }))
            .px(px(6.))
            .py(px(4.))
            .rounded(shape::radius())
            .child(content),
    }
}

/// 窓枠: 枠の線を切る地（shapes.css 166〜168 行の --fr-cut-top・--fr-cut-bottom）。置いた箱の上下 `inset` px を空けた帯で、
/// 上の半分を `upper`、下の半分を `lower` で塗る（帯の真ん中が枠の線の位置）
fn line_cut(inset: f32, upper: gpui::Rgba, lower: gpui::Rgba) -> Div {
    div()
        .absolute()
        .top(px(inset))
        .bottom(px(inset))
        .left_0()
        .right_0()
        .flex()
        .flex_col()
        .child(div().flex_1().bg(upper))
        .child(div().flex_1().bg(lower))
}

/// ブロック: 札の左の、斜めの切り口（札と同じ色の三角。shapes.css 566 行の clip-path: polygon(calc(100% - 1px) 0, 100% 0, 100% 100%, 0 100%)）。
/// 札の左の外に、1px 重ねて置く
fn cut_start(color: gpui::Rgba) -> impl IntoElement {
    gpui::canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let o = bounds.origin;
            let (w, h) = (bounds.size.width, bounds.size.height);
            let mut b = gpui::PathBuilder::fill();
            b.add_polygon(
                &[
                    gpui::point(o.x + w - px(1.), o.y),
                    gpui::point(o.x + w, o.y),
                    gpui::point(o.x + w, o.y + h),
                    gpui::point(o.x, o.y + h),
                ],
                true,
            );
            if let Ok(path) = b.build() {
                window.paint_path(path, color);
            }
        },
    )
    .absolute()
    .top_0()
    .bottom_0()
    .left(px(-shape::CUT))
    .w(px(shape::CUT + 1.))
}

/// 窓枠の本文の枠を強調色にするか（shapes.css 155 行）: 操作中のペインで、フォーカスがサイドバー・情報パネル・
/// パレットの中に無いとき（`body:not(:has(:is(#sidebar, #infopanel, #cmd):focus-within)) .pane.active > .content`）。
/// ほかは操作していない枠の線（--fr-rest）
fn frame_accent(other_pane: bool, focus_aside: bool) -> bool {
    !other_pane && !focus_aside
}

/// スクロールの印を強調色にするか（shapes.css 170・171 行）: 枠と同じく操作中のペインでフォーカスが脇に無い間（frame_accent）と、
/// マウスを乗せた間・つかんでいる間。ほかは補助の文字の色（shapes.css 169 行の --sub）
fn mark_accent(other_pane: bool, focus_aside: bool, hover: bool, dragging: bool) -> bool {
    frame_accent(other_pane, focus_aside) || hover || dragging
}

impl JadeApp {
    /// フォーカスがサイドバー・情報パネル・パレットの中にあるか（shapes.css 155 行の :focus-within）。
    /// GPUI 版でそこに入るフォーカスは、検索欄・ツリーの名前の欄・パレット（開いている間は入力欄にある）。
    /// 情報パネルには、フォーカスを取る欄が無い
    pub(super) fn focus_aside(&self, window: &Window, cx: &App) -> bool {
        self.quick.is_some()
            || self.search.focus_handle(cx).contains_focused(window, cx)
            || self
                .tree_input
                .as_ref()
                .is_some_and(|t| t.input.focus_handle(cx).contains_focused(window, cx))
    }
}

/// 編集欄（知らせの帯・本文・下の帯）。窓枠では 1px の線の枠で囲み、枠の外はバーの色（shapes.css 151〜155 行）。
/// `accent` なら枠は強調色（frame_accent）、でなければ操作していない枠の線。
/// 枠はタブの段のすぐ下から始まり、枠の上の線は一番上の段の下の端（＝サイドバーの検索の欄の上の端）を通る（2026-12-02 のユーザーの
///   決め。Electron 版は帯の真ん中を枠の上の線に重ね、中身を 12px 下げる。shapes.css 153・186 行。帯を一番上の段へ上げたので、
///   重ねる分の下げは要らない。わざと違える。docs/PARITY.md）
fn pane_frame(body: Div, accent: bool) -> Div {
    // 窓枠でない形（ブロック・帳面）: 本文の欄（タブの帯の下）にだけ本文の地を塗る（themes.css の .content）
    if !shape::current().pane_frame {
        return body.bg(theme::ground());
    }
    body.mx(px(PANE_MX))
        .mb(style::fs_calc(shape::STATUS_BAR_H) / 2. - px(0.5))
        .rounded(shape::radius())
        .border_1()
        .border_color(if accent {
            theme::accent()
        } else {
            shape::fr_rest()
        })
        .bg(theme::ground())
        .overflow_hidden()
}

/// 印の太さと、つかめる幅（shapes.css 168・169 行の 3px と 9px）
const MARK_W: f32 = 3.;
const MARK_HIT_W: f32 = 9.;

/// 印をつかんでいる間の状態（つかんだときの見積もり。ペインごとに、描くたびに引き継ぐ。scrollbar.rs の Grip）
#[derive(Default)]
struct MarkDrag(Option<crate::scrollbar::Grip>);

/// 窓枠の、本文のスクロールの印（Electron 版の scrollmark.js）。枠の右の線の上に、今見えている範囲を太さ 3px で乗せる。
/// 本文の縦の範囲（行の並びの見えている所）を線の長さとし、スクロールしない長さなら出さない。
/// 色は mark_accent（操作中のペインでフォーカスが脇に無い間・マウスを乗せた間・つかんでいる間は強調色、ほかは補助の文字の色）。
/// 印をつかんで動かすとその分だけスクロールし、印の外の線を押すと、押した側へ 1 画面の 9 割スクロールする
fn scroll_mark(list: gpui::ListState, other_pane: bool, focus_aside: bool) -> impl IntoElement {
    gpui::canvas(
        {
            let list = list.clone();
            // 本文の行の並びは枠の中（先に描く兄弟）なので、この時点で今の見えている範囲が分かる
            move |bounds: gpui::Bounds<Pixels>, window: &mut Window, cx: &mut App| {
                let drag = window.use_keyed_state("scroll-mark", cx, |_, _| MarkDrag::default());
                let view = list.viewport_bounds();
                let scrollable =
                    list.max_offset_for_scrollbar().height > px(1.) && view.size.height > px(0.);
                let hitbox = scrollable.then(|| {
                    let hit = gpui::Bounds::new(
                        gpui::point(bounds.left(), view.top()),
                        gpui::size(bounds.size.width, view.size.height),
                    );
                    window.insert_hitbox(hit, gpui::HitboxBehavior::Normal)
                });
                (drag, hitbox)
            }
        },
        move |bounds, (drag, hitbox), window, cx| {
            let Some(hitbox) = hitbox else {
                return;
            };
            let view = list.viewport_bounds();
            // まだ描いていない行も数えて見積もる（scrollbar.rs の list_metrics）
            let (_, max, offset) = crate::scrollbar::list_metrics(&list);
            let (max, offset) = (px(max), px(offset));
            let track = view.size.height;
            // つかんでいる間は、つかんだときの見積もりで描く（動かすたびの見積もりで描くと、印がマウスから跳ぶ。R216）
            let grip = drag.read(cx).0;
            let (top, h) = match grip {
                Some(g) => g.thumb(),
                None => crate::scrollbar::thumb(
                    f32::from(track),
                    f32::from(track),
                    f32::from(max),
                    f32::from(offset),
                    crate::scrollbar::MIN_THUMB,
                ),
            };
            let hit = hitbox.bounds;
            // 本文の I の形のカーソルにしない（scrollmark.js の cursor: default）
            window.set_cursor_style(gpui::CursorStyle::Arrow, &hitbox);
            let thumb_hit = gpui::Bounds::new(
                gpui::point(bounds.left(), view.top() + px(top)),
                gpui::size(bounds.size.width, px(h)),
            );
            let dragging = grip.is_some();
            let hover = hitbox.is_hovered(window);
            let color = if mark_accent(other_pane, focus_aside, hover, dragging) {
                theme::accent()
            } else {
                theme::muted()
            };
            let thumb = gpui::Bounds::new(
                gpui::point(bounds.center().x - px(MARK_W / 2.), thumb_hit.top()),
                gpui::size(px(MARK_W), px(h)),
            );
            window.paint_quad(gpui::fill(thumb, color).corner_radii(px(2.)));

            window.on_mouse_event({
                let (list, drag) = (list.clone(), drag.clone());
                move |e: &MouseDownEvent, phase, window, cx| {
                    if phase != DispatchPhase::Bubble
                        || e.button != MouseButton::Left
                        || !hitbox.is_hovered(window)
                    {
                        return;
                    }
                    cx.stop_propagation();
                    if thumb_hit.contains(&e.position) {
                        let grip = crate::scrollbar::Grip::new(
                            f32::from(e.position.y),
                            f32::from(offset),
                            f32::from(track),
                            h,
                            f32::from(max),
                            crate::scrollbar::list_row(&list),
                        );
                        drag.update(cx, |d, _| d.0 = Some(grip));
                    } else {
                        let dir = if e.position.y < thumb_hit.top() {
                            -1.
                        } else {
                            1.
                        };
                        list.scroll_by(track * 0.9 * dir);
                    }
                    window.refresh();
                }
            });
            window.on_mouse_event({
                let (list, drag) = (list.clone(), drag.clone());
                move |e: &MouseMoveEvent, phase, window, cx| {
                    if phase != DispatchPhase::Bubble {
                        return;
                    }
                    let Some(mut grip) = drag.read(cx).0 else {
                        // 乗せた・外したときに色を変える
                        if hit.contains(&e.position) != hover {
                            window.refresh();
                        }
                        return;
                    };
                    grip.drag(f32::from(e.position.y));
                    crate::scrollbar::list_drag(&list, &grip);
                    drag.update(cx, |d, _| d.0 = Some(grip));
                    window.refresh();
                }
            });
            window.on_mouse_event(move |_: &MouseUpEvent, phase, window, cx| {
                if phase != DispatchPhase::Bubble || drag.read(cx).0.is_none() {
                    return;
                }
                drag.update(cx, |d, _| d.0 = None);
                window.refresh();
            });
        },
    )
    .absolute()
    .top_0()
    .bottom_0()
    // つかめる幅の真ん中を、枠の右の線（ペインの右の端から PANE_MX 内側の 1px）の真ん中にそろえる
    .right(px(PANE_MX + 0.5 - MARK_HIT_W / 2.))
    .w(px(MARK_HIT_W))
}

/// ペインの仕切りの線: 窓枠は枠の間のすき間なので引かない（shapes.css 173 行）。ブロックはバーの色（431 行）、帳面は罫（style.css 175 行）
fn divider_color() -> gpui::Rgba {
    let s = shape::current();
    if s.pane_frame {
        gpui::Rgba::default()
    } else if shape::outer_lines() {
        theme::border()
    } else {
        theme::bar_bg()
    }
}

/// マウスを乗せた仕切りの線: 窓枠は強調色、ほかは強調色を 6 割の濃さで（shapes.css 174 行、style.css 176 行）
fn divider_hover_color() -> gpui::Rgba {
    if shape::current().pane_frame {
        theme::accent()
    } else {
        theme::tint(theme::accent(), 60.)
    }
}

/// 本文の上の、タブを落とす先の面の出し方
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum DropKind {
    /// 分割していない: 左半分・右半分（その側へ分割）
    Halves,
    /// 分割中: ペイン全体（このペインへ移す）
    Into,
}

/// 落とす先の面 1 つ
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum DropZone {
    Left,
    Right,
    Into,
}

impl DropZone {
    /// 要素の名前（`left` は面を置くペインが左か）
    fn id(self, left: bool) -> (&'static str, usize) {
        let name = match self {
            DropZone::Left => "drop-zone-left",
            DropZone::Right => "drop-zone-right",
            DropZone::Into => "drop-zone-into",
        };
        (name, usize::from(left))
    }
}

/// 本文に面を出すか（nav.js の dropZoneOf）。`split` は分割中、`tabs` はこのペインのタブの数。
/// 分割していないときにタブが 1 つだけなら、移すと元のペインが空になるので出さない
fn drop_zones(split: bool, tabs: usize) -> Option<DropKind> {
    if split {
        Some(DropKind::Into)
    } else {
        (tabs >= 2).then_some(DropKind::Halves)
    }
}

/// ドラッグ中のタブ（ドラッグしている間は、タブの名前を出す）
#[derive(Clone)]
pub(super) struct DraggedTab {
    editor: Entity<Editor>,
    title: gpui::SharedString,
}

/// 運んでいる途中のタブ（薄く出す。style.css 375 行）。GPUI が運んでいる物そのもの（cx.active_drag）から決める。
///   前は運ぶ札の見た目の生き死にで数えていたので、離したことが届かずに運びが残ると、タブが薄いまま残った（2.0.0）
fn dragging_tab(cx: &App) -> Option<gpui::EntityId> {
    cx.active_drag_value::<DraggedTab>()
        .map(|d| d.editor.entity_id())
}

// ---------- 一番上の段（app/titlebar.rs の持ち場の決まり） ----------

/// ＋と道具の間の空きの下限
const SPACER_MIN: f32 = 16.;

/// 一番上の段のタブの帯の部品（render_tabs が作り、top_row_bar が持ち場の決まりで並べる）
struct TopRowParts {
    /// 形ごとの高さ・地を付けた帯（中身はまだ無い）
    shell: Div,
    /// タブの並びの箱
    strip: AnyElement,
    /// 帯の幅と選んだタブが見えているかを測る、描く物の無い canvas（R185）
    measure: AnyElement,
    /// ＋（たたんだときは無い）
    new_tab: Option<Stateful<Div>>,
    /// 右端の道具（鍵・分割。たたんだときは、鍵の印と「…」）
    tools: Vec<Stateful<Div>>,
    /// 道具の組の右の端の外の余白（最後のボタンの外の余白。窓枠のボタンは外の余白を持たないので 0）
    trail: f32,
    /// 縮まない部品（＋と道具の組）の幅の和。タブの並びと空きの下限を決める（fold_mins）
    fixed: f32,
    /// 足りないときにも、タブの並びに残す幅（strip_keep。タブが 1 枚も無ければ 0 で、＋は段の左の端に来る）
    keep: f32,
}

/// 帯の左の端・右の端の、窓の端からの離れと、帯の中の左右の余白（形ごと）
fn top_row_edges(look: TabLook) -> (f32, f32, f32) {
    match look {
        // 窓枠は、帯がペインの並びの余白 4px とペインの離れ 4px だけ内に寄る（枠の左右の線と同じ所。帯の中の余白は無く、最初のタブは
        //   枠の左の線の所から始まる。2026-12-02 に帯を一番上の段へ上げてから）
        TabLook::Outline => (PANES_PX + PANE_MX, 0., 0.),
        TabLook::Ledger => (0., 8., 0.),
        TabLook::Fill => (0., 0., 0.),
    }
}

thread_local! {
    /// 左・右のペインの帯の（前のコマの幅, 前のコマで選んだタブが欠けずに見えていたか）。render_tabs の measure が描くたびに書く（R185）
    static TAB_BAR_W: std::cell::Cell<[(f32, bool); 2]> = const { std::cell::Cell::new([(0., false); 2]) };
    /// 左・右のペインの（前のコマのタブの並びの中身の幅, 選んだタブの幅）。「…」にたたむかを決める（top_row_folds）
    static STRIP_W: std::cell::Cell<[(f32, f32); 2]> = const { std::cell::Cell::new([(0., 0.); 2]) };
    /// 左・右のペインの、前のコマのタブの並びの見える幅（選んだタブが押し出されたかを見る。R185）
    static STRIP_VIEW_W: std::cell::Cell<[f32; 2]> = const { std::cell::Cell::new([0.; 2]) };
}

thread_local! {
    /// 左・右のペインの（帯の上か, タブの並びの上か）。運んでいる間のマウスの動きで覚える（end_drop_mark）
    static TAB_DROP_END: std::cell::Cell<[(bool, bool); 2]> = const { std::cell::Cell::new([(false, false); 2]) };
}

/// ドラッグ中のタブの薄さ（style.css 375 行 .tab.dragging { opacity: .45 }）
const DRAGGING_TAB_OPACITY: f32 = 0.45;

/// 帯・並びの上かを覚え、変わったときだけ描き直す
fn set_tab_drop_end(left: bool, over_bar: Option<bool>, over_strip: Option<bool>, cx: &mut App) {
    let changed = TAB_DROP_END.with(|c| {
        let mut all = c.get();
        let (bar, strip) = &mut all[usize::from(left)];
        let before = (*bar, *strip);
        *bar = over_bar.unwrap_or(*bar);
        *strip = over_strip.unwrap_or(*strip);
        let after = (*bar, *strip);
        c.set(all);
        before != after
    });
    if changed {
        cx.refresh_windows();
    }
}

/// ドラッグ中のタブの見た目（タブの名前）
struct DraggedTabView {
    title: gpui::SharedString,
}

impl Render for DraggedTabView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        drag_ghost().child(self.title.clone())
    }
}

/// ドラッグ中のペインの仕切り（見た目は出さない）
pub(super) struct DraggedDivider;

impl Render for DraggedDivider {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        gpui::Empty
    }
}

/// 鍵のボタン（lock.js 36〜42 行）: 吹き出しの文と、押して切り替えられるか。None なら出さない。
/// `help` はヘルプのタブ（編集画面ではないので出さない）、`broken` は文字コードが読めないファイル、`locked` は閲覧専用
fn lock_button(help: bool, broken: bool, locked: bool) -> Option<(&'static str, bool)> {
    if help {
        return None;
    }
    Some(if broken {
        (tr("文字コードが読めないため、編集できません"), false)
    } else if locked {
        (tr("編集できるようにする（Ctrl+Shift+E）"), true)
    } else {
        (tr("閲覧専用にする（Ctrl+Shift+E）"), true)
    })
}

/// Ctrl+Shift+E で閲覧専用を切り替えられるか（画像のタブ・ヘルプ・読めないファイルは切り替えない。
/// Electron 版 app.js 52 行の isEditing()、palette.js 51 行の !isBroken）
fn can_toggle_lock(image: bool, help: bool, broken: bool) -> bool {
    !image && !help && !broken
}

/// 閲覧専用を切り替えられないタブで Ctrl+Shift+E を押したときの知らせ。
/// 読めないファイルだけ知らせ、画像・ヘルプ・共有モード中は何も出さない（lock.js 51〜52 行の toggleLock）。
/// 鍵のボタンは押せない形にしている（lock.js 40 行の btn.disabled）ので、ボタンからは来ない
fn lock_refusal(image: bool, help: bool, broken: bool, sharing: bool) -> Option<&'static str> {
    (broken && !image && !help && !sharing).then_some(
        tr("このファイルは UTF-8 として読めないため、編集できません。\nUTF-8 で保存し直してから開いてください。"),
    )
}

#[cfg(test)]
mod lock_button_tests {
    use super::{can_toggle_lock, lock_button, lock_refusal};

    /// 読めないメモで Ctrl+Shift+E を押したら、編集できない訳を知らせる（前は押しても何も出なかった）
    #[test]
    fn broken_file_explains_why_it_stays_locked() {
        assert_eq!(
            lock_refusal(false, false, true, false),
            Some(
                "このファイルは UTF-8 として読めないため、編集できません。
UTF-8 で保存し直してから開いてください。"
            )
        );
        // 共有モード中・ヘルプ・画像のタブは、何も出さない（toggleLock は先に戻る。app.js 54 行の isEditing）
        assert_eq!(lock_refusal(false, false, true, true), None);
        assert_eq!(lock_refusal(false, true, true, false), None);
        assert_eq!(lock_refusal(true, false, true, false), None);
        assert_eq!(lock_refusal(false, false, false, false), None);
    }

    #[test]
    fn 画像とヘルプと読めないファイルは閲覧専用を切り替えない() {
        // レビュー 6 の 12: 読めないメモで 2 回押すと「編集できるようにしました」と出るのに、編集できなかった
        assert!(!can_toggle_lock(true, false, false));
        assert!(!can_toggle_lock(false, true, false));
        assert!(!can_toggle_lock(false, false, true));
        assert!(can_toggle_lock(false, false, false));
    }

    #[test]
    fn help_tab_has_no_lock_button() {
        assert_eq!(lock_button(true, false, false), None);
    }

    #[test]
    fn only_unreadable_files_are_broken() {
        assert_eq!(
            lock_button(false, true, false),
            Some(("文字コードが読めないため、編集できません", false))
        );
        assert_eq!(
            lock_button(false, false, true),
            Some(("編集できるようにする（Ctrl+Shift+E）", true))
        );
        assert_eq!(
            lock_button(false, false, false),
            Some(("閲覧専用にする（Ctrl+Shift+E）", true))
        );
    }
}

#[cfg(test)]
mod fold_tests {
    use super::{SPACER_MIN, TAB_ROOM, fold_mins, strip_keep};

    #[test]
    fn 足りないときは_タブの並びを選んだタブ_1_枚まで縮めてから_空きを縮める() {
        // 十分な幅: 並びは選んだタブ 1 枚、空きは SPACER_MIN を下限に取る（掴み代は 56px から 16px まで縮める）
        assert_eq!(fold_mins(300., 108.), (108., SPACER_MIN));
        assert_eq!(fold_mins(124., 108.), (108., SPACER_MIN));
        // それより狭い（たたんだ後もまだ入らない）と、同じ順で、並び → 空きの順に縮む（道具は切れない）
        assert_eq!(fold_mins(118., 108.), (102., SPACER_MIN));
        assert_eq!(fold_mins(10., 108.), (0., 10.));
        assert_eq!(fold_mins(-5., 108.), (0., 0.));
    }

    #[test]
    fn 並びに残す幅は_選んだタブ_1_枚か全部の幅の狭い方_測っていなければ決め打ち() {
        assert_eq!(strip_keep((400., 108.)), 108.);
        assert_eq!(strip_keep((90., 108.)), 90.);
        assert_eq!(strip_keep((400., 0.)), TAB_ROOM);
        assert_eq!(strip_keep((0., 0.)), TAB_ROOM);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 共有モード中は範囲の外の画像と保存前のメモのタブを出さない() {
        crate::share::set_scope(Some("V/顧客A".into()), false);
        // 範囲の外の画像のタブ・保存前のメモ（レビュー 6 の 3。Ctrl+Tab・Ctrl+1〜9・Ctrl+W の後に映っていた）
        assert!(!shows_in_share("V/顧客B/図.png", "V/顧客B"));
        assert!(!shows_in_share("", "V/顧客B"));
        // 範囲の中と、ヘルプ（Electron 版の share.js の scopeOf はヘルプを止めない）
        assert!(shows_in_share("V/顧客A/下/図.png", "V/顧客A/下"));
        assert!(shows_in_share(crate::editor::HELP_KEY, ""));
        crate::share::set_scope(None, false);
        assert!(shows_in_share("V/顧客B/図.png", "V/顧客B"));
    }

    /// 同じ名前のタブには、フォルダのパスの末尾から、見分けられる分だけを添える（nav.js 165〜182 行の tabHints）
    #[test]
    fn tab_hints_tell_same_names_apart_like_electron() {
        // 親のフォルダだけで分かれば 1 段、同じなら 2 段。名前は前後の空白と大文字・小文字を見ない
        assert_eq!(
            tab_hints(&[
                Some(("議事録", "V/A")),
                Some(("議事録", "V/B")),
                Some(("ほか", "V/A")),
            ]),
            [Some("A".into()), Some("B".into()), None]
        );
        assert_eq!(
            tab_hints(&[Some(("Note", "V/A/画面")), Some((" note", "V/B/画面"))]),
            [Some("A/画面".into()), Some("B/画面".into())]
        );
        // フォルダの無いメモは「(フォルダなし)」。メモでないタブ（None）は数えない
        assert_eq!(
            tab_hints(&[Some(("a", "")), None, Some(("a", "V"))]),
            [Some("(フォルダなし)".into()), None, Some("V".into())]
        );
        assert_eq!(
            tab_hints(&[Some(("a", "V")), Some(("b", "V"))]),
            [None, None]
        );
    }

    /// タブの帯の、タブの無い所（「＋」の上を含む）に運んでいる間は、最後のタブの右に入る線を出す（nav.js 403〜407 行）
    #[test]
    fn end_drop_mark_on_last_tab_only_off_the_tabs() {
        assert_eq!(end_drop_mark(true, false, 3), Some(2));
        assert_eq!(end_drop_mark(true, true, 3), None);
        assert_eq!(end_drop_mark(false, false, 3), None);
        assert_eq!(end_drop_mark(true, false, 0), None);
    }

    /// 窓枠の本文の枠は、操作中のペインで、フォーカスがサイドバー・情報パネル・パレットの中に無いときだけ強調色（shapes.css 155 行）
    #[test]
    fn frame_accent_only_when_focus_is_not_aside() {
        assert!(frame_accent(false, false));
        // 検索欄などにフォーカスがある間は、線の色に戻す
        assert!(!frame_accent(false, true));
        // 操作中でない方のペインは、いつも線の色
        assert!(!frame_accent(true, false));
        assert!(!frame_accent(true, true));
    }

    #[test]
    fn scroll_mark_rests_while_focus_is_aside() {
        // パレットを開いている間も、枠の右の線の印が強調色のままだった（V22。shapes.css 170・171 行）
        assert!(!mark_accent(false, true, false, false));
        assert!(mark_accent(false, false, false, false));
        assert!(!mark_accent(true, false, false, false));
        // 乗せている間・つかんでいる間は、どのペインでも強調色
        assert!(mark_accent(true, true, true, false));
        assert!(mark_accent(true, true, false, true));
    }

    #[test]
    fn 共有モード中はほかのペインに移らずに知らせる() {
        // 共有モード中は、もう一方のペインを隠しているので移らない（panes.js 111 行。レビューの文言の突き合わせ）
        assert_eq!(
            pane_move(true, true, false, true),
            PaneMove::Refuse(
                "共有モード中は、ほかのペインに移れません（F5 で共有モードを終了します）"
            )
        );
        // 移る先が無ければ、共有モード中でも何も言わない（Electron 版は先にペインがあるかを見る）
        assert_eq!(pane_move(false, true, false, true), PaneMove::Stay);
        assert_eq!(pane_move(true, false, false, true), PaneMove::Stay);
        // ふつうは移る
        assert_eq!(pane_move(true, true, false, false), PaneMove::Move);
        assert_eq!(pane_move(true, false, true, false), PaneMove::Move);
    }

    #[test]
    fn tab_title_like_electron() {
        // 保存前のメモは題の欄の文字、空なら「無題 N」（レビュー 6 の 11。どれも「新しいメモ」で見分けられなかった）
        assert_eq!(tab_title("", "議事録", 1), "議事録");
        assert_eq!(tab_title("", "  ", 2), "無題 2");
        assert_eq!(tab_title("V/a.md", "別の題", 0), "a");
        assert_eq!(tab_title("V/図.png", "", 0), "図.png");
        assert_eq!(tab_title(crate::editor::HELP_KEY, "", 0), "ヘルプ");
    }

    #[test]
    fn status_bar_drops_pairs_when_narrow() {
        let all = BarFit {
            pos: true,
            status_name: true,
            lines: true,
        };
        // 測る前（幅 0）と広いときは全部出す
        assert_eq!(BarFit::of(0.), all);
        assert_eq!(BarFit::of(681.), all);
        // 680px 以下は位置とステータスの名前を、400px 以下は行数も省く
        let mid = BarFit::of(680.);
        assert!(!mid.pos && !mid.status_name && mid.lines);
        let small = BarFit::of(400.);
        assert!(!small.pos && !small.status_name && !small.lines);
    }

    #[test]
    fn tab_tip_shows_place_and_marks_like_electron() {
        assert_eq!(
            tab_tip("仕事/議事録.md", false, false, false),
            "仕事/議事録"
        );
        assert_eq!(
            tab_tip("仕事/議事録.md", true, true, true),
            "仕事/議事録（未保存）（閲覧専用）（仮開き: クリック・編集で開いたままにします）"
        );
        assert_eq!(tab_tip("", false, false, false), "新しいメモ");
        assert_eq!(tab_tip("画像/a.png", false, false, false), "画像/a.png");
    }

    /// タブを本文に運んだときの落とす先（nav.js の dropZoneOf と同じ）: 分割していなければ左右の半分、
    /// ただしタブが 1 つなら出さない。分割中はペイン全体
    #[test]
    fn drop_zones_follow_electron() {
        assert_eq!(drop_zones(false, 1), None);
        assert_eq!(drop_zones(false, 2), Some(DropKind::Halves));
        assert_eq!(drop_zones(true, 1), Some(DropKind::Into));
    }
}
