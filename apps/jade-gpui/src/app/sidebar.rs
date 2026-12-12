//! サイドバー（検索欄・一覧のツリー・検索結果・下のフルパス）の描画

use super::*;
use crate::i18n::{n_, tf, tr};

// 検索結果の 1 件に出す、一致した行の数の上限（Electron 版の MAX_HITS）
const MAX_HIT_LINES: usize = 3;

/// サイドバーの幅（style.css 56 行の --side-w の既定）
pub(super) const SIDE_W: f32 = 280.;
/// 仕切りのドラッグで変えられるサイドバーの幅の下限と、本文の側に残す幅（list.js 937・938 行の SIDE_MIN・MAIN_MIN）
const SIDE_MIN: f32 = 200.;
const MAIN_MIN: f32 = 360.;

/// サイドバーの幅を、下限と、窓を狭めたときに本文の側が潰れない上限に収める（list.js の clampSideWidth）。
/// 窓が狭すぎるときは下限を優先する（Electron 版と同じ）
fn clamp_side_width(w: f32, window_w: f32) -> f32 {
    w.min(window_w - MAIN_MIN).max(SIDE_MIN).round()
}

/// サイドバーを先に畳む境（ペインの並びの幅）。ペインごとに 144px（前の帯の余白 24px とタブ 1 枚分 120px）、一番右のペインが窓の
///   持ち場に接するなら（`right_zone`。情報パネルを閉じているとき）、それに窓の持ち場と掴み代（170＋56px）。2 つのペインで窓の持ち場に
///   接すれば 514px（窓 760px・サイドバー 280px の 480px では足りず、窓 1000px の 720px では足りる）。
///   今の帯の並び（帯の余白は 0、＋・鍵・分割、掴み代は 16px まで縮む、ペインの幅の比）から出した寸法ではない。この 514px の境で
///   決めた振る舞い（760px の分割で畳み、1000px の分割では畳まない。親の決め 2026-12-02）を変えないため、値をそのまま持つ。
///   今の並びから出すと境が変わり、ペインの比も見る形にすると 1000px の分割でも畳む（R204。どちらを取るかはユーザーに聞く）
pub(super) fn split_need(panes: usize, right_zone: bool) -> f32 {
    let each = 24. + 120.;
    let zone = if right_zone {
        super::titlebar::zone_w() + super::titlebar::GRIP
    } else {
        0.
    };
    each * panes as f32 + zone
}

/// 畳んだ後、戻すときの余分の幅（境目で窓の幅を行き来しても、畳む・戻すをくり返さない）
const SPLIT_MAIN_HYST: f32 = 40.;

/// 窓が狭くて分割しているので、サイドバーを描く上で先に畳むか（2026-12-02 の親の決め「狭くて分割しているときはサイドバーを先に畳む」）。
///   `main_w` はサイドバーの外の、ペインの並びの幅（情報パネルを開いていれば、その分を引いた幅）。`was` は前のコマで畳んでいたか。
///   畳むのは main_w が split_need より狭いとき、戻すのはそれより SPLIT_MAIN_HYST 広くなったとき。分割していなければ畳まない
pub(super) fn sidebar_yields(was: bool, main_w: f32, panes: usize, right_zone: bool) -> bool {
    if panes < 2 {
        return false;
    }
    let need = split_need(panes, right_zone);
    if was {
        main_w < need + SPLIT_MAIN_HYST
    } else {
        main_w < need
    }
}

/// ドラッグ中のサイドバーの仕切り（ドラッグの間に出すものは無い）
pub(super) struct DraggedSideSplitter;

impl Render for DraggedSideSplitter {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        gpui::Empty
    }
}

/// エクスプローラーのファイルを重ねている間の、取り込み先の行の印（style.css 956 行 li.drop-into: 2px の破線）
pub(super) fn drop_mark(s: gpui::StyleRefinement) -> gpui::StyleRefinement {
    s.border_2().border_dashed().border_color(theme::accent())
}

/// ツリーの行の高さ（li の min-height 30px と、文字の高さ＋上下の余白 3px。style.css 120〜123 行）
pub(super) fn tree_row_h() -> Pixels {
    px(crate::shape::TREE_ROW_H).max(crate::style::fs_ui() * 1.6 + px(6.))
}

/// サイドバーの線画だけのボタン（#sidebar .iconbtn。`pad` は左右・上下の余白）
fn side_icon_button(id: &'static str, name: Icon, pad: (f32, f32)) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .flex_none()
        // 頭の行（つかんで動かす所）の上に置くので、後ろの行を隠す
        .occlude()
        .px(px(pad.0))
        .py(px(pad.1))
        .rounded(crate::shape::radius())
        .cursor_pointer()
        .text_color(theme::side_muted())
        // 乗せたときの色は 0.09 秒かけて移す（設定「動き」。motion.css の --mo-colors）
        .map(|d| {
            crate::motion::hover_fade(d, id, crate::motion::Fade::Bg(theme::side_hover()), |s| {
                s.text_color(theme::side_text())
            })
        })
        .child(icon(name, 16.))
}

/// 新規作成の場所のフォルダの印（li.folder.focus）。窓枠は矢印の左の 4px の四角（shapes.css 103〜106 行）、
/// ブロックは行の左の 3px の線（498 行）、ほかは行を囲む細い線（style.css 132 行）
fn folder_focus_mark(depth: usize) -> gpui::Div {
    let color = theme::side_muted();
    if crate::shape::is_frame() {
        return div()
            .absolute()
            .left(px(4. + crate::shape::TREE_INDENT * depth as f32))
            .top(gpui::relative(0.5))
            .mt(px(-2.))
            .size(px(4.))
            .bg(color);
    }
    let mark = div().absolute().top_0().bottom_0().left_0();
    if crate::shape::is_block() {
        mark.w(px(3.)).bg(color)
    } else {
        mark.right_0()
            .border_1()
            .border_color(theme::tint(color, 55.))
            .rounded(crate::shape::radius())
    }
}

impl JadeApp {
    /// 今のサイドバーの幅。仕切りで変えていなければ既定の幅、変えていれば窓の幅に収めた幅（list.js の setSideWidth。
    /// 窓を狭めたときも、覚えた幅はそのままで、出す幅だけを縮める）
    /// サイドバーを描くか: 開いていて、共有モードでなく、狭い窓の分割で畳んでいない（畳んでいる間にトグルで開いたなら描く）
    pub(super) fn sidebar_drawn(&self) -> bool {
        self.show_sidebar
            && !crate::share::is_sharing()
            && (!self.side_yielded() || self.side_force)
    }

    /// 狭い窓の分割で、サイドバーを描く上で先に畳んでいるか（分割していなければ畳まない。決めは分割していない間も持ち越す）
    pub(super) fn side_yielded(&self) -> bool {
        self.other.is_some() && self.side_yield
    }

    /// サイドバーを開いて見せる（畳んでいる間でも見せる）
    pub(super) fn reveal_sidebar(&mut self) {
        self.show_sidebar = true;
        self.side_force = self.side_yielded();
    }

    pub(super) fn side_width(&self, window: &Window) -> f32 {
        self.side_w.map_or(SIDE_W, |w| {
            clamp_side_width(w, f32::from(window.viewport_size().width))
        })
    }

