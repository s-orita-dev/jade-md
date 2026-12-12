//! 「このメモの履歴」の画面

use super::*;
use crate::i18n::{tf, tr};
use crate::style::JadeStyled;
use gpui::{Bounds, ContentMask, Div, PathBuilder, Rgba, Stateful, canvas, point};

/// 差分の欄の 1 行。描くたびに字を写さないよう、SharedString で持つ
pub(super) struct PaneRow {
    left: Option<SharedString>,
    right: Option<SharedString>,
    same: bool,
}

/// `old`（左）と `new`（右）の差分を、描く形にする。差分は重いので、描くたびではなく、
/// 開いたときと選び直したときに 1 回だけ求める（Electron 版も history.js 44 行の select で 1 回）
pub(super) fn pane_rows(old: &str, new: &str) -> Vec<PaneRow> {
    // \r は CSS の pre-wrap では空白と同じに描かれる（diff.js は行の字に残す）ので、空白にして描く
    let shown = |t: &str| SharedString::from(t.replace('\r', " "));
    jade_core::diff::side_by_side(old, new)
        .into_iter()
        .map(|r| PaneRow {
            left: r.left.map(shown),
            right: r.right.map(shown),
            same: r.same,
        })
        .collect()
}

impl HistoryBox {
    /// 選んだ版と、今の編集中の中身の差分を求め直す。
    ///   ほかのアプリでの更新では Electron 版と同じく、編集内容（赤）から、ファイルの最新の中身（緑）への差分
    fn refresh_diff(&mut self, cx: &App) {
        // 版が無いときは差分を出さない（history.js 81 行は空にする）
        if self.versions.is_empty() && !self.outdated {
            self.rows = Vec::new();
            return;
        }
        let current = self.editor.read(cx).body_text();
        let version = self
            .versions
            .get(self.cursor)
            .map_or("", |(_, b)| b.as_str());
        let (old, new) = if self.outdated {
            (current, version)
        } else {
            (version, current)
        };
        self.rows = pane_rows(old, new);
        // 選んだ版が今の中身と同じなら、そう書く（history.js 45 行）
        if !self.outdated && self.rows.iter().all(|r| r.same) {
            self.rows = vec![PaneRow {
                left: Some(tr("（今の内容と同じです）").into()),
                right: Some(" ".into()),
                same: true,
            }];
        }
    }
}

impl JadeApp {
    /// 「このメモの履歴」を開く（Electron 版と同じ履歴の置き場所から読む）
    pub(super) fn open_history(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = self.doc.as_ref().map(|d| d.editor.clone()) else {
            return;
        };
        let path = editor.read(cx).real_path().to_path_buf();
        let Some(root) = jade_core::history::default_root() else {
            return;
        };
        // 版・移し替えは履歴のスレッドで書くので、頼んだものを書き終えてから読む（保存した直後に開いても、その前の版が出る。
        //   待つのは、頼んだものがあるときだけ。ふつうは保存の後すぐ書き終えている）
        crate::history_move::wait_idle();
        // 読めなかった版は出さずに、最初の理由を知らせる（黙って抜かすと、版が無くなったように見えるため）
        let mut failed: Option<String> = None;
        let versions: Vec<(u64, String)> = jade_core::history::list(&root, &path)
            .iter()
            .filter_map(|name| {
                let text = jade_core::history::read(&root, &path, name)
                    .map_err(|e| failed.get_or_insert(e).clone())
                    .ok()?;
                let body = jade_core::frontmatter::parse(&text).1.to_owned();
                Some((jade_core::history::time_of(name)?, body))
            })
            .collect();
        if let Some(e) = failed {
            // Electron 版は alert なので、閉じるまで残す
            self.notify_error(history_failed_text(&e));
            if versions.is_empty() {
                cx.notify();
                return;
            }
        }
        let focus = cx.focus_handle();
        window.focus(&focus);
        let mut h = HistoryBox {
            editor,
            versions,
            cursor: 0,
            focus,
            outdated: false,
            rows: Vec::new(),
            foot: 0,
        };
        h.refresh_diff(cx);
        self.history = Some(h);
        cx.notify();
    }

