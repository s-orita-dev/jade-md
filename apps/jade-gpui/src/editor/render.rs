//! 編集欄の描画（行ごとの文字・表・画像・カーソル）

use crate::i18n::{n_, tr};
use gpui::{Div, ExternalPaths, rgba};

use crate::callout::CalloutKind;

use super::*;
use crate::style::JadeStyled;

// 表示中の表の行（セルの並び）は、表の担当のファイルで描く
// 本文の横のスクロール（設定「長い行を折り返さない」）の計算と、本文の下の横のスクロールバー
mod body_bar;
pub(super) mod hscroll;
pub(super) mod table_scroll;
mod table_view;

/// 空のメモの本文の案内（入力補完があることに気づけるように。Electron 版の mdeditor.js 146 行と同じ文）
const BODY_PLACEHOLDER: &str = n_("本文　（ / で書式、 [[ でメモへのリンク、 # でタグ）");

impl Render for Editor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Ctrl+U の選択の履歴に、今の選択を伝える（選択を動かす所は多いので、描くたびにまとめて見る）
        let cursors = self.cursors();
        self.selection_history
            .observe(&cursors, self.buffer.version(), std::time::Instant::now());
        self.drop_stale_images(window, cx);
        if std::mem::take(&mut self.refocus) {
            window.focus(&self.focus_handle);
        }
        // 本文からフォーカスが外れたら、補完を閉じる（CodeMirror の autocompletion の closeOnBlur。既定で true で、Electron 版の
        //   slash.js 54 行も変えていない）。前は、別のメモのタブへ移って戻っても開いたまま残り、Enter・Tab で候補が入った
        if self.blur_watch.is_none() {
            self.blur_watch = Some(cx.on_blur(&self.focus_handle, window, |this, _, cx| {
                if this.completion.take().is_some() {
                    cx.notify();
                }
                // ドラッグで選ぶ間に、キーで別のタブ・ペイン・設定・パレットへ移ったら、そこで終える。離した知らせは、
                //   描いていない編集欄には届かないので、自動スクロールの時計が回り続け、戻ると選択を伸ばした（レビュー。
                //   E2E drag-autoscroll-hidden）。CodeMirror 6 の MouseSelection は、document で離したことを受ける
                this.finish_drag_select(cx);
            }));
        }
        // 本文の画像は、この編集欄の入れ物に読み込む。タブを閉じて編集欄が消えると、解いた画像と GPU の画像も捨てる
        // （gpui::img の既定の読み込みは、アプリが終わるまで持ち続ける。vendor/gpui の app.rs の fetch_asset）
        gpui::image_cache(self.decoded_images.clone())
            .size_full()
            .child(self.render_view(window, cx))
    }
}