    /// サイドバーと本文の境の仕切り（style.css 83・84 行の #splitter）。本文の場所の左端に重ねて置く（render_panes_area）。
    /// ドラッグで幅を変えて覚え、ダブルクリックで既定の幅に戻す（list.js 947〜974 行）。
    /// 見た目は境の線のまま、つかめる幅だけ左右に 3px ずつ広げ、乗せた間とドラッグ中は強調色を薄く敷く。
    /// 帳面は、朱の二重罫（ledger.rs の sidebar_edge）そのものが仕切りで、乗せると朱を薄く敷く（themes.css 505・506 行）
    pub(super) fn render_side_splitter(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.sidebar_drawn() {
            return None;
        }
        let ledger = crate::ledger::on();
        let resizing = self.side_drag.is_some();
        // 乗せた間とドラッグ中の色（帳面は罫の上に重ねるので、罫も引き直す）
        fn lit<S: Styled>(s: S, ledger: bool) -> S {
            if ledger {
                s.bg(theme::mix(theme::shu(), theme::bg(), 22.))
                    .border_l_1()
                    .border_r_1()
                    .border_color(theme::shu())
            } else {
                s.bg(theme::tint(theme::accent(), 60.))
            }
        }
        let bar = div()
            .id("side-splitter")
            .absolute()
            .top_0()
            .bottom_0()
            .map(|d| {
                if ledger {
                    d.left(px(-crate::ledger::SIDE_RULE_W))
                        .w(px(crate::ledger::SIDE_RULE_W))
                } else {
                    d.left(px(-3.)).w(px(6.))
                }
            })
            .cursor(gpui::CursorStyle::ResizeColumn)
            // 吹き出しは Electron 版の index.html 83 行の #splitter の title と同じ
            .tooltip(crate::tooltip::tip(tr(
                "ドラッグで幅を変更（ダブルクリックで既定に戻す）",
            )))
            .when(resizing, |d| lit(d, ledger))
            .hover(move |s| lit(s, ledger))
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(|this, e: &gpui::MouseDownEvent, window, _| {
                    this.side_drag = Some((f32::from(e.position.x), this.side_width(window)));
                }),
            )
            .on_drag(DraggedSideSplitter, |_, _, _, cx| {
                cx.new(|_| DraggedSideSplitter)
            })
            .on_drag_move(cx.listener(
                |this, e: &gpui::DragMoveEvent<DraggedSideSplitter>, window, cx| {
                    let Some((x0, w0)) = this.side_drag else {
                        return;
                    };
                    let w = w0 + f32::from(e.event.position.x) - x0;
                    this.side_w =
                        Some(clamp_side_width(w, f32::from(window.viewport_size().width)));
                    cx.notify();
                },
            ))
            // 離したら幅を覚える（list.js の lostpointercapture）。仕切りの外で離すこともあるので、外の離しも受ける
            .on_mouse_up(
                gpui::MouseButton::Left,
                cx.listener(|this, _, _, cx| this.end_side_drag(cx)),
            )
            .on_mouse_up_out(
                gpui::MouseButton::Left,
                cx.listener(|this, _, _, cx| this.end_side_drag(cx)),
            )
            .on_click(cx.listener(|this, e: &gpui::ClickEvent, _, cx| {
                if e.click_count() == 2 {
                    this.side_w = None;
                    this.save_ui(cx);
                    cx.notify();
                }
            }));
        Some(bar.into_any_element())
    }

    fn end_side_drag(&mut self, cx: &mut Context<Self>) {
        if self.side_drag.take().is_some() {
            self.save_ui(cx);
            cx.notify();
        }
    }

    /// 検索の欄の右の 3 つの絵のボタン（並び順・新規メモ・新規フォルダ。Electron 版と同じ #searchrow）
    fn side_buttons(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        vec![
            // 並び順の切り替え（名前順 ⇔ 更新日時の新しい順。#btn-sort は余白が 4px 6px）
            side_icon_button(
                "sort-key",
                match self.sort_key {
                    tree::SortKey::Name => Icon::SortName,
                    tree::SortKey::Updated => Icon::Clock,
                },
                (6., 4.),
            )
            .tooltip(crate::tooltip::tip(tf!(
                "並び順: {key}（クリックで切り替え）",
                key = self.sort_key.label()
            )))
            .on_click(cx.listener(|this, _, _, cx| this.toggle_sort(cx)))
            .into_any_element(),
            // 新規メモ・新規フォルダ（index.html の #btn-new-memo・#btn-new-folder。list.js の startNewMemo・startNewFolder）:
            // 一覧の中に名前の欄を出す（app/folder_ops.rs）。フォルダを開くのは、一覧の何も無い所の右クリックとコマンドパレット
            side_icon_button("new-memo", Icon::FilePlus, (7., 5.))
                .tooltip(crate::tooltip::tip(tr(
                    "新規メモ（選択中のフォルダに、名前を決めて作る）",
                )))
                .on_click(
                    cx.listener(|this, _, window, cx| this.start_new_named(false, window, cx)),
                )
                .into_any_element(),
            side_icon_button("new-folder", Icon::FolderPlus, (7., 5.))
                .tooltip(crate::tooltip::tip(tr(
                    "新規フォルダ（選択中のフォルダの中に作る）",
                )))
                .on_click(cx.listener(|this, _, window, cx| this.start_new_named(true, window, cx)))
                .into_any_element(),
        ]
    }

    pub(super) fn render_sidebar(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let side_w = self.side_width(window);
        let tree_mode = !self.tree_rows.is_empty();
        let rows = if tree_mode {
            self.tree_rows.len()
        } else {
            self.search_rows.len()
        };
        let list_el: AnyElement = if self.vault.is_none() {
            div().flex_1().into_any_element()
        } else if let Some(text) = empty_list_text(true, rows) {
            // 0 件: 行の高さ 30px・余白 3px 12px の 1 行に、補助の色で真ん中に（style.css 117〜119・160 行の li.none）
            div()
                .flex_1()
                .child(
                    div()
                        .min_h(px(30.))
                        .py(px(3.))
                        .px(px(12.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_color(theme::side_muted())
                        .child(crate::ellipsis::ellipsis(text)),
                )
                .into_any_element()
        } else if tree_mode {
            // 乗せている間だけ細いスクロールバー（scrollbar.rs）
            crate::scrollbar::scroll_handle(
                "memo-list-sb",
                uniform_list(
                    "memo-list",
                    rows,
                    cx.processor(|this, range: Range<usize>, _window, cx| {
                        this.tree_row_elements(range, cx)
                    }),
                )
                .track_scroll(self.list_scroll.clone())
                .flex_1(),
                self.list_scroll.0.borrow().base_handle.clone(),
                crate::scrollbar::Base::Side,
            )
            .into_any_element()
        } else {
            // 検索中は、一致した行を出すぶん高さが項目ごとに違うので、可変の高さの list を使う
            crate::scrollbar::scroll_list(
                "result-list-sb",
                list(
                    self.result_list.clone(),
                    cx.processor(|this, pos: usize, _window, cx| this.search_row(pos, cx)),
                )
                .flex_1(),
                self.result_list.clone(),
                crate::scrollbar::Base::Side,
            )
            .into_any_element()
        };

        // フルパス表示がオンのときだけ、一覧の外に出たら表示を開いているメモに戻す（Electron 版の #list の mouseleave）
        let side_path = crate::prefs::side_path();
        let list_el: AnyElement = if side_path {
            div()
                .id("side-list")
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                    if !*hovered {
                        this.set_side_hover(None, cx);
                    }
                }))
                .child(list_el)
                .into_any_element()
        } else {
            list_el
        };
        // 一覧の何も無い所の右クリック（app/folder_ops.rs。行の右クリックは、行の側が先にメニューを決める）
        let list_el = div()
            .id("side-blank")
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, ev: &gpui::MouseDownEvent, _, cx| {
                    this.open_blank_menu(ev.position, cx)
                }),
            )
            // 何も無い所を押したら、フォルダの選択を外す（Electron 版 list.js 1150 行）。
            //   行を押したときは、この後で行の側がそのフォルダ・メモのフォルダを選び直す
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    let file_row = std::mem::take(&mut this.pressed_file_row);
                    // ファイル以外を押したら、ファイルの選択を外す（Electron 版の list.js 1127 行の clickElsewhere）
                    if !file_row && this.picked_file.take().is_some() {
                        cx.notify();
                    }
                    if crate::focus_folder::clears_on_press(file_row) {
                        this.focus_folder.clear();
                        cx.notify();
                    }
                }),
            )
            .child(list_el)
            .into_any_element();
        let list_el = self.list_box(list_el, cx);
        // 一覧はタグの欄と残りを 2:1 で分け合い、ツリーの 3 行分より低くはしない（style.css 90・116 行の #list）
        self.pane_sizes.clear();
        let list_el = div()
            .relative()
            .flex_basis(px(list_basis(
                crate::shape::is_block(),
                crate::shape::is_frame(),
            )))
            .min_h(tree_min_h())
            .flex()
            .flex_col()
            .map(|mut d| {
                d.style().flex_grow = Some(2.);
                d
            })
            .child(list_el)
            .child(super::side_panes::measure(
                self.pane_sizes.clone(),
                |s| &s.list,
                px(0.),
            ));
        let (panes_above, panes_below) = self.render_panes(cx);

        div()
            .w(px(side_w))
            .h_full()
            .flex()
            .flex_col()
            // 窓枠は下に 8px の余白（shapes.css 65 行の #sidebar。タグ欄の箱の下の線が窓の下端に重ならない）
            .when(crate::shape::is_frame(), |d| d.pb(px(8.)))
            // ファイル・フォルダをドロップすると取り込む（フォルダの行の上ならそのフォルダへ）
            .on_drop(cx.listener(|this, paths: &gpui::ExternalPaths, _, cx| {
                this.start_import(paths.paths().to_vec(), None, cx)
            }))
            .bg(theme::side_bg())
            .text_color(theme::side_text())
            // 外枠の線は帳面だけ（窓枠・ブロックは引かない。shapes.css 65・425 行）。帳面は朱の二重罫（ledger.rs）
            .map(|d| crate::ledger::sidebar_edge(d, side_w))
            // サイドバーの頭の行（一番上の段の一部。タブの段と同じ高さ）: 左はトグルの持ち場（トグルは上に重ねる。app/titlebar.rs）、
            //   右の端に設定の歯車。何も無い所はつかんで動かす（2026-12-02 のユーザーの決め「設定アイコンは上部右に」。Electron 版は
            //   左端の列の下。左端の列を無くしたので、わざと違える。docs/PARITY.md）。id は前の左端の列の歯車と同じ（E2E が押す）。
            //   サイドバーを閉じている間・共有中は歯車がどこにも無いので、Ctrl+, とコマンドパレットの「設定」で開く
            .child(
                div()
                    .flex_none()
                    // 検索の欄の上の端（＝窓枠の本文の枠の上の線の高さ。titlebar.rs の SIDE_HEAD_H）
                    .h(px(super::titlebar::SIDE_HEAD_H))
                    // 右の余白は検索の行と同じ（歯車の右の端を、検索の行の右の端の新規フォルダとそろえる）
                    .px(px(if crate::shape::is_frame() { 8. } else { 12. }))
                    .flex()
                    .items_center()
                    .justify_end()
                    .occlude()
                    .window_control_area(gpui::WindowControlArea::Drag)
                    .child(
                        super::titlebar::top_icon(
                            "rail-settings",
                            Icon::Settings,
                            theme::side_muted(),
                        )
                        .tooltip(crate::tooltip::tip(tr("設定 (Ctrl+,)")))
                        .on_click(cx.listener(|_, _, window, cx| {
                            window.dispatch_action(Box::new(super::OpenSettings), cx)
                        })),
                    ),
            )
            // 検索欄と、右の線画のボタン（#searchrow。style.css 76 行の gap 6px。窓枠は左右と下の余白が狭い。shapes.css 67 行）。
            //   上の余白は、上の頭の行があるので取らない
            .child(
                div()
                    .map(|d| {
                        if crate::shape::is_frame() {
                            d.px(px(8.)).pb(px(2.))
                        } else {
                            d.px(px(12.)).pb(px(8.))
                        }
                    })
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    // 吹き出しは Electron 版の index.html 46 行の title と同じ（検索の書き方）
                    .child(
                        div()
                            .id("search-field")
                            .flex_1()
                            .min_w_0()
                            .tooltip(crate::tooltip::tip(tr(SEARCH_TIP)))
                            .relative()
                            .child(self.search.clone())
                            // 条件にできない語があれば、枠を --danger にする（style.css 78 行の #search.invalid）。
                            // 欄の枠の上に、同じ形の赤い枠を重ねる
                            .when(!self.query_errors.is_empty(), |d| {
                                d.child(
                                    div()
                                        .absolute()
                                        .inset_0()
                                        .border_1()
                                        .border_color(theme::error())
                                        .rounded(crate::shape::radius()),
                                )
                            }),
                    )
                    .children(self.side_buttons(cx)),
            )
            // 検索の条件にできなかった語（#search-error）。1 行に並べ、詳しい理由は乗せたときの吹き出しに出す（list.js 610 行）
            .when_some(search_error_text(&self.query_errors), |d, (line, tip)| {
                d.child(
                    div()
                        .id("search-error")
                        .mt(px(-4.))
                        .mx(px(12.))
                        .mb(px(8.))
                        .truncate()
                        .text_size(crate::style::fs_xs())
                        .text_color(theme::error())
                        .tooltip(crate::tooltip::tip(tip))
                        .child(crate::ellipsis::ellipsis(line)),
                )
            })
            // お気に入りの欄はツリーの上、ステータス・タグの欄はツリーの下（index.html 56〜80 行）
            .children(panes_above)
            .child(list_el)
            .children(panes_below)
            // サイドバーの一番下のフルパス。長いパスは切らずに折り返す（Electron 版の #sidepath と同じ。末尾のフォルダ・ファイル名が見えるように）。
            //   空でも 1 行分の高さを取る
            .when(side_path, |d| {
                d.child(
                    div()
                        .min_h(px(20.))
                        .flex_shrink_0()
                        // 形ごとの余白と上の線（shape::side_path_box）
                        .map(crate::shape::side_path_box)
                        .text_xs()
                        .text_color(theme::side_muted())
                        .child(self.side_path_text()),
                )
            })
            // E2E が枠を読む（Electron 版の #sidebar）
            .id("sidebar")
    }

    /// 一覧（ツリー・検索結果）を囲む箱（style.css 91 行の #list、shapes.css 68〜82・483〜487 行）。
    /// - 窓枠: 1px の線の箱。上の線の左に「一覧」、下の線の右に「開いているメモの位置 / 一覧のメモの数」を乗せる
    /// - ブロック: 上に「一覧」の斜めの札。行は左右いっぱい
    /// - 帳面: 上に薄い線
    fn list_box(&self, list_el: AnyElement, cx: &mut Context<Self>) -> AnyElement {
        use crate::shape;
        // 線の上に乗せる小さな文字（#list-label・#list-pos。地を塗って線を切る）
        let on_line = |text: SharedString| {
            div()
                .absolute()
                .px(px(5.))
                .text_size(crate::style::fs_xs())
                .line_height(px(16.))
                .text_color(theme::side_muted())
                .bg(theme::side_bg())
                .child(text)
        };
        // ツリーの先頭のルートの行の上の余白（li.folder.rootdir の margin-top 4px）。行の高さをそろえる uniform_list の中では
        // 行ごとに変えられないので、箱の上の余白に足す（2 つ目以降のルートの上の区切りの線と余白は無い）
        let root_gap = if self.tree_rows.is_empty() { 0. } else { 4. };
        // id は E2E が一覧の箱（Electron 版の #list）を探すため（tools/e2e）
        let base = div()
            .id("list-box")
            .relative()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            // 左右の余白を押したら、同じ高さの行を押したことにする（Electron 版 list.js 1105〜1116 行の rowTarget）。
            //   余白は行の外なので、そのままでは何も無い所を押したことになり、メモが開かない
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev: &gpui::MouseDownEvent, _, cx| {
                    // 何も無い所を押したときと同じく、フォルダの選択を外す（行の側が選び直す。上の side-blank）
                    let Some(pos) = this.tree_row_in_gutter(ev.position) else {
                        return;
                    };
                    let file_row = matches!(this.tree_rows.get(pos), Some(TreeRow::File { .. }));
                    if crate::focus_folder::clears_on_press(file_row) {
                        this.focus_folder.clear();
                        cx.notify();
                    }
                }),
            )
            .on_click(cx.listener(|this, ev: &gpui::ClickEvent, window, cx| {
                if let Some(pos) = ev
                    .mouse_position()
                    .and_then(|at| this.tree_row_in_gutter(at))
                {
                    this.press_tree_row(pos, ev.click_count(), window, cx)
                }
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, ev: &gpui::MouseDownEvent, _, cx| {
                    if let Some(pos) = this.tree_row_in_gutter(ev.position) {
                        this.menu_tree_row(pos, ev.position, cx)
                    }
                }),
            );

        if shape::is_frame() {
            return base
                .mx(px(shape::FRAME_BOX_MARGIN_X))
                .mt(px(shape::FRAME_BOX_MARGIN_Y))
                // 余白は線の 1px を足した値（線を別の要素で描くため）
                .pt(px(9. + root_gap))
                .px(px(7.))
                .pb(px(5.))
                // 線は中身より先に描く（後に描く「一覧」と位置の札の地が、線を切る）
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .border_1()
                        .border_color(shape::side_fr_line())
                        .rounded(px(shape::FRAME_BOX_RADIUS)),
                )
                .child(list_el)
                // id は E2E が一覧の名前の札（Electron 版の #list-label）を探すため（tools/e2e）
                .child(
                    on_line(tr("一覧").into())
                        .top(px(-8.))
                        .left(px(8.))
                        .id("list-label"),
                )
                .when_some(self.list_pos(), |d, pos| {
                    // id は E2E が位置の札を測るため（tools/e2e。Electron 版の #list-pos）
                    d.child(
                        on_line(pos.into())
                            .id("list-pos")
                            .bottom(px(-8.))
                            .right(px(8.)),
                    )
                })
                .into_any_element();
        }
        if shape::is_block() {
            let fill = shape::side_tag();
            return div()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .mt(px(shape::BLOCK_HEAD_MARGIN_TOP))
                        .mb(px(shape::BLOCK_HEAD_MARGIN_BOTTOM))
                        .h(px(shape::BLOCK_HEAD_H))
                        .flex()
                        .child(
                            // 書体は欄の見出しの札と同じ BIZ UDGothic（shapes.css 485 行の #list-label の font）
                            shape::tag_font(div())
                                // id は E2E が札の色を測るため（tools/e2e。Electron 版の #list-label）
                                .id("list-label")
                                .flex()
                                .items_center()
                                .pl(px(12.))
                                .pr(px(8.))
                                .bg(fill)
                                .text_size(crate::style::fs_xs())
                                .font_weight(FontWeight::BOLD)
                                .text_color(theme::text_strong())
                                .child(tr("一覧")),
                        )
                        .child(shape::cut_end(fill)),
                )
                .child(base.pt(px(root_gap)).pb(px(4.)).child(list_el))
                .into_any_element();
        }
        let list = base.pt(px(4. + root_gap)).px(px(6.)).pb(px(4.));
        if shape::current().head == shape::Head::Band {
            // 帳面: ツリーの左に、縦書きの「一覧」の帯（#list-label）。上の区切りは破線（themes.css 351・490〜494 行）
            return div()
                .flex_1()
                .min_h_0()
                .flex()
                .border_t_1()
                .border_dashed()
                // 外枠より一段薄い --side-line-soft（style.css 90 行の #list の border-top）
                .border_color(theme::side_line_soft())
                .child(shape::band(shape::band_name(tr("一覧")), None).id("list-label"))
                .child(list.child(list_el))
                .into_any_element();
        }
        list.border_t_1()
            .border_color(theme::side_line_soft())
            .child(list_el)
            .into_any_element()
    }

    /// 一覧の中の位置（list.js の renderListPos）: 開いているメモが一覧に出ているメモの何番目か / その数。
    /// 一覧に出ていなければ「N 件」、メモが 1 つも出ていなければ None
    /// （E2E の状態の出口 app/e2e/areas/shape/bars.rs も、札の文字を読むのに使う）
    pub(super) fn list_pos(&self) -> Option<String> {
        let current = self.doc_memo();
        let ids: Vec<usize> = if self.tree_rows.is_empty() {
            self.results.to_vec()
        } else {
            self.tree_rows
                .iter()
                .filter_map(|r| match r {
                    TreeRow::Memo { idx, .. } => Some(*idx),
                    _ => None,
                })
                .collect()
        };
        if ids.is_empty() {
            return None;
        }
        Some(match ids.iter().position(|&i| Some(i) == current) {
            Some(i) => format!("{} / {}", i + 1, ids.len()),
            None => tf!("{n} 件", n = ids.len()),
        })
    }

    /// サイドバー下に出すパス。カーソルを当てた行のもの、なければ開いているメモのもの（保存前のメモは空）
    pub(super) fn side_path_text(&self) -> String {
        let file = match &self.side_hover {
            Some(file) => Some(file.as_str()),
            None => self
                .doc
                .as_ref()
                .and_then(|d| self.memo_of(d))
                .map(|m| m.file.as_str()),
        };
        file.and_then(|f| self.real_path(f))
            .map(|p| p.display().to_string())
            .unwrap_or_default()
    }

    /// 一覧の行にカーソルが当たった（Some）・一覧を出た（None）。変わったときだけ描き直す
    pub(super) fn set_side_hover(&mut self, file: Option<String>, cx: &mut Context<Self>) {
        if self.side_hover != file {
            self.side_hover = file;
            cx.notify();
        }
    }

    /// 行にカーソルが当たったら、その行の仮想パスを side_hover に入れる listener
    pub(super) fn side_hover_on(
        cx: &mut Context<Self>,
        file: String,
    ) -> impl Fn(&bool, &mut Window, &mut App) + 'static {
        cx.listener(move |this, hovered: &bool, _, cx| {
            if *hovered {
                this.set_side_hover(Some(file.clone()), cx);
            }
        })
    }

    /// ツリーの行（フォルダはクリックで開閉、メモはクリックで開く）
    /// ツリーの pos 行目を左で押したとき（行そのものと、一覧の左右の余白から。Electron 版 list.js 1119〜1150 行の onListClick）
    /// メモ以外のファイルの行を押したとき（ツリーと検索の結果の両方。行そのものと、一覧の左右の余白から）。
    /// 画像はタブに開く。画像以外は、1 回目は選ぶだけ（押し間違いで Excel などが立ち上がらないように。
    /// fileviewer/index.js 72〜79 行）。ダブルクリックで既定のアプリで開く
    fn press_file(
        &mut self,
        idx: usize,
        click_count: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let image = self
            .files
            .get(idx)
            .is_some_and(|f| crate::image_store::is_image_path(std::path::Path::new(&f.name)));
        if image {
            // 1 回目は仮開き、ダブルクリックで普通のタブ（メモと同じ。fileviewer/index.js 75 行）
            self.open_file(idx, click_count < 2, window, cx);
            return;
        }
        self.picked_file = self.files.get(idx).map(|f| f.file.clone());
        if click_count >= 2 {
            self.open_external(idx, cx);
        }
        cx.notify();
    }

    fn press_tree_row(
        &mut self,
        pos: usize,
        click_count: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match self.tree_rows.get(pos).cloned() {
            Some(TreeRow::Dir { path, .. }) => {
                // フォルダを選んで（新規作成の場所になる）、開閉する（Electron 版 list.js 1132 行）
                self.focus_folder.select(&path);
                self.toggle_dir(path, cx)
            }
            // ダブルクリックで普通のタブにする（1 回目は仮開き。help.md 625 行）
            Some(TreeRow::Memo { idx, .. }) => {
                // タブで開いているメモなら、そのタブのカーソル・選択のまま出す（初めてなら先頭。nav.js 136〜143 行。editing の係）
                self.open_memo_as(idx, Jump::Keep, click_count < 2, cx);
                // 開いたメモの本文へフォーカスを移す。Electron 版は一覧の行（li）がフォーカスを取らないので、押した後も本文で
                // 打てる（目で見るレビューの D16。GPUI は押した所の上のアプリ全体にフォーカスを移し、打った字がどこにも入らなかった）
                self.focus_doc = true;
            }
            // 画像はクリックでタブに開く。それ以外はダブルクリックで既定のアプリで開く
            Some(TreeRow::File { idx, .. }) => self.press_file(idx, click_count, window, cx),
            // 名前を打つ欄は、欄の側が受ける（list.js 1121 行の .inputrow）
            Some(TreeRow::Input { .. }) | None => {}
        }
    }

    /// ツリーの pos 行目を右クリックしたとき（行そのものと、一覧の左右の余白から。Electron 版 list.js 837 行）
    fn menu_tree_row(&mut self, pos: usize, at: Point<Pixels>, cx: &mut Context<Self>) {
        match self.tree_rows.get(pos).cloned() {
            Some(TreeRow::Dir { path, depth, .. }) => {
                // 右クリックしたフォルダを選ぶ（Electron 版 list.js 854 行）
                self.focus_folder.select(&path);
                self.folder_menu = Some((at, path, depth == 0));
            }
            Some(TreeRow::Memo { idx, .. }) => {
                self.memo_menu = self.memo_ref(idx).map(|r| (at, r));
            }
            Some(TreeRow::File { idx, .. }) => {
                self.file_menu = self.files.get(idx).map(|f| (at, f.file.clone()));
            }
            Some(TreeRow::Input { .. }) | None => return,
        }
        cx.notify();
    }

    /// 一覧の左右の余白（行の角丸を見せるために、行を左右から離している所）の、押した高さの行（Electron 版 list.js 1105〜1116 行の rowTarget）
    fn tree_row_in_gutter(&self, at: Point<Pixels>) -> Option<usize> {
        if self.tree_rows.is_empty() {
            return None;
        }
        let handle = self.list_scroll.0.borrow().base_handle.clone();
        gutter_row(
            at,
            handle.bounds(),
            handle.offset().y,
            tree_row_h(),
            self.tree_rows.len(),
        )
    }

    pub(super) fn tree_row_elements(
        &self,
        range: Range<usize>,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        self.rows_elements(self.tree_rows.clone(), range, cx)
    }

    /// `rows` の `range` の行を描く（ツリーの行と、検索の結果の後ろに並べるファイルの行）
    fn rows_elements(
        &self,
        rows: Rc<Vec<TreeRow>>,
        range: Range<usize>,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let Some(vault) = self.vault.clone() else {
            return Vec::new();
        };
        let current = self.doc_memo();
        let side_path = crate::prefs::side_path();
        let current_folder = self.focus_folder.get();
        self.tree_drawn.set((range.start, range.end));
        // お気に入りの行にファイルを重ねている間は、その取り込み先のフォルダの行に印を付ける（importer.js 164 行）
        let fav_drop = self
            .fav_drop
            .as_ref()
            .filter(|_| cx.has_active_drag())
            .map(|(_, f)| f.clone());
        range
            .filter_map(|pos| {
                let row = rows.get(pos)?;
                let base = div()
                    .relative()
                    .w_full()
                    .h(tree_row_h())
                    .pr(px(12.))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .rounded(crate::shape::radius())
                    .cursor_pointer()
                    // E2E テストのときだけ、行の枠を覚える（tools/e2e がクリックする）
                    .children(super::e2e::target(|| match row {
                        TreeRow::Dir { path, .. } => format!("row:dir:{path}"),
                        TreeRow::Memo { idx, .. } => {
                            format!("row:memo:{}", vault.memos()[*idx].file)
                        }
                        // メモ以外のファイルは仮想パスで見分ける（tools/e2e/cases/viewer.test.mjs）
                        TreeRow::File { idx, .. } => self
                            .files
                            .get(*idx)
                            .map_or("row:file".to_owned(), |f| format!("row:file:{}", f.file)),
                        _ => "row:file".to_owned(),
                    }));
                // 字下げ（--d × 16px）
                let indent = |depth: usize| crate::shape::TREE_INDENT * depth as f32;
                let el = match row {
                    TreeRow::Dir {
                        path,
                        name,
                        depth,
                        open,
                        count,
                    } => {
                        let is_root = *depth == 0;
                        let drop_to = path.clone();
                        let hover_to = path.clone();
                        // 新規作成の場所（選択中のフォルダ。list.js の state.focusFolder）
                        let focus = current_folder == Some(path.as_str());
                        base.id(("dir", stable_id(path)))
                            .when(fav_drop.as_deref() == Some(path.as_str()), |d| {
                                d.border_2().border_dashed().border_color(theme::accent())
                            })
                            .when(side_path, |d| d.on_hover(Self::side_hover_on(cx, hover_to)))
                            // 2 つ目以降のルートの上の区切りの線。行の高さはそろえる（uniform_list）ので、Electron 版の
                            // 上の余白（padding-top 8px・margin-top 6px）は付けない
                            .children(
                                root_separator(
                                    pos,
                                    *depth,
                                    crate::shape::is_block(),
                                    theme::current().key == "ledger",
                                )
                                .map(|dashed| {
                                    div()
                                        .absolute()
                                        .top_0()
                                        .left_0()
                                        .right_0()
                                        .border_t_1()
                                        .border_color(theme::side_line_soft())
                                        .when(dashed, |d| d.border_dashed())
                                }),
                            )
                            .drag_over::<gpui::ExternalPaths>(|s, _, _, _| drop_mark(s))
                            .on_drop(cx.listener(
                                move |this, paths: &gpui::ExternalPaths, _, cx| {
                                    this.start_import(
                                        paths.paths().to_vec(),
                                        Some(drop_to.clone()),
                                        cx,
                                    )
                                },
                            ))
                            // フォルダの右クリック: 隠す・再表示（ルートはサイドバーから外す）
                            .on_mouse_down(
                                MouseButton::Right,
                                cx.listener(move |this, ev: &gpui::MouseDownEvent, _, cx| {
                                    this.menu_tree_row(pos, ev.position, cx)
                                }),
                            )
                            .pl(px(12. + indent(*depth)))
                            .map(|d| crate::shape::row_rule(d, focus))
                            .hover(|s| s.bg(theme::side_hover()))
                            .on_click(cx.listener(
                                move |this, ev: &gpui::ClickEvent, window, cx| {
                                    this.press_tree_row(pos, ev.click_count(), window, cx)
                                },
                            ))
                            .when(focus, |d| d.child(folder_focus_mark(*depth)))
                            .child(
                                div()
                                    .w(px(14.))
                                    .flex_none()
                                    .text_color(theme::side_muted())
                                    .child(icon(
                                        if *open {
                                            Icon::ChevronDown
                                        } else {
                                            Icon::ChevronRight
                                        },
                                        14.,
                                    )),
                            )
                            .child(
                                icon(
                                    if is_root {
                                        Icon::FolderOpen
                                    } else {
                                        Icon::Folder
                                    },
                                    16.,
                                )
                                .text_color(theme::side_muted()),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .font_weight(crate::style::weight_folder())
                                    .child(crate::ellipsis::ellipsis(name.clone())),
                            )
                            .child(
                                div()
                                    .id("tree-n")
                                    .flex_none()
                                    .text_size(crate::style::fs_xs())
                                    .font_weight(folder_count_weight(is_root))
                                    .text_color(theme::side_muted())
                                    .child(count.to_string()),
                            )
                            .into_any_element()
                    }
                    TreeRow::Memo { idx, depth } => {
                        let idx = *idx;
                        let m = &vault.memos()[idx];
                        let status = vault.status_of(idx);
                        let dim = matches!(status, Some(Status::Done | Status::Dropped));
                        let selected = current == Some(idx);
                        base.id(("tree-memo", stable_id(&m.file)))
                            // エクスプローラーのファイルを落とすと、このメモのフォルダへ取り込む（importer.js 142・171 行）
                            .drag_over::<gpui::ExternalPaths>(|s, _, _, _| drop_mark(s))
                            .on_drop({
                                let folder = m.folder.clone();
                                cx.listener(move |this, paths: &gpui::ExternalPaths, _, cx| {
                                    this.start_import(
                                        paths.paths().to_vec(),
                                        Some(folder.clone()),
                                        cx,
                                    )
                                })
                            })
                            .when(side_path, |d| {
                                d.on_hover(Self::side_hover_on(cx, m.file.clone()))
                            })
                            .on_mouse_down(
                                MouseButton::Right,
                                cx.listener(move |this, ev: &gpui::MouseDownEvent, _, cx| {
                                    this.menu_tree_row(pos, ev.position, cx)
                                }),
                            )
                            // ステータスの印は、ファイルのアイコンの左（フォルダの矢印と同じ列）に出す（li.memo .st の margin-left -20px）
                            .pl(px(if status.is_some() {
                                // 印の幅とすき間 6px の分だけ左へ出す（帳面の角印は 2px 大きい）
                                26. - status_mark_w()
                            } else {
                                32.
                            } + indent(*depth)))
                            .when(selected, crate::shape::side_selected)
                            .map(|d| crate::shape::row_rule(d, selected))
                            // 乗せたときの地の色は 0.09 秒かけて移す（設定「動き」。motion.css の --mo-colors）
                            .when(!selected, |d| {
                                crate::motion::hover_bg(
                                    d,
                                    format!("tree:{}", m.file),
                                    theme::side_hover(),
                                )
                            })
                            // ダブルクリックで普通のタブにする（1 回目は仮開き。help.md 625 行）
                            .on_click(cx.listener(
                                move |this, ev: &gpui::ClickEvent, window, cx| {
                                    this.press_tree_row(pos, ev.click_count(), window, cx)
                                },
                            ))
                            .when_some(status, |d, s| {
                                // id は E2E が印の位置を測るため（tools/e2e/cases/status.test.mjs）
                                d.child(
                                    status_mark_on(s, crate::shape::Place::Side, selected)
                                        .id("row-st"),
                                )
                            })
                            // 選んだメモのアイコンは強調色（ブロックは塗りの上の文字の色のまま）
                            .child(icon(Icon::File, 14.).id("row-ico").map(|i| {
                                if !selected {
                                    i.text_color(theme::side_muted())
                                } else if crate::shape::is_block() || crate::ledger::on() {
                                    // 帳面の黒地も、行の文字の色（白）のまま（themes.css 358 行）
                                    i
                                } else {
                                    i.text_color(theme::side_accent())
                                }
                            }))
                            .child(
                                div()
                                    .id("row-t")
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .when(dim, |d| d.opacity(0.55))
                                    .child(crate::ellipsis::ellipsis(m.title.clone())),
                            )
                            .into_any_element()
                    }
                    // メモ以外のファイル: 画像はクリックでタブに開く。それ以外はダブルクリックか「開く」で既定のアプリで開く
                    TreeRow::File { idx, depth } => {
                        let idx = *idx;
                        let f = self.files.get(idx)?;
                        let image =
                            crate::image_store::is_image_path(std::path::Path::new(&f.name));
                        let open_now = self.doc.as_ref().is_some_and(|d| {
                            let e = d.editor.read(cx);
                            e.is_image_tab() && e.file == f.file
                        });
                        // 選んだ印は、開いている画像か、押して選んだ画像以外のファイル（fileviewer/index.js 70 行の selected）
                        let picked = self.picked_file.as_deref() == Some(f.file.as_str());
                        let selected = open_now || picked;
                        let opening = self.opening.contains_key(&f.file);
                        base.id(("tree-file", stable_id(&f.file)))
                            .when(side_path, |d| {
                                d.on_hover(Self::side_hover_on(cx, f.file.clone()))
                            })
                            .group("tree-file")
                            // 押したのがファイルの行だと、一覧の何も無い所の側に知らせる（選択を外さない。focus_folder.rs）
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, _, _| this.pressed_file_row = true),
                            )
                            // 右クリックで、開く・既定のアプリで開く・エクスプローラーで表示・パスのコピー（app/menus.rs）
                            .on_mouse_down(
                                MouseButton::Right,
                                cx.listener(move |this, ev: &gpui::MouseDownEvent, _, cx| {
                                    this.menu_tree_row(pos, ev.position, cx)
                                }),
                            )
                            .pl(px(32. + indent(*depth)))
                            .when(selected, crate::shape::side_selected)
                            // 画像以外は、既定のアプリで開くことを吹き出しで知らせる（fileviewer/index.js 67 行の tip）
                            .when(!image, |d| {
                                d.tooltip(crate::tooltip::tip(format!(
                                    "{}{}",
                                    f.file,
                                    if opening {
                                        tr("（開いています…）")
                                    } else {
                                        tr("（「開く」かダブルクリックで、既定のアプリで開きます）")
                                    }
                                )))
                            })
                            // 乗せたときの色は 0.09 秒かけて移す（設定「動き」。motion.css の --mo-colors）
                            .when(!selected, |d| {
                                crate::motion::hover_bg(
                                    d,
                                    format!("file:{idx}"),
                                    theme::side_hover(),
                                )
                            })
                            .on_click(cx.listener(
                                move |this, ev: &gpui::ClickEvent, window, cx| {
                                    this.press_file(idx, ev.click_count(), window, cx)
                                },
                            ))
                            // 開いている途中のマウスカーソルの待ちの形（style.css 721 行の cursor: progress）は、GPUI に無いので出さない
                            .child(if opening {
                                // 開いている途中は、くるくる回る印（fileviewer/index.js 65 行・style.css 720 行）
                                crate::icons::spinner(("tree-file-spin", idx), theme::side_muted())
                                    .into_any_element()
                            } else {
                                // 画像は種類の印、それ以外は「外へ出る」矢印の印（fileviewer/index.js 64〜65 行）
                                icon(if image { Icon::Image } else { Icon::Open }, 14.)
                                    .text_color(theme::side_muted())
                                    .into_any_element()
                            })
                            .child(
                                div()
                                    .flex_1()
                                    .truncate()
                                    .text_color(theme::side_muted())
                                    .child(crate::ellipsis::ellipsis(f.name.clone())),
                            )
                            // 開いている途中は「開く」を出さない（style.css 717 行）
                            .when(!image && !opening, |d| {
                                d.child(
                                    div()
                                        .id(("tree-file-open", stable_id(&f.file)))
                                        // E2E テストのときだけ、ボタンの枠をファイルで覚える（viewer.test.mjs）
                                        .relative()
                                        .children(super::e2e::target(|| {
                                            format!("row-open:{}", f.file)
                                        }))
                                        .px_1()
                                        .rounded(crate::shape::radius())
                                        .text_xs()
                                        .text_color(theme::side_accent())
                                        // 乗せた行と、選んだ行にだけ出す（style.css 716 行）
                                        .opacity(if picked { 1. } else { 0. })
                                        .group_hover("tree-file", |s| s.opacity(1.))
                                        .hover(|s| s.bg(theme::side_hover()))
                                        .child(tr("開く"))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            cx.stop_propagation();
                                            this.open_external(idx, cx);
                                        })),
                                )
                            })
                            .into_any_element()
                    }
                    // 新しいメモ・フォルダの名前、フォルダの新しい名前の欄（app/folder_ops.rs。list.js の inputRow）
                    TreeRow::Input { depth, folder } => {
                        let input = self.tree_input.as_ref()?.input.clone();
                        base.id("tree-input")
                            .pl(px(32. + indent(*depth)))
                            .child(
                                icon(if *folder { Icon::Folder } else { Icon::File }, 14.)
                                    .text_color(theme::side_muted()),
                            )
                            // Esc でやめる割り当て（QuickOpen > TextInput）を使う
                            .child(
                                div()
                                    .key_context("QuickOpen")
                                    .flex_1()
                                    .min_w_0()
                                    .child(input),
                            )
                            .into_any_element()
                    }
                };
                Some(el)
            })
            .collect()
    }

    /// 検索結果 1 件ぶんのブロック（題名・一致した行を 3 行まで・「他 N 行」・フォルダ）。
    /// 一覧（gpui::list）は見えている項目だけ描くので、一致した行の検索もそのときだけ行う
    /// 検索している間の一覧の pos 行目（一致したメモのブロックか、そのフォルダの行）
    fn search_row(&self, pos: usize, cx: &mut Context<Self>) -> AnyElement {
        match self.search_rows.get(pos) {
            Some(TreeRow::Memo { idx, depth }) => self.memo_block(*idx, *depth, cx),
            // 名前が一致したメモ以外のファイル（ツリーと同じ行。list.js 640 行）
            Some(row @ TreeRow::File { .. }) => self
                .rows_elements(Rc::new(vec![row.clone()]), 0..1, cx)
                .pop()
                .unwrap_or_else(|| div().into_any_element()),
            Some(TreeRow::Dir {
                path,
                name,
                depth,
                count,
                ..
            }) => self.search_dir_row(pos, path, name, *depth, *count, cx),
            _ => div().into_any_element(),
        }
    }

    /// 検索している間のフォルダの行（list.js 462〜486 行。検索の間は、どのフォルダも開いて出す。数は一致したメモの数）。
    /// 押すと、そのフォルダを新規作成の場所にする
    fn search_dir_row(
        &self,
        pos: usize,
        path: &str,
        name: &str,
        depth: usize,
        count: usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let is_root = depth == 0;
        let focus = self.focus_folder.get() == Some(path);
        let select = path.to_owned();
        div()
            .id(("dir", stable_id(path)))
            .relative()
            .w_full()
            .h(tree_row_h())
            .pl(px(12. + crate::shape::TREE_INDENT * depth as f32))
            .pr(px(12.))
            .flex()
            .items_center()
            .gap(px(6.))
            .rounded(crate::shape::radius())
            .cursor_pointer()
            // E2E テストのときだけ、行の枠を覚える（tools/e2e がクリックする）
            .children(super::e2e::target(|| format!("row:dir:{path}")))
            // 2 つ目以降のルートの上の区切りの線（ツリーと同じ）
            .children(
                root_separator(
                    pos,
                    depth,
                    crate::shape::is_block(),
                    theme::current().key == "ledger",
                )
                .map(|dashed| {
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .right_0()
                        .border_t_1()
                        .border_color(theme::side_line_soft())
                        .when(dashed, |d| d.border_dashed())
                }),
            )
            .map(|d| crate::shape::row_rule(d, focus))
            .hover(|s| s.bg(theme::side_hover()))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.focus_folder.select(&select);
                cx.notify();
            }))
            .when(focus, |d| d.child(folder_focus_mark(depth)))
            .child(
                div()
                    .w(px(14.))
                    .flex_none()
                    .text_color(theme::side_muted())
                    .child(icon(Icon::ChevronDown, 14.)),
            )
            .child(
                icon(
                    if is_root {
                        Icon::FolderOpen
                    } else {
                        Icon::Folder
                    },
                    16.,
                )
                .text_color(theme::side_muted()),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .font_weight(crate::style::weight_folder())
                    .child(crate::ellipsis::ellipsis(name.to_owned())),
            )
            .child(
                div()
                    .flex_none()
                    .text_size(crate::style::fs_xs())
                    .font_weight(folder_count_weight(is_root))
                    .text_color(theme::side_muted())
                    .child(count.to_string()),
            )
            .into_any_element()
    }

    /// 検索の結果の、一致したメモのブロック（題と一致した行）。`depth` はツリーの深さで、フォルダの行と同じく字下げする
    pub(super) fn memo_block(
        &self,
        idx: usize,
        depth: usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(vault) = self.vault.clone() else {
            return div().into_any_element();
        };
        let current = self.doc_memo();
        // 抜粋で色を付ける語（含まないことを求める語・項目付きの条件は除く）
        let terms: Vec<String> = self
            .query
            .groups
            .iter()
            .flatten()
            .filter(|c| !c.neg && c.field == jade_core::search::Field::All)
            .map(|c| c.term.clone())
            .collect();
        let m = &vault.memos()[idx];
        let status = vault.status_of(idx);
        let dim = matches!(status, Some(Status::Done | Status::Dropped));
        let hits = vault.hit_lines(idx, &self.query, MAX_HIT_LINES);
        // 題名・「他 N 行」・ブロック全体のクリックは、最初に一致した行へ
        let first = hits.starts.first().copied();
        let more = hits.total.saturating_sub(hits.starts.len());
        let hit_rows: Vec<AnyElement> = hits
            .starts
            .iter()
            .enumerate()
            .map(|(k, &start)| {
                // 抜粋の中の検索語に色を付ける
                let line = m.body[start..].split('\n').next().unwrap_or_default();
                let text = quick_open::hit_excerpt(line, &terms);
                let marks = search_marks(&text, &terms);
                hit_row(
                    ("memo-hit", stable_id(&m.file).wrapping_add(k)),
                    current == Some(idx),
                )
                .child(crate::ellipsis::ellipsis(text).with_highlights(marks))
                // この行へ開く（ブロック全体のクリックには伝えない）
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.open_memo(idx, Jump::Offset(start), cx);
                    // 一致した所の本文へフォーカスを移す（Electron 版 nav.js 159 行の scrollToPos の view.focus()）
                    this.focus_doc = true;
                }))
                .into_any_element()
            })
            .collect();
        div()
            .id(("memo", stable_id(&m.file)))
            // E2E テストのときだけ、ブロックの枠を覚える（ツリーの行と同じ名前。tools/e2e/searchlist.mjs が並びを読む）
            .relative()
            .children(super::e2e::target(|| format!("row:memo:{}", m.file)))
            .when(crate::prefs::side_path(), |d| {
                d.on_hover(Self::side_hover_on(cx, m.file.clone()))
            })
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, ev: &gpui::MouseDownEvent, _, cx| {
                    this.memo_menu = this.memo_ref(idx).map(|r| (ev.position, r));
                    cx.notify();
                }),
            )
            .w_full()
            // フォルダの行と同じく、深さで字下げする（style.css 134 行の --d × 16px）
            .pr_3()
            .pl(px(12. + crate::shape::TREE_INDENT * depth as f32))
            .py_1()
            .flex()
            .flex_col()
            .cursor_pointer()
            .when(current == Some(idx), crate::shape::side_selected)
            .when(current != Some(idx), |d| {
                d.hover(|s| s.bg(theme::side_hover()))
            })
            .on_click(cx.listener(move |this, ev: &gpui::ClickEvent, _, cx| {
                let jump = first.map_or(Jump::Top, Jump::Offset);
                this.open_memo_as(idx, jump, ev.click_count() < 2, cx);
                // 開いたメモの本文へフォーカスを移す（ツリーの行と同じ。目で見るレビューの D16）
                this.focus_doc = true;
            }))
            .child(
                div()
                    .flex()
                    .gap_1()
                    .when_some(status, |d, s| {
                        d.child(div().text_color(theme::side_accent()).child(status_mark_on(
                            s,
                            crate::shape::Place::Side,
                            current == Some(idx),
                        )))
                    })
                    .child(
                        div()
                            .truncate()
                            .when(dim, |d| d.text_color(theme::side_muted()))
                            // 題の中の一致した語にも印を付ける（list.js 405 行の highlight(m.title, ts)）
                            .child(
                                crate::ellipsis::ellipsis(m.title.clone())
                                    .with_highlights(search_marks(&m.title, &terms)),
                            ),
                    ),
            )
            // tag: で絞ったとき、frontmatter の tags で付いたタグの行（list.js 412〜416 行。押すとメモを開く）
            .children(meta_tag_line(&m.meta, &self.query).map(|text| {
                div()
                    .id(("memo-meta", stable_id(&m.file)))
                    // style.css 154 行の li.hit.meta .ht { font-style: italic }
                    .italic()
                    .truncate()
                    .text_xs()
                    .text_color(theme::side_text())
                    .tooltip(crate::tooltip::tip(tr(
                        "ファイルの先頭（frontmatter）の tags に書かれたタグです",
                    )))
                    .child(crate::ellipsis::ellipsis(text))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.open_memo(idx, Jump::Top, cx);
                        this.focus_doc = true;
                    }))
            }))
            .children(hit_rows)
            .when(more > 0, |d| {
                d.child(
                    div()
                        .truncate()
                        .text_xs()
                        .when_some(hit_text_color(current == Some(idx)), |d, c| d.text_color(c))
                        .child(crate::ellipsis::ellipsis(tf!("他 {more} 行", more = more))),
                )
            })
            // 場所の行。選んだメモの中は、選択の字の色を受け継ぐ（選んでいない行の薄い色のままだと、選択の地の上で読めなかった。D47・D50）
            .child(
                div()
                    .truncate()
                    .text_xs()
                    .when_some(hit_text_color(current == Some(idx)), |d, c| d.text_color(c))
                    .child(crate::ellipsis::ellipsis(m.folder.clone())),
            )
            .into_any_element()
    }
}

