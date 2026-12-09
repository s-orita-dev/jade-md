//! スクロールできる欄の、細いスクロールバー（Electron 版の style.css 40〜50 行）。
//!
//! Electron 版は、すべての要素に `scrollbar-width: thin` と透明の色を付け、マウスが乗っている要素だけ
//! `color-mix(in srgb, var(--sb-base) 30%, transparent)` でつまみを見せる。--sb-base はふだん文字の色、サイドバーと左端の列は
//! サイドバーの文字の色。Chromium の細いバー（Windows）は、幅 10px の帯の上下に高さ 13px の矢印の場所（幅 7px・高さ 4px の三角）、
//! その間の溝に、太さ 6px の角の丸いつまみを描く（Electron 版を動かして、拡大して測った。.audit/sb）。
//!
//! 使い方: 縦にスクロールする欄を [`scroll_y`]（`overflow_y_scroll` の div）・[`scroll_handle`]（uniform_list）・
//! [`scroll_list`]（ListState の list）で包む。スクロールできるときだけ、中身の右の余白にバーの幅を足して、その上にバーを描く
//! （Electron 版と同じく、スクロールしない欄は場所を取らない）。
//! スクロールの位置（ScrollHandle）は、div のときはこの部品が要素の状態として持つので、呼び出し側は要らない。

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, CursorStyle, DispatchPhase, Div, Element, ElementId, GlobalElementId,
    Hitbox, HitboxBehavior, InspectorElementId, IntoElement, LayoutId, ListState, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, ScrollHandle, Stateful,
    StatefulInteractiveElement, Styled, Window, point, px, size,
};

use crate::theme;

/// バーの帯の幅（Chromium の細いバー。スクロールできる欄は、この分だけ中身が狭くなる）
pub const BAR_W: f32 = 10.;
/// 上下の矢印の場所の高さ（溝はこの内側）
const ARROW_H: f32 = 13.;
/// つまみと矢印の真ん中の、帯の左からの位置（Chromium は帯の真ん中より少し左に描く）
const MID_X: f32 = 4.4;
/// つまみの太さ
const THUMB_W: f32 = 6.;
/// つまみの最小の長さ（長い一覧でも、つかめる大きさを残す。本文の印の scrollmark.js の MIN_THUMB と同じ）
pub const MIN_THUMB: f32 = 16.;
/// 矢印を押したときに動かす量（Chromium の 1 行分）
const ARROW_STEP: f32 = 40.;
/// 溝を押したときに動かす割合（Chromium の 1 画面分: 見えている高さの 87.5%）
const PAGE_FRACTION: f32 = 0.875;

/// --sb-base（つまみの色の元）。サイドバーと左端の列はサイドバーの文字の色、ほかは文字の色
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Base {
    Main,
    Side,
}

/// つまみと矢印の色（--sb-base の 30%）。テーマ（帳面など）で変えるときは、ここで決める
pub fn bar_color(base: Base) -> gpui::Rgba {
    let c = match base {
        Base::Main => theme::text(),
        Base::Side => theme::side_text(),
    };
    theme::tint(c, 30.)
}

/// つまみの、溝の頭からの位置と長さ。`track` は溝の長さ、`view` は見えている高さ、`max` はスクロールできる長さ、
/// `offset` は今のスクロール、`min` はつまみの最小の長さ。長さは 溝 × 見えている高さ ÷ 全体（Chromium と同じ）。最小の長さに伸びた分は動ける範囲から引く（末尾までスクロールしたとき、つまみが溝の下の端にそろう）
pub fn thumb(track: f32, view: f32, max: f32, offset: f32, min: f32) -> (f32, f32) {
    let h = (track * view / (view + max).max(1.)).max(min).min(track);
    let ratio = if max > 0. {
        (offset / max).clamp(0., 1.)
    } else {
        0.
    };
    ((track - h) * ratio, h)
}

/// つまみをつかんで `dy` 動かしたときのスクロール（動かした長さ × スクロールできる長さ ÷ つまみが動ける長さ）
pub fn drag_offset(start: f32, dy: f32, track: f32, h: f32, max: f32) -> f32 {
    (start + dy * max / (track - h).max(1.)).clamp(0., max)
}

/// スクロールの量を読み書きする先
#[derive(Clone)]
enum Source {
    Handle(ScrollHandle),
    List(ListState),
}

impl Source {
    /// （見えている高さ, スクロールできる長さ, 今のスクロール）。どれも 0 以上
    fn metrics(&self, bounds: Bounds<Pixels>) -> (f32, f32, f32) {
        match self {
            Source::Handle(h) => (
                f32::from(bounds.size.height),
                f32::from(h.max_offset().height).max(0.),
                f32::from(-h.offset().y).max(0.),
            ),
            Source::List(l) => list_metrics(l),
        }
    }

    fn set(&self, offset: f32) {
        match self {
            Source::Handle(h) => {
                let x = h.offset().x;
                h.set_offset(point(x, px(-offset)));
            }
            Source::List(l) => list_set(l, offset),
        }
    }
}

