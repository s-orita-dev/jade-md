//! リンクのプレビューと入力補完

use super::*;
use crate::shape;
use crate::style::JadeStyled;

impl Editor {
    // ---------- リンクのプレビュー ----------

    /// マウスが動いた: `[[リンク]]` の上なら少し待ってプレビューを出し、外れたら少し待って閉じる（Electron 版と同じ）。
    /// `now`（Ctrl を押している）なら待たずに出す。記号を見せているリンク（カーソルの行・「記号を常に表示」）は、
    /// 文字を打つ邪魔にならないよう、Ctrl を押したときだけ出す（Electron 版の previewWanted と同じ）
    pub(super) fn hover(
        &mut self,
        offset: Option<usize>,
        pos: Point<Pixels>,
        now: bool,
        cx: &mut Context<Self>,
    ) {
        let target = offset.and_then(|o| match self.span_at(o) {
            Some(SpanKind::Wiki(t)) => Some(t),
            _ => None,
        });
        if target == self.hover_link {
            return;
        }
        self.hover_seq += 1;
        self.hover_link = target.clone();
        // 乗っているリンクが変わった: 前のリンクの題の吹き出しを残さない（render.rs の tip_gen）
        self.tip_gen += 1;
        cx.notify();
        // 小窓はリンクの左端・下端に合わせて置く（リンクの位置が分からなければマウスの位置）
        let at_mouse = Bounds::new(pos, size(px(0.), px(12.)));
        (self.hover_pos, self.hover_hit) = offset
            .and_then(|o| self.link_bounds(o))
            .unwrap_or((at_mouse, at_mouse));
        let Some(target) = target else {
            // リンクから離れた: 小窓へ動かす間に閉じないよう、少し待ってから閉じる（Electron 版と同じ）
            self.hide_preview_later(cx);
            return;
        };
        // 小窓を出したまま、同じリンクに戻った
        if self
            .link_preview
            .as_ref()
            .is_some_and(|p| p.target == target)
        {
            return;
        }
        if self.link_preview.take().is_some() {
            cx.notify();
        }
        let raw = offset.is_some_and(|o| {
            preview::show_marks()
                || self.buffer.line_of(o) == self.buffer.line_of(self.selection.head)
        });
        if !preview_wanted(crate::prefs::str_of("linkPreview").as_deref(), now, raw) {
            return;
        }
        if now {
            self.show_preview(self.hover_pos, self.hover_hit, target, cx);
            return;
        }
        let seq = self.hover_seq;
        let (pos, hit) = (self.hover_pos, self.hover_hit);
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(500))
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.hover_seq != seq {
                    return; // その間にマウスが動いた
                }
                this.show_preview(pos, hit, target, cx);
            });
        })
        .detach();
    }

    /// 本文の位置にあるリンクの、画面上の枠: （小窓を置く枠, リンクの当たりの枠）。
    /// 置く枠は、左は始まりの文字の左、上は始まりの段の上、下は終わりの文字の段の下。折り返して何段かになったリンクは、
    /// 終わりの段までを含める（小窓がどの段にも被らないように）。
    /// 当たりの枠は、小窓を閉じる見張りが「リンクに乗っている」と見る範囲で、折り返した段（本文の左の端から始まる）も含める（link_hit）。
    /// どちらも前の描画の配置から求める
    fn link_bounds(&self, offset: usize) -> Option<(Bounds<Pixels>, Bounds<Pixels>)> {
        let line = &self.lines[self.buffer.line_of(offset)];
        let col = offset - line.src;
        let span = line
            .spans
            .iter()
            .find(|s| s.range.start <= col && col < s.range.end)?;
        let start = self.caret_bounds(line.src + span.range.start)?;
        // 終わりの文字（リンクの最後の 1 字）の枠。求められなければ（行を描いていない）始まりだけ
        let end = line.text[..span.range.end.min(line.text.len())]
            .char_indices()
            .next_back()
            .and_then(|(i, _)| self.caret_bounds(line.src + i));
        let line_left = self.caret_bounds(line.src).map(|b| b.left());
        let area_right = self.list_state.viewport_bounds().right();
        Some((
            link_extent(start, end),
            link_hit(start, end, line_left, area_right),
        ))
    }

    /// リンクに乗ったまま Ctrl を押した: 待たずに出す（Electron 版と同じ）
    pub(super) fn preview_on_ctrl(&mut self, cx: &mut Context<Self>) {
        if self.link_preview.is_some()
            || crate::prefs::str_of("linkPreview").as_deref() == Some("off")
        {
            return;
        }
        if let Some(target) = self.hover_link.clone() {
            self.hover_seq += 1;
            self.show_preview(self.hover_pos, self.hover_hit, target, cx);
        }
    }

    /// プレビューを閉じる（Esc・入力・スクロールなど）
    pub fn close_preview(&mut self, cx: &mut Context<Self>) {
        self.hover_seq += 1;
        if self.link_preview.take().is_some() {
            cx.notify();
        }
    }

    /// プレビューの中身を、アプリに頼む（EditorEvent::WantPreview。返事は show_preview_content）。
    /// ここ（update の中）では、アプリの物を読まない
    fn show_preview(
        &mut self,
        pos: Bounds<Pixels>,
        hit: Bounds<Pixels>,
        target: jade_core::links::WikiTarget,
        cx: &mut Context<Self>,
    ) {
        let seq = self.hover_seq;
        self.preview_wanted = Some((seq, pos, hit, target.clone()));
        cx.emit(EditorEvent::WantPreview { target, seq });
    }

    /// アプリが求めたプレビューの中身（出さないなら None）。頼んだ後にマウスが動いていたら・別のリンクなら出さない
    pub fn show_preview_content(
        &mut self,
        seq: u64,
        target: &jade_core::links::WikiTarget,
        content: Option<PreviewContent>,
        cx: &mut Context<Self>,
    ) {
        let Some((want_seq, pos, hit, want)) = self.preview_wanted.take() else {
            return;
        };
        if want_seq != seq || seq != self.hover_seq || &want != target {
            return;
        }
        let target = want;
        let Some(content) = content else {
            return;
        };
        let (head, body, body_h, sub) = match content {
            PreviewContent::Missing => (None, None, px(0.), None),
            PreviewContent::Memo {
                title,
                folder,
                path,
                text,
                found,
            } => {
                // 本文と同じ見た目で、文字は少し小さく（style.css の .lp-body: calc(var(--fs-doc) * .9)）
                let zoom = self.zoom * 0.9;
                let body_h = px(0.);
                let init = EditorInit {
                    // 題と同じ先頭の見出しを控えめにしないよう、ファイル名は渡さない
                    file: String::new(),
                    path,
                    folder: folder.clone(),
                    is_new: false,
                    body: text,
                    raw_frontmatter: None,
                    updated_ms: 0.,
                    readonly: true,
                    link_exists: Rc::new(|_| true),
                    heading_source: Rc::new(|_| Vec::new()),
                    zoom,
                };
                let editor = cx.new(|cx| {
                    let mut e = Editor::new(init, cx);
                    e.preview_body = true;
                    e
                });
                // 中のリンクのクリック: そのリンク先へ移り、小窓を閉じる（Electron 版の linkClicks と同じ）
                let sub = cx.subscribe(&editor, |this, _, event: &EditorEvent, cx| {
                    if let EditorEvent::OpenSpan(kind) = event {
                        this.close_preview(cx);
                        cx.emit(EditorEvent::OpenSpan(kind.clone()));
                    }
                });
                (
                    Some((title, folder, found)),
                    Some(editor),
                    body_h,
                    Some(sub),
                )
            }
        };
        // Esc・入力・移動など、どのキーでも閉じる（Electron 版と同じ）。割り当てのあるキー（Ctrl+Home など）は
        // 要素のキーの受け口に届かないので、打ったキーを見張る。Ctrl+キーなら、Ctrl を押した知らせで出し直さない
        let keys = cx.observe_keystrokes(|this, ev, _, cx| {
            if ev.keystroke.modifiers.control {
                this.ctrl_down = true;
            }
            this.close_preview(cx);
        });
        self.link_preview = Some(LinkPreview {
            pos,
            hit,
            target,
            head,
            body,
            body_h,
            chrome: Rc::new(Cell::new(None)),
            hovered: false,
            measured: false,
            _subscriptions: sub.into_iter().chain([keys]).collect(),
        });
        // 小窓を出す前に出ていたリンクの題の吹き出しも、消す（render.rs の tip_gen・link_tips_off）
        self.tip_gen += 1;
        cx.notify();
        self.fit_preview_height(cx);
    }

    /// 小窓の中に置く見張り。リンクから文字の行を通らずに本文の外・ウィンドウの外へマウスが出たら、
    /// リンクの上を離れたことにして閉じる（linkpreview.js 244 行の mouseout。行の上の動きは行の on_mouse_move が見る）。
    /// 描くたびに、マウスがリンクと小窓を囲む範囲の外か、ウィンドウの外かを見る（ウィンドウから出ると描き直される）
    fn preview_leave_watch(
        &self,
        link: Bounds<Pixels>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let weak = cx.entity().downgrade();
        canvas(
            move |card, window, _| {
                let m = window.mouse_position();
                !window.is_window_hovered() || !card.union(&link).contains(&m)
            },
            move |_, left, window, cx| {
                if !left {
                    return;
                }
                let weak = weak.clone();
                window.defer(cx, move |_, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        this.hover_link = None;
                        this.hide_preview_later(cx);
                    });
                });
            },
        )
        .absolute()
        .size_full()
    }

    /// 250ms 後に、マウスが小窓にもそのリンクにも乗っていなければ、小窓を閉じる
    fn hide_preview_later(&mut self, cx: &mut Context<Self>) {
        if self.link_preview.is_none() {
            return;
        }
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(250))
                .await;
            let _ = this.update(cx, |this, cx| {
                let keep = this
                    .link_preview
                    .as_ref()
                    .is_some_and(|p| p.hovered || this.hover_link.as_ref() == Some(&p.target));
                if !keep && this.link_preview.take().is_some() {
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// 出した小窓の中身の高さを、中身に合わせる（Electron 版の小窓は中身の高さで、420px で止まり中でスクロールする）。
    /// 中身の欄を最小（一覧が 1px）にして描き、行の一覧のスクロールの幅から中身の高さを求める。
    /// 小窓の、中身の欄を除いた高さ（chrome）が描かれるのも待つ。求めるまでは小窓を見せない
    fn fit_preview_height(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            for _ in 0..10 {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(16))
                    .await;
                let done = this.update(cx, |this, cx| {
                    let Some(p) = this.link_preview.as_mut() else {
                        return true;
                    };
                    let Some(chrome) = p.chrome.get() else {
                        return false; // まだ描いていない
                    };
                    let Some(body) = &p.body else {
                        p.measured = true;
                        cx.notify();
                        return true;
                    };
                    let list = body.read(cx).list_state();
                    let viewport = list.viewport_bounds().size.height;
                    if viewport <= px(0.) {
                        return false; // まだ描いていない
                    }
                    let content = viewport + list.max_offset_for_scrollbar().height;
                    p.body_h = content.min(preview_body_cap(chrome));
                    p.measured = true;
                    cx.notify();
                    true
                });
                if done.unwrap_or(true) {
                    break;
                }
            }
        })
        .detach();
    }

    /// 小窓（Electron 版の #link-preview。style.css 852〜864 行、shapes.css 383〜388・652 行）
    pub(super) fn render_link_preview(&self, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        let p = self.link_preview.as_ref()?;
        let target = p.target.clone();
        let open = cx.listener(move |this, _: &gpui::ClickEvent, _, cx| {
            this.close_preview(cx);
            cx.emit(EditorEvent::OpenSpan(SpanKind::Wiki(target.clone())));
        });
        let frame = crate::shape::is_frame();
        let note = p.head.as_ref().is_some_and(|(_, _, found)| !found);
        // 編集欄の中に、リンクの左端にそろえて、リンクの 6px 下へ置く（下に入らず、上に入れば上。編集欄の外にははみ出さない。
        // Electron 版の place と同じ）。下にも上にも全部は入らないときは、リンクに被せず、空きに合わせて中身の欄を縮める
        // （preview_place）。浮かせる仕組み（deferred）の中では、中身の編集欄の行の一覧が描かれないため、編集欄の上に重ねて描く。
        // 縮めるのは描くときだけで、`p.body_h`（中身の自然な高さ）は書き換えない（リンクを変えても、置き直しで元の高さに戻る）。
        // 置き方が使う小窓の高さは、描いた結果（chrome）と中身の欄の高さから求める（式の見積もりは、描く小窓より 12px ほど大きかった）
        let area = self.list_state.viewport_bounds();
        let w = px(560.).min((area.size.width - px(16.)).max(px(200.)));
        let chrome = p
            .chrome
            .get()
            .unwrap_or_else(|| preview_chrome_estimate(frame, p.head.is_some(), note));
        let has_body = p.body.is_some();
        let h = chrome
            + if has_body {
                p.body_h + px(PREVIEW_BODY_PAD)
            } else {
                px(0.)
            };
        let shrink = (p.body_h - px(PREVIEW_MIN_BODY_H)).max(px(0.));
        let placed = preview_place(p.pos, area, size(w, h), shrink);
        // 中身の欄: 一覧の高さ（縮めた分を引く）に、上下の余白（.lp-body の padding 4px・10px）を足す。求めるまでは、一覧が 1px
        let body_box = if !has_body {
            px(0.)
        } else if p.measured {
            p.body_h - (h - placed.height) + px(PREVIEW_BODY_PAD)
        } else {
            px(1. + PREVIEW_BODY_PAD)
        };
        let card = div()
            .id("link-preview")
            // 下の本文の行へマウスの動きを通さない（小窓の上にいる間は閉じない）
            .occlude()
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                if let Some(p) = &mut this.link_preview {
                    p.hovered = *hovered;
                }
                if !*hovered {
                    this.hide_preview_later(cx);
                }
            }))
            // 小窓の外を押したら閉じる（linkpreview.js 250 行の mousedown）
            .on_mouse_down_out(cx.listener(|this, _, _, cx| this.close_preview(cx)))
            .child(self.preview_leave_watch(p.hit, cx))
            .relative()
            .w_full()
            .flex()
            .flex_col()
            .rounded(crate::shape::radius_lg())
            .border_1()
            // 窓枠: 線は操作していない枠と同じ色。題とフォルダ名は上の線に乗せる（shapes.css 303・384 行）
            .border_color(if frame {
                crate::shape::fr_rest()
            } else {
                theme::border()
            })
            .bg(theme::panel())
            .float_shadow()
            .text_color(theme::text())
            .when(frame, |d| d.pt(px(PREVIEW_FRAME_PAD)))
            .when(!frame, |d| d.overflow_hidden())
            // 中身の高さを求めるまでは見せない（fit_preview_height）
            .when(!p.measured, |d| d.opacity(0.));
        let card = match &p.head {
            // まだ無いメモ: 案内だけ（クリックで作る。.lp-missing）
            None => card.child(
                div()
                    .id("link-preview-missing")
                    .cursor_pointer()
                    .px(px(12.))
                    .py(px(8.))
                    .font_ui()
                    .text_size(style::fs_sm())
                    .text_color(theme::muted())
                    .on_click(open)
                    .child(crate::i18n::tf!(
                        "「{target}」はまだ無いメモです（クリックで作成）",
                        target = p.target.target
                    )),
            ),
            Some((title, folder, found)) => {
                // 題とフォルダ名（.lp-head・.lp-title・.lp-folder）。題のクリックでそのメモを開く
                let on_line = |d: gpui::Div| d.when(frame, |d| d.px(px(5.)).bg(theme::panel()));
                let head = div()
                    .id("link-preview-title")
                    .group("lp-head")
                    .flex()
                    .items_baseline()
                    .gap(px(8.))
                    .cursor_pointer()
                    .font_ui()
                    .text_size(style::fs_sm())
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .on_click(open)
                    .map(|d| {
                        if frame {
                            d.absolute()
                                .top(px(-9.))
                                .left(px(10.))
                                .right(px(10.))
                                .line_height(px(16.))
                        } else if crate::shape::is_block() {
                            d.px(px(12.)).py(px(7.)).bg(crate::shape::blk())
                        } else {
                            d.px(px(12.))
                                .py(px(7.))
                                .border_b_1()
                                .border_color(theme::border())
                        }
                    })
                    .child(on_line(
                        div()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .when(frame, |d| d.text_color(theme::accent_text()))
                            .group_hover("lp-head", |s| s.text_color(theme::link()).underline())
                            .child(title.clone()),
                    ))
                    .child(on_line(
                        div()
                            .ml_auto()
                            .flex_none()
                            .whitespace_nowrap()
                            .text_color(theme::muted())
                            .font_weight(gpui::FontWeight::NORMAL)
                            .text_size(style::fs_xs())
                            .child(folder.clone()),
                    ));
                card.child(head)
                    // 見出しが見つからなければ、メモ全体を出していると知らせる（.lp-note）
                    .when(!found, |d| {
                        d.child(
                            div()
                                .px(px(12.))
                                .py(px(6.))
                                .font_ui()
                                .text_size(style::fs_xs())
                                .text_color(theme::muted())
                                .child(crate::i18n::tf!(
                                    "見出し「{heading}」が見つかりません（メモ全体を出しています）",
                                    heading = p.target.heading
                                )),
                        )
                    })
                    // 中身（.lp-body の padding: 4px 14px 10px。左右の余白は中の編集欄の紙の余白で付く）
                    .children(p.body.clone().map(|body| {
                        // 乗せている間だけ細いスクロールバー（scrollbar.rs）
                        let list = body.read(cx).list_state();
                        div().h(body_box).pt(px(4.)).pb(px(10.)).child(
                            crate::scrollbar::scroll_list(
                                "lp-body-sb",
                                gpui::div().size_full().child(body),
                                list,
                                crate::scrollbar::Base::Main,
                            ),
                        )
                    }))
            }
        };
        let at = placed.at;
        let chrome_cell = p.chrome.clone();
        Some(
            div()
                .absolute()
                .left(at.x)
                .top(at.y)
                .w(w)
                .child(card)
                // 描いた小窓の高さから、頼んだ中身の欄の高さを引いて、題・注記・枠線の高さを覚える（次の置き直しが使う）
                .child(
                    canvas(
                        move |bounds, _, _| chrome_cell.set(Some(bounds.size.height - body_box)),
                        |_, _, _, _| {},
                    )
                    .absolute()
                    .size_full(),
                )
                .into_any_element(),
        )
    }

    // ---------- [[ の補完 ----------

    /// [[ の補完の候補（すべてのメモ）を差し替える
    pub fn set_link_names(&mut self, names: Rc<Vec<complete::LinkName>>) {
        self.link_names = names;
    }

    /// # の補完の候補（使われているタグと、付いたメモの数）を差し替える
    pub fn set_tag_names(&mut self, tags: Rc<Vec<(String, usize)>>) {
        self.tag_names = tags;
    }

    /// [[メモ名# の補完で、メモ名から見出しの一覧を求めるものを差し替える
    pub fn set_heading_source(&mut self, f: HeadingSource) {
        self.heading_source = f;
    }

    /// カーソルの前の字が、補完を出す形（`[[メモ名#検索語`・`[[検索語`・`#検索語`・`/検索語`）なら、その種類・置き換えを
    /// 始める位置（本文の位置）・検索語・見出しのリンク先。選んでいるとき・コードの中・本文の外や字の途中の位置では None
    fn completion_query(&self) -> Option<CompletionQuery<'_>> {
        let head = self.selection.head;
        // 本文の外・字の途中の位置なら、切り出さずに補完をやめる（選択を置く所で収めるが、ここでも落とさない。R109）
        if !self.selection.is_empty()
            || head > self.buffer.len()
            || !self.buffer.text().is_char_boundary(head)
        {
            return None;
        }
        let line_ix = self.buffer.line_of(head);
        let line = self.buffer.line_range(line_ix);
        // コードの行とインラインコードの中では出さない
        let in_code =
            matches!(
                self.lines.get(line_ix).map(|l| &l.kind),
                Some(LineKind::Code)
            ) || complete::in_inline_code(&self.buffer.text()[line.clone()], head - line.start);
        if in_code {
            return None;
        }
        let before = &self.buffer.text()[line.start..head];
        let at = |kind, start: usize, q, target| CompletionQuery {
            kind,
            start: line.start + start,
            q,
            target,
        };
        if let Some((target, start, q)) = complete::wiki_heading_query(before) {
            Some(at(CompletionKind::Heading, start, q, target))
        } else if let Some((start, q)) = complete::wiki_query(before) {
            Some(at(CompletionKind::Link, start, q, ""))
        } else if let Some((start, q)) = complete::tag_query(before) {
            Some(at(CompletionKind::Tag, start, q, ""))
        } else {
            slash::slash_query(before).map(|(start, q)| at(CompletionKind::Slash, start, q, ""))
        }
    }

    /// 出している補完が、今のカーソル・本文でも成り立つか（カーソルの前の字が、同じ種類・同じ始めの位置の補完の形のまま）。
    /// 補完は打ったときに作り、覚えた始めの位置からカーソルまでを、候補を選ぶときに置き換える。元に戻す・カーソルを置く・
    /// 外の書き換えなど、補完を通らずにカーソルや本文が変わると、始めの位置がカーソルより後ろに残り、逆の範囲を置き換えようとして
    /// アプリが落ちた（2.5.0 から。「[[」→ Ctrl+Z → Enter）。補完を読む所（選ぶ・候補を動かす・描く）は、先にこれで確かめる
    pub(super) fn completion_live(&self) -> bool {
        let Some(c) = &self.completion else {
            return false;
        };
        self.completion_query()
            .is_some_and(|q| q.kind == c.kind && q.start == c.start)
    }

    /// 成り立たなくなった補完を閉じる（completion_live）
    pub(super) fn drop_stale_completion(&mut self) {
        if self.completion.is_some() && !self.completion_live() {
            self.completion = None;
        }
    }

    /// 本文を変えた後: カーソルの前が `[[検索語` か `#検索語` なら候補を出し、そうでなければ閉じる
    pub(super) fn update_completion(&mut self) {
        const MAX_ITEMS: usize = 8;
        let Some(CompletionQuery {
            kind,
            start,
            q,
            target,
        }) = self.completion_query()
        else {
            self.completion = None;
            return;
        };
        let mut headings = Vec::new();
        let mut items = match kind {
            CompletionKind::Heading => {
                headings = (self.heading_source)(target);
                complete::filter_headings(q, &headings)
            }
            CompletionKind::Link => {
                let own = self.file.to_lowercase();
                crate::quick_open::rank(
                    q,
                    self.link_names
                        .iter()
                        .enumerate()
                        // 自分自身へのリンクは候補にしない（Electron 版と同じ）
                        .filter(|(_, n)| {
                            format!("{}/{}.md", n.folder, n.title).to_lowercase() != own
                        })
                        // 更新日時は持たないので、同じ点なら名前の順（rank の最後の並べ方）
                        .map(|(i, n)| (i, n.title.as_str(), n.folder.as_str(), 0.0)),
                    &[],
                )
            }
            CompletionKind::Tag => {
                complete::rank_tags(q, self.tag_names.iter().map(|(t, _)| t.as_str()))
            }
            CompletionKind::Slash => slash::slash_matches(q),
        };
        // 書式の一覧は 60 件まで出す（slash.js 60 行の maxRenderedOptions。言語別のコードブロックまで、スクロールで見られる）。
        // 前は 20 件で、挿入の項目が 22 になって「今日の日付」「変数」が切れていた
        items.truncate(if matches!(kind, CompletionKind::Slash) {
            60
        } else {
            MAX_ITEMS
        });
        // 同じ補完（同じ所から始まる同じ種類）を打ち続けている間は、窓の向きを保つ。打った字が折り返してカーソルの
        // 段が下がると、下と上の空きが入れ替わって、窓が上下に跳ねた（R182 の続き）
        let kept = self
            .completion
            .as_ref()
            .filter(|c| c.start == start && c.kind == kind);
        let above = kept.and_then(|c| c.above.get());
        let row_h = kept.and_then(|c| c.row_h.get());
        self.completion = (!items.is_empty()).then_some(Completion {
            kind,
            start,
            headings,
            items,
            cursor: 0,
            scroll: gpui::ScrollHandle::new(),
            above: std::cell::Cell::new(above),
            row_h: std::cell::Cell::new(row_h),
        });
    }

    /// 補完を出していれば、選ぶ候補を動かして true
    pub(super) fn step_completion(&mut self, delta: isize, cx: &mut Context<Self>) -> bool {
        // 成り立たなくなった補完は閉じ、キーはふつうに（カーソルを動かす）
        self.drop_stale_completion();
        let Some(c) = &mut self.completion else {
            return false;
        };
        let n = c.items.len() as isize;
        c.cursor = (c.cursor as isize + delta).rem_euclid(n) as usize;
        c.scroll.scroll_to_item(c.cursor);
        cx.notify();
        true
    }

    /// 補完を出していれば、選んだ候補を入れて true。
    /// リンクは、すぐ後ろに `]]` が無ければ足す。タグは `#タグ` にする
    pub(super) fn accept_completion(&mut self, cx: &mut Context<Self>) -> bool {
        // 成り立たなくなった補完は、何も置き換えずに閉じ、キーはふつうに（Enter なら改行）
        self.drop_stale_completion();
        let Some(c) = self.completion.take() else {
            return false;
        };
        let Some(&i) = c.items.get(c.cursor) else {
            return false;
        };
        let head = self.selection.head;
        let (text, caret_end) = match c.kind {
            CompletionKind::Link => {
                let Some(n) = self.link_names.get(i) else {
                    return false;
                };
                if self.buffer.text()[head..].starts_with("]]") {
                    (n.insert.clone(), n.insert.len() + 2)
                } else {
                    let t = format!("{}]]", n.insert);
                    let len = t.len();
                    (t, len)
                }
            }
            CompletionKind::Heading => {
                let Some(h) = c.headings.get(i) else {
                    return false;
                };
                if self.buffer.text()[head..].starts_with("]]") {
                    (h.clone(), h.len() + 2)
                } else {
                    let t = format!("{h}]]");
                    let len = t.len();
                    (t, len)
                }
            }
            CompletionKind::Tag => {
                let Some((t, _)) = self.tag_names.get(i) else {
                    return false;
                };
                let t = format!("#{t}");
                let len = t.len();
                (t, len)
            }
            CompletionKind::Slash => {
                // 打った「/…」を消してから、書式を入れる。消すのを守りが断ったら、書式は入れない
                //   （「/…」を残したまま、その後ろに書式を入れてしまう）
                if self.try_edit_with(
                    c.start..head,
                    "",
                    Selection::caret(c.start),
                    EditKind::Other,
                    cx,
                ) {
                    self.run_slash(slash::COMMANDS[i].action, cx);
                }
                return true;
            }
        };
        let after = Selection::caret(c.start + caret_end);
        // 置き換えの後に続ける処理は無い。守りが断っても（候補は入らない。reject_edit が知らせる）、キーは確定に使ったものとして
        //   true を返す（false にすると、Enter・Tab がふつうのキーとして改行・字下げを入れる）
        self.try_edit_with(c.start..head, &text, after, EditKind::Other, cx);
        // 入れた後は、補完を閉じる（次に字を打つまで出さない）。CodeMirror 6 は、候補を入れる書き換えを input.complete にし、
        //   activateOnCompletion（既定は false）でなければ、その書き換えで補完を閉じる（@codemirror/autocomplete dist/index.js
        //   950〜960 行の getUpdateType と、972 行の Reset）。after_edit の update_completion は、入れた「#タグ」を「#検索語」と読んで、
        //   同じ候補で窓を出し直していた（Enter を何度押しても同じ置き換えを繰り返し、改行にならない。R213）。
        //   / の書式は、書式が入れた字（「[[」）で補完を出す（format.js 191 行の startCompletion）ので、上で返して閉じない
        self.completion = None;
        true
    }

    pub(super) fn on_close_completion(
        &mut self,
        _: &CloseCompletion,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.completion.take().is_some() {
            cx.notify();
        } else if self.has_extra() {
            // 足したカーソルを消して、主のカーソルだけにする
            self.extra.clear();
            cx.notify();
        } else if self.leave_table(cx) {
            // 表の中なら、表の直後の行へ出る
        } else if !self.selection.is_empty() {
            // 範囲を選んでいれば、head の所へ畳む（@codemirror/commands dist/index.js 1164 行 simplifySelection。R152）
            self.move_to(self.selection.head, false, cx);
        } else {
            cx.propagate();
        }
    }

    /// 補完の候補の一覧（カーソルの下に出す）
    pub(super) fn render_completion(
        &self,
        caret: Option<Bounds<Pixels>>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<gpui::AnyElement> {
        let c = self.completion.as_ref()?;
        let window_h = window.viewport_size().height;
        let caret = caret?;
        // 一覧は高さ min(50vh, 360px) まで（style.css 807 行）。下に入らなければ上へ返し、空きに合わせて縮める（R182）。
        //   向きは、一覧の実際の高さで決める（前の描画の、スクロールの中身の高さ。作り直した直後は、前の 1 行の高さ × 候補の数）。
        //   まだ 1 度も描いていなければ上限の高さ
        let cap = px(360.).min(window_h * 0.5);
        let drawn = c.scroll.bounds().size.height + c.scroll.max_offset().height;
        if drawn > px(0.) && !c.items.is_empty() {
            c.row_h.set(Some(drawn / c.items.len() as f32));
        }
        let wanted = c
            .row_h
            .get()
            .map_or(cap, |h| (h * c.items.len() as f32).min(cap));
        // 空きの上の端は、編集欄の上（タブの帯・タイトルバーの下）。まだ描いていなければ窓の上の端
        let top = self.list_state.viewport_bounds().top().max(px(0.));
        let place = completion_place(
            top,
            caret,
            window.viewport_size(),
            wanted,
            cap,
            c.above.get(),
        );
        if let Some(side) = side_to_keep(top, &place, caret, window.viewport_size()) {
            c.above.set(Some(side));
        }
        // 打った文字（/ や # の後ろ）。候補の名前の中の一致を強調色にする（style.css 812 行の .cm-completionMatchedText）
        let head = self.selection.head;
        let query = self
            .buffer
            .text()
            .get(c.start..head)
            .unwrap_or("")
            .trim_start_matches(['/', '#']);
        let rows = c.items.iter().enumerate().filter_map(|(i, &idx)| {
            let (label, detail, icon) = match c.kind {
                CompletionKind::Link => {
                    let n = self.link_names.get(idx)?;
                    (n.title.clone(), n.folder.clone(), None)
                }
                CompletionKind::Heading => (c.headings.get(idx)?.clone(), String::new(), None),
                CompletionKind::Tag => {
                    let (t, n) = self.tag_names.get(idx)?;
                    (format!("#{t}"), crate::i18n::tf!("{n}件", n = n), None)
                }
                CompletionKind::Slash => {
                    let s = slash::COMMANDS.get(idx)?;
                    (
                        crate::i18n::tr(s.label).to_owned(),
                        s.key.to_owned(),
                        Some(s.action.icon()),
                    )
                }
            };
            // ブロック・帳面の選んでいる行は、塗りの上なので行の字の色のまま（shapes.css 651 行・themes.css 596 行）
            let plain = i == c.cursor && (shape::is_block() || crate::ledger::on());
            let matched = matched_range(&label, query).filter(|_| !plain).map(|r| {
                (
                    r,
                    gpui::HighlightStyle {
                        color: Some(theme::accent_text().into()),
                        ..Default::default()
                    },
                )
            });
            Some(
                // 行は余白 4px 10px・角丸、選んでいる行は強調色 14% の地（style.css 808・809 行）
                div()
                    .id(("complete", i))
                    .px(px(10.))
                    .py(px(4.))
                    .rounded(shape::radius())
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .cursor_pointer()
                    .when(i == c.cursor, |d| d.bg(theme::tint(theme::accent(), 14.)))
                    // 形ごとの行（ブロックは広い余白と強調色の選択、帳面は黒地の選択。shape::complete_row）
                    .map(|d| crate::shape::complete_row(d, i == c.cursor))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            if let Some(c) = &mut this.completion {
                                c.cursor = i;
                            }
                            this.accept_completion(cx);
                        }),
                    )
                    // / の一覧は名前の前にアイコン（style.css 810 行の .cm-slash-icon。補助の色）
                    .when_some(icon, |d, icon| {
                        d.child(
                            div()
                                .text_color(theme::muted())
                                .child(crate::icons::icon(icon, 14.)),
                        )
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .child(crate::ellipsis::ellipsis(label).with_highlights(matched)),
                    )
                    // キー・フォルダ・件数は右に寄せて小さく（style.css 811 行の .cm-completionDetail）
                    .when(!detail.is_empty(), |d| {
                        d.child(
                            div()
                                .flex_none()
                                .pl(px(16.))
                                .text_size(style::fs_xs())
                                .text_color(crate::shape::complete_sub(i == c.cursor))
                                .child(detail),
                        )
                    }),
            )
        });
        // 箱は地がメニューの色・角丸・浮く影・余白 4px、字は画面の字体の小（style.css 806 行）。
        // 一覧は completion_place が決めた高さまで、それより多い候補はスクロールする（807 行）
        let list = div()
            .id("complete-list")
            .min_w(px(240.))
            .max_w(px(700.))
            .max_h(place.list_max_h)
            .overflow_y_scroll()
            .track_scroll(&c.scroll)
            .children(rows);
        let popup = div()
            // 下の本文の行へクリックを通さない（通すとカーソルが動いて、補完が閉じる）
            .occlude()
            .p(px(4.))
            .rounded(shape::radius_lg())
            .border_1()
            .border_color(theme::border())
            .bg(theme::panel())
            .float_shadow()
            .font_ui()
            .text_size(style::fs_sm())
            .line_height(gpui::relative(1.5))
            // 窓枠は上の線に「入力候補」、ブロックは線と余白を消す（shape::complete_box）
            .map(crate::shape::complete_box)
            .child(crate::scrollbar::scroll_handle(
                "complete-list-sb",
                list,
                c.scroll.clone(),
                crate::scrollbar::Base::Main,
            ));
        // 縦は completion_place で収めてあるので、横だけ窓の内側 8px に寄せる（右の端で打ったとき）
        Some(
            deferred(
                anchored()
                    .anchor(place.corner)
                    .position(place.at)
                    .snap_to_window_with_margin(px(COMPLETE_MARGIN))
                    .child(popup),
            )
            .into_any_element(),
        )
    }
}

