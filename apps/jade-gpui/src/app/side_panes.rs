//! サイドバーの下の欄（お気に入り・ステータス・タグ）の描画。
//! どの欄も名前の乗った箱（shape::named_box。窓枠は線の箱、ブロックは斜めの札）で、
//! 行は Electron 版の .tag-row（style.css 205〜212 行、shapes.css 500〜501 行）

use super::*;
use crate::i18n::{tf, tr};
use std::cell::Cell;

use crate::shape::{self, Place};
use crate::ui_state::PaneKey;

/// ドラッグ中のお気に入り（`from` は `JadeApp::favorites` の番号。表示の番号ではない）
#[derive(Clone)]
struct DraggedFavorite {
    from: usize,
    title: gpui::SharedString,
}

impl Render for DraggedFavorite {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        drag_ghost()
            .flex()
            .gap_1()
            .child(icon(Icon::Star, 16.).text_color(theme::side_accent()))
            .child(self.title.clone())
    }
}

/// ドラッグ中の欄の仕切り（見た目は出さない）
#[derive(Clone)]
struct DraggedPaneSplitter;

impl Render for DraggedPaneSplitter {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        gpui::Empty
    }
}

/// 仕切りのドラッグ（list.js 1011〜1050 行）。押したときの高さを覚え、マウスを動かした量から欄の高さを決める
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct PaneDrag {
    key: PaneKey,
    /// 押したときのマウスの縦の位置
    y0: f32,
    /// 押したときの欄の中身の高さ
    h0: f32,
    /// 高さを取り合う欄と、押したときのその中身の高さ（タグの仕切りで、ステータスの欄が開いているとき）
    partner: Option<(PaneKey, f32)>,
    /// ほかから取れる高さ（ツリーの 3 行分を超えた余りと、タグの欄の中身）
    spare: f32,
}

impl PaneDrag {
    /// マウスが `y` のときの、この欄の高さと、取り合う欄の高さ（list.js 1036〜1041 行）
    fn heights(&self, y: f32) -> (f32, Option<(PaneKey, f32)>) {
        use crate::ui_state::PANE_MIN;
        // お気に入りは仕切りが欄の下にある（下へ引くと大きくなる）。ほかは欄の上
        let sign = if self.key == PaneKey::Fav { 1. } else { -1. };
        let max = match self.partner {
            Some((_, o0)) => (o0 - PANE_MIN).max(0.),
            None => self.spare,
        };
        let d = (sign * (y - self.y0))
            .min(max)
            .max((PANE_MIN - self.h0).min(0.));
        (self.h0 + d, self.partner.map(|(k, o0)| (k, o0 - d)))
    }
}

/// 前の描画で測った、欄の中身とツリーの高さ（描いていなければ 0）。仕切りを押したときに、ドラッグで取れる高さを決める
#[derive(Default)]
pub(super) struct PaneSizes {
    pub(super) fav: Cell<f32>,
    pub(super) status: Cell<f32>,
    pub(super) tag: Cell<f32>,
    /// ツリー（一覧の欄）の高さ
    pub(super) list: Cell<f32>,
}

impl PaneSizes {
    fn of(&self, key: PaneKey) -> &Cell<f32> {
        match key {
            PaneKey::Fav => &self.fav,
            PaneKey::Status => &self.status,
            PaneKey::Tag => &self.tag,
        }
    }

    /// 描き直す前に、どれも描いていないことにする（描いた欄が、置かれたときに書く）
    pub(super) fn clear(&self) {
        for c in [&self.fav, &self.status, &self.tag, &self.list] {
            c.set(0.);
        }
    }
}

/// 置かれた場所の高さから `chrome`（見出し・余白・線）を引いて書く（前の描画の高さを、仕切りを押したときに使う）。
/// 欄の外側（スクロールしない箱）に置く。スクロールする箱の中に置くと、GPUI が中身からはみ出したと数え、
/// スクロールバーの幅を取ったままになった（件数の右端が 10px ずれた）
pub(super) fn measure(
    sizes: Rc<PaneSizes>,
    pick: fn(&PaneSizes) -> &Cell<f32>,
    chrome: Pixels,
) -> impl IntoElement {
    gpui::canvas(
        move |b, _, _| pick(&sizes).set(f32::from(b.size.height - chrome).max(0.)),
        |_, _, _, _| (),
    )
    .absolute()
    .top_0()
    .bottom_0()
    .left_0()
    .w_0()
}

/// 欄の行の高さ（.tag-row の min-height 26px と、文字の高さ＋上下の余白 2px）
fn pane_row_h() -> Pixels {
    px(shape::TAG_ROW_H).max(crate::style::fs_ui() * 1.6 + px(4.))
}

/// 欄の行（.tag-row）。左に矢印の列（14px）を取り、`depth` で字下げする。
/// ブロックは左右いっぱいの面で、選択中は強調色のベタ塗り（shapes.css 500・501 行）
fn pane_row(id: gpui::ElementId, depth: usize, active: bool) -> gpui::Stateful<gpui::Div> {
    let block = shape::is_block();
    let key = id.to_string();
    let indent = shape::TREE_INDENT * depth as f32;
    div()
        .id(id)
        .flex_none()
        .h(pane_row_h())
        .when(!block, |d| d.mx(px(6.)))
        .pl(px(if block { 12. } else { 4. } + indent))
        .pr(px(12.))
        .flex()
        .items_center()
        .gap(px(4.))
        .rounded(shape::radius())
        .cursor_pointer()
        .text_color(theme::side_text())
        .when(active, shape::side_selected)
        // 乗せたときの色は 0.09 秒かけて移す（設定「動き」。motion.css の --mo-colors）
        .when(!active, |d| {
            crate::motion::hover_bg(d, key, theme::side_hover())
        })
}

