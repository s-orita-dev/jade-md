//! メモ内の検索・置換の欄

use crate::i18n::tr;
use gpui::{Div, Entity};

use super::*;
use crate::style::JadeStyled;
use crate::tooltip::tip;
use crate::{icons, shape};

// 検索・置換の欄の Tab・Shift+Tab: もう一方の欄へ移る（Electron 版の <input> の Tab の移動の代わり。
// こちらのボタンはフォーカスを受けないので、移る先は 2 つの欄だけ）
gpui::actions!(find_bar, [SwitchField]);

/// 小窓の、紙（題・タグ・本文を並べたペインの編集の欄。Electron 版の .edit）の上端からの位置（style.css 834 行の top: 8px）
const FIND_TOP: f32 = 8.;

/// 小窓の上端の、本文の欄の上端からの位置。`page_top`・`root_top` は紙と本文の欄の上端（ウィンドウの中の位置）。
/// 小窓は本文の欄の中に置く（キーと動作が本文の欄に届くように）ので、題とタグの欄の高さの分だけ上へ戻す
fn find_bar_top(page_top: Option<Pixels>, root_top: Pixels) -> Pixels {
    page_top.map_or(px(FIND_TOP), |p| p - root_top + px(FIND_TOP))
}

/// 紙と本文の欄の上端（描くたびに測る。小窓の位置を決める `find_bar_top` に渡す）
#[derive(Default)]
pub(super) struct FindAnchor {
    page_top: std::cell::Cell<Option<Pixels>>,
    root_top: std::cell::Cell<Option<Pixels>>,
}

/// `bounds` の上端を `cell` に覚える見張り。変わったら描き直す（小窓の位置が 1 回遅れて決まるため）
fn top_probe(
    anchor: Rc<FindAnchor>,
    cell: fn(&FindAnchor) -> &std::cell::Cell<Option<Pixels>>,
) -> gpui::Canvas<()> {
    canvas(
        move |bounds, window, _| {
            if cell(&anchor).replace(Some(bounds.top())) != Some(bounds.top()) {
                window.refresh();
            }
        },
        |_, _, _, _| {},
    )
}

impl Editor {
    /// 紙（題・タグ・本文を並べた欄）の上端を測る見張り。紙の子に、全体を覆うように置く（app/render.rs）
    pub fn page_top_probe(&self) -> impl IntoElement {
        top_probe(self.find_anchor.clone(), |a| &a.page_top)
            .absolute()
            .size_full()
    }
}

impl Editor {
    /// Tab・Shift+Tab: 置換の欄を開いていれば、検索の欄と置換の欄の間でフォーカスを移す
    fn switch_find_field(&mut self, _: &SwitchField, window: &mut Window, cx: &mut Context<Self>) {
        let Some(f) = &self.find else { return };
        let Some((replace, _)) = &f.replace else {
            return;
        };
        let target = if f.input.focus_handle(cx).is_focused(window) {
            replace.focus_handle(cx)
        } else {
            f.input.focus_handle(cx)
        };
        window.focus(&target);
    }

    // ---------- メモ内の検索 ----------

    pub(super) fn on_find(&mut self, _: &Find, window: &mut Window, cx: &mut Context<Self>) {
        // 選んでいる文字（1 行の中）があれば、それを探す語にする
        let (sel, _) = self.cursors().sorted();
        let ranges: Vec<Range<usize>> = sel.iter().map(|s| s.range()).collect();
        let selected = self
            .selected_text()
            .filter(|t| !t.contains('\n') && t.chars().count() <= 100)
            .filter(|_| may_fill_find(&self.lines, &ranges, crate::share::is_sharing()));
        if self.find.is_none() {
            let input = cx.new(|cx| {
                let mut i = TextInput::new(tr("検索"), cx);
                i.set_bare();
                // 消すボタン（×）は、この欄の箱が出す（下の field の find-clear）
                i
            });
            let subscription =
                cx.subscribe(&input, |this, _, event: &InputEvent, cx| match event {
                    InputEvent::Changed(text) => this.update_find(text, cx),
                    InputEvent::Submitted => this.find_step(true, cx),
                });
            self.find = Some(FindBar {
                input,
                origin: self.selection,
                query: String::new(),
                matches: Vec::new(),
                current: None,
                _subscription: subscription,
                replace: None,
                opts: find::FindOpts::default(),
                error: None,
            });
        }
        let selection = self.selection;
        if let Some(f) = &mut self.find {
            // もう一度 Ctrl+F を押したときも、今の選択から探し直す（0 件ならここへ戻す）
            f.origin = selection;
            if let Some(text) = selected {
                f.input.update(cx, |i, cx| i.set_text(text, cx));
            }
            // 欄の字を全部選ぶ（打った字で置き換わる。Electron 版の find.js 158 行の select()）
            f.input.update(cx, |i, cx| {
                let r = find_open_selection(i.text());
                i.select_range(r, cx);
            });
            window.focus(&f.input.focus_handle(cx));
        }
        cx.notify();
    }

