//! jade-rs の E2E（tools/e2e）のための口。アプリが E2E のときだけ呼ぶ。呼ばなければ、ふつうの動きは何も変わらない。
//!
//! - 隠した窓も描く。Windows は見えない窓に WM_PAINT を送らないので、
//!   E2E では窓を出さずに（ユーザーの画面とフォーカスを取らずに）描画とレイアウトを回すため。
//! - 窓が active になった・外れたことを、OS の知らせ無しに起こす（`Window::emulate_activation`。window.rs の中）。
//!   隠した窓は active にならず、GPUI はフォーカスの出来事（on_focus_in など）を active の窓でしか流さないため。
//! - IME で確定した文字を、OS の入力無しに入れる（`Window::commit_text`）。
//! - 描いた結果（四角・文字・下線）を読む（`Window::painted_*`）。Electron 版の E2E が計算済みのスタイルで見ている色と寸法を、
//!   実際に描いたものから確かめるため。
//! - 描いた影・パス（線の形）・色つきの絵（画像・絵文字）、四角の枠線の種類、字の書体・太さ・斜体も読む（`painted_*`）。
//! - 描いた画面の画素を読み戻す（`e2e_request_capture`・`e2e_take_capture`。Windows の DirectX の描画の、表示する前の画）。
//! - 描いた回数（`e2e_frame_count`）と、SVG を画素にした回数（`e2e_svg_render_count`）を数える。
//! - GPU のテクスチャの 1 辺の上限を小さく見せかける（`e2e_set_max_texture_side`）・それより大きいテクスチャを作るのに
//!   失敗させる（`e2e_fail_textures_above`）。アトラスに入れるのに失敗した回数と、同じ物で失敗し直した回数を数える
//!   （`e2e_atlas_failure_count`・`e2e_atlas_repeat_failure_count`）。
//!   上限の小さい装置（Direct3D の機能の水準 10_x）と、割り当ての失敗を、この PC の GPU で起こすため。
//! - `.id(...)` の付いた要素の、前の描画での枠を読む（`painted_elements`）。Electron 版の E2E が DOM の要素を探して
//!   見えるか・どこにあるかを確かめるのと同じことを、アプリの描画のコードに手を入れずにするため。

use std::cell::RefCell;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

use crate::{
    App, BackgroundTag, BorderStyle, Bounds, Corners, Edges, ElementId, Font, FontStyle,
    GlobalElementId, Hsla, Pixels, ScaledPixels, Window, point, px, size,
};

static E2E: AtomicBool = AtomicBool::new(false);

/// E2E の口を開く（E2E のときだけ、起動の初めに 1 回呼ぶ）。
/// 見えない窓も見える窓と同じ間隔で描き、`.id(...)` の付いた要素の枠を描画のたびに覚える
pub fn enable_e2e() {
    E2E.store(true, Ordering::Relaxed);
}

/// E2E の口が開いているか
pub fn e2e_enabled() -> bool {
    E2E.load(Ordering::Relaxed)
}

/// E2E のときに窓の倍率を固定する値（環境変数 `JADE_E2E_SCALE`。1.25 など）。無ければ None（モニターの倍率に合わせる）。
/// 窓を出さない E2E の結果が、PC につながっているモニター（数・主のモニター・倍率）で変わらないように、E2E の側が決めた
/// 倍率で描く。2026-12-02: モニターを 1 台外すと主のモニターの倍率が 125% から 100% に変わり、同じビルドの E2E が 6 件落ちた
pub fn e2e_scale_override() -> Option<f32> {
    if !e2e_enabled() {
        return None;
    }
    std::env::var("JADE_E2E_SCALE")
        .ok()
        .and_then(|s| s.parse::<f32>().ok())
        .filter(|s| *s >= 0.5 && *s <= 4.0)
}

/// 描いた要素（`.id(...)` の付いたもの。論理ピクセル）
#[derive(Debug, Clone)]
pub struct PaintedElement {
    /// 要素の id（`fav-pane`。名前と番号の id は `fav-3`）
    pub id: String,
    /// 親から順の id を `/` でつないだもの（同じ id の要素を見分けるため）
    pub path: String,
    /// 要素の枠
    pub bounds: Bounds<Pixels>,
    /// 切り抜きの後の、見えている枠（何も見えなければ None）
    pub visible: Option<Bounds<Pixels>>,
}

thread_local! {
    /// 描いている途中の要素（描き終えると FRAME に移す）
    static NEXT: RefCell<Vec<PaintedElement>> = RefCell::default();
    /// 前の描画の要素
    static FRAME: RefCell<Vec<PaintedElement>> = RefCell::default();
}

/// 名前で見分けられる id だけを残す（View・FocusHandle などは描くたびに変わり、名前にならない）
fn readable(id: &ElementId) -> bool {
    matches!(
        id,
        ElementId::Name(_)
            | ElementId::NamedInteger(..)
            | ElementId::Integer(_)
            | ElementId::NamedChild(..)
            | ElementId::Path(_)
    )
}