/// 行の薄い文字（矢印・#・件数）。選択中の行は、行の文字の色のまま（.tag-row.active :is(.hash, .n, .arrow)）
fn row_sub(el: gpui::Div, active: bool) -> gpui::Div {
    if active {
        el
    } else {
        el.text_color(theme::side_muted())
    }
}

/// 行の右端の件数（.tag-row .n）
fn row_count(n: usize, active: bool) -> gpui::Stateful<gpui::Div> {
    row_sub(
        div()
            .flex_none()
            .text_size(crate::style::fs_xs())
            .child(n.to_string()),
        active,
    )
    // E2E が件数の右端を測る（tools/e2e/cases/shape-frame.test.mjs）
    .id("row-n")
}

/// 欄の見出しの中身（開閉の矢印と名前）。押すと欄を開閉する
fn pane_label(
    id: &'static str,
    open: bool,
    name: &'static str,
    extra: Option<gpui::Div>,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .cursor_pointer()
        // 乗せると字を濃くする（style.css 191・199 行、shapes.css 100 行）。帳面の帯は黒地に白い字のまま
        .when(shape::current().head != shape::Head::Band, |d| {
            d.hover(|s| s.text_color(theme::side_text()))
        })
        // 帳面の字間は、ステータス・タグの欄だけ（themes.css 489 行。お気に入りには無い）
        .child(shape::head_label(open, extra, name, id != "fav-head"))
}

impl JadeApp {
    /// サイドバーの欄（index.html 56〜80 行の並び）。上の段はツリーの上に置くお気に入りの欄とその下の仕切り、
    /// 下の段はツリーの下に置くステータス・タグの欄とその上の仕切り。
    /// 検索している間に出す欄は、panes_while_searching で決める（Electron 版と同じ）
    pub(super) fn render_panes(
        &self,
        cx: &mut Context<Self>,
    ) -> (Vec<AnyElement>, Vec<AnyElement>) {
        let query = self.search.read(cx).text().trim().to_lowercase();
        if self.vault.is_none() {
            return (Vec::new(), Vec::new());
        }
        let shown = panes_while_searching(&query);
        let (mut above, mut below) = (Vec::new(), Vec::new());
        if shown.favorites
            && let Some(fav) = self.favorites_pane(cx)
        {
            above.push(fav);
            // 畳んでいれば仕切りは出さない（style.css 112 行）
            if self.favorites_open {
                above.push(self.pane_splitter(PaneKey::Fav, cx));
            }
        }
        if shown.status
            && let Some(status) = self.status_pane(&query, cx)
        {
            if self.status_pane_open {
                below.push(self.pane_splitter(PaneKey::Status, cx));
            }
            below.push(status);
        }
        if shown.tag {
            if self.tag_pane_open {
                below.push(self.pane_splitter(PaneKey::Tag, cx));
            }
            below.push(self.tag_pane(&query, cx));
        }
        (above, below)
    }