    pub(super) fn close_history(
        &mut self,
        _: &CloseHistory,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.history = None;
        self.focus_doc = true;
        cx.notify();
    }

    /// 帯の「差分を見る」: 編集内容（未保存）と、ほかのアプリで更新されたファイルの最新の中身の差分を出す。
    ///   履歴の画面を使い、版はファイルの最新の中身 1 つにする
    pub(super) fn open_outdated_diff(
        &mut self,
        editor: Entity<Editor>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(d) = editor.read(cx).outdated() else {
            return;
        };
        let versions = vec![(d.updated_ms as u64, d.body.clone())];
        let focus = cx.focus_handle();
        window.focus(&focus);
        let mut h = HistoryBox {
            editor,
            versions,
            cursor: 0,
            focus,
            outdated: true,
            rows: Vec::new(),
            foot: 0,
        };
        h.refresh_diff(cx);
        self.history = Some(h);
        cx.notify();
    }

    /// 帯の「読み直す」: 確かめてから、編集内容を捨ててファイルの最新の中身を読み直す
    pub(super) fn confirm_reload_outdated(
        &mut self,
        editor: Entity<Editor>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Electron 版の outdated.js 27 行と同じ文とボタン
        let answer = self.ask(
            tr("編集内容を破棄して、ファイルの最新の内容を読み直しますか？"),
            &[tr("破棄して読み直す"), tr("キャンセル")],
            true,
            window,
            cx,
        );
        cx.spawn(async move |this, cx| {
            if let Ok(0) = answer.await {
                let _ = this.update(cx, |this, cx| {
                    editor.update(cx, |e, cx| e.reload_outdated(cx));
                    this.history = None;
                    this.focus_doc = true;
                    this.schedule_draft_save(cx);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    /// 選んだ版に戻す（編集欄の中身をその版にする。保存するまでは確定しない）
    pub(super) fn restore_version(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(h) = self.history.as_ref().filter(|h| h.outdated) {
            let editor = h.editor.clone();
            self.confirm_reload_outdated(editor, window, cx);
            return;
        }
        // 版が無いときは、押せない見た目のボタンなので何もしない（Electron 版の disabled）
        if self.history.as_ref().is_some_and(|h| h.versions.is_empty()) {
            return;
        }
        let Some(h) = self.history.take() else {
            return;
        };
        if h.editor.read(cx).is_locked() {
            self.notify(tr("閲覧専用のタブには戻せません（Ctrl+Shift+E で解除）").into());
            self.history = Some(h);
            cx.notify();
            return;
        }
        if let Some((t, body)) = h.versions.get(h.cursor) {
            h.editor.update(cx, |e, cx| e.replace_body(body, cx));
            let offset = crate::clock::now_with_offset().map_or(0, |(_, o)| o);
            self.notify(crate::history_view::restored_text(*t, offset));
        }
        self.focus_doc = true;
        cx.notify();
    }

    pub(super) fn render_history(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let h = self.history.as_ref()?;
        // 一覧と差分の欄の高さの上限は、窓の高さの 60%（style.css 924・935 行の max-height: 60vh）
        let vh60 = f32::from(window.viewport_size().height) * 0.6;
        let now = crate::history_view::now_ms();
        // 行の日時はローカル時刻で書く（時差が求められなければ UTC）
        let offset = crate::clock::now_with_offset().map_or(0, |(_, o)| o);
        let (sel_bg, hover_bg) = hist_row_colors();
        // 選んだ版の字の色: 帳面は白（themes.css 597 行）、ブロックは強調色の上の字（shapes.css 669 行）
        let sel_text = if crate::ledger::on() {
            Some(crate::shape::band_text())
        } else if crate::shape::current().head == crate::shape::Head::Cut {
            Some(theme::on_accent())
        } else {
            None
        };
        // #hist-list li（style.css 925〜929 行）: 上下 5px・左右 8px の角丸の行に、日時と「〜前」（--fs-xs・補助の色）
        let list = h.versions.iter().enumerate().map(|(i, (t, _))| {
            div()
                .id(("hist", i))
                .flex()
                .flex_col()
                .px(px(8.))
                .py(px(5.))
                .rounded(crate::shape::radius())
                .cursor_pointer()
                .when(i == h.cursor, |d| {
                    d.bg(sel_bg).when_some(sel_text, |d, c| d.text_color(c))
                })
                // 乗せたときの色は 0.09 秒かけて移す（設定「動き」。motion.css の #hist-list li）
                .when(i != h.cursor, |d| {
                    crate::motion::hover_bg(d, format!("hist:{i}"), hover_bg)
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(h) = &mut this.history {
                        h.cursor = i;
                        h.refresh_diff(cx);
                    }
                    cx.notify();
                }))
                .child(crate::clock::full_time(*t as f64, offset))
                // 帳面の選んだ版では、何分前かの字も行の字の色（白。themes.css 597 行の #hist-list li.sel .a）
                .child(
                    div()
                        .text_size(style::fs_xs())
                        .when(!(i == h.cursor && sel_text.is_some()), |d| {
                            d.text_color(theme::muted())
                        })
                        .child(crate::history_view::ago(now, *t)),
                )
        });
        let locked = !h.outdated && h.editor.read(cx).is_locked();
        let (head_left, head_right) = if h.outdated {
            (tr("編集内容（未保存）"), tr("ファイルの最新の内容"))
        } else {
            (tr("選んだ版"), tr("今の内容（編集中）"))
        };
        let title = if h.outdated {
            tr("他のアプリでの更新との差分").to_owned()
        } else {
            // 題は「「メモの題」の履歴」（history.js 80 行）
            let path = h.editor.read(cx).real_path();
            let name = path
                .file_stem()
                .map(|t| t.to_string_lossy())
                .unwrap_or_default();
            tf!("「{name}」の履歴", name = name)
        };
        let block = crate::shape::current().head == crate::shape::Head::Cut;
        // .hist-layout（style.css 923 行）: 一覧の列 220px と差分の間を 12px あける
        let body = div()
            .flex_1()
            .min_h(px(0.))
            .flex()
            .gap(px(12.))
            // 乗せている間だけ細いスクロールバー（scrollbar.rs）
            .child(crate::scrollbar::scroll_y(
                "hist-list-sb",
                div()
                    .id("hist-list")
                    .w(px(220.))
                    // 高さは差分の欄と同じ行の高さ（.hist-layout の grid の行。並びで伸びる）で、60vh まで
                    .max_h(px(vh60))
                    .overflow_y_scroll()
                    // #hist-list（style.css 924 行）: 角丸の枠・内側 4px・--fs-sm。ブロックは枠を消して薄い地（shapes.css 664 行）
                    .p(px(4.))
                    .border_1()
                    .map(|d| {
                        if block {
                            d.border_color(gpui::transparent_black())
                                .bg(theme::tint(theme::text(), 4.))
                        } else {
                            d.border_color(theme::border())
                        }
                    })
                    .rounded(crate::shape::radius())
                    .text_size(style::fs_sm())
                    .children(list)
                    // 版が無いときの文（history.js 33 行の li.none。style.css 930 行: 補助の色・--fs-xs）
                    .when(h.versions.is_empty(), |d| {
                        d.child(
                            div()
                                .px(px(8.))
                                .py(px(5.))
                                .text_size(style::fs_xs())
                                .text_color(theme::muted())
                                .child(tr("まだ履歴がありません。保存で内容が変わると、変わる前の内容がここに残ります")),
                        )
                    }),
                crate::scrollbar::Base::Main,
            ))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .flex()
                    .flex_col()
                    .child(diff_head(head_left, head_right))
                    .child(crate::scrollbar::scroll_y(
                        "hist-diff-sb",
                        // 高さは中身の分（少なくとも 200px）。入りきらなければ縮めてスクロールする（style.css 935 行の
                        //   .hist-right .diff-pane。伸ばすと、行の下の空きに罫の色が広く出て、帳面では真っ黒になった）
                        //   箱の高さはこの欄で決まる（#history-dialog に高さは無い。style.css 922 行）
                        diff_pane("hist-diff", &h.rows)
                            .min_h(px(200.))
                            .max_h(px(vh60)),
                        crate::scrollbar::Base::Main,
                    )),
            );
        // 下の帯（index.html 349〜355 行の .dlg-foot。style.css 891・892 行）: 左に赤と緑の意味、右に閉じる・この版に戻す
        let can_restore = h.outdated || (!locked && !h.versions.is_empty());
        let foot = div()
            .flex_none()
            .mt(px(12.))
            .flex()
            .items_center()
            .gap(px(8.))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .text_size(style::fs_xs())
                    .text_color(theme::muted())
                    .child(if h.outdated {
                        tr("赤: 編集内容にだけある行 / 緑: ファイルにだけある行")
                    } else {
                        tr("保存で内容が変わるたびに、変わる前の内容を残します（1メモ50件まで）　赤: 版にだけある行 / 緑: 今の内容にだけある行")
                    }),
            )
            // 閲覧専用で戻せない理由（#hist-locked。style.css 933 行: --warn の色・--fs-sm・折り返さない）
            .when(locked, |d| {
                d.child(
                    div()
                        .flex_none()
                        .whitespace_nowrap()
                        .text_size(style::fs_sm())
                        .text_color(theme::warn())
                        .child(tr("閲覧専用のタブには戻せません（鍵ボタンか Ctrl+Shift+E で解除してください）")),
                )
            })
            .child(
                super::settings::button("hist-close", tr("閉じる"))
                    // フォーカスの印（開いた直後は閉じる。Tab で移る。dialog_box.rs の focus_ring）
                    .when(h.foot == 0, |d| d.relative().child(super::dialog_box::focus_ring()))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.history = None;
                        this.focus_doc = true;
                        cx.notify();
                    })),
            )
            .child(
                // 主のボタン（index.html 354 行の class="primary"。色は shape::primary_colors、乗せると明るく）
                super::settings::primary_button(
                    "hist-restore",
                    if h.outdated {
                        tr("読み直す（編集内容を破棄）")
                    } else {
                        tr("この版に戻す")
                    },
                    false,
                )
                // 閲覧専用のタブ・版が無いときは押せない見た目にする（Electron 版の disabled。style.css 23 行の opacity .45）
                .when(!can_restore, |d| d.opacity(0.45).cursor_default())
                .when(h.foot == 1, |d| d.relative().child(super::dialog_box::focus_ring()))
                .when_some(restore_tip(locked), |d, t| d.tooltip(crate::tooltip::tip(t)))
                .on_click(cx.listener(|this, _, window, cx| this.restore_version(window, cx))),
            );
        let dialog = div()
            .key_context("HistoryBox")
            .track_focus(&h.focus)
            .on_action(cx.listener(Self::close_history))
            // Enter・Space はフォーカスのあるボタンを押し、Tab・Shift+Tab は押せるボタンの間を移る
            //   （Electron 版の dialog の中の button。押せない「この版に戻す」は飛ばす）
            .on_key_down(
                cx.listener(move |this, ev: &gpui::KeyDownEvent, window, cx| {
                    let Some(h) = &mut this.history else {
                        return;
                    };
                    let k = &ev.keystroke;
                    match k.key.as_str() {
                        "enter" | "space" if h.foot == 0 => {
                            this.history = None;
                            this.focus_doc = true;
                        }
                        "enter" | "space" => this.restore_version(window, cx),
                        "tab" => {
                            h.foot = super::dialog_box::step_focus(
                                h.foot,
                                &[true, can_restore],
                                !k.modifiers.shift,
                            );
                        }
                        _ => return,
                    }
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .occlude()
            // #history-dialog: 幅 min(1100px, 94vw)（style.css 922 行）。高さは決めず中身の分（差分の欄が 200px〜60vh）。
            //   窓が低いときは、画面の 90% まで（dialog:modal の既定の max-height に近い）
            .w(gpui::relative(0.94))
            .max_w(px(1100.))
            .max_h(gpui::relative(0.9))
            // 地・枠・余白と題は、ほかのダイアログと同じ（dialog_box.rs。style.css 888〜890 行）
            .map(|d| super::dialog_box::card(d, 16.))
            .child(super::dialog_box::title(&title, "hist-title", 8.))
            .child(body)
            .child(foot);
        // 窓の真ん中に、暗い幕（--backdrop。style.css 889 行）の上に出す（Electron 版の showModal）。
        // 設定「動き」: 箱は少し下から浮かび上がる（motion.css 51 行の dialog[open]）
        Some(crate::motion::dialog(
            div()
                .absolute()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .id("history-backdrop")
                        .absolute()
                        .size_full()
                        .bg(theme::backdrop())
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.history = None;
                            cx.notify();
                        })),
                ),
            dialog,
            "history-dialog",
        ))
    }
}

