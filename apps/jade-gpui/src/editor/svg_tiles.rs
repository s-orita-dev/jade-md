//! 画像のタブ・拡大表示の SVG を、2 枚の絵で描く（R85 と、画像のタブのメモリ）。
//!
//! 元は、図の 2 倍（1 辺 16384・64M 画素まで）の画素を 1 枚作り、それを伸ばして描いていた。PlantUML の 9680×1820 の図を
//! 画像のタブで開くと Private が約 +590 MB になり（受け取った図 5 つで +1,340 MB）、拡大するとぼやけた。
//! Electron 版（Chromium）は、拡大するたびに図形から描き直す。ここでは:
//! - 粗い絵: 図の全体を、窓に収めた大きさ × 画面の倍率で画素にしたもの（下限は BASE_BUDGET 画素。図の 2 倍は超えない）。
//!   開いたとき・枠の大きさが落ち着いたときに作る。動かしている間と、細かい絵ができるまでの下敷き
//! - 細かい絵: 粗い絵より大きく見えている（拡大している）ときだけ、見えている範囲に余白（MARGIN）を付けた範囲を、
//!   今の倍率 × 画面の倍率で画素にしたもの。倍率と位置が SETTLE の間変わらなくなってから作る。動かしている間は、
//!   作ったときの図の上の範囲に貼ったまま動かす（ずらしは揃い、拡大縮小は伸びる）
//! - 画素にするのは、いつも裏のスレッドで、1 つずつ。木（解いた図形）は 1 度だけ読み、使い回す
//! - 描いていない（見えていないタブの）細かい絵と図形の木は、DROP_AFTER の後に捨てる。粗い絵は、タブを閉じるまで持つ
//!   （切り替えて戻ったときに、すぐ出すため。粗い絵は 1 枚 16 MB まで）
//! - 捨てる・閉じるときは、GPU のテクスチャも外す（release）

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{App, AppContext as _, Context, Entity, RenderImage, Window};
use resvg::usvg;

/// 倍率・位置・枠が変わってから、絵を作り直し始めるまでの間。ホイールの刻みの間（数十 ms）より長く、等倍・全体表示に
/// 切り替えた後の粗い絵が見える時間が短いように（作るのに 35〜60ms。tools/bench-svg）。サイドバーの開閉の動きの間は、
/// 毎コマ枠が変わるので、動き終わるまで作らない
const SETTLE: Duration = Duration::from_millis(100);
/// 粗い絵の画素の下限（400 万画素 = BGRA で 16 MB）。とても長い図（19280×940 を幅 900 に収めると 900×44）でも、
/// 拡大の途中で字が読めるように
const BASE_BUDGET: f32 = 4_000_000.;
/// 細かい絵の画素の上限（800 万画素 = 32 MB）。余白を 0 にしても超える（4K の窓・画面の倍率が大きい）ときは、倍率を下げて守る
const DETAIL_MAX: f32 = 8_000_000.;
/// 細かい絵の、見えている範囲の外に付ける余白（枠の幅・高さに対する割合。少し動かしただけで端に粗い絵が見えないように）
const MARGIN: f32 = 0.25;
/// 見えていないタブの小さい絵の画素の上限（100 万画素 = 4 MB。窓 1280×800 の枠に収めた絵は 100 万画素に届かないので、
/// 全体表示のまま戻ればくっきり見える）。タブを 10 開くと、粗い絵（16 MB）のままでは CPU と GPU で
/// 1 つ 32 MB ずつ持ち、+426 MB になった（tools/bench-svg/peak-jade.mjs）
pub(super) const THUMB_MAX: f32 = 1_000_000.;
/// 描いていない（見えていないタブの）細かい絵と図形の木を捨てるまでの間。戻ったときは、粗い絵を出しながら読み直す
/// （木は 10〜20ms、細かい絵は 35〜60ms）ので、短くてよい
pub(super) const DROP_AFTER: Duration = Duration::from_secs(5);
/// 倍率がこれより大きく飛んだ（等倍・全体・ダブルクリック）ときは、落ち着くのを待たずに作る。ホイール・ボタンの 1 刻み
/// （pan_zoom.rs の WHEEL_STEP）より大きい
const JUMP: f32 = 1.5;

/// 1 枚の絵
#[derive(Clone)]
pub struct Tile {
    pub image: Arc<RenderImage>,
    /// 図の上の範囲（図の単位。x, y, 幅, 高さ）
    pub rect: [f32; 4],
    /// 図の 1 単位あたりの画素
    pub scale: f32,
}

/// 作る絵
enum Job {
    Base(f32),
    Detail([f32; 4], f32),
}

/// 今の見え方（拡大表示・画像のタブの PanZoom から）
#[derive(Clone, Copy, PartialEq)]
pub struct View {
    /// 図の大きさ（図の単位）
    pub natural: (f32, f32),
    /// 枠の大きさ（論理ピクセル）
    pub stage: (f32, f32),
    pub scale: f32,
    pub x: f32,
    pub y: f32,
    /// 画面の倍率
    pub window_scale: f32,
}

/// 1 つの SVG の 2 枚の絵と、解いた図形
struct Svg {
    path: PathBuf,
    tree: Option<Arc<usvg::Tree>>,
    parsing: bool,
    failed: bool,
    base: Option<Tile>,
    detail: Option<Tile>,
    busy: bool,
    /// 粗い絵を小さい絵に縮めている（watch_idle）
    shrinking: bool,
    /// 作るたびに変わる番号（裏で作った物が、閉じた・作り直した後の図に紛れ込まないように）
    id: u64,
    /// 見え方が最後に変わった時刻と、その見え方
    last_view: Option<(View, Instant)>,
    /// 見直しを頼んだ見え方（同じ見え方で何度も頼まない）
    asked: Option<View>,
    seen: Seen,
}

/// 編集欄ごとの入れ物（拡大表示・画像のタブは、1 つの編集欄に 1 つ）。無くなったら（編集欄を閉じた）、絵を捨てる
#[derive(Default)]
pub struct SvgTiles {
    svg: Option<Svg>,
    next_id: u64,
}

impl SvgTiles {
    pub fn new(cx: &mut App) -> Entity<Self> {
        let e = cx.new(|_| SvgTiles::default());
        cx.observe_release(&e, |tiles, cx| tiles.clear(cx)).detach();
        e
    }

    /// 絵を捨てる（拡大表示を閉じた・ファイルが書き換わった）
    pub fn clear(&mut self, cx: &mut App) {
        if let Some(svg) = self.svg.take() {
            for tile in [svg.base, svg.detail].into_iter().flatten() {
                release(tile.image, cx);
            }
        }
    }

    /// `path` の SVG を、今の見え方 `view` で描くための絵（粗い絵, 細かい絵）。足りない絵は、裏のスレッドで作り始める
    pub fn frame(
        &mut self,
        path: &Path,
        view: View,
        held: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Option<Tile>, Option<Tile>) {
        if self.svg.as_ref().is_none_or(|s| s.path != path) {
            self.clear(cx);
            let id = self.next_id;
            self.next_id += 1;
            watch_idle(id, cx);
            self.svg = Some(Svg {
                id,
                path: path.to_path_buf(),
                tree: None,
                parsing: false,
                failed: false,
                base: None,
                detail: None,
                busy: false,
                shrinking: false,
                last_view: None,
                asked: None,
                seen: Seen::default(),
            });
        }
        let now = Instant::now();
        let redraw = window.current_view();
        let weak = cx.entity().downgrade();
        let svg = self.svg.as_mut().expect("今作った");
        svg.seen.drawn(redraw);
        if svg.last_view.is_none_or(|(v, _)| v != view) {
            // 大きく飛んだときは、落ち着いたものとして、すぐ作る（粗い絵が見える間を短く）
            let jump = svg.last_view.is_some_and(|(v, _)| {
                !(1. / JUMP..=JUMP).contains(&(view.scale / v.scale.max(f32::MIN_POSITIVE)))
            });
            let at = if jump {
                now.checked_sub(SETTLE).unwrap_or(now)
            } else {
                now
            };
            svg.last_view = Some((view, at));
        }
        let since = svg.last_view.map_or(now, |(_, at)| at);
        // 押したまま動かしている間は作らない（離してから。動かすたびに作り直して、絵を一時に 2 枚ずつ持たないように）
        let settled = !held && now.duration_since(since) >= SETTLE;

        // 図形を読む（1 度だけ）
        if svg.tree.is_none() && !svg.parsing && !svg.failed {
            svg.parsing = true;
            let id = svg.id;
            let read = svg.path.clone();
            let task = cx.background_executor().spawn(async move { parse(&read) });
            let weak = weak.clone();
            window
                .spawn(cx, async move |cx| {
                    let tree = task.await;
                    let _ = weak.update(cx, |t, _| {
                        if let Some(svg) = t.svg.as_mut().filter(|s| s.id == id) {
                            svg.parsing = false;
                            match tree {
                                Some(tree) => svg.tree = Some(tree),
                                None => svg.failed = true,
                            }
                        }
                    });
                    cx.on_next_frame(move |_, cx| cx.notify(redraw));
                })
                .detach();
        }

        // 作るのに失敗した図は、作り直さない（描くたびに失敗し直さない）
        if let (Some(tree), false, false) = (svg.tree.clone(), svg.busy, svg.failed) {
            let job = next_job(svg, view, settled);
            match job {
                Some(job) => {
                    svg.busy = true;
                    let id = svg.id;
                    let task = cx
                        .background_executor()
                        .spawn(async move { render(&tree, &job).map(|t| (job, t)) });
                    window
                        .spawn(cx, async move |cx| {
                            let done = task.await;
                            let _ = weak.update(cx, |t, cx| {
                                let Some(svg) = t.svg.as_mut().filter(|s| s.id == id) else {
                                    // 作っている間に閉じた・別の図に替わった
                                    if let Some((_, tile)) = done {
                                        release(tile.image, cx);
                                    }
                                    return;
                                };
                                svg.busy = false;
                                let old = match done {
                                    Some((Job::Base(_), tile)) => svg.base.replace(tile),
                                    Some((Job::Detail(..), tile)) => svg.detail.replace(tile),
                                    None => {
                                        svg.failed = true;
                                        None
                                    }
                                };
                                if let Some(old) = old {
                                    release(old.image, cx);
                                }
                            });
                            cx.on_next_frame(move |_, cx| cx.notify(redraw));
                        })
                        .detach();
                }
                None if !settled && svg.asked != Some(view) => {
                    // 落ち着いたら、もう一度描いて見直す
                    svg.asked = Some(view);
                    let wait = SETTLE.saturating_sub(now.duration_since(since));
                    window
                        .spawn(cx, async move |cx| {
                            cx.background_executor().timer(wait).await;
                            cx.on_next_frame(move |_, cx| cx.notify(redraw));
                        })
                        .detach();
                }
                None => {}
            }
        }
        // 細かい絵が要らなくなった（全体表示に戻した）ら捨てる
        if svg.base.is_some()
            && svg.detail.is_some()
            && !needs_detail(svg.base.as_ref(), view)
            && settled
            && let Some(old) = svg.detail.take()
        {
            release(old.image, cx);
        }
        (svg.base.clone(), svg.detail.clone())
    }
}

/// 画像を、GPU のテクスチャごと捨てる。いま描いている窓は `App::drop_image` の None では外れない（窓を借りている間は、
/// 窓の一覧に無い）ので、窓を借りていない所（出来事の後始末）まで遅らせる。拡大表示を閉じる操作は、窓の出来事の中で呼ばれる
pub(super) fn release(image: Arc<RenderImage>, cx: &mut App) {
    cx.defer(move |cx| cx.drop_image(image, None));
}

/// 画像のタブ・拡大表示の絵が、見えていないか（ほかのタブの裏か）。描いたときに drawn を呼び、見張りから hidden で尋ねる
#[derive(Default)]
pub(super) struct Seen {
    drawn_at: Option<Instant>,
    /// E2E の記録（svg_shrinks）: 最後に描いた時刻と、描き直しを頼んだ時刻（アプリの中の時計。マイクロ秒）
    drawn_us: u64,
    probe_us: u64,
    /// 描いている編集欄（見えているかを確かめるために、描き直しを頼む先）
    view: Option<gpui::EntityId>,
    /// 描き直しを頼んだ後、まだ描かれていない
    probed: bool,
}

impl Seen {
    pub(super) fn drawn(&mut self, view: gpui::EntityId) {
        self.drawn_at = Some(Instant::now());
        self.drawn_us = gpui::e2e_now_us();
        self.view = Some(view);
        self.probed = false;
    }

    /// DROP_AFTER の間描かれていない
    pub(super) fn idle(&self) -> bool {
        self.drawn_at.is_none_or(|at| at.elapsed() >= DROP_AFTER)
    }

    /// 見えていないか。窓は、何も変わらなければ描き直さないので、描かれていないだけでは「見えていない」と言えない（見えて
    /// いるタブを眺めている間に絵を捨てると、次に描いたときにぼやける）。描き直しを 1 度頼み、それでも描かれなければ
    /// 見えていない（ほかのタブの裏）とみなす
    pub(super) fn hidden(&mut self, cx: &mut App) -> bool {
        if !self.idle() {
            return false;
        }
        if !self.probed {
            self.probed = true;
            self.probe_us = gpui::e2e_now_us();
            if let Some(view) = self.view {
                App::notify(cx, view);
            }
            return false;
        }
        true
    }
}