/// 入力候補の窓と、窓の端の間
const COMPLETE_MARGIN: f32 = 8.;
/// 入力候補の窓と、カーソルの行の間
const COMPLETE_GAP: f32 = 2.;
/// 入力候補の窓の、一覧のほかの高さ（余白 4px・線 1px。窓枠は上の余白が 10px で、名前の札が線から 8px 上へ出る）
const COMPLETE_CHROME: f32 = 28.;
/// 保っている向きで、一覧がこれより低くしか入らないなら、向きを決め直す（候補 3 行の高さ。1 行はおよそ 30px）。
/// 打った字が折り返して上下の空きが 1 行分入れ替わっても、数行より多く入るうちは跳ねない（R182）
const COMPLETE_MIN_LIST: f32 = 90.;

/// 入力候補の窓の置き場所
#[derive(Debug, PartialEq)]
struct CompletePlace {
    /// 窓の角を置く所（窓の中の位置）
    at: Point<Pixels>,
    /// `at` に置く角（下に出すなら左上、上に出すなら左下）
    corner: gpui::Corner,
    /// 一覧の高さの上限
    list_max_h: Pixels,
}

/// 入力候補の窓を、カーソルの行の下に出す。下に入らず、上の方が広ければ、カーソルの行の上に出す
/// （CodeMirror の候補の窓と同じ。Electron 版）。どちらでも、打っている行に重ねず、窓の端から 8px 内に収める。
/// 収まらない分は一覧を縮めてスクロールさせる。元は下の端を基準にしたまま上へ返したので、打っている行に重なり、
/// 窓の下の端で切れた（R182）。`caret` はカーソルの枠、`viewport` は窓の中の大きさ、`wanted` は一覧の実際の高さ
/// （上限で切った物）、`list_cap` は一覧の高さの上限。`keep_above` は、開いてから保っている向き（初めは None）。
/// 保っている向きに一覧が丸ごと入るか、数行（COMPLETE_MIN_LIST）より多く入るうちは保つ。数行より低くしか入らず、反対の方が
/// 広いときだけ返す（反対に丸ごと入るだけでは返さない。窓に余裕があると、丸ごと入るのが片方だけになる所をスクロールで
/// 行き来するたびに返った。ui-fix3b のレビュー）。CodeMirror 6 の @codemirror/view の tooltip は
/// 「入らず反対が広ければ返す」だが、それだけだと、一覧が上下どちらにも丸ごと入らないとき、打った字が折り返して
/// 上下の空きが入れ替わるたびに返った（R182 が戻った。ui-fix3 のレビュー）。返った後は、返った向きで同じ決めをするので、
/// 境目の空きで行き来しない。
/// 上の空きは、窓の上の端ではなく `top`（編集欄の上の端。タブの帯・タイトルバーの下）から数える。窓の上の端から数えると、
/// 上に出した窓の上の端（窓枠の名前の札）がタブの題に重なった（無作為の操作の種 303。Electron 版の CodeMirror は窓の全体を
/// 空きにするので、わざと違える。docs/PARITY.md）。下の端と横は、窓の端のまま
fn completion_place(
    top: Pixels,
    caret: Bounds<Pixels>,
    viewport: gpui::Size<Pixels>,
    wanted: Pixels,
    list_cap: Pixels,
    keep_above: Option<bool>,
) -> CompletePlace {
    let gap = px(COMPLETE_GAP);
    let margin = px(COMPLETE_MARGIN);
    let chrome = px(COMPLETE_CHROME);
    let below = viewport.height - caret.bottom() - gap - margin;
    let above = caret.top() - top - gap - margin;
    let fit = |space: Pixels| (space - chrome).min(list_cap).max(px(0.));
    let whole = |space: Pixels| space - chrome >= wanted;
    // 数行より低くしか入らない（一覧が数行より短ければ、丸ごと入らない）
    let cramped = |space: Pixels| fit(space) < wanted.min(px(COMPLETE_MIN_LIST));
    // 保っている向き `here` から、反対の `there` へ返すか
    let flip = |here: Pixels, there: Pixels| !whole(here) && cramped(here) && there > here;
    let put_below = match keep_above {
        Some(false) => !flip(below, above),
        Some(true) => flip(above, below),
        None => whole(below) || below >= above,
    };
    if put_below {
        CompletePlace {
            at: point(caret.left(), caret.bottom() + gap),
            corner: gpui::Corner::TopLeft,
            list_max_h: fit(below),
        }
    } else {
        CompletePlace {
            at: point(caret.left(), caret.top() - gap),
            corner: gpui::Corner::BottomLeft,
            list_max_h: fit(above),
        }
    }
}

