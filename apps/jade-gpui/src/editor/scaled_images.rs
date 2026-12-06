//! 本文の画像を、描く大きさに縮めて読む入れ物（編集欄ごと）。
//!
//! gpui::img(パス) は、元の大きさのまま画素にして GPU に送る。スマートフォンの写真（4000×3000）は 1 枚で約 48 MB になり、
//! 20 枚貼ったメモを開くと 2.7 GB になっていた（Electron 版は同じメモで約 120 MB 増えるだけ。tools/bench-image-memory*.mjs）。
//! ここでは、描く幅（画面の画素。倍率を掛けたもの）を区切りで切り上げた幅に縮めてから送る。
//! - 描く幅が今の幅より大きくなったら（窓を広げた・幅の指定を大きくした・倍率の高い画面へ移した）、解き直す。
//!   解き直している間は、前の幅のものを描く（消えて見えないように）。小さくなったときは解き直さない（ぼやけない側に倒す）
//! - 縮め方は CatmullRom（質のよい縮め方。GPU に元の大きさのまま縮めさせるより、細かい模様がざらつかない）
//! - 元の幅以下なら縮めない（元の大きさで解く）。動く GIF・WebP は、この入れ物を使わない（sized_image）
//! - 本文の SVG も、描く幅で画素にする（R87。元は図の大きさの 2 倍で、8000×6000 の図は 1 枚 512 MB。Electron 版は
//!   描く大きさで描く。style.css 693 行）。SVG は元の幅を超えて描いても形が崩れないので、元の幅では止めない
//! - SVG は、描く幅が広がったときは、解きたい幅が SETTLE の間変わらなくなってから解き直す（サイドバーの開閉・窓の
//!   大きさを変える動きの間は、今のものを伸ばして描き、コマごとに解き直さない）。解き直しは 1 つずつ。同じ SVG を違う幅で
//!   描く（同じメモに 2 回貼った）ときは、大きい方の幅で 1 つだけ解く（want）。写真は、待たずに解く（前と同じ）
//! - 編集欄を閉じて入れ物が無くなったら、解いた画像と GPU の画像をみな捨てる（RetainAllImageCache と同じ）
//!   ライトボックス・画像のタブ・出力は元の大きさのまま（ここを通らない）

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use futures::FutureExt as _;
use futures::future::Shared;
use gpui::{App, AppContext as _, Entity, ImageCacheError, RenderImage, Task, Window};

/// 描く幅を切り上げる区切り（画面の画素）。窓の大きさを少し変えるたびに解き直さないように
const STEP: u32 = 256;

/// 描く幅が広がってから、解き直し始めるまでの間（サイドバーの開閉の動きは 0.18 秒。motion.rs）
const SETTLE: std::time::Duration = std::time::Duration::from_millis(200);

/// 初めて解くまでに、描く幅が決まるのを待つ間（本文の幅は、開いた次のコマで決まる）
const FIRST_WAIT: std::time::Duration = std::time::Duration::from_millis(50);

/// SVG のファイルか（拡張子で見る）
pub(super) fn is_svg(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("svg"))
}

/// 本文の SVG（元の大きさ `natural`）を、描く幅 `shown`（画面の画素）で描くときに、何画素の幅で画素にするか。
/// 区切りで切り上げ、GPU のテクスチャの上限（fit_width）に収める。写真と違い、元の幅では止めない
pub(super) fn svg_decode_width(shown: f32, natural: (f32, f32)) -> u32 {
    let want = (shown.ceil().max(1.) as u32)
        .div_ceil(STEP)
        .saturating_mul(STEP);
    let height =
        (f64::from(want) * f64::from(natural.1) / f64::from(natural.0.max(1.))).ceil() as u32;
    fit_width(want, height.max(1))
}

/// この入れ物で縮めて読む画像か（動くことのある GIF・WebP と、形の SVG は除く）。拡張子で見て、さらに中身の頭を見る
/// （名前は .png でも中身が動く GIF のものは、元の道で動かす）。中身の見立ては、ファイルごとに 1 回だけ読む
pub(super) fn scalable(path: &Path) -> bool {
    let by_name = path.extension().and_then(|e| e.to_str()).is_some_and(|e| {
        matches!(
            e.to_ascii_lowercase().as_str(),
            "png" | "jpg" | "jpeg" | "bmp"
        )
    });
    by_name
        && SCALABLE.with(|m| {
            *m.borrow_mut()
                .entry(path.to_path_buf())
                .or_insert_with(|| still_by_content(path))
        })
}

thread_local! {
    /// 中身の頭で見た、縮めて解く形か（ファイル → 見立て）
    static SCALABLE: std::cell::RefCell<HashMap<PathBuf, bool>> = Default::default();
}

/// 書き換わったファイルの、中身の見立てを忘れる
pub(super) fn forget_kinds(paths: &[PathBuf]) {
    SCALABLE.with(|m| {
        let mut m = m.borrow_mut();
        for p in paths {
            m.remove(p);
        }
    });
}

/// 中身の頭が PNG・JPEG・BMP か。読めなければ、名前の見立てのまま（解くときに「画像を読めません」になる）
fn still_by_content(path: &Path) -> bool {
    use std::io::Read as _;
    let mut head = [0u8; 32];
    let Ok(n) = std::fs::File::open(path).and_then(|mut f| f.read(&mut head)) else {
        return true;
    };
    match image::guess_format(&head[..n]) {
        Ok(f) => matches!(
            f,
            image::ImageFormat::Png | image::ImageFormat::Jpeg | image::ImageFormat::Bmp
        ),
        Err(_) => true,
    }
}

/// 描く幅 `shown`（画面の画素）の画像を、何画素の幅で解くか。`natural` は元の幅。
/// 区切りで切り上げ、元の幅を超えない
pub(super) fn decode_width(shown: f32, natural: u32) -> u32 {
    let want = shown.ceil().max(1.) as u32;
    want.div_ceil(STEP).saturating_mul(STEP).min(natural).max(1)
}

/// 大きさ `w`×`h` の画像を、GPU のテクスチャに収まるよう縮めるときの幅（1 辺が gpui::max_image_side() まで・
/// 画素数が gpui::max_image_pixels() まで。どちらも装置の機能の水準で決まる。収まるなら元の幅）。
/// 超えたままだと、テクスチャにできずに描けない
pub(super) fn fit_width(w: u32, h: u32) -> u32 {
    let scale = gpui::fit_image_scale(w as f32, h as f32, 1.);
    if scale >= 1. {
        return w.max(1);
    }
    ((w as f64 * scale as f64).floor() as u32).clamp(1, w.max(1))
}

type Loading = Shared<Task<Result<Arc<RenderImage>, ImageCacheError>>>;

/// SVG の、解きたい幅
#[derive(Clone, Copy, Debug, PartialEq)]
struct Wanted {
    width: u32,
    /// この幅にした時刻（ここから待つ）
    since: std::time::Instant,
    /// この幅を最後に頼まれた時刻
    seen: std::time::Instant,
}

/// 頼まれた幅が、まだ頼まれ続けているとみなす間。同じ画像のほかの要素は、毎コマ頼む。コマの間は 16ms だが、
/// 窓を出さないとき・重いときは 60ms ほどになる（40ms にしていたら、毎コマ大きい方を古いとみなして、待ちをやり直し続けた）
const STILL_ASKED: std::time::Duration = std::time::Duration::from_millis(400);

/// SVG の解きたい幅に、頼まれた幅 `width` を足す。同じ画像を違う幅で描く（同じメモに 2 回貼った）ときは、大きい方に寄せ、
/// 小さい方の頼みで待ちをやり直さない（やり直すと、2 つが互いにやり直し続け、いつまでも解かなかった）。
/// 大きい方が STILL_ASKED の間頼まれていなければ（初めのコマの、本文の幅が 0 のときの大きな幅など）、小さい方に替える。
/// 解きたい幅を替えた（待ちを始めた）なら true
fn want(wanted: &mut Option<Wanted>, width: u32, now: std::time::Instant) -> bool {
    match wanted {
        Some(w) if w.width == width => {
            w.seen = now;
            false
        }
        Some(w) if width < w.width && now.duration_since(w.seen) < STILL_ASKED => false,
        _ => {
            *wanted = Some(Wanted {
                width,
                since: now,
                seen: now,
            });
            true
        }
    }
}