/// 描かれなくなった図（見えていないタブ）を見張る: DROP_AFTER の間描いていなければ、細かい絵と図形の木を捨てる
/// （木は読み直せば 10〜20ms で戻る。粗い絵は、タブに戻ったときにすぐ出すため持つ）。図を閉じた・替えたら見張りをやめる
fn watch_idle(id: u64, cx: &mut Context<SvgTiles>) {
    cx.spawn(async move |this, cx| {
        loop {
            cx.background_executor().timer(DROP_AFTER / 2).await;
            let alive = this.update(cx, |t, cx| {
                let Some(svg) = t.svg.as_mut().filter(|s| s.id == id) else {
                    return false;
                };
                if svg.seen.hidden(cx) {
                    if let Some(old) = svg.detail.take() {
                        release(old.image, cx);
                    }
                    svg.tree = None;
                    shrink_base(svg, cx);
                }
                true
            });
            if !alive.unwrap_or(false) {
                break;
            }
        }
    })
    .detach();
}

/// 描かれなくなった図の粗い絵を、窓に収めた大きさ（THUMB_MAX 画素まで）に縮めて持ち替える。今の画素から裏のスレッドで
/// 縮めるので、図形の木は要らない。戻ったときは、この小さい絵を出しながら粗い絵を作り直す（next_job が倍率の違いを見る）。
/// 縮める間に描かれたら、持ち替えない
fn shrink_base(svg: &mut Svg, cx: &mut Context<SvgTiles>) {
    let (Some(base), Some((view, _)), false) = (svg.base.clone(), svg.last_view, svg.shrinking)
    else {
        return;
    };
    let (nw, nh) = (view.natural.0.max(1.), view.natural.1.max(1.));
    let fit = (view.stage.0 / nw).min(view.stage.1 / nh).min(1.) * view.window_scale;
    let scale = fit.min((THUMB_MAX / (nw * nh)).sqrt());
    if scale >= base.scale * 0.9 {
        return;
    }
    svg.shrinking = true;
    let id = svg.id;
    let (drawn_us, probe_us, start_us) = (svg.seen.drawn_us, svg.seen.probe_us, gpui::e2e_now_us());
    let task = cx
        .background_executor()
        .spawn(async move { shrink(&base, scale) });
    cx.spawn(async move |this, cx| {
        let small = task.await;
        let _ = this.update(cx, |t, cx| {
            let svg = t.svg.as_mut().filter(|s| s.id == id);
            match (svg, small) {
                (Some(svg), Some(small)) if svg.seen.idle() => {
                    svg.shrinking = false;
                    if let Some(old) = svg.base.replace(small) {
                        release(old.image, cx);
                    }
                    note_shrink([id, drawn_us, probe_us, start_us, gpui::e2e_now_us()]);
                }
                (svg, small) => {
                    if let Some(svg) = svg {
                        svg.shrinking = false;
                    }
                    if let Some(small) = small {
                        release(small.image, cx);
                    }
                }
            }
        });
    })
    .detach();
}

/// E2E の記録: 見えていないタブの粗い絵を、小さい絵に持ち替え終えた時の [図の番号, 最後に描いた時刻, 描き直しを頼んだ時刻,
/// 縮め始めた時刻, 持ち替え終えた時刻]（アプリの中の時計。マイクロ秒）。E2E でなければ何もしない
static SHRINK_LOG: std::sync::Mutex<Vec<[u64; 5]>> = std::sync::Mutex::new(Vec::new());

fn note_shrink(entry: [u64; 5]) {
    if gpui::e2e_enabled()
        && let Ok(mut log) = SHRINK_LOG.lock()
    {
        log.push(entry);
    }
}

/// E2E の状態の出口: 持ち替えの記録（note_shrink）
pub fn e2e_svg_shrinks() -> Vec<[u64; 5]> {
    SHRINK_LOG.lock().map(|l| l.clone()).unwrap_or_default()
}

/// 絵を、図の 1 単位あたり scale 画素に縮める（裏のスレッドで）。画素は GPUI の BGRA のまま（4 つの値を同じに扱う）
fn shrink(tile: &Tile, scale: f32) -> Option<Tile> {
    Some(Tile {
        image: shrink_image(&tile.image, scale / tile.scale)?,
        rect: tile.rect,
        scale,
    })
}

/// 画像を k 倍に縮める（裏のスレッドで。写真のタブも使う。scaled_images.rs）。画素は GPUI の BGRA のまま（4 つの値を同じに扱う）
pub(super) fn shrink_image(image: &RenderImage, k: f32) -> Option<Arc<RenderImage>> {
    let size = image.size(0);
    let (w, h) = (size.width.0 as u32, size.height.0 as u32);
    let src = image::RgbaImage::from_raw(w, h, image.as_bytes(0)?.to_vec())?;
    let (tw, th) = (
        ((w as f32 * k).ceil() as u32).max(1),
        ((h as f32 * k).ceil() as u32).max(1),
    );
    let small = image::imageops::resize(&src, tw, th, image::imageops::FilterType::Triangle);
    Some(Arc::new(RenderImage::new([image::Frame::new(small)])))
}

/// 粗い絵の、図の 1 単位あたりの画素: 窓に収めた大きさ × 画面の倍率と、下限（BASE_BUDGET 画素）の大きい方。
/// 図の 2 倍は超えず、GPU のテクスチャの上限に収める
pub(super) fn base_scale(view: &View) -> f32 {
    let (nw, nh) = (view.natural.0.max(1.), view.natural.1.max(1.));
    let fit = (view.stage.0 / nw).min(view.stage.1 / nh).min(1.) * view.window_scale;
    let budget = (BASE_BUDGET / (nw * nh)).sqrt();
    gpui::fit_image_scale(nw, nh, fit.max(budget).min(2.))
}

/// 細かい絵が要るか（今の見え方の画素が、粗い絵より 1 割以上細かい）
fn needs_detail(base: Option<&Tile>, view: View) -> bool {
    base.is_some_and(|b| view.scale * view.window_scale > b.scale * 1.1)
}

/// 次に作る絵。粗い絵が無ければ、すぐ作る。ほかは、見え方が落ち着いてから
fn next_job(svg: &Svg, view: View, settled: bool) -> Option<Job> {
    let want = base_scale(&view);
    let Some(base) = &svg.base else {
        return Some(Job::Base(want));
    };
    if !settled {
        return None;
    }
    let detail = needs_detail(Some(base), view)
        .then(|| detail_rect(&view))
        .flatten()
        .filter(|(rect, scale)| {
            !svg.detail.as_ref().is_some_and(|d| {
                (d.scale / scale - 1.).abs() < 0.02
                    && contains(d.rect, visible(&view).unwrap_or(*rect))
            })
        });
    // 粗い絵が今の枠に合わない（窓の大きさ・画面の倍率が変わった、見えていないタブで小さい絵に持ち替えた）。
    // 拡大しているなら、見えている所の細かい絵を先に作る（戻ったタブがくっきりするまでを短く）
    if !(0.75..=1.5).contains(&(want / base.scale)) {
        return Some(match detail {
            Some((rect, scale)) => Job::Detail(rect, scale),
            None => Job::Base(want),
        });
    }
    detail.map(|(rect, scale)| Job::Detail(rect, scale))
}

/// 見えている範囲（図の単位）。図が枠の外なら None
fn visible(view: &View) -> Option<[f32; 4]> {
    let (w, h) = view.natural;
    let sx = (-view.x / view.scale).max(0.);
    let sy = (-view.y / view.scale).max(0.);
    let ex = ((view.stage.0 - view.x) / view.scale).min(w);
    let ey = ((view.stage.1 - view.y) / view.scale).min(h);
    (ex > sx && ey > sy).then_some([sx, sy, ex - sx, ey - sy])
}

/// 細かい絵の範囲（見えている範囲に余白を付け、図の中に収めたもの）と倍率。画素が DETAIL_MAX を超えるなら、余白を削る
pub(super) fn detail_rect(view: &View) -> Option<([f32; 4], f32)> {
    let [x, y, w, h] = visible(view)?;
    let scale = view.scale * view.window_scale;
    let (nw, nh) = view.natural;
    let mut margin = MARGIN;
    loop {
        let (mx, my) = (w * margin, h * margin);
        let x0 = (x - mx).max(0.);
        let y0 = (y - my).max(0.);
        let x1 = (x + w + mx).min(nw);
        let y1 = (y + h + my).min(nh);
        let rect = [x0, y0, x1 - x0, y1 - y0];
        let pixels = rect[2] * scale * rect[3] * scale;
        let side = gpui::max_image_side() as f32;
        if pixels <= DETAIL_MAX && rect[2] * scale <= side && rect[3] * scale <= side {
            return Some((rect, scale));
        }
        if margin <= 0. {
            // 見えている範囲だけでも上限を超える: 倍率を下げて、画素の数と 1 辺の上限に収める
            let fit = (DETAIL_MAX / pixels)
                .sqrt()
                .min(side / (rect[2] * scale))
                .min(side / (rect[3] * scale));
            return Some((rect, scale * fit.min(1.)));
        }
        margin = (margin - 0.05).max(0.);
    }
}

/// `outer` が `inner` を含むか（図の単位。少しの誤差は許す）
fn contains(outer: [f32; 4], inner: [f32; 4]) -> bool {
    let e = 0.5;
    outer[0] <= inner[0] + e
        && outer[1] <= inner[1] + e
        && outer[0] + outer[2] + e >= inner[0] + inner[2]
        && outer[1] + outer[3] + e >= inner[1] + inner[3]
}

/// SVG のファイルを、図形の木にする（大きさの欠け・root の地は、GPUI の描き方と同じく gpui::svg_with_default_size で補う）
fn parse(path: &Path) -> Option<Arc<usvg::Tree>> {
    let bytes = std::fs::read(path).ok()?;
    let opt = usvg::Options {
        fontdb: gpui::svg_font_db(),
        ..Default::default()
    };
    usvg::Tree::from_data(&gpui::svg_with_default_size(&bytes), &opt)
        .ok()
        .map(Arc::new)
}

/// 絵を作る（裏のスレッドで）。作れなければ None
/// 大きい絵を横の帯に分けて並べて描くときの、帯の数の上限と、分け始める画素の数（細かい絵 1760×1280 は、実物の図で
/// 1 つの糸で約 120ms。止めてから細かい絵が出るまでの間を縮める）
const MAX_BANDS: usize = 4;
const BAND_MIN_PIXELS: u64 = 500_000;

/// 図の rect（図の単位）を、scale 倍で w×h の画素に描く（色に α を掛けた RGBA）。bands 本の糸で横の帯に分けて描く。
/// resvg はフィルター（ぼかし・影）を図の側の大きさで描くので、帯の継ぎ目で切れない（banded_paint_matches_single）
fn paint(
    tree: &usvg::Tree,
    rect: [f32; 4],
    scale: f32,
    w: u32,
    h: u32,
    bands: usize,
) -> Option<Vec<u8>> {
    let mut data = vec![0u8; (w as usize) * (h as usize) * 4];
    let row = w as usize * 4;
    let band_h = (h as usize).div_ceil(bands.max(1));
    let ok = std::thread::scope(|s| {
        let jobs: Vec<_> = data
            .chunks_mut(band_h * row)
            .enumerate()
            .map(|(i, chunk)| {
                s.spawn(move || {
                    let rows = (chunk.len() / row) as u32;
                    let mut pixmap = resvg::tiny_skia::PixmapMut::from_bytes(chunk, w, rows)?;
                    // 帯の変換は、R147 の前（帯ごとに resvg::render）と同じ式で作る（同じ小数の丸めにして、同じ画素にする）
                    let transform = resvg::tiny_skia::Transform::from_row(
                        scale,
                        0.,
                        0.,
                        scale,
                        -rect[0] * scale,
                        -rect[1] * scale - (i * band_h) as f32,
                    );
                    render_culled(tree, transform, &mut pixmap);
                    Some(())
                })
            })
            .collect();
        jobs.into_iter().all(|j| j.join().ok().flatten().is_some())
    });
    ok.then_some(data)
}

/// resvg::render(tree, transform, pixmap) と同じ絵を、速く描く（R147）。resvg は、描く先の 5 倍の範囲に入る物は、見えなくても
/// 描く。字の地の色のフィルター（PlantUML。feFlood＋feComposite）の付いた組は、1 つずつ、描く先の 5 倍までの入れ物に描いて
/// から重ねるので、字の多い図の細かい絵は 1 枚 40〜190ms かかった（compare_whole_and_culled）。
///
/// 作りは「描く先に全く掛からない物を飛ばすだけ」。こちらのコードが決めるのは、飛ばすかどうかだけで、描くのはすべて resvg:
/// - 飛ばすのは、広い側に取った範囲（node_reach。線の太さ・組の描く範囲（フィルターの領域を含む）を、resvg が描くときと同じ
///   変換で写し、2 画素足す）が、描く先に全く掛からない物
/// - 隔てない組（不透明度・切り抜き・マスク・フィルター・重ね方の無い組）は、resvg（render_group）と同じく、組の変換を足して
///   中の物を順に見る
/// - それ以外の物は、resvg::render_node_at（vendor/resvg で足した。resvg::render が中で物ごとに呼ぶ render::render_node を、
///   同じ変換で呼ぶだけ）で描く
///
/// 描く物の手順と変換が resvg::render と同じなので、飛ばしてはいけない物を飛ばさない限り、画素は同じになる。確かめは、前の
/// 描き方（帯ごとに resvg::render）と画素で比べる単体テスト（same_as_whole_render_*。許しは 0 画素）。
/// resvg（vendor/resvg に写した 0.45.1。apps/jade-gpui の Cargo.toml で =0.45.1 に固定）・usvg・tiny-skia の版を上げたときも、
/// このテストが描き方のずれを止める（vendor/resvg/JADE.md）
fn render_culled(
    tree: &usvg::Tree,
    transform: resvg::tiny_skia::Transform,
    pixmap: &mut resvg::tiny_skia::PixmapMut,
) {
    let (w, h) = (pixmap.width() as f32, pixmap.height() as f32);
    cull_nodes(tree.root(), transform, [0., 0., w, h], pixmap);
}