/// 覚えておく窓の向き（上に出したなら true）。カーソルの枠が空き（`top` から窓の下の端まで）の中に無いとき（古い配置から
/// 来た枠・窓の外や編集欄の上へ流れた行）は、その枠で決めた向きを覚えない（次の描画で、空きの中の枠から決め直す。ui-fix3b の
/// レビュー。一番下の行で「[[」が折り返すと、候補の窓が右下の隅に出た件の手前の守り）
fn side_to_keep(
    top: Pixels,
    place: &CompletePlace,
    caret: Bounds<Pixels>,
    viewport: gpui::Size<Pixels>,
) -> Option<bool> {
    let inside = caret.top() >= top
        && caret.bottom() <= viewport.height
        && caret.left() >= px(0.)
        && caret.left() <= viewport.width;
    inside.then_some(place.corner == gpui::Corner::BottomLeft)
}

#[cfg(test)]
mod complete_place_tests {
    use super::*;

    fn caret(y: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(300.), px(y)), size(px(2.), px(28.)))
    }

    #[test]
    fn below_the_line_when_it_fits() {
        // 窓の高さ 800、カーソルの行は 100〜128。下に 360 の一覧が入る
        let p = completion_place(
            px(0.),
            caret(100.),
            size(px(1280.), px(800.)),
            px(360.),
            px(360.),
            None,
        );
        assert_eq!(
            p,
            CompletePlace {
                at: point(px(300.), px(130.)),
                corner: gpui::Corner::TopLeft,
                list_max_h: px(360.),
            }
        );
    }

    #[test]
    fn above_the_line_near_the_bottom_without_covering_it() {
        // カーソルの行は 751〜779。下に入らないので、行の上の端の 2px 上を下の角にする（行に重ねない）
        let p = completion_place(
            px(0.),
            caret(751.),
            size(px(1280.), px(800.)),
            px(360.),
            px(360.),
            None,
        );
        assert_eq!(p.corner, gpui::Corner::BottomLeft);
        assert_eq!(p.at, point(px(300.), px(749.)));
        assert_eq!(p.list_max_h, px(360.));
    }

    #[test]
    fn shrinks_the_list_to_the_wider_side_in_a_low_window() {
        // 高さ 420 の窓で、行は 365〜393。上の空きは 365 − 2 − 8 = 355。一覧はそこから窓の線と余白の分を引いた高さまで
        let p = completion_place(
            px(0.),
            caret(365.),
            size(px(760.), px(420.)),
            px(210.),
            px(210.),
            None,
        );
        assert_eq!(p.corner, gpui::Corner::BottomLeft);
        assert_eq!(p.list_max_h, px(210.));
        let p = completion_place(
            px(0.),
            caret(120.),
            size(px(760.), px(300.)),
            px(150.),
            px(150.),
            None,
        );
        // 下の空きは 300 − 148 − 2 − 8 = 142、上は 110。広い下に出して、142 − 28 = 114 まで縮める
        assert_eq!(p.corner, gpui::Corner::TopLeft);
        assert_eq!(p.list_max_h, px(114.));
    }

    #[test]
    fn keeps_the_side_it_opened_on_while_the_list_fits() {
        // 窓の高さ 700。行は 319〜348 で下に出した後、折り返して 348〜377 に下がった。決め直すなら上（下 313・上 338）だが、
        // 一覧（高さ 150）は下に丸ごと入るので、開いた時の下を保つ
        let p = completion_place(
            px(0.),
            caret(348.),
            size(px(1280.), px(700.)),
            px(150.),
            px(350.),
            Some(false),
        );
        assert_eq!(p.corner, gpui::Corner::TopLeft);
        assert_eq!(p.list_max_h, px(700. - 376. - 2. - 8. - 28.));
        // 保っている向きに丸ごと入らず、反対の方が広ければ、返す
        let p = completion_place(
            px(0.),
            caret(640.),
            size(px(1280.), px(700.)),
            px(150.),
            px(350.),
            Some(false),
        );
        assert_eq!(p.corner, gpui::Corner::BottomLeft);
    }

    #[test]
    fn keeps_the_side_while_typing_wraps_even_if_the_list_fits_neither_side() {
        // R182 の元の場面（打ち続けて行が折り返すと、窓が上下に跳ねる）。窓の高さ 700。行は 319〜348 で下に出した後、
        // 折り返して 348〜377 に下がった（下 313・上 338）。一覧は上限の 350 で、どちらにも丸ごとは入らない。
        // 下にも数行より多く入るので、開いた時の下を保ち、一覧を空きに合わせて縮める。
        // 7a093cef で、この入力の「保つ」のテストを一覧 150 に書き換えて、この場面を見なくなり、跳ねが戻った（ui-fix3 のレビューの重要）
        let p = completion_place(
            px(0.),
            caret(348.),
            size(px(1280.), px(700.)),
            px(350.),
            px(350.),
            Some(false),
        );
        assert_eq!(p.corner, gpui::Corner::TopLeft);
        assert_eq!(p.list_max_h, px(700. - 376. - 2. - 8. - 28.));
    }

    #[test]
    fn does_not_flip_back_and_forth_when_scrolling_over_the_point_where_one_side_fits_whole() {
        // 窓の高さ 800、一覧は上限の 350。スクロールで行が上下に 60px ずつ行き来する。
        //   y 360: 下 402（丸ごと入る）・上 350（入らない）／y 420: 下 342（入らない）・上 410（丸ごと入る）。
        // 69bc8847 は「反対に丸ごと入る」で返したので、行き来するたびに上下に返った（ui-fix3b のレビューの重要。窓 1280×800 の
        // / の一覧で、ホイール 1 目盛りずつ 12 回行き来して 12 回返った）。保った向きに 3 行より多く入るうちは返さない
        let place = |y: f32, keep: Option<bool>| {
            completion_place(
                px(0.),
                caret(y),
                size(px(1280.), px(800.)),
                px(350.),
                px(350.),
                keep,
            )
        };
        let first = place(360., None).corner;
        assert_eq!(first, gpui::Corner::TopLeft);
        let mut keep = Some(false);
        let mut flips = 0;
        for i in 0..12 {
            let y = if i % 2 == 0 { 420. } else { 360. };
            let above = place(y, keep).corner == gpui::Corner::BottomLeft;
            if keep != Some(above) {
                flips += 1;
            }
            keep = Some(above);
        }
        assert_eq!(flips, 0, "スクロールで行き来するたびに返った");
        // 下に 3 行より多く入るので、下のまま一覧を縮める（下 342 − 28 = 314）
        assert_eq!(place(420., Some(false)).list_max_h, px(314.));
    }

    #[test]
    fn does_not_remember_the_side_when_the_caret_is_outside_the_window() {
        let vp = size(px(1280.), px(800.));
        let p = completion_place(px(0.), caret(790.), vp, px(350.), px(350.), None);
        // 窓の下の端からはみ出した枠（古い配置から来た枠など）では覚えない
        assert_eq!(side_to_keep(px(0.), &p, caret(790.), vp), None);
        assert_eq!(side_to_keep(px(0.), &p, caret(-40.), vp), None);
        // 窓の中の枠なら、決めた向きを覚える
        let p = completion_place(px(0.), caret(700.), vp, px(350.), px(350.), None);
        assert_eq!(side_to_keep(px(0.), &p, caret(700.), vp), Some(true));
        let p = completion_place(px(0.), caret(100.), vp, px(350.), px(350.), None);
        assert_eq!(side_to_keep(px(0.), &p, caret(100.), vp), Some(false));
    }

    #[test]
    fn does_not_go_back_and_forth_at_the_boundary_when_moved_by_1px() {
        // 窓の高さ 700、一覧は上限の 350（上下どちらにも丸ごとは入らない）。カーソルの行を上から下へ 1px ずつ動かし、
        // 向きを引き継ぐ。下から上へ返るのは 1 回だけ。返った所の前後を 1px ずつ行き来しても、返り直さない
        let place = |y: f32, keep: Option<bool>| {
            completion_place(
                px(0.),
                caret(y),
                size(px(1280.), px(700.)),
                px(350.),
                px(350.),
                keep,
            )
        };
        let mut keep = None;
        let mut flips = Vec::new();
        for y in 40..660 {
            let above = place(y as f32, keep).corner == gpui::Corner::BottomLeft;
            if keep.is_some_and(|k| k != above) {
                flips.push(y);
            }
            keep = Some(above);
        }
        assert_eq!(flips.len(), 1, "{flips:?}");
        let at = flips[0] as f32;
        let mut keep = Some(true);
        for y in [at, at - 1., at, at - 1., at + 1., at - 1.] {
            let above = place(y, keep).corner == gpui::Corner::BottomLeft;
            assert!(above, "y {y} で下へ返り直した");
            keep = Some(above);
        }
        // 上から下へ動かすときも、行き来しない（上に出した窓が、下の空きが広くなっても、数行より多く入るうちは保つ）
        let mut keep = Some(true);
        let mut back = Vec::new();
        for y in (40..660).rev() {
            let above = place(y as f32, keep).corner == gpui::Corner::BottomLeft;
            if keep.is_some_and(|k| k != above) {
                back.push(y);
            }
            keep = Some(above);
        }
        assert!(back.len() <= 1, "{back:?}");
    }

    #[test]
    fn flips_when_the_list_does_not_fit_and_the_other_side_is_wider() {
        // スクロールで、下に出した窓の下の空きが 85、上が 686 になった。一覧は 200 の高さが要る。
        // 保った下に丸ごと入らず、上の方が広いので上へ返す（CodeMirror 6 の @codemirror/view の tooltip と同じ）。
        // 元は 1 行入るので下のまま保ち、一覧が 47 に縮んだ（親のレビューの細かい指摘。2026-12-02）
        let p = completion_place(
            px(0.),
            caret(696.),
            size(px(1280.), px(819.)),
            px(200.),
            px(200.),
            Some(false),
        );
        assert_eq!(p.corner, gpui::Corner::BottomLeft);
        assert_eq!(p.list_max_h, px(200.));
    }

    #[test]
    fn 上に出しても_編集欄の上の端より上に出ない() {
        // 窓の高さ 600、編集欄は 80 から下（上はタイトルバー・タブの帯）。カーソルの行は 330〜358 で、一覧は上限の 300 が要る。
        //   上下どちらにも丸ごとは入らず、上の方が広いので上に出す。窓の上の端（0）までの空きで決めると、窓の上の端（名前の札は
        //   線から 8px 上へ出る）がタブの帯に掛かった（無作為の操作の種 303）
        let top = px(80.);
        let p = completion_place(
            top,
            caret(330.),
            size(px(1000.), px(600.)),
            px(300.),
            px(300.),
            None,
        );
        assert_eq!(p.corner, gpui::Corner::BottomLeft);
        let box_top = p.at.y - p.list_max_h - px(COMPLETE_CHROME);
        assert!(
            box_top >= top + px(COMPLETE_MARGIN),
            "候補の窓の上の端 {box_top:?} が、編集欄の上の端 {top:?} から {COMPLETE_MARGIN}px 内に収まらない"
        );
        // 決めた向きは覚える（カーソルの行は編集欄の中）。編集欄の上へ流れた行の枠では覚えない
        assert_eq!(
            side_to_keep(top, &p, caret(330.), size(px(1000.), px(600.))),
            Some(true)
        );
        assert_eq!(
            side_to_keep(top, &p, caret(60.), size(px(1000.), px(600.))),
            None
        );
    }
}