/// div の prepaint から呼ぶ（E2E のときだけ覚える）。jade-rs が自前で持つ要素（スクロールバー）も呼ぶ
pub fn record_element(id: &GlobalElementId, bounds: Bounds<Pixels>, mask: Bounds<Pixels>) {
    if !e2e_enabled() {
        return;
    }
    let Some(own) = id.0.last().filter(|i| readable(i)) else {
        return;
    };
    let v = bounds.intersect(&mask);
    let visible = (v.size.width > px(0.) && v.size.height > px(0.)).then_some(v);
    let path = id
        .0
        .iter()
        .filter(|i| readable(i))
        .map(|i| i.to_string())
        .collect::<Vec<_>>()
        .join("/");
    NEXT.with(|n| {
        n.borrow_mut().push(PaintedElement {
            id: own.to_string(),
            path,
            bounds,
            visible,
        })
    });
}

/// 描き終えたときに呼ぶ（描いた要素・字の書体を、前の描画のものにする）
pub(crate) fn finish_frame() {
    if !e2e_enabled() {
        return;
    }
    FRAMES.fetch_add(1, Ordering::Relaxed);
    log_frame_time();
    NEXT.with(|n| FRAME.with(|f| *f.borrow_mut() = std::mem::take(&mut *n.borrow_mut())));
    NEXT_FONTS.with(|n| FRAME_FONTS.with(|f| *f.borrow_mut() = std::mem::take(&mut *n.borrow_mut())));
}

static FRAMES: AtomicU64 = AtomicU64::new(0);
static SVG_RENDERS: AtomicU64 = AtomicU64::new(0);

/// 起動してから描いた回数（どの窓も。E2E のときだけ数える）
pub fn e2e_frame_count() -> u64 {
    FRAMES.load(Ordering::Relaxed)
}

static KEY_UPS: AtomicU64 = AtomicU64::new(0);

/// 窓に届いた、キーを離した出来事の数（どの窓も。E2E のときだけ数える）
pub fn e2e_key_up_count() -> u64 {
    KEY_UPS.load(Ordering::Relaxed)
}

pub(crate) fn note_key_up() {
    if e2e_enabled() {
        KEY_UPS.fetch_add(1, Ordering::Relaxed);
    }
}

static TRANSLATED_KEYS: std::sync::Mutex<Vec<u16>> = std::sync::Mutex::new(Vec::new());

/// 窓に届いたキーのうち、OS（IME）へ渡した（TranslateMessage を呼んだ）キーの仮想キーコード。渡した順。E2E のときだけ残す
pub fn e2e_translated_keys() -> Vec<u16> {
    TRANSLATED_KEYS.lock().unwrap().clone()
}

pub(crate) fn note_translated_key(vk: u16) {
    if e2e_enabled() {
        TRANSLATED_KEYS.lock().unwrap().push(vk);
    }
}

/// SVG を画素にした回数（svg_renderer の render_pixmap。アイコンも画像も数える。E2E のときだけ数える）
pub fn e2e_svg_render_count() -> u64 {
    SVG_RENDERS.load(Ordering::Relaxed)
}

pub(crate) fn count_svg_render() {
    if e2e_enabled() {
        SVG_RENDERS.fetch_add(1, Ordering::Relaxed);
    }
}

/// 見せかけのテクスチャの 1 辺の上限（0 なら見せかけない）
static MAX_TEXTURE_SIDE: AtomicU32 = AtomicU32::new(0);
/// これより 1 辺が大きいテクスチャは、作るのに失敗したことにする（0 なら失敗させない）
static FAIL_TEXTURE_ABOVE: AtomicU32 = AtomicU32::new(0);
static ATLAS_FAILURES: AtomicU64 = AtomicU64::new(0);
/// 失敗した物の鍵（の hash）と、前に失敗した鍵でもう一度失敗した回数（作り直した回数）
static ATLAS_FAILED_KEYS: Mutex<Option<std::collections::HashSet<u64>>> = Mutex::new(None);
static ATLAS_REPEAT_FAILURES: AtomicU64 = AtomicU64::new(0);
/// 割り当てに失敗した物を、時間が過ぎて（空きができて）試し直した回数
static ATLAS_RETRIES: AtomicU64 = AtomicU64::new(0);
/// 試し直しのときに、画素を作る（build）のに失敗させるか
static FAIL_RETRY_BUILDS: AtomicBool = AtomicBool::new(false);

/// GPU のテクスチャの 1 辺の上限を、装置の上限より小さく見せかける（E2E のときだけ効く。assets.rs の max_image_side）
pub fn e2e_set_max_texture_side(side: u32) {
    if e2e_enabled() {
        MAX_TEXTURE_SIDE.store(side, Ordering::Relaxed);
    }
}