    /// 欄の間の仕切り（style.css 110〜112 行の .vsplit、shapes.css 113 行）。高さ 0 の枠に、6px の帯を上下に 3px ずつはみ出して重ねる
    /// （見た目は欄の上の線のまま、つかめる高さだけを広げる）。帯は後の欄より上に描く（z-index 5）。
    /// ドラッグで中身の高さを変えて覚え、ダブルクリックでこの欄だけ既定の高さに戻す（list.js 1011〜1059 行）
    fn pane_splitter(&self, key: PaneKey, cx: &mut Context<Self>) -> AnyElement {
        let dragging = self.pane_drag.is_some_and(|d| d.key == key);
        let bar = div()
            .id(SharedString::from(format!("{}-splitter", key.key())))
            .absolute()
            .left_0()
            .right_0()
            // 窓枠は、次の箱の上の余白（14px）の中ほど（margin: 4px 0 -10px）
            .top(px(if shape::is_frame() { 4. } else { -3. }))
            .h(px(6.))
            .cursor(gpui::CursorStyle::ResizeRow)
            // 吹き出しは index.html 61・69・75 行の title と同じ
            .tooltip(crate::tooltip::tip(tr(
                "ドラッグで高さを変更（ダブルクリックで既定に戻す）",
            )))
            .when(dragging, |d| d.bg(theme::tint(theme::accent(), 60.)))
            .hover(|s| s.bg(theme::tint(theme::accent(), 60.)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, e: &gpui::MouseDownEvent, _, _| {
                    this.pane_drag = Some(this.start_pane_drag(key, f32::from(e.position.y)));
                }),
            )
            .on_drag(DraggedPaneSplitter, |_, _, _, cx| {
                cx.new(|_| DraggedPaneSplitter)
            })
            .on_drag_move(cx.listener(
                move |this, e: &gpui::DragMoveEvent<DraggedPaneSplitter>, _, cx| {
                    let Some(drag) = this.pane_drag.filter(|d| d.key == key) else {
                        return;
                    };
                    let (h, partner) = drag.heights(f32::from(e.event.position.y));
                    this.pane_heights.set(key, Some(h));
                    if let Some((k, o)) = partner {
                        this.pane_heights.set(k, Some(o));
                    }
                    cx.notify();
                },
            ))
            // 離したら高さを覚える（list.js 1042〜1047 行）。仕切りの外で離すこともあるので、外の離しも受ける
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.end_pane_drag(cx)),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.end_pane_drag(cx)),
            )
            // ダブルクリックで、この欄だけを既定の高さに戻す（取り合っていたステータスの高さは残す。list.js 1052〜1058 行）
            .on_click(cx.listener(move |this, e: &gpui::ClickEvent, _, cx| {
                if e.click_count() == 2 {
                    this.pane_heights.set(key, None);
                    this.save_ui(cx);
                    cx.notify();
                }
            }));
        div()
            .relative()
            .flex_none()
            .h(px(0.))
            .child(gpui::deferred(bar).with_priority(1))
            .into_any_element()
    }

    /// 仕切りを押したときの高さを覚える（list.js 1025〜1035 行）。
    /// タグの仕切りは、ステータスの欄が開いていればステータスと取り合う（ツリーは変えない）。ほかの仕切りはツリーとタグの欄から取る
    fn start_pane_drag(&self, key: PaneKey, y0: f32) -> PaneDrag {
        let sizes = &self.pane_sizes;
        let partner = (key == PaneKey::Tag && sizes.status.get() > 0.)
            .then(|| (PaneKey::Status, sizes.status.get()));
        let tag_body = if key != PaneKey::Tag {
            sizes.tag.get()
        } else {
            0.
        };
        let spare = (sizes.list.get() - f32::from(super::sidebar::tree_min_h())).max(0.) + tag_body;
        PaneDrag {
            key,
            y0,
            h0: sizes.of(key).get(),
            partner,
            spare,
        }
    }

    fn end_pane_drag(&mut self, cx: &mut Context<Self>) {
        if self.pane_drag.take().is_some() {
            self.save_ui(cx);
            cx.notify();
        }
    }

    /// お気に入りの欄（無ければ出さない。見つからないメモは飛ばす）。
    /// 行はツリーのメモと同じ形（#favlist の li.memo）。見出しに星を付ける（li.favhead）
    fn favorites_pane(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        // （self.favorites の番号, メモの番号, タイトル）。並べ替えは self.favorites の番号で行う
        let vault = self.vault.as_ref()?;
        let favs: Vec<(usize, usize, String)> = self
            .favorites
            .iter()
            .enumerate()
            .filter_map(|(pos, f)| {
                let idx = vault.find(f)?;
                Some((pos, idx, vault.memos()[idx].title.clone()))
            })
            .collect();
        if favs.is_empty() {
            return None;
        }
        let side_path = crate::prefs::side_path();
        let label = pane_label(
            "fav-head",
            self.favorites_open,
            tr("お気に入り"),
            // 帳面は黒い帯の上の白（themes.css 485 行）。ほかは強調色
            Some(
                icon(Icon::Star, 16.)
                    .when(!crate::ledger::on(), |d| d.text_color(theme::side_accent())),
            ),
        )
        .on_click(cx.listener(|this, _, _, cx| {
            this.favorites_open = !this.favorites_open;
            this.save_ui(cx);
            cx.notify();
        }));
        // 中身の高さ: 件数によらず 5 件分（仕切りで決めたらその高さ）。5 件分に 1px の余裕を足す（style.css 104〜106 行）
        let body_h = px(self
            .pane_heights
            .fav
            .unwrap_or(f32::from(super::sidebar::tree_row_h()) * 5. + 1.));
        let body = self.favorites_open.then(|| {
            let current = self.doc_memo();
            let block = shape::is_block();
            // #favlist の余白（窓枠は線の箱の中で 4px 6px）
            // id は E2E がお気に入りの一覧（Electron 版の #favlist）を探すため（tools/e2e）。
            //   高さは、件数によらず 5 件分（仕切りで決めたらその高さ）。超えたら欄の中でスクロールする。
            //   高さが足りなければ縮む（style.css 100・106 行）。5 件分に 1px の余裕を足す（同 104〜105 行）
            let mut list = div()
                .id("fav-list")
                .relative()
                .flex()
                .flex_col()
                .flex_shrink()
                .min_h_0()
                .overflow_y_scroll()
                .h(body_h)
                .when(!block, |d| d.px(px(6.)))
                .when(shape::is_frame(), |d| d.py(px(4.)));
            for (k, (pos, idx, title)) in favs.iter().cloned().enumerate() {
                let file = vault.memos()[idx].file.clone();
                let selected = current == Some(idx);
                list = list.child(
                    div()
                        .id(("fav", stable_id(&file)))
                        // E2E テストのときだけ、行の枠を上からの番号で覚える（id はメモのパスから作るので、番号では引けない）
                        .relative()
                        .children(super::e2e::target(|| format!("fav-row:{k}")))
                        .flex_none()
                        .h(super::sidebar::tree_row_h())
                        .pl(px(32.))
                        .pr(px(12.))
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .rounded(shape::radius())
                        .cursor_pointer()
                        .when(selected, shape::side_selected)
                        // 乗せたときの色は 0.09 秒かけて移す（設定「動き」。motion.css の --mo-colors）
                        .when(!selected, |d| {
                            crate::motion::hover_bg(d, format!("fav:{idx}"), theme::side_hover())
                        })
                        .when(side_path, |d| d.on_hover(Self::side_hover_on(cx, file)))
                        .on_click(cx.listener(move |this, ev: &gpui::ClickEvent, _, cx| {
                            // タブで開いているメモなら、そのタブのカーソル・選択のまま（初めてなら先頭。nav.js の gotoMemo）
                            this.open_memo_as(idx, Jump::Keep, ev.click_count() < 2, cx);
                            this.focus_doc = true;
                        }))
                        // 右クリックは、ツリーのメモの行と同じメニュー（list.js 1084 行で #favpane も onContextMenu）
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(move |this, ev: &gpui::MouseDownEvent, _, cx| {
                                this.memo_menu = this.memo_ref(idx).map(|r| (ev.position, r));
                                cx.notify();
                            }),
                        )
                        // ドラッグで並べ替える（Electron 版には無い、jade-rs の追加）
                        .on_drag(
                            DraggedFavorite {
                                from: pos,
                                title: title.clone().into(),
                            },
                            |d, _, _, cx| cx.new(|_| d.clone()),
                        )
                        // 落とすと入る側に線を出す（下へ動かすとこの行の後ろ、上へ動かすと前に入る。move_item）
                        .drag_over::<DraggedFavorite>(move |s, d, _, _| {
                            let s = if d.from < pos {
                                s.border_b_2()
                            } else {
                                s.border_t_2()
                            };
                            s.border_color(theme::side_accent())
                        })
                        .on_drop(cx.listener(move |this, d: &DraggedFavorite, _, cx| {
                            crate::tree::move_item(&mut this.favorites, d.from, pos);
                            this.favorites_chosen = true;
                            this.save_ui(cx);
                            cx.notify();
                        }))
                        // エクスプローラーのファイルを落とすと、このメモのフォルダへ取り込む（importer.js 142・171 行）。
                        //   取り込み先の印は、ツリーに描いているそのフォルダの行に付け、描いていなければこの行に付ける（importer.js 162〜165 行）
                        .drag_over::<gpui::ExternalPaths>({
                            // フォルダの行を探すのは、ファイルを重ねている間だけ（描くたびにツリーの全部をたどらない）
                            let drawn = self.tree_drawn.clone();
                            let rows = self.tree_rows.clone();
                            let folder = vault.memos()[idx].folder.clone();
                            move |s, _, _, _| {
                                let (start, end) = drawn.get();
                                let at = folder_row_of(&rows, &folder);
                                if at.is_some_and(|i| (start..end).contains(&i)) {
                                    s
                                } else {
                                    super::sidebar::drop_mark(s)
                                }
                            }
                        })
                        .on_drag_move({
                            let folder = vault.memos()[idx].folder.clone();
                            cx.listener(
                                move |this, e: &gpui::DragMoveEvent<gpui::ExternalPaths>, _, cx| {
                                    let over = e.bounds.contains(&e.event.position);
                                    let mine =
                                        this.fav_drop.as_ref().is_some_and(|(p, _)| *p == pos);
                                    if over && !mine {
                                        this.fav_drop = Some((pos, folder.clone()));
                                        cx.notify();
                                    } else if !over && mine {
                                        this.fav_drop = None;
                                        cx.notify();
                                    }
                                },
                            )
                        })
                        .on_drop({
                            let folder = vault.memos()[idx].folder.clone();
                            cx.listener(move |this, paths: &gpui::ExternalPaths, _, cx| {
                                this.fav_drop = None;
                                this.start_import(paths.paths().to_vec(), Some(folder.clone()), cx)
                            })
                        })
                        .child(icon(Icon::File, 14.).map(|i| {
                            if !selected {
                                i.text_color(theme::side_muted())
                            } else if block {
                                i
                            } else {
                                i.text_color(theme::side_accent())
                            }
                        }))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .child(crate::ellipsis::ellipsis(title)),
                        ),
                );
            }
            crate::scrollbar::scroll_y("fav-list-sb", list, crate::scrollbar::Base::Side)
                .into_any_element()
        });
        // 欄を出たら表示を開いているメモに戻す（Electron 版の #favpane の mouseleave）。
        // 高さが足りなければ、見出しを残して中身が縮む（style.css 100 行の #favpane: flex 0 1 auto）
        let (chrome_top, chrome_bottom) = shape::named_box_chrome();
        let pad_bottom = px(if shape::is_block() { 4. } else { 0. });
        Some(
            div()
                .id("fav-pane")
                .relative()
                .when(self.favorites_open, |d| {
                    d.child(measure(
                        self.pane_sizes.clone(),
                        |s| &s.fav,
                        chrome_top + chrome_bottom + pad_bottom,
                    ))
                })
                // 開いているときの欄の高さは、見出しと中身と下の余白の高さ（flex 0 1 auto。auto に任せると、線の箱の中身の
                //   高さを数え落として縮んでいた）。畳んだら見出しだけで、縮めない（帳面の畳んだ帯は、見出しの高さが形ごとに違う）
                .map(|d| {
                    if self.favorites_open {
                        d.flex_basis(chrome_top + chrome_bottom + body_h + pad_bottom)
                            .flex_shrink()
                            .min_h(chrome_top + chrome_bottom)
                    } else {
                        d.flex_none()
                    }
                })
                .overflow_hidden()
                .flex()
                .flex_col()
                // ブロックは欄の下に 4px（shapes.css 479 行）。中身（5 件分）の外に乗る（Electron 版の #favpane の padding-bottom）
                .pb(pad_bottom)
                .when(side_path, |d| {
                    d.on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                        if !*hovered {
                            this.set_side_hover(None, cx);
                        }
                    }))
                })
                .child(shape::named_box(
                    Place::Side,
                    label,
                    Some(favs.len().to_string().into()),
                    body,
                ))
                .into_any_element(),
        )
    }

    /// ステータスの欄（ステータスを付けたメモが無ければ出さない）。押すと status: で絞り込む
    fn status_pane(&self, query: &str, cx: &mut Context<Self>) -> Option<AnyElement> {
        let used: Vec<(Status, usize)> = self
            .status_counts
            .iter()
            .copied()
            .filter(|(_, n)| *n > 0)
            .collect();
        if used.is_empty() {
            return None;
        }
        // 見出し・行の吹き出しは Electron 版の index.html 72・78 行、list.js 699 行、tags.js 204〜207 行と同じ文
        let label = pane_label("status-head", self.status_pane_open, tr("ステータス"), None)
            .tooltip(crate::tooltip::tip(tr("ステータスの欄の開閉")))
            .on_click(cx.listener(|this, _, _, cx| {
                this.status_pane_open = !this.status_pane_open;
                this.save_ui(cx);
                cx.notify();
            }));
        // 中身の高さ: 使っている状態の数によらず 4 行分を取っておく（状態を使い始めても下の欄がずれないように。
        //   下の余白 6px と余裕 1px を含む。style.css 194 行）。窓枠は 3 行までなら出ている行の分だけ（shapes.css 94〜98 行）。
        //   仕切りで決めたら、どの形もその高さ（shapes.css 96 行の :not([style*="height"])）
        let lines = if shape::is_frame() {
            used.len().min(4)
        } else {
            4
        };
        let body_h = self
            .pane_heights
            .status
            .map(px)
            .unwrap_or(pane_row_h() * lines as f32 + px(7.));
        let body = self.status_pane_open.then(|| {
            // id は E2E が中身の高さを測るため（tools/e2e。Electron 版の #statuspane-body）
            let mut rows = div()
                .id("status-body")
                .flex()
                .flex_col()
                // 下の余白（窓枠は線の分を引いて 5px。shapes.css 89 行）
                .pb(px(if shape::is_frame() { 5. } else { 6. }))
                .relative()
                .flex_shrink()
                .min_h_0()
                .overflow_y_scroll()
                .h(body_h);
            for (s, n) in used {
                let active = status_active(query, s);
                rows = rows.child(
                    pane_row(("status", s as usize).into(), 0, active)
                        .tooltip(crate::tooltip::tip(tf!(
                            "{what}（{n} メモ）",
                            what = if active {
                                tr("絞り込みを外す").to_owned()
                            } else {
                                tf!(
                                    "ステータスが「{status}」のメモで一覧を絞り込む",
                                    status = s.display()
                                )
                            },
                            n = n
                        )))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let next = status_click(this.search.read(cx).text(), s, active);
                            this.search.update(cx, |input, cx| input.set_text(next, cx));
                        }))
                        // 矢印の列は空ける（.status-row の空の .arrow）
                        .child(div().w(px(14.)).flex_none())
                        .child(status_row_mark(s, active))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .child(crate::ellipsis::ellipsis(s.display())),
                        )
                        .child(row_count(n, active)),
                );
            }
            crate::scrollbar::scroll_y("status-rows-sb", rows, crate::scrollbar::Base::Side)
                .into_any_element()
        });
        // 高さが足りなければ、お気に入りと同じ速さで、見出しを残して縮む（style.css 183 行の #statuspane: flex 0 1 auto）
        let (chrome_top, chrome_bottom) = shape::named_box_chrome();
        Some(
            div()
                .relative()
                .when(self.status_pane_open, |d| {
                    d.child(measure(
                        self.pane_sizes.clone(),
                        |s| &s.status,
                        chrome_top + chrome_bottom,
                    ))
                })
                // 欄の高さは、見出しと中身の高さ（flex 0 1 auto。お気に入りの欄と同じ。畳んだら縮めない）
                .map(|d| {
                    if self.status_pane_open {
                        // 帳面は、縦書きの名前の帯の長さより低くしない（themes.css 465 行。R190）
                        d.flex_basis(
                            (chrome_top + chrome_bottom + body_h)
                                .max(shape::band_len(tr("ステータス"), None).unwrap_or_default()),
                        )
                        .flex_shrink()
                        .min_h(chrome_top + chrome_bottom)
                    } else {
                        d.flex_none()
                    }
                })
                .overflow_hidden()
                .flex()
                .flex_col()
                // id は E2E が欄の箱（Electron 版の #statuspane。外の余白を含まない）を測るため（tools/e2e）
                .child(
                    shape::named_box(Place::Side, label, None, body)
                        .id("status-pane")
                        // E2E テストのときだけ、欄の枠を覚える（tools/e2e/cases/textsize.test.mjs が見出しと比べる）
                        .when_some(super::e2e::target(|| "status-pane".to_owned()), |d, t| {
                            d.relative().child(t)
                        }),
                )
                .into_any_element(),
        )
    }

    /// タグの欄（親/子 は字下げして並べる。矢印で子を開閉、名前で tag: の絞り込み）。
    /// 高さは、一覧と残りを 1:2 で分け合い、中身より高くはしない（#tagpane の flex 1 1 0・max-height max-content）。
    /// 仕切りをドラッグして決めた高さがあれば、その高さ（.fixed）
    fn tag_pane(&self, query: &str, cx: &mut Context<Self>) -> AnyElement {
        let kinds = count_own(&self.tag_tree);
        let label = pane_label("tag-head", self.tag_pane_open, tr("タグ"), None)
            .tooltip(crate::tooltip::tip(tr("タグ欄の開閉")))
            .on_click(cx.listener(|this, _, _, cx| {
                this.tag_pane_open = !this.tag_pane_open;
                this.save_ui(cx);
                cx.notify();
            }));
        let count = (kinds > 0).then(|| SharedString::from(kinds.to_string()));
        if !self.tag_pane_open {
            return shape::named_box(Place::Side, label, count, None)
                .flex_none()
                .into_any_element();
        }
        let mut flat = Vec::new();
        flatten_tags(&self.tag_tree, 0, &self.tags_closed, &mut flat);
        // 中身の上下の余白（窓枠は 4px ずつ、ほかは下に 6px。shapes.css 87 行・style.css 205 行）
        let (pad_top, pad_bottom) = if shape::is_frame() {
            (4., 4.)
        } else {
            (0., 6.)
        };
        let mut rows = div()
            .id("tag-rows")
            .relative()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .pt(px(pad_top))
            .pb(px(pad_bottom));
        if flat.is_empty() {
            rows = rows.child(
                div()
                    .mx(px(6.))
                    .px(px(2.))
                    .pt(px(2.))
                    .pb(px(4.))
                    .text_color(theme::side_muted())
                    .child(tr("本文に #タグ と書くと付きます")),
            );
        }
        let content_h = if flat.is_empty() {
            crate::style::fs_ui() * 1.6 + px(6.)
        } else {
            pane_row_h() * flat.len() as f32
        } + px(pad_top + pad_bottom);
        for (node, depth) in flat {
            let key = node.path.to_lowercase();
            let active = tag_active(query, &node.path);
            let tag_path = node.path.clone();
            let has_kids = !node.children.is_empty();
            let open = !self.tags_closed.contains(&key);
            let toggle_key = key.clone();
            let arrow = div()
                .id(("tag-arrow", stable_id(&key)))
                .w(px(14.))
                .flex_none()
                .map(|d| {
                    if active {
                        d
                    } else {
                        d.text_color(theme::side_muted())
                    }
                })
                .when(has_kids, |d| {
                    d.child(icon(
                        if open {
                            Icon::ChevronDown
                        } else {
                            Icon::ChevronRight
                        },
                        14.,
                    ))
                    .tooltip(crate::tooltip::tip(if open {
                        tr("閉じる")
                    } else {
                        tr("開く")
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        if !this.tags_closed.remove(&toggle_key) {
                            this.tags_closed.insert(toggle_key.clone());
                        }
                        this.save_ui(cx);
                        cx.notify();
                    }))
                });
            rows = rows.child(
                pane_row(("tag", stable_id(&key)).into(), depth, active)
                    .tooltip(crate::tooltip::tip(tag_row_tip(
                        &node.path, has_kids, active, node.count,
                    )))
                    // 右クリックで札と同じメニュー（「#タグ で絞り込む」「タグの名前を変える…」）を出す
                    //   （Electron 版の tagrename.js 167〜174 行。.tag-row[data-tag] も札と同じ tagMenuItems）
                    .on_mouse_down(MouseButton::Right, {
                        let path = node.path.clone();
                        cx.listener(move |this, e: &gpui::MouseDownEvent, _, cx| {
                            this.tag_menu = Some((e.position, path.clone()));
                            cx.notify();
                        })
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let next = tag_click(this.search.read(cx).text(), &tag_path, active);
                        this.search.update(cx, |input, cx| input.set_text(next, cx));
                    }))
                    .child(arrow)
                    .child(row_sub(div().child("#"), active))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(crate::ellipsis::ellipsis(node.name.clone())),
                    )
                    .child(row_count(node.count, active)),
            );
        }
        let rows = match self.pane_heights.tag {
            // flex_1 の basis（0%）を、決めた高さに置き換える（basis 0 のままだと、余白の 8px まで潰れた）
            Some(h) => rows.flex_none().flex_basis(px(h)).h(px(h)),
            None => rows,
        };
        let (chrome_top, chrome_bottom) = shape::named_box_chrome();
        let tag_box = shape::named_box(
            Place::Side,
            label,
            count,
            Some(
                crate::scrollbar::scroll_y("tag-rows-sb", rows, crate::scrollbar::Base::Side)
                    .into_any_element(),
            ),
        )
        // id は E2E がタグの欄の箱（Electron 版の #tagpane。外の余白を含まない）を測るため（tools/e2e）
        .id("tag-box")
        .flex_1();
        // 欄の高さは見出しより小さくしない（style.css 179 行の min-height）
        div()
            .id("tag-pane")
            .relative()
            .child(measure(
                self.pane_sizes.clone(),
                |s| &s.tag,
                chrome_top + chrome_bottom,
            ))
            // 縮んでも見出しの高さは残す（style.css 179 行の #tagpane の min-height: calc(var(--fs-xs) * 1.6 + 13px)）。
            //   形ごとの見出し・余白（named_box_chrome）の方が高ければ、そちら
            .min_h((chrome_top + chrome_bottom).max(crate::style::fs_xs() * 1.6 + px(13.)))
            .flex()
            .flex_col()
            .map(|d| match self.pane_heights.tag {
                // 決めた高さ（#tagpane.fixed: flex 0 1000 auto）。高さが足りなければ、ほかの欄より先に縮む。
                //   欄の高さは見出しと中身の高さ（auto に任せると、箱の中身の高さを数え落とす。お気に入りの欄と同じ）
                //   帳面は、決めた高さでも、縦書きの名前の帯の長さより低くしない（欄の高さは、帯と中身の高い方。themes.css 468 行の
                //   grid。Electron 版で測った: 40px に決めた欄は 84.2px。R190 の追いレビュー）
                Some(h) => d
                    .flex_basis(
                        (chrome_top + chrome_bottom + px(h))
                            .max(shape::band_len(tr("タグ"), Some(kinds)).unwrap_or_default()),
                    )
                    .map(|mut d| {
                        d.style().flex_shrink = Some(1000.);
                        d
                    }),
                // 分け合うのは箱の高さ。窓枠の箱の上の余白（14px）は、分け合う前に取る（sidebar.rs の list_basis）
                //   中身より高くはしない（max-height: max-content）。帳面は、縦書きの名前の帯の長さも中身の高さに数える
                //   （themes.css 465 行。タグが 1・2 種類に減っても、帯の長さより低くしない。R190）
                None => d
                    .flex_grow()
                    .flex_basis(px(if shape::is_frame() {
                        shape::FRAME_BOX_MARGIN_Y
                    } else {
                        0.
                    }))
                    .max_h(
                        (content_h + chrome_top + chrome_bottom)
                            .max(shape::band_len(tr("タグ"), Some(kinds)).unwrap_or_default()),
                    ),
            })
            .child(tag_box)
            .into_any_element()
    }
}