    /// 検索の「Aa」（`case`）か「.*」を切り替えて、探し直す
    pub(super) fn toggle_find_opt(&mut self, case: bool, cx: &mut Context<Self>) {
        let Some(f) = &mut self.find else {
            return;
        };
        if case {
            f.opts.case = !f.opts.case;
        } else {
            f.opts.regex = !f.opts.regex;
        }
        let q = f.query.clone();
        self.update_find(&q, cx);
    }

    pub(super) fn update_find(&mut self, query: &str, cx: &mut Context<Self>) {
        let Some(f) = &mut self.find else {
            return;
        };
        f.query = query.to_owned();
        f.refind(self.buffer.text());
        // 打ったらすぐ、検索の欄を開いたときのカーソルの後ろで最も近い一致を見せる（Electron 版の find.js 102〜106 行の
        // nearest も、打っている間は動かない本文の選択から探す）。0 件なら、開いたときの選択に戻す
        let len = self.buffer.len();
        let from = f.origin.range().start.min(len);
        f.current = find::nearest(&f.matches, from, true);
        let hit = f.current.map(|i| f.matches[i].clone());
        let origin = f.origin;
        if hit.is_some() {
            self.extra.clear();
        }
        self.selection = selection_for_query(origin, hit.clone(), len);
        if hit.is_some() {
            self.reveal_find_match();
        }
        cx.notify();
    }

    pub(super) fn find_step(&mut self, forward: bool, cx: &mut Context<Self>) {
        let from = if forward {
            self.selection.range().end
        } else {
            self.selection.range().start
        };
        self.find_step_from(from, forward, cx);
    }

    pub(super) fn find_step_from(&mut self, from: usize, forward: bool, cx: &mut Context<Self>) {
        let Some(f) = &mut self.find else {
            return;
        };
        if let Some(i) = find::nearest(&f.matches, from, forward) {
            f.current = Some(i);
            let r = f.matches[i].clone();
            self.extra.clear();
            self.selection = Selection {
                anchor: r.start,
                head: r.end,
            };
            self.reveal_find_match();
        }
        cx.notify();
    }

    /// 検索の当たり（選択の頭の位置）を、上の端に出す。Electron 版の find.js 84 行の
    /// EditorView.scrollIntoView(pos, { y: 'start' }) と同じく、当たりがすでに見えていても上の端へ流す
    /// （打っている間のカーソルを見せる reveal_caret は、近い端に合わせる nearest のまま）。
    /// 1 画面より高い折り返した行は、行の頭ではなく、当たりの段を上の端にする（描いた配置があるときだけ）
    fn reveal_find_match(&self) {
        let start = self.selection.range().start;
        let line_ix = self.buffer.line_of(start);
        // 表の中の当たりは真ん中に出す（find.js 84 行。表の中は y: 'center'）
        if self.lines.get(line_ix).is_some_and(|l| l.table.is_some()) {
            self.list_state.scroll_to_center_item(line_ix);
            return;
        }
        let line = self
            .layouts
            .borrow()
            .get(&line_ix)
            .map(|l| l.layout.bounds());
        let vp = self.list_state.viewport_bounds();
        let offset_in_item = match (line, self.caret_bounds(start)) {
            (Some(line), Some(caret)) if line.size.height > vp.size.height => {
                (caret.top() - line.top()).max(px(0.))
            }
            _ => px(0.),
        };
        self.list_state.scroll_to(gpui::ListOffset {
            item_ix: line_ix,
            offset_in_item,
        });
        // 折り返さないときは、横にも当たりが見える所まで送る（縦と同じく、見せる入口ごとに呼ぶ。抜けても check_caret_x が止める）
        self.follow_head_x();
    }