/// 一覧に何も無いときの文（Electron 版の list.js 571 行の li.none）。検索・ステータス・タグで絞って 0 件のときに出す。
/// 読み込む前（Vault が無い）は出さない。`rows` は一覧の行の数
fn empty_list_text(has_vault: bool, rows: usize) -> Option<&'static str> {
    (has_vault && rows == 0).then_some(tr("該当するメモがありません"))
}

/// ツリー（一覧の欄）の最小の高さ: 3 行分と、先頭のルートの行の上の余白 4px・一覧の上下の余白 8px・線 1px
/// （style.css 116 行。窓枠は shapes.css 72 行で 5px 多く、線の箱の上の余白 14px も入る。ブロックは一覧の札の分）
pub(super) fn tree_min_h() -> Pixels {
    tree_row_h() * 3.
        + px(13.)
        + px(if crate::shape::is_frame() {
            19.
        } else if crate::shape::is_block() {
            38.
        } else {
            0.
        })
}

/// 一覧の欄のうち、タグの欄と 2:1 で分け合わない高さ（flex-basis。V17）。CSS の flex は、余白（margin）と
/// padding・線を分け合う前に取り、中身を 2:1 で分ける（Electron 版の sidebar.test.js 341 行）。
/// - ブロック: ツリーの上の「一覧」の札の分の margin-top 38px と下の padding 4px（shapes.css 482 行の #list）
/// - 窓枠: 線の箱の上の余白 14px と、padding の上 8px・下 4px・線 2px（shapes.css 69 行。list_box の pt 9・pb 5 は線を含む）
/// - ほかの形: 0
fn list_basis(block: bool, frame: bool) -> f32 {
    if block {
        crate::shape::BLOCK_HEAD_MARGIN_TOP
            + crate::shape::BLOCK_HEAD_H
            + crate::shape::BLOCK_HEAD_MARGIN_BOTTOM
            + 4.
    } else if frame {
        crate::shape::FRAME_BOX_MARGIN_Y + 9. + 5.
    } else {
        0.
    }
}