/// 版の一覧の行の地: 選んだ行と、乗せた行（style.css 926〜928 行）
fn hist_row_colors() -> (Rgba, Rgba) {
    // 帳面は、選んだ版を墨の黒地（字は白）、乗せた版を墨の 7%（themes.css 594・602 行）
    if crate::ledger::on() {
        return (theme::text_strong(), theme::tint(theme::text_strong(), 7.));
    }
    // ブロックは、選んだ版を --accent-fill のベタ塗り、乗せた版を --accent-fill の 14%（shapes.css 668・669 行）
    if crate::shape::current().head == crate::shape::Head::Cut {
        return (
            crate::shape::accent_fill(),
            theme::tint(crate::shape::accent_fill(), 14.),
        );
    }
    (
        theme::tint(theme::accent(), 16.),
        theme::tint(theme::accent(), 7.),
    )
}

/// 差分の列の見出し（style.css 895 行の .diff-head。左右の幅は下の差分の列と同じ）。
///   長いパスは切らずに折り返す（.diff-head に nowrap は無い）
pub(super) fn diff_head(left: impl Into<SharedString>, right: impl Into<SharedString>) -> Div {
    let col = |t: SharedString| div().flex_1().min_w(px(0.)).child(t);
    div()
        .flex()
        .gap(px(2.))
        .px(px(2.))
        .pb(px(4.))
        .text_size(style::fs_sm())
        .text_color(theme::muted())
        .child(col(left.into()))
        .child(col(right.into()))
}