/// ツリーの行のうち、フォルダ `folder`（仮想パス）の行の番号（畳んだフォルダの中で出ていなければ None）
fn folder_row_of(rows: &[TreeRow], folder: &str) -> Option<usize> {
    rows.iter()
        .position(|r| matches!(r, TreeRow::Dir { path, .. } if path == folder))
}

/// 検索欄を語に分ける（list.js 712 行の match の式。`"…"` で囲んだ語は 1 つ）
fn query_tokens(q: &str) -> Vec<&str> {
    static TOKEN: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r#"(?i)-?(?:(?:folder|tag|title|code|lang|status):)?"[^"]*"?|\S+"#)
            .expect("固定の正規表現")
    });
    TOKEN.find_iter(q).map(|m| m.as_str()).collect()
}

/// 検索の条件のうち、除外でない `field` の語（小文字）
fn wanted_terms(q: &str, field: jade_core::search::Field) -> Vec<String> {
    jade_core::Query::parse(q)
        .groups
        .into_iter()
        .flatten()
        .filter(|c| c.field == field && !c.neg)
        .map(|c| c.term)
        .collect()
}

/// ステータスの行が絞り込み中か（値でも名前でも。list.js 695 行）
pub(super) fn status_active(q: &str, s: Status) -> bool {
    let wants = wanted_terms(q, jade_core::search::Field::Status);
    wants.iter().any(|t| t == s.key() || t == s.search_name())
}