#[derive(Default)]
struct Item {
    /// 解き終えたもの（解いた幅, 画像）
    shown: Option<(u32, Result<Arc<RenderImage>, ImageCacheError>)>,
    /// 解いている途中のもの（解く幅, 待つもの）
    loading: Option<(u32, Loading)>,
    /// 解けなかった幅（この幅までは解き直さない。描くたびに解き直し続けないように）
    failed: Option<u32>,
    /// SVG の、解きたい幅（SETTLE の間変わらなければ解き直す。want で決める）
    wanted: Option<Wanted>,
}

/// 編集欄ごとの、縮めた画像の入れ物（画像のファイル → 解いたもの）
pub struct ScaledImages {
    items: HashMap<PathBuf, Item>,
    /// 拡大表示・画像のタブで見ている写真（元の大きさで解く）。本文の物（items）とは分けて持ち、拡大表示を閉じたら
    /// 捨てる（close_viewer。R127）。本文と同じ所に入れると、閉じた後も本文の物として元の大きさが残った
    viewed: HashMap<PathBuf, Item>,
    /// 画像のタブの写真（ファイル, 見えていないときに縮める幅, 見えているか）。見えていないタブの写真は、元の大きさ
    /// （4000×3000 で CPU と GPU に約 48 MB ずつ）を持たず、窓に収めた大きさに縮めて持つ（R125）
    viewer: Option<(PathBuf, u32, super::svg_tiles::Seen)>,
    watching: bool,
    /// いま裏で解いている数（MAX_DECODES まで）。4000×3000 の写真は、解く間に元の大きさ（RGB 36 MB＋RGBA 48 MB）を作るので、
    /// 写真の多いメモを開くと、いくつも同時に解いて Rust の持ちが 346〜582 MB の山になった（alloc-count で測った）
    decoding: Arc<std::sync::atomic::AtomicUsize>,
    /// 同時に解いた数の最大（E2E の状態の decode_peak。MAX_DECODES を守っているかを見る）
    decode_peak: usize,
}

/// 同時に解く数の上限。超える物は、解き終えた知らせで描き直したときに、まだ描かれている（見えている）物から解き始める。
/// 編集欄ごとの入れ物の数なので、アプリ全体では、開いている編集欄（ペイン・画像のタブ）の数 × 2 まで（ペイン 3 つで 6 つ）
const MAX_DECODES: usize = 2;

impl ScaledImages {
    pub fn new(cx: &mut App) -> Entity<Self> {
        let e = cx.new(|_| ScaledImages {
            items: HashMap::new(),
            viewed: HashMap::new(),
            viewer: None,
            watching: false,
            decoding: Default::default(),
            decode_peak: 0,
        });
        // 入れ物が無くなったら（編集欄を閉じた）、GPU の画像も捨てる
        cx.observe_release(&e, |images, cx| {
            for (_, item) in images.items.drain().chain(images.viewed.drain()) {
                if let Some((_, Ok(image))) = item.shown {
                    cx.drop_image(image, None);
                }
            }
        })
        .detach();
        e
    }

    /// `path` の画像を `width` 画素の幅で描くためのもの。まだ解けていなければ None（解き終えたら描き直す）
    pub fn load(
        &mut self,
        path: &Path,
        width: u32,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Result<Arc<RenderImage>, ImageCacheError>> {
        self.load_in(false, path, width, window, cx)
    }

    /// 拡大表示・画像のタブで見ている写真を、`width` 画素の幅で描くためのもの（本文の物とは分けて持つ。close_viewer で捨てる）
    pub fn load_viewer(
        &mut self,
        path: &Path,
        width: u32,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Result<Arc<RenderImage>, ImageCacheError>> {
        self.load_in(true, path, width, window, cx)
    }

    /// 拡大表示を閉じた: 見ていた写真を、GPU のテクスチャごと捨てる（本文の物は残す）
    pub fn close_viewer(&mut self, cx: &mut App) {
        for (_, item) in self.viewed.drain() {
            if let Some((_, Ok(image))) = item.shown {
                super::svg_tiles::release(image, cx);
            }
        }
        self.viewer = None;
    }

    fn load_in(
        &mut self,
        viewed: bool,
        path: &Path,
        width: u32,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Result<Arc<RenderImage>, ImageCacheError>> {
        let decoding = self.decoding.clone();
        let decode_peak = &mut self.decode_peak;
        let map = if viewed {
            &mut self.viewed
        } else {
            &mut self.items
        };
        let item = map.entry(path.to_path_buf()).or_default();
        // 解き終えた: 次に解いている物（大きい幅）があれば、終わっていれば入れ替える
        if let Some((w, task)) = &item.loading
            && let Some(done) = task.clone().now_or_never()
        {
            if done.is_err() {
                item.failed = Some(*w);
            }
            if let Some(old) = settle(&mut item.shown, *w, done) {
                cx.drop_image(old, Some(window));
            }
            item.loading = None;
        }
        let have = item.shown.as_ref().map(|(w, _)| *w);
        let pending = item.loading.as_ref().map(|(w, _)| *w);
        let svg = is_svg(path);
        // 今あるものより大きい幅が要るなら、解き始める。小さい幅なら、今あるものを縮めて描く
        if have.is_none_or(|h| width > h) && item.failed.is_none_or(|f| width > f) {
            let width = if svg {
                // SVG は、解いている途中なら、終わるのを待つ（終われば描き直すので、そこでまた見る）。
                //   初めて描くときは FIRST_WAIT、出しているものがあるときは SETTLE の間、解きたい幅が変わらなくなってから解く
                //   （初めのコマは本文の幅が決まっておらず 0 で、図の大きさのまま描こうとする。8000 幅の図を 10240 の画素に
                //   していた。サイドバーの開閉の動きの間は、コマごとに解き直さない）
                if pending.is_some() {
                    return item.shown.as_ref().map(|(_, r)| r.clone());
                }
                let now = std::time::Instant::now();
                let wait = if have.is_none() { FIRST_WAIT } else { SETTLE };
                if want(&mut item.wanted, width, now) {
                    // 待った後に、もう一度描いて見直す
                    let view = window.current_view();
                    window
                        .spawn(cx, async move |cx| {
                            cx.background_executor().timer(wait).await;
                            cx.on_next_frame(move |_, cx| cx.notify(view));
                        })
                        .detach();
                }
                let Some(w) = item
                    .wanted
                    .as_ref()
                    .filter(|w| now.duration_since(w.since) >= wait)
                    .map(|w| w.width)
                else {
                    return item.shown.as_ref().map(|(_, r)| r.clone());
                };
                item.wanted = None;
                w
            } else {
                // 写真は、待たずに解く（2026-11-30 の前と同じ速さ・同じ出方）。解いている途中の物より大きい幅なら、それも解き始める
                if pending.is_some_and(|p| width <= p) {
                    return item.shown.as_ref().map(|(_, r)| r.clone());
                }
                width
            };
            if have.is_some_and(|h| width <= h) {
                return item.shown.as_ref().map(|(_, r)| r.clone());
            }
            // 同時に解く数が上限なら、今あるものを描いて待つ（どれかを解き終えると描き直すので、そこでまた見る）
            if decoding.load(std::sync::atomic::Ordering::Relaxed) >= MAX_DECODES {
                return item.shown.as_ref().map(|(_, r)| r.clone());
            }
            let now = decoding.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
            *decode_peak = (*decode_peak).max(now);
            let done_one = decoding.clone();
            let path = path.to_path_buf();
            // SVG は GPUI の SVG の描き方（字形の一覧・大きさの決まり）で画素にする
            let svg = svg.then(|| cx.svg_renderer());
            let task = cx
                .background_executor()
                .spawn(async move {
                    let out = match svg {
                        Some(renderer) => render_svg(&renderer, &path, width),
                        None => decode_scaled(&path, width),
                    };
                    done_one.fetch_sub(1, std::sync::atomic::Ordering::Relaxed);
                    out
                })
                .shared();
            // 解き終えたら、この編集欄を描き直す（RetainAllImageCache と同じ）
            let view = window.current_view();
            let wait = task.clone();
            window
                .spawn(cx, async move |cx| {
                    let _ = wait.await;
                    cx.on_next_frame(move |_, cx| cx.notify(view));
                })
                .detach();
            item.loading = Some((width, task));
        }
        item.shown.as_ref().map(|(_, r)| r.clone())
    }

    /// 画像のタブの写真 `path` を描いた（`small` は見えていないときに縮める幅）。見えていないか見張り、見えていなければ縮める
    pub fn viewer_drawn(
        &mut self,
        path: &Path,
        small: u32,
        window: &mut Window,
        cx: &mut gpui::Context<Self>,
    ) {
        match &mut self.viewer {
            Some((p, w, seen)) if p == path => {
                *w = small;
                seen.drawn(window.current_view());
            }
            _ => {
                let mut seen = super::svg_tiles::Seen::default();
                seen.drawn(window.current_view());
                self.viewer = Some((path.to_path_buf(), small, seen));
            }
        }
        if !self.watching {
            self.watching = true;
            cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor()
                        .timer(super::svg_tiles::DROP_AFTER / 2)
                        .await;
                    let alive = this.update(cx, |s, cx| {
                        if let Some((path, small, seen)) = &mut s.viewer
                            && seen.hidden(cx)
                        {
                            let (path, small) = (path.clone(), *small);
                            s.shrink(&path, small, cx);
                        }
                    });
                    if alive.is_err() {
                        break;
                    }
                }
            })
            .detach();
        }
    }