/// 左右 2 列の差分（style.css 896〜900 行の .diff-pane）。左右の行を 1 行ずつ横に並べて 1 つの欄で
/// スクロールするので、左右の行の高さもスクロールの位置もいつもそろう。2px のすき間に罫の色が見える
pub(super) fn diff_pane(id: &'static str, rows: &[PaneRow]) -> Stateful<Div> {
    let line_h = style::fs_sm() * 1.6;
    let cell = |text: &Option<SharedString>, mark: Rgba| match text {
        Some(t) => div()
            .flex_1()
            .min_w(px(0.))
            .min_h(line_h)
            .px(px(10.))
            .bg(mark)
            // 空の行も 1 行の高さに描く（diff.js の esc(t) || ' '）
            .child(if t.is_empty() {
                SharedString::from(" ")
            } else {
                t.clone()
            })
            .into_any_element(),
        None => diff_fill(line_h).into_any_element(),
    };
    div()
        .id(id)
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .bg(theme::border())
        .border_1()
        .border_color(theme::border())
        .rounded(shape::radius())
        .font_mono()
        .text_size(style::fs_sm())
        .line_height(line_h)
        .children(rows.iter().map(|r| {
            let (del, add) = if r.same {
                (theme::bg(), theme::bg())
            } else {
                (theme::diff_removed(), theme::diff_added())
            };
            div()
                .flex()
                .gap(px(2.))
                .child(cell(&r.left, del))
                .child(cell(&r.right, add))
        }))
}