/// ステータスの行を押した後の検索欄: status: の条件だけを入れ替え、ほかの検索語（タグ・文字）は残す。
/// 絞り込み中の行なら外す（list.js 709 行 onStatusPaneClick）
fn status_click(q: &str, s: Status, active: bool) -> String {
    let mut rest: Vec<String> = query_tokens(q)
        .into_iter()
        .filter(|raw| !raw.to_lowercase().starts_with("status:"))
        .map(str::to_owned)
        .collect();
    if !active {
        rest.push(format!("status:{}", s.key()));
    }
    rest.join(" ")
}

/// タグの行が絞り込み中か（除外でない tag: の条件。list.js 736 行）
pub(super) fn tag_active(q: &str, path: &str) -> bool {
    let want = path.to_lowercase();
    wanted_terms(q, jade_core::search::Field::Tag).contains(&want)
}

/// タグの行を押した後の検索欄。絞り込み中でなければそのタグだけで絞り込み（searchByTag）、
/// 絞り込み中ならそのタグの条件（tag:名前・tag:"名前"・#名前）だけを外して、ほかの検索語は残す（list.js 758 行 onTagPaneClick）
fn tag_click(q: &str, path: &str, active: bool) -> String {
    if !active {
        return if path.contains(char::is_whitespace) {
            format!("tag:\"{path}\"")
        } else {
            format!("tag:{path}")
        };
    }
    let want = path.to_lowercase();
    let is_this = |raw: &str| {
        let lower = raw.to_lowercase();
        let Some(name) = lower
            .strip_prefix("tag:")
            .or_else(|| lower.strip_prefix('#'))
        else {
            return false;
        };
        name.trim_matches('"') == want
    };
    query_tokens(q)
        .into_iter()
        .filter(|raw| !is_this(raw))
        .collect::<Vec<_>>()
        .join(" ")
}

