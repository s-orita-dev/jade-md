//! 本文の欄（メモの題とプロパティ・エディタ）とお知らせの描画

use super::*;
use crate::i18n::{tf, tr};

impl JadeApp {
    pub(super) fn render_main(&self, doc: Option<&OpenDoc>, cx: &mut Context<Self>) -> AnyElement {
        let centered = |text: String, color| {
            div()
                .flex_1()
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .text_color(color)
                .child(text)
                .into_any_element()
        };
        let doc = match (&self.load, &self.vault, doc) {
            (Load::Loading, _, _) => {
                let n = self.load_progress.load(Ordering::Relaxed);
                let text = if n == 0 {
                    tr("読み込み中…").to_owned()
                } else {
                    tf!("読み込み中…（{n} 件）", n = n)
                };
                return centered(text, theme::muted());
            }
            // フォルダを 1 つも開いていない（初回の起動など）: ようこそ画面で、フォルダを開くよう案内する
            (Load::Failed(_), _, _) if self.roots.is_empty() => return self.render_welcome(cx),
            (Load::Failed(e), _, _) => return centered(e.clone(), theme::error()),
            (Load::Ready, Some(_), Some(d)) => d,
            // 共有モード中は、ほかのメモ名が並ぶホーム画面を出さず、よく使う操作だけにする（Electron 版の emptystate.js）
            (Load::Ready, Some(_), None) if crate::share::is_sharing() => {
                return self.render_start(cx);
            }
            (Load::Ready, Some(v), None) => return self.render_home(&v.clone(), cx),
            _ => {
                return centered(
                    tr("左の一覧からメモを選んでください").into(),
                    theme::muted(),
                );
            }
        };
        let Some(memo) = self.memo_of(doc) else {
            // 画像のファイルのタブ: ペインの全体を画像の画面にする。題とパスは出さない
            //   （Electron 版の style.css 714 行 .fileview。名前はタブに、場所はタブの説明の吹き出しに出る）
            if doc.editor.read(cx).is_image_tab() {
                return div()
                    .flex_1()
                    .h_full()
                    .min_w(px(0.))
                    .flex()
                    .flex_col()
                    .child(doc.editor.clone())
                    .into_any_element();
            }
            if help::is_help(&doc.editor.read(cx).file) {
                return render_file_doc(
                    doc,
                    tr("ヘルプ").into(),
                    tr("閲覧専用です。F1 でいつでも開けます").into(),
                    cx,
                );
            }
            // 保存前の新しいメモ: タイトルの欄だけ（タグ欄はファイルができてから）
            return self.render_memo_page(doc, None, cx);
        };
        self.render_memo_page(doc, Some(memo), cx)
    }

    /// 読めないファイル（UTF-8 以外）の知らせ。赤系の地に印・文・「エクスプローラーで表示」（brokenfile.js）
    fn render_broken_bar(&self, memo: Option<usize>, cx: &mut Context<Self>) -> AnyElement {
        let danger = theme::error();
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .pl(px(16.))
            .pr(px(12.))
            .py(px(6.))
            .text_size(crate::style::fs_sm())
            .bg(theme::mix(danger, theme::panel(), 12.))
            .border_b_1()
            .border_color(theme::mix(danger, theme::border(), 40.))
            .child(div().text_color(danger).child(icon(Icon::Info, 16.)))
            .child(div().flex_1().min_w(px(0.)).child(
                tr("このファイルは UTF-8 として読めない部分があります（Shift_JIS などで保存されています）。文字化けしたまま上書きしないよう、閲覧専用で開いています"),
            ))
            .child(
                super::settings::button("bk-reveal", tr("エクスプローラーで表示"))
                    .py(px(3.))
                    .px(px(10.))
                    .text_size(crate::style::fs_sm())
                    .tooltip(crate::tooltip::tip(
                        tr("エクスプローラーでファイルを選んだ状態にします。UTF-8 で保存し直すと編集できます"),
                    ))
                    .on_click(cx.listener(move |this, _, _, cx| this.reveal(memo, cx))),
            )
            .into_any_element()
    }