/// 片側にしか無い行の向かいの空欄（.diff-pane .fill）。地の色と --hover を 6px ずつ、斜め 135° に縞にする
fn diff_fill(min_h: Pixels) -> Div {
    let stripes = canvas(
        |_, _, _| (),
        |bounds: Bounds<Pixels>, _, window: &mut Window, _: &mut App| {
            let color = theme::hover_bg();
            let o = bounds.origin;
            let (w, h) = (bounds.size.width, bounds.size.height);
            // 縞の向きに測った 12px の周期を、x + y の幅に直す（135° なので √2 倍）
            let period = px(12. * std::f32::consts::SQRT_2);
            let half = period / 2.;
            window.with_content_mask(Some(ContentMask { bounds }), |window| {
                let mut s = px(0.);
                while s < w + h {
                    let (s0, s1) = (s + half, s + period);
                    let mut b = PathBuilder::fill();
                    b.add_polygon(
                        &[
                            point(o.x + s0, o.y),
                            point(o.x + s1, o.y),
                            point(o.x + s1 - h, o.y + h),
                            point(o.x + s0 - h, o.y + h),
                        ],
                        true,
                    );
                    if let Ok(path) = b.build() {
                        window.paint_path(path, color);
                    }
                    s = s1;
                }
            });
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full();
    div()
        .relative()
        .flex_1()
        .min_w(px(0.))
        .min_h(min_h)
        // 字の欄と同じ左右の余白を持たせる。flex の幅は余白の分だけ広がるので、無いと左右の列の幅がずれる
        .px(px(10.))
        .bg(theme::bg())
        .child(stripes)
}

/// 「この版に戻す」の吹き出し。閲覧専用のタブで押せないときだけ出す（history.js 53 行の hist-restore の title）
fn restore_tip(locked: bool) -> Option<&'static str> {
    locked.then_some(tr("閲覧専用のタブには戻せません"))
}

/// 履歴の版を読めなかったときの知らせ（history.js 40 行）
fn history_failed_text(e: &str) -> String {
    tf!("履歴を読み込めませんでした。\n{e}", e = e)
}

#[cfg(test)]
mod r72_tests {
    use super::*;

    /// 閲覧専用のタブでは、押せない「この版に戻す」に、戻せない訳の吹き出しを出す（前は吹き出しが無かった）
    #[test]
    fn locked_restore_button_explains_itself() {
        assert_eq!(restore_tip(true), Some("閲覧専用のタブには戻せません"));
        assert_eq!(restore_tip(false), None);
    }

    #[test]
    fn 履歴を読めなかった文は_electron_版と同じ() {
        // history.js 40 行（2 行目にエラーの文）
        assert_eq!(
            history_failed_text("版の指定が正しくありません"),
            "履歴を読み込めませんでした。\n版の指定が正しくありません"
        );
    }

    /// Electron 版: 選んだ行は強調色の 16%、乗せた行は 7%（取込・設定のメニューと同じ）
    #[test]
    fn history_rows_follow_electron() {
        assert_eq!(
            hist_row_colors(),
            (
                theme::tint(theme::accent(), 16.),
                theme::tint(theme::accent(), 7.)
            )
        );
    }
}