/// 見せかけのテクスチャの 1 辺の上限（E2E で見せかけていなければ None）
pub(crate) fn e2e_max_texture_side() -> Option<u32> {
    let side = MAX_TEXTURE_SIDE.load(Ordering::Relaxed);
    (e2e_enabled() && side > 0).then_some(side)
}

/// 1 辺が `side` より大きいテクスチャを、作るのに失敗したことにする（E2E のときだけ効く。directx_atlas.rs の push_texture）。
/// 装置の上限を読み違えたときや、GPU のメモリが足りないときと同じく、割り当てが None になる
pub fn e2e_fail_textures_above(side: u32) {
    if e2e_enabled() {
        FAIL_TEXTURE_ABOVE.store(side, Ordering::Relaxed);
    }
}

/// 1 辺 `side` のテクスチャを、作るのに失敗したことにするか
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) fn e2e_texture_fails(side: u32) -> bool {
    let above = FAIL_TEXTURE_ABOVE.load(Ordering::Relaxed);
    e2e_enabled() && above > 0 && side > above
}

/// アトラスに入れるのに失敗した回数（大きすぎて断った・割り当てに失敗した。E2E のときだけ数える）。
/// 失敗した物は覚えて作り直さないので、同じ物を描き続けても増えない
pub fn e2e_atlas_failure_count() -> u64 {
    ATLAS_FAILURES.load(Ordering::Relaxed)
}

/// 前に失敗した物を、もう一度作ろうとして失敗した回数（E2E のときだけ数える）。
/// 失敗の数（`e2e_atlas_failure_count`）は、重いときに後から初めて描く字でも増えるので、作り直したかはこちらで見る
pub fn e2e_atlas_repeat_failure_count() -> u64 {
    ATLAS_REPEAT_FAILURES.load(Ordering::Relaxed)
}

/// 割り当てに失敗した物を、時間が過ぎて（テクスチャを捨てて空きができて）試し直した回数（E2E のときだけ数える）。
/// 描くたびに試し直していないかを、この増え方で見る（directx_atlas.rs の RETRY_FAILED_AFTER）
pub fn e2e_atlas_retry_count() -> u64 {
    ATLAS_RETRIES.load(Ordering::Relaxed)
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) fn count_atlas_retry() {
    if e2e_enabled() {
        ATLAS_RETRIES.fetch_add(1, Ordering::Relaxed);
    }
}

/// 割り当てに失敗した物を試し直すときに、画素を作る（build。SVG を画素にする・字を画素にする）のに失敗させる
/// （E2E のときだけ効く。メモリが足りないときは、画素にするのも失敗しうるため）
pub fn e2e_fail_retry_builds(on: bool) {
    if e2e_enabled() {
        FAIL_RETRY_BUILDS.store(on, Ordering::Relaxed);
    }
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) fn e2e_retry_build_fails() -> bool {
    e2e_enabled() && FAIL_RETRY_BUILDS.load(Ordering::Relaxed)
}

/// アトラスに入れるのに失敗したことを数える。`key_hash` は失敗した物の鍵の hash（同じ物の作り直しを見分ける）。
/// `retry` は、前に失敗した物を、時間が過ぎて試し直した失敗（作り直しには数えない。試し直した回数は count_atlas_retry）
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) fn count_atlas_failure(key_hash: u64, retry: bool) {
    if e2e_enabled() {
        if retry {
            return;
        }
        ATLAS_FAILURES.fetch_add(1, Ordering::Relaxed);
        let mut keys = ATLAS_FAILED_KEYS.lock().unwrap_or_else(|e| e.into_inner());
        if !keys.get_or_insert_with(Default::default).insert(key_hash) {
            ATLAS_REPEAT_FAILURES.fetch_add(1, Ordering::Relaxed);
        }
    }
}

/// 1 コマの記録（速さを測る道具 tools/bench-svg が読む）。時刻は起動の初めからのマイクロ秒
#[derive(Debug, Clone, Copy, Default)]
pub struct E2eFrameTime {
    /// 描き終えた時刻
    pub at_us: u64,
    /// `Window::draw` の初めから描き終えるまで（組み立て・prepaint・paint。画像を GPU へ送るのもここ）
    pub draw_us: u32,
    /// `Window::present` の時間（GPU へ描かせて表示へ回す）。まだ present していなければ 0
    pub present_us: u32,
}

/// SVG を画素にした 1 回の記録（svg_renderer の render_pixmap）
#[derive(Debug, Clone, Copy, Default)]
pub struct E2eSvgRender {
    /// 終えた時刻（起動の初めからのマイクロ秒）
    pub at_us: u64,
    /// 図を読み、画素にするまでの時間
    pub took_us: u64,
    /// 作ろうとした画素の幅（作れなかったときも、求めた大きさ）
    pub width: u32,
    /// 作ろうとした画素の高さ
    pub height: u32,
    /// 画素を作れたか（大きすぎて作れないと false）
    pub ok: bool,
}