impl Editor {
    fn render_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> gpui::AnyElement {
        let _span = crate::jank::span("本文を組み立てる");
        // E2E のときだけ、前の描画の表のセルの枠を忘れる（editor/e2e.rs）
        super::e2e::e2e_frame_start();
        // ツリーから開いた画像のファイルのタブは、本文の代わりに拡大・移動できる画面を描く
        if self.is_image_tab() {
            return self.render_image_tab(window, cx);
        }
        // 見えているものを先に描くための印と、完了の通知の番号（図の描画の仕組み）。待つ task は描画のたびに作り直す
        let epoch = crate::webview::next_frame();
        *self.rich_wait.borrow_mut() = None;
        let entity = cx.entity();
        let weak = cx.weak_entity();
        let scaled = self.scaled_images.clone();
        let focus = self.focus_handle.clone();
        let focused = focus.is_focused(window);
        // ヘルプのタブ（読むだけ。editor::HELP_KEY）
        let help = self.readonly && self.file == HELP_KEY;
        let preview_body = self.preview_body;
        // ヘルプは書き換えないので、カーソルは見せない（style.css 519 行の #help-body .cm-content、1146 行の .cm-cursor）
        let show_caret = focused && !help;
        let copy_done = self.copy_done;
        let cell_copy_done = self.cell_copy_done;
        let line_count = self.lines.len();
        let lines = self.lines.clone();
        // タイトル（ファイル名）と同じ先頭の見出しの行（控えめに描く）。新しいメモはタイトルが本文の 1 行目なので見ない
        let title_echo = (!self.is_new)
            .then(|| {
                std::path::Path::new(&self.file)
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
            })
            .flatten()
            .and_then(|title| crate::doc::title_echo_line(&lines, &title));
        let layouts = self.layouts.clone();
        // 表の行の枠は、この描画で描いた物だけにする（見えなくなった行の古い枠を使わない）
        let table_rows = self.table_rows.clone();
        table_rows.borrow_mut().clear();
        // 補完の一覧と /表 のマス目の位置は、前の描画の配置から求める（この後で配置を作り直すため）
        // 補完を通らずにカーソル・本文が変わって成り立たなくなった補完は、描かずに閉じる（assist.rs の completion_live）
        self.drop_stale_completion();
        let completion = self.render_completion(self.caret_bounds(self.selection.head), window, cx);
        let table_pick = self.render_table_pick(cx);
        // 文字を打った直後は、前の描画の行に打った文字が無く、カーソルの位置を求められない（一覧を描かない）。
        // そのときは、この描画の配置ができた次のフレームで、本文とカーソルが変わるたびに 1 回だけ描き直す（求められないままでも描き直し続けない）
        let unplaced = (self.completion.is_some() && completion.is_none())
            || (self.table_pick.is_some() && table_pick.is_none());
        let now = (self.buffer.version(), self.selection.head);
        if retry_popup(unplaced, self.popup_retry, now) {
            let weak = weak.clone();
            window.on_next_frame(move |_, cx| {
                let _ = weak.update(cx, |_, cx| cx.notify());
            });
        }
        self.popup_retry = unplaced.then_some(now);
        // カーソルを見せようとした後は、このコマで描いた配置で、本当に見えているかを次のコマの初めに確かめる（R138。
        //   見せる処理は前の描画の配置で決めるので、打った字で行が折り返すと、折り返した後の段が隠れた）
        if let Some(key) = self.reveal_check.take() {
            let weak = weak.clone();
            window.on_next_frame(move |_, cx| {
                let _ = weak.update(cx, |this, cx| this.check_caret_shown(key, cx));
            });
        }
        // 前の描画の行の配置で、一番広い行の幅を測ってから捨てる（折り返さないときの横の上限。render/hscroll.rs）
        self.observe_widest();
        layouts.borrow_mut().clear();
        self.layouts_version.set(self.buffer.version());
        self.edited.set(None);
        // すべてのカーソルの選択の範囲と、行ごとのカーソルの位置
        let (all, _) = self.cursors().sorted();
        let selections: Rc<Vec<Range<usize>>> = Rc::new(
            all.iter()
                .filter(|s| !s.is_empty())
                .map(|s| s.range())
                .collect(),
        );
        let mut carets: HashMap<usize, Vec<usize>> = HashMap::new();
        for s in &all {
            carets
                .entry(self.buffer.line_of(s.head))
                .or_default()
                .push(s.head);
        }
        let carets = Rc::new(carets);
        // 記号を見せる行: どれかのカーソル・選択の範囲が触れている行（Electron 版の reveal.js 36〜42 行の touches。
        // すべて選ぶと、すべての行が記号の表示になる）。（最初の行, 最後の行）
        let shown_rows: Rc<Vec<(usize, usize)>> = Rc::new(
            all.iter()
                .map(|s| {
                    let r = s.range();
                    (self.buffer.line_of(r.start), self.buffer.line_of(r.end))
                })
                .collect(),
        );
        // 主のカーソル（記号のまま出す表を、このカーソルが見えるよう横にずらす）
        let head = (
            self.buffer.line_of(self.selection.head),
            self.selection.head,
        );
        // カーソルが畳んだ中へ移ったら（検索の一致・見出しへの移動など）、その折りたたみを開く
        let caret_lines: Vec<usize> = carets.keys().copied().collect();
        fold::unfold_containing(&self.lines, &mut self.folds, &caret_lines);
        let folded = fold::hidden_ranges(&self.lines, &mut self.folds);
        let hidden = Rc::new(fold::mark_lines(self.lines.len(), &folded));
        self.hidden = hidden.clone();
        self.drawn_focused = focused;
        // 開閉の印（▾ / ▸）を出す行と、畳んでいるか
        let heading = fold::heading_ranges(&self.lines);
        let toggles: Rc<HashMap<usize, bool>> = Rc::new(
            (0..lines.len())
                .filter(|&i| fold::has_toggle(&lines, i, &heading))
                .map(|i| (i, self.folds.contains(&i)))
                .collect(),
        );
        // 入れ子のリストの案内線を引く列（行ごと）
        let guides = Rc::new(lists::guide_columns(&self.lines));
        // コードブロックの範囲（開きの ``` から閉じの ``` まで）
        let code_blocks = Rc::new(code_block_ranges(&self.lines));
        let marked = self.marked.clone();
        let link_exists = self.link_exists.clone();
        // 文字の吹き出しの作り直しの番号と、リンクの題の吹き出しを止めるか（プレビューの小窓を出している間。assist.rs）
        let tip_gen = self.tip_gen;
        let link_tips_off = self.link_preview.is_some();
        // 本文の倍率（Ctrl+ホイールなど）に、設定の本文の文字の大きさを掛ける
        let text_prefs = style::text_prefs();
        let zoom = self.zoom * text_prefs.doc_scale;
        // 書き換えられる本文か（表の「Markdown で編集」を出すか）
        let editable = !self.readonly && !self.locked;
        // 本文の幅は、本文の倍率だけで広げる（文字の大きさの設定では変えない）
        let page_width = text_prefs.page_width.map(|w| w * self.zoom);
        // 編集欄の幅は、前の描画の配置から求める。まだ配置が無い（開いた直後）ときは 0 で、HTML ブロックは次の描画から出す
        let viewport_w: f32 = self.list_state.viewport_bounds().size.width.into();
        // 紙の左右の余白（Electron 版の .e-page。行はこの内側に並べる）。幅は前の描画で測ったものなので、
        // 描いた後に幅が変わっていたら（開いた直後・分割・窓の大きさ）、窓ごと描き直して題とタグの欄もそろえる。
        // 題とタグの欄（app/render.rs）はこの編集欄より先に描くので、余白が前の描画から変わったときも描き直す
        // （分割の直後に、題だけが前の余白のまま残っていた）
        let before = self.page_pad.get();
        let pad = self.page_pad.observe(viewport_w);
        {
            let moved = pad != before;
            let list = self.list_state.clone();
            let page_pad = self.page_pad.clone();
            window.on_next_frame(move |window, _| {
                if moved || page_pad.stale(list.viewport_bounds().size.width.into()) {
                    window.refresh();
                }
            });
        }
        if viewport_w <= 0. && self.rich.iter().any(|b| b.kind == doc::BlockKind::Html) {
            let weak = weak.clone();
            window.on_next_frame(move |_, cx| {
                let _ = weak.update(cx, |_, cx| cx.notify());
            });
        }
        let rich = rich_view::RichCtx {
            editable,
            blocks: self.rich.clone(),
            lines: self.lines.clone(),
            look: rich_view::current_look(),
            window_scale: window.scale_factor(),
            zoom,
            epoch,
            wait: self.rich_wait.clone(),
            weak: weak.clone(),
            focus: focus.clone(),
            width_px: (page_width.map_or(viewport_w, |w| viewport_w.min(w)) - 2. * f32::from(pad))
                .max(0.),
            dir: self
                .path
                .parent()
                .map_or_else(|| "".into(), |p| p.to_string_lossy().as_ref().into()),
            html: self.html.clone(),
        };
        // つまみで広げられる幅の上限（本文の文字の幅。Electron 版の contentDOM の幅）
        self.image_ui.text_w = rich.width_px;
        // 長い行を折り返さないときは、本文の全体を 1 枚で横に動かす（render/hscroll.rs）。折り返すときは 0 に戻しておく
        //   （設定を切り替えたとき・閉じた後に、前の量が残らない）
        let nowrap = !self.wraps();
        if !nowrap {
            self.hscroll.set(0.);
            self.body_paint.set(Default::default());
            self.widest.set(Default::default());
        }
        // 拡大率が変われば、測った幅は使えない
        if self.widest_zoom.get() != zoom {
            self.widest_zoom.set(zoom);
            self.widest.set(Default::default());
        }
        // 主のカーソルが動いたら、描いた次のコマで、今の配置で横に見える所まで送る（input.rs の check_caret_x。カーソルを
        //   動かす入口のどれかが横を送り忘れても、ここで止まる）
        let x_key = (self.buffer.version(), self.selection.head);
        if nowrap && self.x_checked.get() != Some(x_key) {
            let weak = weak.clone();
            window.on_next_frame(move |_, cx| {
                let _ = weak.update(cx, |this, cx| this.check_caret_x(x_key, cx));
            });
        }
        let body_shift = nowrap.then(|| self.hscroll.get());
        let body_paint = self.body_paint.clone();
        // 行番号の欄の幅（行番号を出さないときは 0）。全部の行・ブロックの行の切り方・表の横のスクロールが、この 1 つの値を使う
        let gutter_w = gutter_width(self.lines.len(), zoom, window);
        // カーソルのある、記号のまま出す表の横のスクロール（R78。render/table_scroll.rs）。折り返さないときは、表の行も
        //   本文と一緒に横に動くので、表だけのスクロールは使わない
        let table_scroll = if nowrap {
            self.table_scroll = None;
            None
        } else {
            self.update_table_scroll(head, zoom, rich.width_px, gutter_w)
        };
        let table_bar_listener = self.render_table_bar_drag(cx);
        // 折り返さないときの本文の下の横のスクロールバー（render/body_bar.rs）
        let body_bar = self.render_body_bar(cx);
        let body_bar_shown = body_bar.is_some();
        let body_bar_listener = self.render_body_bar_drag(cx);
        let body_root_left = self.body_root_left.clone();
        let image_path = self.image_resolver();
        let image_source = self.image_source_line();
        let image_drag = self.image_ui.drag.map(|d| (d.key, d.width));
        let image_bounds = self.image_ui.bounds.clone();
        let image_menu = self.render_image_menu(cx);
        let image_drag_listener = self.render_image_drag(cx);
        let drag_select_listener = self.render_drag_select(cx);
        let frozen_reveal = self.frozen_reveal.clone();
        // 前の段の終わりに描く、折り返しの位置のカーソル（End で動いた後。editor/mod.rs の wrap_before）
        let wrap_before: Rc<Vec<usize>> = Rc::new(self.wrap_before_heads().to_vec());
        // 閲覧専用では、カーソルの行でも記号を見せない（reveal.js 39 行）
        let read_only = self.readonly || self.locked;
        // 描くと高さ 0 になる行を、本文のスクロールバーが位置に数えないよう、一覧に覚えさせる（scrollbar.rs の Tally。R216）
        // 描けなかった図・式があるかは、ブロックごとでなく描くたびに 1 回だけ引く（rich_view.rs の empty_tail_of）
        let any_failed = crate::webview::any_failed();
        self.list_state.set_skipped(empty_rows(
            &self.lines,
            &folded,
            &self.rich,
            &code_blocks,
            |r| {
                r.clone()
                    .any(|l| line_revealed(read_only, frozen_reveal.as_ref(), &shown_rows, l))
            },
            |b| rich.empty_tail(b, any_failed),
            preview::show_marks(),
        ));
        let found: Rc<Vec<Range<usize>>> = Rc::new(
            self.find
                .as_ref()
                .map(|f| f.matches.clone())
                .unwrap_or_default(),
        );
        let found_current = self
            .find
            .as_ref()
            .and_then(|f| f.matches.get(f.current?).cloned());
        // 表示中の表のセルで編集しているもの（行, 列, 入力欄）
        let editing: Option<(usize, usize, gpui::Entity<TextInput>)> = self
            .cell_edit_line()
            .zip(self.cell_edit.as_ref())
            .map(|((line, col), e)| (line, col, e.input.clone()));
        let table_menu = self.render_table_menu(cx);
        // セルの編集中・/表 のマス目を出している間は、編集欄のキーの割り当てを外す
        // （矢印・Enter などが、それぞれの割り当てに届くように）
        let lightbox = self.render_lightbox(window, cx);
        let vars_dialog = self.render_vars_dialog(window, cx);
        let key_context = if self.vars_dialog.is_some() {
            "VarsDialog"
        } else if self.lightbox.is_some() {
            "Lightbox"
        } else if self.cell_edit.is_some() {
            "EditorCell"
        } else if self.table_pick.is_some() {
            "TablePick"
        } else {
            "Editor"
        };

        div()
            .key_context(key_context)
            .track_focus(&self.focus_handle)
            // リンクのプレビュー（assist.rs）: スクロールで閉じ、リンクに乗ったまま Ctrl を押せばすぐ出す
            // （Electron 版の linkpreview.js の initLinkPreview と同じ。キーで閉じるのは show_preview が見張る）
            .on_modifiers_changed(cx.listener(|e, ev: &gpui::ModifiersChangedEvent, _, cx| {
                let pressed = ev.modifiers.control && !e.ctrl_down;
                e.ctrl_down = ev.modifiers.control;
                if pressed {
                    e.preview_on_ctrl(cx);
                }
                e.hover_pointer_modifiers(ev.modifiers.control, cx);
            }))
            // 行の on_mouse_move の後に呼ばれる（GPUI は子から親へ）。行の上でなければ指の形を外す
            .on_mouse_move(
                cx.listener(|e, _: &gpui::MouseMoveEvent, _, cx| e.hover_pointer_end(cx)),
            )
            .on_scroll_wheel(cx.listener(|e, ev: &gpui::ScrollWheelEvent, _, cx| {
                e.close_preview(cx);
                // 折り返さないときは、横のホイール・Shift+ホイールで本文を横に動かす（カーソルは動かさない）。
                //   行の上でも、本文の下の空きの上でも同じ（行は横のホイールを受けないので、ここまで上がってくる）
                let d = ev.delta.pixel_delta(px(16.));
                let wheel = hscroll::route_wheel(
                    d.x.into(),
                    d.y.into(),
                    ev.modifiers.shift,
                    !e.wraps(),
                    false,
                );
                if let hscroll::Wheel::Body(dx) = wheel
                    && e.scroll_body_x(dx)
                {
                    cx.notify();
                }
            }))
            // 右クリックのメニューは Esc で閉じる（ほかの Esc の働きより先に）
            .capture_key_down(cx.listener(|this, ev: &gpui::KeyDownEvent, _, cx| {
                if ev.keystroke.key == "escape" && this.close_context_menu(cx) {
                    cx.stop_propagation();
                }
            }))
            // 行の外（本文の下の余白など）へのファイルのドロップは、カーソルの位置へ入れる
            .on_drop(cx.listener(|e, paths: &ExternalPaths, _, cx| {
                e.drop_files(paths.paths(), None, cx);
            }))
            // 左ボタンを押した所を覚える（ドラッグで選ぶ間の自動スクロールは、ここから動いてから始める。drag_select.rs の
            //   DragMotion）。行・表・画像の受け口（後の段）より先に受ける
            .capture_any_mouse_down(cx.listener(|e, ev: &gpui::MouseDownEvent, _, _| {
                if ev.button == MouseButton::Left {
                    e.note_press(ev.position);
                }
            }))
            // ドラッグで選ぶ間の記号の固定を、欄の上で離したら戻す。ウィンドウ全体で受ける仕組み
            // （render_drag_select）は押した後の描画で付くので、押してすぐ離すクリックには間に合わない
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|e, _, _, cx| e.finish_drag_select(cx)),
            )
            // セルの編集（Electron 版と同じキー）
            .on_action(cx.listener(|e, _: &CellNext, w, cx| {
                e.finish_cell_edit(
                    true,
                    cell_edit::After::Move(table_edit::CellMove::Next),
                    w,
                    cx,
                )
            }))
            .on_action(cx.listener(|e, _: &CellPrev, w, cx| {
                e.finish_cell_edit(
                    true,
                    cell_edit::After::Move(table_edit::CellMove::Prev),
                    w,
                    cx,
                )
            }))
            // ↑↓・PageUp・PageDown: 入力欄の中で止める（何もしない）
            .on_action(cx.listener(|_, _: &CellStay, _, _| {}))
            .on_action(cx.listener(|e, _: &CellCancel, w, cx| {
                e.finish_cell_edit(false, cell_edit::After::Done, w, cx)
            }))
            .on_action(cx.listener(|e, _: &CellRowAbove, w, cx| {
                e.finish_cell_edit(
                    true,
                    cell_edit::After::Op(table_edit::TableOp::RowAbove),
                    w,
                    cx,
                )
            }))
            .on_action(cx.listener(|e, _: &CellRowBelow, w, cx| {
                e.finish_cell_edit(
                    true,
                    cell_edit::After::Op(table_edit::TableOp::RowBelow),
                    w,
                    cx,
                )
            }))
            .on_action(cx.listener(|e, _: &CellColLeft, w, cx| {
                e.finish_cell_edit(
                    true,
                    cell_edit::After::Op(table_edit::TableOp::ColLeft),
                    w,
                    cx,
                )
            }))
            .on_action(cx.listener(|e, _: &CellColRight, w, cx| {
                e.finish_cell_edit(
                    true,
                    cell_edit::After::Op(table_edit::TableOp::ColRight),
                    w,
                    cx,
                )
            }))
            .on_action(cx.listener(|e, _: &CellSave, w, cx| {
                // 確定してから保存する
                e.finish_cell_edit(true, cell_edit::After::Done, w, cx);
                let f = e.focus_handle.clone();
                w.focus(&f);
                e.save(false, cx);
            }))
            // /表 の大きさの選択
            .on_action(cx.listener(|e, _: &PickLeft, _, cx| e.table_pick_move(-1, 0, cx)))
            .on_action(cx.listener(|e, _: &PickRight, _, cx| e.table_pick_move(1, 0, cx)))
            .on_action(cx.listener(|e, _: &PickUp, _, cx| e.table_pick_move(0, -1, cx)))
            .on_action(cx.listener(|e, _: &PickDown, _, cx| e.table_pick_move(0, 1, cx)))
            .on_action(cx.listener(|e, _: &PickEnter, _, cx| e.table_pick_enter(cx)))
            .on_action(cx.listener(|e, _: &LightboxClose, _, cx| e.close_lightbox(cx)))
            .on_action(cx.listener(Self::on_vars_cancel))
            .on_action(cx.listener(Self::on_vars_next))
            .on_action(cx.listener(Self::on_vars_prev))
            .on_action(cx.listener(|e, _: &PickCancel, _, cx| {
                e.table_pick = None;
                cx.notify();
            }))
            .on_action(cx.listener(Self::on_move_left))
            .on_action(cx.listener(Self::on_close_completion))
            .on_action(cx.listener(Self::on_move_right))
            .on_action(cx.listener(Self::on_move_up))
            .on_action(cx.listener(Self::on_move_down))
            .on_action(cx.listener(Self::on_move_home))
            .on_action(cx.listener(Self::on_move_end))
            .on_action(cx.listener(Self::on_move_word_left))
            .on_action(cx.listener(Self::on_move_word_right))
            .on_action(cx.listener(Self::on_move_doc_start))
            .on_action(cx.listener(Self::on_move_doc_end))
            .on_action(cx.listener(|e, _: &MoveParagraphUp, _, cx| e.paragraph(false, false, cx)))
            .on_action(cx.listener(|e, _: &MoveParagraphDown, _, cx| e.paragraph(true, false, cx)))
            .on_action(cx.listener(|e, _: &SelectParagraphUp, _, cx| e.paragraph(false, true, cx)))
            .on_action(cx.listener(|e, _: &SelectParagraphDown, _, cx| e.paragraph(true, true, cx)))
            .on_action(cx.listener(Self::on_select_left))
            .on_action(cx.listener(Self::on_select_right))
            .on_action(cx.listener(Self::on_select_up))
            .on_action(cx.listener(Self::on_select_down))
            .on_action(cx.listener(Self::on_move_page_up))
            .on_action(cx.listener(Self::on_move_page_down))
            .on_action(cx.listener(Self::on_select_page_up))
            .on_action(cx.listener(Self::on_select_page_down))
            .on_action(cx.listener(Self::on_select_home))
            .on_action(cx.listener(Self::on_select_end))
            .on_action(cx.listener(Self::on_select_word_left))
            .on_action(cx.listener(Self::on_select_word_right))
            .on_action(cx.listener(Self::on_select_doc_start))
            .on_action(cx.listener(Self::on_select_doc_end))
            .on_action(cx.listener(Self::on_select_all))
            .on_action(cx.listener(Self::on_backspace))
            .on_action(cx.listener(Self::on_delete))
            .on_action(cx.listener(Self::on_delete_word_left))
            .on_action(cx.listener(Self::on_delete_word_right))
            .on_action(cx.listener(Self::on_newline))
            .on_action(cx.listener(Self::on_indent))
            .on_action(cx.listener(Self::on_outdent))
            .on_action(cx.listener(Self::on_undo))
            .on_action(cx.listener(Self::on_redo))
            .on_action(cx.listener(Self::on_copy))
            .on_action(cx.listener(Self::on_cut))
            .on_action(cx.listener(Self::on_paste))
            .on_action(cx.listener(Self::on_save))
            .on_action(cx.listener(Self::on_force_save))
            .on_action(cx.listener(Self::on_toggle_check))
            .on_action(cx.listener(|e, _: &MoveLineUp, _, cx| e.move_lines(false, cx)))
            .on_action(cx.listener(|e, _: &MoveLineDown, _, cx| e.move_lines(true, cx)))
            .on_action(cx.listener(|e, _: &DuplicateLineUp, _, cx| e.duplicate_lines(false, cx)))
            .on_action(cx.listener(|e, _: &DuplicateLineDown, _, cx| e.duplicate_lines(true, cx)))
            .on_action(cx.listener(|e, _: &DeleteLine, _, cx| e.delete_lines(cx)))
            .on_action(cx.listener(|e, _: &UndoSelection, w, cx| e.undo_selection(false, w, cx)))
            .on_action(cx.listener(|e, _: &RedoSelection, w, cx| e.undo_selection(true, w, cx)))
            .on_action(cx.listener(|e, _: &SelectLine, _, cx| e.select_line(cx)))
            .on_action(cx.listener(|e, _: &IndentMore, _, cx| e.reindent_lines(true, cx)))
            .on_action(cx.listener(|e, _: &IndentLess, _, cx| e.reindent_lines(false, cx)))
            .on_action(
                cx.listener(|e, _: &CursorMatchingBracket, _, cx| e.cursor_matching_bracket(cx)),
            )
            .on_action(cx.listener(|e, _: &ToggleComment, _, cx| e.toggle_comment(true, cx)))
            .on_action(cx.listener(|e, _: &ToggleBlockComment, _, cx| e.toggle_comment(false, cx)))
            .on_action(cx.listener(|e, _: &Heading0, _, cx| {
                e.line_format(lists::LineFormat::Heading(0), cx)
            }))
            .on_action(cx.listener(|e, _: &Heading1, _, cx| {
                e.line_format(lists::LineFormat::Heading(1), cx)
            }))
            .on_action(cx.listener(|e, _: &Heading2, _, cx| {
                e.line_format(lists::LineFormat::Heading(2), cx)
            }))
            .on_action(cx.listener(|e, _: &Heading3, _, cx| {
                e.line_format(lists::LineFormat::Heading(3), cx)
            }))
            .on_action(cx.listener(|e, _: &Heading4, _, cx| {
                e.line_format(lists::LineFormat::Heading(4), cx)
            }))
            .on_action(
                cx.listener(|e, _: &BulletList, _, cx| {
                    e.line_format(lists::LineFormat::Bullet, cx)
                }),
            )
            .on_action(cx.listener(|e, _: &NumberedList, _, cx| {
                e.line_format(lists::LineFormat::Numbered, cx)
            }))
            .on_action(
                cx.listener(|e, _: &CheckList, _, cx| e.line_format(lists::LineFormat::Check, cx)),
            )
            .on_action(cx.listener(|e, _: &Bold, _, cx| e.toggle_wrap("**", cx)))
            .on_action(cx.listener(|e, _: &Italic, _, cx| e.toggle_wrap("*", cx)))
            .on_action(cx.listener(|e, _: &InlineCode, _, cx| e.toggle_wrap("`", cx)))
            .on_action(cx.listener(|e, _: &Strike, _, cx| e.toggle_wrap("~~", cx)))
            .on_action(cx.listener(|e, _: &InsertLink, _, cx| e.insert_link(cx)))
            .on_action(cx.listener(Self::on_find))
            .on_action(cx.listener(Self::on_replace))
            .on_action(cx.listener(|e, _: &ReplaceAll, _, cx| e.replace_all(cx)))
            .on_action(cx.listener(|e, _: &FindToggleCase, _, cx| e.toggle_find_opt(true, cx)))
            .on_action(cx.listener(|e, _: &FindToggleRegex, _, cx| e.toggle_find_opt(false, cx)))
            .on_action(cx.listener(Self::on_find_next))
            .on_action(cx.listener(Self::on_find_prev))
            .on_action(cx.listener(Self::on_close_find))
            .on_action(cx.listener(|e, _: &TableColLeft, _, cx| {
                e.table_op(table_edit::TableOp::ColLeft, cx);
            }))
            .on_action(cx.listener(|e, _: &TableColRight, _, cx| {
                e.table_op(table_edit::TableOp::ColRight, cx);
            }))
            .on_action(cx.listener(|e, _: &TableFormat, _, cx| {
                e.table_op(table_edit::TableOp::Format, cx);
            }))
            .on_action(cx.listener(|e, _: &ExitTable, _, cx| {
                // 表の外では、ふつうの改行（その行の字下げを写す。R165）
                if !e.exit_table_below(cx) {
                    e.newline_and_indent(cx);
                }
            }))
            .on_action(cx.listener(|e, _: &FoldHere, _, cx| e.fold_here(cx)))
            .on_action(cx.listener(|e, _: &UnfoldHere, _, cx| e.unfold_here(cx)))
            .on_action(cx.listener(|e, _: &FoldAll, _, cx| e.fold_all(true, cx)))
            .on_action(cx.listener(|e, _: &UnfoldAll, _, cx| e.fold_all(false, cx)))
            .on_action(
                cx.listener(|e, _: &SelectNextOccurrence, _, cx| e.select_next_occurrence(cx)),
            )
            .on_action(
                cx.listener(|e, _: &SelectAllOccurrences, _, cx| e.select_all_occurrences(cx)),
            )
            .on_action(cx.listener(|e, _: &AddCursorUp, _, cx| e.add_cursor_vertical(false, cx)))
            .on_action(cx.listener(|e, _: &AddCursorDown, _, cx| e.add_cursor_vertical(true, cx)))
            .size_full()
            .relative()
            // 横のスクロールバーを出している間は、本文の欄をバーの高さだけ縮め、バーを最後の行に重ねない（CodeMirror 6 は
            //   .cm-scroller の横のバーの分だけ、見える所が縮む。2026-12-03 の E2E prefs-layout で重なりが見つかった）
            .when(body_bar_shown, |d| d.pb(px(table_scroll::BAR_H)))
            // クリックで開けるリンク・タグ・脚注の番号の上は指の形（style.css 598・633 行）
            .map(|d| {
                if self.hover_pointer.on() {
                    d.cursor_pointer()
                } else {
                    d.cursor_text()
                }
            })
            // 設定の「行間」
            .line_height(gpui::relative(text_prefs.line_height))
            .child({
                // 1 行目の上に、紙の頭（題とタグの欄）の高さの余白を取る。頭は app/render.rs がこの余白に重ねて描く
                // （本文と一緒にスクロールさせるため。editor/page_head.rs）
                let head_h = self.head_h.clone();
                // 本文の下の空きの項目（下の list の末尾）が使う
                let (tail_weak, tail_focus) = (weak.clone(), focus.clone());
                // 札の幅は、この描画の中で表ごとに 1 回だけ測る（table_view::TagWidths）
                let tag_widths = Rc::new(RefCell::new(table_view::TagWidths::default()));
                let row = move |ix: usize, window: &mut Window, cx: &mut App| -> gpui::AnyElement {
                    // 畳んで隠した行は、高さを持たせない
                    if hidden.get(ix).copied().unwrap_or(false) {
                        return div().h(px(0.)).into_any_element();
                    }
                    // 図のブロック: カーソルが無く、描けていれば画像（残りの行は高さ 0）。それ以外は文字のまま
                    let reveal_of = |lines: &Range<usize>| {
                        lines.clone().any(|l| {
                            line_revealed(read_only, frozen_reveal.as_ref(), &shown_rows, l)
                        })
                    };
                    // 行を紙の余白の内側に置く。設定「本文の領域」をオフにしたときは、「本文の幅」までに抑え、左に寄せたまま置く
                    //   （Electron 版の .e-page は max-width と margin: 0。style.css 426・446 行）。前は flex の行で真ん中に寄せて
                    //   いて、コールアウトの題の行が中身の最小の幅で組まれ、題の字が 1 字ずつ縦に並んだ（tools/e2e/cases/pagefit.test.mjs）
                    let on_page = |row: gpui::AnyElement| {
                        div()
                            .w_full()
                            .px(pad)
                            .when_some(page_width, |d, w| d.max_w(px(w)))
                            .child(row)
                            .into_any_element()
                    };
                    let failure = match rich.row(ix, reveal_of, cx) {
                        // 折り返さないときは、図・式・HTML のブロックも本文と一緒に横に動かす（幅は変えない。block_clip）
                        rich_view::RichRow::Image(row) => {
                            return on_page(match body_shift {
                                Some(shift) => block_clip(row, shift, gutter_w),
                                None => row,
                            });
                        }
                        rich_view::RichRow::Text(note) => note,
                    };
                    // コードブロックの中の行。カーソルが箱の外なら、``` の行は高さを持たせない（描けなかった図の理由は残す）
                    let code = code_blocks.iter().find(|r| r.contains(&ix)).map(|r| {
                        // 記号を常に見せる設定では、囲みの行も枠の中に記号の色で見せる（Electron 版の codeblock.js は、記号を見せる行の囲みを隠さない）
                        let mut c = code_row(&lines, r, ix, reveal_of(r) || preview::show_marks());
                        if c.copy.is_some() {
                            c.vars =
                                crate::vars::has_vars(&crate::doc::code_block_text(&lines, ix));
                            c.done = copy_done == Some(ix);
                        }
                        c
                    });
                    if failure.is_none() && code.as_ref().is_some_and(|c| c.hidden) {
                        return div().h(px(0.)).into_any_element();
                    }
                    // ドラッグで選んでいる間は、押す前に記号を見せていた行だけ見せ続ける。表は全行をまとめて
                    let reveal = block_nav::revealed(&lines, ix, |l| {
                        line_revealed(read_only, frozen_reveal.as_ref(), &shown_rows, l)
                    });
                    // 文の中の式（記号を隠して描く行だけ。コードの中は対象外。表の行の式はセルごとに分けて描く）
                    let maths = if !reveal
                        // 表示中の表のセルは、記号を常に見せる設定でも式を描く（Electron 版の table.js の inlineHtml）
                        && (!preview::show_marks() || lines[ix].table.is_some())
                        && !matches!(lines[ix].kind, LineKind::Code | LineKind::Fence)
                    {
                        rich.inline_maths(ix, &lines[ix], window, cx)
                    } else {
                        Vec::new()
                    };
                    // 秘密の値を伏せずに見せるのは、カーソルのある行だけ（表は全行でなく、その行だけ。共有モード中は無し）
                    let secret_reveal = !crate::share::is_sharing()
                        && line_revealed(read_only, frozen_reveal.as_ref(), &shown_rows, ix);
                    let ctx = LineCtx {
                        table_tag_px: tag_widths.borrow_mut().of(
                            lines[ix].table.as_ref(),
                            zoom,
                            window,
                        ),
                        scaled: scaled.clone(),
                        reveal,
                        secret_reveal,
                        editable,
                        maths,
                        editing: editing
                            .as_ref()
                            .filter(|(line, _, _)| *line == ix)
                            .map(|(_, col, input)| (*col, input.clone())),
                        toggle: toggles.get(&ix).copied(),
                        selections: selections.clone(),
                        carets: if show_caret {
                            carets.get(&ix).cloned().unwrap_or_default()
                        } else {
                            Vec::new()
                        },
                        marked: marked.clone(),
                        link_exists: link_exists.clone(),
                        tip_gen,
                        link_tips_off,
                        layouts: layouts.clone(),
                        weak: weak.clone(),
                        table_rows: table_rows.clone(),
                        focus: focus.clone(),
                        zoom,
                        found: found.clone(),
                        found_current: found_current.clone(),
                        image_path: image_path.clone(),
                        image_source: image_source == Some(ix),
                        image_drag: image_drag
                            .filter(|((l, _), _)| *l == ix)
                            .map(|((_, start), w)| (start, w)),
                        image_bounds: image_bounds.clone(),
                        text_w: rich.width_px,
                        code,
                        // 表の行なら、表の頭からの位置（0 が見出し、1 が区切り）と、表の最後の行か
                        table_pos: lines[ix].table.as_ref().map(|_| {
                            let start = (0..ix)
                                .rev()
                                .take_while(|&j| lines[j].table.is_some())
                                .count();
                            let last = lines.get(ix + 1).is_none_or(|n| n.table.is_none());
                            (start, last)
                        }),
                        wrap_before: wrap_before.clone(),
                        cell_copy_done: cell_copy_done.filter(|(l, _)| *l == ix).map(|(_, c)| c),
                        table_selected: block_nav::table_range(&lines, ix).is_some_and(|t| {
                            let from = lines[t.start].start;
                            let to = lines[t.end - 1].src + lines[t.end - 1].text.len();
                            selections.iter().any(|r| r.start <= from && to <= r.end)
                        }),
                        // 主のカーソルのある表は、覚えた横のスクロール。ほかのカーソルのある表は、カーソルを追うだけ
                        table_shift: match (reveal && lines[ix].table.is_some(), table_scroll) {
                            (false, _) => 0.,
                            // 折り返さないときは、表の行も本文と一緒に横に動く
                            (true, _) if nowrap => 0.,
                            (true, Some(s))
                                if block_nav::table_range(&lines, ix).map(|r| r.start)
                                    == Some(s.start) =>
                            {
                                s.offset
                            }
                            (true, _) => source_table_shift(
                                &lines,
                                ix,
                                head,
                                &carets,
                                zoom,
                                rich.width_px,
                                gutter_w,
                            ),
                        },
                        // 主のカーソルのある表の最後の行に、横のスクロールバーを置く（はみ出しているときだけ）
                        table_bar: table_scroll.filter(|s| {
                            reveal
                                && s.max > 0.
                                && block_nav::table_range(&lines, ix)
                                    .is_some_and(|r| r.start == s.start && r.end == ix + 1)
                        }),
                        title_echo: title_echo == Some(ix),
                        // コールアウトの箱の最後の行（次の行が箱の外か、次の箱の題の行。閉じた題の行も）
                        callout_last: lines[ix].callout.is_some()
                            && (toggles.get(&ix) == Some(&true)
                                || lines
                                    .get(ix + 1)
                                    .is_none_or(|n| n.callout.is_none_or(|(_, head)| head))),
                        guides: guides.get(ix).cloned().unwrap_or_default(),
                        // 選択（カーソル）がブロックにかかっているときだけ（math.js 209〜211 行の touched）
                        math_src: rich.blocks.iter().any(|b| {
                            b.kind == doc::BlockKind::Math
                                && b.lines.contains(&ix)
                                && reveal_of(&b.lines)
                        }),
                    };
                    // カーソルのある行（強調する設定のときに地を付ける・行番号を太くする）
                    let active = focused && carets.contains_key(&ix);
                    let line_el = render_line(ix, &lines[ix], ctx);
                    // 空のメモは、本文の 1 行目に案内を補助の色で出す（style.css 562 行の .cm-placeholder。文は mdeditor.js 146 行）
                    let line_el = if editable && lines.len() == 1 && lines[0].text.is_empty() {
                        div()
                            .relative()
                            .child(line_el)
                            .child(
                                div()
                                    .absolute()
                                    .top_0()
                                    .left(px(style::LINE_PAD_L))
                                    .text_size(px(14. * zoom))
                                    .text_color(theme::muted())
                                    .child(tr(BODY_PLACEHOLDER)),
                            )
                            .into_any_element()
                    } else {
                        line_el
                    };
                    // 折り返さないときは、行を 1 段で組み、見える所の端で切って、横のスクロールの分だけ左へずらす。
                    //   行番号の欄の内側で切るので、番号は動かない（CodeMirror 6 の .cm-gutters と同じ）
                    let line_el = match body_shift {
                        Some(shift) => body_clip(line_el, shift, body_paint.clone()),
                        None => line_el,
                    };
                    let row = with_gutter(ix, line_el, active, zoom, gutter_w);
                    // E2E のときだけ、行を `#ln-<行の番号>` で探せるようにする（tools/e2e。ふつうの起動では包まない）
                    let row = if crate::app::e2e::enabled() {
                        div().id(("ln", ix)).w_full().child(row).into_any_element()
                    } else {
                        row
                    };
                    // 描けなかった図は、閉じの囲みの下に理由を足す
                    let row = match failure {
                        Some(note) => div()
                            .w_full()
                            .child(row)
                            .child(rich.failure_row(note))
                            .into_any_element(),
                        None => row,
                    };
                    // ヘルプは、本文の下に 40px の余白（style.css 1145 行の .helpview .e-page）
                    let row = if help && ix + 1 == line_count {
                        div().w_full().pb(px(40.)).child(row).into_any_element()
                    } else {
                        row
                    };
                    on_page(row)
                };
                // 本文の下の空き（Electron 版の .e-page の padding-bottom: 30vh）は、一覧の末尾の空きだけの項目にする。
                // 一覧の下の余白にすると、カーソルを見せる動き（scroll_to_reveal_item）が、どの行でも下の 30% を避けてしまう。
                // 最後の行に付けると、Ctrl+End で空きまで見せてしまう
                let tail = page_head::tail_space(
                    f32::from(window.viewport_size().height),
                    self.head_h.get() > 0.,
                );
                if (self.tail_h - tail).abs() >= 0.5 {
                    self.tail_h = tail;
                    let n = self.lines.len();
                    self.list_state.splice(n..n + 1, 1);
                }
                // 下の空きの高さは分かっているので、まだ測っていない間もスクロールバーがその高さで数える（scrollbar.rs の Rows）
                self.list_state.set_last_height(Some(px(tail)));
                list(self.list_state.clone(), move |ix, window, cx| {
                    if ix >= line_count {
                        // 本文の下の空きで押す・押したまま通ると、本文の尻に当てる（Electron 版は、本文より下の点を本文の尻と読み、
                        //   押した所から選び始める。tools/cm-parity で測った。R167 の追いレビュー）。前は何もせず、引いても選ばなかった
                        let (weak, weak2, focus) =
                            (tail_weak.clone(), tail_weak.clone(), tail_focus.clone());
                        return div()
                            .h(px(tail))
                            .on_mouse_down(MouseButton::Left, move |ev, window, cx| {
                                cx.stop_propagation();
                                window.focus(&focus);
                                let _ = weak.update(cx, |this, cx| {
                                    let end = this.buffer.len();
                                    this.mouse_down(end, ev.modifiers.shift, ev.click_count, cx)
                                });
                            })
                            .on_mouse_move(move |ev, _, cx| {
                                if ev.pressed_button != Some(MouseButton::Left) {
                                    return;
                                }
                                let _ = weak2.update(cx, |this, cx| {
                                    let end = this.buffer.len();
                                    this.mouse_drag(end, cx)
                                });
                            })
                            .into_any_element();
                    }
                    let el = row(ix, window, cx);
                    match head_h.get() {
                        h if ix == 0 && h > 0. => div().pt(px(h)).child(el).into_any_element(),
                        _ => el,
                    }
                })
                .size_full()
                // 一覧の上下の余白（紙の余白）。小窓の中身の欄は付けない: 余白は行の高さの合計に入らないので、中身が収まる高さに
                // 合わせても、余白の分（16px）だけホイールでスクロールできてしまう（Electron 版の .lp-body の余白は 4px・10px だけ）
                .when(!preview_body, |l| l.pt(px(page_head::LIST_PAD_TOP)).pb_2())
            })
            // 空の本文の案内は、本文の 1 行目の中に 1 つだけ出す（上の BODY_PLACEHOLDER。Electron 版の mdeditor.js 146 行）。
            //   ここにも重ねて描いていた所は消した（2 つが別の字体で描かれ、書き留め窓で字がずれて読めなかった。D37）
            .children(self.render_find_bar(window, cx))
            // 日本語入力の入力先を登録する（フォーカスがあるときだけ、文字が届く）
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, window, cx| {
                        // 本文の入れ物の左の端（横のスクロールバーを、行を切る箱の下に置くのに使う）
                        body_root_left.set(bounds.origin.x.into());
                        // reentry-lint: 描く所（paint の閉じた関数。編集欄の update の外）
                        let focus = entity.read(cx).focus_handle.clone();
                        window.handle_input(
                            &focus,
                            ElementInputHandler::new(bounds, entity.clone()),
                            cx,
                        );
                    },
                )
                .absolute()
                .size_full(),
            )
            .children(completion)
            // 小窓は、紙の頭（題・タグの行。app/render.rs で編集欄の後に描く）より後に描く（gpui::raised。囲みは紙）
            .children(self.render_link_preview(cx).map(gpui::raised))
            .children(table_pick)
            .children(table_menu)
            .children(image_menu)
            .children(self.render_context_menu(window, cx))
            .children(image_drag_listener)
            .children(table_bar_listener)
            .children(body_bar)
            .children(body_bar_listener)
            .children(drag_select_listener)
            .children(lightbox)
            .children(vars_dialog)
            .into_any_element()
    }
}