/// フォルダの行の件数の太さ。ルートは 600（style.css 164 行の li.folder.rootdir を件数の .n が受け継ぐ。名前の .fname
/// だけは 125 行の --weight-folder）、ほかは普通の太さ（V18）
fn folder_count_weight(is_root: bool) -> FontWeight {
    if is_root {
        FontWeight::SEMIBOLD
    } else {
        FontWeight::NORMAL
    }
}

/// 2 つ目以降のルートの上の区切りの線（style.css 165 行の li.folder.rootdir.sep: 1px の --side-line-soft）。
/// ブロックの形は線を引かない（shapes.css 428 行）、帳面は点線（themes.css 351 行）。線が要らなければ None、
/// 要れば点線か。`ix` はツリーの行の番号、`depth` はルートが 0
fn root_separator(ix: usize, depth: usize, block: bool, ledger: bool) -> Option<bool> {
    (ix > 0 && depth == 0 && !block).then_some(ledger)
}

/// 検索の語に一致した所の印（Electron 版の <mark>。style.css 36 行: --mark-bg の地に --mark-text の字）。選んだメモの行の中でも同じ色。
/// 字の色を決めないと、行の字の色（Jade ではミント色）のまま黄色の地に描かれ、読めなかった（D52）
fn search_marks(
    text: &str,
    terms: &[String],
) -> Vec<(std::ops::Range<usize>, gpui::HighlightStyle)> {
    let style = gpui::HighlightStyle {
        background_color: Some(theme::found().into()),
        color: Some(theme::mark_text().into()),
        ..Default::default()
    };
    quick_open::term_ranges(text, terms)
        .into_iter()
        .map(|r| (r, style))
        .collect()
}