static EPOCH: std::sync::LazyLock<std::time::Instant> =
    std::sync::LazyLock::new(std::time::Instant::now);
/// 覚えておくコマの数の上限（古いものから捨てる。60 コマ/秒で 2 分ほど）
const FRAME_LOG_CAP: usize = 8192;
static FRAME_LOG: Mutex<std::collections::VecDeque<E2eFrameTime>> =
    Mutex::new(std::collections::VecDeque::new());
static SVG_LOG: Mutex<Vec<E2eSvgRender>> = Mutex::new(Vec::new());

thread_local! {
    /// いま描いているコマの初めの時刻
    static DRAW_START: std::cell::Cell<Option<std::time::Instant>> = const { std::cell::Cell::new(None) };
}

fn now_us() -> u64 {
    EPOCH.elapsed().as_micros() as u64
}

/// `Window::draw` の初めに呼ぶ
pub(crate) fn begin_frame() {
    if e2e_enabled() {
        let _ = *EPOCH;
        DRAW_START.with(|s| s.set(Some(std::time::Instant::now())));
    }
}

/// 描き終えたときに、そのコマの時間を残す（finish_frame から呼ぶ）
fn log_frame_time() {
    let Some(start) = DRAW_START.with(|s| s.take()) else {
        return;
    };
    let draw_us = start.elapsed().as_micros().min(u32::MAX as u128) as u32;
    if let Ok(mut log) = FRAME_LOG.lock() {
        if log.len() >= FRAME_LOG_CAP {
            log.pop_front();
        }
        log.push_back(E2eFrameTime {
            at_us: now_us(),
            draw_us,
            present_us: 0,
        });
    }
}

/// `Window::present` の時間を、最後のコマに付ける
pub(crate) fn log_present(took: std::time::Duration) {
    if !e2e_enabled() {
        return;
    }
    if let Ok(mut log) = FRAME_LOG.lock()
        && let Some(last) = log.back_mut()
    {
        last.present_us = took.as_micros().min(u32::MAX as u128) as u32;
    }
}

/// 時刻 `since_us` より後に描き終えたコマの記録
pub fn e2e_frame_times(since_us: u64) -> Vec<E2eFrameTime> {
    FRAME_LOG
        .lock()
        .map(|log| log.iter().filter(|f| f.at_us > since_us).copied().collect())
        .unwrap_or_default()
}

/// 起動の初めからの、いまの時刻（マイクロ秒。e2e_frame_times の since に使う）
pub fn e2e_now_us() -> u64 {
    now_us()
}

/// SVG を画素にした記録の全部
pub fn e2e_svg_renders() -> Vec<E2eSvgRender> {
    SVG_LOG.lock().map(|l| l.clone()).unwrap_or_default()
}

/// jade-rs: アプリが自分で SVG を画素にしたときに、GPUI の SVG の描き方と同じく数えて残す（画像のタブ・拡大表示の
/// 粗い絵と細かい絵。apps/jade-gpui の editor/svg_tiles.rs）。E2E でなければ何もしない
pub fn e2e_note_svg_render(took: std::time::Duration, width: u32, height: u32, ok: bool) {
    count_svg_render();
    log_svg_render(took, width, height, ok);
}

pub(crate) fn log_svg_render(took: std::time::Duration, width: u32, height: u32, ok: bool) {
    if !e2e_enabled() {
        return;
    }
    if let Ok(mut log) = SVG_LOG.lock() {
        log.push(E2eSvgRender {
            at_us: now_us(),
            took_us: took.as_micros() as u64,
            width,
            height,
            ok,
        });
    }
}

/// 字の書体（描いた字ごとに覚える）
#[derive(Debug, Clone, PartialEq)]
pub struct GlyphFont {
    /// 書体の名前
    pub family: String,
    /// 太さ（400 がふつう、700 が太字）
    pub weight: f32,
    /// 斜体か（italic・oblique）
    pub italic: bool,
    /// 字の大きさ（論理ピクセル。CSS の font-size にあたる）
    pub size: f32,
    /// この字の文字（行の文字のうち、字の頭の位置の 1 字。text_system/line.rs の paint_line で描いたときだけ。
    ///   字の突き合わせの道具 tools/parity-text が、場所でなく文字で合わせるため）
    pub text: Option<String>,
}

thread_local! {
    /// 描いている行の文字（text_system/line.rs の ShapedLine・WrappedLine の paint の間だけ）
    static LINE_TEXT: RefCell<Option<crate::SharedString>> = RefCell::default();
    /// 次に描く字の文字（paint_line が、字を描く直前に行の文字から拾う）
    static GLYPH_TEXT: RefCell<Option<String>> = RefCell::default();
    static NEXT_FONTS: RefCell<Vec<(Bounds<ScaledPixels>, GlyphFont)>> = RefCell::default();
    static FRAME_FONTS: RefCell<Vec<(Bounds<ScaledPixels>, GlyphFont)>> = RefCell::default();
}