    /// 見えていない写真を、幅 `width` に今の画素から縮めて持ち替える（裏のスレッドで）。解いている途中・もう小さいなら
    /// 何もしない。縮める間に描かれた・解き直し始めた・書き換わったら、持ち替えない
    fn shrink(&mut self, path: &Path, width: u32, cx: &mut gpui::Context<Self>) {
        let Some(item) = self.viewed.get_mut(path) else {
            return;
        };
        // 解き終えた物は、描くとき（load）にしか入れ替えないので、描かれないタブでは「解いている途中」のまま残る。ここで入れ替える
        if let Some((w, task)) = &item.loading
            && let Some(done) = task.clone().now_or_never()
        {
            if done.is_err() {
                item.failed = Some(*w);
            }
            if let Some(old) = settle(&mut item.shown, *w, done) {
                super::svg_tiles::release(old, cx);
            }
            item.loading = None;
        }
        let Some((have, Ok(image))) = &item.shown else {
            return;
        };
        if item.loading.is_some() || *have <= width {
            return;
        }
        let (image, k) = (image.clone(), width as f32 / *have as f32);
        let task = cx.background_executor().spawn(async move {
            super::svg_tiles::shrink_image(&image, k).map(|small| (image, small))
        });
        let path = path.to_path_buf();
        cx.spawn(async move |this, cx| {
            let Some((was, small)) = task.await else {
                return;
            };
            let _ = this.update(cx, |s, cx| {
                let hidden = s
                    .viewer
                    .as_ref()
                    .is_some_and(|(p, _, seen)| *p == path && seen.idle());
                match s.viewed.get_mut(&path) {
                    Some(item)
                        if hidden
                            && item.loading.is_none()
                            && matches!(&item.shown, Some((_, Ok(i))) if Arc::ptr_eq(i, &was)) =>
                    {
                        item.shown = Some((width, Ok(small)));
                        super::svg_tiles::release(was, cx);
                    }
                    _ => super::svg_tiles::release(small, cx),
                }
            });
        })
        .detach();
    }

    /// `path` の今出しているもの（解き始めない）
    pub fn peek(&self, path: &Path) -> Option<Result<Arc<RenderImage>, ImageCacheError>> {
        self.items.get(path)?.shown.as_ref().map(|(_, r)| r.clone())
    }

    /// 書き換わったファイルの解いたものを捨てる（次に描くときに解き直す）
    pub fn forget(&mut self, path: &Path, window: &mut Window, cx: &mut App) {
        for map in [&mut self.items, &mut self.viewed] {
            if let Some(Item {
                shown: Some((_, Ok(image))),
                ..
            }) = map.remove(path)
            {
                cx.drop_image(image, Some(window));
            }
        }
    }

    /// E2E の状態の出口: 同時に解いた数の最大
    pub fn e2e_decode_peak(&self) -> usize {
        self.decode_peak
    }

    /// E2E の状態の出口: 解いた画像の幅（ファイル名 → 画素）
    pub fn e2e_widths(&self) -> Vec<(String, u32)> {
        let mut out: Vec<(String, u32)> = self
            .items
            .iter()
            .chain(&self.viewed)
            .filter_map(|(p, item)| {
                let name = p.file_name()?.to_string_lossy().into_owned();
                Some((name, item.shown.as_ref()?.0))
            })
            .collect();
        out.sort();
        out
    }

    /// E2E の状態の出口: 解いた画像の、実際の画素の大きさ（ファイル名, 幅, 高さ）。e2e_widths は頼んだ幅で、
    /// テクスチャの上限に収めるため（fit_width）にそれより小さく解いた物は、ここで見る
    pub fn e2e_sizes(&self) -> Vec<(String, i32, i32)> {
        let mut out: Vec<(String, i32, i32)> = self
            .items
            .iter()
            .chain(&self.viewed)
            .filter_map(|(p, item)| {
                let name = p.file_name()?.to_string_lossy().into_owned();
                let image = item.shown.as_ref()?.1.as_ref().ok()?;
                let size = image.size(0);
                Some((name, size.width.0, size.height.0))
            })
            .collect();
        out.sort();
        out
    }
}

type Decoded = Result<Arc<RenderImage>, ImageCacheError>;

/// 解き終えた `done`（幅 `width`）を、出しているもの `shown` と入れ替える。戻り値は、捨てる GPU の画像
/// 解き直しが失敗したときは、前に出していた画像を残す（「画像を読めません」に替えない）
fn settle(
    shown: &mut Option<(u32, Decoded)>,
    width: u32,
    done: Decoded,
) -> Option<Arc<RenderImage>> {
    if done.is_err() && matches!(shown, Some((_, Ok(_)))) {
        return None;
    }
    match shown.replace((width, done)) {
        Some((_, Ok(old))) => Some(old),
        _ => None,
    }
}

/// 画像のファイルを解き、幅 `width` に縮めて、GPUI の画像（BGRA）にする。元の幅以下なら縮めない
/// 解くときに作った画素の入れ物の、いちばん大きい物（バイト）。E2E の状態の decode_buffer_peak で見る（元の大きさの画素を
/// 作っていないか。4000×3000 の写真を元の大きさで解くと、RGB だけで 36 MB）
static DECODE_BUFFER_PEAK: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

fn note_buffer(bytes: usize) {
    DECODE_BUFFER_PEAK.fetch_max(bytes, std::sync::atomic::Ordering::Relaxed);
}