/// 候補の名前の中で、打った文字に一致した所（大文字・小文字は区別しない。先頭に近い一致）
fn matched_range(label: &str, query: &str) -> Option<Range<usize>> {
    if query.is_empty() {
        return None;
    }
    let same = |a: char, b: char| a.to_lowercase().eq(b.to_lowercase());
    label.char_indices().find_map(|(at, _)| {
        let mut end = at;
        let mut rest = label[at..].chars();
        for q in query.chars() {
            let l = rest.next()?;
            if !same(l, q) {
                return None;
            }
            end += l.len_utf8();
        }
        Some(at..end)
    })
}

/// 出すか（Electron 版の previewWanted と同じ）。`mode`: 設定（hover・ctrl・off）、`ctrl`: Ctrl を押しているか、
/// `raw`: 記号を見せているリンクか
fn preview_wanted(mode: Option<&str>, ctrl: bool, raw: bool) -> bool {
    match mode {
        Some("off") => false,
        Some("ctrl") => ctrl,
        _ => ctrl || !raw,
    }
}

/// リンクの枠: 始まりの文字の枠（`start`）と、終わりの文字の枠（`end`）から求める。終わりの文字が始まりより下の段にあれば
/// （折り返して何段かになったリンク）、始まりの段の上から終わりの段の下まで。同じ段なら、始まりの文字の枠のまま
fn link_extent(start: Bounds<Pixels>, end: Option<Bounds<Pixels>>) -> Bounds<Pixels> {
    match end {
        Some(end) if end.bottom() > start.bottom() => {
            Bounds::from_corners(start.origin, point(start.right(), end.bottom()))
        }
        _ => start,
    }
}