    pub(super) fn on_find_next(&mut self, _: &FindNext, _: &mut Window, cx: &mut Context<Self>) {
        self.find_step(true, cx);
    }

    pub(super) fn on_find_prev(&mut self, _: &FindPrev, _: &mut Window, cx: &mut Context<Self>) {
        self.find_step(false, cx);
    }

    pub(super) fn on_close_find(
        &mut self,
        _: &CloseFind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.find = None;
        window.focus(&self.focus_handle);
        cx.notify();
    }

    /// Ctrl+H: 検索の欄に、置換の欄を足して開く
    pub(super) fn on_replace(&mut self, _: &Replace, window: &mut Window, cx: &mut Context<Self>) {
        if self.readonly || self.locked {
            return;
        }
        self.on_find(&Find, window, cx);
        let Some(f) = &mut self.find else {
            return;
        };
        if f.replace.is_none() {
            let input = cx.new(|cx| {
                let mut i = TextInput::new(tr("置換後の文字"), cx);
                i.set_bare();
                i
            });
            let sub = cx.subscribe(&input, |this, _, event: &InputEvent, cx| {
                if let InputEvent::Submitted = event {
                    this.replace_one(cx);
                }
            });
            f.replace = Some((input, sub));
        }
        // フォーカスは検索の欄のまま（on_find が移す。Electron 版の find.js 157 行）
        cx.notify();
    }

    pub(super) fn replacement(&self, cx: &App) -> Option<String> {
        let (input, _) = self.find.as_ref()?.replace.as_ref()?;
        Some(input.read(cx).text().to_owned())
    }

    /// 今選んでいる一致を置き換えて、次の一致へ移る（選んでいなければ、次の一致を選ぶだけ）
    pub(super) fn replace_one(&mut self, cx: &mut Context<Self>) {
        if self.readonly || self.locked {
            return;
        }
        let Some(rep) = self.replacement(cx) else {
            return;
        };
        let Some(f) = &self.find else {
            return;
        };
        // 選択が一致と重なっていれば、その一致を置き換える
        let sel = self.selection.range();
        let Some(r) = f.matches.iter().find(|m| **m == sel).cloned() else {
            self.find_step(true, cx);
            return;
        };
        // 正規表現なら $1 などを、一致した部分で置き換える
        let rep = find::expand(self.buffer.text(), &f.query, f.opts, &r, &rep);
        let after = Selection::caret(r.start + rep.len());
        // 守りが断ったら（置き換えていない）、次の一致へ移らず、その一致を選んだままにする
        if self.try_edit_with(r.clone(), &rep, after, EditKind::Other, cx) {
            self.find_step_from(r.start + rep.len(), true, cx);
        }
    }

    /// Ctrl+Alt+Enter: すべての一致を置き換える（Ctrl+Z 1 回で戻せる）
    pub(super) fn replace_all(&mut self, cx: &mut Context<Self>) {
        if self.readonly || self.locked {
            return;
        }
        let Some(rep) = self.replacement(cx) else {
            return;
        };
        let Some(f) = &self.find else {
            return;
        };
        let n = f.matches.len();
        let Some((range, text)) =
            find::replace_all(self.buffer.text(), &f.query, f.opts, &f.matches, &rep)
        else {
            return;
        };
        let after = Selection::caret(range.start + text.len());
        // 置換した数は、実際に置き換えたときだけ知らせる（守りが断ったら 0 か所。そのときは reject_edit が断ったことを知らせる）
        if self.try_edit_with(range, &text, after, EditKind::Other, cx) {
            cx.emit(EditorEvent::Notice(crate::i18n::tf!(
                "{n} か所を置換しました",
                n = n
            )));
        }
    }
}

/// 検索欄の入力欄の幅（style.css 844・846 行の #find-input・#replace-input）
const FIND_INPUT_W: f32 = 220.;