/// 行番号（設定でオンのとき）と、カーソルのある行の強調（設定でオンのとき）を付ける（Electron 版の設定と同じ）。
/// 行番号は CodeMirror の番号の欄と同じく、行の大きさによらず本文の 0.8 倍の等幅の字で、行の箱の上端にそろえる
/// （style.css 450〜452 行。見出しの行でも番号は大きくならない）。
/// 番号の欄の幅は `gutter_w`（gutter_width。全部の行で同じ）で、番号は右にそろえる。
/// 強調は行と番号に --active-line-bg（文字の色の 6%）を敷き、番号を文字の色の太字にする（style.css 542〜550 行）。
/// 帳面は塗らずに、行の下に墨の罫を 1 本引く（themes.css 542 行）
fn with_gutter(
    ix: usize,
    row: gpui::AnyElement,
    active: bool,
    zoom: f32,
    gutter_w: f32,
) -> gpui::AnyElement {
    let numbers = preview::line_numbers();
    let highlight = active && preview::active_line();
    if !numbers && !highlight {
        return row;
    }
    let ruled = theme::current().key == "ledger";
    let gutter = numbers.then(|| {
        let size = gutter_font_px(zoom);
        div()
            // E2E が、番号と本文の行の上端・番号の右の端・本文の左の端を比べる（tools/e2e/cases/linenumbers.test.mjs）
            .id(("ln-num", ix))
            .flex_none()
            // 行ごとの最小の幅（min-width: 2.5em）にすると、3 桁の番号の行だけ箱が広がり、本文が段々になった（2026-12-08）
            .w(px(gutter_w))
            .pl(px(GUTTER_PAD_L))
            .pr(px(GUTTER_PAD_R))
            .flex()
            .justify_end()
            .font_mono()
            .text_size(px(size))
            .line_height(px(size * style::text_prefs().line_height))
            .map(|d| {
                if highlight {
                    d.text_color(theme::text())
                        .font_weight(gpui::FontWeight::BOLD)
                } else {
                    // 番号の欄の薄さ（opacity: .55）を、文字の色の透明度で付ける（549 行）
                    d.text_color(theme::tint(theme::muted(), 55.))
                        .font_weight(gpui::FontWeight::NORMAL)
                }
            })
            .child((ix + 1).to_string())
    });
    div()
        .id(("ln-line", ix))
        .flex()
        .items_start()
        .w_full()
        .when(highlight && !ruled, |d| {
            d.bg(theme::tint(theme::text(), 6.))
        })
        .children(gutter)
        .child(
            div()
                .id(("ln-row", ix))
                .flex_1()
                .min_w_0()
                .relative()
                .child(row)
                .when(highlight && ruled, |d| {
                    d.child(
                        div()
                            .absolute()
                            .left_0()
                            .right_0()
                            .bottom_0()
                            .h(px(1.))
                            .bg(theme::text()),
                    )
                }),
        )
        .into_any_element()
}

/// 折り返さないときの行の入れ物（render/hscroll.rs）。見える所の幅で切り、中の行は 1 段で組んで `shift` だけ左へずらす。
/// 中の箱の幅は「見える所の幅 ＋ ずらす量」にして、行の地（コードの箱・選択の色・引用の線）が見える所の右の端まで届くようにする
/// （CodeMirror 6 は、中身の幅を一番広い行の幅にそろえる。見える所だけを見れば同じになる）。
/// 描くたびに、見える所の左の端・幅・ずらした量を `paint` に書く（窓の座標と本文の座標の換算に使う）
fn body_clip(
    row: gpui::AnyElement,
    shift: f32,
    paint: Rc<std::cell::Cell<hscroll::Painted>>,
) -> gpui::AnyElement {
    // 切る箱は、行の上へはみ出して描く物（窓枠のコードブロックの、上の線に乗せた言語の名前とコピーのボタン）の分だけ上へ伸ばす。
    //   GPUI は片方の向きだけを切れない（style.rs の overflow_mask は、x だけを隠しても縦も箱で切る）ので、負の余白と同じ量の
    //   上の余白で箱だけを伸ばし、行の高さと位置は変えない。外の flex の箱は、負の余白が親へ抜けない（ブロックの箱の余白の
    //   相殺）ようにするため
    let over = row_overhang();
    div()
        .w_full()
        .flex()
        .flex_col()
        .child(
            div()
                .w_full()
                .mt(px(-over))
                .pt(px(over))
                .overflow_hidden()
                .relative()
                // 縦に並べる flex の箱は、子の幅を「箱の幅 − 左右の余白」に伸ばすので、左の負の余白の分だけ子が広がる
                .flex()
                .flex_col()
                .child(
                    canvas(
                        |_, _, _| (),
                        move |bounds, _, _, _| {
                            paint.set(hscroll::Painted {
                                left: bounds.left().into(),
                                width: bounds.size.width.into(),
                                offset: shift,
                            });
                        },
                    )
                    .absolute()
                    .size_full(),
                )
                .child(div().ml(px(-shift)).whitespace_nowrap().child(row)),
        )
        .into_any_element()
}

/// 行の上へはみ出して描く物の高さ（px）。窓枠のコードブロックのコピーのボタン（code_copy の mt(-10)）と、言語の名前
/// （code_lang の top: -0.75 × fs_xs）の大きい方
fn row_overhang() -> f32 {
    (0.75 * f32::from(style::fs_xs())).max(10.)
}

/// 折り返さないときの、図・式・HTML のブロックの行の入れ物。本文の行（body_clip）と同じだけ左へずらし、見える所の端で切る。
/// 中の箱の幅は見える所の幅のまま（ユーザーの決め: ブロックは中身と一緒に横に動かす・幅は今のまま）。左右の余白を同じ量だけ
/// 逆に付けると、縦に並べる flex の箱が、子の幅を箱の幅のままにする。
/// 行番号を出しているときは、横に送った分だけ切る所を右へ寄せ、番号の欄の右の端で止める（本文の行と同じく、番号の欄の上に
/// 描かない）。送る前は切らず、折り返すときと同じ所に描く（ブロックの行は番号の欄を持たず、紙の左の端から置くため）
fn block_clip(row: gpui::AnyElement, shift: f32, gutter_w: f32) -> gpui::AnyElement {
    let gutter = shift.min(gutter_w);
    div()
        .w_full()
        .flex()
        .child(div().flex_none().w(px(gutter)))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .flex()
                .flex_col()
                // 中の箱の幅は、行の幅（番号の欄の分を含む）のまま
                .child(div().ml(px(-(shift + gutter))).mr(px(shift)).child(row)),
        )
        .into_any_element()
}