/// リンクの当たりの枠: 小窓を閉じる見張り（preview_leave_watch）が、マウスが「リンクに乗っている」と見る範囲。
/// 始まりの文字の枠（`start`）と、終わりの文字の枠（`end`）から求める。
/// 同じ段のリンクは、始まりの文字の左から終わりの文字の右まで。
/// 折り返して何段かになったリンクは、折り返した段が本文の左の端から始まり、1 段目が本文の右の端まで続くので、
/// 本文の左の端（`line_left`）から右の端（`area_right`）まで、始まりの段の上から終わりの段の下まで。
/// 始まりの文字 1 字ぶんの幅で見ると、2 段目の始まりより左の字・1 段目の遠い字が「外」になり、出した小窓がすぐ閉じた
fn link_hit(
    start: Bounds<Pixels>,
    end: Option<Bounds<Pixels>>,
    line_left: Option<Pixels>,
    area_right: Pixels,
) -> Bounds<Pixels> {
    match end {
        Some(end) if end.bottom() > start.bottom() => {
            let left = line_left.map_or(start.left(), |l| l.min(start.left()));
            Bounds::from_corners(
                point(left, start.top()),
                point(area_right.max(start.right()), end.bottom()),
            )
        }
        Some(end) => Bounds::from_corners(
            start.origin,
            point(end.right().max(start.right()), start.bottom()),
        ),
        None => start,
    }
}