/// 検索の結果の一致した行の字の色（style.css 151 行の li.hit .ht は --side-sub）。選んだメモの行は None で、
/// ブロック全体の選択の字の色を受け継ぐ（158 行の color: inherit。選択の字の色は形で違う。shape::side_selected）
fn hit_text_color(selected: bool) -> Option<gpui::Rgba> {
    (!selected).then(theme::side_muted)
}

/// 検索の結果の一致した行の箱（style.css 149〜158 行の li.hit .ht。中身とクリックは呼び出し側で付ける）
fn hit_row(id: impl Into<gpui::ElementId>, selected: bool) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .truncate()
        .text_xs()
        // 左に 2px の線、右の角を丸め、余白 1px 6px（151 行）。ブロックは線と角丸の代わりに薄い地（shapes.css 498 行）
        .py(px(1.))
        .px(px(6.))
        .when_some(hit_text_color(selected), |d, c| d.text_color(c))
        .when(crate::shape::is_block(), |d| {
            d.bg(theme::tint(theme::side_text(), 6.))
        })
        .when(!crate::shape::is_block(), |d| {
            d.border_l_2()
                .border_color(theme::side_border())
                .rounded_r(crate::shape::radius())
        })
        // 押すとその行へ開く行は、乗せると地と字の色を変える（152 行の li.hit[data-pos]:hover .ht）
        .hover(|s| s.bg(theme::side_hover()).text_color(theme::side_text()))
}