/// 行を描く間、その行の文字を覚える（text_system/line.rs。E2E のときだけ）。描き終えたら忘れる
pub(crate) fn with_line_text<R>(text: &crate::SharedString, paint: impl FnOnce() -> R) -> R {
    if !e2e_enabled() {
        return paint();
    }
    LINE_TEXT.with(|t| *t.borrow_mut() = Some(text.clone()));
    let out = paint();
    LINE_TEXT.with(|t| *t.borrow_mut() = None);
    GLYPH_TEXT.with(|t| *t.borrow_mut() = None);
    out
}

/// 次に描く字の、行の中の位置（UTF-8 の位置。text_system/line.rs の paint_line が、字を描く直前に呼ぶ）
pub(crate) fn set_glyph_index(index: usize) {
    if !e2e_enabled() {
        return;
    }
    let ch = LINE_TEXT.with(|t| {
        t.borrow()
            .as_ref()
            .and_then(|s| s.get(index..))
            .and_then(|s| s.chars().next())
            .map(String::from)
    });
    GLYPH_TEXT.with(|t| *t.borrow_mut() = ch);
}

/// 字を描いたときに呼ぶ（window.rs の paint_glyph。E2E のときだけ覚える）
pub(crate) fn record_glyph_font(bounds: Bounds<ScaledPixels>, font: &Font, size: Pixels) {
    if !e2e_enabled() {
        return;
    }
    let f = GlyphFont {
        family: font.family.to_string(),
        weight: font.weight.0,
        italic: font.style != FontStyle::Normal,
        size: f32::from(size),
        text: GLYPH_TEXT.with(|t| t.borrow_mut().take()),
    };
    NEXT_FONTS.with(|n| n.borrow_mut().push((bounds, f)));
}

/// 描いた画面の画素（表示する前の画。左上から 1 行ずつ、1 画素 4 バイトの B・G・R・A。物理ピクセル）
#[derive(Debug, Clone)]
pub struct Captured {
    /// 幅（物理ピクセル）
    pub width: u32,
    /// 高さ（物理ピクセル）
    pub height: u32,
    /// 画素（B・G・R・A。A は掛け合わせ済み）
    pub bgra: Vec<u8>,
}

static CAPTURE_WANTED: AtomicBool = AtomicBool::new(false);
static CAPTURED: Mutex<Option<Captured>> = Mutex::new(None);

/// 次の描画の画素を写し取るよう頼む（描いた後に e2e_take_capture で受け取る）
pub fn e2e_request_capture() {
    CAPTURE_WANTED.store(true, Ordering::Relaxed);
}

/// 写し取った画素を受け取る（まだ無ければ None）
pub fn e2e_take_capture() -> Option<Captured> {
    CAPTURED.lock().unwrap_or_else(|e| e.into_inner()).take()
}

/// 描画の側（Windows の DirectX）が、表示する前に呼ぶ。頼まれていれば true（頼みは消す）
#[allow(dead_code)]
pub(crate) fn take_capture_request() -> bool {
    e2e_enabled() && CAPTURE_WANTED.swap(false, Ordering::Relaxed)
}

#[allow(dead_code)]
pub(crate) fn store_capture(c: Captured) {
    *CAPTURED.lock().unwrap_or_else(|e| e.into_inner()) = Some(c);
}

/// 前の描画で描いた要素（`.id(...)` の付いたもの。描いた順）
pub fn painted_elements() -> Vec<PaintedElement> {
    FRAME.with(|f| f.borrow().clone())
}

/// 描いた四角（論理ピクセル。見えている部分だけ）
#[derive(Debug, Clone)]
pub struct PaintedQuad {
    /// 描いた順（後のものほど上）
    pub order: u32,
    /// 四角の枠（はみ出して切られた部分を含む）
    pub bounds: Bounds<Pixels>,
    /// 切られた後の、見えている枠
    pub visible: Bounds<Pixels>,
    /// 一色の地（グラデーションなどは None）
    pub background: Option<Hsla>,
    /// 枠線の色
    pub border_color: Hsla,
    /// 枠線の太さ
    pub border_widths: Edges<Pixels>,
    /// 角の丸み
    pub corner_radii: Corners<Pixels>,
    /// 枠線の種類（solid・dashed・dotted）
    pub border_style: &'static str,
}