/// 窓枠の小窓の上の余白（題を上の線に乗せる分。shapes.css 384 行の padding-top）
const PREVIEW_FRAME_PAD: f32 = 10.;
/// 小窓の高さの上限（style.css 853 行の max-height）
const PREVIEW_MAX_H: f32 = 420.;

/// 小窓の題の行の高さ（窓枠は上の線に乗せるので、上の余白だけ）
fn preview_head_h(frame: bool, has_head: bool) -> Pixels {
    if frame {
        px(PREVIEW_FRAME_PAD)
    } else if has_head {
        // .lp-head: padding 7px 12px、文字は fs_sm の 1.5 倍の行
        style::fs_sm() * 1.5 + px(14.)
    } else {
        px(0.)
    }
}

/// 「見出しが見つかりません」の行の高さ（.lp-note: padding 6px 12px、fs_xs の 1.5 倍の行）
fn preview_note_h() -> Pixels {
    style::fs_xs() * 1.5 + px(12.)
}

/// 中身の欄の上下の余白（.lp-body の padding: 4px 14px 10px の上下。style.css 861 行）
const PREVIEW_BODY_PAD: f32 = 14.;

/// 小窓の、中身の欄を除いた高さの見積もり（題・注記・枠線 1px ずつ）。描く前の置き直しにだけ使う。
/// 描いた後は、描いた小窓の高さから求めた値（LinkPreview の chrome）を使う
fn preview_chrome_estimate(frame: bool, has_head: bool, note: bool) -> Pixels {
    preview_head_h(frame, has_head) + if note { preview_note_h() } else { px(0.) } + px(2.)
}