/// サイドバーの検索欄の吹き出し（Electron 版の index.html 46 行の title）
const SEARCH_TIP: &str = n_(
    "メモを検索（Ctrl+Shift+F）\nA B：すべて含む / A OR B：どちらか / -A：含まない / \"A B\"：語句そのまま / folder:名前：フォルダで絞る / status:active：ステータスで絞る / tag:名前（#名前）：タグで絞る / title:語：タイトルだけ / code:語：コードの中だけ / lang:sql：その言語のコードがある / /正規表現/：正規表現（/…/i で大文字・小文字を区別しない）",
);

/// tag: で絞った検索の結果に出す、frontmatter の tags に書いたタグで一致した行（Electron 版の list.js 412〜416 行）。
/// frontmatter のタグは本文に無いので、どこで付いたタグかが分かるように出す。一致が無ければ None
fn meta_tag_line(meta: &jade_core::Frontmatter, query: &jade_core::Query) -> Option<String> {
    let wants: Vec<&str> = query
        .groups
        .iter()
        .flatten()
        .filter(|c| !c.neg && c.field == jade_core::search::Field::Tag)
        .map(|c| c.term.as_str())
        .collect();
    if wants.is_empty() {
        return None;
    }
    let value = meta.get("tags").or_else(|| meta.get("tag"))?;
    let tags: Vec<String> = jade_core::tags::meta_tags(value)
        .into_iter()
        .filter(|t| wants.iter().any(|w| jade_core::tags::tag_matches(t, w)))
        .map(|t| format!("#{t}"))
        .collect();
    (!tags.is_empty()).then(|| tf!("frontmatter の tags: {tags}", tags = tags.join(" ")))
}