impl Editor {
    /// 本文の右上に重ねる検索欄（Electron 版の #findbar。style.css 834〜848 行、shapes.css 303・434・642 行）。
    /// 左に置換の欄の開閉、右に 1 行目（検索の欄・Aa・.*・件数・前へ・次へ・閉じる）と 2 行目（置換の欄・置換・すべて置換）
    pub(super) fn render_find_bar(&self, window: &Window, cx: &mut Context<Self>) -> Option<Div> {
        let f = self.find.as_ref()?;
        let count = find_count(&f.query, f.matches.len(), f.current, f.error.as_deref());
        let block = shape::is_block();
        let editable = !self.readonly && !self.locked;

        // 線のアイコンだけのボタン（style.css 53 行の .iconbtn と 848 行の 2px 6px）
        // 吹き出しは Electron 版の index.html 91〜105 行の title と同じ
        let icon_button = |id: &'static str, icon: icons::Icon, title: &'static str| {
            div()
                .id(id)
                .flex()
                .items_center()
                .px(px(6.))
                .py(px(2.))
                .rounded(shape::radius())
                .text_color(theme::muted())
                .cursor_pointer()
                .hover(|s| s.text_color(theme::text()).bg(theme::hover_bg()))
                .child(icons::icon(icon, 16.))
                .tooltip(tip(title))
        };
        // Aa・.*（style.css 841・842 行の .opt。入れたときは強調色の字・薄い地・内側の線）
        let toggle =
            |id: &'static str, label: &'static str, on: bool, case: bool, title: &'static str| {
                div()
                    .id(id)
                    .min_w(px(26.))
                    .px(px(6.))
                    .py(px(2.))
                    .flex()
                    .justify_center()
                    .rounded(shape::radius())
                    .border_1()
                    .font_mono()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_size(style::fs_xs())
                    .cursor_pointer()
                    .map(|d| {
                        if on {
                            d.text_color(theme::accent_text())
                                .bg(theme::tint(theme::accent(), 16.))
                                .border_color(theme::tint(theme::accent(), 55.))
                        } else {
                            d.text_color(theme::muted())
                                .border_color(gpui::Rgba::default())
                                .hover(|s| s.text_color(theme::text()).bg(theme::hover_bg()))
                        }
                    })
                    .child(label)
                    .tooltip(tip(title))
                    .on_click(cx.listener(move |e, _, _, cx| e.toggle_find_opt(case, cx)))
            };
        // 入力欄の箱（style.css 26〜28 行の input。ブロックは線なしで --blk-in の地、shapes.css 406・441 行）
        let field = |id: &'static str,
                     title: &'static str,
                     input: &Entity<TextInput>,
                     bad: bool,
                     clearable: bool| {
            let focused = input.focus_handle(cx).is_focused(window);
            let has_text = !input.read(cx).text().is_empty();
            div()
                .id(id)
                .tooltip(tip(title))
                .w(px(FIND_INPUT_W))
                .px(px(8.))
                .py(px(2.))
                .rounded(shape::radius())
                .border_1()
                .border_color(if bad {
                    theme::error()
                } else if focused && !block {
                    theme::accent()
                } else if block {
                    gpui::Rgba::default()
                } else {
                    theme::border()
                })
                .bg(if block {
                    theme::mix(theme::text(), theme::input_bg(), 7.)
                } else {
                    theme::input_bg()
                })
                .relative()
                .child(input.clone())
                // 検索の欄（type="search"）は、文字があれば右端に消すボタン（×）を出す
                .when(clearable && has_text, |d| {
                    let input = input.clone();
                    d.pr(px(22.)).child(
                        div()
                            .id("find-clear")
                            .absolute()
                            .right(px(4.))
                            .top_0()
                            .bottom_0()
                            .flex()
                            .items_center()
                            .cursor_pointer()
                            // 太い × の字（サイドバーの検索欄と同じ。V23）
                            .child(crate::text_input::clear_mark())
                            .on_click(move |_, window, cx| {
                                window.focus(&input.focus_handle(cx));
                                input.update(cx, |i, cx| i.set_text("", cx));
                            }),
                    )
                })
                // ブロックのフォーカスの印は、左の内側の 3px の強調色（shapes.css 403 行の --focus-ring: inset 3px 0 0）
                .when(block && focused && !bad, |d| {
                    d.child(
                        div()
                            .absolute()
                            .left_0()
                            .top_0()
                            .bottom_0()
                            .w(px(3.))
                            .bg(theme::accent()),
                    )
                })
        };
        // 文字のボタン（style.css 14〜18 行の button と 845 行。ブロックは --blk の地、shapes.css 434 行）
        let button = |id: &'static str, label: &'static str, title: &'static str| {
            div()
                .id(id)
                .px(px(10.))
                .py(px(2.))
                .rounded(shape::radius())
                .border_1()
                .border_color(theme::border())
                .bg(if block { shape::blk() } else { theme::btn_bg() })
                .text_size(style::fs_xs())
                .cursor_pointer()
                .hover(|s| s.border_color(theme::accent()))
                .child(label)
                .tooltip(tip(title))
        };

        let first = div()
            .flex()
            .items_center()
            .gap(px(4.))
            // Shift+Enter は、検索の欄では前の一致へ、置換の欄では置換（find.js 201・203 行。文脈で分ける）
            .child(div().key_context("FindInput").child(field(
                "find-input",
                tr("Enter:次 / Shift+Enter:前 / Esc:閉じる"),
                &f.input,
                f.error.is_some(),
                true,
            )))
            .child(toggle(
                "find-case",
                "Aa",
                f.opts.case,
                true,
                tr("大文字・小文字を区別 (Alt+C)"),
            ))
            .child(toggle(
                "find-regex",
                ".*",
                f.opts.regex,
                false,
                tr("正規表現 (Alt+R)"),
            ))
            .child({
                let count = div()
                    .id("find-count")
                    .min_w(px(52.))
                    .flex()
                    .justify_center()
                    .text_size(style::fs_xs())
                    .text_color(theme::muted())
                    .child(count);
                // 式が不正なときは、理由（regex の文）を吹き出しに出す
                match f.error.clone() {
                    Some(e) => count.tooltip(tip(e)),
                    None => count,
                }
            })
            .child(
                icon_button(
                    "find-prev",
                    icons::Icon::ChevronUp,
                    tr("前へ (Shift+Enter)"),
                )
                .on_click(cx.listener(|e, _, _, cx| e.find_step(false, cx))),
            )
            .child(
                icon_button("find-next", icons::Icon::ChevronDown, tr("次へ (Enter)"))
                    .on_click(cx.listener(|e, _, _, cx| e.find_step(true, cx))),
            )
            .child(
                icon_button("find-close", icons::Icon::X, tr("閉じる (Esc)")).on_click(
                    cx.listener(|e, _, window, cx| e.on_close_find(&CloseFind, window, cx)),
                ),
            );
        let second = f.replace.as_ref().map(|(input, _)| {
            div()
                .flex()
                .items_center()
                .gap(px(4.))
                .child(div().key_context("ReplaceInput").child(field(
                    "replace-input",
                    tr("Enter:置換 / Ctrl+Alt+Enter:すべて置換（正規表現では $1 でグループを参照）"),
                    input,
                    false,
                    false,
                )))
                .child(
                    button("replace-one", tr("置換"), tr("置換 (Enter)"))
                        .on_click(cx.listener(|e, _, _, cx| e.replace_one(cx))),
                )
                .child(
                    button("replace-all", tr("すべて置換"), tr("すべて置換 (Ctrl+Alt+Enter)"))
                        .on_click(cx.listener(|e, _, _, cx| e.replace_all(cx))),
                )
        });
        // 置換の欄の開閉（閉じているときは右向き、開いているときは下向きの矢印。style.css 839・840 行）。閲覧専用では出さない
        let open = f.replace.is_some();
        let toggle_replace = editable.then(|| {
            icon_button(
                "find-toggle-replace",
                if open {
                    icons::Icon::ChevronDown
                } else {
                    icons::Icon::ChevronRight
                },
                tr("置換の欄を開閉 (Ctrl+H)"),
            )
            .on_click(cx.listener(move |e, _, window, cx| {
                if open {
                    if let Some(f) = &mut e.find {
                        f.replace = None;
                        window.focus(&f.input.focus_handle(cx));
                    }
                    cx.notify();
                } else {
                    e.on_replace(&Replace, window, cx);
                    // 開閉のボタンで開いたときは、置換の欄へ（find.js 211 行）
                    if let Some((input, _)) = e.find.as_ref().and_then(|f| f.replace.as_ref()) {
                        window.focus(&input.focus_handle(cx));
                    }
                }
            }))
        });
        // 紙の右上に固定する（題とタグの欄の高さ・本文のスクロールによらない。find.js 146 行・style.css 834 行）
        let anchor = &self.find_anchor;
        let top = anchor.root_top.get().map_or(px(FIND_TOP), |root| {
            find_bar_top(anchor.page_top.get(), root)
        });
        // Enter・F3 で次、Shift+F3 で前、Esc で閉じる
        let bar = div()
            .key_context("FindBar")
            .on_action(cx.listener(Self::switch_find_field))
            // 本文の上に重ねて出すので、押した位置を下の本文へ通さない（通すと、検索の欄を押しても本文にカーソルが移る）
            .occlude()
            .absolute()
            .top(top)
            .right(px(24.))
            .flex()
            // 置換の欄の開閉は 2 行の高さいっぱいに伸ばす（style.css 839 行の align-self: stretch。並びの既定）
            .gap(px(4.))
            .px(px(8.))
            .py(px(5.))
            .bg(theme::panel())
            .border_1()
            .border_color(if block {
                gpui::Rgba::default()
            } else if shape::current().pane_frame {
                shape::fr_rest()
            } else {
                theme::border()
            })
            .rounded(shape::radius_lg())
            .float_shadow()
            .text_size(style::fs_ui())
            .line_height(gpui::relative(1.6))
            .text_color(theme::text())
            .children(toggle_replace)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(first)
                    .children(second),
            );
        // 本文の欄を覆う枠（押した位置は受けない）に、本文の欄の上端を測る見張りと小窓を置く
        Some(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .child(
                    top_probe(self.find_anchor.clone(), |a| &a.root_top)
                        .absolute()
                        .size_full(),
                )
                // 狭いペインでは小窓がペインより広くなる。Electron 版（style.css 834 行の #findbar。.edit ははみ出しを切らない）と同じく、
                // 切らずに左へはみ出させる（紙の入れ物は題とタグの欄を流すために切るので、後から窓の全体に描く）
                .child(gpui::deferred(bar)),
        )
    }
}