    /// メモの紙（タイトルの欄・タグ欄・本文）。`memo` が None なら保存前の新しいメモ
    fn render_memo_page(
        &self,
        doc: &OpenDoc,
        memo: Option<&jade_core::vault::Memo>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let broken = memo.is_some_and(|m| m.broken);
        let tag_field = memo
            .and_then(|m| self.vault.as_ref()?.find(&m.file))
            .map(|idx| self.render_tag_field(idx, cx).mt(px(-4.)));
        // 乗せている間だけ細いスクロールバー（scrollbar.rs。題を含めた紙全体）
        let page = div()
            .flex_1()
            .h_full()
            .min_w(px(0.))
            .flex()
            .flex_col()
            // 検索の小窓を紙の右上に置くため、紙の上端を測る（editor/find_bar.rs）
            .child(doc.editor.read(cx).page_top_probe())
            // 読めないファイルの知らせの帯（style.css 437〜444 行の .e-broken。文とボタンは index.html 137〜141 行）
            .when(broken, |d| {
                d.child(self.render_broken_bar(self.memo_idx(doc), cx))
            })
            // 紙の頭は本文の一覧の上に重ねて、編集欄の後に描く。編集欄の上に浮く小窓（リンクのプレビュー。gpui::raised）は、
            //   この囲みの中で、紙の頭よりさらに後に描き、重なった所の押す・乗せるも小窓が受ける（vendor/gpui/JADE.md）
            .child(gpui::raised_scope(
                div()
                    .flex_1()
                    .min_h(px(0.))
                    .relative()
                    .overflow_hidden()
                    .child(theme::doc_font(div().size_full()).child(doc.editor.clone()))
                    .child(self.render_page_head(doc, broken, tag_field, cx)),
            ));
        crate::scrollbar::page(page, &doc.editor, cx)
    }