/// PNG を、行ごとに読みながら、幅 `want` に縮めて解く（元の大きさの画素を作らない。R146）。縮め方は、前の道（元の大きさで
/// 解いてから image の resize の CatmullRom。透明のある画素は色に α を掛けてから縮めて割り戻す）と画素まで同じ（R194）。
/// 2 倍より小さく縮めるとき・インターレースの PNG・EXIF の向きのある PNG・読めない PNG は None（今までどおり、元の大きさで
/// 解いてから縮める）
fn decode_png_rows(bytes: &[u8], want: u32) -> Option<image::RgbaImage> {
    // 向きは、読んだ bytes から求める。ファイルの場所ごとの覚え（image_copy::orientation）はスレッドごとにあり、
    //   画面のスレッドでしか忘れないので、ほかのアプリが向きを書き換えても、解くスレッドは古い向きのままだった。
    //   png（0.17）は eXIf を読まないので、image の PNG の解き手で、IDAT の前の塊だけを読む
    let oriented = || {
        image::codecs::png::PngDecoder::new(std::io::Cursor::new(bytes))
            .ok()
            .and_then(|mut d| image::ImageDecoder::orientation(&mut d).ok())
            .is_some_and(|o| o != image::metadata::Orientation::NoTransforms)
    };
    if !bytes.starts_with(b"\x89PNG") || oriented() {
        return None;
    }
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().ok()?;
    let (sw, sh, interlaced) = {
        let info = reader.info();
        (info.width, info.height, info.interlaced)
    };
    let w = want.min(fit_width(sw, sh));
    if interlaced || w == 0 || u64::from(w) * 2 > u64::from(sw) {
        return None;
    }
    let h = ((f64::from(sh) * f64::from(w) / f64::from(sw)).round() as u32).max(1);
    let channels = match reader.output_color_type().0 {
        png::ColorType::Rgba => 4,
        png::ColorType::Rgb => 3,
        png::ColorType::GrayscaleAlpha => 2,
        png::ColorType::Grayscale => 1,
        png::ColorType::Indexed => return None,
    };
    let (sw, sh, w, h) = (sw as usize, sh as usize, w as usize, h as usize);
    // 前の道（元の大きさで解いてから image::imageops::resize の CatmullRom）と同じ絵にする（R194）。resize は、縦に縮めた
    //   f32 の絵を作ってから横に縮め、最後に 0〜255 に収めて丸める。同じ順・同じ重み（catmull_rom_taps）・同じ足し算の順で、
    //   縮めた後の 1 行ごとに、核が届く元の行（縮める比 r で 4r 行ほど）だけを持って、縦・横の順に縮める。持つのは、元の幅の
    //   行を核の行数ぶん（u8）と、縦に縮めた 1 行（f32）。
    //   元の大きさの画素は作らない（4000 幅・1/4 で 0.3 MB、8000 幅・1/8 で 1 MB ほど）
    let xt = catmull_rom_taps(sw, w);
    let yt = catmull_rom_taps(sh, h);
    // 透明のある画像は、前の道と同じく、色に α を掛けてから（premultiply と同じ u8 の丸め）縮め、最後に割り戻す
    let alpha = matches!(channels, 2 | 4);
    let mut ring: std::collections::VecDeque<Vec<[u8; 4]>> = std::collections::VecDeque::new();
    let mut spare: Vec<Vec<[u8; 4]>> = Vec::new();
    // ring の先頭の行が、元の何行目か
    let mut ring_top = 0usize;
    let mut column = vec![[0f32; 4]; sw];
    let mut out = image::RgbaImage::new(w as u32, h as u32);
    let ring_rows = yt.iter().map(|(_, ws)| ws.len()).max().unwrap_or(1);
    note_buffer(ring_rows * sw * 4 + sw * 16 + out.as_raw().len());
    let mut dy = 0usize;
    for sy in 0..sh {
        let row = reader.next_row().ok()??;
        let data = row.data();
        let mut line = spare.pop().unwrap_or_else(|| vec![[0u8; 4]; sw]);
        for (s, p) in line.iter_mut().zip(data.chunks_exact(channels)) {
            let (rgb, a) = match channels {
                4 => ([p[0], p[1], p[2]], p[3]),
                3 => ([p[0], p[1], p[2]], 255),
                2 => ([p[0]; 3], p[1]),
                _ => ([p[0]; 3], 255),
            };
            let m = |c: u8| {
                if alpha {
                    ((u16::from(c) * u16::from(a) + 127) / 255) as u8
                } else {
                    c
                }
            };
            *s = [m(rgb[0]), m(rgb[1]), m(rgb[2]), a];
        }
        ring.push_back(line);
        // 核の届く下の端まで読んだ、縮めた後の行を出す
        while dy < h && yt[dy].0 + yt[dy].1.len() <= sy + 1 {
            let (top, ws) = &yt[dy];
            // 縦（resize の vertical_sample と同じく、列ごとに上の行から順に足す。1 行ずつ頭から回して、どの列も同じ順に足す）
            column.fill([0f32; 4]);
            for (i, &wt) in ws.iter().enumerate() {
                for (t, p) in column.iter_mut().zip(&ring[top + i - ring_top]) {
                    for c in 0..4 {
                        t[c] += f32::from(p[c]) * wt;
                    }
                }
            }
            // 横（horizontal_sample と同じ。0〜255 に収めてから丸める）
            for (x, (left, ws)) in xt.iter().enumerate() {
                let mut s = [0f32; 4];
                for (p, &wt) in column[*left..*left + ws.len()].iter().zip(ws) {
                    for c in 0..4 {
                        s[c] += p[c] * wt;
                    }
                }
                let mut px = s.map(|v| v.clamp(0., 255.).round() as u8);
                if alpha {
                    // unpremultiply と同じ（行き過ぎで α を超えた色は 255 で止める。α が 0 なら色も 0）
                    let a = u16::from(px[3]);
                    for c in &mut px[..3] {
                        *c = (u16::from(*c) * 255 + a / 2)
                            .checked_div(a)
                            .map_or(0, |v| v.min(255) as u8);
                    }
                } else {
                    px[3] = 255;
                }
                *out.get_pixel_mut(x as u32, dy as u32) = image::Rgba(px);
            }
            dy += 1;
            // 次の縮めた後の行の核の上の端より上の行は、もう使わない
            let keep = if dy < h { yt[dy].0 } else { sy + 1 };
            while ring_top < keep {
                if let Some(old) = ring.pop_front() {
                    spare.push(old);
                }
                ring_top += 1;
            }
        }
    }
    (dy == h).then_some(out)
}

/// image::imageops::resize の CatmullRom の重み（image 0.25 の sample.rs の horizontal_sample・vertical_sample と同じ
/// 求め方。f32 の計算の順も同じにする）。元の n 個を m 個に縮めるときの、縮めた後の 1 つごとの `(元の左の端, 重み)`。
/// 核（幅 2 の Catmull-Rom）を縮める比に合わせて広げ、重みはその和で割って揃える
fn catmull_rom_taps(n: usize, m: usize) -> Vec<(usize, Vec<f32>)> {
    let kernel = |x: f32| {
        // bc_cubic_spline(x, 0, 0.5)
        let (b, c) = (0.0f32, 0.5f32);
        let a = x.abs();
        let k = if a < 1.0 {
            (12.0 - 9.0 * b - 6.0 * c) * a.powi(3)
                + (-18.0 + 12.0 * b + 6.0 * c) * a.powi(2)
                + (6.0 - 2.0 * b)
        } else if a < 2.0 {
            (-b - 6.0 * c) * a.powi(3)
                + (6.0 * b + 30.0 * c) * a.powi(2)
                + (-12.0 * b - 48.0 * c) * a
                + (8.0 * b + 24.0 * c)
        } else {
            0.0
        };
        k / 6.0
    };
    let ratio = n as f32 / m as f32;
    let sratio = if ratio < 1.0 { 1.0 } else { ratio };
    let support = 2.0 * sratio;
    (0..m)
        .map(|o| {
            let input = (o as f32 + 0.5) * ratio;
            let left = ((input - support).floor() as i64).clamp(0, n as i64 - 1);
            let right = ((input + support).ceil() as i64).clamp(left + 1, n as i64);
            let input = input - 0.5;
            let mut ws: Vec<f32> = (left..right)
                .map(|i| kernel((i as f32 - input) / sratio))
                .collect();
            let sum: f32 = ws.iter().sum();
            for w in &mut ws {
                *w /= sum;
            }
            (left as usize, ws)
        })
        .collect()
}