/// 検索欄の件数（find.js 91 行）: 「今 / 全部」、一致が無ければ「0件」、何も打っていなければ空。
/// 正規表現が正しくなければ「式が不正」（理由は欄の吹き出しに出す）
fn find_count(query: &str, total: usize, current: Option<usize>, error: Option<&str>) -> String {
    match error {
        Some(_) => tr("式が不正").to_owned(),
        None if total > 0 => format!("{} / {total}", current.map_or(0, |c| c + 1)),
        None if query.is_empty() => String::new(),
        None => tr("0件").to_owned(),
    }
}

/// 選んだ文字を検索の欄に入れてよいか。共有モード中に、選択が伏せ字の値と重なるなら入れない
/// （検索の欄に平文で出さないため。find.js 151〜156 行）
fn may_fill_find(lines: &[DocLine], sel: &[Range<usize>], sharing: bool) -> bool {
    if !sharing {
        return true;
    }
    let overlaps = |r: Range<usize>, line: &DocLine| {
        let r = line.src + r.start..line.src + r.end;
        sel.iter().any(|s| s.start < r.end && r.start < s.end)
    };
    !lines.iter().any(|line| {
        if matches!(line.kind, LineKind::Code | LineKind::Fence) {
            return false;
        }
        let kv = crate::secrets::secret_value(&line.text).is_some_and(|r| overlaps(r, line));
        // 表の伏せ字のセル（table.rs の find_tables が決めた列）
        let cell = line.table.as_ref().is_some_and(|t| {
            crate::table::split_cells(&line.text)
                .into_iter()
                .enumerate()
                .any(|(c, r)| t.secret.get(c).copied().unwrap_or(false) && overlaps(r, line))
        });
        kv || cell
    })
}