/// 検索欄の下の案内（list.js 610 行の renderSearchError）: 出す 1 行（語ごとの文を「 / 」でつなぐ）と、
/// 乗せたときの吹き出し（語ごとに「文（エンジンの詳しい理由）」を 1 行ずつ。英語の理由は長くて折り返すので、ふだんは出さない）。
/// 条件にできなかった語が無ければ None
pub(super) fn search_error_text(
    errors: &[jade_core::search::QueryError],
) -> Option<(String, String)> {
    if errors.is_empty() {
        return None;
    }
    let line = errors
        .iter()
        .map(|e| e.text.as_str())
        .collect::<Vec<_>>()
        .join(" / ");
    let tip = errors
        .iter()
        .map(|e| tf!("{text}（{detail}）", text = e.text, detail = e.detail))
        .collect::<Vec<_>>()
        .join("\n");
    Some((line, tip))
}

/// 一覧の左右の余白を押した所（at）から、同じ高さの行の番号を出す（Electron 版 list.js 1105〜1116 行の rowTarget）。
///   list は行を並べた箱（スクロールの窓）の枠、offset_y はスクロールの量（下へ送ると負）。
///   箱の中（行とスクロールバー）を押したときは None（行・スクロールバーの側が受ける。スクロールバーの右クリックで、
///   その高さのメモのメニューを出さないため）。箱の上下の外も None
fn gutter_row(
    at: Point<Pixels>,
    list: gpui::Bounds<Pixels>,
    offset_y: Pixels,
    row_h: Pixels,
    rows: usize,
) -> Option<usize> {
    if at.x >= list.left() && at.x < list.right() {
        return None;
    }
    if at.y < list.top() || at.y >= list.bottom() {
        return None;
    }
    let pos = ((at.y - list.top() - offset_y) / row_h).floor();
    (pos >= 0. && (pos as usize) < rows).then_some(pos as usize)
}