    /// 紙の頭（題とタグの欄）。本文の一覧の 1 行目の上の余白に重ね、本文と一緒にスクロールさせる（editor/page_head.rs）。
    /// .e-page の上の余白 28px（一覧の上の 8px を引いた分）・.e-title（下 12px・行の高さ 1.35）・.e-tags（上 -4px・下 14px）。
    /// 幅は本文と同じく、設定の「本文の幅」（--page-width）までに抑え、左に寄せたまま置く（style.css 426・446・494 行）。
    /// 場所はタイトルバーのパンくず、未保存は下の文字数の横に出すので、ここには出さない
    fn render_page_head(
        &self,
        doc: &OpenDoc,
        broken: bool,
        tag_field: Option<gpui::Div>,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let e = doc.editor.read(cx);
        // タイトルの左端を本文の文字の左端にそろえる（紙の余白＋行の余白。Electron 版の .e-title の padding 0 6px）
        let pad = e.page_pad();
        let page_width = crate::style::text_prefs().page_width.map(|w| w * e.zoom());
        // 1 行目が見えていなければ、頭は上へ流れて見えない（入力中の題のフォーカスを保つため、描いたまま上へ外す）
        let top = e.head_top().unwrap_or(-10_000.);
        let head = div()
            .relative()
            .w_full()
            .px(pad + px(crate::style::LINE_PAD_L))
            .pt(px(28. - crate::editor::page_head::LIST_PAD_TOP))
            .pb(px(14.))
            .child(render_title_field(&doc.editor, broken, cx))
            .children(tag_field)
            // 頭の高さを測り、本文の 1 行目の上の余白にする
            .child({
                let editor = doc.editor.clone();
                gpui::canvas(
                    move |bounds, window, _| {
                        let h = f32::from(bounds.size.height);
                        window.on_next_frame(move |_, cx| {
                            editor.update(cx, |e, cx| e.set_head_height(h, cx));
                        });
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full()
            });
        // 本文の幅を抑えるときも、本文の行（editor/render.rs の on_page）と同じく、左に寄せたまま幅だけ抑える
        //   （Electron 版は題と本文を 1 枚の紙の .e-page に入れ、左に寄せる。style.css 426・446 行）
        let head = div()
            .w_full()
            .when_some(page_width, |d, w| d.max_w(px(w)))
            .child(head);
        // 頭の上でもホイールで本文を流せるよう、スクロールだけは下の一覧へ通す
        head.absolute()
            .top(px(top))
            .left_0()
            .right_0()
            .block_mouse_except_scroll()
    }

    /// 画面の下の中央に重ねるお知らせ（Electron 版の #toast）。Electron 版には全体の下の帯が無いので、
    /// 読み込み・監視の問題と、お知らせ（notice。元に戻せるものは「元に戻す」付き）だけを、閉じるまで出す
    pub(super) fn render_toasts(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        use crate::titlebar_gen as tb;
        let max_w =
            (f32::from(window.viewport_size().width) * tb::TOAST_MAX_VW).min(tb::TOAST_MAX_W);
        let problems = self.problems_toast();
        div()
            .absolute()
            .left_0()
            .right_0()
            .bottom(px(tb::TOAST_BOTTOM))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(tb::TOAST_STACK_GAP))
            .when_some(problems, |d, p| {
                let item = toast("toast-problems", max_w, true, p.clone());
                d.child(
                    item
                        // 閉じるボタンがあるので、箱全体で押しを受ける（style.css 1162 行）
                        .occlude()
                        .child(toast_close(
                            "toast-problems",
                            cx.listener(move |this, _, _, cx| {
                                this.hidden_problems = Some(p.clone());
                                cx.notify();
                            }),
                        )),
                )
            })
            // 後から出たお知らせで入れ替わった前のお知らせ（古い順に上から。それぞれ自分の時間で消える。
            //   Electron 版の #toast は、お知らせを足すたびに下に積む。dialogs.js 99〜135 行・style.css 1149〜1155 行）
            .children(self.notice_clock.older().iter().map(|t| {
                self.render_toast(
                    t.seq,
                    t.text.clone(),
                    t.kind == super::notice::NoticeKind::Error,
                    t.closable(),
                    max_w,
                    cx,
                )
            }))
            .when_some(self.notice.clone(), |d, n| {
                d.child(self.render_toast(
                    self.notice_clock.current_seq(),
                    n,
                    self.notice_is_error(),
                    self.notice_closable(),
                    max_w,
                    cx,
                ))
            })
    }

    /// お知らせ 1 件（`seq` は出したときの番号。閉じるボタンで閉じるのはこのお知らせだけ）
    fn render_toast(
        &self,
        seq: u64,
        text: String,
        error: bool,
        closable: bool,
        max_w: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        // ボタン（「元に戻す」・閉じるなど）のあるお知らせだけ、箱全体で押しを受ける。ボタンの無いお知らせは、
        //   字の所を押しても下の画面へ通す（style.css 1153 行の pointer-events: none と、1162 行の
        //   .toast-item:has(button) の auto。閉じるボタンは、エラーとボタン付きに付く。dialogs.js 119 行）
        let has_button = closable || self.notice_has_action(&text);
        // 設定「動き」: 下から少し上がってくる（motion.css 58 行の mo-rise）。重ねて残すお知らせは動き直さない
        let anim = gpui::ElementId::Name(format!("toast-anim-{text}").into());
        let item = toast("toast-notice", max_w, error, text.clone())
            // 削除・タグの名前の変更・ステータスの変更のお知らせの間だけ「元に戻す」を出す
            .when(self.undo_visible_for(&text), |t| {
                let text = text.clone();
                t.child(toast_action(
                    tr("元に戻す"),
                    cx.listener(move |this, _, _, cx| this.run_undo_for(&text, cx)),
                ))
            })
            // 閲覧専用のタブで打とうとしたときの「編集できるようにする」など
            .when_some(self.notice_button_for(&text), |t, b| {
                let text = text.clone();
                t.child(toast_action(
                    b.label(),
                    cx.listener(move |this, _, window, cx| {
                        this.run_notice_button(&text, window, cx)
                    }),
                ))
            })
            // 前回までの起動のエラーの知らせには「ログを開く」（Electron 版の errorlog.js 57〜59 行）。
            //   押したら閉じる（dialogs.js 113〜116 行）
            .when(Self::is_error_log_notice(&text), |t| {
                let text = text.clone();
                t.child(toast_action(
                    tr("ログを開く"),
                    cx.listener(move |this, _, _, cx| {
                        this.dismiss_notice(&text);
                        this.open_error_log(cx)
                    }),
                ))
            })
            // 数秒で消えるお知らせには閉じるボタンを付けない（Electron 版と同じ）
            .when(closable, |t| {
                let text = text.clone();
                t.child(toast_close(
                    format!("toast-close-{seq}"),
                    cx.listener(move |this, _, _, cx| {
                        this.dismiss_notice(&text);
                        cx.notify();
                    }),
                ))
            })
            .when(has_button, |t| t.occlude());
        // お知らせごとの箱（同じ id の箱が並ばないように。動きの状態も、お知らせごとに持つ）
        div()
            .id(gpui::ElementId::NamedInteger("toast".into(), seq))
            .child(crate::motion::appear(
                item,
                anim,
                crate::motion::Appear::Rise,
            ))
            .into_any_element()
    }

    /// 出す読み込みの問題の箱の文（閉じたものは出さない。お知らせの 4 件の数に入れる。app/notice.rs の trim）
    pub(super) fn problems_toast(&self) -> Option<String> {
        self.problems()
            .filter(|p| self.hidden_problems.as_ref() != Some(p))
    }

    /// 読み込めなかったファイルと、変更の監視の問題（無ければ None）
    fn problems(&self) -> Option<String> {
        let mut lines = Vec::new();
        if !self.scan_errors.is_empty() {
            lines.push(tf!("読めなかったもの {n} 件", n = self.scan_errors.len()));
        }
        if let Some(w) = &self.watcher {
            lines.extend(w.errors().map(str::to_owned));
        }
        (!lines.is_empty()).then(|| lines.join("\n"))
    }
}

/// お知らせ 1 件の箱と文（#toast .toast-item。問題は赤い線と印）。ボタンは置く側が後ろに足す
fn toast(id: &'static str, max_w: f32, error: bool, text: String) -> gpui::Stateful<gpui::Div> {
    use crate::style::JadeStyled;
    use crate::titlebar_gen as tb;
    div()
        .id(id)
        .max_w(px(max_w))
        .flex()
        .items_center()
        .gap(px(tb::TOAST_GAP))
        .py(px(tb::TOAST_PAD_Y))
        .px(px(tb::TOAST_PAD_X))
        .bg(theme::toast_bg())
        .border_1()
        .border_color(if error {
            theme::error()
        } else {
            theme::accent()
        })
        .rounded(shape::radius_lg())
        .float_shadow()
        // 窓枠は線の上の名前、ブロックは左の帯（shape::toast_shape）
        .map(|d| shape::toast_shape(d, error))
        .text_size(crate::style::fs_sm())
        .text_color(theme::toast_text())
        .when(error, |d| {
            d.child(icon(Icon::Info, 16.).flex_none().text_color(theme::error()))
        })
        .child(div().min_w(px(0.)).child(text))
}

/// お知らせのボタン（.toast-action）
fn toast_action(
    label: &'static str,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    use crate::titlebar_gen as tb;
    div()
        .id("toast-action")
        // E2E テストのときだけ、ボタンの枠を覚える（tools/e2e がクリックする）
        .when_some(super::e2e::target(|| format!("notice:{label}")), |d, t| {
            d.relative().child(t)
        })
        .flex_none()
        .py(px(tb::TOAST_ACTION_PAD_Y))
        .px(px(tb::TOAST_ACTION_PAD_X))
        .border_1()
        .border_color(theme::accent())
        .rounded(shape::radius())
        .cursor_pointer()
        .whitespace_nowrap()
        .child(label)
        .on_click(on_click)
}

/// お知らせの閉じるボタン（.iconbtn.toast-close。`group` はお知らせごとの名前）
fn toast_close(
    group: impl Into<gpui::SharedString>,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    use crate::titlebar_gen as tb;
    let group: gpui::SharedString = group.into();
    div()
        .id("toast-close")
        .group(group.clone())
        .flex_none()
        // flex-margin-lint: お知らせの箱は、列の決まった幅の中で組むので当たらない（2026-12-01 に削除のお知らせで、箱の幅が中身の合計と同じことを測った）
        .mr(px(-tb::TOAST_CLOSE_PULL))
        .py(px(tb::ICONBTN_PAD_Y))
        .px(px(tb::ICONBTN_PAD_X))
        .rounded(shape::radius())
        .cursor_pointer()
        .hover(|s| s.bg(theme::hover_bg()))
        .child(
            icon(Icon::X, 16.)
                .text_color(theme::muted())
                .group_hover(group, |s| s.text_color(theme::text())),
        )
        .on_click(on_click)
}

/// メモのタイトルの欄（Electron 版の .e-title・editor.js 403〜410 行）。書き換えて保存すると、ファイルの名前が変わる
/// （app/rename.rs の capture_save）。Enter・↓ で本文へ移る。閲覧専用のタブ・読めないファイルでは書き換えられない
fn render_title_field(
    editor: &Entity<Editor>,
    readonly: bool,
    cx: &mut Context<JadeApp>,
) -> gpui::Div {
    let e = editor.read(cx);
    let input = e.title_input().clone();
    let body = e.focus_handle(cx);
    let editable = title_editable(readonly, e.is_locked(), crate::share::is_sharing());
    // 本文の倍率（Ctrl＋ホイールなど）に連れて大きくする（style.css 454 行の calc(var(--fs-title) * var(--zoom, 1))）
    let size = crate::style::text_prefs().title_px * e.zoom();
    div()
        // E2E テストのときだけ、題の欄の枠を覚える（tools/e2e がクリックする）
        .when_some(super::e2e::target(|| "title".to_owned()), |d, t| {
            d.relative().child(t)
        })
        .mb(px(12.))
        // 題も本文と同じフォント（設定の「フォント」）で描く
        .map(theme::doc_font)
        .text_size(px(size))
        .line_height(px(size * 1.35))
        .font_weight(FontWeight::BOLD)
        .map(|d| {
            if !editable {
                let text = input.read(cx).text().to_owned();
                return d.child(title_tip(text));
            }
            let editor = editor.clone();
            let body_enter = body.clone();
            d.key_context("TitleField")
                // Enter（入力欄の Submit）・↓ で本文へ移る（editor.js 403〜410 行）。Enter は入力欄より先に受ける
                .capture_action(move |_: &crate::text_input::Submit, window, cx| {
                    window.focus(&body_enter);
                    cx.stop_propagation();
                })
                // Esc で題を消さない（入力欄の Esc は中身を消す。Electron 版の題の欄は何もしない）
                .capture_action(|_: &crate::text_input::Clear, _, cx| cx.stop_propagation())
                // ↓ も本文へ。入力欄の上下キーはサイドバーの一覧の選択を動かす（SelectNext・SelectPrev）ので、先に受ける
                .capture_action(move |_: &SelectNext, window, cx| {
                    window.focus(&body);
                    cx.stop_propagation();
                })
                .capture_action(|_: &SelectPrev, _, cx| cx.stop_propagation())
                // Ctrl+S（タイトルが変わっていないとき。変わっていれば、先に capture_save が受ける）
                .on_action(move |_: &crate::editor::Save, _, cx| {
                    editor.update(cx, |e, cx| {
                        e.save_if_dirty(cx);
                    });
                })
                .child(title_tip(input))
        })
}

/// 題の欄を書き換えられるか。読めないファイル・閲覧専用のタブ・共有モード中は書き換えさせない。
/// 共有モード中は、本文だけ編集できる設定でも止める（題を変えるとファイルの名前も変わるため。lock.js 23・36 行の isMetaLocked）
pub(super) fn title_editable(broken: bool, locked: bool, sharing: bool) -> bool {
    !broken && !locked && !sharing
}

/// 題の欄の吹き出し（Electron 版の index.html 153 行の title）
fn title_tip(child: impl IntoElement) -> gpui::Stateful<gpui::Div> {
    div()
        .id("title-field")
        .tooltip(crate::tooltip::tip(tr("タイトル（ファイル名になります）")))
        .child(child)
}

#[cfg(test)]
mod title_tests {
    use super::title_editable;

    /// 共有モード中は、本文を編集できる設定でも題の欄を書き換えさせない（前は書き換えられ、Ctrl+S で名前まで変わった）
    #[test]
    fn sharing_keeps_the_title_fixed() {
        assert!(title_editable(false, false, false));
        assert!(!title_editable(false, false, true));
        assert!(!title_editable(false, true, false));
        assert!(!title_editable(true, false, false));
    }
}
