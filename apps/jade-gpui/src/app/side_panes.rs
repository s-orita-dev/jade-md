//! サイドバーの一覧の、ツリーより上の行（新規メモ・ステータス・タグ・お気に入り）の描画と、ステータス・タグの絞り込みの語の扱い。
//! どの行を出すかは side_list.rs の head_rows

use super::side_list::{FilterRow, HeadRow, TagRow};
use super::*;
use crate::i18n::{tf, tr};
use crate::shape::{self, Place};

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

/// 一覧の行の箱（ツリーより上の行）。左右の余白 10px・間 7px・行の高さはツリーと同じ
pub(super) fn row_box(id: gpui::ElementId, pl: f32, active: bool) -> gpui::Stateful<gpui::Div> {
    let key = id.to_string();
    div()
        .id(id)
        .group(ROW_GROUP)
        .relative()
        .w_full()
        .h(super::sidebar::tree_row_h())
        .pl(px(pl))
        .pr(px(10.))
        .flex()
        .items_center()
        .gap(px(7.))
        .rounded(shape::radius())
        .cursor_pointer()
        .when(active, shape::side_selected)
        // 乗せたときの色は 0.09 秒かけて移す（設定「動き」。motion.css の --mo-colors）
        .when(!active, |d| {
            crate::motion::hover_bg(d, key, theme::side_hover())
        })
}

/// 行の名前（狭ければ「…」で切る）
pub(super) fn row_name(name: impl Into<SharedString>) -> gpui::Div {
    div()
        .flex_1()
        .min_w_0()
        .truncate()
        .child(crate::ellipsis::ellipsis(name.into()))
}

/// 行の右端の件数。マウスを乗せた行にだけ出す（場所は空けておく。乗せて名前の切れる所が変わらないように）
pub(super) fn row_count(n: usize) -> gpui::Stateful<gpui::Div> {
    div()
        .flex_none()
        .text_size(crate::style::fs_xs())
        .text_color(theme::side_muted())
        .opacity(0.)
        .group_hover(ROW_GROUP, |s| s.opacity(1.))
        .child(n.to_string())
        // E2E が件数を読む
        .id("row-n")
}

/// マウスを乗せた行の中だけに出す物（件数・見出しの矢印）の、行の印
pub(super) const ROW_GROUP: &str = "side-row";

/// 開閉の矢印
pub(super) fn chevron(open: bool) -> gpui::Div {
    icon(
        if open {
            Icon::ChevronDown
        } else {
            Icon::ChevronRight
        },
        12.,
    )
    .text_color(theme::side_muted())
}

/// 見出しの上の空き
pub(super) const HEADING_GAP: Pixels = px(14.);

/// 見出しの行（お気に入り・フォルダ）: 上に空きを取った、小さく薄い字。矢印は、乗せたときと畳んでいるときだけ出す。
/// `current` は、新しいメモの置き先のフォルダの見出し（薄い地で示す）
pub(super) fn heading(
    id: gpui::ElementId,
    name: impl Into<SharedString>,
    open: bool,
    current: bool,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .group(ROW_GROUP)
        .relative()
        .w_full()
        .mt(HEADING_GAP)
        .h(px(26.).max(crate::style::fs_xs() * 1.6 + px(6.)))
        .px(px(10.))
        .flex()
        .items_center()
        .gap(px(8.))
        .rounded(shape::radius())
        .cursor_pointer()
        .text_size(crate::style::fs_xs())
        .text_color(theme::side_muted())
        .when(current, current_folder)
        .hover(|s| s.text_color(theme::side_text()))
        .child(
            div()
                .min_w_0()
                .truncate()
                .child(crate::ellipsis::ellipsis(name.into())),
        )
        .child(chevron(open).when(open, |d| {
            d.opacity(0.).group_hover(ROW_GROUP, |s| s.opacity(1.))
        }))
        .child(div().flex_1())
}

/// 新しいメモの置き先のフォルダの印: 薄い地
pub(super) fn current_folder<T: Styled>(el: T) -> T {
    el.bg(theme::tint(theme::side_hover(), 50.))
        .text_color(theme::side_selected_text())
}

/// 中の行（ステータス・タグ）の、名前か印の左の位置
const INNER_PL: f32 = 33.;