/// 行番号の欄の幅（px。行番号を出さないときは 0）。`lines` はメモの行の数。
/// CodeMirror 6 の lineNumbers と同じく、最後の行の番号の桁の数だけ 9 を並べた番号の幅で決め、全部の行で同じにする
/// （@codemirror/view の maxLineNumber・initialSpacer）。行が 99 → 100 と増えると、欄の全体が一度に広がる。
/// 最小は 2.5em（style.css 452 行の min-width: 2.5em。box-sizing: border-box なので、左右の余白 4px・10px を含む）。
/// 字を組むのは 1 回の描画で 1 回だけ（行ごとには測らない）
fn gutter_width(lines: usize, zoom: f32, window: &Window) -> f32 {
    if !preview::line_numbers() {
        return 0.;
    }
    let size = gutter_font_px(zoom);
    let nines = "9".repeat(gutter_digits(lines));
    let mut font = gpui::font(crate::themes_gen::FONT_MONO[0]);
    font.fallbacks = Some(gpui::FontFallbacks::from_fonts(
        crate::themes_gen::FONT_MONO[1..]
            .iter()
            .map(|f| f.to_string())
            .collect(),
    ));
    let run = gpui::TextRun {
        len: nines.len(),
        font,
        color: gpui::black(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let digits_w = f32::from(
        window
            .text_system()
            .shape_line(nines.into(), px(size), &[run], None)
            .width,
    );
    (GUTTER_PAD_L + digits_w + GUTTER_PAD_R).max(size * 2.5)
}

/// 行番号の欄に入れる番号の桁の数（`lines` 行のメモの、最後の行の番号の桁。少なくとも 1。@codemirror/view の maxLineNumber）
fn gutter_digits(lines: usize) -> usize {
    lines.max(1).to_string().len()
}

/// 行番号の字の大きさ（px）
fn gutter_font_px(zoom: f32) -> f32 {
    14. * zoom * GUTTER_EM
}

/// 行番号の字は本文の何倍か（style.css 450 行の .cm-gutters の font-size: .8em）
const GUTTER_EM: f32 = 0.8;
/// 行番号の箱の左右の余白（px。style.css 452 行の padding: 0 10px 0 4px）
const GUTTER_PAD_L: f32 = 4.;
const GUTTER_PAD_R: f32 = 10.;

/// 帳面（Ledger）の朱（themes.css 232 行の --shu。帳面だけの色なので、テーマの表には無い）
const LEDGER_SHU: u32 = 0xd7391fff;

/// 1 行を描くのに要るもの
struct LineCtx {
    /// 表の行なら、列ごとの一番広い札の幅（px。左右の余白を含む。実際の字体で測った物。表ごとに 1 回。table_view::TagWidths）
    table_tag_px: Rc<Vec<f32>>,
    /// 本文の画像を、描く大きさに縮めて読む入れ物（scaled_images.rs）
    scaled: gpui::Entity<super::scaled_images::ScaledImages>,
    /// 編集している $$ の式の行（記号のまま出す。等幅・.9em・コードの地・左右 14px。style.css 631 行の .cm-math-src）
    math_src: bool,
    /// 記号を見せる行か（カーソルのある行。ドラッグで選んでいる間は、押す前にカーソルがあった行）。
    /// false なら、記号を隠して描く（表の行はセルの並び）
    reveal: bool,
    /// 秘密の値を伏せずに見せる行か（カーソル・選択がこの行にかかっている。表は全行でなく、その行だけ。
    /// 閲覧専用・共有モード中は無し）。Electron 版の reveal.js 62 行の secretRevealLines（activeLines）
    secret_reveal: bool,
    /// この表の行のセルで編集しているなら、その列と入力欄
    editing: Option<(usize, gpui::Entity<TextInput>)>,
    /// 開閉の印（▾ / ▸）を出す行なら、畳んでいるか
    toggle: Option<bool>,
    /// 文の中に挟む式の画像（描けているもの。行の文字の中の位置）
    maths: Vec<(Range<usize>, rich_view::MathPic)>,
    /// すべてのカーソルの選択の範囲（本文の位置。空のものは含まない）
    selections: Rc<Vec<Range<usize>>>,
    /// この行にあるカーソルの位置（本文の位置。複数カーソルなら複数）
    carets: Vec<usize>,
    marked: Option<Range<usize>>,
    link_exists: Rc<dyn Fn(&str) -> bool>,
    /// 文字の吹き出しの作り直しの番号（Editor::tip_gen。要素の id に入れる）
    tip_gen: u64,
    /// リンクの題の吹き出しを出さない（プレビューの小窓を出している間）
    link_tips_off: bool,
    layouts: Rc<RefCell<HashMap<usize, LineLayout>>>,
    weak: WeakEntity<Editor>,
    focus: FocusHandle,
    /// この描画で描いた表の行の枠（Editor::table_rows）
    table_rows: Rc<RefCell<HashMap<usize, Bounds<Pixels>>>>,
    zoom: f32,
    /// メモ内の検索に一致した所（本文の位置）
    found: Rc<Vec<Range<usize>>>,
    /// 検索の今の一致（本文の位置）
    found_current: Option<Range<usize>>,
    /// 画像の行の、ファイルの場所を求める（見つからなければ None）
    image_path: ImageResolver,
    /// 画像の行を、記号のまま見せる（右クリックの「記号を表示して編集」）
    image_source: bool,
    /// この行でつまみをドラッグしている画像（行の中の書き方の始まり, 幅）
    image_drag: Option<(usize, f32)>,
    image_bounds: image_view::ImageBounds,
    /// 本文の文字の幅（画像を本文の幅に収めるため。まだ配置が無いときは 0）
    text_w: f32,
    /// コードブロックの中の行なら、箱の中での位置
    code: Option<CodeRow>,
    /// 表の行なら、表の頭からの位置（0 が見出し、1 が区切り）と、表の最後の行か
    table_pos: Option<(usize, bool)>,
    /// 表の行で、表全体が選択の中にあるか（ドラッグで表をまたいで選んでいる間。table.js 475 行）
    table_selected: bool,
    /// この行の表のセルのうち、コピーのボタンを押した直後のセルの列（1.2 秒だけ ✓ にする）
    cell_copy_done: Option<usize>,
    /// 折り返しの位置にあって、前の段の終わりに描くカーソル（End で動いた後）
    wrap_before: Rc<Vec<usize>>,
    /// 記号のまま出す表の行を、左へずらす幅（px。source_table_shift）
    table_shift: f32,
    /// 記号のまま出す表の最後の行なら、横のスクロールバー（table_scroll.rs の table_bar）
    table_bar: Option<table_scroll::TableScroll>,
    /// コールアウトの箱の最後の行か（下の線を引く）
    callout_last: bool,
    /// 書き換えられる本文か（閲覧専用・ロック中でない）
    editable: bool,
    /// タイトルと同じ先頭の見出しの行か（控えめに描く）
    title_echo: bool,
    /// 入れ子のリストの案内線を引く列（行頭からのバイト数。祖先の項目の記号の位置）
    guides: Vec<usize>,
}

/// 行の入れ物の種類。タイトルと同じ先頭の見出しは、見出し 4 の大きさにする
/// （Electron 版は本文の 1.05 倍。見出し 4 は 15px で、本文 14px の 1.07 倍）
fn row_kind(line: &DocLine, title_echo: bool) -> LineKind {
    if title_echo {
        LineKind::Heading(4)
    } else {
        line.kind.clone()
    }
}

/// 記号のまま出す表（`ix` 行目を含む）を、左へずらす幅（px）。表の行は折り返さないので、本文の幅からはみ出した所に
/// カーソルがあると見えない。そのときは表のすべての行を同じだけずらす（縦線はそろったまま。Electron 版は本文の
/// スクロール .e-scroll が横に動く。style.css 726 行）。ずらすのは主のカーソル（`head` は行と位置）が表の中なら
/// それで、無ければ表の中のほかのカーソルで。`text_w` は本文の文字の幅、`gutter_w` は行番号の欄の幅（gutter_width）
fn source_table_shift(
    lines: &[DocLine],
    ix: usize,
    head: (usize, usize),
    carets: &HashMap<usize, Vec<usize>>,
    zoom: f32,
    text_w: f32,
    gutter_w: f32,
) -> f32 {
    let Some(range) = block_nav::table_range(lines, ix) else {
        return 0.;
    };
    let caret = if range.contains(&head.0) {
        Some(head)
    } else {
        range
            .clone()
            .find_map(|l| carets.get(&l)?.first().map(|&c| (l, c)))
    };
    let Some((l, pos)) = caret else {
        return 0.;
    };
    let line = &lines[l];
    let col = pos.saturating_sub(line.src).min(line.text.len());
    let before = line.text.get(..col).unwrap_or(&line.text);
    // 行番号の欄の分も狭い
    let visible = text_w - style::LINE_PAD_L - style::LINE_PAD_R - gutter_w;
    table_shift(before, 14. * style::TABLE_EM * zoom, visible)
}

/// カーソルより前の文字が `before` のとき、カーソルが見えるよう左へずらす幅（px）。カーソルが右端から半角 2 字分の内側に
/// 来るまでずらす。`font` は表の文字の大きさ（px）、`visible` は文字を見せる幅（px）
fn table_shift(before: &str, font: f32, visible: f32) -> f32 {
    // 表の字体（BIZ UDGothic）は、半角が .5em・全角が 1em
    let x = crate::table::display_width(before) as f32 * 0.5 * font;
    (x + font - visible).max(0.)
}

/// 区切り線の行に引く線（1px の --line。行の高さの真ん中）。カーソルのある行は記号だけで、線は引かない
/// （Electron 版の livepreview.js の HorizontalRule）。`marks` は記号の字数（前後の空白を除く）
fn rule_line(previewing: bool, marks: usize, zoom: f32) -> Option<Div> {
    let line = div()
        .absolute()
        .top(gpui::relative(0.5))
        .h(px(1.))
        .bg(theme::border());
    if previewing {
        // 記号を隠した行: 行の幅いっぱいの線（style.css 674 行 .cm-hr-line。width 100%・border-top 1px）
        Some(
            line.left(px(style::LINE_PAD_L))
                .right(px(style::LINE_PAD_R)),
        )
    } else if preview::show_marks() {
        // 記号を常に見せる設定: 記号の右から行の右端まで（style.css 592 行 .cm-hr-src。--hr-x は記号の幅のおおよそ）
        let hr_x = (marks as f32 * 0.6 + 0.6) * 14. * zoom;
        Some(line.left(px(hr_x)).right_0())
    } else {
        None
    }
}

/// 選んだ範囲が行のどこにかかるか（seledges.js の build と同じ判定）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SelEdge {
    /// 行の頭から行末の改行まで選んでいる
    Full,
    /// 前の行から続く範囲が、この行の途中で終わる
    Left,
    /// この行の途中から始まる範囲が、次の行へ続く
    Right,
}

/// `start`〜`end` の行（`end` は行末。改行の手前）に、どの選択の印を付けるか。複数の選択がかかるときは Full を優先する
fn sel_edge(start: usize, end: usize, sels: &[Range<usize>]) -> Option<SelEdge> {
    let mut out = None;
    for r in sels.iter().filter(|r| !r.is_empty()) {
        let edge = if r.start <= start && r.end > end {
            SelEdge::Full
        } else if r.start < start && r.end > start {
            SelEdge::Left
        } else if r.start > start && r.start <= end && r.end > end {
            SelEdge::Right
        } else {
            continue;
        };
        if out != Some(SelEdge::Full) {
            out = Some(edge);
        }
    }
    out
}

/// 文の途中に挟む画像
enum InlinePic {
    /// 画像の書き方（`![](…)`・`![[…]]`）
    Image(crate::image::ImageRef),
    /// 描けた式（`$…$`）
    Math(rich_view::MathPic),
}

fn render_line(ix: usize, line: &DocLine, mut ctx: LineCtx) -> gpui::AnyElement {
    // 引用の中のコードブロックの行（箱を引用の線の内側に置く。この関数の終わりで包む）
    let quoted_code = ctx.code.is_some() && line.quote > 0;
    if !ctx.reveal
        && let Some(t) = &line.table
    {
        return table_view::render_table_row(ix, line, t, ctx);
    }
    // 画像だけの行は、カーソルがあっても画像を描く（記号は、右クリックの「記号を表示して編集」で出す）
    if !ctx.image_source
        && !matches!(line.kind, LineKind::Code | LineKind::Fence)
        && let Some(r) = crate::image::image_line(&line.text)
    {
        let path = (ctx.image_path)(&r);
        return image_view::render_image_line(image_view::ImageLine {
            ix,
            src: line.src,
            end: line.src + line.text.len(),
            image: r,
            path,
            text: line.text.clone(),
            carets: ctx.carets,
            drag_width: ctx.image_drag.map(|(_, w)| w),
            bounds: ctx.image_bounds,
            text_w: ctx.text_w,
            zoom: ctx.zoom,
            scaled: ctx.scaled,
            weak: ctx.weak,
            focus: ctx.focus,
        });
    }
    let sels: Vec<Range<usize>> = ctx
        .selections
        .iter()
        .filter_map(|r| doc::clip_to_line(line, r))
        .collect();
    let marked = ctx.marked.as_ref().and_then(|m| doc::clip_to_line(line, m));
    let found = find::clip(&ctx.found, line.src..line.src + line.text.len());
    let current = ctx.found_current.as_ref().and_then(|r| {
        find::clip(
            std::slice::from_ref(r),
            line.src..line.src + line.text.len(),
        )
        .pop()
    });
    let mut highlights =
        style::line_highlights(line, &*ctx.link_exists, &sels, marked, &found, current);
    // ライブプレビュー: カーソルのない行は、記号を隠して描く（色付けの位置も表示の位置に直す）
    let previewing = !ctx.reveal && !preview::show_marks();
    // 記号を見せている [[メモ]] には下線を引かない（style.css 603 行の .cm-wikilink-raw）
    if !previewing {
        for (r, s) in &mut highlights {
            let in_wiki = line.spans.iter().any(|sp| {
                matches!(sp.kind, SpanKind::Wiki(_))
                    && sp.range.start <= r.start
                    && r.end <= sp.range.end
            });
            if in_wiki {
                s.underline = None;
            }
        }
    }
    // 文の途中の画像。画像の記号は隠し、その位置で文字を分けて間に画像を描く。カーソルのある行でも画像のまま
    // （Electron 版と同じ。記号は右クリックの「記号を表示して編集」で出す）
    let images: Vec<(Range<usize>, crate::image::ImageRef)> =
        if !preview::show_marks() && !ctx.image_source {
            image_view::inline_image_spans(line)
        } else {
            Vec::new()
        };
    // 画像と式を、位置の順に並べる（画像の書き方の中にある式は、画像の側で描くので除く）
    let mut pics: Vec<(Range<usize>, InlinePic)> = images
        .into_iter()
        .map(|(r, i)| (r, InlinePic::Image(i)))
        .collect();
    let image_ranges: Vec<Range<usize>> = pics.iter().map(|(r, _)| r.clone()).collect();
    for (r, m) in std::mem::take(&mut ctx.maths) {
        if !image_ranges
            .iter()
            .any(|i| i.start < r.end && r.start < i.end)
        {
            pics.push((r, InlinePic::Math(m)));
        }
    }
    pics.sort_by_key(|(r, _)| r.start);
    // 記号を見せる行でも、カーソルの無い行の秘密の値は伏せる（Electron 版は、記号を常に見せる設定でも、
    // カーソルのある行のほかは伏せる。livepreview.js 435〜437 行・reveal.js 62 行）。共有モード中は、カーソルのある行でも伏せる。
    // 表を記号で出している行は、秘密のセル（secrets.js の secretCells）を伏せる
    let masked_secrets: Vec<Range<usize>> = if previewing || ctx.secret_reveal {
        Vec::new()
    } else {
        secret_ranges(line)
    };
    // 伏せ字の値を伏せて描くか（札の地 --code-inline-veil を敷く。style.css 815 行の .cm-secret.cm-masked）。
    // 記号を隠す行は hidden_ranges が伏せ、記号を見せる行はカーソルの無い行だけ伏せる
    let secret_masked = previewing || !ctx.secret_reveal;
    let conceal = if previewing {
        let mut hidden = preview::hidden_ranges(line);
        // タグの札の左右の余白（style.css 316 行 .cm-tag の padding 0 .45em）の分、タグの前後に空白（約 .5em）を足す
        for s in line
            .spans
            .iter()
            .filter(|s| matches!(s.kind, SpanKind::Tag(_)))
        {
            hidden.push((s.range.start..s.range.start, TAG_GAP));
            hidden.push((s.range.end..s.range.end, TAG_GAP));
        }
        hidden.extend(pics.iter().map(|(r, _)| (r.clone(), "")));
        preview::conceal(&line.text, &hidden)
    } else {
        // 記号を見せる行: 隠すのは文の途中の画像の記号と、伏せる秘密の値だけ
        let mut hidden: Vec<(Range<usize>, &'static str)> = masked_secrets
            .iter()
            .flat_map(|r| crate::secrets::mask_ranges(&line.text, r.clone()))
            .collect();
        // タグの札は記号を見せる行でも描くので、札の左右の余白の分の空白を、記号を隠す行と同じく足す
        // （足さないと、札の地が前後の字にかかる。style.css 316 行の .cm-tag の padding 0 .45em）。
        // 記号のまま出す表の行は札を描かず、空白も足さない（縦線がずれる。style.css 729 行は表の行の飾りの余白を外す）
        for s in line
            .spans
            .iter()
            .filter(|s| line.table.is_none() && matches!(s.kind, SpanKind::Tag(_)))
        {
            hidden.push((s.range.start..s.range.start, TAG_GAP));
            hidden.push((s.range.end..s.range.end, TAG_GAP));
        }
        hidden.extend(pics.iter().map(|(r, _)| (r.clone(), "")));
        preview::conceal(&line.text, &hidden)
    }
    .filter(|c| !c.text.is_empty() || !pics.is_empty())
    .map(Rc::new);
    if let Some(c) = &conceal {
        highlights = highlights
            .into_iter()
            .map(|(r, s)| (c.range_to_display(&r), s))
            .filter(|(r, _)| !r.is_empty())
            .collect();
    }
    // 空の行も、カーソルを置けるよう 1 行の高さを持たせる（空白 1 つで描く）
    let empty = line.text.is_empty();
    let text = conceal
        .as_ref()
        .map_or_else(|| line.text.clone(), |c| c.text.clone());
    // 文の途中の画像の位置（表示の位置）で、文字を分ける
    let cuts: Vec<usize> = conceal.as_ref().map_or_else(Vec::new, |c| {
        pics.iter().map(|(r, _)| c.to_display(r.start)).collect()
    });
    // インラインコード・変数の札は、半透明の地（--code-inline-veil）を選択の色の上に重ねる（style.css 595・816 行。
    // CodeMirror は選択を文字の下の層に描く）。札にかかる字と、札のすぐ隣の字（札の左右の余白は隣の字の上にはみ出して
    // 描くので、そこに塗ると札の上に出る）は、文字の地に選択の色を塗らず、札の下に pills_canvas が塗る
    let pills_drawn = cuts.is_empty() && !empty;
    let veils = if pills_drawn {
        veil_ranges(line, conceal.as_deref(), secret_masked)
    } else {
        Vec::new()
    };
    let mut sel_under: Vec<Range<usize>> = Vec::new();
    if !veils.is_empty() {
        let selection: gpui::Hsla = theme::selection().into();
        let near = |r: &Range<usize>| {
            veils.iter().any(|(v, _)| {
                (r.start < v.end && v.start < r.end) || r.end == v.start || r.start == v.end
            })
        };
        for (r, s) in &mut highlights {
            if s.background_color == Some(selection) && near(r) {
                s.background_color = None;
                sel_under.push(r.clone());
            }
        }
    }
    let pieces = preview::split_display(&text, &highlights, &cuts);
    // 分けた文字ごとの配置と、表示の位置の始まり（クリックの位置の計算に使う）
    let mut segs: Vec<(TextLayout, usize)> = Vec::new();
    let mut texts: Vec<gpui::AnyElement> = Vec::new();
    // 文字の一部の吹き出し（脚注の番号・記号を見せている [[リンク]]・本文に書いたパス。span_tip.rs）
    // 吹き出しの出る所（リンク・脚注）が無い行は、行を写さず、文字のまま描く
    let has_tips = !line.spans.is_empty()
        || line
            .inline
            .iter()
            .any(|(_, k)| matches!(k, crate::inline::Inline::Footnote(_)));
    let tip_line = has_tips.then(|| Rc::new(line.clone()));
    let tip_conceal = conceal.clone();
    let tip_exists = ctx.link_exists.clone();
    let link_tips_off = ctx.link_tips_off;
    let always_marks = preview::show_marks();
    // カーソルが行に触れている（記号を見せて編集している）行
    let active = ctx.reveal;
    for (k, (start, piece, hl)) in pieces.into_iter().enumerate() {
        let styled = if empty {
            StyledText::new(" ")
        } else {
            StyledText::new(piece).with_highlights(hl)
        };
        segs.push((styled.layout().clone(), start));
        let Some(tl) = tip_line.clone() else {
            texts.push(styled.into_any_element());
            continue;
        };
        let (tc, te) = (tip_conceal.clone(), tip_exists.clone());
        // GPUI の吹き出しは文字の塊（この要素）ごとで、塊の中で乗る字が別のリンクに変わっても作り直さず、前のリンクの題が
        //   前の場所に残った。乗っているリンクが変わったら・小窓を出したら、id を変えて吹き出しを作り直す（tip_gen）
        texts.push(
            gpui::InteractiveText::new(
                (
                    "line-text",
                    ((ix << 8) | k) ^ ((ctx.tip_gen as usize) << 40),
                ),
                styled,
            )
            .tooltip(move |i, window, cx| {
                let disp = start + i;
                let col = tc.as_ref().map_or(disp, |c| c.to_src(disp));
                // プレビューの小窓を出している間は、リンクの題の吹き出しを出さない（小窓の札に同じ名前が出ていて、
                //   吹き出しはリンクの字の下半分と札を隠していた。わざと Electron 版と違える。docs/regressions.md）
                if link_tips_off
                    && tl.spans.iter().any(|s| {
                        s.range.contains(&col) && matches!(s.kind, crate::doc::SpanKind::Wiki(_))
                    })
                {
                    return None;
                }
                let state = super::span_tip::LineState {
                    concealed: tc.is_some(),
                    active,
                    always_marks,
                };
                let text = super::span_tip::span_tip(&tl, col, state, &*te)?;
                Some(crate::tooltip::tip(text)(window, cx))
            })
            .into_any_element(),
        );
    }
    let layout = segs[0].0.clone();
    let pills = pills_canvas(
        line,
        conceal.as_deref(),
        secret_masked,
        &layout,
        ctx.zoom,
        pills_drawn,
        &sel_under,
    );
    let segs = Rc::new(segs);
    // 文の途中の画像で分けた行の、塊ごとの本文の始まり（最初は 0、次からは画像の終わり）
    let seg_src: Rc<Vec<usize>> = Rc::new(
        std::iter::once(0)
            .chain(pics.iter().map(|(r, _)| r.end))
            .collect(),
    );
    // 上下の移動・IME・補完の一覧の位置のための配置を覚える（分けた行は塊ごとに。上下の移動は論理行の同じ列へ）。
    //   覚えるのは描いたとき（下の canvas）。一覧は高さを測るためだけに行を作ることがあり（帯が出て欄の高さが
    //   変わったときなど）、その行の配置は位置が決まっていないので、読むと GPUI が落ちる
    let remember = Some((
        ctx.layouts.clone(),
        LineLayout {
            layout: layout.clone(),
            conceal: conceal.clone(),
            pieces: (!cuts.is_empty()).then(|| (segs.clone(), seg_src.clone())),
            kind: line.kind.clone(),
        },
    ));
    let styled: gpui::AnyElement = if cuts.is_empty() {
        texts.pop().expect("1 つはある")
    } else {
        let mut texts = texts.into_iter();
        let mut flow = div().flex().flex_wrap().items_end().children(texts.next());
        for ((range, pic), t) in pics.into_iter().zip(texts) {
            let el = match pic {
                InlinePic::Image(r) => image_view::render_inline_image(
                    (ctx.image_path)(&r),
                    &r,
                    Some(image_view::InlineGrip {
                        drag_width: ctx
                            .image_drag
                            .filter(|(start, _)| *start == range.start)
                            .map(|(_, w)| w),
                        spot: image_view::ImageSpot { line: ix, range },
                        bounds: ctx.image_bounds.clone(),
                        text_w: ctx.text_w,
                    }),
                    ctx.scaled.clone(),
                    ctx.weak.clone(),
                    ctx.focus.clone(),
                ),
                InlinePic::Math(m) => {
                    rich_view::render_inline_math(m, ctx.weak.clone(), ctx.focus.clone())
                }
            };
            flow = flow.child(el).child(t);
        }
        flow.into_any_element()
    };
    // コールアウトの題の行（記号を隠したとき）: 種類の名前の札を、題の前に置く
    let callout_head_on = match line.callout {
        // 記号を見せる行（伏せた値・文の途中の画像があって conceal がある行も）には札を置かない
        Some((k, true)) if conceal.is_some() && previewing => Some(k),
        _ => None,
    };
    // 線を切る紙の色の場所（コードブロックの言語の名前・コピーのボタン、コールアウトの名前・題）。行の選択の色より下に塗る
    let cuts = Cuts::default();
    let styled = match callout_head_on {
        Some(k) => {
            let titled = conceal.as_ref().is_some_and(|c| c.text != "u{200B}");
            callout_head(k, titled, 14. * ctx.zoom, styled, &cuts)
        }
        None => styled,
    };

    // 記号を隠して描いたリストの行: 隠した字下げと記号の代わりに、行の左に置く記号
    let list_mark = conceal
        .as_ref()
        .filter(|_| previewing && line.kind == LineKind::ListItem)
        .and_then(|_| lists::mark(&line.text))
        .map(|(m, _)| m);
    // 記号を隠して描いた行か（脚注の番号はクリックだけで説明へ移る。記号を見せている行は Ctrl+クリック）
    let concealed = conceal.is_some() && previewing;
    // カーソルの行か（本文に書いた URL は、カーソルの行でなければクリックで開ける。input.rs の click_span_at）
    let revealed = ctx.reveal;
    let src = line.src;
    let text_len = line.text.len();
    // カーソルの描画用（下の offset_at が conceal を持っていくので、先に控える）
    let caret_conceal = conceal.clone();
    let offset_at = {
        let segs = segs.clone();
        // 書記素の境目にそろえるための、表示の文字
        let shown: Rc<str> = text.as_str().into();
        // `caret`: カーソルを置く位置なら、点に近い方の字の境目（CodeMirror の posAtCoords と同じ。字の右半分を押すと
        // 字の後ろ）。リンク・脚注・ダブルクリックの単語など、押した字を知りたいときは、点を含む字の前
        move |pos: Point<Pixels>, caret: bool| {
            if empty {
                return src;
            }
            let index = |l: &TextLayout| {
                if caret {
                    l.closest_index_for_position(pos)
                } else {
                    l.index_for_position(pos)
                }
            };
            // 文の途中の画像で分けた行は、押した所を含む文字の塊で求める（無ければ最後の塊の近い所）
            let hit = segs
                .iter()
                .find_map(|(l, start)| index(l).ok().map(|i| (l, *start, start + i)));
            let (l, start, ix) = hit.unwrap_or_else(|| {
                let (l, start) = segs.last().expect("1 つはある");
                (
                    l,
                    *start,
                    start + index(l).unwrap_or_else(|nearest| nearest),
                )
            });
            // カーソルを置く位置は、点に近い方の書記素（国旗・結合の濁点など）の境目へ（grapheme_hit.rs）
            let ix = if caret {
                crate::grapheme_hit::round_to_grapheme(&shown, ix, f32::from(pos.x), |b| {
                    x_on_row(l, b.checked_sub(start)?, pos)
                })
            } else {
                ix
            };
            let col = conceal.as_ref().map_or(ix, |c| c.to_src(ix));
            src + col.min(text_len)
        }
    };
    let offset_at2 = offset_at.clone();
    let offset_at3 = offset_at.clone();
    let offset_at4 = offset_at.clone();
    // 押した点に近い境目が折り返しの位置で、押したのが前の段なら、カーソルを前の段の終わりに描く
    // （段の右の余白を押したとき。CodeMirror の posAtCoords は assoc -1 を返す）。文の途中の画像で分けた行は見ない
    let wraps_before = {
        let segs = segs.clone();
        move |pos: Point<Pixels>| {
            let [(l, _)] = segs.as_slice() else {
                return false;
            };
            let i = l
                .closest_index_for_position(pos)
                .unwrap_or_else(|nearest| nearest);
            match (
                l.position_for_index_biased(i, false),
                l.position_for_index_biased(i, true),
            ) {
                (Some(before), Some(after)) => before != after && pos.y < after.y,
                _ => false,
            }
        }
    };

    let mut row = style::footnote_def_line(
        style::line_container(&row_kind(line, ctx.title_echo), ctx.zoom),
        line,
        ctx.zoom,
    )
    // 記号のまま出す表の行は、等幅で折り返さない（style.rs の table_source_row）
    .when(line.table.is_some(), |d| {
        style::table_source_row(d, ctx.zoom)
    })
    // タイトルと同じ先頭の見出しは、上の余白を付けず薄い色で（style.css 569 行 .cm-title-echo）
    .when(ctx.title_echo, |d| d.pt_0().text_color(theme::muted()))
    .when(ctx.math_src, |d| {
        d.font_mono()
            .text_size(px(14. * 0.9 * ctx.zoom))
            .bg(theme::code_block_bg())
            .px(px(14.))
    })
    .relative()
    // タイトルと同じ先頭の見出しの吹き出し（titleecho.js 21 行の title）。文字のクリックは下の行がそのまま受ける
    .when(ctx.title_echo, |d| {
        d.child(
            div()
                .id("title-echo")
                .absolute()
                .inset_0()
                .tooltip(crate::tooltip::tip(tr(
                    "タイトルと同じ見出しです（ファイルにはそのまま残ります）",
                ))),
        )
    })
    // 帳面の見出しの魚尾と点の帯（ledger.rs）
    .map(|d| {
        crate::ledger::heading(
            d,
            &line.kind,
            ctx.title_echo,
            preview::show_marks(),
            ctx.zoom,
        )
    })
    // 引用は、左に 3px の --md-quote の線（style.css 654 行 .cm-quote。記号を見せている間も引く）
    .when(
        line.kind == LineKind::Quote && line.callout.is_none(),
        |d| {
            if theme::current().key == "ledger" {
                // 帳面は子持ち罫（外に墨の 3px、すき間 2px、内に 1px。themes.css 546〜549 行）
                d.border_l(px(3.))
                    .border_color(theme::text())
                    .pl(px(17.))
                    .child(
                        div()
                            .absolute()
                            .left(px(2.))
                            .top_0()
                            .bottom_0()
                            .w(px(1.))
                            .bg(theme::text()),
                    )
            } else {
                d.border_l(px(3.))
                    .border_color(rgba(theme::md().quote))
                    .pl(px(14.))
            }
        },
    )
    .map(|d| match line.callout {
        Some((k, head)) => callout_row(d, k, head, ctx.callout_last, callout_head_on.is_some()),
        None => d,
    })
    .map(|d| match &ctx.code {
        // コピーのボタンを置いた行は、右に 76px を空けて折り返す（コードの字がボタンの下に入らない。
        //   style.css 733 行の .cm-line.cm-codeblock-tools の padding-right: 76px）
        Some(c) => code_box(d, c).when(c.copy.is_some(), |d| d.pr(px(76.))),
        None => d,
    })
    .children(
        (line.kind == LineKind::Rule)
            .then(|| rule_line(previewing, line.text.trim().len(), ctx.zoom))
            .flatten(),
    )
    // 右クリック: 本文のメニュー（editor/context_menu.rs）
    .on_mouse_down(MouseButton::Right, {
        let weak = ctx.weak.clone();
        move |ev, _, cx| {
            let offset = offset_at3(ev.position, false);
            // 表の行も本文と同じメニュー（先頭近くに「表 ▸」。format.js の menuItems）
            let _ = weak.update(cx, |this, cx| {
                this.open_context_menu(offset, ev.position, cx)
            });
        }
    })
    // エクスプローラーからのファイルのドロップは、ドロップした位置へ入れる
    .on_drop({
        let weak = ctx.weak.clone();
        move |paths: &ExternalPaths, window, cx| {
            let offset = offset_at4(window.mouse_position(), true);
            let _ = weak.update(cx, |this, cx| {
                this.drop_files(paths.paths(), Some(offset), cx)
            });
        }
    })
    .on_mouse_down(MouseButton::Left, {
        let (weak, focus) = (ctx.weak.clone(), ctx.focus.clone());
        move |ev, window, cx| {
            let offset = offset_at(ev.position, false);
            let caret = offset_at(ev.position, true);
            let before_wrap = wraps_before(ev.position);
            window.focus(&focus);
            let _ = weak.update(cx, |this, cx| {
                // 脚注の番号: 説明の行へ移る（Electron 版と同じ）
                if (concealed || ev.modifiers.control)
                    && !ev.modifiers.shift
                    && !ev.modifiers.alt
                    && let Some(label) = this.footnote_at(offset)
                {
                    this.jump_to_footnote(&label, cx);
                    return;
                }
                // Ctrl+クリックで、伏せ字にした秘密の値をコピーする（クリックだけではコピーしない。Electron 版と同じ）
                if ev.modifiers.control
                    && let Some(value) = this.secret_at(offset)
                {
                    cx.write_to_clipboard(ClipboardItem::new_string(value));
                    cx.emit(EditorEvent::Notice(tr("値をコピーしました").into()));
                    return;
                }
                // リンク・タグを開く: 記号を隠して描いた行はクリックで、記号を見せている行は Ctrl+クリックで。本文に書いた URL は、
                //   カーソルの行でなければクリックで（Electron 版と同じ。click_span_at）
                if !ev.modifiers.shift
                    && !ev.modifiers.alt
                    && let Some(kind) = if ev.modifiers.control {
                        this.span_at(offset)
                    } else {
                        this.click_span_at(offset, concealed, revealed)
                    }
                {
                    cx.emit(EditorEvent::OpenSpan(kind));
                    return;
                }
                // Shift+Alt: 矩形選択を始める / Alt: カーソルを足す（Electron 版と同じ）
                match (ev.modifiers.alt, ev.modifiers.shift) {
                    (true, true) => this.rect_start(caret, cx),
                    (true, false) => this.toggle_cursor_at(caret, cx),
                    // ダブル・トリプルクリックは押した字の単語・行を選ぶので、押した字の前を渡す
                    _ if ev.click_count >= 2 => {
                        this.mouse_down(offset, ev.modifiers.shift, ev.click_count, cx)
                    }
                    _ => {
                        this.mouse_down(caret, ev.modifiers.shift, ev.click_count, cx);
                        if before_wrap {
                            this.mark_wrap_before(vec![this.selection.head]);
                        }
                    }
                }
            });
        }
    })
    .on_mouse_move({
        let weak = ctx.weak.clone();
        move |ev, _window, cx| {
            // リンクのプレビューは乗せた字で、ドラッグで選ぶ先は近い方の境目で
            let offset = offset_at2(ev.position, ev.pressed_button == Some(MouseButton::Left));
            // ボタンを押していなければ、リンクのプレビューのためにマウスの位置を伝える
            if ev.pressed_button != Some(MouseButton::Left) {
                let pos = ev.position;
                let now = ev.modifiers.control;
                let _ = weak.update(cx, |this, cx| {
                    this.hover_pointer(offset, concealed, revealed, now, cx);
                    this.hover(Some(offset), pos, now, cx)
                });
                return;
            }
            let _ = weak.update(cx, |this, cx| this.mouse_drag(offset, cx));
        }
    })
    .children(
        callout_head_on
            .filter(|_| crate::shape::is_frame())
            .map(|k| {
                callout_top_line(
                    k,
                    ctx.callout_last,
                    14. * ctx.zoom * style::text_prefs().line_height,
                )
            }),
    )
    // 線を切る紙の色（Cuts）は、選択の色より前に塗る（Electron 版は疑似要素で、選択の色より下に塗る）
    .child(cuts.layer(theme::bg()))
    // 選んだ範囲にかかる行は、行の箱の端まで選択の色を塗る（全体を選んだ行は箱ごと、範囲が前の行から続くなら左の 6px、
    // 次の行へ続くなら右の 2px。style.css 534〜536 行、seledges.js）。文字の下の選択の色は line_highlights が塗る
    .children(
        sel_edge(line.start, line.src + line.text.len(), &ctx.selections).map(|edge| {
            let band = div().absolute().top_0().bottom_0().bg(theme::selection());
            match edge {
                SelEdge::Full => band.left_0().right_0(),
                SelEdge::Left => band.left_0().w(px(style::LINE_PAD_L)),
                SelEdge::Right => band.right_0().w(px(style::LINE_PAD_R)),
            }
        }),
    )
    .children(pills)
    .map(|row| match &list_mark {
        // 記号の箱は行の左端から（lists.js は行の左の余白を字下げに使う）。折り返した 2 行目からは文頭にそろう
        Some(mark) => row
            .pl_0()
            .flex()
            .items_start()
            .child(list_mark_box(mark, ix, &ctx))
            .child(div().flex_1().min_w_0().child(styled)),
        // はみ出した表は、カーソルが見えるよう左へずらす（ずらした文字の配置で、クリックの位置とカーソルも動く）
        None if ctx.table_shift > 0. => {
            // flex-margin-lint: 本文の行は決まった幅で組むので、中身の幅を計る道を通らない
            row.child(div().flex_none().ml(px(-ctx.table_shift)).child(styled))
        }
        None => row.child(styled),
    })
    // 記号のまま出す表の行は、横のホイール・Shift+ホイールで横に動かす（R78。縦のホイールは本文のスクロールのまま）
    .when(line.table.is_some(), |row| {
        let weak = ctx.weak.clone();
        row.on_scroll_wheel(move |ev: &gpui::ScrollWheelEvent, _, cx| {
            let d = ev.delta.pixel_delta(px(16.));
            let dx = table_scroll::wheel_dx(f32::from(d.x), f32::from(d.y), ev.modifiers.shift);
            if dx != 0.
                && weak
                    .update(cx, |this, cx| this.scroll_table_by(ix, dx, cx))
                    .unwrap_or(false)
            {
                cx.stop_propagation();
            }
        })
    })
    .map(|row| match ctx.table_bar {
        Some(s) => row
            .pb(px(table_scroll::BAR_H))
            .child(table_scroll::table_bar(s, ix, ctx.weak.clone())),
        None => row,
    })
    // 畳んだ見出しの後ろの「…」の札。押すと開く（style.css 682 行の .cm-fold-placeholder、fold.js 184〜190 行）
    .map(|row| {
        if ctx.toggle != Some(true) || !matches!(line.kind, LineKind::Heading(_)) {
            return row;
        }
        // .5em・.75em は見出しの字に対する割合（style.css 566〜572 行の .cm-h1〜6 の大きさ）
        let em = match row_kind(line, ctx.title_echo) {
            LineKind::Heading(level) => style::heading_em(level).0,
            _ => 1.,
        };
        let font = 14. * em * ctx.zoom;
        let weak = ctx.weak.clone();
        let chip = div()
            .id(("fold-more", ix))
            .flex_none()
            .ml(px(0.5 * font))
            .px(px(8.))
            .text_size(px(0.75 * font))
            .line_height(gpui::relative(1.5))
            .font_weight(gpui::FontWeight::NORMAL)
            .text_color(theme::muted())
            .bg(theme::code_bg())
            .rounded(crate::shape::radius())
            .cursor_pointer()
            .tooltip(crate::tooltip::tip(tr("クリックで開く")))
            .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                // 行のクリック（カーソルを置く）にはしない
                cx.stop_propagation();
                let _ = weak.update(cx, |this, cx| this.toggle_fold(ix, cx));
            })
            .child("…");
        row.flex().items_center().child(chip)
    });

    // 見出し・コールアウトの開閉の印（style.css 676〜681 行 .cm-fold-toggle）。行の文頭の .3em 左外に、線の矢印（14px・余白 2px）を
    // 1 行目の真ん中の高さで置く。行にマウスを乗せたときと、閉じているときだけ見せる。閉じているときは右向き
    if let Some(folded) = ctx.toggle {
        let weak = ctx.weak.clone();
        let (em, top, line_h) = match line.kind {
            LineKind::Heading(level) if !ctx.title_echo => {
                let (em, top, _) = style::heading_em(level);
                (em, top, style::HEADING_LINE_HEIGHT)
            }
            _ => (1., 0., style::text_prefs().line_height),
        };
        let font = 14. * em * ctx.zoom;
        const BOX: f32 = 18.;
        row = row.group("jade-line").child(
            div()
                .absolute()
                .left(px(style::LINE_PAD_L - 0.3 * font - BOX))
                .top(px(font * top + (font * line_h - BOX) / 2.))
                .size(px(BOX))
                .id(("fold-toggle", ix))
                // fold.js 87・107 行の title
                .tooltip(crate::tooltip::tip(if folded {
                    tr("開く")
                } else {
                    tr("折りたたむ")
                }))
                .flex()
                .items_center()
                .justify_center()
                .rounded(crate::shape::radius())
                .text_color(theme::muted())
                .cursor_pointer()
                .when(!folded, |d| {
                    d.opacity(0.).group_hover("jade-line", |s| s.opacity(1.))
                })
                .hover(|s| s.bg(theme::hover_bg()).text_color(theme::text()))
                .child(crate::icons::icon(
                    if folded {
                        crate::icons::Icon::ChevronRight
                    } else {
                        crate::icons::Icon::ChevronDown
                    },
                    14.,
                ))
                .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                    // 行のクリック（カーソルを置く）にはしない
                    cx.stop_propagation();
                    let _ = weak.update(cx, |this, cx| this.toggle_fold(ix, cx));
                }),
        );
    }

    // コードブロックの、言語の名前とコピーのボタン（箱の最初の行に置く。カーソルの出入りでコードの文字が動かないようにする）
    if let Some(code) = &ctx.code {
        row = row
            .children(code.lang.clone().map(|l| code_lang(l, &cuts)))
            .children(code.copy.map(|on_line| {
                let weak = ctx.weak.clone();
                // ボタンは行より高く（24〜34px。行は 22.4px）、次の行へはみ出す。行の一覧は上から順に描くので、そのままでは
                //   次の行の地がボタンの下を塗りつぶし、押しても次の行のクリックになった（ユーザーの報告「コピーボタンのアイコンが
                //   見切れたりする」2026-12-04）。一覧の全部の行の後に、一覧の切りの中で描く（gpui::raised。vendor/gpui/JADE.md）。
                //   Electron 版も、ボタンは 2 行目に重なって全部見える（style.css 737〜740 行の .cm-copy）
                gpui::raised(
                    code_copy(
                        on_line,
                        code.lang.is_some(),
                        code.vars,
                        code.done,
                        ("code-copy", ix),
                        &cuts,
                    )
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                        // 行のクリック（カーソルを置く）にはしない
                        cx.stop_propagation();
                        let _ = weak.update(cx, |this, cx| this.copy_code_block(ix, window, cx));
                    }),
                )
            }));
    }

    // 入れ子のリストの案内線（祖先の項目の記号の位置に、行の高さいっぱいの細い縦線。続く行どうしがつながる）。
    // 字下げの空白は隠れないので、列はそのまま表示の位置になる。マウスは受けない（canvas は当たり判定を持たない）
    if !ctx.guides.is_empty() && !empty {
        let layout = layout.clone();
        let columns = ctx.guides.clone();
        let em = 14. * ctx.zoom;
        let drawn_marks = list_mark.is_some();
        row = row.child(
            canvas(
                |_, _, _| (),
                move |bounds, _, window, _| {
                    let guide = |x: Pixels| {
                        fill(
                            Bounds::new(
                                point(x, bounds.origin.y),
                                size(px(1.), bounds.size.height),
                            ),
                            theme::list_guide(),
                        )
                    };
                    if drawn_marks {
                        // 記号を図形で描いた行: 祖先の段ごとに、記号の箱の .42em の位置（lists.js の guideStyle）
                        for k in 0..columns.len() {
                            let x = (k as f32 * LIST_INDENT_EM + 0.42) * em;
                            window.paint_quad(guide(bounds.origin.x + px(x)));
                        }
                        return;
                    }
                    // 記号を見せている行: 祖先の記号（`-`）の文字の中ほど
                    for &col in &columns {
                        if let Some(p) = layout.position_for_index(col) {
                            window.paint_quad(guide(p.x + px(0.1 * em)));
                        }
                    }
                },
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full(),
        );
    }

    // カーソル（文字の配置が決まった後に描く。複数カーソルなら、この行のすべて）
    for caret in ctx.carets {
        // 折り返しの位置のカーソルは、ふだんは次の段の頭に、End で動いた後は前の段の終わりに描く（CodeMirror の assoc）
        let after_wrap = !ctx.wrap_before.contains(&caret);
        let col = if empty {
            0
        } else {
            caret.saturating_sub(src).min(text_len)
        };
        // 文の途中の画像で分けた行は、カーソルのある塊の配置で描く
        let piece = image_view::piece_of(&seg_src, col);
        let (layout, piece_start) = segs
            .get(piece)
            .map_or((layout.clone(), 0), |(l, s)| (l.clone(), *s));
        // 記号を隠した行（文の途中の画像・ドラッグの間）では、本文の位置を表示の位置にする
        let col = caret_conceal
            .as_ref()
            .map_or(col, |c| c.to_display(col))
            .saturating_sub(piece_start);
        row = row.child(
            canvas(
                |_, _, _| (),
                // カーソルは文字の色の細い縦線（style.css 520 行の .cm-cursor。CodeMirror の 1.2px）
                move |_, _, window, _| {
                    if let Some(p) = layout.position_for_index_biased(col, after_wrap) {
                        window.paint_quad(fill(
                            Bounds::new(point(p.x, p.y), size(px(1.2), layout.line_height())),
                            theme::text(),
                        ));
                    }
                },
            )
            .absolute()
            .size_0(),
        );
    }
    if let Some((layouts, line_layout)) = remember {
        row = row.child(
            canvas(
                |_, _, _| (),
                move |_, _, _, _| {
                    layouts.borrow_mut().insert(ix, line_layout);
                },
            )
            .absolute()
            .size_0(),
        );
    }
    // 引用の中のコードブロックは、箱（文字を含めた行の全体）を引用の線の内側に置く
    // （Electron 版は、引用の行の線と字下げの中に箱がある）。帳面は引用と同じ子持ち罫の色と余白
    if quoted_code {
        let (bar, pad) = if theme::current().key == "ledger" {
            (theme::text(), 17.)
        } else {
            (rgba(theme::md().quote), 14.)
        };
        return div()
            .w_full()
            .border_l(px(3.))
            .border_color(bar)
            .pl(px(pad))
            .child(row)
            .into_any_element();
    }
    row.into_any_element()
}