/// 中身の一覧の高さの上限（小窓の上限 420px から、題・注記・枠線（chrome）と、中身の欄の上下の余白を除いたもの）
fn preview_body_cap(chrome: Pixels) -> Pixels {
    (px(PREVIEW_MAX_H) - chrome - px(PREVIEW_BODY_PAD)).max(px(0.))
}

impl Editor {
    /// E2E の状態の出口（app/e2e/areas/linkpreview.rs）: 出しているリンクのプレビュー。出していなければ None。
    /// `shown` は見せているか（中身の高さを求めるまでは透明。Electron 版の #link-preview の hidden）、
    /// `text` は描いている文字（題・フォルダ名・まだ無いメモの案内・中身の行。中身は描いた行の文字なので、伏せ字は「•」になる）
    pub fn e2e_link_preview(&self, cx: &App) -> Option<serde_json::Value> {
        let p = self.link_preview.as_ref()?;
        let mut text = match &p.head {
            None => crate::i18n::tf!(
                "「{target}」はまだ無いメモです（クリックで作成）",
                target = p.target.target
            ),
            Some((title, folder, _)) => format!("{title} {folder}"),
        };
        if let Some(body) = &p.body {
            let b = body.read(cx);
            let layouts = b.layouts.borrow();
            let mut keys: Vec<_> = layouts.keys().copied().collect();
            keys.sort();
            for k in keys {
                text.push('\n');
                text.push_str(&layouts[&k].layout.text());
            }
        }
        // `link` は乗せているリンクの行の四角、`area` は小窓を置く編集欄の四角（どちらも [左, 上, 幅, 高さ]。ウィンドウの中の論理ピクセル）。
        // 描いた小窓の四角は、app/e2e/areas/linkpreview.rs が、描いた要素（#link-preview）から足す
        let rect = |b: Bounds<Pixels>| {
            [b.origin.x, b.origin.y, b.size.width, b.size.height].map(f32::from)
        };
        // `body` は中身の一覧 [描いた高さ, スクロールできる量]（中身が無ければ null）。短い中身が余分にスクロールしないことを見る
        let body = p.body.as_ref().map(|b| {
            let list = b.read(cx).list_state();
            [
                f32::from(list.viewport_bounds().size.height),
                f32::from(list.max_offset_for_scrollbar().height),
            ]
        });
        Some(serde_json::json!({
            "shown": p.measured,
            "target": p.target.target,
            "text": text,
            "link": rect(p.pos),
            "area": rect(self.list_state.viewport_bounds()),
            "body": body,
        }))
    }
}

#[cfg(test)]
mod preview_tests {
    use super::preview_wanted;

    #[test]
    fn raw_links_need_ctrl() {
        // 乗せると出す（既定）: 記号を隠したリンクは乗せるだけ、記号を見せているリンクは Ctrl のときだけ
        assert!(preview_wanted(None, false, false));
        assert!(!preview_wanted(Some("hover"), false, true));
        assert!(preview_wanted(Some("hover"), true, true));
        // Ctrl を押しながら乗せると出す
        assert!(!preview_wanted(Some("ctrl"), false, false));
        assert!(preview_wanted(Some("ctrl"), true, false));
        // 出さない
        assert!(!preview_wanted(Some("off"), true, false));
    }
}

/// 小窓の中身の欄を、空きに合わせて縮めるときの下限（縮めない部分の題・注記・余白は別）。
/// 1 行（文字は本文の 0.9 倍で、行は 25px ほど）と、次の行が覗く分だけは残さないと、中身を出す意味が無いので 48px。
/// これより空きが小さいときは、中身をここで止め、小窓が編集欄の端にはみ出す方を選ぶ（リンクに被せるよりよい）
const PREVIEW_MIN_BODY_H: f32 = 48.;

/// 小窓の置き場所（編集欄の中の位置）と、収めた高さ
#[derive(Debug, PartialEq)]
struct PreviewPlace {
    /// 小窓の左上（編集欄の左上から）
    at: Point<Pixels>,
    /// 置いた小窓の高さ（`card.height` 以下。縮めた分は、中身の欄から引く）
    height: Pixels,
}

/// 小窓の置き場所（編集欄の中の位置）。リンクの左端にそろえて、リンクの 6px 下へ置く。下に入らず、上に入れば
/// リンクの 6px 上（Electron 版の linkpreview.js 182〜193 行の place と同じ。全部入るときの位置は 1px も変えない）。
///
/// 下にも上にも全部は入らないとき（Electron 版は、上へ置いて編集欄の上の端 8px で止めるので、小窓がリンクの行まで覆い、
/// そのリンクを押せない）は、リンクの行に被らないことを小窓の高さより優先する。空きの広い側（編集欄の端から 8px 空ける）へ
/// 置き、小窓の高さをその空きに縮める。縮めるのは中身の欄だけで、`shrink` はその縮められる量（中身の欄の高さ − 下限）。
/// 空きが `card.height - shrink` にも足りなければ、そこで止めて編集欄の端にはみ出す（リンクには被せない）。
///
/// `link` はリンクの画面上の枠（始まりの字の位置・行の高さ）、`area` は編集欄の枠、`card` は小窓の大きさ
fn preview_place(
    link: Bounds<Pixels>,
    area: Bounds<Pixels>,
    card: gpui::Size<Pixels>,
    shrink: Pixels,
) -> PreviewPlace {
    let link_top = link.top() - area.origin.y;
    let link_bottom = link.bottom() - area.origin.y;
    let left = (link.left() - area.origin.x)
        .min(area.size.width - card.width - px(8.))
        .max(px(8.));
    let below = area.size.height - link_bottom;
    if below >= card.height + px(12.) {
        return PreviewPlace {
            at: point(left, link_bottom + px(6.)),
            height: card.height,
        };
    }
    let above_top = link_top - card.height - px(6.);
    if above_top >= px(8.) {
        return PreviewPlace {
            at: point(left, above_top),
            height: card.height,
        };
    }
    // どちらにも全部は入らない: 空きの広い側へ、空きに縮めて置く
    let room_below = (below - px(6.) - px(8.)).max(px(0.));
    let room_above = (link_top - px(6.) - px(8.)).max(px(0.));
    let floor = (card.height - shrink).max(px(0.));
    if room_below >= room_above {
        PreviewPlace {
            at: point(left, link_bottom + px(6.)),
            height: card.height.min(room_below).max(floor),
        }
    } else {
        let height = card.height.min(room_above).max(floor);
        PreviewPlace {
            at: point(left, link_top - px(6.) - height),
            height,
        }
    }
}

#[cfg(test)]
mod place_tests {
    use super::*;