/// 検索している間に出す欄
#[derive(Debug, PartialEq, Eq)]
struct PanesShown {
    favorites: bool,
    status: bool,
    tag: bool,
}

/// 検索している間に、お気に入り・ステータス・タグの欄を出すか（Electron 版の list.js の renderFavorites・
/// sidePanesWhileSearching と同じ）。検索の結果は縦の場所が要るので、条件があればお気に入りは出さない。
/// ステータス・タグの欄は、条件が `status:`・`tag:`（`#タグ`）だけなら両方とも出し（欄から絞り込み直せるように）、
/// 語と組み合わせたときは、条件に入っている欄だけを出す（その条件を、欄の行のクリックで外せるように）
fn panes_while_searching(query: &str) -> PanesShown {
    use jade_core::search::Field;
    let parsed = jade_core::Query::parse(query);
    let conds: Vec<Field> = parsed.groups.iter().flatten().map(|c| c.field).collect();
    let pane_only = conds
        .iter()
        .all(|f| matches!(f, Field::Status | Field::Tag));
    PanesShown {
        favorites: conds.is_empty(),
        status: pane_only || conds.contains(&Field::Status),
        tag: pane_only || conds.contains(&Field::Tag),
    }
}

#[cfg(test)]
mod pane_drag_tests {
    use super::*;