/// ListState の一覧の（見えている高さ, スクロールできる長さ, 今のスクロール）。GPUI の一覧は、まだ描いていない行の高さを
/// 数えない（スクロールできる長さが小さく出て、つまみが長くなる）。全部の行を組むと大きいメモで重いので、行の数で数える:
/// 今の位置は「上の端の行の番号 ＋ その行の中の割合」、スクロールできる長さは「いちばん下までスクロールしたときの、同じ形の位置」で、
/// どちらも 1 行を測ってある行の高さの平均とみなして px にする（Rows）。描くと高さ 0 になる行は、行に数えない（Tally）。
/// 行の高さを本当の高さで数えると、まだ測っていない行（見積もり）を、つまみを動かして測ったときに、上の行の合計が変わり、
/// 離した瞬間につまみが跳んだ（はじめて動かすメモで 15〜47px。R216 の 2 回目）。行の数で数えれば、測っても位置は変わらない
pub fn list_metrics(l: &ListState) -> (f32, f32, f32) {
    let view = f32::from(l.viewport_bounds().size.height);
    let Some(rows) = Rows::read(l, view) else {
        return (
            view,
            f32::from(l.max_offset_for_scrollbar().height).max(0.),
            f32::from(-l.scroll_px_offset_for_scrollbar().y).max(0.),
        );
    };
    let top = l.logical_scroll_top();
    let (t0, t1) = (tally(l, top.item_ix), tally(l, top.item_ix + 1));
    // 上の端の行が位置に数えない行（高さ 0）なら、その行の中の割合は 0
    let height = if t1.skipped > t0.skipped {
        Some(0.)
    } else {
        item_height(l, top.item_ix)
    };
    let at = rows.at(
        top.item_ix - t0.skipped,
        f32::from(top.offset_in_item),
        height,
    );
    let max = rows.end * rows.row;
    (view, max, (at * rows.row).clamp(0., max))
}

/// 見積もった位置 `offset` へスクロールする（行の番号と、その行の中の位置に直す。list_metrics と同じ数え方）
pub fn list_set(l: &ListState, offset: f32) {
    let view = f32::from(l.viewport_bounds().size.height);
    let Some(rows) = Rows::read(l, view) else {
        l.set_offset_from_scrollbar(point(px(0.), px(-offset)));
        return;
    };
    scroll_to_row(l, offset / rows.row);
}

/// 行の単位の位置 `at`（行の番号 ＋ 行の中の割合）へスクロールする。行の中の位置は、その行の今の測った高さに割合を掛ける
/// （まだ測っていない行は頭へ。描いて測った後から割合で送る）
fn scroll_to_row(l: &ListState, at: f32) {
    let count = l.item_count();
    let k = at.max(0.) as usize;
    let frac = (at - k as f32).clamp(0., 1.);
    // 位置に数える行の k 番目の項目（数える行の数は項目の番号と共に増えるので、二分探し）
    let counted = |ix: usize| ix - tally(l, ix).skipped;
    let (mut lo, mut hi) = (0, count);
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if counted(mid + 1) > k {
            hi = mid;
        } else {
            lo = mid + 1;
        }
    }
    let ix = lo.min(count.saturating_sub(1));
    let in_item = item_height(l, ix).map_or(0., |h| frac * h);
    l.scroll_to(gpui::ListOffset {
        item_ix: ix,
        offset_in_item: px(in_item),
    });
}

/// `ix` 行目の、今の測った高さ（まだ測っていなければ None。一覧の木の合計を 2 回引くだけ）
fn item_height(l: &ListState, ix: usize) -> Option<f32> {
    let (a, b) = (tally(l, ix), tally(l, ix + 1));
    (b.unmeasured == a.unmeasured).then_some(b.height - a.height)
}

/// 一覧の項目 `ix` より前の項目の数え（一覧の木の合計を引くだけ）
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Tally {
    /// 測ってある項目の高さの合計
    height: f32,
    /// まだ測っていない項目の数
    unmeasured: usize,
    /// 位置に数えない項目（描くと高さ 0 の行）の数と、そのうちまだ測っていない数
    skipped: usize,
    skipped_unmeasured: usize,
}

/// 位置に数えない行は、アプリが「描くと高さ 0 になる」と知っている行（ListState::set_skipped。本文なら、畳んだ行・図のブロックの
/// 2 行目から・コードブロックの ``` の行。editor/render.rs の empty_rows）。まだ測っていない行も、はじめから数えない。
/// 測って高さ 0 だった行で決める形も試したが、まだ測っていない高さ 0 の行を 1 行に数えるので、はじめて動かすメモで、
/// 測ったときに数える行の数が減り、離した瞬間につまみが跳んだ（コードブロック 300 個のメモで 87px、図と畳んだ 200 行の
/// メモで 314px）。ホイールで送っても、畳んだ行が見える所に近づいたときに、つまみが一度に 80px 進んだ
fn tally(l: &ListState, ix: usize) -> Tally {
    let (h, u, z) = l.measured_before(ix);
    let skipped = l.skipped_before(ix);
    Tally {
        height: f32::from(h),
        unmeasured: u,
        skipped,
        // 測ってある数えない行は高さ 0 のはずなので、数えない行のうち、測って 0 だった行より多い分を、まだ測っていない行とみなす
        skipped_unmeasured: skipped.saturating_sub(z),
    }
}