/// 物が描く画素の、広い側に取った範囲（描く先の画素）。`at` は物の親までの変換（resvg が物を描くときに渡すのと同じ）。
/// usvg の abs_* の範囲は使わない: Path の abs_layer_bounding_box は線の太さを含まず、use で回した組では、回す前の向きの
/// 範囲になっていた（2026-12-02 のレビュー）。resvg が描くときに使う、物の側の範囲（線の太さを含む範囲と、組の描く範囲。
/// 組ではフィルターの領域を含む）を、resvg と同じ変換で写す。矢印の印は、usvg が別の物にするので、それぞれで見る
fn node_reach(
    node: &usvg::Node,
    at: resvg::tiny_skia::Transform,
) -> Option<resvg::tiny_skia::Rect> {
    let union = |a: Option<resvg::tiny_skia::Rect>, b: Option<resvg::tiny_skia::Rect>| match (a, b)
    {
        (Some(a), Some(b)) => resvg::tiny_skia::Rect::from_ltrb(
            a.left().min(b.left()),
            a.top().min(b.top()),
            a.right().max(b.right()),
            a.bottom().max(b.bottom()),
        ),
        _ => None,
    };
    let group = |g: &usvg::Group| {
        let t = at.pre_concat(g.transform());
        union(
            g.stroke_bounding_box().transform(t),
            g.layer_bounding_box().to_rect().transform(t),
        )
    };
    match node {
        usvg::Node::Group(g) => group(g),
        usvg::Node::Path(p) => p.stroke_bounding_box().transform(at),
        // resvg は、字を、形にした組（flattened）として描く
        usvg::Node::Text(t) => group(t.flattened()),
        usvg::Node::Image(i) => i.bounding_box().transform(at),
    }
}

/// 広い側の範囲に 2 画素足し（なめらかにする分と丸め）、描く先 [x, y, w, h] に全く掛からないか。範囲が求まらない物は
/// 掛かるとみなす（描く側に倒す）
fn out_of_canvas(reach: Option<resvg::tiny_skia::Rect>, canvas: [f32; 4]) -> bool {
    const PAD: f32 = 2.;
    let Some(r) = reach else {
        return false;
    };
    r.right() + PAD < canvas[0]
        || r.left() - PAD > canvas[0] + canvas[2]
        || r.bottom() + PAD < canvas[1]
        || r.top() - PAD > canvas[1] + canvas[3]
}

/// `at` は組の中の物に掛ける変換（描く先の画素への変換に、親の組の変換を足した物。resvg が render_nodes に渡すのと同じ）、
/// `canvas` は描く先の画素の範囲 [x, y, w, h]
fn cull_nodes(
    group: &usvg::Group,
    at: resvg::tiny_skia::Transform,
    canvas: [f32; 4],
    pixmap: &mut resvg::tiny_skia::PixmapMut,
) {
    for node in group.children() {
        if out_of_canvas(node_reach(node, at), canvas) {
            continue;
        }
        match node {
            // 隔てない組は、resvg（render_group）と同じく、組の変換を足して中の物を順に描く
            usvg::Node::Group(g) if !g.should_isolate() => {
                cull_nodes(g, at.pre_concat(g.transform()), canvas, pixmap);
            }
            _ => resvg::render_node_at(node, at, pixmap),
        }
    }
}

/// E2E: 図を画素にする前に、この間（ミリ秒）だけ待つ（image-paint.slow_svg_renders。拡大表示・画像のタブの絵が、
/// 出るのが遅れる間を作る。0 なら待たない。E2E のほかでは誰も変えない）
static E2E_SLOW_RENDER_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub fn e2e_slow_svg_renders(ms: u64) {
    E2E_SLOW_RENDER_MS.store(ms, std::sync::atomic::Ordering::Relaxed);
}