/// 描いた影（論理ピクセル。見えている部分だけ）
#[derive(Debug, Clone)]
pub struct PaintedShadow {
    /// 描いた順
    pub order: u32,
    /// 影の枠（ぼかす前）
    pub bounds: Bounds<Pixels>,
    /// 見えている枠
    pub visible: Bounds<Pixels>,
    /// ぼかしの半径
    pub blur_radius: Pixels,
    /// 角の丸み
    pub corner_radii: Corners<Pixels>,
    /// 影の色
    pub color: Hsla,
}

/// 描いたパス（線の形。切り口の三角・矢印など。論理ピクセル。見えている部分だけ）
#[derive(Debug, Clone)]
pub struct PaintedPath {
    /// 描いた順
    pub order: u32,
    /// パスを囲む枠
    pub bounds: Bounds<Pixels>,
    /// 見えている枠
    pub visible: Bounds<Pixels>,
    /// 一色の塗り（グラデーションなどは None）
    pub color: Option<Hsla>,
}

/// 描いた色つきの絵（画像・絵文字。論理ピクセル。見えている部分だけ）
#[derive(Debug, Clone)]
pub struct PaintedImage {
    /// 描いた順
    pub order: u32,
    /// 絵の枠
    pub bounds: Bounds<Pixels>,
    /// 見えている枠
    pub visible: Bounds<Pixels>,
    /// 白黒にしたか
    pub grayscale: bool,
    /// 不透明度
    pub opacity: f32,
}

/// 描いた文字の 1 字分（論理ピクセル。見えている部分だけ）
#[derive(Debug, Clone)]
pub struct PaintedGlyph {
    /// 描いた順
    pub order: u32,
    /// 字の枠（切り抜く前。見えている枠より大きければ、字の一部が切れている）
    pub bounds: Bounds<Pixels>,
    /// 見えている枠
    pub visible: Bounds<Pixels>,
    /// 文字の色
    pub color: Hsla,
    /// 字の書体（字として描いたもの。アイコンなどの絵は None）
    pub font: Option<GlyphFont>,
}

/// 描いた下線（論理ピクセル）
#[derive(Debug, Clone)]
pub struct PaintedUnderline {
    /// 描いた順
    pub order: u32,
    /// 見えている枠
    pub visible: Bounds<Pixels>,
    /// 線の色
    pub color: Hsla,
    /// 線の太さ
    pub thickness: Pixels,
    /// 波線か
    pub wavy: bool,
}

fn unscale(b: Bounds<ScaledPixels>, k: f32) -> Bounds<Pixels> {
    Bounds {
        origin: point(px(b.origin.x.0 / k), px(b.origin.y.0 / k)),
        size: size(px(b.size.width.0 / k), px(b.size.height.0 / k)),
    }
}

/// 見えている部分（切り抜きとの重なり）。何も見えなければ None
fn visible_part(b: Bounds<ScaledPixels>, mask: Bounds<ScaledPixels>, k: f32) -> Option<Bounds<Pixels>> {
    let v = b.intersect(&mask);
    (v.size.width.0 > 0. && v.size.height.0 > 0.).then(|| unscale(v, k))
}

impl Window {
    /// IME で確定した文字のように、今の入力先（フォーカスのある編集欄）へ文字を入れる。入力先が無ければ false
    pub fn commit_text(&mut self, text: &str, cx: &mut App) -> bool {
        let Some(mut handler) = self.platform_window.take_input_handler() else {
            return false;
        };
        handler.dispatch_input(text, self, cx);
        self.platform_window.set_input_handler(handler);
        true
    }

    /// 前の描画で描いた四角（描いた順）
    pub fn painted_quads(&self) -> Vec<PaintedQuad> {
        let k = self.scale_factor();
        let s = &self.rendered_frame.scene;
        s.quads
            .iter()
            .filter_map(|q| {
                let visible = visible_part(q.bounds, q.content_mask.bounds, k)?;
                let wk = |v: ScaledPixels| px(v.0 / k);
                Some(PaintedQuad {
                    order: q.order,
                    bounds: unscale(q.bounds, k),
                    visible,
                    background: (q.background.tag == BackgroundTag::Solid
                        && q.background.solid.a > 0.)
                        .then_some(q.background.solid),
                    border_color: q.border_color,
                    border_widths: Edges {
                        top: wk(q.border_widths.top),
                        right: wk(q.border_widths.right),
                        bottom: wk(q.border_widths.bottom),
                        left: wk(q.border_widths.left),
                    },
                    corner_radii: Corners {
                        top_left: wk(q.corner_radii.top_left),
                        top_right: wk(q.corner_radii.top_right),
                        bottom_right: wk(q.corner_radii.bottom_right),
                        bottom_left: wk(q.corner_radii.bottom_left),
                    },
                    border_style: match q.border_style {
                        BorderStyle::Solid => "solid",
                        BorderStyle::Dashed => "dashed",
                        BorderStyle::Dotted => "dotted",
                    },
                })
            })
            .collect()
    }