    fn b(x: f32, y: f32, w: f32, h: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(x), px(y)), size(px(w), px(h)))
    }

    /// 縮めないで置く（中身の欄を縮められない小窓。まだ無いメモの案内など）
    fn place(link: Bounds<Pixels>, area: Bounds<Pixels>, card: gpui::Size<Pixels>) -> PreviewPlace {
        preview_place(link, area, card, px(0.))
    }

    #[test]
    fn link_extent_keeps_the_start_char_when_the_link_is_on_one_row() {
        // 1 段のリンク: 終わりの文字が同じ段（下の端が同じ）なら、始まりの文字の枠のまま（置き方を 1px も変えない）
        let start = b(300., 150., 2., 20.);
        assert_eq!(link_extent(start, Some(b(380., 150., 2., 20.))), start);
        assert_eq!(link_extent(start, None), start);
    }

    #[test]
    fn link_extent_covers_every_row_of_a_wrapped_link() {
        // 2 段・3 段に折り返したリンク: 始まりの段の上から、終わりの文字の段の下まで。左・幅は始まりの文字のまま
        let start = b(300., 150., 2., 20.);
        assert_eq!(
            link_extent(start, Some(b(120., 170., 2., 20.))),
            b(300., 150., 2., 40.)
        );
        assert_eq!(
            link_extent(start, Some(b(120., 190., 2., 20.))),
            b(300., 150., 2., 60.)
        );
    }

    #[test]
    fn link_hit_of_a_one_row_link_runs_from_the_start_to_the_end_char() {
        // 1 段のリンク: 始まりの文字の左から終わりの文字の右まで（前は始まりの文字 1 字ぶんで、小窓の幅より長いリンクの右寄りが外になった）
        let start = b(300., 150., 16., 20.);
        assert_eq!(
            link_hit(
                start,
                Some(b(1100., 150., 16., 20.)),
                Some(px(100.)),
                px(1400.)
            ),
            b(300., 150., 816., 20.)
        );
        assert_eq!(link_hit(start, None, None, px(1400.)), start);
    }

    #[test]
    fn link_hit_of_a_wrapped_link_covers_the_whole_width_of_every_row() {
        // 折り返したリンク: 折り返した段は本文の左の端（100）から始まり、1 段目は本文の右の端（1400）まで続く
        let start = b(300., 150., 16., 20.);
        assert_eq!(
            link_hit(
                start,
                Some(b(250., 170., 16., 20.)),
                Some(px(100.)),
                px(1400.)
            ),
            b(100., 150., 1300., 40.)
        );
        // 本文の左の端が分からなければ、始まりの文字の左のまま
        assert_eq!(
            link_hit(start, Some(b(250., 170., 16., 20.)), None, px(1400.)).left(),
            px(300.)
        );
    }

    #[test]
    fn preview_never_goes_over_the_limit_when_the_body_is_at_its_cap() {
        // 小窓（題・注記・枠線 chrome + 中身の欄 = 一覧 + 余白）が、上限の 420px を超えない（前は、中身の欄の高さに余白を含めて数え、
        // 短い中身が余分にスクロールした）
        for chrome in [12., 37.2, 60.] {
            let chrome = px(chrome);
            let total = chrome + preview_body_cap(chrome) + px(PREVIEW_BODY_PAD);
            assert_eq!(total, px(PREVIEW_MAX_H));
        }
    }

    #[test]
    fn below_the_link_aligned_to_its_left_edge() {
        // 編集欄は (100, 50) から 800×600。リンクは (300, 150)、高さ 20
        let p = place(
            b(300., 150., 2., 20.),
            b(100., 50., 800., 600.),
            size(px(560.), px(300.)),
        );
        assert_eq!(p.at, point(px(200.), px(126.)));
        assert_eq!(p.height, px(300.));
    }

    #[test]
    fn above_when_below_is_short_and_kept_inside() {
        // 下に 80px しか無く、上の方が広い: リンクの 6px 上。右端は欄の内側 8px で止める
        let p = place(
            b(800., 550., 2., 20.),
            b(100., 50., 800., 600.),
            size(px(560.), px(300.)),
        );
        assert_eq!(p.at, point(px(232.), px(194.)));
        assert_eq!(p.height, px(300.));
    }

    /// 前の置き方（Electron 版の place と同じ。下にも上にも入らない帯では、上の端 8px で止めて、リンクを覆った）
    fn old_place(
        link: Bounds<Pixels>,
        area: Bounds<Pixels>,
        card: gpui::Size<Pixels>,
    ) -> Point<Pixels> {
        let link_top = link.top() - area.origin.y;
        let link_bottom = link.bottom() - area.origin.y;
        let below = area.size.height - link_bottom;
        let top = if below >= card.height + px(12.) || below >= link_top {
            link_bottom + px(6.)
        } else {
            link_top - card.height - px(6.)
        };
        let left = (link.left() - area.origin.x)
            .min(area.size.width - card.width - px(8.))
            .max(px(8.));
        point(left, top.max(px(8.)))
    }

    #[test]
    fn keeps_the_old_position_wherever_the_card_fits_below_or_above() {
        // 下か上に全部入るときの位置は、前と 1px も変えない（高さも縮めない）
        let area = b(100., 50., 1000., 730.);
        for card_h in [36., 60., 200., 410., 420.] {
            let card = size(px(560.), px(card_h));
            for link_top in 0..=708 {
                let link = b(300., 50. + link_top as f32, 2., 22.);
                let link_top = link_top as f32;
                let fits_below = 730. - (link_top + 22.) >= card_h + 12.;
                let fits_above = link_top - card_h - 6. >= 8.;
                if !fits_below && !fits_above {
                    continue;
                }
                let p = preview_place(link, area, card, px(card_h));
                assert_eq!(
                    p.at,
                    old_place(link, area, card),
                    "小窓の高さ {card_h}・リンクの行 {link_top}"
                );
                assert_eq!(
                    p.height, card.height,
                    "小窓の高さ {card_h}・リンクの行 {link_top}"
                );
            }
        }
    }

    #[test]
    fn shrinks_into_the_wider_side_when_the_card_fits_neither() {
        // 最大化した窓の本文 12 行の下の方のリンク（ユーザーの画面。2026-12-04）:
        // 編集欄の高さ 730、リンクの行は上から 401〜423、小窓は上限に近い 410。
        // 下は 307px、上は 401px しか無く、どちらにも全部は入らない。前は、上に置いて 8px に止め、小窓が 8〜418 でリンクを覆った。
        // 今は、広い上へ、編集欄の上の端から 8px 空けた所から、リンクの 6px 上までに縮める
        let area = b(100., 50., 1000., 730.);
        let card = size(px(560.), px(410.));
        let p = preview_place(b(300., 50. + 401., 2., 22.), area, card, px(300.));
        assert_eq!(p.at.y, px(8.));
        assert_eq!(p.height, px(401. - 6. - 8.));
        assert_eq!(p.at.y + p.height, px(401. - 6.));
    }

    #[test]
    fn shrinks_below_when_the_space_below_is_wider() {
        // リンクの行が上の方（上から 150〜172）で、下の空きが 558、上の空きは 150。小窓が 600 と大きければ、広い下へ縮める
        let area = b(100., 50., 1000., 730.);
        let card = size(px(560.), px(600.));
        let p = preview_place(b(300., 50. + 150., 2., 22.), area, card, px(500.));
        assert_eq!(p.at.y, px(172. + 6.));
        assert_eq!(p.height, px(730. - 172. - 6. - 8.));
    }

    #[test]
    fn stops_at_the_floor_instead_of_covering_the_link() {
        // 空きがごく小さい（編集欄が低い）とき、中身の欄は縮められる量までしか縮めず、リンクには被せない
        // （編集欄の端にはみ出す）。縮められる量が 0 の小窓（まだ無いメモの案内）は、縮めない
        let area = b(100., 50., 1000., 200.);
        let link = b(300., 50. + 90., 2., 22.);
        let card = size(px(560.), px(300.));
        // 上は 76、下は 74 の空き。縮められる量 100 なら、下限は 200 で、空きより大きい: 広い上に、200 で置く
        let p = preview_place(link, area, card, px(100.));
        assert_eq!(p.height, px(200.));
        assert_eq!(p.at.y, px(90. - 6. - 200.));
        // 縮められない小窓は 300 のまま、上に置く（リンクの上へ）
        let p = preview_place(link, area, card, px(0.));
        assert_eq!(p.height, px(300.));
        assert_eq!(p.at.y, px(90. - 6. - 300.));
    }

    #[test]
    fn never_covers_the_link_and_stays_inside_when_shrunk() {
        // リンクの行をどこに置いても、小窓は縦にリンクの行と重ならない。縮めた小窓は、編集欄の上下 8px の内側に収まる
        // （空きが下限に足りない所を除く）。高さは、元の高さと下限の間
        let area = b(100., 50., 1000., 730.);
        for card_h in [36., 60., 200., 410., 420.] {
            let card = size(px(560.), px(card_h));
            let shrink = px((card_h - 48.).max(0.));
            for link_top in 0..=708 {
                let link_top = link_top as f32;
                let p = preview_place(b(300., 50. + link_top, 2., 22.), area, card, shrink);
                let (top, bottom) = (p.at.y, p.at.y + p.height);
                let ctx = format!(
                    "小窓の高さ {card_h}・リンクの行 {link_top}〜{}: 小窓 {top:?}〜{bottom:?}（高さ {:?}）",
                    link_top + 22.,
                    p.height
                );
                assert!(
                    bottom <= px(link_top) || top >= px(link_top + 22.),
                    "リンクに被る: {ctx}"
                );
                assert!(
                    p.height <= card.height && p.height >= card.height - shrink,
                    "高さが範囲の外: {ctx}"
                );
                if p.height > card.height - shrink {
                    // 下限まで縮めていない = 空きに収まっている
                    let lo = if top >= px(link_top) {
                        px(link_top + 22. + 6.)
                    } else {
                        px(8.)
                    };
                    let hi = if top >= px(link_top) {
                        px(730. - 8.)
                    } else {
                        px(link_top - 6.)
                    };
                    if p.height < card.height {
                        assert!(
                            top >= lo - px(0.01) && bottom <= hi + px(0.01),
                            "編集欄の 8px の内側に収まらない: {ctx}"
                        );
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod matched_tests {
    use super::matched_range;

    #[test]
    fn matched_part_of_label() {
        // 大文字・小文字は区別せず、最初の一致。日本語も文字の区切りで返す
        assert_eq!(matched_range("コードブロック（SQL）", "sql"), Some(24..27));
        assert_eq!(matched_range("見出し1", "見出"), Some(0..6));
        assert_eq!(matched_range("#Rust", "ru"), Some(1..3));
        assert_eq!(matched_range("太字", ""), None);
        assert_eq!(matched_range("太字", "斜体"), None);
    }
}