    fn drag(key: PaneKey, h0: f32, partner: Option<(PaneKey, f32)>, spare: f32) -> PaneDrag {
        PaneDrag {
            key,
            y0: 100.,
            h0,
            partner,
            spare,
        }
    }

    #[test]
    fn お気に入りは下へ引くと大きくなり_取れる高さで止まる() {
        let d = drag(PaneKey::Fav, 150., None, 40.);
        assert_eq!(d.heights(120.), (170., None));
        // ツリーの余りとタグの欄の中身（spare）より大きくはならない（list.js 1037 行）
        assert_eq!(d.heights(300.), (190., None));
        // 縮めても下限（PANE_MIN 30px）で止まる
        assert_eq!(d.heights(-500.), (30., None));
    }

    #[test]
    fn ステータスとタグは上へ引くと大きくなる() {
        let d = drag(PaneKey::Status, 110., None, 100.);
        assert_eq!(d.heights(60.), (150., None));
        assert_eq!(d.heights(130.), (80., None));
    }

    #[test]
    fn タグの仕切りはステータスと高さを取り合う() {
        // 下へ 20 引くと、タグが 20 小さくなり、ステータスが 20 大きくなる（ツリーは変えない。list.js 1022〜1024 行）
        let d = drag(PaneKey::Tag, 84., Some((PaneKey::Status, 112.)), 500.);
        assert_eq!(d.heights(120.), (64., Some((PaneKey::Status, 132.))));
        // 上へは、ステータスを下限まで縮めた分まで
        assert_eq!(d.heights(-400.), (166., Some((PaneKey::Status, 30.))));
        // 下へは、タグを下限まで縮めた分まで
        assert_eq!(d.heights(400.), (30., Some((PaneKey::Status, 166.))));
    }