#[cfg(test)]
mod gutter_tests {
    use super::gutter_row;
    use gpui::{Bounds, point, px, size};

    #[test]
    fn gutter_press_maps_to_the_row_at_the_same_height() {
        // 行を並べた箱: 左 10・上 100・幅 200・高さ 300。行の高さ 30、10 行
        let list = Bounds::new(point(px(10.), px(100.)), size(px(200.), px(300.)));
        let at = |x: f32, y: f32| point(px(x), px(y));
        // 左の余白の、2 行目（番号 1）の高さ
        assert_eq!(gutter_row(at(8., 145.), list, px(0.), px(30.), 10), Some(1));
        // 右の余白も同じ
        assert_eq!(
            gutter_row(at(212., 145.), list, px(0.), px(30.), 10),
            Some(1)
        );
        // 下へ 60 送ると、同じ高さに 2 行先が来る
        assert_eq!(
            gutter_row(at(8., 145.), list, px(-60.), px(30.), 10),
            Some(3)
        );
        // 箱の中は行の側が受ける
        assert_eq!(gutter_row(at(50., 145.), list, px(0.), px(30.), 10), None);
        // 箱の上下の外、行の無い所
        assert_eq!(gutter_row(at(8., 90.), list, px(0.), px(30.), 10), None);
        assert_eq!(gutter_row(at(8., 395.), list, px(0.), px(30.), 3), None);
    }
}

#[cfg(test)]
mod meta_tag_tests {
    use super::meta_tag_line;

    #[test]
    fn shows_frontmatter_tags_that_match_tag_filter() {
        let (meta, _) = jade_core::frontmatter::parse("---\ntags: [仕事/会議, 家]\n---\n本文");
        let q = |s: &str| jade_core::Query::parse(s);
        assert_eq!(
            meta_tag_line(&meta, &q("tag:仕事")).as_deref(),
            Some("frontmatter の tags: #仕事/会議")
        );
        assert_eq!(meta_tag_line(&meta, &q("仕事")), None);
        assert_eq!(meta_tag_line(&meta, &q("tag:無い")), None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 窓_1000_の分割ではサイドバーを畳まず_760_では畳む() {
        // 窓の持ち場と掴み代が要るのは一番右のペインだけ。両方のペインに足すと、1000px の分割でもサイドバーが消えた（束 A のレビュー）
        for side in [260., 280.] {
            assert!(
                !sidebar_yields(false, 1000. - side, 2, true),
                "サイドバー {side}px・窓 1000px の分割で畳んだ"
            );
            assert!(
                sidebar_yields(false, 760. - side, 2, true),
                "サイドバー {side}px・窓 760px の分割で畳まない"
            );
        }
    }

    #[test]
    fn 狭い窓の分割ではサイドバーを先に畳み_境目を行き来してもちらつかない() {
        let side = 280.;
        let min = split_need(2, true);
        // 760px の窓・分割: 畳む。分割していなければ畳まない
        assert!(sidebar_yields(false, 760. - side, 2, true));
        assert!(!sidebar_yields(false, 760. - side, 1, true));
        assert!(!sidebar_yields(true, 760. - side, 1, true));
        // 広い窓: 畳まない
        assert!(!sidebar_yields(false, 1280. - side, 2, true));
        // 畳む境目のすぐ上・すぐ下を行き来する: 畳んだ後は、境目より SPLIT_MAIN_HYST 広げるまで戻さない
        let mut was = false;
        let mut flips = 0;
        for w in [
            min + side + 1.,
            min + side - 1.,
            min + side + 1.,
            min + side + 10.,
            min + side - 1.,
            min + side + 30.,
        ] {
            let now = sidebar_yields(was, w - side, 2, true);
            flips += usize::from(now != was);
            was = now;
        }
        assert_eq!(flips, 1, "境目の行き来で、畳む・戻すをくり返した");
        assert!(was);
        // 境目より SPLIT_MAIN_HYST 広げると戻る
        assert!(!sidebar_yields(true, min + SPLIT_MAIN_HYST, 2, true));
        // 3 つ以上のペインも足し算: 一番右だけが窓の持ち場の分。情報パネルを開いていて窓の持ち場に接しなければ、その分は要らない
        assert_eq!(
            split_need(3, true) - split_need(2, true),
            split_need(2, false) - split_need(1, false)
        );
        assert!(split_need(2, false) < split_need(2, true));
    }

    #[test]
    fn 検索の案内は語を1行に並べ_詳しい理由は吹き出しに出す() {
        let e = |text: &str, detail: &str| jade_core::search::QueryError {
            text: text.into(),
            detail: detail.into(),
        };
        assert_eq!(search_error_text(&[]), None);
        // list.js 613・614 行
        assert_eq!(
            search_error_text(&[
                e("正規表現が正しくありません: /[/", "unclosed"),
                e("正規表現が正しくありません: /(/", "unclosed group")
            ]),
            Some((
                "正規表現が正しくありません: /[/ / 正規表現が正しくありません: /(/".into(),
                "正規表現が正しくありません: /[/（unclosed）
正規表現が正しくありません: /(/（unclosed group）"
                    .into()
            ))
        );
    }

    #[test]
    fn empty_list_says_no_matching_memo() {
        assert_eq!(empty_list_text(true, 0), Some("該当するメモがありません"));
        assert_eq!(empty_list_text(true, 3), None);
        // 読み込む前は出さない
        assert_eq!(empty_list_text(false, 0), None);
    }

    #[test]
    fn block_list_keeps_its_label_out_of_the_split() {
        assert_eq!(list_basis(true, false), 42.);
        assert_eq!(list_basis(false, false), 0.);
        // 窓枠は、線の箱の上の余白 14px と、上下の padding・線の 14px
        assert_eq!(list_basis(false, true), 28.);
    }

    #[test]
    fn root_count_is_semibold() {
        assert_eq!(folder_count_weight(true), FontWeight::SEMIBOLD);
        assert_eq!(folder_count_weight(false), FontWeight::NORMAL);
    }

    #[test]
    fn separator_above_second_and_later_roots() {
        // 先頭のルート・ルートでないフォルダには引かない
        assert_eq!(root_separator(0, 0, false, false), None);
        assert_eq!(root_separator(5, 1, false, false), None);
        // 2 つ目以降のルートは実線、帳面は点線、ブロックの形は引かない
        assert_eq!(root_separator(5, 0, false, false), Some(false));
        assert_eq!(root_separator(5, 0, false, true), Some(true));
        assert_eq!(root_separator(5, 0, true, false), None);
    }

    /// 一致した行の箱を作っても落ちない（hover を 2 回付けると debug 版で止まる）。選んだ行とそうでない行
    #[cfg(debug_assertions)]
    #[test]
    fn hit_row_builds_in_debug() {
        for selected in [false, true] {
            let _ = hit_row("hit-test", selected);
        }
    }

    #[test]
    fn hit_lines_use_sub_color_unless_selected() {
        assert_eq!(hit_text_color(false), Some(theme::side_muted()));
        assert_eq!(hit_text_color(true), None);
    }

    /// 仕切りで変えた幅は、下限 200px と、本文の側に 360px を残す上限に収める（list.js の clampSideWidth）
    #[test]
    fn side_width_is_clamped_like_electron() {
        assert_eq!(clamp_side_width(320.4, 1200.), 320.);
        assert_eq!(clamp_side_width(100., 1200.), SIDE_MIN);
        assert_eq!(clamp_side_width(1000., 1200.), 840.);
        // 窓が狭すぎるときは下限を優先する
        assert_eq!(clamp_side_width(300., 400.), SIDE_MIN);
    }
}