/// 検索の語を打ったときの本文の選択。一致があれば今の一致を選び、無ければ検索の欄を開いたときの選択に戻す
/// （Electron 版の find.js 190 行は、打っている間は本文の選択に触らない。0 件になった後で Esc で閉じても、
/// 直前の一致を選んだまま本文に戻らない）。`len` は本文の長さ（開いた後に本文が短くなっていれば収める）
fn selection_for_query(origin: Selection, hit: Option<Range<usize>>, len: usize) -> Selection {
    match hit {
        Some(r) => Selection {
            anchor: r.start,
            head: r.end,
        },
        None => Selection {
            anchor: origin.anchor.min(len),
            head: origin.head.min(len),
        },
    }
}

/// 検索の欄を開いたとき（Ctrl+F）の、欄の中の選ぶ範囲（`text` は欄の字）。
/// Electron 版（find.js 158 行の select()）と同じく、全体を選んで、打った字で置き換わるようにする
fn find_open_selection(text: &str) -> Range<usize> {
    0..text.len()
}

#[cfg(test)]
mod tests {
    use super::{Selection, find_count, find_open_selection, may_fill_find, selection_for_query};

    #[test]
    fn opening_find_selects_the_field() {
        // 前の語が残っていても、選んだ語を入れたときも、打った字で置き換わる
        assert_eq!(find_open_selection("a.pdf"), 0..5);
        assert_eq!(find_open_selection(""), 0..0);
    }