    #[test]
    fn 下限より小さい欄は縮めない() {
        // 押したときにすでに下限より小さい（高さが足りずに縮んでいた）欄は、それより縮めない
        let d = drag(PaneKey::Fav, 20., None, 0.);
        assert_eq!(d.heights(50.), (20., None));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(q: &str) -> (bool, bool, bool) {
        let s = panes_while_searching(q);
        (s.favorites, s.status, s.tag)
    }

    /// 2026-11-28 に Electron 版を動かして、同じ検索で出た欄（お気に入り, ステータス, タグ）
    #[test]
    fn same_panes_as_electron() {
        assert_eq!(shown(""), (true, true, true));
        assert_eq!(shown("tag:仕事"), (false, true, true));
        assert_eq!(shown("status:active"), (false, true, true));
        assert_eq!(shown("手順"), (false, false, false));
        assert_eq!(shown("手順 tag:仕事"), (false, false, true));
        assert_eq!(shown("手順 status:active"), (false, true, false));
        assert_eq!(shown("手順 -tag:家"), (false, false, true));
        assert_eq!(shown("手順 #仕事"), (false, false, true));
        assert_eq!(shown("tag:仕事 status:active"), (false, true, true));
    }

    #[test]
    fn ステータスを押してもほかの検索語は残る() {
        let s = Status::Active;
        assert!(!status_active("手順 tag:仕事", s));
        assert_eq!(
            status_click("手順 tag:仕事", s, false),
            "手順 tag:仕事 status:active"
        );
        // ほかの状態から入れ替える
        assert_eq!(
            status_click("tag:仕事 status:done", s, false),
            "tag:仕事 status:active"
        );
        // 絞り込み中の行（値でも名前でも）を押すと外す
        assert!(status_active("手順 status:active", s));
        assert!(status_active("status:進行中", s));
        assert_eq!(status_click("手順 status:active", s, true), "手順");
    }

    #[test]
    fn タグを押すとそのタグで絞り込み_もう一度押すとそのタグだけ外す() {
        // 絞り込み中でなければ、そのタグだけにする（Electron 版の searchByTag）
        assert!(!tag_active("手順", "仕事"));
        assert_eq!(tag_click("手順", "仕事", false), "tag:仕事");
        assert_eq!(tag_click("", "a b", false), "tag:\"a b\"");
        // ほかの語と組み合わせていても、絞り込み中なら印が付き、押すとそのタグの条件だけを外す
        assert!(tag_active("手順 #仕事 status:active", "仕事"));
        assert_eq!(
            tag_click("手順 #仕事 status:active", "仕事", true),
            "手順 status:active"
        );
        assert_eq!(tag_click("tag:\"a b\" x", "a b", true), "x");
        // 除外の条件は絞り込み中ではない
        assert!(!tag_active("-tag:仕事", "仕事"));
    }

    /// 引用符・除外・閉じていない引用符・OR の入った検索欄。期待する値は、Electron 版の list.js
    /// （parseQuery・onStatusPaneClick・onTagPaneClick）を同じ入力で追ったもの
    #[test]
    fn 引用符_除外_or_を含む検索欄() {
        // status:"進行中"（名前を引用符で）も絞り込み中で、押すとその条件だけが外れる。ほかの状態に入れ替えもできる
        assert!(status_active("手順 status:\"進行中\"", Status::Active));
        assert_eq!(
            status_click("手順 status:\"進行中\"", Status::Active, true),
            "手順"
        );
        assert_eq!(
            status_click("手順 status:\"進行中\"", Status::Done, false),
            "手順 status:done"
        );
        // -status:done（除外）は status: で始まらないので残る。除外は絞り込み中ではない
        assert!(!status_active("-status:active", Status::Active));
        assert_eq!(
            status_click("手順 -status:done", Status::Active, false),
            "手順 -status:done status:active"
        );
        // 閉じていない引用符は、欄の終わりまでが 1 つの語
        assert!(tag_active("x tag:\"a b", "a b"));
        assert_eq!(tag_click("x tag:\"a b", "a b", true), "x");
        // OR を挟んでも、どちらかの組にあれば絞り込み中。外すのはその語だけで、OR は残す（Electron 版と同じ）
        assert!(tag_active("tag:a OR tag:b", "b"));
        assert_eq!(tag_click("tag:a OR tag:b", "b", true), "tag:a OR");
        assert!(status_active("手順 OR status:done", Status::Done));
        assert_eq!(
            status_click("手順 OR status:done", Status::Active, false),
            "手順 OR status:active"
        );
    }
}

/// タグ欄の行の吹き出し（Electron 版の tags.js 204・205 行と同じ）
fn tag_row_tip(path: &str, has_kids: bool, active: bool, count: usize) -> String {
    let what = if has_kids {
        tf!("#{path} と、その下のタグ", path = path)
    } else {
        format!("#{path}")
    };
    if active {
        tf!("絞り込みを外す（{count} メモ）", count = count)
    } else {
        tf!(
            "{what}で一覧を絞り込む（{count} メモ）",
            what = what,
            count = count
        )
    }
}

#[cfg(test)]
mod tip_tests {
    use super::tag_row_tip;

    #[test]
    fn tag_row_tips_are_the_same_as_electron() {
        assert_eq!(
            tag_row_tip("仕事", true, false, 3),
            "#仕事 と、その下のタグで一覧を絞り込む（3 メモ）"
        );
        assert_eq!(
            tag_row_tip("仕事/会議", false, false, 1),
            "#仕事/会議で一覧を絞り込む（1 メモ）"
        );
        assert_eq!(
            tag_row_tip("仕事", true, true, 3),
            "絞り込みを外す（3 メモ）"
        );
    }
}