/// リストの 1 段の字下げの幅（本文の文字の何倍か。lists.js の INDENT）
const LIST_INDENT_EM: f32 = 1.6;

/// 記号を隠して描いたリストの行の、行の左に置く記号の箱（lists.js の ListMarkWidget と style.css 656〜673 行）。
/// 箱の幅は「深さ × 1.6em ＋ 記号の幅」。高さは 1 行（空白 1 つの文字で持たせる）で、記号は 1 行目の真ん中に置く。
/// 箇条書きは深さに応じて塗りの丸・白抜きの丸・四角（強調色の 85%）、番号は右寄せの薄い文字、チェックリストはチェックボックス
fn list_mark_box(mark: &lists::ListMark, ix: usize, ctx: &LineCtx) -> gpui::AnyElement {
    let em = 14. * ctx.zoom;
    let level = ctx.guides.len();
    let left = level as f32 * LIST_INDENT_EM * em;
    let accent = rgba(theme::md().accent);
    let mark_w = match mark {
        lists::ListMark::Bullet => 1.4,
        lists::ListMark::Task(_) => 1.8,
        lists::ListMark::Ordered(label) => (label.len() as f32 * 0.62 + 0.6).max(1.6),
    };
    let boxed = div()
        .relative()
        .flex_none()
        .w(px(left + mark_w * em))
        .child(" ");
    let centered = |d: Div, h: f32| {
        d.absolute()
            .top(gpui::relative(0.5))
            .mt(px(-h / 2.))
            .h(px(h))
    };
    match mark {
        lists::ListMark::Bullet => {
            // 記号の箱（0.9em）の真ん中に、深さ 0・1・2 の形を繰り返す
            let (d, round, ring) = match level % 3 {
                0 => (0.36 * em, true, false),
                1 => (0.36 * em, true, true),
                _ => (0.3 * em, false, false),
            };
            let color = theme::tint(accent, 85.);
            let dot = centered(div(), d)
                .left(px(left + 0.45 * em - d / 2.))
                .w(px(d))
                .rounded(if round { px(d / 2.) } else { px(1.) })
                .map(|e| {
                    if ring {
                        e.border(px(1.5)).border_color(color)
                    } else {
                        e.bg(color)
                    }
                });
            boxed.child(dot).into_any_element()
        }
        lists::ListMark::Ordered(label) => boxed
            .child(
                centered(div(), em * style::text_prefs().line_height)
                    .left(px(left))
                    .w(px((mark_w - 0.5) * em))
                    .flex()
                    .items_center()
                    .justify_end()
                    .text_color(theme::muted())
                    .child(label.clone()),
            )
            .into_any_element(),
        lists::ListMark::Task(checked) => {
            // チェックボックスは本文の大きさに付いてこない 13px（ブラウザの既定の大きさ）。印は強調色の塗りに白いチェック
            const SIZE: f32 = 13.;
            let (weak, focus) = (ctx.weak.clone(), ctx.focus.clone());
            // 帳面（Ledger）: 墨の 1px の四角（.82em）に、済んだものは朱のレ点を箱から右上へはみ出させる（themes.css 531〜541 行）
            let ledger = theme::current().key == "ledger";
            let size = if ledger { 0.82 * em } else { SIZE };
            let check = centered(div(), size)
                .mt(px(-size / 2. + 1.))
                .left(px(left))
                .w(px(size))
                .flex()
                .items_center()
                .justify_center()
                .when(!ledger, |d| d.rounded(px(2.)))
                .border_1()
                .cursor_pointer()
                .map(|d| {
                    if ledger {
                        d.bg(theme::bg())
                            .border_color(theme::text())
                            .when(*checked, |d| {
                                d.child(
                                    div()
                                        .absolute()
                                        .left(px(0.05 * em))
                                        .bottom(px(-0.08 * em))
                                        // 箱の幅（.82em）に収めず、字の大きさのまま右上へはみ出させる
                                        .w(px(1.15 * em))
                                        .whitespace_nowrap()
                                        .text_size(px(1.15 * em))
                                        .line_height(px(1.15 * em))
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .text_color(rgba(LEDGER_SHU))
                                        // Electron 版と同じ字体（themes.css 539 行の 700 1.15em "BIZ UDPGothic"）
                                        .font_family("BIZ UDPGothic")
                                        .child("レ"),
                                )
                            })
                    } else if *checked {
                        d.bg(accent)
                            .border_color(accent)
                            .text_color(gpui::white())
                            .child(crate::icons::icon(crate::icons::Icon::Check, 11.))
                    } else {
                        d.bg(theme::bg()).border_color(theme::muted())
                    }
                })
                .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                    // 行のクリック（カーソルを置く）にはしない
                    cx.stop_propagation();
                    window.focus(&focus);
                    let _ = weak.update(cx, |this, cx| this.toggle_check_line(ix, cx));
                });
            boxed.child(check).into_any_element()
        }
    }
}