    #[test]
    fn no_match_returns_to_the_selection_at_open() {
        let origin = Selection { anchor: 3, head: 7 };
        // 一致があれば、その一致を選ぶ
        assert_eq!(
            selection_for_query(origin, Some(10..45), 100),
            Selection {
                anchor: 10,
                head: 45
            }
        );
        // 0 件になったら、開いたときの選択に戻す（直前の一致の選択を残さない）
        assert_eq!(selection_for_query(origin, None, 100), origin);
        // 本文が短くなっていれば、末尾に収める
        assert_eq!(
            selection_for_query(
                Selection {
                    anchor: 50,
                    head: 90
                },
                None,
                60
            ),
            Selection {
                anchor: 50,
                head: 60
            }
        );
    }

    /// 共有中は、伏せ字の値（「項目: 値」の値と、表の伏せ字のセル）に重なる選択を検索の欄に入れない
    #[test]
    fn secret_selection_stays_out_of_the_find_input() {
        let text = "メモ\nパスワード: hunter2\n\n| 項目 | 値 |\n|---|---|\n| token | abc123 |\n";
        let lines = crate::doc::layout_with(text, false);
        let at = |needle: &str| {
            let i = text.find(needle).unwrap();
            i..i + needle.len()
        };
        for secret in ["hunter2", "ter", "abc123"] {
            assert!(!may_fill_find(&lines, &[at(secret)], true), "{secret}");
            // 共有していなければ入れる
            assert!(may_fill_find(&lines, &[at(secret)], false), "{secret}");
        }
        // 項目名や、伏せ字でない所は入れる
        assert!(may_fill_find(&lines, &[at("パスワード")], true));
        assert!(may_fill_find(&lines, &[at("メモ")], true));
        assert!(may_fill_find(&lines, &[at("token")], true));
    }

    #[test]
    fn count_follows_electron() {
        assert_eq!(find_count("", 0, None, None), "");
        assert_eq!(find_count("abc", 0, None, None), "0件");
        assert_eq!(find_count("abc", 5, Some(1), None), "2 / 5");
        assert_eq!(find_count("abc", 5, None, None), "0 / 5");
        // 式が正しくなければ「式が不正」だけ（理由は吹き出しに出す。欄の幅を揺らさないため）
        assert_eq!(find_count("(", 0, None, Some("unclosed group")), "式が不正");
    }

    /// 小窓は紙の右上（上から 8px）に固定する。題とタグの欄が何行あっても（本文の欄の上端が下がっても）、
    /// ウィンドウの中の上端は変わらない（Electron 版は #findbar を .edit に入れ、top: 8px）
    #[test]
    fn find_bar_stays_at_the_page_top() {
        use gpui::px;
        let page_top = px(100.);
        // 題とタグの欄の高さ: 題だけ・タグ 1 行・タグ 13 行（s07 の場面）
        for header in [px(80.), px(130.), px(590.)] {
            let root_top = page_top + header;
            let top = root_top + super::find_bar_top(Some(page_top), root_top);
            assert_eq!(top, page_top + px(8.), "題とタグの欄の高さ {header:?}");
        }
        // 紙の位置がまだ測れていなければ、本文の欄の上端から 8px
        assert_eq!(super::find_bar_top(None, px(300.)), px(8.));
    }
}