fn render(tree: &usvg::Tree, job: &Job) -> Option<Tile> {
    let slow = E2E_SLOW_RENDER_MS.load(std::sync::atomic::Ordering::Relaxed);
    if slow > 0 {
        std::thread::sleep(Duration::from_millis(slow));
    }
    let started = Instant::now();
    let (rect, scale) = match *job {
        Job::Base(scale) => {
            let s = tree.size();
            ([0., 0., s.width(), s.height()], scale)
        }
        Job::Detail(rect, scale) => (rect, scale),
    };
    let w = (rect[2] * scale).ceil().max(1.) as u32;
    let h = (rect[3] * scale).ceil().max(1.) as u32;
    let bands = if (w as u64) * (h as u64) >= BAND_MIN_PIXELS {
        std::thread::available_parallelism().map_or(1, |n| n.get().min(MAX_BANDS))
    } else {
        1
    };
    let Some(pixels) = paint(tree, rect, scale, w, h, bands) else {
        gpui::e2e_note_svg_render(started.elapsed(), w, h, false);
        return None;
    };
    let mut data = image::RgbaImage::from_raw(w, h, pixels)?;
    // resvg の画素は、色に α を掛けた RGBA。GPUI の画像は、掛けない BGRA
    super::scaled_images::unpremultiply(&mut data);
    for px in data.as_chunks_mut::<4>().0 {
        px.swap(0, 2);
    }
    gpui::e2e_note_svg_render(started.elapsed(), w, h, true);
    Some(Tile {
        image: Arc::new(RenderImage::new([image::Frame::new(data)])),
        rect,
        scale,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(natural: (f32, f32), stage: (f32, f32), scale: f32, x: f32, y: f32) -> View {
        View {
            natural,
            stage,
            scale,
            x,
            y,
            window_scale: 1.,
        }
    }

    /// 粗い絵は、窓に収めた大きさと下限の大きい方。図の 2 倍は超えない
    #[test]
    fn base_is_fit_size_with_a_floor() {
        // 9680×1820 を 900×700 に収める倍率は 0.093。下限（400 万画素）は 0.15 で、こちらが勝つ
        let v = view((9680., 1820.), (900., 700.), 0.093, 0., 0.);
        let s = base_scale(&v);
        assert!(
            (s - (4_000_000f32 / (9680. * 1820.)).sqrt()).abs() < 1e-3,
            "{s}"
        );
        // 小さい図は、図の 2 倍まで
        let small = view((300., 150.), (900., 700.), 1., 0., 0.);
        assert_eq!(base_scale(&small), 2.);
        // 画素は 16 MB 前後に収まる
        let px = 9680. * s * 1820. * s;
        assert!(px <= 4_000_001., "{px}");
    }

    /// 細かい絵の範囲は、見えている範囲に余白を付け、図の中に収める
    #[test]
    fn detail_covers_the_visible_part_with_a_margin() {
        // 2000×1000 の図を 8 倍にし、図の (500, 250) を枠の左上に置く（枠 800×600）
        let v = view((2000., 1000.), (800., 600.), 8., -4000., -2000.);
        let (rect, scale) = detail_rect(&v).unwrap();
        assert_eq!(scale, 8.);
        // 見えている範囲は (500, 250) から 100×75。余白は 25%
        assert!(
            (rect[0] - 475.).abs() < 0.01 && (rect[1] - 231.25).abs() < 0.01,
            "{rect:?}"
        );
        assert!(
            (rect[2] - 150.).abs() < 0.01 && (rect[3] - 112.5).abs() < 0.01,
            "{rect:?}"
        );
        assert!(contains(rect, visible(&v).unwrap()));
    }

    /// 細かい絵は、上限（DETAIL_MAX）を超えない（余白を削り、見えている範囲だけでも超えるなら倍率を下げる）
    /// 調べるときだけ: 細かい絵を作る時間を、倍率ごとに、そのままの図とフィルターを外した図で測る（R147）。
    /// JADE_PROFILE_SVG に SVG のパスを渡して回す（図は読むだけ。名前・中身は出さない）:
    ///   JADE_PROFILE_SVG=<パス> cargo test --release -p jade-gpui profile_detail_render -- --ignored --nocapture
    #[test]
    #[ignore]
    fn profile_detail_render() {
        let Ok(path) = std::env::var("JADE_PROFILE_SVG") else {
            return;
        };
        let bytes = std::fs::read(&path).unwrap();
        let opt = || usvg::Options {
            fontdb: gpui::svg_font_db(),
            ..Default::default()
        };
        let text = String::from_utf8_lossy(&bytes).into_owned();
        let filters = text.matches(" filter=\"").count();
        let stripped = regex::Regex::new(r#" filter="[^"]*""#)
            .unwrap()
            .replace_all(&text, "")
            .into_owned();
        let trees = [
            (
                "そのまま",
                usvg::Tree::from_data(&gpui::svg_with_default_size(&bytes), &opt()).unwrap(),
            ),
            (
                "フィルターなし",
                usvg::Tree::from_data(&gpui::svg_with_default_size(stripped.as_bytes()), &opt())
                    .unwrap(),
            ),
        ];
        let (w, h) = (1760u32, 1280u32);
        eprintln!("フィルターの付いた要素 {filters} 個");
        // 32 倍で、図の上の 5×3 の位置の細かい絵（帯 4）の時間の最大
        let (label, tree) = &trees[0];
        let size = tree.size();
        let mut worst = (0u128, 0., 0.);
        for gy in 0..3 {
            for gx in 0..5 {
                let (rw, rh) = (w as f32 / 32., h as f32 / 32.);
                let cx = size.width() * (gx as f32 + 0.5) / 5.;
                let cy = size.height() * (gy as f32 + 0.5) / 3.;
                let rect = [cx - rw / 2., cy - rh / 2., rw, rh];
                let t = Instant::now();
                paint(tree, rect, 32., w, h, 4).unwrap();
                let ms = t.elapsed().as_millis();
                if ms > worst.0 {
                    worst = (ms, gx as f32, gy as f32);
                }
            }
        }
        eprintln!(
            "{label} 32 倍・帯 4・15 の位置の最大: {} ms（{}, {}）",
            worst.0, worst.1, worst.2
        );
        for (label, tree) in &trees {
            let size = tree.size();
            for scale in [1.0f32, 4.0, 32.0] {
                let (rw, rh) = (w as f32 / scale, h as f32 / scale);
                let rect = [(size.width() - rw) / 2., (size.height() - rh) / 2., rw, rh];
                for bands in [1usize, 4] {
                    let t = Instant::now();
                    for _ in 0..3 {
                        paint(tree, rect, scale, w, h, bands).unwrap();
                    }
                    eprintln!(
                        "{label} {scale} 倍・帯 {bands}: {} ms",
                        t.elapsed().as_millis() / 3
                    );
                }
            }
        }
    }

    /// resvg::render の絵 `a` と、render_culled の絵 `b` が同じと言えるか。違う画素（8 より違う）は、全体の 0.5% まで。
    /// 字の地の色の領域は、変換の f32 の丸めで、ちょうど画素の境にある端が 1 画素ずれることがある（地の色の四角の端の 1 行。
    /// resvg に描く先だけ切り出させる形（render_node を見えている所の入れ物に描く）でも、同じ画素の数だけずれた）
    fn assert_close(a: &[u8], b: &[u8], what: &str) {
        let (count, worst) = same_diff(a, b);
        assert!(
            count == 0,
            "{what}: {count} 画素が違う（色の差の最大 {worst}）"
        );
    }

    /// 描く先に掛からない物を描かずに描いても、resvg::render と同じ画素になる（フィルター・不透明度・変換・入れ子の組で）
    #[test]
    fn culled_render_matches_resvg() {
        let items: String = (0..60)
            .map(|i| {
                format!(
                    r##"<g transform="translate({} {})"><rect width="80" height="30" fill="#36c" opacity="0.7"/><text x="4" y="20" font-size="14" filter="url(#f)">項目 {i}</text></g>"##,
                    (i % 10) * 120,
                    (i / 10) * 90
                )
            })
            .collect();
        let svg = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="1200" height="560"><defs><filter id="f" x="0" y="0" width="1" height="1"><feFlood flood-color="#ffe" result="flood"/><feComposite in="SourceGraphic" in2="flood" operator="over"/></filter><filter id="b"><feGaussianBlur stdDeviation="4"/></filter></defs><rect width="1200" height="560" fill="#fff"/><g transform="scale(1.1)"><circle cx="300" cy="200" r="60" fill="#c33" filter="url(#b)"/>{items}<line x1="290" y1="30" x2="290" y2="500" stroke="#181818" stroke-width="1.5"/><line x1="20" y1="260" x2="1100" y2="260" stroke="#181818" stroke-width="1" stroke-dasharray="7 7"/></g></svg>"##
        );
        let opt = usvg::Options {
            fontdb: gpui::svg_font_db(),
            ..Default::default()
        };
        let tree = usvg::Tree::from_data(svg.as_bytes(), &opt).unwrap();
        for (scale, x, y) in [(1.0f32, 0f32, 0f32), (3.0, 250., 120.), (8.0, 600., 300.)] {
            let (w, h) = (400u32, 300u32);
            let t =
                resvg::tiny_skia::Transform::from_row(scale, 0., 0., scale, -x * scale, -y * scale);
            let mut a = resvg::tiny_skia::Pixmap::new(w, h).unwrap();
            resvg::render(&tree, t, &mut a.as_mut());
            let mut b = resvg::tiny_skia::Pixmap::new(w, h).unwrap();
            render_culled(&tree, t, &mut b.as_mut());
            assert_close(a.data(), b.data(), &format!("{scale} 倍"));
        }
    }

    /// 字の地の色のフィルターの付いた物の多い図を、見えない物を飛ばして描いても、resvg と同じ画素になる（拡大して、字の一部だけが
    /// 見えるときも。地の色の組は resvg::render_node で描く）。帯に分けても、前の描き方と同じ
    #[test]
    fn flood_filter_matches_resvg() {
        let items: String = (0..40)
            .map(|i| {
                format!(
                    r#"<text x="{}" y="{}" font-size="14" filter="url(#f)">処理 {i} の手順</text>"#,
                    10 + (i % 5) * 150,
                    30 + (i / 5) * 40
                )
            })
            .collect();
        let svg = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="800" height="360"><defs><filter id="f" x="0" y="0" width="1" height="1"><feFlood flood-color="#E3F2FD" result="flood"/><feComposite in="SourceGraphic" in2="flood" operator="over"/></filter></defs><rect width="800" height="360" fill="#fff"/><rect x="100" y="50" width="400" height="200" fill="#ccc"/>{items}</svg>"##
        );
        let opt = usvg::Options {
            fontdb: gpui::svg_font_db(),
            ..Default::default()
        };
        let tree = usvg::Tree::from_data(svg.as_bytes(), &opt).unwrap();
        for (scale, x, y) in [(1.0f32, 0f32, 0f32), (4.0, 150., 60.), (16.0, 160., 70.)] {
            let (w, h) = (400u32, 300u32);
            let t =
                resvg::tiny_skia::Transform::from_row(scale, 0., 0., scale, -x * scale, -y * scale);
            let mut a = resvg::tiny_skia::Pixmap::new(w, h).unwrap();
            resvg::render(&tree, t, &mut a.as_mut());
            let mut b = resvg::tiny_skia::Pixmap::new(w, h).unwrap();
            render_culled(&tree, t, &mut b.as_mut());
            assert_close(a.data(), b.data(), &format!("{scale} 倍"));
            // 帯に分けて描いても（帯の継ぎ目が、字の途中を通っても）、前の描き方（帯ごとに resvg::render）と同じ。
            //   前の描き方そのものが、帯の継ぎ目で 1 枚の絵と違う（この図の 1 倍で 572 画素。resvg が地の色の入れ物を負の位置に
            //   置くと、tiny-skia の draw_pixmap が下の端に 1 行余分に描く）ので、1 枚の絵とは比べない
            let rect = [x, y, w as f32 / scale, h as f32 / scale];
            let (count, worst) = same_diff(
                &paint_whole(&tree, rect, scale, w, h, 4).unwrap(),
                &paint(&tree, rect, scale, w, h, 4).unwrap(),
            );
            assert!(
                count <= SAME_LIMITS.0 && worst <= SAME_LIMITS.1,
                "{scale} 倍・帯 4 本で、前の描き方と {count} 画素が違う（色の差の最大 {worst}）"
            );
        }
    }

    /// R147 の前（main。帯ごとに resvg::render で全体を描く）の paint と同じ物
    fn paint_whole(
        tree: &usvg::Tree,
        rect: [f32; 4],
        scale: f32,
        w: u32,
        h: u32,
        bands: usize,
    ) -> Option<Vec<u8>> {
        let mut data = vec![0u8; (w as usize) * (h as usize) * 4];
        let row = w as usize * 4;
        let band_h = (h as usize).div_ceil(bands.max(1));
        let ok = std::thread::scope(|s| {
            let jobs: Vec<_> = data
                .chunks_mut(band_h * row)
                .enumerate()
                .map(|(i, chunk)| {
                    s.spawn(move || {
                        let rows = (chunk.len() / row) as u32;
                        let mut pixmap = resvg::tiny_skia::PixmapMut::from_bytes(chunk, w, rows)?;
                        let transform = resvg::tiny_skia::Transform::from_row(
                            scale,
                            0.,
                            0.,
                            scale,
                            -rect[0] * scale,
                            -rect[1] * scale - (i * band_h) as f32,
                        );
                        resvg::render(tree, transform, &mut pixmap);
                        Some(())
                    })
                })
                .collect();
            jobs.into_iter().all(|j| j.join().ok().flatten().is_some())
        });
        ok.then_some(data)
    }

    /// 調べるときだけ: 細かい絵（1760×1280・帯 4）を作る時間を、R147 の前（paint_whole）と後（paint）で、同じ回に交互に測る。
    /// 倍率 1・4・32 × 図の上の 5×3 の位置 × 3 回。倍率ごとに、中央値・遅い側（90%）・最大を出す（図は読むだけ。名前・中身は出さない）:
    ///   JADE_PROFILE_SVG=<パス> cargo test --release -p jade-gpui compare_whole_and_culled -- --ignored --nocapture
    #[test]
    #[ignore]
    fn compare_whole_and_culled() {
        let Ok(path) = std::env::var("JADE_PROFILE_SVG") else {
            return;
        };
        let bytes = std::fs::read(&path).unwrap();
        let opt = usvg::Options {
            fontdb: gpui::svg_font_db(),
            ..Default::default()
        };
        let tree = usvg::Tree::from_data(&gpui::svg_with_default_size(&bytes), &opt).unwrap();
        let size = tree.size();
        let (w, h) = (1760u32, 1280u32);
        let stat = |v: &mut Vec<f64>| {
            v.sort_by(|a, b| a.partial_cmp(b).unwrap());
            let at = |q: f64| v[((v.len() - 1) as f64 * q).round() as usize];
            format!(
                "中央値 {:.1}・90% {:.1}・最大 {:.1}",
                at(0.5),
                at(0.9),
                at(1.0)
            )
        };
        for scale in [1.0f32, 4.0, 32.0] {
            let (rw, rh) = (w as f32 / scale, h as f32 / scale);
            let (mut whole, mut culled) = (Vec::new(), Vec::new());
            for round in 0..3 {
                for gy in 0..3 {
                    for gx in 0..5 {
                        let cx = size.width() * (gx as f32 + 0.5) / 5.;
                        let cy = size.height() * (gy as f32 + 0.5) / 3.;
                        let rect = [cx - rw / 2., cy - rh / 2., rw, rh];
                        let mut run = |culled_first: bool| {
                            for k in 0..2 {
                                let t = Instant::now();
                                if (k == 0) == culled_first {
                                    paint(&tree, rect, scale, w, h, 4).unwrap();
                                    culled.push(t.elapsed().as_secs_f64() * 1000.);
                                } else {
                                    paint_whole(&tree, rect, scale, w, h, 4).unwrap();
                                    whole.push(t.elapsed().as_secs_f64() * 1000.);
                                }
                            }
                        };
                        run((round + gx + gy) % 2 == 0);
                    }
                }
            }
            eprintln!(
                "{scale} 倍: 前（resvg::render） {} ms ／ 後（render_culled） {} ms",
                stat(&mut whole),
                stat(&mut culled)
            );
        }
    }

    // ---- R147 の新しい道（paint）が、R147 の前（paint_whole。帯ごとに resvg::render）と同じ絵を描くか ----
    // 比べる相手は、同じ帯の数の paint_whole（前の main と同じ画素）。許しは割合でなく、違う画素の数と色の差の上限で決める
    //   （SAME_LIMITS）。線 1 本が消える（1 倍で 80 画素ほど）・地の色の端が 1 行ずれる（160 画素ほど）は必ず落ちる

    /// 比べる共通の defs（勾配・模様・字の地の色・部分だけ塗る地の色・ぼかし・矢印の印・切り抜き・use で使う組）
    const SAME_DEFS: &str = r##"<defs><linearGradient id="g" gradientUnits="userSpaceOnUse" x1="0" y1="0" x2="200" y2="40"><stop offset="0" stop-color="#c33"/><stop offset="1" stop-color="#36c"/></linearGradient><pattern id="p" width="8" height="8" patternUnits="userSpaceOnUse"><rect width="4" height="8" fill="#3a6"/></pattern><filter id="f" x="0" y="0" width="1" height="1"><feFlood flood-color="#E3F2FD" result="flood"/><feComposite in="SourceGraphic" in2="flood" operator="over"/></filter><filter id="pf" x="0" y="0" width="1" height="1"><feFlood x="20" y="20" width="40" height="10" flood-color="#fc0" result="flood"/><feComposite in="SourceGraphic" in2="flood" operator="over"/></filter><filter id="b"><feGaussianBlur stdDeviation="2"/></filter><marker id="m" markerWidth="8" markerHeight="8" refX="6" refY="4" orient="auto"><path d="M0,0 L8,4 L0,8 z" fill="#333"/></marker><clipPath id="c"><circle cx="100" cy="75" r="60"/></clipPath><g id="gg"><line x1="0" y1="0" x2="80" y2="0" stroke="#222" stroke-width="2"/><rect x="10" y="10" width="30" height="20" fill="none" stroke="#a22" stroke-width="3"/></g><mask id="mk"><rect width="200" height="150" fill="#fff"/><circle cx="100" cy="75" r="40" fill="#000"/></mask><filter id="om"><feOffset dx="4" dy="3" result="o"/><feMerge><feMergeNode in="o"/><feMergeNode in="SourceGraphic"/></feMerge></filter></defs>"##;

    /// 比べる図に埋め込む小さい PNG（data: の href）
    fn same_png() -> &'static str {
        static PNG: std::sync::OnceLock<String> = std::sync::OnceLock::new();
        PNG.get_or_init(|| {
            use base64::Engine;
            let mut p = resvg::tiny_skia::Pixmap::new(40, 30).unwrap();
            for (i, px) in p.data_mut().chunks_mut(4).enumerate() {
                let (x, y) = ((i % 40) as u8, (i / 40) as u8);
                px.copy_from_slice(&[x * 6, y * 8, 120, 255]);
            }
            format!(
                "data:image/png;base64,{}",
                base64::engine::general_purpose::STANDARD.encode(p.encode_png().unwrap())
            )
        })
    }

    /// 1 つの比べ: 図（200×150）の (x, y) を左上に、scale 倍で 160×120 の画素に、bands 本の帯で描く
    struct SameCase {
        body: String,
        x: f32,
        y: f32,
        scale: f32,
        bands: usize,
    }

    /// 違う画素（どれかの色が違う）の数と、色の差の最大
    fn same_diff(a: &[u8], b: &[u8]) -> (usize, u8) {
        let mut count = 0;
        let mut worst = 0u8;
        for (p, q) in a.as_chunks::<4>().0.iter().zip(b.as_chunks::<4>().0) {
            let d = p
                .iter()
                .zip(q.iter())
                .map(|(x, y)| x.abs_diff(*y))
                .max()
                .unwrap();
            if d > 0 {
                count += 1;
            }
            worst = worst.max(d);
        }
        (count, worst)
    }

    /// 違う画素の数の上限と、色の差の上限: どちらも 0（1 画素でも、色が 1 でも違えば落とす）。
    /// 描く物はすべて resvg の関数（render_node_at）で、前の描き方と同じ手順・同じ変換で描くので、飛ばしては
    /// いけない物を飛ばさない限り、画素は同じになる。消えた線・ずれた地の色の端は、1 倍の線 1 本でも 80 画素以上違った
    /// （same_as_whole_render_in_review_cases）
    const SAME_LIMITS: (usize, u8) = (0, 0);

    /// 図ごとに回す倍率・位置・帯の数の組。関門 ①（debug で回す）では 30 通り、release では 200 通り
    /// （cargo test --release -p jade-gpui same_as_whole。debug の描画は遅く、200 通りでは 1 つのテストに 150 秒かかった）
    const SAME_RUNS_PER_FIGURE: usize = if cfg!(debug_assertions) { 30 } else { 200 };

    fn same_check(c: &SameCase) -> Result<(), String> {
        let svg = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="150">{SAME_DEFS}<rect width="200" height="150" fill="#fff"/>{}</svg>"##,
            c.body
        );
        let opt = usvg::Options {
            fontdb: gpui::svg_font_db(),
            ..Default::default()
        };
        let tree = usvg::Tree::from_data(svg.as_bytes(), &opt).map_err(|e| e.to_string())?;
        let (w, h) = (160u32, 120u32);
        let rect = [c.x, c.y, w as f32 / c.scale, h as f32 / c.scale];
        let want = paint_whole(&tree, rect, c.scale, w, h, c.bands).unwrap();
        let got = paint(&tree, rect, c.scale, w, h, c.bands).unwrap();
        let (count, worst) = same_diff(&want, &got);
        if count > SAME_LIMITS.0 || worst > SAME_LIMITS.1 {
            return Err(format!(
                "{} 画素が違う（色の差の最大 {worst}）: 位置 ({}, {})・{} 倍・帯 {} 本\n{}",
                count, c.x, c.y, c.scale, c.bands, c.body
            ));
        }
        Ok(())
    }

    /// レビューで、新しい道で消えた・ずれた形（2026-12-02）。線の付いた物を塗りの範囲で間引くと、描く先の端・帯の継ぎ目が
    /// 塗りの端と線の外の端の間に来たとき、線の外の半分が消えた。use で回した組の中の横線も消えた
    #[test]
    fn same_as_whole_render_in_review_cases() {
        let cases = [
            // 塗りの無い枠（線 5）。描く先の左の端が、右の線の外の半分にある（38 倍）
            SameCase { body: r##"<rect x="20" y="20" width="120" height="80" fill="none" stroke="#222" stroke-width="5"/>"##.into(), x: 141., y: 40., scale: 38., bands: 3 },
            // 破線の折れ線（線 6）。描く先の左の端が、縦の線の右の外の半分にある
            SameCase { body: r##"<polyline points="10,60 100,60 100,140" fill="none" stroke="#36c" stroke-width="6" stroke-dasharray="10 4"/>"##.into(), x: 101., y: 60., scale: 20., bands: 1 },
            // 太い枠（線 12）。帯の継ぎ目が、下の線の外の半分を通る
            SameCase { body: r##"<rect x="30" y="20" width="100" height="40" fill="#eee" stroke="#a22" stroke-width="12"/>"##.into(), x: 20., y: 41., scale: 3., bands: 2 },
            // PlantUML 風の箱（線 1.5）。描く先の左の端が、右の線の外の半分にある（6.5 倍）
            SameCase { body: r##"<rect x="40" y="30" width="90" height="40" rx="2.5" fill="#F1F1F1" stroke="#181818" stroke-width="1.5"/><text x="50" y="55" font-size="13">箱</text>"##.into(), x: 130.3, y: 30., scale: 6.5, bands: 1 },
            // 1 倍: 枠の下の線が、帯の継ぎ目（60 行）の下に出る
            SameCase { body: r##"<rect x="10" y="10" width="140" height="49.6" fill="#fafafa" stroke="#181818" stroke-width="2"/>"##.into(), x: 0., y: 0., scale: 1., bands: 2 },
            // use で回した組の中の横線（26 倍。回すと x = 100 の縦の線になる）
            SameCase { body: r##"<use href="#gg" transform="rotate(90 50 50)"/>"##.into(), x: 97., y: 30., scale: 26., bands: 1 },
        ];
        let failures: Vec<String> = cases.iter().filter_map(|c| same_check(c).err()).collect();
        assert!(
            failures.is_empty(),
            "前の描き方と違う:\n{}",
            failures.join("\n")
        );
    }

    /// 無作為の図（線の太さ・破線・端の形・変換（斜めも）・use（use 自身の変換も）・勾配・模様・ぼかし・ずらしと重ね・地の色・
    /// 不透明度（組・塗り・線）・切り抜き・マスク・入れ子の svg・埋め込みの画像・線と装飾の付いた字・矢印の印を混ぜる）を、
    /// 無作為の位置・倍率・帯の数で描き、前の描き方と同じ画素になる
    fn same_random_case(r: &mut jade_core::seeded::Rng) -> SameCase {
        let f = |r: &mut jade_core::seeded::Rng, lo: f32, hi: f32| {
            lo + (hi - lo) * (r.below(10_000) as f32 / 10_000.)
        };
        let mut body = String::new();
        for _ in 0..1 + r.below(6) {
            let paint = |r: &mut jade_core::seeded::Rng| {
                (*r.pick(&["#181818", "#c33", "#36c", "url(#g)", "url(#p)"])).to_owned()
            };
            let fill = if r.one_in(2) {
                "none".to_owned()
            } else if r.one_in(4) {
                format!(r#"{}" fill-opacity="0.5"#, paint(r))
            } else {
                paint(r)
            };
            let mut stroke = format!(
                r#" stroke="{}" stroke-width="{}""#,
                paint(r),
                r.pick(&["0.3", "0.5", "1", "1.5", "2", "3", "4", "5", "8", "12"])
            );
            if r.one_in(4) {
                stroke += r#" stroke-opacity="0.5""#;
            }
            if r.one_in(3) {
                stroke += r#" stroke-dasharray="7 4""#;
            }
            stroke += *r.pick(&[
                "",
                r#" stroke-linecap="round""#,
                r#" stroke-linecap="square""#,
                r#" stroke-linejoin="bevel""#,
            ]);
            if r.one_in(5) {
                stroke = String::new();
            }
            let (x0, y0) = (f(r, -20., 200.), f(r, -20., 150.));
            let shape = match r.below(13) {
                0 => format!(
                    r#"<rect x="{x0}" y="{y0}" width="{}" height="{}" fill="{fill}"{stroke}/>"#,
                    f(r, 2., 120.),
                    f(r, 2., 90.)
                ),
                1 => format!(
                    r#"<circle cx="{x0}" cy="{y0}" r="{}" fill="{fill}"{stroke}/>"#,
                    f(r, 2., 50.)
                ),
                // 横線・縦線（描く範囲の幅か高さが 0）
                2 => format!(
                    r#"<line x1="{x0}" y1="{y0}" x2="{}" y2="{y0}"{stroke}{}/>"#,
                    x0 + f(r, 5., 150.),
                    if r.one_in(3) {
                        r#" marker-end="url(#m)""#
                    } else {
                        ""
                    }
                ),
                3 => format!(
                    r#"<line x1="{x0}" y1="{y0}" x2="{x0}" y2="{}"{stroke}/>"#,
                    y0 + f(r, 5., 120.)
                ),
                4 => format!(
                    r#"<polyline points="{x0},{y0} {},{} {},{}" fill="{fill}"{stroke}/>"#,
                    x0 + f(r, -60., 60.),
                    y0 + f(r, -40., 40.),
                    x0 + f(r, -60., 60.),
                    y0 + f(r, -40., 40.)
                ),
                5 => format!(
                    r#"<text x="{x0}" y="{y0}" font-size="{}" filter="url(#{})">字 ab {}</text>"#,
                    f(r, 8., 24.),
                    r.pick(&["f", "f", "pf"]),
                    r.below(100)
                ),
                6 => format!(r##"<use href="#gg" x="{x0}" y="{y0}"/>"##),
                // use 自身に変換を付ける（usvg は use の変換を abs_* に 2 回掛ける）
                7 => format!(
                    r##"<use href="#gg" x="{x0}" y="{y0}" transform="{}"/>"##,
                    r.pick(&[
                        "translate(7.3 4.1)",
                        "scale(1.4)",
                        "rotate(90 100 75)",
                        "skewX(25)",
                        "translate(30 10) rotate(-30)",
                    ])
                ),
                8 => format!(
                    r##"<g mask="url(#mk)"><rect x="{x0}" y="{y0}" width="80" height="50" fill="{fill}"{stroke}/><line x1="0" y1="{y0}" x2="200" y2="{y0}"{stroke}/></g>"##
                ),
                9 => format!(
                    r##"<svg x="{x0}" y="{y0}" width="{}" height="{}" viewBox="0 0 40 30" preserveAspectRatio="{}"><rect width="40" height="30" fill="#c33"/><line x1="0" y1="15" x2="40" y2="15" stroke="#000"/><line x1="20" y1="0" x2="20" y2="30" stroke="#fff"/></svg>"##,
                    f(r, 20., 100.),
                    f(r, 20., 100.),
                    r.pick(&["xMidYMid meet", "xMaxYMax meet", "xMinYMid slice"])
                ),
                10 => format!(
                    r##"<image x="{x0}" y="{y0}" width="{}" height="{}" href="{}"/>"##,
                    f(r, 10., 120.),
                    f(r, 10., 90.),
                    same_png()
                ),
                11 => format!(
                    r##"<text x="{x0}" y="{y0}" font-size="{}" fill="{fill}"{stroke} text-decoration="{}">字 Ab {}</text>"##,
                    f(r, 10., 30.),
                    r.pick(&["none", "underline", "line-through", "underline overline"]),
                    r.below(100)
                ),
                _ => format!(
                    r##"<g filter="url(#om)"><rect x="{x0}" y="{y0}" width="50" height="30" fill="{fill}"{stroke}/><line x1="{x0}" y1="{y0}" x2="{}" y2="{y0}"{stroke}/></g>"##,
                    x0 + 80.
                ),
            };
            let shape = if r.one_in(3) {
                let t = match r.below(6) {
                    0 => format!("translate({} {})", f(r, -30., 30.), f(r, -30., 30.)),
                    1 => format!("scale({})", f(r, 0.5, 2.)),
                    2 => format!("rotate({} 100 75)", r.pick(&["90", "45", "15", "-30"])),
                    3 => format!("skewX({})", r.pick(&["20", "-35"])),
                    4 => "translate(3 2) scale(1.2 0.8)".to_owned(),
                    _ => format!(
                        "translate(20 10) rotate({} 50 50) scale(1.3)",
                        r.pick(&["90", "30"])
                    ),
                };
                let extra = *r.pick(&[
                    "",
                    "",
                    r#" opacity="0.6""#,
                    r#" clip-path="url(#c)""#,
                    r#" filter="url(#b)""#,
                    r#" mask="url(#mk)""#,
                    r#" filter="url(#om)""#,
                ]);
                // 組の入れ子にもする
                if r.one_in(3) {
                    format!(
                        r#"<g transform="translate(1.5 0.5)"><g{extra}><g transform="{t}">{shape}</g></g></g>"#
                    )
                } else {
                    format!(r#"<g transform="{t}"{extra}>{shape}</g>"#)
                }
            } else {
                shape
            };
            body += &shape;
        }
        // 倍率は 0.5〜40 倍（対数で同じ割合）、位置は図の中か、端にはみ出す所
        let scale = 0.5 * 80f32.powf(f(r, 0., 1.));
        let (vw, vh) = (160. / scale, 120. / scale);
        SameCase {
            body,
            x: f(r, -vw / 2., 200. - vw / 2.),
            y: f(r, -vh / 2., 150. - vh / 2.),
            scale,
            bands: 1 + r.below(5),
        }
    }

    /// レビュー役が作った、要素ごとの 19 の図（2026-12-02。太い枠・破線と角・不透明度の入れ子・clip と mask の中の横線・字・
    /// 埋め込みの画像・viewBox・変換の組・細い線・半透明の重なり・勾配の線・use と symbol・ぼかしとずらし・地の色の境目・
    /// 印と端と crispEdges・PlantUML 風の箱と矢印）を、それぞれ SAME_RUNS_PER_FIGURE 通りの倍率（0.4〜48）・位置・帯の数（1〜5）で描き、
    /// 前の描き方と 1 画素も違わない
    #[test]
    fn same_as_whole_render_review_figures() {
        use base64::Engine;
        let png = {
            let mut p = resvg::tiny_skia::Pixmap::new(40, 30).unwrap();
            for (i, px) in p.data_mut().chunks_mut(4).enumerate() {
                let (x, y) = ((i % 40) as u8, (i / 40) as u8);
                px.copy_from_slice(&[x * 6, y * 8, 120, 255]);
            }
            format!(
                "data:image/png;base64,{}",
                base64::engine::general_purpose::STANDARD.encode(p.encode_png().unwrap())
            )
        };
        let figures: [String; 19] = [
            r##"<rect x="40" y="30" width="100" height="50" fill="#eef" stroke="#222" stroke-width="6"/>"##.into(),
            r##"<rect x="40" y="30" width="100" height="50" fill="none" stroke="#a22" stroke-width="5"/>"##.into(),
            r##"<line x1="10" y1="10" x2="190" y2="20" stroke="#222" stroke-width="4"/><path d="M20 100 L180 60" stroke="#36c" stroke-width="3" fill="none"/>"##.into(),
            r##"<polyline points="10,20 100,20 100,60 190,60" fill="none" stroke="#333" stroke-width="6" stroke-dasharray="9 5" stroke-linecap="square" stroke-linejoin="miter"/><polyline points="10,90 60,110 110,80 160,110" fill="none" stroke="#c33" stroke-width="7" stroke-linejoin="round" stroke-linecap="round"/><polyline points="20,40 40,70 60,40" fill="none" stroke="#3a6" stroke-width="5" stroke-linejoin="bevel"/>"##.into(),
            r##"<g opacity="0.7"><g opacity="0.6"><rect x="20" y="20" width="100" height="60" fill="#c33" opacity="0.8"/><line x1="10" y1="50" x2="190" y2="50" stroke="#000" stroke-width="3"/></g></g>"##.into(),
            r##"<defs><clipPath id="cp"><rect x="30" y="10" width="80" height="100"/></clipPath><mask id="mk"><rect width="200" height="120" fill="#fff"/><rect x="120" y="0" width="20" height="120" fill="#000"/></mask></defs><line x1="0" y1="40" x2="200" y2="40" stroke="#222" stroke-width="4" clip-path="url(#cp)"/><line x1="0" y1="80" x2="200" y2="80" stroke="#36c" stroke-width="4" mask="url(#mk)"/>"##.into(),
            r##"<text x="10" y="40" font-size="24" fill="#222">文字 Abc</text><text x="10" y="90" font-size="30" fill="#fe0" stroke="#000" stroke-width="2">Stroke</text>"##.into(),
            format!(r##"<image x="20" y="20" width="120" height="80" href="{png}"/><image x="150" y="10" width="40" height="100" preserveAspectRatio="xMidYMid slice" href="{png}"/>"##),
            r##"<svg x="10" y="10" width="80" height="100" viewBox="0 0 40 30" preserveAspectRatio="xMaxYMax meet"><rect width="40" height="30" fill="#c33"/><line x1="0" y1="15" x2="40" y2="15" stroke="#000"/></svg><svg x="100" y="10" width="90" height="100" viewBox="0 0 40 30" preserveAspectRatio="xMinYMid slice"><rect width="40" height="30" fill="#36c"/><line x1="20" y1="0" x2="20" y2="30" stroke="#fff"/></svg>"##.into(),
            r##"<g transform="translate(100 60) scale(-1 1)"><rect x="10" y="-20" width="60" height="30" fill="#3a6" stroke="#000" stroke-width="2"/><line x1="0" y1="25" x2="80" y2="25" stroke="#000" stroke-width="2"/></g><g transform="matrix(1 0 0.4 1 10 0)"><rect x="10" y="70" width="40" height="30" fill="#c33"/><line x1="0" y1="110" x2="60" y2="110" stroke="#000" stroke-width="2"/></g><g transform="rotate(90 150 60)"><line x1="120" y1="60" x2="180" y2="60" stroke="#a0a" stroke-width="3"/></g>"##.into(),
            r##"<line x1="5" y1="10.3" x2="195" y2="10.3" stroke="#000" stroke-width="0.3"/><line x1="50.7" y1="0" x2="50.7" y2="120" stroke="#000" stroke-width="0.2"/><line x1="5" y1="30" x2="195" y2="100" stroke="#000" stroke-width="0.25"/><rect x="80.5" y="40.5" width="60" height="40" fill="none" stroke="#000" stroke-width="0.4"/>"##.into(),
            r##"<rect x="20" y="20" width="100" height="60" fill="#c33" fill-opacity="0.5"/><rect x="70" y="40" width="100" height="60" fill="#36c" fill-opacity="0.5"/><line x1="0" y1="60" x2="200" y2="60" stroke="#000" stroke-opacity="0.3" stroke-width="6"/><line x1="100" y1="0" x2="100" y2="120" stroke="#0a0" stroke-opacity="0.4" stroke-width="5"/>"##.into(),
            r##"<defs><linearGradient id="lg"><stop offset="0" stop-color="#c33"/><stop offset="1" stop-color="#36c"/></linearGradient></defs><line x1="10" y1="10" x2="190" y2="110" stroke="url(#lg)" stroke-width="5"/><rect x="30" y="30" width="120" height="50" fill="none" stroke="url(#lg)" stroke-width="6"/>"##.into(),
            r##"<defs><symbol id="s" viewBox="0 0 20 10"><line x1="0" y1="5" x2="20" y2="5" stroke="#000" stroke-width="1"/><rect x="2" y="1" width="6" height="3" fill="#c33"/></symbol><g id="g2"><line x1="0" y1="0" x2="60" y2="0" stroke="#36c" stroke-width="3"/></g></defs><use href="#s" x="10" y="10" width="120" height="60"/><use href="#g2" x="100" y="100"/><use href="#g2" x="20" y="90" transform="rotate(90 50 90)"/><use href="#g2" x="10" y="20" transform="translate(30 5)"/>"##.into(),
            r##"<defs><filter id="bl"><feGaussianBlur stdDeviation="2"/></filter><filter id="of"><feOffset dx="5" dy="5" result="o"/><feMerge><feMergeNode in="o"/><feMergeNode in="SourceGraphic"/></feMerge></filter></defs><line x1="10" y1="30" x2="190" y2="30" stroke="#000" stroke-width="3" filter="url(#bl)"/><g filter="url(#of)"><rect x="20" y="50" width="60" height="30" fill="#c33"/><line x1="100" y1="60" x2="180" y2="60" stroke="#36c" stroke-width="4"/></g>"##.into(),
            r##"<defs><filter id="fo" x="0" y="0" width="1" height="1"><feFlood flood-color="#fc0" flood-opacity="0.5" result="flood"/><feComposite in="SourceGraphic" in2="flood" operator="over"/></filter><filter id="fr" x="0" y="0" width="1" height="1"><feFlood flood-color="#fc0" result="flood"/><feComposite in="flood" in2="SourceGraphic" operator="over"/></filter><filter id="fu" filterUnits="userSpaceOnUse" x="5" y="60" width="150" height="30"><feFlood flood-color="#cfc" result="flood"/><feComposite in="SourceGraphic" in2="flood" operator="over"/></filter><filter id="fd"><feFlood flood-color="#fcc" result="flood"/><feComposite in="SourceGraphic" in2="flood" operator="over"/></filter><filter id="fs" color-interpolation-filters="sRGB" x="0" y="0" width="1" height="1"><feFlood flood-color="#88f" result="flood"/><feComposite in="SourceGraphic" in2="flood" operator="over"/></filter><filter id="fb" x="0" y="0" width="1" height="1" primitiveUnits="objectBoundingBox"><feFlood x="0" y="0" width="1" height="1" flood-color="#f8f" result="flood"/><feComposite in="SourceGraphic" in2="flood" operator="over"/></filter></defs><text x="10" y="20" font-size="14" filter="url(#fo)">半透明の地</text><text x="110" y="20" font-size="14" filter="url(#fr)">逆の順</text><text x="10" y="80" font-size="14" filter="url(#fu)">利用者の単位</text><text x="110" y="50" font-size="14" filter="url(#fd)">既定の領域</text><text x="10" y="50" font-size="14" filter="url(#fs)">sRGB</text><g transform="translate(100 70) scale(1.5)"><text x="0" y="20" font-size="12" filter="url(#fb)">物の単位</text></g><text x="40" y="110" font-size="14" filter="url(#f)">地の色</text>"##.into(),
            r##"<defs><marker id="mm" markerWidth="10" markerHeight="10" refX="8" refY="5" orient="auto"><path d="M0,0 L10,5 L0,10 z" fill="#333"/></marker></defs><line x1="10" y1="20" x2="170" y2="20" stroke="#333" stroke-width="2" marker-end="url(#mm)" marker-start="url(#mm)"/><line x1="10" y1="50" x2="190" y2="50" stroke="#36c" stroke-width="10" stroke-linecap="round" stroke-dasharray="1 15"/><line x1="10" y1="80.5" x2="190" y2="80.5" stroke="#000" stroke-width="1" shape-rendering="crispEdges"/><line x1="100" y1="90" x2="100" y2="120" stroke="#000" stroke-width="1" shape-rendering="crispEdges"/>"##.into(),
            r##"<g><rect x="10" y="10" width="80" height="30" rx="5" fill="#FEFECE" stroke="#A80036" stroke-width="1.5"/><text x="20" y="30" font-size="12" filter="url(#f)">クラス A</text><line x1="10" y1="25" x2="90" y2="25" stroke="#A80036" stroke-width="1.5"/><path d="M90 25 L150 25" fill="none" stroke="#A80036" stroke-width="1"/><polygon points="150,21 158,25 150,29" fill="#A80036"/><rect x="158" y="10" width="35" height="30" fill="#FEFECE" stroke="#A80036" stroke-width="1.5"/><path d="M50 40 L50 90 L150 90" fill="none" stroke="#A80036" stroke-width="1" stroke-dasharray="7 7"/></g>"##.into(),
            r##"<g transform="translate(5 5)"><use href="#gg" x="10" y="10" transform="translate(20 30)"/><use href="#gg" x="60" y="20" transform="scale(1.2)"/></g>"##.into(),
        ];
        let mut failures = Vec::new();
        for (i, body) in figures.iter().enumerate() {
            let mut r = jade_core::seeded::Rng::new(9_000 + i as u64);
            let f = |r: &mut jade_core::seeded::Rng, lo: f32, hi: f32| {
                lo + (hi - lo) * (r.below(10_000) as f32 / 10_000.)
            };
            for _ in 0..SAME_RUNS_PER_FIGURE {
                let scale = 0.4 * 120f32.powf(f(&mut r, 0., 1.));
                let (vw, vh) = (160. / scale, 120. / scale);
                let case = SameCase {
                    body: body.clone(),
                    x: f(&mut r, -vw / 2., 200. - vw / 2.),
                    y: f(&mut r, -vh / 2., 150. - vh / 2.),
                    scale,
                    bands: 1 + r.below(5),
                };
                if let Err(e) = same_check(&case) {
                    failures.push(format!("図 {i}: {}", e.lines().next().unwrap_or_default()));
                    break;
                }
            }
        }
        assert!(
            failures.is_empty(),
            "前の描き方と違う:\n{}",
            failures.join("\n")
        );
    }

    /// レビュー役が足した図（2026-12-02 の 2 回目）: 平らな線（四角い端・破線とずらし・半透明の重なり・回転と斜め・use 自身の変換・
    /// paint-order と crispEdges・長さ 0 の線・印・入れ子の組の中の勾配の線・不透明度 0 と visibility・字の線と装飾・埋め込みの
    /// SVG 画像）と、要素ごとに分けた図（symbol と g の use・回した use・ぼかし・ずらしと重ね・地の色の 8 種・matplotlib 風の
    /// use に scale・use に translate）。それぞれ SAME_RUNS_PER_FIGURE 通りの倍率（0.4〜48）・位置・帯の数（1〜5）で、前の描き方と 1 画素も違わない
    #[test]
    fn same_as_whole_render_review_figures_2() {
        let figures: [(&str, &str); 27] = [
            (
                "平らな線・四角い端",
                r##"<line x1="20" y1="30.5" x2="180" y2="30.5" stroke="#222" stroke-width="4" stroke-linecap="square"/><line x1="100.3" y1="40" x2="100.3" y2="140" stroke="#a22" stroke-width="3" stroke-linecap="round"/>"##,
            ),
            (
                "平らな破線・ずらし",
                r##"<line x1="5" y1="20" x2="195" y2="20" stroke="#222" stroke-width="2" stroke-dasharray="9 3 2 3" stroke-dashoffset="4"/><line x1="60" y1="0" x2="60" y2="150" stroke="#36c" stroke-width="5" stroke-dasharray="1 9" stroke-linecap="round"/>"##,
            ),
            (
                "平らな半透明の重なり",
                r##"<line x1="0" y1="60" x2="200" y2="60" stroke="#c33" stroke-opacity="0.4" stroke-width="10"/><line x1="0" y1="64" x2="200" y2="64" stroke="#36c" stroke-opacity="0.5" stroke-width="10"/><line x1="90" y1="0" x2="90" y2="150" stroke="#000" stroke-opacity="0.25" stroke-width="7"/>"##,
            ),
            (
                "平らな線を回す・斜め",
                r##"<g transform="rotate(90 100 75)"><line x1="40" y1="75" x2="160" y2="75" stroke="#222" stroke-width="3"/></g><g transform="skewX(30)"><line x1="10" y1="100" x2="100" y2="100" stroke="#a22" stroke-width="3"/><line x1="30" y1="20" x2="30" y2="90" stroke="#36c" stroke-width="3"/></g><g transform="rotate(180 100 75) scale(1.5)"><line x1="10" y1="10" x2="60" y2="10" stroke="#3a6" stroke-width="2"/></g>"##,
            ),
            (
                "use の中の平らな線（use に変換）",
                r##"<defs><g id="h"><line x1="0" y1="0" x2="60" y2="0" stroke="#222" stroke-width="3"/><line x1="0" y1="0" x2="0" y2="40" stroke="#a22" stroke-width="2" stroke-dasharray="5 3"/></g></defs><use href="#h" transform="translate(20 20)"/><use href="#h" x="100" y="20" transform="scale(1.2)"/><use href="#h" transform="rotate(45 100 75)"/><use href="#h" transform="translate(30 100) rotate(-90)"/><use href="#h" transform="skewX(20) translate(80 90)"/>"##,
            ),
            (
                "平らな線の塗り・paint-order・crisp",
                r##"<path d="M10 30 H190" fill="#c33" stroke="#222" stroke-width="4" paint-order="stroke"/><path d="M10 50 H100 H60" fill="none" stroke="#36c" stroke-width="6" stroke-linejoin="round" stroke-linecap="round"/><line x1="10.5" y1="80.5" x2="190.5" y2="80.5" stroke="#000" shape-rendering="crispEdges"/><line x1="150.5" y1="90" x2="150.5" y2="140" stroke="#000" stroke-width="0.5" shape-rendering="crispEdges"/>"##,
            ),
            (
                "長さ 0 の線（丸い端の点）",
                r##"<line x1="50" y1="50" x2="50" y2="50" stroke="#222" stroke-width="10" stroke-linecap="round"/><path d="M120 60 Z" stroke="#a22" stroke-width="12" stroke-linecap="square"/><polyline points="80,100 80,100" stroke="#36c" stroke-width="8" stroke-linecap="round"/>"##,
            ),
            (
                "平らな線の印・両端",
                r##"<defs><marker id="mk" markerWidth="10" markerHeight="10" refX="5" refY="5" orient="auto-start-reverse"><circle cx="5" cy="5" r="4" fill="#a22" stroke="#000"/></marker></defs><line x1="20" y1="40" x2="180" y2="40" stroke="#222" stroke-width="2" marker-start="url(#mk)" marker-end="url(#mk)"/><polyline points="20,90 100,90 180,90" fill="none" stroke="#222" marker-mid="url(#mk)"/>"##,
            ),
            (
                "入れ子の組の中の勾配の横線（見分け）",
                r##"<defs><linearGradient id="lg" gradientUnits="userSpaceOnUse" x1="0" y1="0" x2="200" y2="0"><stop offset="0" stop-color="#c33"/><stop offset="1" stop-color="#36c"/></linearGradient><clipPath id="cp2"><rect width="150" height="150"/></clipPath></defs><g opacity="0.5"><g clip-path="url(#cp2)"><line x1="0" y1="30" x2="200" y2="30" stroke="url(#lg)" stroke-width="6"/></g></g><rect x="20" y="60" width="100" height="50" fill="#eee" stroke="#000"/>"##,
            ),
            (
                "平らな線の不透明度 0・visibility",
                r##"<line x1="0" y1="30" x2="200" y2="30" stroke="#222" stroke-width="4" stroke-opacity="0"/><line x1="0" y1="60" x2="200" y2="60" stroke="#222" stroke-width="4" visibility="hidden"/><g visibility="hidden"><line x1="0" y1="90" x2="200" y2="90" stroke="#a22" stroke-width="4" visibility="visible"/></g>"##,
            ),
            (
                "字に線・装飾の線",
                r##"<text x="10" y="40" font-size="28" fill="#fe0" stroke="#000" stroke-width="3">Stroke 字</text><text x="10" y="90" font-size="20" text-decoration="underline line-through">下線 abc</text><text x="10" y="110" font-size="20" fill="none" stroke="#a22" stroke-width="1" text-decoration="overline">上線</text>"##,
            ),
            (
                "埋め込みの SVG 画像",
                r##"<image x="10" y="10" width="180" height="100" href="data:image/svg+xml;utf8,%3Csvg xmlns=%22http://www.w3.org/2000/svg%22 width=%2240%22 height=%2230%22%3E%3Cline x1=%220%22 y1=%2215%22 x2=%2240%22 y2=%2215%22 stroke=%22%23000%22 stroke-width=%222%22/%3E%3Crect x=%225%22 y=%225%22 width=%2210%22 height=%228%22 fill=%22none%22 stroke=%22%23a22%22/%3E%3C/svg%3E"/>"##,
            ),
            (
                "symbol の use",
                r##"<defs><symbol id="s" viewBox="0 0 20 10"><line x1="0" y1="5" x2="20" y2="5" stroke="#000" stroke-width="1"/><rect x="2" y="1" width="6" height="3" fill="#c33"/></symbol></defs><use href="#s" x="10" y="10" width="120" height="60"/>"##,
            ),
            (
                "g の use",
                r##"<defs><g id="gg"><line x1="0" y1="0" x2="60" y2="0" stroke="#36c" stroke-width="3"/></g></defs><use href="#gg" x="100" y="100"/>"##,
            ),
            (
                "回した g の use",
                r##"<defs><g id="gg"><line x1="0" y1="0" x2="60" y2="0" stroke="#36c" stroke-width="3"/></g></defs><use href="#gg" x="20" y="90" transform="rotate(90 50 90)"/>"##,
            ),
            (
                "ぼかした横線",
                r##"<defs><filter id="bl"><feGaussianBlur stdDeviation="2"/></filter></defs><line x1="10" y1="30" x2="190" y2="30" stroke="#000" stroke-width="3" filter="url(#bl)"/>"##,
            ),
            (
                "ずらしと重ね",
                r##"<defs><filter id="of"><feOffset dx="5" dy="5" result="o"/><feMerge><feMergeNode in="o"/><feMergeNode in="SourceGraphic"/></feMerge></filter></defs><g filter="url(#of)"><rect x="20" y="50" width="60" height="30" fill="#c33"/><line x1="100" y1="60" x2="180" y2="60" stroke="#36c" stroke-width="4"/></g>"##,
            ),
            (
                "地の色・ふつう",
                r##"<defs><filter id="a" x="0" y="0" width="1" height="1"><feFlood  flood-color="#fc0" result="flood"/><feComposite in="SourceGraphic" in2="flood" operator="over"/></filter></defs><text x="10" y="40" font-size="20" filter="url(#a)">ふつうの地 Ag</text>"##,
            ),
            (
                "地の色・半透明",
                r##"<defs><filter id="a" x="0" y="0" width="1" height="1"><feFlood flood-opacity="0.5" flood-color="#fc0" result="flood"/><feComposite in="SourceGraphic" in2="flood" operator="over"/></filter></defs><text x="10" y="40" font-size="20" filter="url(#a)">半透明の地 Ag</text>"##,
            ),
            (
                "地の色・利用者の単位",
                r##"<defs><filter id="a" filterUnits="userSpaceOnUse" x="5" y="20" width="150" height="30"><feFlood  flood-color="#fc0" result="flood"/><feComposite in="SourceGraphic" in2="flood" operator="over"/></filter></defs><text x="10" y="40" font-size="20" filter="url(#a)">利用者の単位</text>"##,
            ),
            (
                "地の色・既定の領域",
                r##"<defs><filter id="a" ><feFlood  flood-color="#fc0" result="flood"/><feComposite in="SourceGraphic" in2="flood" operator="over"/></filter></defs><text x="10" y="40" font-size="20" filter="url(#a)">既定の領域 Ag</text>"##,
            ),
            (
                "地の色・sRGB",
                r##"<defs><filter id="a" color-interpolation-filters="sRGB" x="0" y="0" width="1" height="1"><feFlood  flood-color="#fc0" result="flood"/><feComposite in="SourceGraphic" in2="flood" operator="over"/></filter></defs><text x="10" y="40" font-size="20" filter="url(#a)">sRGB の地</text>"##,
            ),
            (
                "地の色・物の単位の feFlood",
                r##"<defs><filter id="a" x="0" y="0" width="1" height="1" primitiveUnits="objectBoundingBox"><feFlood x="0" y="0" width="1" height="1" flood-color="#fc0" result="flood"/><feComposite in="SourceGraphic" in2="flood" operator="over"/></filter></defs><g transform="translate(20 10) scale(1.5)"><text x="0" y="20" font-size="12" filter="url(#a)">物の単位</text></g>"##,
            ),
            (
                "地の色・逆の順",
                r##"<defs><filter id="a" x="0" y="0" width="1" height="1"><feFlood flood-color="#fc0" result="flood"/><feComposite in="flood" in2="SourceGraphic" operator="over"/></filter></defs><text x="10" y="40" font-size="20" filter="url(#a)">逆の順</text>"##,
            ),
            (
                "地の色・小数の位置",
                r##"<defs><filter id="a" x="0" y="0" width="1" height="1"><feFlood  flood-color="#fc0" result="flood"/><feComposite in="SourceGraphic" in2="flood" operator="over"/></filter></defs><text x="10.37" y="40.61" font-size="13.3" filter="url(#a)">小数の位置 Ag</text><text x="60.2" y="80.45" font-size="13.3" filter="url(#a)">二つ目 Ag</text>"##,
            ),
            (
                "matplotlib 風の字（use に scale）",
                r##"<defs><path id="G" d="M0 0 L40 0 L40 -60 L0 -60 Z M10 -10 L30 -10 L30 -50 L10 -50 Z"/></defs><g fill="#222" transform="translate(20 70) scale(0.4 0.4)"><use href="#G"/><use href="#G" x="60"/><use href="#G" transform="translate(120 0) scale(1.5)"/><use href="#G" transform="translate(220 30)"/></g><g transform="translate(20 110)"><use href="#G" transform="scale(0.3)"/><use href="#G" transform="translate(30 0) scale(0.3)"/></g>"##,
            ),
            (
                "use に translate だけ",
                r##"<defs><rect id="R" width="30" height="20" fill="#36c" stroke="#000" stroke-width="2"/></defs><use href="#R" transform="translate(20 20)"/><use href="#R" x="80" y="20" transform="translate(10 40)"/>"##,
            ),
        ];
        let mut failures = Vec::new();
        for (i, (name, body)) in figures.iter().enumerate() {
            let mut r = jade_core::seeded::Rng::new(19_000 + i as u64);
            let f = |r: &mut jade_core::seeded::Rng, lo: f32, hi: f32| {
                lo + (hi - lo) * (r.below(10_000) as f32 / 10_000.)
            };
            for _ in 0..SAME_RUNS_PER_FIGURE {
                let scale = 0.4 * 120f32.powf(f(&mut r, 0., 1.));
                let (vw, vh) = (160. / scale, 120. / scale);
                let case = SameCase {
                    body: (*body).to_owned(),
                    x: f(&mut r, -vw / 2., 200. - vw / 2.),
                    y: f(&mut r, -vh / 2., 150. - vh / 2.),
                    scale,
                    bands: 1 + r.below(5),
                };
                if let Err(e) = same_check(&case) {
                    failures.push(format!("{name}: {}", e.lines().next().unwrap_or_default()));
                    break;
                }
            }
        }
        assert!(
            failures.is_empty(),
            "前の描き方と違う:\n{}",
            failures.join("\n")
        );
    }

    /// 大きい座標（9600×1800。PlantUML の大きい図と同じくらい）で、地の色の字・ぼかし・横線を、32 倍を超える倍率までの
    /// 無作為の位置 300 通りで描き、前の描き方と 1 画素も違わない（変換の小数の丸めが、座標が大きいほど効くため）
    #[test]
    fn same_as_whole_render_big_coords() {
        let mut body = String::from(
            r##"<defs><filter id="f" x="0" y="0" width="1" height="1"><feFlood flood-color="#E3F2FD" result="flood"/><feComposite in="SourceGraphic" in2="flood" operator="over"/></filter><filter id="bl"><feGaussianBlur stdDeviation="1.5"/></filter></defs><rect width="9600" height="1800" fill="#fff"/>"##,
        );
        for i in 0..400 {
            let (x, y) = (
                (i % 40) as f32 * 239.7 + 3.3,
                (i / 40) as f32 * 177.3 + 11.7,
            );
            body += &format!(
                r##"<rect x="{x}" y="{y}" width="200" height="60" fill="#FEFECE" stroke="#A80036" stroke-width="1.5"/><text x="{}" y="{}" font-size="13" filter="url(#f)">要素 {i} Ag</text><line x1="{x}" y1="{}" x2="{}" y2="{}" stroke="#333"/><circle cx="{}" cy="{}" r="6" fill="#36c" filter="url(#bl)"/>"##,
                x + 7.1,
                y + 20.3,
                y + 30.5,
                x + 200.,
                y + 30.5,
                x + 180.,
                y + 45.
            );
        }
        let svg = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="9600" height="1800">{body}</svg>"##
        );
        let opt = usvg::Options {
            fontdb: gpui::svg_font_db(),
            ..Default::default()
        };
        let tree = usvg::Tree::from_data(svg.as_bytes(), &opt).unwrap();
        let mut r = jade_core::seeded::Rng::new(4242);
        let f = |r: &mut jade_core::seeded::Rng, lo: f32, hi: f32| {
            lo + (hi - lo) * (r.below(10_000) as f32 / 10_000.)
        };
        for k in 0..300 {
            let scale = [1.0f32, 4.0, 13.7, 32.0, 40.0][k % 5] * f(&mut r, 0.9, 1.1);
            let rect = [
                f(&mut r, 7000., 9500.),
                f(&mut r, 1000., 1750.),
                160. / scale,
                120. / scale,
            ];
            let bands = 1 + k % 5;
            let (count, worst) = same_diff(
                &paint_whole(&tree, rect, scale, 160, 120, bands).unwrap(),
                &paint(&tree, rect, scale, 160, 120, bands).unwrap(),
            );
            assert!(
                count <= SAME_LIMITS.0 && worst <= SAME_LIMITS.1,
                "{count} 画素が違う（色の差の最大 {worst}）: 位置 ({}, {})・{scale} 倍・帯 {bands} 本",
                rect[0],
                rect[1]
            );
        }
    }

    /// 縦・横の線（描く範囲の幅か高さが 0）の上に、描く先の上・下・左・右の端と、帯の継ぎ目が来る位置を、わざと作る。
    /// 線の太さ（1 画素未満・奇数・偶数）・端の形・不透明度・包み方（なし・平行移動・拡大・use の位置・use 自身の変換・組の入れ子・
    /// 半透明の組・斜め・回転）を変え、線の中心と、線の外側の縁の内・外に、端と継ぎ目を置く。前の描き方と 1 画素も違わない
    #[test]
    fn same_as_whole_render_lines_on_seams() {
        let widths = [0.3f32, 0.5, 1., 1.5, 2., 3., 4., 5.];
        let caps = ["butt", "round", "square"];
        let opacities = ["1", "0.5"];
        // 包み方ごとに、線の「最終の位置」が y（横線）・x（縦線）になる図を作る
        let wrap = |kind: usize, y: f32, w: f32, attrs: &str| -> String {
            let line = |y: f32, w: f32| {
                format!(
                    r##"<line x1="10" y1="{y}" x2="190" y2="{y}" stroke="#222" stroke-width="{w}"{attrs}/>"##
                )
            };
            match kind {
                0 => line(y, w),
                1 => format!(
                    r#"<g transform="translate(3.3 2.7)">{}</g>"#,
                    line(y - 2.7, w)
                ),
                2 => format!(
                    r#"<g transform="scale(1.5)">{}</g>"#,
                    line(y / 1.5, w / 1.5)
                ),
                3 => format!(
                    r##"<defs><g id="hl"><line x1="0" y1="0" x2="170" y2="0" stroke="#222" stroke-width="{w}"{attrs}/></g></defs><use href="#hl" x="10" y="{y}"/>"##
                ),
                4 => format!(
                    r##"<defs><g id="hl"><line x1="0" y1="0" x2="170" y2="0" stroke="#222" stroke-width="{w}"{attrs}/></g></defs><use href="#hl" transform="translate(10 {y})"/>"##
                ),
                5 => format!(
                    r#"<g transform="translate(1 0.5)"><g transform="translate(0.5 0.25)"><g>{}</g></g></g>"#,
                    line(y - 0.75, w)
                ),
                6 => format!(r#"<g opacity="0.6">{}</g>"#, line(y, w)),
                7 => format!(r#"<g transform="skewX(20)">{}</g>"#, line(y, w)),
                _ => format!(
                    r#"<g transform="rotate(180 100 75)">{}</g>"#,
                    line(150. - y, w)
                ),
            }
        };
        let mut n = 0usize;
        let mut failures = Vec::new();
        for kind in 0..9 {
            for (si, scale) in [1.0f32, 2.5, 7.3].into_iter().enumerate() {
                for bands in 1..=5usize {
                    let band_h = 120usize.div_ceil(bands);
                    let mut rows: Vec<f32> = vec![0., 120.];
                    rows.extend((1..bands).map(|k| (k * band_h) as f32));
                    for row in rows {
                        let w = widths[(n + si) % widths.len()];
                        let attrs = format!(
                            r#" stroke-linecap="{}" stroke-opacity="{}""#,
                            caps[n % caps.len()],
                            opacities[(n / 3) % opacities.len()]
                        );
                        let half = w * scale / 2.;
                        for d in [-half - 0.5, -half + 0.3, 0., half - 0.3, half + 0.5] {
                            n += 1;
                            // 線の最終の位置 y = 75 が、描く先の row + d の行に来る
                            let y0 = 75. - (row + d) / scale;
                            let case = SameCase {
                                body: wrap(kind, 75., w, &attrs),
                                x: 100. - 80. / scale,
                                y: y0,
                                scale,
                                bands,
                            };
                            if let Err(e) = same_check(&case) {
                                failures.push(format!(
                                    "包み方 {kind}・太さ {w}: {}",
                                    e.lines().next().unwrap_or_default()
                                ));
                            }
                        }
                    }
                }
            }
        }
        // 縦線: 描く先の左・右の端
        for kind in [0usize, 6] {
            for scale in [1.0f32, 3.3, 9.1] {
                for (wi, w) in widths.into_iter().enumerate() {
                    let half = w * scale / 2.;
                    for col in [0f32, 160.] {
                        for d in [-half - 0.5, -half + 0.3, 0., half - 0.3, half + 0.5] {
                            n += 1;
                            let line = format!(
                                r##"<line x1="100" y1="5" x2="100" y2="145" stroke="#a22" stroke-width="{w}" stroke-linecap="{}"/>"##,
                                caps[wi % caps.len()]
                            );
                            let body = if kind == 0 {
                                line
                            } else {
                                format!(r#"<g opacity="0.6">{line}</g>"#)
                            };
                            let case = SameCase {
                                body,
                                x: 100. - (col + d) / scale,
                                y: 75. - 60. / scale,
                                scale,
                                bands: 1 + wi % 5,
                            };
                            if let Err(e) = same_check(&case) {
                                failures.push(format!(
                                    "縦線・太さ {w}: {}",
                                    e.lines().next().unwrap_or_default()
                                ));
                            }
                        }
                    }
                }
            }
        }
        assert!(n > 2000, "比べた数が少ない（{n}）");
        assert!(
            failures.is_empty(),
            "{} / {n} 通りが、前の描き方と違う:\n{}",
            failures.len(),
            failures.join("\n")
        );
    }

    /// 決まった種（関門 ① で毎回同じ 400 通り）
    #[test]
    fn same_as_whole_render_random() {
        jade_core::seeded::for_each_seed(1, 400, |r| same_check(&same_random_case(r)));
    }

    /// 回すたびに変わる種（時計から。落ちたら種を出す。JADE_RANDOM_SEED で、その種をやり直せる）
    #[test]
    fn same_as_whole_render_random_new_seeds() {
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos() as u64);
        jade_core::seeded::for_each_seed(seed, 100, |r| same_check(&same_random_case(r)));
    }

    /// 要素ごとの小さい図の束を、3 つの倍率 × 3 つの位置で、render_culled と帯 3 本の paint で描き、resvg::render と比べる
    /// （違う画素は assert_close と同じく 0.5% まで）。新しい道が扱えない物（単色でない縦・横の線・部分だけ塗る feFlood・
    /// 不透明度や回転の付いた地の色のフィルター）も、resvg と同じに描く
    /// 2026-12-01 のレビューで、勾配の横線が消え、部分だけ塗る feFlood を領域いっぱいに塗ったのが、比べる図が足りずに素通りした
    #[test]
    fn element_bundle_matches_resvg() {
        let flood = r##"<filter id="f" x="0" y="0" width="1" height="1"><feFlood flood-color="#E3F2FD" result="flood"/><feComposite in="SourceGraphic" in2="flood" operator="over"/></filter>"##;
        // (名前, 中身)
        let figures: [(&str, &str); 11] = [
            (
                "組の中の横線・縦線",
                r##"<g transform="translate(10 10)"><line x1="0" y1="20" x2="180" y2="20" stroke="#222" stroke-width="2"/><line x1="90" y1="0" x2="90" y2="100" stroke="#a22" stroke-width="3"/></g>"##,
            ),
            (
                "点線・丸い端・不透明度の線・矢印の印",
                r##"<defs><marker id="m" markerWidth="10" markerHeight="10" refX="8" refY="5" orient="auto"><path d="M0,0 L10,5 L0,10 z" fill="#333"/></marker></defs><line x1="10" y1="20" x2="190" y2="20" stroke="#333" stroke-dasharray="6 4"/><line x1="10" y1="50" x2="190" y2="50" stroke="#36c" stroke-width="8" stroke-linecap="round"/><line x1="10" y1="80" x2="190" y2="80" stroke="#c33" stroke-width="4" stroke-opacity="0.5"/><line x1="10" y1="105" x2="170" y2="105" stroke="#333" marker-end="url(#m)"/>"##,
            ),
            (
                "マスク・mix-blend・isolation",
                r##"<defs><mask id="k"><rect width="200" height="120" fill="#fff"/><circle cx="100" cy="60" r="30" fill="#000"/></mask></defs><rect x="20" y="10" width="160" height="100" fill="#3a6" mask="url(#k)"/><g style="isolation:isolate"><rect x="40" y="30" width="60" height="60" fill="#c33"/><rect x="70" y="40" width="60" height="60" fill="#36c" style="mix-blend-mode:multiply"/></g>"##,
            ),
            (
                "模様・影・色の行列",
                r##"<defs><pattern id="p" width="10" height="10" patternUnits="userSpaceOnUse"><rect width="5" height="5" fill="#c33"/></pattern><filter id="d"><feDropShadow dx="4" dy="4" stdDeviation="2"/></filter><filter id="c"><feColorMatrix type="saturate" values="0.2"/></filter></defs><rect x="10" y="10" width="80" height="50" fill="url(#p)"/><rect x="110" y="10" width="70" height="40" fill="#36c" filter="url(#d)"/><circle cx="60" cy="90" r="22" fill="#e80" filter="url(#c)"/>"##,
            ),
            (
                "模様の横線",
                r##"<defs><pattern id="p" width="10" height="10" patternUnits="userSpaceOnUse"><rect width="5" height="10" fill="#c33"/></pattern></defs><line x1="10" y1="60" x2="190" y2="60" stroke="url(#p)" stroke-width="8"/>"##,
            ),
            (
                "use・入れ子の svg・display:none・visibility",
                r##"<defs><g id="u"><rect width="30" height="20" fill="#36c"/></g></defs><use href="#u" x="10" y="10"/><use href="#u" x="60" y="10" transform="rotate(10 75 20)"/><svg x="110" y="10" width="80" height="60" viewBox="0 0 40 30"><circle cx="20" cy="15" r="12" fill="#c33"/></svg><rect x="10" y="60" width="50" height="40" fill="#000" display="none"/><rect x="70" y="60" width="50" height="40" fill="#000" visibility="hidden"/><g visibility="hidden"><rect x="130" y="60" width="50" height="40" fill="#3a6" visibility="visible"/></g>"##,
            ),
            (
                "地の色の組・地の色に不透明度",
                r##"<g opacity="0.6"><text x="10" y="40" font-size="20" filter="url(#f)">地の色 abc</text></g><text x="10" y="90" font-size="20" filter="url(#f)" opacity="0.5">不透明度</text><g transform="translate(110 0)"><text x="0" y="70" font-size="16" filter="url(#f)">移す</text></g>"##,
            ),
            (
                "回転した組の字と地の色",
                r##"<g transform="rotate(15 100 60)"><text x="20" y="60" font-size="20" filter="url(#f)">回した字</text></g>"##,
            ),
            (
                "勾配の横線・縦線",
                r##"<defs><linearGradient id="g" gradientUnits="userSpaceOnUse" x1="0" y1="0" x2="200" y2="0"><stop offset="0" stop-color="#c33"/><stop offset="1" stop-color="#36c"/></linearGradient></defs><line x1="10" y1="40" x2="190" y2="40" stroke="url(#g)" stroke-width="4"/><line x1="100" y1="50" x2="100" y2="115" stroke="url(#g)" stroke-width="6"/>"##,
            ),
            (
                "部分だけ塗る feFlood",
                r##"<defs><filter id="pf" x="0" y="0" width="1" height="1"><feFlood x="20" y="25" width="60" height="12" flood-color="#fc0" result="flood"/><feComposite in="SourceGraphic" in2="flood" operator="over"/></filter></defs><text x="10" y="40" font-size="20" filter="url(#pf)">部分だけ塗る</text>"##,
            ),
            (
                "不透明度・切り抜き・ぼかし・入れ子の変換・放射の勾配",
                r##"<defs><clipPath id="cp"><circle cx="50" cy="50" r="35"/></clipPath><filter id="b"><feGaussianBlur stdDeviation="3"/></filter><radialGradient id="r"><stop offset="0" stop-color="#fff"/><stop offset="1" stop-color="#36c"/></radialGradient></defs><g opacity="0.5"><rect x="5" y="5" width="90" height="90" fill="#c33"/></g><rect x="10" y="10" width="80" height="80" fill="url(#r)" clip-path="url(#cp)"/><g transform="translate(110 10) scale(1.5)"><g transform="rotate(20 25 25)"><rect width="40" height="30" fill="#3a6" filter="url(#b)"/></g></g>"##,
            ),
        ];
        let opt = usvg::Options {
            fontdb: gpui::svg_font_db(),
            ..Default::default()
        };
        let (w, h) = (160u32, 120u32);
        let mut failures = Vec::new();
        for (name, body) in &figures {
            let svg = format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="120"><defs>{flood}</defs><rect width="200" height="120" fill="#fff"/>{body}</svg>"##
            );
            let tree = usvg::Tree::from_data(svg.as_bytes(), &opt).unwrap();
            for scale in [1.0f32, 3.0, 8.0] {
                let (vw, vh) = (w as f32 / scale, h as f32 / scale);
                for (x, y) in [
                    (0., 0.),
                    ((200. - vw) / 2., (120. - vh) / 2.),
                    (200. - vw / 2., 120. - vh / 2.),
                ] {
                    let t = resvg::tiny_skia::Transform::from_row(
                        scale,
                        0.,
                        0.,
                        scale,
                        -x * scale,
                        -y * scale,
                    );
                    let mut a = resvg::tiny_skia::Pixmap::new(w, h).unwrap();
                    resvg::render(&tree, t, &mut a.as_mut());
                    let mut b = resvg::tiny_skia::Pixmap::new(w, h).unwrap();
                    render_culled(&tree, t, &mut b.as_mut());
                    let banded = paint(&tree, [x, y, vw, vh], scale, w, h, 3).unwrap();
                    for (what, got) in [("render_culled", b.data()), ("帯 3 本", &banded[..])] {
                        let differ = differing(a.data(), got);
                        if differ * 200 > (w * h) as usize {
                            failures.push(format!(
                                "{name}・{scale} 倍・({x}, {y})・{what}: {differ} 画素が違う"
                            ));
                        }
                    }
                }
            }
        }
        assert!(
            failures.is_empty(),
            "resvg と違う:\n{}",
            failures.join("\n")
        );
    }

    /// 違う画素（どれかの色が 8 より違う）の数
    fn differing(a: &[u8], b: &[u8]) -> usize {
        a.as_chunks::<4>()
            .0
            .iter()
            .zip(b.as_chunks::<4>().0)
            .filter(|(p, q)| p.iter().zip(q.iter()).any(|(x, y)| x.abs_diff(*y) > 8))
            .count()
    }

    /// 帯に分けて描いても、1 枚で描いたのと同じ画素になる（ぼかしの影が継ぎ目をまたいでも）
    #[test]
    fn banded_paint_matches_single() {
        let dots: String = (0..160)
            .map(|i| {
                format!(
                    r#"<circle cx="{}" cy="{}" r="8"/>"#,
                    20 + (i % 8) * 70,
                    20 + (i / 8) * 28
                )
            })
            .collect();
        let svg = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="600" height="600"><defs><filter id="s"><feGaussianBlur stdDeviation="3"/></filter></defs><rect width="600" height="600" fill="#fff"/><g fill="#23876a" filter="url(#s)">{dots}</g><text x="10" y="300" font-size="40">abc</text></svg>"##
        );
        let tree = usvg::Tree::from_data(svg.as_bytes(), &usvg::Options::default()).unwrap();
        let rect = [50., 40., 400., 500.];
        let (w, h) = (1200, 1500);
        let one = paint(&tree, rect, 3., w, h, 1).unwrap();
        let four = paint(&tree, rect, 3., w, h, 4).unwrap();
        let worst = one
            .iter()
            .zip(&four)
            .map(|(a, b)| a.abs_diff(*b))
            .max()
            .unwrap();
        assert!(worst <= 2, "帯の継ぎ目で、画素が最大 {worst} 違う");
    }

    #[test]
    fn detail_is_capped() {
        let v = view((20000., 20000.), (4000., 3000.), 1., -1000., -1000.);
        let (rect, scale) = detail_rect(&v).unwrap();
        let px = rect[2] * scale * rect[3] * scale;
        assert!(px <= DETAIL_MAX * 1.001, "{px}");
    }
}