/// E2E の状態の出口: 解くときに作った画素の入れ物の、いちばん大きい物（バイト）
pub fn e2e_decode_buffer_peak() -> usize {
    DECODE_BUFFER_PEAK.load(std::sync::atomic::Ordering::Relaxed)
}

fn decode_scaled(path: &Path, width: u32) -> Result<Arc<RenderImage>, ImageCacheError> {
    let bytes = std::fs::read(path).map_err(|e| ImageCacheError::Io(Arc::new(e)))?;
    // 解けなかった理由は、読み込みの失敗と同じ形で返す（描く側は「画像を読めません」を出す）
    let other = |e: image::ImageError| ImageCacheError::Io(Arc::new(std::io::Error::other(e)));
    // EXIF の向きを当ててから縮める（縦の写真を縦に。幅 width は、向きを当てた後の幅）
    // PNG は、行ごとに読んで、描く幅に縮めながら解く（元の大きさの画素を作らない。R146）
    if let Some(mut data) = decode_png_rows(&bytes, width) {
        for pixel in data.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
        }
        return Ok(Arc::new(RenderImage::new([image::Frame::new(data)])));
    }
    let decoded = crate::image_copy::decode_oriented(&bytes).map_err(other)?;
    note_buffer(decoded.as_bytes().len());
    // GPU のテクスチャに収まる幅までにする（縦に長い画面の写しは、幅が小さくても高さが上限を超える）
    let width = width.min(fit_width(decoded.width(), decoded.height()));
    let mut data = if width < decoded.width() {
        // 高さは縦横比のまま（四捨五入。1 画素より小さくしない）
        let height = ((decoded.height() as f64 * width as f64 / decoded.width() as f64).round()
            as u32)
            .max(1);
        let filter = image::imageops::FilterType::CatmullRom;
        if decoded.color().has_alpha() {
            // 透明のある画像は、色に α を掛けてから縮め、縮めた後に α で割り戻す。そのまま縮めると、透明な画素の
            //   隠れた色（黒が多い）が、縁の半透明の画素に混ざって、縁がにじむ（画面の写しの PNG など）
            let mut rgba = decoded.into_rgba8();
            premultiply(&mut rgba);
            let mut out = image::imageops::resize(&rgba, width, height, filter);
            unpremultiply(&mut out);
            out
        } else {
            decoded.resize_exact(width, height, filter).into_rgba8()
        }
    } else {
        decoded.into_rgba8()
    };
    // RGBA から BGRA へ（GPUI の画像の並び。vendor/gpui の img.rs の ImageAssetLoader と同じ）
    for pixel in data.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    Ok(Arc::new(RenderImage::new([image::Frame::new(data)])))
}

/// 本文の SVG を、幅 `width` の画素にして、GPUI の画像（BGRA）にする。高さは縦横比のまま
/// （大きさの欠けた SVG の大きさの決まりは、render_pixmap の中の gpui::svg_with_default_size）
fn render_svg(
    renderer: &gpui::SvgRenderer,
    path: &Path,
    width: u32,
) -> Result<Arc<RenderImage>, ImageCacheError> {
    let bytes = std::fs::read(path).map_err(|e| ImageCacheError::Io(Arc::new(e)))?;
    let other = |e: String| ImageCacheError::Io(Arc::new(std::io::Error::other(e)));
    let size = gpui::size(gpui::DevicePixels(width as i32), gpui::DevicePixels(1));
    let pixmap = renderer
        .render_pixmap(&bytes, gpui::SvgSize::Size(size))
        .map_err(|e| other(e.to_string()))?;
    let (w, h) = (pixmap.width(), pixmap.height());
    let mut data = image::RgbaImage::from_raw(w, h, pixmap.take())
        .ok_or_else(|| other("SVG の画素の大きさが合いません".into()))?;
    // resvg の画素は、色に α を掛けた RGBA。GPUI の画像は、掛けない BGRA（img.rs の swap_rgba_pa_to_bgra と同じ）
    unpremultiply(&mut data);
    for pixel in data.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    Ok(Arc::new(RenderImage::new([image::Frame::new(data)])))
}

/// 色に α を掛ける（四捨五入）
fn premultiply(img: &mut image::RgbaImage) {
    for px in img.as_chunks_mut::<4>().0 {
        let a = u16::from(px[3]);
        for c in &mut px[..3] {
            *c = ((u16::from(*c) * a + 127) / 255) as u8;
        }
    }
}