/// 一覧の位置を行の数で数えるための元: 1 行の高さ（測ってある行の平均。最初と最後の項目を除く）と、
/// いちばん下までスクロールしたときの上の端の位置（行の単位）
#[derive(Clone, Copy, Debug, PartialEq)]
struct Rows {
    row: f32,
    end: f32,
}

impl Rows {
    /// 測ってある行が無い・高さが 0 なら None（見積もれない）
    fn read(l: &ListState, view: f32) -> Option<Self> {
        let count = l.item_count();
        // 1 行の高さは、最初と最後の項目を除いた行の平均。本文の一覧は、最初の行が紙の頭（題・タグの欄）の余白を持ち、
        //   最後の項目が本文の下の空き（30vh）で、どちらも行の高さを代表しない。開いた直後（測った行が 30 行ほど）に入れると、
        //   平均が 5% ほど大きく出て、本文が印を動かした量より少なく動いた（E2E shape の「印をつかんで動かすと、本文がその分
        //   スクロールする」）。除いた行に測った行が無ければ、全部の項目で数える
        let row = Self::mean(l, 1, count.saturating_sub(1)).or_else(|| Self::mean(l, 0, count))?;
        // 下の端の 1 画面ぶんの行は、測ってあれば本当の高さで、測っていなければ平均で数える（位置に数えない行は 0）
        //   （ix 行目から終わりまでの高さ: 測ってある行の高さの合計 ＋ 測っていない数える行の数 × 平均。一覧の木の合計から引く）
        let all = tally(l, count);
        // 最後の項目の高さをアプリが知っていて（本文の下の空き）、まだ測っていなければ、平均の代わりにその高さで数える。
        //   平均で数えると、下の空きを測ったときに、いちばん下の位置が数行ぶん下がり、ホイールで送っているつまみが 6〜7px 戻った
        let last = l
            .last_height()
            .filter(|_| count > 0 && item_height(l, count - 1).is_none())
            .map_or(0., |h| f32::from(h) - row);
        let below = |ix: usize| {
            let t = tally(l, ix);
            let unmeasured = (all.unmeasured - t.unmeasured)
                .saturating_sub(all.skipped_unmeasured.saturating_sub(t.skipped_unmeasured));
            let last = if ix < count { last } else { 0. };
            (all.height - t.height) + unmeasured as f32 * row + last
        };
        // いちばん下の上の端（項目の単位）を、数える行の単位に直す
        let top = last_top(count, view, below);
        let ix = (top as usize).min(count);
        let end = (ix - tally(l, ix).skipped) as f32 + (top - ix as f32);
        Some(Self { row, end })
    }

    /// 項目 `from..to` のうち、測ってある数える行の高さの平均（そういう行が無い・高さが 0 なら None）
    fn mean(l: &ListState, from: usize, to: usize) -> Option<f32> {
        if from >= to {
            return None;
        }
        let (a, b) = (tally(l, from), tally(l, to));
        let measured = (to - from) - (b.unmeasured - a.unmeasured);
        let measured_skipped = (b.skipped - a.skipped)
            .saturating_sub(b.skipped_unmeasured.saturating_sub(a.skipped_unmeasured));
        let n = measured.saturating_sub(measured_skipped);
        let sum = b.height - a.height;
        (n > 0 && sum > 0.).then(|| sum / n as f32)
    }

    /// 上の端が `ix` 行目の `in_item` の所にあるときの、行の単位の位置。`height` はその行の今の高さ（無ければ 1 行の高さ）
    fn at(&self, ix: usize, in_item: f32, height: Option<f32>) -> f32 {
        let h = height.unwrap_or(self.row);
        let frac = if h > 0. {
            (in_item / h).clamp(0., 1.)
        } else {
            0.
        };
        ix as f32 + frac
    }
}