    /// 前の描画で描いた文字（1 字ずつ。描いた順）
    pub fn painted_glyphs(&self) -> Vec<PaintedGlyph> {
        let k = self.scale_factor();
        let fonts = FRAME_FONTS.with(|f| f.borrow().clone());
        let font_of = |b: Bounds<ScaledPixels>| fonts.iter().find(|(fb, _)| *fb == b).map(|(_, f)| f.clone());
        self.rendered_frame
            .scene
            .monochrome_sprites
            .iter()
            .filter_map(|g| {
                Some(PaintedGlyph {
                    order: g.order,
                    bounds: unscale(g.bounds, k),
                    visible: visible_part(g.bounds, g.content_mask.bounds, k)?,
                    color: g.color,
                    font: font_of(g.bounds),
                })
            })
            .collect()
    }

    /// 前の描画で描いた影（描いた順）
    pub fn painted_shadows(&self) -> Vec<PaintedShadow> {
        let k = self.scale_factor();
        let wk = |v: ScaledPixels| px(v.0 / k);
        self.rendered_frame
            .scene
            .shadows
            .iter()
            .filter_map(|s| {
                Some(PaintedShadow {
                    order: s.order,
                    bounds: unscale(s.bounds, k),
                    visible: visible_part(s.bounds, s.content_mask.bounds, k)?,
                    blur_radius: wk(s.blur_radius),
                    corner_radii: Corners {
                        top_left: wk(s.corner_radii.top_left),
                        top_right: wk(s.corner_radii.top_right),
                        bottom_right: wk(s.corner_radii.bottom_right),
                        bottom_left: wk(s.corner_radii.bottom_left),
                    },
                    color: s.color,
                })
            })
            .collect()
    }

    /// 前の描画で描いたパス（描いた順）
    pub fn painted_paths(&self) -> Vec<PaintedPath> {
        let k = self.scale_factor();
        self.rendered_frame
            .scene
            .paths
            .iter()
            .filter_map(|p| {
                Some(PaintedPath {
                    order: p.order,
                    bounds: unscale(p.bounds, k),
                    visible: visible_part(p.bounds, p.content_mask.bounds, k)?,
                    color: (p.color.tag == BackgroundTag::Solid).then_some(p.color.solid),
                })
            })
            .collect()
    }

    /// 前の描画で描いた色つきの絵（描いた順）
    pub fn painted_images(&self) -> Vec<PaintedImage> {
        let k = self.scale_factor();
        self.rendered_frame
            .scene
            .polychrome_sprites
            .iter()
            .filter_map(|p| {
                Some(PaintedImage {
                    order: p.order,
                    bounds: unscale(p.bounds, k),
                    visible: visible_part(p.bounds, p.content_mask.bounds, k)?,
                    grayscale: p.grayscale,
                    opacity: p.opacity,
                })
            })
            .collect()
    }

    /// 前の描画で描いた下線（描いた順）
    pub fn painted_underlines(&self) -> Vec<PaintedUnderline> {
        let k = self.scale_factor();
        self.rendered_frame
            .scene
            .underlines
            .iter()
            .filter_map(|u| {
                Some(PaintedUnderline {
                    order: u.order,
                    visible: visible_part(u.bounds, u.content_mask.bounds, k)?,
                    color: u.color,
                    thickness: px(u.thickness.0 / k),
                    wavy: u.wavy != 0,
                })
            })
            .collect()
    }
}

/// E2E のときのクリップボード（このプロセスの中だけ）。OS のクリップボードはユーザーのものなので、E2E では読み書きしない
static CLIPBOARD: std::sync::Mutex<Option<crate::ClipboardItem>> = std::sync::Mutex::new(None);

/// E2E のクリップボードに入れる（Windows の write_to_clipboard が、E2E のときに呼ぶ）
pub fn e2e_write_clipboard(item: crate::ClipboardItem) {
    *CLIPBOARD.lock().unwrap_or_else(|e| e.into_inner()) = Some(item);
}