impl JadeApp {
    /// ツリーより上の行を描く
    pub(super) fn head_row(
        &self,
        row: &HeadRow,
        ix: usize,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let nav_icon = |i: Icon| icon(i, 15.).text_color(theme::side_muted());
        let query = self.search.read(cx).text().trim().to_lowercase();
        let el = match row {
            HeadRow::NewMemo => row_box("new-memo".into(), 10., false)
                .tooltip(crate::tooltip::tip(tr(
                    "新規メモ（選択中のフォルダに、名前を決めて作る）",
                )))
                .on_click(
                    cx.listener(|this, _, window, cx| this.start_new_named(false, window, cx)),
                )
                .child(nav_icon(Icon::Plus))
                .child(row_name(tr("新規メモ"))),
            HeadRow::StatusHead => row_box("status-head".into(), 10., false)
                .tooltip(crate::tooltip::tip(tr("ステータスの欄の開閉")))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.side_status_open = !this.side_status_open;
                    this.save_ui(cx);
                    cx.notify();
                }))
                .child(nav_icon(Icon::StatusActive))
                .child(row_name(tr("ステータス")))
                .child(chevron(self.side_status_open)),
            HeadRow::Status(s, n) => {
                let (s, n) = (*s, *n);
                let active = status_active(&query, s);
                row_box(("status", s as usize).into(), INNER_PL, active)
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
                        this.filter_by_row(FilterRow::Status(s), next, cx);
                    }))
                    .child(status_mark_on(s, Place::Side))
                    .child(row_name(s.display()))
                    .child(row_count(n))
            }
            HeadRow::TagHead { kinds } => row_box("tag-head".into(), 10., false)
                .tooltip(crate::tooltip::tip(tr("タグ欄の開閉")))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.side_tags_open = !this.side_tags_open;
                    // 開き直したら、また初めの数だけにする
                    this.side_tags_all = false;
                    this.save_ui(cx);
                    cx.notify();
                }))
                .child(nav_icon(Icon::Hash))
                .child(row_name(tr("タグ")))
                .when(*kinds > 0, |d| d.child(row_count(*kinds)))
                .child(chevron(self.side_tags_open)),
            HeadRow::Tag(t) => self.tag_row(t, cx),
            HeadRow::TagMore(n) => row_box("tag-more".into(), INNER_PL, false)
                .text_color(theme::side_muted())
                .text_size(crate::style::fs_sm())
                .on_click(cx.listener(|this, _, _, cx| {
                    this.side_tags_all = true;
                    cx.notify();
                }))
                .child(row_name(tf!("ほか {n} 個を表示", n = n))),
            HeadRow::TagNone => row_box("tag-none".into(), INNER_PL, false)
                .cursor_default()
                .text_color(theme::side_muted())
                .text_size(crate::style::fs_sm())
                .child(row_name(tr("本文に #タグ と書くと付きます"))),
            HeadRow::FavHead => heading(
                "fav-head".into(),
                tr("お気に入り"),
                self.favorites_open,
                false,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.favorites_open = !this.favorites_open;
                this.save_ui(cx);
                cx.notify();
            })),
            HeadRow::Fav { pos, file } => self.favorite_row(*pos, file, ix, cx)?,
        };
        Some(el.into_any_element())
    }

    /// タグの行（親/子 は字下げして並べる。矢印で子を開閉、名前で tag: の絞り込み）
    fn tag_row(&self, t: &TagRow, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        let key = t.path.to_lowercase();
        let open = !self.tags_closed.contains(&key);
        let (path, active) = (t.path.clone(), t.active);
        let toggle_key = key.clone();
        row_box(
            ("tag", stable_id(&key)).into(),
            INNER_PL + shape::TREE_INDENT * t.depth as f32,
            active,
        )
        .tooltip(crate::tooltip::tip(tag_row_tip(
            &t.path, t.kids, active, t.count,
        )))
        // 右クリックで札と同じメニュー（「#タグ で絞り込む」「タグの名前を変える…」）を出す
        //   （Electron 版の tagrename.js 167〜174 行。.tag-row[data-tag] も札と同じ tagMenuItems）
        .on_mouse_down(MouseButton::Right, {
            let path = t.path.clone();
            cx.listener(move |this, e: &gpui::MouseDownEvent, _, cx| {
                if !crate::scrollbar::right_on_bar(e) {
                    this.tag_menu = Some((e.position, path.clone()));
                    cx.notify();
                }
            })
        })
        .on_click(cx.listener(move |this, _, _, cx| {
            let next = tag_click(this.search.read(cx).text(), &path, active);
            this.filter_by_row(FilterRow::Tag(path.clone()), next, cx);
        }))
        // 子のあるタグの矢印は、名前の左の空きに出す
        .when(t.kids, |d| {
            d.child(
                div()
                    .id(("tag-arrow", stable_id(&key)))
                    .absolute()
                    .left(px(INNER_PL - 20. + shape::TREE_INDENT * t.depth as f32))
                    .top_0()
                    .h_full()
                    .w(px(18.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(chevron(open))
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
                    })),
            )
        })
        .child(row_name(t.name.clone()))
        .child(row_count(t.count))
    }

    /// お気に入りの行
    fn favorite_row(
        &self,
        pos: usize,
        file: &str,
        ix: usize,
        cx: &mut Context<Self>,
    ) -> Option<gpui::Stateful<gpui::Div>> {
        let vault = self.vault.as_ref()?;
        let idx = vault.find(file)?;
        let (title, folder) = {
            let m = &vault.memos()[idx];
            (m.title.clone(), m.folder.clone())
        };
        let selected = self.doc_memo() == Some(idx);
        let side_path = crate::prefs::side_path();
        Some(
            row_box(("fav", stable_id(file)).into(), 10., selected)
                // E2E テストのときだけ、行の枠を上からの番号で覚える（id はメモのパスから作るので、番号では引けない）
                .children(super::e2e::target(|| {
                    let heads = self.side_list.heads();
                    let first = heads
                        .iter()
                        .position(|h| matches!(h, HeadRow::Fav { .. }))
                        .unwrap_or(ix);
                    format!("fav-row:{}", ix - first)
                }))
                .when(side_path, |d| {
                    d.on_hover(Self::side_hover_on(cx, file.to_owned()))
                })
                .on_click(cx.listener(move |this, ev: &gpui::ClickEvent, _, cx| {
                    // タブで開いているメモなら、そのタブのカーソル・選択のまま（初めてなら先頭。nav.js の gotoMemo）
                    this.open_memo_as(idx, Jump::Keep, ev.click_count() < 2, cx);
                    this.focus_doc = true;
                }))
                // 右クリックは、ツリーのメモの行と同じメニュー（list.js 1084 行で #favpane も onContextMenu）
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, ev: &gpui::MouseDownEvent, _, cx| {
                        if !crate::scrollbar::right_on_bar(ev) {
                            this.memo_menu = this.memo_ref(idx).map(|r| (ev.position, r));
                            cx.notify();
                        }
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
                //   取り込み先の印は、一覧に見えているそのフォルダの行に付け、見えていなければこの行に付ける（importer.js 162〜165 行）
                .drag_over::<gpui::ExternalPaths>({
                    // フォルダの行を探すのは、ファイルを重ねている間だけ（描くたびにツリーの全部をたどらない）
                    let list = self.side_list.clone();
                    let folder = folder.clone();
                    move |s, _, _, _| {
                        if Self::folder_row_shown(&list, &folder) {
                            s
                        } else {
                            super::sidebar::drop_mark(s)
                        }
                    }
                })
                .on_drag_move({
                    let folder = folder.clone();
                    cx.listener(
                        move |this, e: &gpui::DragMoveEvent<gpui::ExternalPaths>, _, cx| {
                            let over = e.bounds.contains(&e.event.position);
                            let mine = this.fav_drop.as_ref().is_some_and(|(p, _)| *p == pos);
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
                .on_drop(
                    cx.listener(move |this, paths: &gpui::ExternalPaths, _, cx| {
                        this.fav_drop = None;
                        this.start_import(paths.paths().to_vec(), Some(folder.clone()), cx)
                    }),
                )
                .child(row_name(title)),
        )
    }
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
pub(super) struct PanesShown {
    pub favorites: bool,
    pub status: bool,
    pub tag: bool,
}

/// 検索している間に、お気に入り・ステータス・タグの欄を出すか（Electron 版の list.js の renderFavorites・
/// sidePanesWhileSearching と同じ）。検索の結果は縦の場所が要るので、条件があればお気に入りは出さない。
/// ステータス・タグの欄は、条件が `status:`・`tag:`（`#タグ`）だけなら両方とも出し（欄から絞り込み直せるように）、
/// 語と組み合わせたときは、条件に入っている欄だけを出す（その条件を、欄の行のクリックで外せるように）
pub(super) fn panes_while_searching(query: &str) -> PanesShown {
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