/// いちばん下までスクロールしたときの上の端の位置（行の単位）。下の行から高さを足し、見えている高さ `view` を埋める行と、
/// その行の中の割合。全部の行で埋まらなければ 0。`below(ix)` は ix 行目から終わりまでの高さ（`below(count)` は 0）。
/// `below` は ix が増えると減る（増えない）ので、`below(ix) >= view` になるいちばん下の行を二分探しで求める。描くたびに呼ぶので、
/// 下から 1 行ずつなめると、高さ 0 の行（畳んだコールアウトの中）が末尾に続くメモで、その数だけ遅くなった（2 万行で 1 コマ +15ms）。
/// 見つけた行は、次の行から下が `view` に届かないので、高さが 0 より大きい（高さ 0 の行を飛ばす）
fn last_top(count: usize, view: f32, below: impl Fn(usize) -> f32) -> f32 {
    // 探す目安は 0 より大きくする（初めて描く前の view = 0 でも、高さのある行で止まる。1 行ずつなめていた形と同じ答え）
    let need = view.max(f32::MIN_POSITIVE);
    if count == 0 || below(0) < need {
        return 0.;
    }
    // below(lo) >= need、below(hi) < need（hi が count なら below は 0）
    let (mut lo, mut hi) = (0, count);
    while hi - lo > 1 {
        let mid = lo + (hi - lo) / 2;
        if below(mid) >= need {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let b = below(lo);
    lo as f32 + (b - view) / (b - below(lo + 1))
}

/// 本文の一覧の、今の 1 行の高さの見積もり（測ってある行の高さの平均。測った行が無ければ None）
pub fn list_row(l: &ListState) -> Option<f32> {
    let view = f32::from(l.viewport_bounds().size.height);
    Rows::read(l, view).map(|r| r.row)
}

/// つまみをつかんでいる間の状態。つかんだときの見積もり（溝・つまみの長さ・スクロールできる長さ・行の高さ）を、離すまで使い続ける。
/// 本文の一覧は、見えている行が入れ替わるたびに行を測り、全体の長さの見積もりも変わる。動かすたびに今の見積もりで
/// 直すと、同じマウスの位置が別の所を指し、つまみと本文が一コマごとに 50px ほど行ったり来たりした（R216）
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grip {
    /// つかんだときのマウスの縦の位置と、そのときのスクロール
    y0: f32,
    start: f32,
    track: f32,
    h: f32,
    max: f32,
    /// 本文の一覧の 1 行の高さ（つかんだときの平均。中身の本当の長さを使う欄は None）
    row: Option<f32>,
    /// 最後に動かした先（つかんだときの見積もりのスクロール）
    to: f32,
}

impl Grip {
    pub fn new(y0: f32, start: f32, track: f32, h: f32, max: f32, row: Option<f32>) -> Self {
        Self {
            y0,
            start,
            track,
            h,
            max,
            row,
            to: start,
        }
    }

    /// マウスを縦の位置 `y` へ動かした先を覚えて返す（つかんだときの見積もりのスクロール）
    pub fn drag(&mut self, y: f32) -> f32 {
        self.to = drag_offset(self.start, y - self.y0, self.track, self.h, self.max);
        self.to
    }

    /// 今のつまみの（溝の頭からの位置, 長さ）。つかんだときの見積もりで、最後に動かした先に描く（マウスに付いてくる）
    pub fn thumb(&self) -> (f32, f32) {
        let ratio = if self.max > 0. {
            (self.to / self.max).clamp(0., 1.)
        } else {
            0.
        };
        ((self.track - self.h) * ratio, self.h)
    }
}

/// つかんでいる間に、本文の一覧を `grip` の動かした先へ送る。行の単位へは、つかんだときの 1 行の高さで直す（今の平均で直すと、
/// 動かすたびに同じ位置が別の行を指す）。行の単位の位置は list_metrics と同じ数え方なので、離した後に今の見積もりで描いても
/// つまみの比が変わらない（前は行の番号へ中央値で直し、全体の長さは測ってある行の本当の高さで数えていて、測り済みのメモで
/// 離した瞬間に溝の 3/4 で 166px 跳び、溝の 71〜75% で本文が終わりに着いて残りが動かなかった）。
/// 溝の下の端まで動かしたら、見積もりによらず本当の終わりへ送る
pub fn list_drag(l: &ListState, grip: &Grip) {
    let Some(row) = grip.row else {
        list_set(l, grip.to);
        return;
    };
    if grip.to >= grip.max {
        // 最後の項目の先を上の端にする（GPUI が下から詰めて、最後の行が見えている所の下の端に来る）
        l.scroll_to(gpui::ListOffset {
            item_ix: l.item_count(),
            offset_in_item: px(0.),
        });
        return;
    }
    scroll_to_row(l, grip.to / row);
}

/// つかんでいる間の状態
type Drag = Rc<Cell<Option<Grip>>>;

/// 中身を作る（`reserve` なら右にバーの幅を空ける。div のときは、この部品が持つスクロールの位置を付ける）
type Build = Box<dyn FnOnce(bool, &ScrollHandle) -> AnyElement>;

/// バーの場所を空けているか。描くたびに出たり消えたりしないよう、続けて切り替わった回数を数える
#[derive(Default)]
struct Reserve {
    on: Cell<bool>,
    flips: Cell<u8>,
}

/// 中身の右の余白に、バーの幅を足す（Electron 版は、スクロールできる欄だけバーの分だけ中身が狭くなる）
fn reserve_right<E: Styled>(mut el: E, on: bool) -> E {
    if on {
        use gpui::{AbsoluteLength as A, DefiniteLength as D};
        let pr = &mut el.style().padding.right;
        *pr = Some(match *pr {
            Some(D::Absolute(A::Pixels(p))) => px(f32::from(p) + BAR_W).into(),
            Some(D::Absolute(A::Rems(r))) => px(r.0 * 16. + BAR_W).into(),
            Some(other) => other,
            None => px(BAR_W).into(),
        });
    }
    el
}

/// 欄を包んで、乗せている間だけ細いバーを重ねる要素
pub struct Scrollbars {
    id: ElementId,
    build: Option<Build>,
    source: Option<Source>,
    base: Base,
}

/// `overflow_y_scroll` の div を包む（スクロールの位置は、この部品が持つ）
pub fn scroll_y(id: impl Into<ElementId>, child: Stateful<Div>, base: Base) -> Scrollbars {
    Scrollbars {
        id: id.into(),
        build: Some(Box::new(move |reserve, handle| {
            reserve_right(child, reserve)
                .track_scroll(handle)
                .into_any_element()
        })),
        source: None,
        base,
    }
}

/// スクロールの位置を自分で持つ欄（uniform_list の base_handle など）を包む
pub fn scroll_handle(
    id: impl Into<ElementId>,
    child: impl IntoElement + Styled + 'static,
    handle: ScrollHandle,
    base: Base,
) -> Scrollbars {
    Scrollbars {
        id: id.into(),
        build: Some(Box::new(move |reserve, _| {
            reserve_right(child, reserve).into_any_element()
        })),
        source: Some(Source::Handle(handle)),
        base,
    }
}

/// ListState の list（本文・検索の結果）を包む
pub fn scroll_list(
    id: impl Into<ElementId>,
    child: impl IntoElement + Styled + 'static,
    list: ListState,
    base: Base,
) -> Scrollbars {
    Scrollbars {
        id: id.into(),
        build: Some(Box::new(move |reserve, _| {
            reserve_right(child, reserve).into_any_element()
        })),
        source: Some(Source::List(list)),
        base,
    }
}

impl IntoElement for Scrollbars {
    type Element = Self;
    fn into_element(self) -> Self::Element {
        self
    }
}

pub struct Layout {
    child: AnyElement,
    source: Source,
    drag: Drag,
    reserve: Rc<Reserve>,
}

pub struct Prepaint {
    /// 欄の全体（乗せているかを見る）と、バーの帯（スクロールできるときだけ）
    area: Hitbox,
    bar: Option<Hitbox>,
}

impl Element for Scrollbars {
    type RequestLayoutState = Layout;
    type PrepaintState = Prepaint;

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Layout) {
        let id = id.expect("Scrollbars には id がある");
        // 描くたびに作り直す要素なので、スクロールの位置とつかんでいる状態は、要素の状態として引き継ぐ
        type State = (ScrollHandle, Drag, Rc<Reserve>);
        let (handle, drag, reserve) = window.with_element_state(id, |state: Option<State>, _| {
            let state = state.unwrap_or_default();
            (state.clone(), state)
        });
        let build = self
            .build
            .take()
            .expect("scroll_y・scroll_handle・scroll_list で作る");
        let mut child = build(reserve.on.get(), &handle);
        let source = self.source.take().unwrap_or(Source::Handle(handle));
        let layout_id = child.request_layout(window, cx);
        (
            layout_id,
            Layout {
                child,
                source,
                drag,
                reserve,
            },
        )
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        layout: &mut Layout,
        window: &mut Window,
        cx: &mut App,
    ) -> Prepaint {
        layout.child.prepaint(window, cx);
        // 欄の全体の当たりは中身の後（上）に置く。Normal の当たりは下の当たりを隠さないので中身の操作は邪魔せず、
        // 中身がマウスを通さない当たり（本文の編集欄など）を持っていても、乗っていると分かる。後から描く浮く物（メニュー）の下には隠れる
        let area = window.insert_hitbox(bounds, HitboxBehavior::Normal);
        let (_, max, _) = layout.source.metrics(bounds);
        // バーの帯は中身より後に置く（中身の右端の上でも、帯を押せばバーが受ける）
        let bar =
            (max > 1.).then(|| window.insert_hitbox(bar_bounds(bounds), HitboxBehavior::Normal));
        Prepaint { area, bar }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        layout: &mut Layout,
        prepaint: &mut Prepaint,
        window: &mut Window,
        cx: &mut App,
    ) {
        layout.child.paint(window, cx);
        // スクロールできるようになった・できなくなったら、次の描画で中身の右の場所を空ける・戻す
        let scrollable = prepaint.bar.is_some();
        let r = &layout.reserve;
        if r.on.get() == scrollable {
            r.flips.set(0);
        } else if r.flips.get() < 4 {
            r.on.set(scrollable);
            r.flips.set(r.flips.get() + 1);
            window.refresh();
        }
        let Some(bar) = prepaint.bar.clone() else {
            // つまみをつかんでいる間に中身が縮み、スクロールできなくなった: つかみを終える。
            //   バーが無いとボタンを放したときの受け口を置かないので、つかんだまま残り、
            //   またスクロールできるようになると、マウスを動かしただけでスクロールしていた
            layout.drag.set(None);
            return;
        };
        let source = layout.source.clone();
        let drag = layout.drag.clone();
        let (view, max, offset) = source.metrics(bounds);
        let bar_box = bar.bounds;
        let track_top = bar_box.top() + px(ARROW_H);
        let track = (f32::from(bar_box.size.height) - 2. * ARROW_H).max(0.);
        // 本文の一覧をつかんでいる間は、つかんだときの見積もりで描く（Grip）。中身の本当の長さを使う欄は、今までどおり今の長さで
        let list = matches!(source, Source::List(_));
        let (top, h) = match drag.get() {
            Some(g) if list => g.thumb(),
            _ => thumb(track, view, max, offset, MIN_THUMB),
        };
        let thumb_box = Bounds::new(
            point(
                bar_box.left() + px(MID_X - THUMB_W / 2.),
                track_top + px(top),
            ),
            size(px(THUMB_W), px(h)),
        );
        let hovered = prepaint.area.is_hovered(window) || bar.is_hovered(window);
        let dragging = drag.get().is_some();
        if hovered || dragging {
            let color = bar_color(self.base);
            window.paint_quad(gpui::fill(thumb_box, color).corner_radii(px(THUMB_W / 2.)));
            paint_arrow(window, bar_box, true, color);
            paint_arrow(window, bar_box, false, color);
        }
        window.set_cursor_style(CursorStyle::Arrow, &bar);

        // 乗せた・離したときに描き直す（GPUI はマウスを動かしただけでは描き直さない）
        let area = prepaint.area.clone();
        window.on_mouse_event({
            let (drag, source, bar) = (drag.clone(), source.clone(), bar.clone());
            move |e: &MouseMoveEvent, phase, window, _| {
                if phase != DispatchPhase::Bubble {
                    return;
                }
                if let Some(mut g) = drag.get() {
                    let y = f32::from(e.position.y);
                    match &source {
                        Source::List(l) => {
                            g.drag(y);
                            list_drag(l, &g);
                            drag.set(Some(g));
                        }
                        Source::Handle(_) => {
                            source.set(drag_offset(g.start, y - g.y0, track, h, max));
                        }
                    }
                    window.refresh();
                } else if area.is_hovered(window) || bar.is_hovered(window) {
                    if !hovered {
                        window.refresh();
                    }
                } else if hovered {
                    window.refresh();
                }
            }
        });
        window.on_mouse_event({
            let (drag, source) = (drag.clone(), source.clone());
            move |e: &MouseDownEvent, phase, window, cx| {
                if phase != DispatchPhase::Bubble
                    || e.button != MouseButton::Left
                    || !bar.is_hovered(window)
                {
                    return;
                }
                cx.stop_propagation();
                let y = e.position.y;
                if thumb_box.contains(&e.position) {
                    let row = match &source {
                        Source::List(l) => list_row(l),
                        Source::Handle(_) => None,
                    };
                    drag.set(Some(Grip::new(f32::from(y), offset, track, h, max, row)));
                } else if y < track_top {
                    source.set((offset - ARROW_STEP).max(0.));
                } else if y >= track_top + px(track) {
                    source.set((offset + ARROW_STEP).min(max));
                } else if y < thumb_box.top() {
                    source.set((offset - view * PAGE_FRACTION).max(0.));
                } else {
                    source.set((offset + view * PAGE_FRACTION).min(max));
                }
                window.refresh();
            }
        });
        window.on_mouse_event(move |_: &MouseUpEvent, phase, window, _| {
            if phase != DispatchPhase::Bubble || drag.get().is_none() {
                return;
            }
            drag.set(None);
            window.refresh();
        });
    }
}

/// メモの紙（題・タグ欄・本文）。Electron 版は題も本文と一緒にスクロールする欄（.e-scroll）なので、バーとその場所は紙全体に取り、
/// つまみの比は本文の行の一覧から求める。窓枠の形は枠の線の上の印（app/panes.rs の scroll_mark。shapes.css 156〜171 行）なので包まない
pub fn page(page: gpui::Div, editor: &gpui::Entity<crate::editor::Editor>, cx: &App) -> AnyElement {
    if crate::shape::current().pane_frame {
        return page.into_any_element();
    }
    let list = editor.read(cx).list_state();
    scroll_list("page-sb", page, list, Base::Main).into_any_element()
}

/// バーの帯（欄の右端の幅 10px）
fn bar_bounds(bounds: Bounds<Pixels>) -> Bounds<Pixels> {
    Bounds::new(
        point(bounds.right() - px(BAR_W), bounds.top()),
        size(px(BAR_W), bounds.size.height),
    )
}

/// 上下の矢印の場所の、小さな三角（幅 7px・高さ 4px。Electron 版を拡大して測った）
fn paint_arrow(window: &mut Window, bar: Bounds<Pixels>, up: bool, color: gpui::Rgba) {
    let cx = bar.left() + px(MID_X);
    let cy = if up {
        bar.top() + px(ARROW_H / 2.)
    } else {
        bar.bottom() - px(ARROW_H / 2.)
    };
    let (w, h) = (px(3.6), px(2.));
    let (tip, base) = if up {
        (cy - h, cy + h)
    } else {
        (cy + h, cy - h)
    };
    let mut b = gpui::PathBuilder::fill();
    b.move_to(point(cx, tip));
    b.line_to(point(cx + w, base));
    b.line_to(point(cx - w, base));
    b.close();
    if let Ok(path) = b.build() {
        window.paint_path(path, color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thumb_follows_scroll() {
        // 全体が溝の 2 倍: つまみは溝の半分、末尾までスクロールすると下の端にそろう
        assert_eq!(thumb(400., 400., 400., 0., MIN_THUMB), (0., 200.));
        assert_eq!(thumb(400., 400., 400., 200., MIN_THUMB), (100., 200.));
        assert_eq!(thumb(400., 400., 400., 400., MIN_THUMB), (200., 200.));
    }

    #[test]
    fn thumb_keeps_min_length() {
        assert_eq!(
            thumb(400., 400., 100_000., 100_000., MIN_THUMB),
            (400. - MIN_THUMB, MIN_THUMB)
        );
        // スクロールできないとき（0 で割らない）
        assert_eq!(thumb(400., 400., 0., 0., MIN_THUMB), (0., 400.));
    }

    #[test]
    fn drag_scrolls_by_ratio() {
        // 溝 400・つまみ 200・スクロールできる長さ 400: つまみを 1px 動かすと 2px スクロールする
        assert_eq!(drag_offset(0., 50., 400., 200., 400.), 100.);
        assert_eq!(drag_offset(300., 500., 400., 200., 400.), 400.);
        assert_eq!(drag_offset(100., -500., 400., 200., 400.), 0.);
    }

    #[test]
    fn bar_sits_on_right_edge() {
        let b = bar_bounds(Bounds::new(
            point(px(10.), px(20.)),
            size(px(200.), px(300.)),
        ));
        assert_eq!(b.left(), px(210. - BAR_W));
        assert_eq!(b.size.height, px(300.));
    }

    /// スクロールできる欄だけ、中身の右の余白にバーの幅を足す（Electron 版は、スクロールできる欄だけバーの分だけ狭くなる）
    #[test]
    fn reserve_adds_bar_width_to_right_padding() {
        use gpui::{AbsoluteLength as A, DefiniteLength as D, Styled};
        let pr = |mut d: gpui::Div| d.style().padding.right;
        assert_eq!(pr(reserve_right(gpui::div(), false)), None);
        assert_eq!(
            pr(reserve_right(gpui::div(), true)),
            Some(D::Absolute(A::Pixels(px(BAR_W))))
        );
        assert_eq!(
            pr(reserve_right(gpui::div().pr(px(8.)), true)),
            Some(D::Absolute(A::Pixels(px(8. + BAR_W))))
        );
    }

    /// 位置は「行の番号 ＋ 行の中の割合」で数える。行の中の割合は、その行の本当の高さで割る（高い行でも 1 行を超えない。
    /// 本当の高さで割らないと、行の境目で位置が戻った）。高さが分からない行は 1 行の高さで割る
    #[test]
    fn row_position_counts_rows_and_fraction() {
        let rows = Rows { row: 20., end: 90. };
        assert_eq!(rows.at(30, 5., Some(20.)), 30.25);
        // 200px の段落の真ん中
        assert_eq!(rows.at(30, 100., Some(200.)), 30.5);
        // 行より先の量は、行の終わりで止める（次の行の頭より先にならない）
        assert_eq!(rows.at(30, 500., Some(200.)), 31.);
        assert_eq!(rows.at(30, 5., None), 30.25);
        assert_eq!(rows.at(30, 5., Some(0.)), 30.);
    }

    /// いちばん下までスクロールしたときの上の端は、下の行から見えている高さを埋める所（行の単位）
    #[test]
    fn last_top_fills_view_from_the_bottom() {
        // 10 行・下の 2 行が 100px、ほかは 20px。見えている高さ 250: 下の 2 行（200）と 7・6 行目（40）と、5 行目の下の 10px で
        //   埋まる。上の端は 5 行目の真ん中
        let h = below_of(&[20., 20., 20., 20., 20., 20., 20., 20., 100., 100.]);
        assert_eq!(last_top(10, 250., &h), 5.5);
        // ちょうど行の境目
        assert_eq!(last_top(10, 200., &h), 8.);
        // 全部の行でも埋まらない（スクロールしない）
        assert_eq!(last_top(10, 1_000., &h), 0.);
        // 高さ 0 の行（畳んだ行）は飛ばす: 下の 20px の行で埋まればその行、埋まらなければ 0 の行を越えた先の行
        let z = below_of(&[20., 20., 0., 0., 0., 20.]);
        assert_eq!(last_top(6, 20., &z), 5.);
        assert_eq!(last_top(6, 30., &z), 1.5);
    }

    /// 二分探しの答えは、下から 1 行ずつなめていた形（直す前の last_top）と同じ。高さ 0 の行が交じる無作為の並びと、
    /// 初めて描く前の view = 0 で比べる
    #[test]
    fn last_top_matches_walking_from_the_bottom() {
        fn walk(count: usize, view: f32, below: impl Fn(usize) -> f32) -> f32 {
            for ix in (0..count).rev() {
                let (b, h) = (below(ix), below(ix) - below(ix + 1));
                if b >= view && h > 0. {
                    return ix as f32 + (b - view) / h;
                }
            }
            0.
        }
        let mut seed = 12_345_u32;
        let mut rand = |n: u32| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (seed >> 16) % n
        };
        for _ in 0..500 {
            let count = rand(40) as usize;
            // 半分ほどを高さ 0 に、残りを 1〜120px に
            let h: Vec<f32> = (0..count)
                .map(|_| {
                    if rand(2) == 0 {
                        0.
                    } else {
                        (1 + rand(120)) as f32
                    }
                })
                .collect();
            let below = below_of(&h);
            for view in [0., 1., 20., 57.5, 250., 1_000.] {
                assert_eq!(
                    last_top(count, view, &below),
                    walk(count, view, &below),
                    "高さ {h:?}・見えている高さ {view}"
                );
            }
        }
    }

    /// 行の高さの並びから、ix 行目から終わりまでの高さを返す関数を作る
    fn below_of(h: &[f32]) -> impl Fn(usize) -> f32 + '_ {
        move |ix| h[ix.min(h.len())..].iter().sum()
    }

    /// 高さ 0 の行（畳んだコールアウトの中）が末尾に何万行続いても、高さを引く回数は行の数に比例しない。last_top は
    /// 描くたびに呼ぶので、下から 1 行ずつなめると、畳んだ 2 万行のコールアウトで終わるメモの 1 コマが 30ms → 45ms に遅れた（R216）
    #[test]
    fn last_top_does_not_walk_every_row() {
        // 1,000 行が 20px、その後ろに高さ 0 の行が 100,000 行。見えている高さ 400 は、980〜999 行目の 20 行で埋まる
        let calls = std::cell::Cell::new(0_usize);
        let below = |ix: usize| {
            calls.set(calls.get() + 1);
            1_000_usize.saturating_sub(ix) as f32 * 20.
        };
        assert_eq!(last_top(101_000, 400., below), 980.);
        assert!(
            calls.get() <= 64,
            "高さを {} 回引いた（行の数に比例している）",
            calls.get()
        );
    }

    /// つかんでいる間は、つかんだときの見積もりで動かし、つまみはマウスに付いてくる（R216）
    #[test]
    fn grip_keeps_estimate_while_dragging() {
        // 溝 400・つまみ 200・スクロールできる長さ 400 で、y=100 をつかんだ
        let mut g = Grip::new(100., 0., 400., 200., 400., Some(20.));
        assert_eq!(g.thumb(), (0., 200.));
        assert_eq!(g.drag(150.), 100.);
        assert_eq!(g.thumb(), (50., 200.));
        // 溝の端の先まで動かしても、端で止まる
        assert_eq!(g.drag(1_000.), 400.);
        assert_eq!(g.thumb(), (200., 200.));
        assert_eq!(g.drag(-1_000.), 0.);
        assert_eq!(g.thumb(), (0., 200.));
    }

    /// 本文の一覧は、つかんだときの 1 行の高さで行の番号に直し、下の端では見積もりによらず本当の終わりへ送る。
    /// まだ測っていない行は、行の頭へ送る（見積もりの高さで行の中へ送ると、本当は低い行では先の行まで送り、次の行の頭で戻った）
    #[test]
    fn list_drag_uses_grip_row_and_reaches_end() {
        let l = ListState::new(100, gpui::ListAlignment::Top, px(0.));
        let mut g = Grip::new(0., 0., 400., 200., 1_000., Some(20.));
        g.drag(81.); // 81 × 1000 ÷ 200 = 405 → 20.25 行
        list_drag(&l, &g);
        let top = l.logical_scroll_top();
        assert_eq!((top.item_ix, top.offset_in_item), (20, px(0.)));
        g.drag(500.);
        list_drag(&l, &g);
        assert_eq!(l.logical_scroll_top().item_ix, 100);
        g.drag(-500.);
        list_drag(&l, &g);
        let top = l.logical_scroll_top();
        assert_eq!((top.item_ix, top.offset_in_item), (0, px(0.)));
    }

    /// 描くと高さ 0 になる行（ListState::set_skipped）は位置に数えず、数える行の k 番目の項目へ送る（R216。前は高さ 0 の行も
    /// 1 行に数えていて、図・畳んだ行の上でつまみを動かしても本文が止まった）
    #[test]
    fn list_drag_skips_rows_that_draw_empty() {
        let l = ListState::new(100, gpui::ListAlignment::Top, px(0.));
        l.set_skipped(vec![10..30, 50..51]);
        assert_eq!(
            [0, 10, 20, 30, 50, 51, 100].map(|ix| l.skipped_before(ix)),
            [0, 0, 10, 20, 20, 21, 21]
        );
        let mut g = Grip::new(0., 0., 400., 200., 1_000., Some(20.));
        // 60 × 1000 ÷ 200 = 300 → 15 行: 項目 0〜9 の 10 行と、30〜34 の 5 行の次の項目 35
        g.drag(60.);
        list_drag(&l, &g);
        assert_eq!(l.logical_scroll_top().item_ix, 35);
        // 30 行: 0〜9 と 30〜49 の 30 行の次。50 は数えないので 51
        g.drag(120.);
        list_drag(&l, &g);
        assert_eq!(l.logical_scroll_top().item_ix, 51);
    }

    /// スクロールできる欄（overflow_y_scroll）を作るファイルは、どれもこの部品で包んでいる（バーの無い欄を増やさない）。
    /// 1 つのファイルの中で、包む呼び出しの数が欄の数より少なければ落ちる
    #[test]
    fn every_scroll_area_has_scrollbars() {
        let src = std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/src"));
        let pat = ["overflow_y", "_scroll()"].concat();
        let mut missing = Vec::new();
        let mut dirs = vec![src];
        while let Some(dir) = dirs.pop() {
            for entry in std::fs::read_dir(&dir).expect("src を読める") {
                let path = entry.expect("項目を読める").path();
                if path.is_dir() {
                    dirs.push(path);
                    continue;
                }
                if path.extension().is_none_or(|e| e != "rs") || path.ends_with("scrollbar.rs") {
                    continue;
                }
                let text = std::fs::read_to_string(&path).expect("読める");
                let areas = text.matches(&pat).count();
                let wrapped = text.matches("scrollbar::scroll_").count();
                if wrapped < areas {
                    missing.push(format!("{}（欄 {areas}・包む {wrapped}）", path.display()));
                }
            }
        }
        assert!(
            missing.is_empty(),
            "スクロールできる欄を scrollbar::scroll_y などで包む: {missing:#?}"
        );
    }
}
