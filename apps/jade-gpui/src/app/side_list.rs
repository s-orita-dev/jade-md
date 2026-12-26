//! サイドバーの、検索の欄より下の 1 本の一覧。
//!
//! 上から、新規メモ・ステータス・タグ・お気に入り（HeadRow）、その後ろにフォルダのツリーか検索の結果（JadeApp の tree_rows・
//! search_rows）を、1 つの `gpui::list` の行として並べる。見えている行だけを描く。
//! ツリーの行の番号（pos）は tree_rows の番号のままで、一覧の番号（ix）は上の行の数だけ後ろにずれる

use super::side_panes::{panes_while_searching, status_active, tag_active};
use super::*;
use std::cell::RefCell;

/// 行の左右の、サイドバーの端との間（行の角丸を見せる）
pub(super) const GUTTER: f32 = 8.;
/// タグの行を、初めに出す数（残りは「ほか N 個を表示」）
const TAGS_FIRST: usize = 8;

/// ツリーより上の行
#[derive(Debug, Clone, PartialEq)]
pub(super) enum HeadRow {
    NewMemo,
    StatusHead,
    Status(Status, usize),
    TagHead {
        kinds: usize,
    },
    Tag(TagRow),
    /// 「ほか N 個を表示」
    TagMore(usize),
    /// タグが 1 つも無いときの案内
    TagNone,
    FavHead,
    /// お気に入り（`MemoMarks::favorites` の番号と、仮想パス）
    Fav {
        pos: usize,
        file: String,
    },
}

/// 押すと一覧を絞り込む行
#[derive(Debug, Clone, PartialEq)]
pub(super) enum FilterRow {
    Status(Status),
    Tag(String),
}

impl FilterRow {
    /// `heads` の中の、この行の番号
    fn find(&self, heads: &[HeadRow]) -> Option<usize> {
        heads.iter().position(|h| match (self, h) {
            (Self::Status(a), HeadRow::Status(b, _)) => a == b,
            (Self::Tag(a), HeadRow::Tag(b)) => a.to_lowercase() == b.path.to_lowercase(),
            _ => false,
        })
    }
}

/// 押した行と、押したときの一覧の上の端からの高さ（絞り込んだ後に、その高さに残す）
pub(super) struct Pressed {
    row: FilterRow,
    y: Pixels,
    /// 描いた行の高さ。画面の画素にそろうので、tree_row_h と少し違う（125% で 30 → 30.4px）
    row_h: Pixels,
}

/// 押した行を `y` の高さに残すときの、一覧を送る量。どの値も、行 1 つの高さを `row_h` とした px。
/// - 押した行（`ix` 番目。上はどれも同じ高さの行）が、必ず見える
/// - `result_end`（最初の結果の行の下の端）が下にはみ出すなら、押した行が見える範囲で、その分だけ余計に送る
fn keep_scroll(ix: usize, y: f32, row_h: f32, view_h: f32, result_end: Option<f32>) -> f32 {
    let row_top = ix as f32 * row_h;
    let y = y.min(view_h - row_h).max(0.);
    let for_result = result_end.map_or(0., |end| (end - view_h).min(row_top));
    (row_top - y).max(for_result).max(0.)
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct TagRow {
    pub path: String,
    pub name: String,
    pub depth: usize,
    pub kids: bool,
    pub count: usize,
    pub active: bool,
}

/// 出すタグの行と、出していない数。畳んでいれば、絞り込み中のタグ（とその親）だけ。
/// 開いていれば、初めの TAGS_FIRST 行と、絞り込み中のタグ（`all` なら全部）
pub(super) fn tag_rows(
    tree: &[TagNode],
    closed: &HashSet<String>,
    open: bool,
    all: bool,
    query: &str,
) -> (Vec<TagRow>, usize) {
    struct Walk<'a> {
        closed: &'a HashSet<String>,
        query: &'a str,
        /// 行と、開いている親の中か、絞り込み中のタグかその親か
        out: Vec<(TagRow, bool, bool)>,
    }
    impl Walk<'_> {
        /// 絞り込み中のタグが中にあれば true
        fn nodes(&mut self, nodes: &[TagNode], depth: usize, visible: bool) -> bool {
            let mut any = false;
            for n in nodes {
                let active = tag_active(self.query, &n.path);
                let at = self.out.len();
                self.out.push((
                    TagRow {
                        path: n.path.clone(),
                        name: n.name.clone(),
                        depth,
                        kids: !n.children.is_empty(),
                        count: n.count,
                        active,
                    },
                    visible,
                    active,
                ));
                let inside = visible && !self.closed.contains(&n.path.to_lowercase());
                let kept = self.nodes(&n.children, depth + 1, inside) || active;
                self.out[at].2 = kept;
                any |= kept;
            }
            any
        }
    }
    let mut walk = Walk {
        closed,
        query,
        out: Vec::new(),
    };
    walk.nodes(tree, 0, true);
    let (mut seen, mut hidden) = (0, 0);
    let rows = walk
        .out
        .into_iter()
        .filter_map(|(row, visible, forced)| {
            let mut keep = forced;
            if open && visible {
                seen += 1;
                keep |= all || seen <= TAGS_FIRST;
                hidden += usize::from(!keep);
            }
            keep.then_some(row)
        })
        .collect();
    (rows, hidden)
}