/// premultiply の逆。縮めたときの行き過ぎ（CatmullRom の負の重み）で α を超えた色は、255 で止める。α が 0 なら色も 0
pub(super) fn unpremultiply(img: &mut image::RgbaImage) {
    for px in img.as_chunks_mut::<4>().0 {
        let a = u16::from(px[3]);
        for c in &mut px[..3] {
            *c = (u16::from(*c) * 255 + a / 2)
                .checked_div(a)
                .map_or(0, |v| v.min(255) as u8);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 行ごとに縮めて解いた PNG（面積の平均）が、元の大きさで解いてから縮めた物（CatmullRom）と、見て分からないほど近い。
    /// 透明な所は透明のまま、半透明の縁に、隠れた色（黒）が混ざらない
    #[test]
    fn png_rows_match_full_decode() {
        let (w, h) = (800u32, 600u32);
        let mut img = image::RgbaImage::new(w, h);
        for (x, y, p) in img.enumerate_pixels_mut() {
            // なめらかな色の移りと、右下の透明な四角（隠れた色は黒）
            let a = if x > 600 && y > 400 { 0 } else { 255 };
            *p = image::Rgba([(x * 255 / w) as u8, (y * 255 / h) as u8, 128, a]);
        }
        let mut bytes = Vec::new();
        image::DynamicImage::ImageRgba8(img.clone())
            .write_to(
                &mut std::io::Cursor::new(&mut bytes),
                image::ImageFormat::Png,
            )
            .unwrap();
        let rows = decode_png_rows(&bytes, 200).expect("行ごとに解ける");
        assert_eq!(rows.dimensions(), (200, 150));
        let full = image::imageops::resize(&img, 200, 150, image::imageops::FilterType::Triangle);
        let mut worst = 0u8;
        for (a, b) in rows.pixels().zip(full.pixels()) {
            // 不透明の所だけ色を比べる（透明の所の色は描かない）
            if a.0[3] == 255 && b.0[3] == 255 {
                for c in 0..3 {
                    worst = worst.max(a.0[c].abs_diff(b.0[c]));
                }
            }
        }
        assert!(worst <= 4, "色が最大 {worst} 違う");
        // 透明な四角の中は透明、縁の半透明の画素の色は黒く濁らない（青は 128 のまま）
        assert_eq!(rows.get_pixel(190, 140).0[3], 0);
        let edge = rows.get_pixel(150, 120);
        assert!(
            edge.0[3] > 0 && edge.0[2] >= 120,
            "縁が濁った: {:?}",
            edge.0
        );
        // 2 倍より小さく縮めるときは、今までどおり（None）
        assert!(decode_png_rows(&bytes, 500).is_none());
    }

    /// 前の道（R146 の前）: 元の大きさで解いて EXIF の向きを当て、描く幅より大きければ、透明のある画像は α を掛けてから
    /// CatmullRom で縮めて α で割り戻し、透明の無い画像はそのまま CatmullRom で縮める（decode_scaled の 2 倍未満の道と同じ）
    fn previous_path(bytes: &[u8], width: u32) -> image::RgbaImage {
        let decoded = crate::image_copy::decode_oriented(bytes).unwrap();
        let width = width.min(fit_width(decoded.width(), decoded.height()));
        if width >= decoded.width() {
            return decoded.into_rgba8();
        }
        let height = ((decoded.height() as f64 * width as f64 / decoded.width() as f64).round()
            as u32)
            .max(1);
        let filter = image::imageops::FilterType::CatmullRom;
        if decoded.color().has_alpha() {
            let mut rgba = decoded.into_rgba8();
            premultiply(&mut rgba);
            let mut out = image::imageops::resize(&rgba, width, height, filter);
            unpremultiply(&mut out);
            out
        } else {
            decoded.resize_exact(width, height, filter).into_rgba8()
        }
    }

    /// 絵を PNG にする。`opaque` なら RGB（α なし）で書く。`orientation` があれば EXIF の向き（1〜8）の eXIf の塊を入れる
    fn png_of(img: &image::RgbaImage, opaque: bool, orientation: Option<u8>) -> Vec<u8> {
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, img.width(), img.height());
        encoder.set_color(if opaque {
            png::ColorType::Rgb
        } else {
            png::ColorType::Rgba
        });
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().unwrap();
        if let Some(o) = orientation {
            // 大きい端の TIFF の頭・IFD 1 つ（項目 1 つ: 0x0112 Orientation、SHORT、1 個）・次の IFD なし
            let mut exif = b"MM\0\x2a\0\0\0\x08\0\x01".to_vec();
            exif.extend_from_slice(&[0x01, 0x12, 0, 3, 0, 0, 0, 1, 0, o, 0, 0]);
            exif.extend_from_slice(&[0, 0, 0, 0]);
            writer.write_chunk(png::chunk::eXIf, &exif).unwrap();
        }
        let data: Vec<u8> = if opaque {
            img.pixels()
                .flat_map(|p| [p.0[0], p.0[1], p.0[2]])
                .collect()
        } else {
            img.as_raw().clone()
        };
        writer.write_image_data(&data).unwrap();
        writer.finish().unwrap();
        out
    }

    /// 縮めて解いた PNG（decode_scaled。2 倍以上縮める PNG は行ごとに読みながら縮める。R146）が、前の道（元の大きさで解いて
    /// から CatmullRom）と同じ絵になる（画素の差 0。重み・足し算の順を resize と同じにしてある。image の版を上げて resize の
    /// 求め方が変わったら、ここで落ちる）。R146 の初めの形は、元の 1 列（1 行）をまるごと 1 つの
    /// 縮めた画素に入れたので、割り切れない比で細かい縞がうなり（モアレ）になった。重なる面積の割合で分ける形（箱の形）
    /// でも、1px の縞のうなりは弱く残った（2026-12-02 のレビュー。前の道は一様な灰色）。基準は、自分で決めた「理想」で
    /// なく、前の道の絵にする。細かい縞・同心円・斜めの細い線・字の入った画面の写しに似せた絵・透明・縦と横で比が違う絵・
    /// EXIF の向きのある絵を、割り切れない比（1/2.5・1/3.125・1/4.7）・割り切れる比（1/2・1/4・1/6）・2 倍未満（1/1.6）で
    #[test]
    fn scaled_png_matches_the_previous_catmull_rom_path() {
        let (sw, sh) = (2000u32, 1500u32);
        let bw = |v: bool| if v { 0u8 } else { 255 };
        let gray = |v: u8| image::Rgba([v, v, v, 255]);
        // (名前, 絵, 透明の無い RGB で書くか, EXIF の向き)
        let figures: Vec<(&str, image::RgbaImage, bool, Option<u8>)> = vec![
            (
                "1px の縦縞",
                image::RgbaImage::from_fn(sw, sh, |x, _| gray(bw(x % 2 == 0))),
                true,
                None,
            ),
            (
                "2px の縦縞",
                image::RgbaImage::from_fn(sw, sh, |x, _| gray(bw((x / 2) % 2 == 0))),
                true,
                None,
            ),
            (
                "1px の横縞",
                image::RgbaImage::from_fn(sw, sh, |_, y| gray(bw(y % 2 == 0))),
                true,
                None,
            ),
            (
                "2px の横縞",
                image::RgbaImage::from_fn(sw, sh, |_, y| gray(bw((y / 2) % 2 == 0))),
                true,
                None,
            ),
            (
                "同心円（外ほど細かい）",
                image::RgbaImage::from_fn(sw, sh, |x, y| {
                    let r2 = (x as f64 - 1000.).powi(2) + (y as f64 - 750.).powi(2);
                    gray((127.5 + 127.5 * (r2 / 900.).sin()) as u8)
                }),
                true,
                None,
            ),
            (
                "斜めの細い線",
                image::RgbaImage::from_fn(sw, sh, |x, y| gray(bw((x + y) % 7 == 0))),
                true,
                None,
            ),
            (
                "字の入った画面の写し",
                image::RgbaImage::from_fn(sw, sh, |x, y| {
                    // 18 行おきの字の行に、縦画・横画に似せた細い線
                    let (line, ly) = (y / 18, y % 18);
                    let ink = ly < 13
                        && (x / 9 + line) % 5 != 0
                        && ((x % 9 < 1) || (ly % 6 == 0 && x % 9 < 6));
                    if ink {
                        image::Rgba([30, 30, 40, 255])
                    } else {
                        image::Rgba([250, 250, 250, 255])
                    }
                }),
                true,
                None,
            ),
            (
                "透明の地の縞の円（縁は半透明）",
                image::RgbaImage::from_fn(sw, sh, |x, y| {
                    let d = ((x as f64 - 1000.).powi(2) + (y as f64 - 750.).powi(2)).sqrt();
                    let a = ((700. - d) * 32.).clamp(0., 255.) as u8;
                    if x % 3 == 0 {
                        image::Rgba([20, 120, 90, a])
                    } else {
                        image::Rgba([255, 255, 255, a])
                    }
                }),
                false,
                None,
            ),
            (
                "縦と横で比が違う縞（2000×777）",
                image::RgbaImage::from_fn(sw, 777, |x, y| gray(bw((x + y / 2) % 2 == 0))),
                true,
                None,
            ),
            (
                "向き 6（90 度回す）の縞",
                image::RgbaImage::from_fn(sw, sh, |x, y| gray(bw((x / 2 + y) % 3 == 0))),
                true,
                Some(6),
            ),
        ];
        let dir = std::env::temp_dir().join(format!("jade-png-previous-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut fails = Vec::new();
        for (i, (name, img, opaque, orientation)) in figures.iter().enumerate() {
            let bytes = png_of(img, *opaque, *orientation);
            // 絵ごとに別の名前（向きの覚えは、ファイルの場所ごと）
            let path = dir.join(format!("f{i}.png"));
            std::fs::write(&path, &bytes).unwrap();
            // 1/2.5・1/3.125・1/4.7（割り切れない）・1/2・1/4・1/6（割り切れる）・1/1.6（2 倍未満。前の道のまま）
            for width in [800u32, 640, 425, 1000, 500, 333, 1250] {
                let want = previous_path(&bytes, width);
                let got = decode_scaled(&path, width).unwrap();
                let size = got.size(0);
                if (size.width.0 as u32, size.height.0 as u32) != want.dimensions() {
                    fails.push(format!(
                        "{name}・幅 {width}: 大きさ {:?}（前の道 {:?}）",
                        (size.width.0, size.height.0),
                        want.dimensions()
                    ));
                    continue;
                }
                let (mut worst, mut at) = (0u8, (0, 0));
                for ((x, y, q), p) in want
                    .enumerate_pixels()
                    .zip(got.as_bytes(0).unwrap().as_chunks::<4>().0)
                {
                    // got は BGRA。α の差と、色の差（α が小さい所は、割り戻しで差が大きく見えるので、α を掛けた値で比べる）
                    let p = [p[2], p[1], p[0], p[3]];
                    let mut d = p[3].abs_diff(q.0[3]);
                    for c in 0..3 {
                        let dc = if q.0[3] >= 64 {
                            p[c].abs_diff(q.0[c])
                        } else {
                            let m =
                                |v: u8, a: u8| ((u16::from(v) * u16::from(a) + 127) / 255) as u8;
                            m(p[c], p[3]).abs_diff(m(q.0[c], q.0[3]))
                        };
                        d = d.max(dc);
                    }
                    if d > worst {
                        (worst, at) = (d, (x, y));
                    }
                }
                if worst > 0 {
                    fails.push(format!(
                        "{name}・幅 {width}: 色の差の最大 {worst}（{at:?}）"
                    ));
                }
            }
        }
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(fails.is_empty(), "前の道と違う:\n{}", fails.join("\n"));
    }

    fn image(w: u32) -> Arc<RenderImage> {
        Arc::new(RenderImage::new([image::Frame::new(
            image::RgbaImage::new(w, 1),
        )]))
    }

    /// 大きい幅で解き直したのが失敗しても、前に出していた画像を残す（「画像を読めません」に替えない）
    #[test]
    fn failed_redecode_keeps_the_shown_image() {
        let old = image(256);
        let mut shown = Some((256, Ok(old.clone())));
        let err = ImageCacheError::Io(Arc::new(std::io::Error::other("壊れた")));
        assert!(
            settle(&mut shown, 512, Err(err)).is_none(),
            "出している画像を捨てました"
        );
        assert!(
            matches!(&shown, Some((256, Ok(i))) if i.id == old.id),
            "前の画像が残っていません"
        );
        // うまく解けたら入れ替え、前の画像を捨てる
        let new = image(512);
        let dropped = settle(&mut shown, 512, Ok(new.clone()));
        assert_eq!(dropped.map(|i| i.id), Some(old.id));
        assert!(matches!(&shown, Some((512, Ok(i))) if i.id == new.id));
    }

    /// 名前が .png・.jpg でも、中身が GIF・WebP（動くことがある）なら縮めて解かない（元の道で、動きを残す）
    #[test]
    fn content_decides_whether_to_scale() {
        let dir = std::env::temp_dir().join(format!("jade-scaled-kind-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let gif = dir.join("anim.png");
        std::fs::write(&gif, b"GIF89a\x01\x00\x01\x00\x00\x00\x00;").unwrap();
        assert!(
            !scalable(&gif),
            "中身が GIF の .png を縮めて解こうとしています"
        );
        let webp = dir.join("anim.jpg");
        std::fs::write(&webp, b"RIFF\x1a\x00\x00\x00WEBPVP8X").unwrap();
        assert!(
            !scalable(&webp),
            "中身が WebP の .jpg を縮めて解こうとしています"
        );
        let png = dir.join("still.png");
        image::RgbImage::new(2, 2).save(&png).unwrap();
        assert!(scalable(&png));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// 本文の SVG は、描く幅を区切りで切り上げた幅で画素にする（図の大きさでは止めず、テクスチャの上限には収める）
    #[test]
    fn svg_is_rasterized_at_the_shown_width() {
        assert_eq!(svg_decode_width(700., (8000., 300.)), 768);
        // 元の幅より大きく描くときも、描く幅で（ぼやけない）
        assert_eq!(svg_decode_width(600., (300., 150.)), 768);
        assert_eq!(svg_decode_width(240., (600., 1200.)), 256);
        // 縦に長い図を広く描くときは、高さがテクスチャの上限に収まる幅にする
        let w = svg_decode_width(1000., (600., 30000.));
        assert!(
            f64::from(w) * 50. <= f64::from(gpui::max_image_side()) + 50.,
            "{w}"
        );
    }

    /// SVG を、頼んだ幅・縦横比のままの画素にし、色に α を掛けない BGRA で返す
    #[test]
    fn svg_is_rendered_to_bgra_at_the_width() {
        let dir = std::env::temp_dir().join(format!("jade-gpui-svg-raster-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("a.svg");
        std::fs::write(
            &p,
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="50"><rect width="100" height="50" fill="#ff0000" fill-opacity="0.5"/></svg>"##,
        )
        .unwrap();
        let renderer = gpui::SvgRenderer::new(std::sync::Arc::new(()));
        let image = render_svg(&renderer, &p, 256).unwrap();
        let size = image.size(0);
        assert_eq!((size.width.0, size.height.0), (256, 128));
        let px = &image.as_bytes(0).unwrap()[..4];
        // 赤（BGRA の 3 番目）は 255 のまま（α を掛けたままだと 128 前後になる）。α は半分
        assert_eq!((px[0], px[1], px[3]), (0, 0, 128), "{px:?}");
        assert!(px[2] >= 254, "{px:?}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// 一番外の svg の CSS の地（style の background）は、図の一番下に敷いて描く（Chromium と同じ。R101）。
    /// 地の無い SVG は、透明のまま
    #[test]
    fn svg_root_css_background_is_painted() {
        let dir = std::env::temp_dir().join(format!("jade-gpui-svg-bg-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let renderer = gpui::SvgRenderer::new(std::sync::Arc::new(()));
        let corner = |style: &str| {
            let p = dir.join("bg.svg");
            std::fs::write(
                &p,
                format!(
                    r##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="50" viewBox="0 0 100 50" style="{style}"><rect x="40" y="20" width="20" height="10" fill="#ff0000"/></svg>"##
                ),
            )
            .unwrap();
            let image = render_svg(&renderer, &p, 256).unwrap();
            image.as_bytes(0).unwrap()[..4].to_vec()
        };
        // BGRA
        assert_eq!(
            corner("width:100px;height:50px;background:#FFFFFF;"),
            vec![255, 255, 255, 255]
        );
        assert_eq!(
            corner("background-color: lightblue"),
            vec![230, 216, 173, 255]
        );
        assert_eq!(
            corner("background: url(x.png) rgb(255, 255, 0) no-repeat"),
            vec![0, 255, 255, 255]
        );
        assert_eq!(corner("background: transparent")[3], 0);
        assert_eq!(corner("")[3], 0);
        // !important の付いた前の宣言は、付いていない後の宣言に負けない
        assert_eq!(
            corner("background:#FFFFFF ! IMPORTANT; background:#000000"),
            vec![255, 255, 255, 255]
        );
        // url の中の ; で宣言を分けない
        assert_eq!(
            corner("background: url('a;b.png') #ffff00"),
            vec![0, 255, 255, 255]
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// viewBox と幅・高さの縦横比が違う図（viewBox が左右に余る）でも、要素の全体（角）を地で塗る（Chromium と同じ）
    #[test]
    fn svg_root_background_covers_the_letterbox() {
        let dir = std::env::temp_dir().join(format!("jade-gpui-svg-bg-lb-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let renderer = gpui::SvgRenderer::new(std::sync::Arc::new(()));
        let p = dir.join("lb.svg");
        // 200×50 の要素に、100×50 の viewBox（左右に 50 ずつ余る）
        std::fs::write(
            &p,
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="50" viewBox="0 0 100 50" style="background:#ffffff"><rect x="40" y="20" width="20" height="10" fill="#ff0000"/></svg>"##,
        )
        .unwrap();
        let image = render_svg(&renderer, &p, 256).unwrap();
        assert_eq!(&image.as_bytes(0).unwrap()[..4], &[255, 255, 255, 255]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// 同じ画像を違う幅で描く 2 つの要素が交互に頼んでも、大きい方に寄せ、待ちをやり直さない。
    /// 大きい方が頼まれなくなったら、小さい方に替える
    #[test]
    fn two_widths_settle_on_the_larger() {
        use std::time::{Duration, Instant};
        let t0 = Instant::now();
        let mut w = None;
        assert!(want(&mut w, 256, t0));
        assert!(want(&mut w, 1024, t0 + Duration::from_millis(1)));
        // 以後、2 つが毎コマ交互に頼む
        for i in 0..20u64 {
            let t = t0 + Duration::from_millis(2 + i * 8);
            assert!(
                !want(&mut w, if i % 2 == 0 { 256 } else { 1024 }, t),
                "{i} 回目で待ちをやり直した"
            );
        }
        assert_eq!(w.unwrap().width, 1024);
        assert_eq!(w.unwrap().since, t0 + Duration::from_millis(1));
        // コマの間が 60ms（窓を出さないとき）でも、大きい方に寄る
        let mut w2 = None;
        for i in 0..20u64 {
            let t = t0 + Duration::from_millis(i * 60);
            want(&mut w2, 256, t);
            want(&mut w2, 1024, t + Duration::from_millis(1));
        }
        assert_eq!(w2.unwrap().width, 1024);
        assert_eq!(w2.unwrap().since, t0 + Duration::from_millis(1));
        // 大きい方が頼まれなくなった（その要素を消した など）: 小さい方に替える
        let late = t0 + Duration::from_millis(1000);
        assert!(want(&mut w, 256, late));
        assert_eq!(w.unwrap().width, 256);
    }

    #[test]
    fn decode_width_rounds_up_and_stops_at_natural() {
        // 区切り（256）で切り上げる（ぼやけない側）
        assert_eq!(decode_width(700., 4000), 768);
        assert_eq!(decode_width(768., 4000), 768);
        assert_eq!(decode_width(769., 4000), 1024);
        // 元の幅は超えない
        assert_eq!(decode_width(700., 500), 500);
        assert_eq!(decode_width(0., 4000), 256);
    }

    #[test]
    fn fit_width_keeps_both_sides_and_area_within_the_texture_limit() {
        // 収まる物は、元の幅のまま
        assert_eq!(fit_width(1200, 16384), 1200);
        // 縦に長い画面の写し: 高さが 16384 に収まる幅（1200 × 16384 / 40000 = 491.5）
        assert_eq!(fit_width(1200, 40000), 491);
        // 横に長い物
        // （倍率を f32 で持つので、境目の 1 画素は切り捨てで下がってよい）
        assert!((16383..=16384).contains(&fit_width(30000, 600)));
        // 縦横とも大きい物は、画素数の上限（64M 画素 = BGRA で 256 MB）で決まる
        //   （単体テストでは装置を作らないので、上限は既定の 16384）
        let w = fit_width(12000, 12000);
        assert!((8191..=8192).contains(&w), "{w}");
        assert!(w as u64 * w as u64 <= gpui::max_image_pixels());
    }

    #[test]
    fn only_still_raster_images_are_scaled() {
        for p in ["a.png", "b.JPG", "c.jpeg", "d.bmp"] {
            assert!(scalable(Path::new(p)), "{p}");
        }
        for p in ["a.gif", "b.webp", "c.svg", "d"] {
            assert!(!scalable(Path::new(p)), "{p}");
        }
    }

    /// 透明のある画像を縮めても、透明な画素の隠れた色（黒）が、縁の半透明の画素ににじまない（白の縁は白のまま、α だけが変わる）
    #[test]
    fn transparent_pixels_do_not_bleed_into_edges() {
        let dir = std::env::temp_dir().join(format!("jade-scaled-alpha-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("half.png");
        // 透明と白の境目を、縮めた後の画素の途中に置く（x = 50 だと、100 → 30 の面積の平均では境目が画素の境に重なり、
        //   半透明の縁ができない。行ごとに縮めて解く PNG の道（decode_png_rows）でも縁を作って確かめる）
        image::RgbaImage::from_fn(100, 10, |x, _| {
            if x < 51 {
                image::Rgba([0, 0, 0, 0])
            } else {
                image::Rgba([255, 255, 255, 255])
            }
        })
        .save(&p)
        .unwrap();
        // 30: 行ごとに縮めて解く道（decode_png_rows）。60: 2 倍より小さく縮めるので、元の大きさで解いてから縮める道
        //   （CatmullRom。PNG のほか、WebP・GIF・JPEG もこの道）
        for width in [30, 60] {
            let img = decode_scaled(&p, width).unwrap();
            let bytes = img.as_bytes(0).unwrap();
            let mut edges = 0;
            for px in bytes.as_chunks::<4>().0 {
                // BGRA。見える画素（α が 1/16 より大きい）は、白のまま
                if px[3] > 16 {
                    assert!(
                        px[..3].iter().all(|&c| c >= 240),
                        "幅 {width}: 縁がにじんでいます: {px:?}"
                    );
                    if px[3] < 250 {
                        edges += 1;
                    }
                }
            }
            assert!(
                edges > 0,
                "幅 {width}: 縁の半透明の画素がありません（試しの画像が確かめになっていない）"
            );
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// 幅 w・高さ h の PNG（RGB）を書く。`orientation` があれば、EXIF の向き（1〜8）を持つ eXIf の塊を IDAT の前に入れる
    fn write_png(path: &Path, w: u32, h: u32, orientation: Option<u8>) {
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, w, h);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().unwrap();
        if let Some(o) = orientation {
            // 大きい端の TIFF の頭・IFD 1 つ（項目 1 つ: 0x0112 Orientation、SHORT、1 個）・次の IFD なし
            let mut exif = b"MM\0\x2a\0\0\0\x08\0\x01".to_vec();
            exif.extend_from_slice(&[0x01, 0x12, 0, 3, 0, 0, 0, 1, 0, o, 0, 0]);
            exif.extend_from_slice(&[0, 0, 0, 0]);
            writer.write_chunk(png::chunk::eXIf, &exif).unwrap();
        }
        let data: Vec<u8> = (0..w * h)
            .flat_map(|i| [(i % w) as u8, (i / w) as u8, 128])
            .collect();
        writer.write_image_data(&data).unwrap();
        writer.finish().unwrap();
        std::fs::write(path, out).unwrap();
    }

    /// 裏のスレッドで一度解いた PNG を、ほかのアプリが向き（EXIF）を付けて書き換えたら、次に解くときは新しい向きで解く
    /// （R146 の足し）。向きの覚え（image_copy::orientation）はスレッドごとにあり、アプリは画面のスレッドの覚えしか
    /// 忘れない（forget_orientations）ので、解くスレッドが古い向きのまま、行ごとに縮める道で解いていた
    #[test]
    fn rewritten_png_orientation_is_read_from_the_file_contents() {
        let dir = std::env::temp_dir().join(format!("jade-scaled-exif-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("turn.png");
        write_png(&p, 400, 200, None);
        // 解くスレッド（アプリの裏のスレッドと同じく、続けて使う）
        let (ask, asked) = std::sync::mpsc::channel::<std::path::PathBuf>();
        let (answer, answered) = std::sync::mpsc::channel();
        let worker = std::thread::spawn(move || {
            for path in asked {
                let size = decode_scaled(&path, 100).unwrap().size(0);
                answer.send((size.width.0, size.height.0)).unwrap();
            }
        });
        ask.send(p.clone()).unwrap();
        assert_eq!(answered.recv().unwrap(), (100, 50));
        // ほかのアプリが、90 度回す向き（6）を付けて書き換える。アプリは、画面のスレッドで向きの覚えを忘れる
        write_png(&p, 400, 200, Some(6));
        crate::image_copy::forget_orientations(std::slice::from_ref(&p));
        ask.send(p.clone()).unwrap();
        assert_eq!(
            answered.recv().unwrap(),
            (100, 200),
            "書き換えた後の向き（縦）で解いていない"
        );
        drop(ask);
        worker.join().unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn decoded_image_is_scaled_to_width_and_keeps_ratio() {
        let dir = std::env::temp_dir().join(format!("jade-scaled-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("a.png");
        image::RgbImage::from_pixel(1000, 500, image::Rgb([10, 20, 30]))
            .save(&p)
            .unwrap();
        let img = decode_scaled(&p, 256).unwrap();
        assert_eq!(
            img.size(0),
            gpui::size(gpui::DevicePixels(256), gpui::DevicePixels(128))
        );
        // BGRA の並び
        assert_eq!(&img.as_bytes(0).unwrap()[..4], &[30, 20, 10, 255]);
        // 元の幅より大きくは広げない
        let full = decode_scaled(&p, 2048).unwrap();
        assert_eq!(full.size(0).width, gpui::DevicePixels(1000));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