/// E2E のクリップボードの中身
pub fn e2e_read_clipboard() -> Option<crate::ClipboardItem> {
    CLIPBOARD.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// E2E で、エクスプローラーから持ってきたファイルの並びを作る（`FileDropEvent::Entered` に渡す。`ExternalPaths` の中身は crate の外から作れないため）
pub fn e2e_external_paths(paths: Vec<std::path::PathBuf>) -> crate::ExternalPaths {
    crate::ExternalPaths(paths.into())
}

impl Window {
    /// 今のマウスの位置で、窓が OS に頼むポインターの形（`reset_cursor_style` と同じ求め方。頼むものが無ければ Arrow）。
    /// ポインターは OS が描くので、描いたものからは読めない。jade-rs の E2E が、文字の上のポインターを確かめるのに使う
    pub fn e2e_cursor_style(&self) -> crate::CursorStyle {
        self.rendered_frame
            .cursor_style(self)
            .unwrap_or(crate::CursorStyle::Arrow)
    }
}

/// jade-rs: 生きているアトラスのテクスチャの数とバイト数（作ったときに足し、捨てたとき（Drop）に引く）。
/// 画像を捨てても、同じテクスチャにほかの画像が残っていればテクスチャは残るので、操作をくり返して増え続けないかを見る
static ATLAS_TEXTURES: AtomicU64 = AtomicU64::new(0);
static ATLAS_TEXTURE_BYTES: AtomicU64 = AtomicU64::new(0);

/// E2E でないときも数える（テクスチャを作る・捨てる時だけの、原子的な足し引き 1 つ。E2E を有効にする前に作ったテクスチャも
/// 数え、捨てたときに引き過ぎないように）
pub(crate) fn note_atlas_texture(bytes: u64, alive: bool) {
    if alive {
        ATLAS_TEXTURES.fetch_add(1, Ordering::Relaxed);
        ATLAS_TEXTURE_BYTES.fetch_add(bytes, Ordering::Relaxed);
    } else {
        ATLAS_TEXTURES.fetch_sub(1, Ordering::Relaxed);
        ATLAS_TEXTURE_BYTES.fetch_sub(bytes, Ordering::Relaxed);
    }
}

/// 生きているアトラスのテクスチャの（数, バイト数）
pub fn e2e_atlas_textures() -> (u64, u64) {
    (
        ATLAS_TEXTURES.load(Ordering::Relaxed),
        ATLAS_TEXTURE_BYTES.load(Ordering::Relaxed),
    )
}

// ---------- 画面のスレッドの仕事の区間（jade-rs の R162） ----------
//
// 止まりの計器（jade-gpui の app/e2e/mod.rs の stall）が、一番長い止まりの間に画面のスレッドでしていた仕事を出すのに使う。
// アプリの区間（jade-gpui の jank.rs が、ここを名前を変えて出す）と、GPUI の中の区間（1 コマを作る・画面に送る・入力を配る）を、
// 同じ記録・同じ入れ子の深さに入れる（アプリの画面の組み立ては、GPUI の「1 コマを作る」の中に入る）。
// ふだん（E2E でない）は e2e_enable_spans を呼ばないので、e2e_span は何も記録しない（thread_local の bool を 1 つ読むだけ）

/// 覚えておく区間の数（古い物から捨てる）
const SPANS_KEEP: usize = 4096;

/// 終わった区間
#[derive(Clone, Debug)]
pub struct E2eSpan {
    /// 区間の名前
    pub name: &'static str,
    /// 入れ子の深さ（0 が一番外）
    pub depth: usize,
    /// 始まり
    pub start: std::time::Instant,
    /// 終わり
    pub end: std::time::Instant,
}

thread_local! {
    static SPANS_ON: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static SPANS_DEPTH: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static SPANS_DONE: RefCell<std::collections::VecDeque<E2eSpan>> =
        const { RefCell::new(std::collections::VecDeque::new()) };
}

/// このスレッド（画面のスレッド）で、区間の記録を始める（E2E の始めに 1 回）
pub fn e2e_enable_spans() {
    SPANS_ON.with(|o| o.set(true));
}

/// 区間の始まり。返した物を落とすと終わる
pub fn e2e_span(name: &'static str) -> E2eSpanGuard {
    if !SPANS_ON.with(std::cell::Cell::get) {
        return E2eSpanGuard(None);
    }
    let depth = SPANS_DEPTH.with(|d| {
        let v = d.get();
        d.set(v + 1);
        v
    });
    E2eSpanGuard(Some((name, depth, std::time::Instant::now())))
}

/// 区間（落とすと終わる）
pub struct E2eSpanGuard(Option<(&'static str, usize, std::time::Instant)>);

impl Drop for E2eSpanGuard {
    fn drop(&mut self) {
        let Some((name, depth, start)) = self.0.take() else {
            return;
        };
        SPANS_DEPTH.with(|d| d.set(depth));
        SPANS_DONE.with(|q| {
            let mut q = q.borrow_mut();
            if q.len() >= SPANS_KEEP {
                q.pop_front();
            }
            q.push_back(E2eSpan {
                name,
                depth,
                start,
                end: std::time::Instant::now(),
            });
        });
    }
}

/// `from`〜`to` に重なった区間（1ms 以上の物。始まりの順）
pub fn e2e_spans_between(from: std::time::Instant, to: std::time::Instant) -> Vec<E2eSpan> {
    SPANS_DONE.with(|q| {
        let mut v: Vec<E2eSpan> = q
            .borrow()
            .iter()
            .filter(|s| s.end > from && s.start < to)
            .filter(|s| s.end.duration_since(s.start).as_secs_f64() >= 0.001)
            .cloned()
            .collect();
        v.sort_by_key(|s| s.start);
        v
    })
}