/// 前後の同じ行を除いた、違う所（古い範囲と、新しい数）。違いが無ければ None
fn changed<T: PartialEq>(old: &[T], new: &[T]) -> Option<(Range<usize>, usize)> {
    let head = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    if head == old.len() && head == new.len() {
        return None;
    }
    let tail = old[head..]
        .iter()
        .rev()
        .zip(new[head..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    Some((head..old.len() - tail, new.len() - tail - head))
}

/// 一覧の状態と、いま並べている行
pub(super) struct SideList {
    pub state: ListState,
    heads: RefCell<Rc<Vec<HeadRow>>>,
    rows: RefCell<Rc<Vec<TreeRow>>>,
}

impl Default for SideList {
    fn default() -> Self {
        Self {
            // 終わりの 1 行は、0 件の案内（あるときだけ中身を描く）
            state: ListState::new(1, gpui::ListAlignment::Top, px(200.)),
            heads: RefCell::default(),
            rows: RefCell::default(),
        }
    }
}

impl SideList {
    pub fn heads(&self) -> Rc<Vec<HeadRow>> {
        self.heads.borrow().clone()
    }

    pub fn rows(&self) -> Rc<Vec<TreeRow>> {
        self.rows.borrow().clone()
    }

    /// 行を入れ替え、一覧の高さの記録を合わせる。変わった所だけを差し替えるので、見えている所は動かない
    fn sync(&self, heads: Vec<HeadRow>, rows: &Rc<Vec<TreeRow>>) {
        // ほとんどの行はこの高さなので、まだ描いていない所まで一気に送れるように教えておく
        self.state
            .set_unmeasured_height(super::sidebar::tree_row_h());
        let old_heads = self.heads();
        let old_rows = self.rows();
        if !Rc::ptr_eq(&old_rows, rows) {
            if let Some((range, n)) = changed(&old_rows, rows) {
                let at = old_heads.len();
                self.splice(range.start + at..range.end + at, n);
            }
            *self.rows.borrow_mut() = rows.clone();
        }
        if let Some((range, n)) = changed(&old_heads, &heads) {
            self.splice(range, n);
            *self.heads.borrow_mut() = Rc::new(heads);
        }
    }

    /// 差し替える。一番上に見えている行が差し替えの中なら、同じ番号の行を上に残す（GPUI は差し替えの頭へ動かす）
    fn splice(&self, range: Range<usize>, count: usize) {
        let top = self.state.logical_scroll_top();
        self.state.splice(range.clone(), count);
        // 先頭を見ているときは、上に行が足されても先頭のまま（起動の後に、タグなどの行が足される）
        if top.item_ix == 0 && top.offset_in_item == px(0.) {
            self.state.scroll_to(top);
            return;
        }
        if range.contains(&top.item_ix) && top.item_ix > range.start {
            let last = self.state.item_count() - 1;
            self.state.scroll_to(gpui::ListOffset {
                item_ix: top.item_ix.min(last),
                ..top
            });
        }
    }

    /// 窓の中の高さ `y` にある行の番号
    fn at(&self, y: Pixels) -> Option<usize> {
        let view = self.state.viewport_bounds();
        if y < view.top() || y >= view.bottom() {
            return None;
        }
        (self.state.logical_scroll_top().item_ix..self.state.item_count())
            .map_while(|ix| Some((ix, self.state.bounds_for_item(ix)?)))
            .find(|(_, b)| y < b.bottom())
            .map(|(ix, _)| ix)
    }

    /// 行の一部でも見えているか（押した行が上下の端で切れていても、送らない）
    fn touches(&self, ix: usize) -> bool {
        let view = self.state.viewport_bounds();
        self.state
            .bounds_for_item(ix)
            .is_some_and(|b| b.bottom() > view.top() && b.top() < view.bottom())
    }

    /// 行が全部見えているか。まだ測っていない行（足したばかり）は、前の行の下に 1 行分の場所があるかで見る
    fn shown(&self, ix: usize) -> bool {
        let view = self.state.viewport_bounds();
        let fits = |top: Pixels, bottom: Pixels| top >= view.top() && bottom <= view.bottom();
        if let Some(b) = self.state.bounds_for_item(ix) {
            return fits(b.top(), b.bottom());
        }
        ix.checked_sub(1)
            .and_then(|prev| self.state.bounds_for_item(prev))
            .is_some_and(|b| fits(b.bottom(), b.bottom() + super::sidebar::tree_row_h()))
    }
}

impl JadeApp {
    /// 検索しているか（一覧に、ツリーでなく結果を並べているか）
    pub(super) fn searching(&self) -> bool {
        self.tree_rows.is_empty()
    }

    /// 一覧の行を、今の状態に合わせる（描くときと、行の位置を使う前に呼ぶ）
    pub(super) fn sync_side_list(&self, cx: &App) {
        let rows = if self.searching() {
            &self.search_rows
        } else {
            &self.tree_rows
        };
        self.side_list.sync(self.head_rows(cx), rows);
    }

    /// ツリーより上の行。検索している間に出す物は panes_while_searching で決める
    fn head_rows(&self, cx: &App) -> Vec<HeadRow> {
        let Some(vault) = &self.vault else {
            return Vec::new();
        };
        let query = self.search.read(cx).text().trim().to_lowercase();
        let shown = panes_while_searching(&query);
        let mut out = vec![HeadRow::NewMemo];
        let used: Vec<(Status, usize)> = self
            .status_counts
            .iter()
            .copied()
            .filter(|(_, n)| *n > 0)
            .collect();
        if shown.status && !used.is_empty() {
            out.push(HeadRow::StatusHead);
            // 畳んでいても、絞り込み中のステータスは出す（押して外せるように）
            out.extend(
                used.into_iter()
                    .filter(|(s, _)| self.side_status_open || status_active(&query, *s))
                    .map(|(s, n)| HeadRow::Status(s, n)),
            );
        }
        if shown.tag {
            let kinds = count_own(&self.tag_tree);
            out.push(HeadRow::TagHead { kinds });
            let (rows, hidden) = tag_rows(
                &self.tag_tree,
                &self.tags_closed,
                self.side_tags_open,
                self.side_tags_all,
                &query,
            );
            if rows.is_empty() && self.side_tags_open {
                out.push(HeadRow::TagNone);
            }
            out.extend(rows.into_iter().map(HeadRow::Tag));
            if hidden > 0 {
                out.push(HeadRow::TagMore(hidden));
            }
        }
        if shown.favorites {
            let favs: Vec<HeadRow> = self
                .marks
                .favorites()
                .iter()
                .enumerate()
                .filter(|(_, f)| vault.find(f).is_some())
                .map(|(pos, f)| HeadRow::Fav {
                    pos,
                    file: f.clone(),
                })
                .collect();
            if !favs.is_empty() {
                out.push(HeadRow::FavHead);
                if self.favorites_open {
                    out.extend(favs);
                }
            }
        }
        out
    }

    /// ツリー・検索の結果の pos 行目が見えていなければ、真ん中に来るまで一覧を送る
    pub(super) fn reveal_tree_row(&self, pos: usize, cx: &App) {
        self.sync_side_list(cx);
        let ix = self.side_list.heads().len() + pos;
        if !self.side_list.shown(ix) {
            self.side_list.state.scroll_to_center_item(ix);
        }
    }

    /// 開いたメモが、ツリーで見えるようにする（畳んだフォルダは開く）。Ctrl+P・ホーム・リンクなど、一覧の外から開いたときに呼ぶ。
    /// 一覧の行・お気に入り・タブを押したときは呼ばない（押した所が動いてしまう）。検索の結果を出している間は、結果を動かさない
    pub(super) fn reveal_opened(&mut self, idx: usize, cx: &mut Context<Self>) {
        // 共有モードの範囲の外などで開かなかったときは、ツリーも動かさない
        if self.doc_memo() != Some(idx) {
            return;
        }
        let Some(vault) = self.vault.clone().filter(|_| !self.searching()) else {
            return;
        };
        let Some(folder) = vault.memos().get(idx).map(|m| m.folder.clone()) else {
            return;
        };
        let mut opened = false;
        let mut cur = folder.as_str();
        loop {
            opened |= self.collapsed.remove(cur);
            match cur.rsplit_once('/') {
                Some((up, _)) => cur = up,
                None => break,
            }
        }
        if opened {
            self.rebuild_tree(&vault);
            self.save_ui(cx);
        }
        // 隠したフォルダの中・畳んだフォルダの中のメモは、ツリーに行が無い
        let Some(cursor) = self.results.iter().position(|&i| i == idx) else {
            return;
        };
        self.cursor = cursor;
        self.sync_side_list(cx);
        let row = self.side_list.heads().len() + self.row_of_cursor();
        if !self.side_list.touches(row) {
            self.side_list.state.scroll_to_center_item(row);
        }
    }

    /// ステータス・タグの行で絞り込む（外す）: 検索欄を `query` にする。
    /// 押した行が見えていれば、絞り込んだ後も同じ高さに残す（apply_search が keep_pressed_row を呼ぶ）。
    /// 結果が近くに来るように、全部出していたタグは、初めの数と絞り込み中のタグに畳み直す
    pub(super) fn filter_by_row(&mut self, row: FilterRow, query: String, cx: &mut Context<Self>) {
        let view = self.side_list.state.viewport_bounds();
        self.side_pressed = row
            .find(&self.side_list.heads())
            .and_then(|ix| self.side_list.state.bounds_for_item(ix))
            .filter(|b| b.bottom() > view.top() && b.top() < view.bottom())
            .map(|b| Pressed {
                row,
                y: b.top() - view.top(),
                row_h: b.size.height,
            });
        self.side_tags_all = false;
        self.search
            .update(cx, |input, cx| input.set_text(query, cx));
    }

    /// 絞り込みが変わった後、押した行を元の高さに残すように一覧を送る
    pub(super) fn keep_pressed_row(&self, pressed: &Pressed, cx: &App) {
        self.sync_side_list(cx);
        let heads = self.side_list.heads();
        // 9 個目より後のタグは、外すと出なくなる。そのときは、同じ所に来る「ほか N 個を表示」で合わせる
        let more = || heads.iter().position(|h| matches!(h, HeadRow::TagMore(_)));
        let Some(ix) = pressed.row.find(&heads).or_else(more) else {
            return self.side_list_to_top();
        };
        let row_h = f32::from(pressed.row_h);
        // 最初の結果の下の端: 上の行・ルートの見出し・途中のフォルダと、結果 1 件（題・タグの行・場所で、多くて 3 行）
        let result_end = self
            .searching()
            .then(|| {
                self.search_rows
                    .iter()
                    .position(|r| !matches!(r, TreeRow::Dir { .. }))
            })
            .flatten()
            .map(|before| {
                (heads.len() + before + 3) as f32 * row_h
                    + f32::from(super::side_panes::HEADING_GAP)
            });
        let view_h = f32::from(self.side_list.state.viewport_bounds().size.height);
        let scroll = keep_scroll(ix, f32::from(pressed.y), row_h, view_h, result_end);
        // 送る先は、押した行より上（どれも row_h の行）なので、割り算で行を決められる
        let item_ix = (scroll / row_h) as usize;
        self.side_list.state.scroll_to(gpui::ListOffset {
            item_ix,
            offset_in_item: px(scroll - item_ix as f32 * row_h),
        });
    }

    /// 一覧を先頭へ戻す
    pub(super) fn side_list_to_top(&self) {
        self.side_list.state.scroll_to(gpui::ListOffset {
            item_ix: 0,
            offset_in_item: px(0.),
        });
    }

    /// 窓の中の位置にあるのが、ツリーより上の行か
    pub(super) fn head_row_at(&self, at: Point<Pixels>) -> bool {
        self.side_list
            .at(at.y)
            .is_some_and(|ix| ix < self.side_list.heads().len())
    }

    /// 行の左右の余白を押したときの、同じ高さのツリーの行（Electron 版 list.js 1105〜1116 行の rowTarget）
    pub(super) fn tree_row_in_gutter(&self, at: Point<Pixels>) -> Option<usize> {
        let view = self.side_list.state.viewport_bounds();
        let inside = at.x >= view.left() + px(GUTTER) && at.x < view.right() - px(GUTTER);
        if self.searching() || inside {
            return None;
        }
        let pos = self
            .side_list
            .at(at.y)?
            .checked_sub(self.side_list.heads().len())?;
        (pos < self.tree_rows.len()).then_some(pos)
    }

    /// フォルダ `folder` の行が、一覧に見えているか（ファイルを重ねたときの印を、どちらの行に付けるか）
    pub(super) fn folder_row_shown(list: &SideList, folder: &str) -> bool {
        let rows = list.rows();
        rows.iter()
            .position(|r| matches!(r, TreeRow::Dir { path, .. } if path == folder))
            .is_some_and(|pos| list.shown(list.heads().len() + pos))
    }

    /// 一覧の ix 行目を描く
    pub(super) fn side_row(&self, ix: usize, cx: &mut Context<Self>) -> AnyElement {
        let heads = self.side_list.heads();
        let row = match heads.get(ix) {
            Some(head) => self.head_row(head, ix, cx),
            None => {
                let pos = ix - heads.len();
                if self.searching() {
                    self.search_row(pos, cx)
                } else {
                    self.tree_row_elements(pos..pos + 1, cx).pop()
                }
            }
        };
        div()
            .w_full()
            .px(px(GUTTER))
            .children(row)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(path: &str, children: Vec<TagNode>) -> TagNode {
        TagNode {
            path: path.into(),
            name: path.rsplit('/').next().unwrap().into(),
            count: 1,
            own: true,
            children,
        }
    }

    fn names(open: bool, all: bool, query: &str, closed: &[&str]) -> (Vec<String>, usize) {
        let mut tree = vec![node(
            "infra",
            vec![node("infra/db", vec![]), node("infra/web", vec![])],
        )];
        tree.extend((0..10).map(|i| node(&format!("t{i}"), vec![])));
        let closed = closed.iter().map(|s| (*s).to_owned()).collect();
        let (rows, hidden) = tag_rows(&tree, &closed, open, all, query);
        (rows.into_iter().map(|r| r.path).collect(), hidden)
    }

    /// 開いたタグは初めの 8 行だけ。残りは数で出し、「ほか N 個を表示」で全部出す
    #[test]
    fn opened_tags_show_the_first_eight_rows() {
        let (rows, hidden) = names(true, false, "", &[]);
        assert_eq!(rows.len(), 8);
        assert_eq!(rows[..3], ["infra", "infra/db", "infra/web"]);
        assert_eq!(hidden, 5);
        assert_eq!(names(true, true, "", &[]).0.len(), 13);
        assert_eq!(names(true, true, "", &[]).1, 0);
        // 子を畳んだタグは 1 行と数える
        assert_eq!(names(true, false, "", &["infra"]), {
            let mut v = vec!["infra".to_owned()];
            v.extend((0..7).map(|i| format!("t{i}")));
            (v, 3)
        });
        assert_eq!(names(false, false, "", &[]), (vec![], 0));
    }

    /// 絞り込み中のタグは、9 個目より後ろでも、欄や親を畳んでいても出す
    #[test]
    fn filtering_tag_is_always_shown() {
        let (rows, hidden) = names(true, false, "tag:t9", &[]);
        assert_eq!((rows.len(), rows.last().unwrap().as_str()), (9, "t9"));
        assert_eq!(hidden, 4);
        assert_eq!(names(false, false, "tag:t9", &[]), (vec!["t9".into()], 0));
        assert_eq!(
            names(false, false, "tag:infra/db", &["infra"]),
            (vec!["infra".into(), "infra/db".into()], 0)
        );
    }

    /// 押した行は同じ高さに残る。上が足りなければ先頭。結果が下にはみ出せば、押した行が見える範囲で送る
    #[test]
    fn pressed_row_stays_where_it_was() {
        // 行の高さ 30・見える高さ 300
        let keep = |ix, y, end| keep_scroll(ix, y, 30., 300., end);
        assert_eq!(keep(10, 200., None), 100.);
        assert_eq!(keep(3, 200., None), 0.);
        // 結果の下の端が 350 なら、50 は送る
        assert_eq!(keep(3, 90., Some(350.)), 50.);
        assert_eq!(keep(10, 200., Some(350.)), 100.);
        // 押した行が隠れるほどは送らない
        assert_eq!(keep(3, 90., Some(2000.)), 90.);
        // 上・下の端で切れていた行は、全部見える所へ
        assert_eq!(keep(10, -12., None), 300.);
        assert_eq!(keep(20, 290., None), 330.);
    }

    /// 変わった所だけを差し替える
    #[test]
    fn only_changed_rows_are_replaced() {
        assert_eq!(changed(&[1, 2, 3], &[1, 2, 3]), None);
        assert_eq!(changed(&[1, 2, 3], &[1, 9, 8, 3]), Some((1..2, 2)));
        assert_eq!(changed(&[1, 1], &[1, 1, 1]), Some((2..2, 1)));
        assert_eq!(changed(&[1, 2, 3], &[1]), Some((1..3, 0)));
    }

    /// 上の行が増えても、見えている一番上の行は変わらない
    #[test]
    fn rows_added_above_do_not_move_the_view() {
        let list = SideList::default();
        let rows = Rc::new(
            (0..50)
                .map(|idx| TreeRow::Memo { idx, depth: 1 })
                .collect::<Vec<_>>(),
        );
        // 描いた後と同じく、一番上の位置を持たせる
        let top = gpui::ListOffset {
            item_ix: 0,
            offset_in_item: px(0.),
        };
        list.sync(Vec::new(), &rows);
        list.state.scroll_to(top);
        list.sync(vec![HeadRow::NewMemo, HeadRow::TagHead { kinds: 0 }], &rows);
        assert_eq!(list.state.item_count(), 53);
        // 先頭を見ていれば、先頭のまま
        assert_eq!(list.state.logical_scroll_top().item_ix, 0);
        list.state.scroll_to(gpui::ListOffset {
            item_ix: 12,
            offset_in_item: px(5.),
        });
        let heads = vec![
            HeadRow::NewMemo,
            HeadRow::TagHead { kinds: 0 },
            HeadRow::TagNone,
            HeadRow::FavHead,
        ];
        list.sync(heads, &rows);
        let top = list.state.logical_scroll_top();
        assert_eq!((top.item_ix, top.offset_in_item), (14, px(5.)));
        // 見えている行ごと差し替わっても、同じ番号のまま（先頭へ戻らない）
        let other = Rc::new(
            (100..150)
                .map(|idx| TreeRow::Memo { idx, depth: 1 })
                .collect::<Vec<_>>(),
        );
        list.sync((*list.heads()).clone(), &other);
        assert_eq!(list.state.logical_scroll_top().item_ix, 14);
    }
}