/// 地を塗る札 1 つ（文字の範囲・地の色・左右の余白・高さ・角丸・点線の枠の色。枠は帳面のタグだけ）
type Pill = (
    Range<usize>,
    gpui::Rgba,
    f32,
    f32,
    Pixels,
    Option<gpui::Rgba>,
);

/// 文字の後ろに敷く札（インラインコードの地）。文字の装飾（HighlightStyle）では角丸と左右の余白を付けられないので、
/// 文字の配置から位置を求めて、文字より先に描く。`drawable` が false（文の途中の画像で文字を分けた行・空の行）なら敷かない
fn pills_canvas(
    line: &DocLine,
    conceal: Option<&preview::Concealed>,
    secret_masked: bool,
    layout: &TextLayout,
    zoom: f32,
    drawable: bool,
    selected: &[Range<usize>],
) -> Option<gpui::AnyElement> {
    if !drawable || line.table.is_some() || matches!(line.kind, LineKind::Code | LineKind::Fence) {
        return None;
    }
    let em = 14. * zoom;
    let shown = |r: &Range<usize>| conceal.map_or(r.clone(), |c| c.range_to_display(r));
    // （表示の範囲, 地の色, 左右にはみ出す幅, 高さ, 角丸）
    let code = line
        .inline
        .iter()
        .filter(|(_, k)| *k == crate::inline::Inline::Code)
        // style.css 595 行 .cm-inline-code: .88em の等幅の文字に padding 1px 4px、角丸 --radius
        .map(|(r, _)| {
            let h = 0.88 * 1.3 * em + 2.;
            (
                shown(r),
                theme::code_veil(),
                4.,
                h,
                crate::shape::radius(),
                None,
            )
        });
    // style.css 316 行 .cm-tag: 強調色の 12% の地、padding 0 .45em、角丸 --radius-chip
    let tags = line
        .spans
        .iter()
        // タグは、記号を見せている行（カーソルの行・記号を常に見せる設定）でも札にする（Electron 版の tags.js は行の表示によらず .cm-tag を付ける）
        .filter(|s| matches!(s.kind, SpanKind::Tag(_)))
        .map(|s| {
            let bg = crate::ledger::tag_bg().unwrap_or(theme::tint(theme::accent(), 12.));
            (
                tag_range(conceal, &s.range),
                bg,
                0.45 * em,
                1.3 * em,
                crate::shape::radius_chip(),
                // 帳面は点線の枠（ledger.rs）
                crate::ledger::tag_edge(),
            )
        });
    // style.css 816 行 .cm-var: インラインコードと同じ地、角丸 --radius（余白は付けない）
    let vars = crate::vars::var_ranges(&line.text).into_iter().map(|r| {
        (
            shown(&r),
            theme::code_veil(),
            0.,
            1.3 * em,
            crate::shape::radius(),
            None,
        )
    });
    // style.css 815 行 .cm-secret.cm-masked: 伏せ字の値はインラインコードと同じ地、角丸 --radius（値を伏せて描いた行だけ。
    // 値を見せるカーソルの行には敷かない）
    let secret = crate::secrets::secret_value(&line.text)
        .filter(|_| secret_masked)
        .map(|r| {
            (
                shown(&r),
                theme::code_veil(),
                0.,
                1.3 * em,
                crate::shape::radius(),
                None,
            )
        });
    let pills: Vec<Pill> = code
        .chain(tags)
        .chain(vars)
        .chain(secret)
        .filter(|(r, ..)| !r.is_empty())
        .collect();
    if pills.is_empty() {
        return None;
    }
    // 札の下に塗る選択の色: 選んだ範囲（表示の位置）と、左右に広げる幅。選んだ範囲の端が札の端なら、札の余白まで広げる
    let veils = veil_ranges(line, conceal, secret_masked);
    let unders: Vec<(Range<usize>, f32, f32)> = selected
        .iter()
        .filter(|s| !s.is_empty())
        .map(|s| {
            let pad_at = |at: usize, start: bool| {
                veils
                    .iter()
                    .find(|(v, _)| if start { v.start == at } else { v.end == at })
                    .map_or(0., |(_, p)| *p)
            };
            (s.clone(), pad_at(s.start, true), pad_at(s.end, false))
        })
        .collect();
    let layout = layout.clone();
    Some(
        canvas(
            |_, _, _| (),
            move |_, _, window, _| {
                let lh = layout.line_height();
                let bounds = layout.bounds();
                for (r, l, rr) in &unders {
                    let (Some(a), Some(b)) = (
                        layout.position_for_index(r.start),
                        layout.position_for_index(r.end),
                    ) else {
                        continue;
                    };
                    let second = layout.position_for_index((r.start + 1).min(r.end));
                    for (x0, x1, y) in pill_rows(a, second, b, bounds.left(), bounds.right()) {
                        window.paint_quad(gpui::fill(
                            Bounds::new(point(x0 - px(*l), y), size(x1 - x0 + px(l + rr), lh)),
                            theme::selection(),
                        ));
                    }
                }
                for (r, color, pad, h, radius, edge) in &pills {
                    let (Some(a), Some(b)) = (
                        layout.position_for_index(r.start),
                        layout.position_for_index(r.end),
                    ) else {
                        continue;
                    };
                    let mut paint = |x0: Pixels, x1: Pixels, y: Pixels| {
                        window.paint_quad(gpui::quad(
                            Bounds::new(
                                point(x0 - px(*pad), y + (lh - px(*h)) / 2.),
                                size(x1 - x0 + px(2. * pad), px(*h)),
                            ),
                            *radius,
                            *color,
                            px(if edge.is_some() { 1. } else { 0. }),
                            edge.unwrap_or(gpui::transparent_black().into()),
                            gpui::BorderStyle::Dotted,
                        ));
                    };
                    let second = layout.position_for_index((r.start + 1).min(r.end));
                    for (x0, x1, y) in pill_rows(a, second, b, bounds.left(), bounds.right()) {
                        paint(x0, x1, y);
                    }
                }
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .into_any_element(),
    )
}

/// 配置の位置 `ix` を、点 `pos` と同じ段に描くときの横の位置（折り返しの位置は、前の段の終わりと次の段の頭の
/// どちらか押した段の方。押した段に描かない位置は None）。押した点から書記素の境目を選び直すときに使う
pub(super) fn x_on_row(layout: &TextLayout, ix: usize, pos: Point<Pixels>) -> Option<f32> {
    let lh = layout.line_height();
    [true, false].into_iter().find_map(|after| {
        let p = layout.position_for_index_biased(ix, after)?;
        (pos.y >= p.y && pos.y < p.y + lh).then(|| f32::from(p.x))
    })
}

/// 半透明の地（--code-inline-veil）を選択の色の上に重ねる札（インラインコード・{{変数}}・伏せて描いた値）の、
/// 表示の範囲と左右の余白（px。インラインコードは padding 4px、ほかは無し。pills_canvas と同じ）
fn veil_ranges(
    line: &DocLine,
    conceal: Option<&preview::Concealed>,
    secret_masked: bool,
) -> Vec<(Range<usize>, f32)> {
    if line.table.is_some() || matches!(line.kind, LineKind::Code | LineKind::Fence) {
        return Vec::new();
    }
    let shown = |r: &Range<usize>| conceal.map_or(r.clone(), |c| c.range_to_display(r));
    line.inline
        .iter()
        .filter(|(_, k)| *k == crate::inline::Inline::Code)
        .map(|(r, _)| (shown(r), 4.))
        .chain(
            crate::vars::var_ranges(&line.text)
                .iter()
                .map(|r| (shown(r), 0.)),
        )
        .chain(
            crate::secrets::secret_value(&line.text)
                .filter(|_| secret_masked)
                .map(|r| (shown(&r), 0.)),
        )
        .filter(|(r, _)| !r.is_empty())
        .collect()
}

/// 札の地を塗る（左端, 右端, 行の上端）の並び。`a`・`b` は範囲の始まりと終わりの位置、`second` は 2 文字目の位置。
/// 折り返して 2 行にまたがったら、1 行目は行末まで、2 行目は行頭から塗る
fn pill_rows(
    a: Point<Pixels>,
    second: Option<Point<Pixels>>,
    b: Point<Pixels>,
    left: Pixels,
    right: Pixels,
) -> Vec<(Pixels, Pixels, Pixels)> {
    // 始まりがちょうど折り返しの位置なら（札ごと次の行へ送った。jade-linebreak は #タグ の中で折り返さない）、
    // 始まりの位置は前の行の行末になる。2 文字目が次の行なら、次の行の頭から塗る
    let a = match second {
        Some(s) if s.y > a.y => point(left, s.y),
        _ => a,
    };
    if a.y == b.y {
        vec![(a.x, b.x, a.y)]
    } else {
        vec![(a.x, right, a.y), (left, b.x, b.y)]
    }
}

/// 記号を隠した行で、タグの前後に足す空白（札の左右の余白の分。en space）。折り返しの規則（jade-linebreak）が、
/// この字と札の間で折り返さないので、jade-linebreak の字をそのまま使う
use jade_linebreak::TAG_GAP;

/// 記号を隠した行の、タグの文字の表示の範囲（前に足した空白は含めない）
fn tag_range(conceal: Option<&preview::Concealed>, r: &Range<usize>) -> Range<usize> {
    let Some(c) = conceal else {
        return r.clone();
    };
    let shown = c.range_to_display(r);
    let gap = if c.text[shown.clone()].starts_with(TAG_GAP) {
        TAG_GAP.len()
    } else {
        0
    };
    (shown.start + gap).min(shown.end)..shown.end
}

/// 窓枠のコールアウトの線の色（注意・警告だけ種類の色、ほかは操作していない枠の線。shapes.css 222〜223 行）
fn callout_line(kind: CalloutKind) -> gpui::Rgba {
    match kind {
        CalloutKind::Warning | CalloutKind::Danger => theme::callout(kind),
        _ => crate::shape::fr_rest(),
    }
}

/// コールアウトの行の箱（style.css 605〜611 行・shapes.css 222〜290 行）。`last` は箱の最後の行、
/// `top_on_line` は題の行で、上の線を行の真ん中に引く（記号を隠して、種類の名前を線に乗せる）とき。
/// - 窓枠: 面を塗らない 1px の線の箱（角丸 4px）
/// - ブロック: 種類の色の 10% の面と、左の 3px の線
/// - 帳面: 面を塗らず、左に子持ち罫（ledger.rs）
fn callout_row(d: Div, kind: CalloutKind, head: bool, last: bool, top_on_line: bool) -> Div {
    let co = theme::callout(kind);
    if !crate::shape::standard() {
        return crate::ledger::callout_row(d, kind);
    }
    let d = d
        .pl(px(14.))
        .pr(px(12.))
        .when(head, |d| d.font_weight(gpui::FontWeight::SEMIBOLD));
    if crate::shape::is_block() {
        let r = crate::shape::radius_lg();
        return d
            .bg(theme::tint(co, 10.))
            .border_l(px(3.))
            .border_color(co)
            .when(head, |d| d.pt(px(6.)).rounded_tr(r))
            .when(last, |d| d.pb(px(6.)).rounded_br(r));
    }
    let r = px(FRAME_BOX_RADIUS);
    let d = d.border_color(callout_line(kind));
    if top_on_line {
        // 線は callout_top_line が引く。箱の最後の行なら、線から下を空ける
        return d.pt_0().when(last, |d| d.pb(px(10.)));
    }
    d.border_l_1()
        .border_r_1()
        .when(head, |d| d.border_t_1().rounded_t(r).pt(px(6.)))
        .when(last, |d| d.border_b_1().rounded_b(r).pb(px(6.)))
}

/// 窓枠の本文の箱の角丸（shapes.css 224〜226 行。形の角丸の変数ではなく 4px）
const FRAME_BOX_RADIUS: f32 = 4.;

/// 窓枠のコールアウトの題の行の、上の線（行の 1 行目の真ん中から下に、上・左・右の線。最後の行なら下も）
fn callout_top_line(kind: CalloutKind, last: bool, line_h: f32) -> gpui::AnyElement {
    let r = px(FRAME_BOX_RADIUS);
    div()
        .absolute()
        .top(px(line_h / 2.))
        .left_0()
        .right_0()
        .bottom_0()
        .border_t_1()
        .border_l_1()
        .border_r_1()
        .rounded_t(r)
        .when(last, |d| d.border_b_1().rounded_b(r))
        .border_color(callout_line(kind))
        .into_any_element()
}

/// コールアウトの題の行の、種類の名前の札と題（窓枠: 上の線に乗せ、紙の色で線を切る。ブロック: 端を斜めに切った札）。
/// 題の文字は種類の色（.cm-callout-title）
fn callout_head(
    kind: CalloutKind,
    titled: bool,
    em: f32,
    title: gpui::AnyElement,
    cuts: &Cuts,
) -> gpui::AnyElement {
    if crate::ledger::on() {
        return crate::ledger::callout_head(kind, em, title);
    }
    let co = theme::callout(kind);
    let label = if crate::shape::is_block() {
        let paper = crate::shape::tag_paper();
        // 札の書体（shapes.css 623 行。shape::tag_font）
        crate::shape::tag_font(div())
            .flex()
            .flex_none()
            .mr(px(0.5 * em))
            .child(
                div()
                    // id は E2E が札の色を測るため（tools/e2e。Electron 版の .cm-callout-label）
                    .id("callout-label")
                    .pl(px(8.))
                    .pr(px(6.))
                    .bg(paper)
                    .text_size(style::fs_xs())
                    .font_weight(gpui::FontWeight::BOLD)
                    .line_height(gpui::relative(1.8))
                    .text_color(theme::text_strong())
                    .child(kind.label()),
            )
            .child(crate::shape::cut_end(paper))
            .into_any_element()
    } else {
        div()
            // id は E2E が名前の位置と地を測るため（tools/e2e。Electron 版の .cm-callout-label）
            .id("callout-label")
            .flex_none()
            // flex-margin-lint: 題の行は本文の行の決まった幅で組むので、中身の幅を計る道を通らない
            .ml(px(-4.))
            .pl(px(4.))
            .pr(px(6.))
            .text_size(style::fs_xs())
            .font_weight(gpui::FontWeight::NORMAL)
            .line_height(gpui::relative(1.5))
            .text_color(co)
            .child(kind.label())
            // 線を切る紙の色は、名前そのものではなく、選択の色より下の層に塗る（Cuts）
            .child(cuts.mark())
            .into_any_element()
    };
    let frame = !crate::shape::is_block();
    div()
        .flex()
        .items_center()
        .child(label)
        .child(
            div()
                .min_w_0()
                .text_color(co)
                .child(title)
                // 題の分も線を切る（名前と同じく、選択の色より下の層に塗る）
                .when(frame && titled, |d| d.pr(px(4.)).child(cuts.mark())),
        )
        .into_any_element()
}

/// コードブロックの範囲（開きの ``` の行から、閉じの ``` の行まで。閉じが無ければ文書の終わりまで）
fn code_block_ranges(lines: &[DocLine]) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut open: Option<usize> = None;
    for (i, line) in lines.iter().enumerate() {
        match (line.kind == LineKind::Fence, open) {
            (true, None) => open = Some(i),
            (true, Some(o)) => {
                out.push(o..i + 1);
                open = None;
            }
            (false, Some(o)) if line.kind != LineKind::Code => {
                out.push(o..i);
                open = None;
            }
            _ => {}
        }
    }
    if let Some(o) = open {
        out.push(o..lines.len());
    }
    out
}

/// コードブロックの中の 1 行の、箱の中での位置
#[derive(Clone)]
struct CodeRow {
    /// ``` の行で、カーソルが箱の外にあるので描かない
    hidden: bool,
    /// 箱の最初・最後の行（上・下の線を引く）
    begin: bool,
    end: bool,
    /// 箱の上に出す言語の名前（``` の行を隠しているとき、最初の行だけ）
    lang: Option<String>,
    /// コピーのボタンを置くなら、上の線に乗せるか（``` の行を隠しているとき）
    copy: Option<bool>,
    /// コピーする中身に {{変数}} がある（ボタンに「…」を添える）
    vars: bool,
    /// コピーした直後（ボタンを強調色の ✓ にする）
    done: bool,
}

/// 行の記号を見せるか（カーソル・選択の範囲がその行に触れている。`shown` は範囲ごとの（最初の行, 最後の行）。
/// ドラッグで選んでいる間は、押す前に見せていた行 `frozen`）。
/// フォーカスは見ない。操作していない方のペインでも、カーソルの行は記号を見せる（Electron 版の livepreview.js）
/// 閲覧専用（閲覧専用のタブ・ヘルプ・読めないファイル。`read_only`）では書き換えないので、どの行も記号を見せない（reveal.js 39 行の revealRanges）
/// 行の中の秘密の値の範囲（Electron 版の secrets.js の secretRanges の、この行の分）。コードの中は対象にしない。
/// 表のデータの行は、秘密のセル（`TableRow::secret`）の中身。どちらも、値を囲む強調の記号（`abc`・**abc**）は含めない
fn secret_ranges(line: &DocLine) -> Vec<Range<usize>> {
    if matches!(line.kind, LineKind::Code | LineKind::Fence) {
        return Vec::new();
    }
    let Some(t) = &line.table else {
        return crate::secrets::secret_value(&line.text)
            .into_iter()
            .collect();
    };
    crate::table::split_cells(&line.text)
        .into_iter()
        .zip(&t.secret)
        .filter(|(_, secret)| **secret)
        .filter_map(|(r, _)| {
            let value = crate::secrets::plain_value(&line.text[r]);
            let start = value.as_ptr() as usize - line.text.as_ptr() as usize;
            (!value.is_empty()).then(|| start..start + value.len())
        })
        .collect()
}

fn line_revealed(
    read_only: bool,
    frozen: Option<&std::collections::HashSet<usize>>,
    shown: &[(usize, usize)],
    line: usize,
) -> bool {
    if read_only {
        return false;
    }
    match frozen {
        Some(set) => set.contains(&line),
        None => shown.iter().any(|&(a, b)| a <= line && line <= b),
    }
}

/// 描くと高さ 0 になる行の範囲（並んだ順・重ならない）。本文のスクロールバーが位置に数えない（ListState::set_skipped。R216）。
/// 描く所（行の closure）と同じ決まりで、見えていない行も含めて求める:
/// - 畳んだ行（hidden）
/// - カーソルの無い図・式のブロックで、`empty_tail` が true のものの 2 行目から（rich_view.rs の row が 1 行目に画像を出す。
///   式は描いている間だけ文字のまま出すが、描き終わるたびに数が変わらないよう含める）
/// - カーソルの無いコードブロックの ``` の行（code_row の hidden）。描けなかった図は、閉じの ``` の行に理由を出すので数える
///
/// 高さ 0 の行を位置に数えると、つまみを動かしても本文が止まる区間ができ、ホイールで渡るとつまみが一度に動いた
fn empty_rows(
    lines: &[DocLine],
    folded: &[Range<usize>],
    rich: &[doc::RichBlock],
    code_blocks: &[Range<usize>],
    revealed: impl Fn(&Range<usize>) -> bool,
    empty_tail: impl Fn(&doc::RichBlock) -> bool,
    marks: bool,
) -> Vec<Range<usize>> {
    let mut out: Vec<Range<usize>> = folded.to_vec();
    // 図のブロックの始まりの行と、画像（か箱）を出すか
    let mut pictures: Vec<(usize, bool)> = Vec::new();
    for b in rich.iter().filter(|b| !revealed(&b.lines)) {
        let image = empty_tail(b);
        if image {
            out.push(b.lines.start + 1..b.lines.end);
        }
        if b.kind == doc::BlockKind::Mermaid {
            pictures.push((b.lines.start, image));
        }
    }
    for r in code_blocks {
        let picture = pictures
            .binary_search_by_key(&r.start, |p| p.0)
            .ok()
            .map(|i| pictures[i].1);
        if picture == Some(true) || revealed(r) || marks {
            continue;
        }
        let (open, last) = (r.start, r.end - 1);
        let closed = last > open && lines[last].kind == LineKind::Fence;
        if (open + 1..if closed { last } else { last + 1 }).is_empty() {
            continue;
        }
        out.push(open..open + 1);
        if closed && picture.is_none() {
            out.push(last..last + 1);
        }
    }
    // 並べて、重なり・続きをまとめる
    out.retain(|r| !r.is_empty());
    out.sort_by_key(|r| r.start);
    let mut merged: Vec<Range<usize>> = Vec::with_capacity(out.len());
    for r in out {
        match merged.last_mut() {
            Some(m) if r.start <= m.end => m.end = m.end.max(r.end),
            _ => merged.push(r),
        }
    }
    merged
}

/// `block` の中の `ix` 行目の位置。`revealed` はカーソルが箱の中にあるか（``` の行を見せる）
fn code_row(lines: &[DocLine], block: &Range<usize>, ix: usize, revealed: bool) -> CodeRow {
    let (open, last) = (block.start, block.end - 1);
    let closed = last > open && lines[last].kind == LineKind::Fence;
    let content = open + 1..if closed { last } else { last + 1 };
    if revealed || content.is_empty() {
        return CodeRow {
            hidden: false,
            begin: ix == open,
            end: ix == last,
            lang: None,
            copy: (ix == content.start && !content.is_empty()).then_some(false),
            vars: false,
            done: false,
        };
    }
    let begin = ix == content.start;
    // 引用の中のブロックは > も、リストの項目の中のブロックは記号も外す（codeblock.js 9 行の FENCE_RE）
    let lang = jade_core::markdown::fence_info(&lines[open].text)
        .unwrap_or("")
        .trim();
    CodeRow {
        hidden: ix == open || (closed && ix == last),
        begin,
        end: ix + 1 == content.end,
        lang: (begin && !lang.is_empty()).then(|| lang.to_owned()),
        copy: begin.then_some(true),
        vars: false,
        done: false,
    }
}

/// コードブロックの行の箱（style.css 731〜735 行・shapes.css 221〜234・615 行）
/// - 窓枠: 面を塗らない 1px の線の箱（--fr-rest、角丸 4px）。最初の行は名前の分 12px、最後の行は 8px 空ける
/// - ブロック: --code-bg の面（角丸 --radius-lg）。言語の札の分、最初の行を下げる
/// - 帳面: --code-bg の面
fn code_box(d: Div, c: &CodeRow) -> Div {
    if crate::ledger::on() {
        return crate::ledger::code_box(d, c.begin, c.end, c.lang.is_some());
    }
    if crate::shape::standard() && !crate::shape::is_block() {
        let r = px(FRAME_BOX_RADIUS);
        return d
            .border_l_1()
            .border_r_1()
            .border_color(crate::shape::fr_rest())
            .when(c.begin, |d| d.border_t_1().rounded_t(r).pt(px(12.)))
            .when(c.end, |d| d.border_b_1().rounded_b(r).pb(px(8.)));
    }
    let r = crate::shape::radius_lg();
    let top = match &c.lang {
        Some(_) if crate::shape::is_block() => f32::from(style::fs_xs()) * 1.8 + 6.,
        _ => 6.,
    };
    d.bg(theme::code_block_bg())
        .when(c.begin, |d| d.rounded_t(r).pt(px(top)))
        .when(c.end, |d| d.rounded_b(r).pb(px(6.)))
}

/// コードブロックの言語の名前（窓枠: 上の線に乗せて紙の色で線を切る。ブロック: 左上の角の、端を斜めに切った札）
fn code_lang(lang: String, cuts: &Cuts) -> gpui::AnyElement {
    if crate::ledger::on() {
        return crate::ledger::code_lang(lang);
    }
    let label = div()
        .text_size(style::fs_xs())
        .font_weight(gpui::FontWeight::NORMAL)
        .child(lang);
    if crate::shape::is_block() {
        let paper = crate::shape::tag_paper();
        // 札の書体（shapes.css 616 行。shape::tag_font）
        return crate::shape::tag_font(div())
            .absolute()
            .top_0()
            .left_0()
            .flex()
            .child(
                label
                    // id は E2E が札の色を測るため（tools/e2e。Electron 版の .cm-code-lang）
                    .id("code-lang")
                    .pl(px(8.))
                    .pr(px(6.))
                    .bg(paper)
                    .font_weight(gpui::FontWeight::BOLD)
                    .line_height(gpui::relative(1.8))
                    .text_color(theme::text_strong()),
            )
            .child(crate::shape::cut_end(paper))
            .into_any_element();
    }
    label
        // id は E2E が名前の位置と地を測るため（tools/e2e。Electron 版の .cm-code-lang）
        .id("code-lang")
        .absolute()
        .top(-style::fs_xs() * 0.75)
        .left(px(10.))
        .px(px(4.))
        .line_height(gpui::relative(1.5))
        .text_color(theme::muted())
        // 線を切る紙の色は、名前そのものではなく、選択の色より下の層に塗る（Cuts）
        .when(crate::shape::standard(), |d| d.child(cuts.mark()))
        .into_any_element()
}

/// 線を切る紙の色の場所（窓枠のコードブロックの言語の名前・コピーのボタン、コールアウトの名前・題）。
///   Electron 版は、紙の色を疑似要素で選択の色より下に塗る（部品そのものに塗ると、選んだときに、その範囲だけ選択の色が
///   隠れた。selection.test.js）。jade-rs は、部品の中に置いた印（mark）が先の段（prepaint）で枠を覚え、
///   行の選択の色より前に置いた層（layer）が、描く段（paint）でその枠を塗る。GPUI は窓の全部の prepaint を済ませてから
///   paint するので、層が印より前にあっても、塗るときには枠がそろっている
#[derive(Clone, Default)]
struct Cuts(Rc<RefCell<Vec<Bounds<Pixels>>>>);

impl Cuts {
    /// 置いた所（親の箱の枠）を、線を切る場所として覚える
    fn mark(&self) -> impl IntoElement {
        let cuts = self.0.clone();
        canvas(
            move |bounds, _, _| cuts.borrow_mut().push(bounds),
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0()
    }

    /// 覚えた場所を、紙の色で塗る
    fn layer(&self, paper: gpui::Rgba) -> impl IntoElement {
        let cuts = self.0.clone();
        canvas(
            |_, _, _| (),
            move |_, _, window, _| {
                for b in cuts.borrow_mut().drain(..) {
                    window.paint_quad(fill(b, paper));
                }
            },
        )
        .absolute()
        .inset_0()
    }
}

/// コードブロックのコピーのボタンの吹き出し。`vars` は {{変数}} を含む（値を聞くダイアログが出る）
///   文は Electron 版の util.js 70 行（makeCopyButton）と同じ
fn code_copy_tip(vars: bool) -> &'static str {
    if vars {
        tr("コピー（変数の値を入力）")
    } else {
        tr("コピー")
    }
}

/// コードブロックのコピーのボタン（線のアイコン 14px。style.css 740 行 .cm-copy）。
/// `on_line` なら窓枠の上の線の真ん中に乗せる（shapes.css 238 行）
/// `lang`: ``` の行を隠した言語付きのブロック（帳面は見出しの帯の上の端へ寄せる）。`vars` なら「…」を添え（値を聞くダイアログが出る）、`done`（コピーした直後）は強調色の ✓（style.css 737〜739 行、util.js の makeCopyButton）
fn code_copy(
    on_line: bool,
    lang: bool,
    vars: bool,
    done: bool,
    id: impl Into<gpui::ElementId>,
    cuts: &Cuts,
) -> gpui::Stateful<Div> {
    let frame = on_line && crate::shape::standard() && !crate::shape::is_block();
    div()
        .id(id)
        .absolute()
        .right(px(8.))
        .flex()
        .items_center()
        .cursor_pointer()
        .text_color(theme::muted())
        // 乗せると濃く（線に乗せないときは不透明に）。GPUI の hover は 1 つの要素に 1 回だけ（2 回目は debug 版で止まる）。
        // 押した直後（done）は、乗せても強調色の ✓ のまま（style.css 738 行の .done。乗せた色で上書きすると、
        // 乗せたまま押したときにコピーしたと分からなかった）
        .hover(move |s| {
            let s = if done { s } else { s.text_color(theme::text()) };
            if frame { s } else { s.opacity(1.) }
        })
        // 枠と地は Electron 版の button の既定（style.css 14〜16 行: 枠 1px var(--line)・地 var(--btn-bg)・角 var(--radius)）。
        //   ブロックは枠を透明に（shapes.css 433 行）、窓枠の線に乗せるときは地を塗らない（shapes.css 245〜247 行）
        .rounded(crate::shape::radius())
        .when(!crate::shape::is_block(), |d| {
            d.border_1().border_color(theme::border())
        })
        .map(|d| {
            if frame {
                // 線を切る紙の色は、ボタンそのものではなく、選択の色より下の層に塗る（Cuts）
                d.top_0()
                    .mt(px(-10.))
                    .h(px(20.))
                    .px(px(4.))
                    .child(cuts.mark())
            } else {
                d.top(px(4.))
                    .px(px(6.))
                    .py(px(4.))
                    .bg(theme::btn_bg())
                    .opacity(0.55)
            }
        })
        // 帳面の言語付き（``` の行を隠した）ブロックは、見出しの帯の上の端にそろえる（themes.css 565 行）
        .when(lang && crate::ledger::on(), |d| d.top_0())
        .map(|d| copy_icon(d, vars, done))
}

/// コピーのボタンの中身と吹き出し（コードブロックと表のセルで同じ。字は出さず、線のアイコン 14px。
/// `vars` なら「…」を添え、`done`（コピーした直後）は強調色の ✓。Electron 版の util.js の makeCopyButton。
/// ユーザーの決め（2026-12-02）: コピーのボタンは、字の「コピー」ではなくアイコンで統一する）
pub(super) fn copy_icon(d: gpui::Stateful<Div>, vars: bool, done: bool) -> gpui::Stateful<Div> {
    d.gap(px(1.))
        .when(done, |d| d.text_color(theme::accent_text()).opacity(1.))
        .child(crate::icons::icon(
            if done {
                crate::icons::Icon::Check
            } else {
                crate::icons::Icon::Copy
            },
            14.,
        ))
        .when(vars && !done, |d| {
            d.child(div().text_size(style::fs_xs()).font_ui().child("…"))
        })
        .tooltip(crate::tooltip::tip(code_copy_tip(vars)))
}

/// 一覧の位置を求められなかった描画で、次のフレームに描き直すか。
/// `retried` は前に描き直したときの（本文の版, カーソル）、`now` は今の（本文の版, カーソル）
fn retry_popup(unplaced: bool, retried: Option<(u64, usize)>, now: (u64, usize)) -> bool {
    // 描き直しは、同じ本文とカーソルにつき 1 回（求められないままでも描き直し続けない）。
    // 打つたびには、また 1 回描き直す（前は最初の 1 回だけで、描き直す前に続けて打った文字の後は描かれなかった）
    unplaced && retried != Some(now)
}

#[cfg(test)]
mod popup_retry_tests {
    use super::retry_popup;

    /// 続けて速く打っても、打つたびに 1 回は描き直す（前は最初の 1 文字で描き直しを使い切り、
    /// /ga や [[手 を一度に打つと、補完の一覧が出ないままだった）。同じ本文とカーソルでは描き直し続けない
    #[test]
    fn retries_once_per_edit() {
        // / を打った: 前の描画に / が無く、位置を求められない → 描き直す
        assert!(retry_popup(true, None, (1, 1)));
        // 描き直す前に g を打った: 本文が変わったので、もう一度描き直す
        assert!(retry_popup(true, Some((1, 1)), (2, 2)));
        // 描き直しても求められないままなら、描き直し続けない
        assert!(!retry_popup(true, Some((2, 2)), (2, 2)));
        // 求められたら描き直さない
        assert!(!retry_popup(false, Some((2, 2)), (3, 3)));
    }
}

#[cfg(test)]
mod gutter_tests {
    use super::gutter_digits;

    /// 行番号の欄の桁は、メモの最後の行の番号の桁（@codemirror/view の maxLineNumber と同じ: 1〜9 行は 1 桁、
    /// 10〜99 行は 2 桁、100〜999 行は 3 桁）。欄の幅は全部の行でこの桁に合わせるので、行ごとの番号の桁は見ない
    #[test]
    fn digits_follow_the_last_line_number() {
        for (lines, digits) in [
            (0, 1),
            (1, 1),
            (9, 1),
            (10, 2),
            (99, 2),
            (100, 3),
            (999, 3),
            (1000, 4),
            (10_000, 5),
        ] {
            assert_eq!(gutter_digits(lines), digits, "{lines} 行");
        }
    }
}

#[cfg(test)]
mod table_source_tests {
    use super::*;

    /// Electron 版の util.js 70 行（makeCopyButton）と同じ吹き出し
    #[test]
    fn code_copy_tip_follows_electron() {
        assert_eq!(code_copy_tip(false), "コピー");
        assert_eq!(code_copy_tip(true), "コピー（変数の値を入力）");
    }

    #[test]
    fn shifts_only_when_caret_is_past_the_edge() {
        // 収まる所のカーソルでは、ずらさない
        assert_eq!(table_shift("| a | b |", 12.6, 400.), 0.);
        // はみ出した所のカーソルは、右端の内側に来る（全角は半角 2 字分）
        let before = format!("| {} |", "あ".repeat(60));
        let shift = table_shift(&before, 12.6, 400.);
        let x = crate::table::display_width(&before) as f32 * 0.5 * 12.6;
        assert!(shift > 0.);
        assert!(x - shift <= 400. && x - shift > 380.);
    }

    #[test]
    fn whole_table_shares_the_shift_of_the_caret() {
        let wide = "x".repeat(200);
        let src = format!("前\n| a | b |\n| - | - |\n| {wide} | c |\n後");
        let lines = doc::layout(&src);
        let caret_line = 3;
        let head = (
            caret_line,
            lines[caret_line].src + lines[caret_line].text.len(),
        );
        let carets = HashMap::from([(caret_line, vec![head.1])]);
        let shifts: Vec<f32> = (1..=3)
            .map(|ix| source_table_shift(&lines, ix, head, &carets, 1., 400., 0.))
            .collect();
        // 表のすべての行が同じだけずれる（縦線がそろう）
        assert!(shifts[0] > 0.);
        assert!(shifts.iter().all(|&s| s == shifts[0]));
        // 表の外の行は、ずらさない
        assert_eq!(
            source_table_shift(&lines, 0, head, &carets, 1., 400., 0.),
            0.
        );
        // カーソルが表の頭なら、ずらさない
        let top = (1, lines[1].src);
        let carets = HashMap::from([(1, vec![top.1])]);
        assert_eq!(
            source_table_shift(&lines, 3, top, &carets, 1., 400., 0.),
            0.
        );
    }
}

#[cfg(test)]
mod code_block_tests {
    use super::*;

    /// 描くと高さ 0 になる行（本文のスクロールバーが位置に数えない。R216）: 図の 2 行目から・コードブロックの ``` の行・畳んだ行。
    /// カーソルのあるブロック・記号を見せる設定のコードブロックは数えず、描けなかった図は閉じの ``` の行（理由を出す）を数える
    #[test]
    fn empty_rows_lists_rows_that_draw_empty() {
        // 0 # A / 1〜4 図 / 5〜7 コードブロック / 8 段落
        let text = "# A\n```mermaid\ngraph TD\nA-->B\n```\n```sh\nls\n```\n段落";
        let lines = crate::doc::layout_with(text, false);
        let rich = crate::doc::rich_blocks(&lines);
        let code = code_block_ranges(&lines);
        let rows = |folded: &[Range<usize>], cursor: Option<usize>, drawn: bool, marks: bool| {
            let revealed = |r: &Range<usize>| cursor.is_some_and(|c| r.contains(&c));
            empty_rows(&lines, folded, &rich, &code, revealed, |_| drawn, marks)
        };
        // 図は 2 行目から閉じの ``` まで、コードブロックは開き・閉じの ``` の行（続く範囲はまとめる）
        assert_eq!(rows(&[], None, true, false), vec![2..6, 7..8]);
        // 描けなかった図: 開きの ``` だけ（中身は文字のまま、閉じの ``` の行に理由を出す）
        assert_eq!(rows(&[], None, false, false), vec![1..2, 5..6, 7..8]);
        // カーソルのあるコードブロックは ``` を見せる
        assert_eq!(rows(&[], Some(6), true, false), vec![2..5]);
        // カーソルのある図は文字のまま。コードブロックの ``` だけ
        assert_eq!(rows(&[], Some(2), true, false), vec![5..6, 7..8]);
        // 記号を見せる設定では、コードブロックの ``` を見せる（図は画像のまま）
        assert_eq!(rows(&[], None, true, true), vec![2..5]);
        // 畳んだ行と重なる・続く範囲はまとめる
        assert_eq!(rows(&[1..3, 6..9], None, true, false), vec![1..9]);
    }

    /// 札ごと次の行へ送ったとき（範囲の始まりがちょうど折り返しの位置）、前の行の終わりに空の地を塗らない（V04）
    #[test]
    fn pill_moved_to_next_row_paints_only_there() {
        let p = |x: f32, y: f32| point(px(x), px(y));
        // 始まりの位置は前の行の行末、2 文字目は次の行
        let rows = pill_rows(
            p(780., 0.),
            Some(p(10., 24.)),
            p(90., 24.),
            px(0.),
            px(800.),
        );
        assert_eq!(rows, vec![(px(0.), px(90.), px(24.))]);
        // 本当に 2 行にまたがる札は、1 行目は行末まで、2 行目は行頭から
        let rows = pill_rows(
            p(700., 0.),
            Some(p(712., 0.)),
            p(40., 24.),
            px(0.),
            px(800.),
        );
        assert_eq!(
            rows,
            vec![(px(700.), px(800.), px(0.)), (px(0.), px(40.), px(24.))]
        );
        // 1 行に収まる札
        let rows = pill_rows(p(10., 0.), Some(p(20., 0.)), p(60., 0.), px(0.), px(800.));
        assert_eq!(rows, vec![(px(10.), px(60.), px(0.))]);
    }

    /// 選択の色の上に半透明の地を重ねる札: インラインコード（余白 4px）・{{変数}}・伏せて描いた値
    #[test]
    fn veils_are_code_vars_and_masked_secrets() {
        let lines = crate::doc::layout_with("a `b` {{c}}\npassword: abc123", false);
        let t = &lines[0].text;
        assert_eq!(
            veil_ranges(&lines[0], None, true),
            vec![
                // 中身の字（記号の ` は含めない。札は余白 4px で記号の所まで広がる）
                (t.find('b').unwrap()..t.find('b').unwrap() + 1, 4.),
                (t.find("{{").unwrap()..t.len(), 0.)
            ]
        );
        // 伏せ字の札は、値を伏せて描いた行だけ（値を見せるカーソルの行は、記号を隠していても札を敷かない）
        let c = preview::conceal(&lines[1].text, &[(0..1, "")]);
        assert!(c.is_some());
        assert!(veil_ranges(&lines[1], c.as_ref(), false).is_empty());
        let v = veil_ranges(&lines[1], c.as_ref(), true);
        assert_eq!(v.len(), 1);
    }

    /// 伏せる範囲: 「項目: 値」の値と、表のデータの行の秘密のセルの中身（強調の記号は含めない）。コードの中・見出しの行は無し
    #[test]
    fn secret_ranges_cover_fields_and_table_cells() {
        let lines = crate::doc::layout(
            "パスワード: **abc**\n| 項目 | 値 |\n|---|---|\n| password | `tbl` |\n```\npassword: code\n```",
        );
        let at = |ix: usize, s: &str| {
            let a = lines[ix].text.find(s).unwrap();
            a..a + s.len()
        };
        assert_eq!(secret_ranges(&lines[0]), [at(0, "abc")]);
        assert!(secret_ranges(&lines[1]).is_empty(), "見出しの行");
        assert!(secret_ranges(&lines[2]).is_empty(), "区切りの行");
        assert_eq!(secret_ranges(&lines[3]), [at(3, "tbl")]);
        assert!(secret_ranges(&lines[5]).is_empty(), "コードブロックの中");
    }

    /// 操作していない方のペインでも、カーソルの行は記号を見せる（Electron 版の livepreview.js は、
    /// フォーカスを見ずにカーソルの行で決める。レビュー 9 の V14）
    #[test]
    fn caret_line_shows_marks_without_focus() {
        let carets = [(3, 3)];
        assert!(line_revealed(false, None, &carets, 3));
        assert!(!line_revealed(false, None, &carets, 2));
        // ドラッグで選んでいる間は、押す前の行だけ
        let frozen = std::collections::HashSet::from([2]);
        assert!(line_revealed(false, Some(&frozen), &carets, 2));
        assert!(!line_revealed(false, Some(&frozen), &carets, 3));
        // 選んだ範囲が触れている行は、すべて記号を見せる（reveal.js の touches）
        let selected = [(1, 4)];
        assert!((1..=4).all(|l| line_revealed(false, None, &selected, l)));
        assert!(!line_revealed(false, None, &selected, 5));
    }

    /// 閲覧専用では、カーソルの行でも記号を見せない（前は見出しの ##・太字の **・表の記号が出た。reveal.js 39 行）
    #[test]
    fn read_only_never_shows_marks() {
        let carets = [(3, 3)];
        assert!(!line_revealed(true, None, &carets, 3));
        let frozen = std::collections::HashSet::from([3]);
        assert!(!line_revealed(true, Some(&frozen), &carets, 3));
    }

    /// コードのコピーボタンを作っても落ちない（hover を 2 回付けると debug 版で止まる）。線の上と、線に乗せない形の両方
    #[cfg(debug_assertions)]
    #[test]
    fn code_copy_builds_in_debug() {
        for (on_line, lang) in [(false, false), (true, true)] {
            let _ = code_copy(on_line, lang, true, false, "copy-test", &Cuts::default());
        }
    }

    /// 選択の印（seledges.js と同じ）: 行（10〜20）を改行まで選べば全体、前から続けば左、次へ続けば右、行の中だけなら無し
    #[test]
    fn selection_edges_like_seledges() {
        assert_eq!(
            sel_edge(10, 20, std::slice::from_ref(&(5..21))),
            Some(SelEdge::Full)
        );
        assert_eq!(
            sel_edge(10, 20, std::slice::from_ref(&(10..21))),
            Some(SelEdge::Full)
        );
        assert_eq!(
            sel_edge(10, 20, std::slice::from_ref(&(5..15))),
            Some(SelEdge::Left)
        );
        assert_eq!(
            sel_edge(10, 20, std::slice::from_ref(&(12..25))),
            Some(SelEdge::Right)
        );
        assert_eq!(sel_edge(10, 20, std::slice::from_ref(&(12..15))), None);
        assert_eq!(
            sel_edge(10, 20, std::slice::from_ref(&(5..20))),
            Some(SelEdge::Left)
        );
        // 空の行（10〜10）も、改行まで選べば全体
        assert_eq!(
            sel_edge(10, 10, std::slice::from_ref(&(5..11))),
            Some(SelEdge::Full)
        );
        assert_eq!(sel_edge(10, 20, &[12..25, 0..30]), Some(SelEdge::Full));
    }

    #[test]
    fn hides_fences_only_when_cursor_is_outside() {
        let lines = doc::layout("前\n```js\na\nb\n```\n後\n```\nc");
        let blocks = code_block_ranges(&lines);
        assert_eq!(blocks, vec![1..5, 6..8]);
        let row = |ix, revealed| code_row(&lines, &blocks[0], ix, revealed);
        // カーソルが外: ``` の行は描かず、中身の最初の行に言語とコピー、最後の行で閉じる
        assert!(row(1, false).hidden && row(4, false).hidden);
        let first = row(2, false);
        assert!(!first.hidden && first.begin && !first.end);
        assert_eq!(first.lang.as_deref(), Some("js"));
        assert_eq!(first.copy, Some(true));
        assert!(row(3, false).end);
        // カーソルが中: ``` の行も箱の中。言語は出さない
        assert!(!row(1, true).hidden && row(1, true).begin && row(4, true).end);
        assert_eq!(row(2, true).lang, None);
        assert_eq!(row(2, true).copy, Some(false));
        // 閉じの無いブロックは、文書の終わりまで
        let open = code_row(&lines, &blocks[1], 7, false);
        assert!(open.begin && open.end && open.lang.is_none());
    }
    /// 引用の中のコードブロックの言語の札に、引用の > を入れない（codeblock.js 9 行の FENCE_RE は > を外す）
    #[test]
    fn quoted_fence_lang_has_no_quote_mark() {
        let lines = doc::layout("> ```js\n> a\n> ```");
        let blocks = code_block_ranges(&lines);
        let first = code_row(&lines, &blocks[0], 1, false);
        assert_eq!(first.lang.as_deref(), Some("js"));
    }
}
