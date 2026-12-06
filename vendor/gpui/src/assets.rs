use crate::{DevicePixels, Pixels, Result, SharedString, Size, size};
use smallvec::SmallVec;

use image::{Delay, Frame};
use std::{
    borrow::Cow,
    fmt,
    hash::Hash,
    sync::atomic::{AtomicU32, AtomicUsize, Ordering::SeqCst},
};

/// A source of assets for this app to use.
pub trait AssetSource: 'static + Send + Sync {
    /// Load the given asset from the source path.
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>>;

    /// List the assets at the given path.
    fn list(&self, path: &str) -> Result<Vec<SharedString>>;
}

impl AssetSource for () {
    fn load(&self, _path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        Ok(None)
    }

    fn list(&self, _path: &str) -> Result<Vec<SharedString>> {
        Ok(vec![])
    }
}

/// jade-rs: 装置のテクスチャの 1 辺の上限（directx_devices.rs が、装置を作ったときに機能の水準から決めて入れる）。
/// 装置を作る前と、ほかの OS では 16384（Direct3D 11・Metal の上限）
static DEVICE_MAX_IMAGE_SIDE: AtomicU32 = AtomicU32::new(16384);

/// jade-rs: 装置のテクスチャの 1 辺の上限を入れる（装置を作るたびに呼ぶ。装置を失って作り直したときも）
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) fn set_device_max_image_side(side: u32) {
    DEVICE_MAX_IMAGE_SIDE.store(side, SeqCst);
}

/// jade-rs: 画素にする画像の 1 辺の上限。GPU のテクスチャの上限（Direct3D の機能の水準 11_x は 16384、10_x は 8192）。
/// これを超える画像は、テクスチャにできず描けないので、読む側（SVG を画素にする・写真を縮めて読む）がこの中に収める。
/// 元は 16384 の決め打ちで、10_x の装置では 8192〜16384 の画像のテクスチャを作れず、描くたびに作り直して失敗した。
/// E2E では、小さく見せかけられる（e2e.rs の e2e_set_max_texture_side）
pub fn max_image_side() -> u32 {
    let device = DEVICE_MAX_IMAGE_SIDE.load(SeqCst);
    crate::e2e::e2e_max_texture_side().map_or(device, |e2e| device.min(e2e))
}

/// jade-rs: 画素にする画像 1 枚の画素数の上限。BGRA で 256 MB（64M 画素）と、1 辺の上限の 2 乗の小さい方。
/// 1 辺の上限だけだと 16384×16384 で 1 枚 1 GB になり、メモリ（解いた画素と GPU のテクスチャの両方に持つ）が足りなくなる。
/// 縦横どちらかに長い図（30000×600 など）は、1 辺の上限の方が先に効き、この上限には届かない
pub fn max_image_pixels() -> u64 {
    let side = max_image_side() as u64;
    (64 * 1024 * 1024).min(side * side)
}

/// jade-rs: 大きさ `width`×`height` の画像を、倍率 `wanted` で画素にしたいときに使う倍率。
/// 1 辺が max_image_side() まで・画素数が max_image_pixels() までに収まるよう、`wanted` より小さくする（大きくはしない）
pub fn fit_image_scale(width: f32, height: f32, wanted: f32) -> f32 {
    if !(width > 0. && height > 0.) {
        return wanted;
    }
    let side = max_image_side() as f32;
    let by_side = (side / width).min(side / height);
    let by_area = (max_image_pixels() as f64 / (width as f64 * height as f64)).sqrt() as f32;
    wanted.min(by_side).min(by_area)
}

/// jade-rs: 幅・高さの片方か両方を持たない SVG に大きさを付ける（一番外の svg の頭の札の width・height を書き換える）。
/// usvg は、無い所を中身の外接の大きさにする。Electron 版（Chromium の img）で測った決まり
/// （tools/bench-svg/probe-sizes-electron.mjs。2026-11-30、R88）に、次のとおり合わせる:
/// - 幅と高さがあれば、そのまま（書き換えない）
/// - 片方だけなら、もう片方は viewBox の縦横比で決め、viewBox が無ければ既定（幅 300・高さ 150）
/// - どちらも無く viewBox も無ければ 300×150（Electron 版の panzoom.js 10 行の FALLBACK_SIZE もこの大きさ）
/// - どちらも無く viewBox があれば、viewBox の大きさ（書き換えない）。ここだけは Electron 版に合わせない。
///   Electron 版は、縦横比を保って 300×150 に収める（12000×400 の図は 300×10）ので、図が読めない。
///   本文では 1.6px につぶれて見えない（style.css 693 行の max-width: 100% が、縮む枠の中で決まらないため）
/// - % の幅・高さは、無いものとみなす。px 以外の単位（cm・em など）は、usvg に任せる（書き換えない）
///
/// あわせて、一番外の svg の CSS の地（style の background・background-color）を、図の一番下に敷く（svg_with_root_background）
pub fn svg_with_default_size(bytes: &[u8]) -> Cow<'_, [u8]> {
    match svg_with_size(bytes) {
        Cow::Borrowed(b) => svg_with_root_background(b),
        Cow::Owned(v) => Cow::Owned(svg_with_root_background(&v).into_owned()),
    }
}

/// jade-rs: 一番外の svg の CSS の地（style の `background`・`background-color`）を、図の一番下に、図の全体（viewBox。
/// 無ければ 100%）を覆う四角として敷く。resvg は CSS の地を描かないが、Chromium（Electron 版）は img の SVG でも描く
/// （PlantUML の図は style="…background:#FFFFFF;" を持ち、地が無いと、暗いテーマで黒い線と字が地に埋もれて読めない。R101）。
/// 色の書き方（色の名前・#rgb・#rrggbb・rgb()・transparent）は svgtypes で読む。読めない・透明なら敷かない
pub fn svg_with_root_background(bytes: &[u8]) -> Cow<'_, [u8]> {
    let Some(tag) = root_svg_tag(bytes) else {
        return Cow::Borrowed(bytes);
    };
    let head = &bytes[tag.clone()];
    // 中身を持たない svg（<svg …/>）には敷かない
    if head.last() == Some(&b'/') {
        return Cow::Borrowed(bytes);
    }
    let Some(color) = svg_attr(head, b"style").and_then(|(_, v)| style_background(v)) else {
        return Cow::Borrowed(bytes);
    };
    // 図の全体を覆う。viewBox と幅・高さの縦横比が違う図は、viewBox の外（左右か上下の余り）も要素の中なので、
    //   viewBox より十分大きく敷く（はみ出した分は、一番外の svg が切り取る。Chromium は要素の全体を塗る）
    let (x, y, w, h) = svg_attr(head, b"viewBox")
        .and_then(|(_, v)| view_box(v))
        .map_or_else(
            || ("0".to_owned(), "0".to_owned(), "100%".to_owned(), "100%".to_owned()),
            |[x, y, w, h]| {
                let (mx, my) = (w * 10., h * 10.);
                (
                    (x - mx).to_string(),
                    (y - my).to_string(),
                    (w + 2. * mx).to_string(),
                    (h + 2. * my).to_string(),
                )
            },
        );
    let rect = format!(
        // 色は style 属性に書く（属性に書くと、図の中の <style> の rect{fill:…} に負ける。CSS は style 属性が強い）
        r#"<rect x="{x}" y="{y}" width="{w}" height="{h}" style="fill:rgb({},{},{});fill-opacity:{};stroke:none"/>"#,
        color.red,
        color.green,
        color.blue,
        f32::from(color.alpha) / 255.
    );
    // 頭の札の「>」の直後（最初の子より前 = 一番下）に入れる
    let at = tag.end + 1;
    let mut out = Vec::with_capacity(bytes.len() + rect.len());
    out.extend_from_slice(&bytes[..at]);
    out.extend_from_slice(rect.as_bytes());
    out.extend_from_slice(&bytes[at..]);
    Cow::Owned(out)
}

/// style の値から、地の色（background-color か、background の中の色）。無い・読めない・透明なら None
fn style_background(style: &[u8]) -> Option<svgtypes::Color> {
    let style = std::str::from_utf8(style).ok()?;
    // （色, !important か）
    let mut found: Option<(Option<svgtypes::Color>, bool)> = None;
    for decl in css_split(style, ';') {
        let Some((name, value)) = decl.split_once(':') else {
            continue;
        };
        let name = name.trim().to_ascii_lowercase();
        // 「!important」「! important」「!IMPORTANT」は、最初の ! から後ろを外す（括弧・引用符の外の !）
        let mut parts = css_split(value, '!');
        let value = parts.next().unwrap_or("").trim();
        let important = parts.next().is_some_and(|rest| rest.trim().eq_ignore_ascii_case("important"));
        let color = match name.as_str() {
            "background-color" => value.parse::<svgtypes::Color>().ok(),
            // background は略記。色は、ほかの値（url・繰り返し・位置）の間のどこかにある。括弧の中は分けない
            "background" => css_words(value).find_map(|w| w.parse::<svgtypes::Color>().ok()),
            _ => continue,
        };
        // 後に書いたものが勝つ（CSS と同じ）。ただし !important の付いたものには、付いていない後のものは勝てない
        if found.is_some_and(|(_, imp)| imp && !important) {
            continue;
        }
        found = Some((color, important));
    }
    found.and_then(|(c, _)| c).filter(|c| c.alpha > 0)
}

/// CSS の文を、括弧と引用符の外の `sep` で分ける（url("a;b") の中の ; で分けない）
fn css_split(text: &str, sep: char) -> impl Iterator<Item = &str> {
    let mut depth = 0i32;
    let mut quote: Option<char> = None;
    let mut start = 0;
    let mut parts = Vec::new();
    for (i, ch) in text.char_indices() {
        match (quote, ch) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(ch),
            (None, '(') => depth += 1,
            (None, ')') => depth -= 1,
            (None, c) if c == sep && depth == 0 => {
                parts.push(&text[start..i]);
                start = i + c.len_utf8();
            }
            _ => {}
        }
    }
    parts.push(&text[start..]);
    parts.into_iter()
}

/// CSS の値を、括弧の外の空白で分ける
fn css_words(value: &str) -> impl Iterator<Item = &str> {
    let mut depth = 0i32;
    let mut start = 0;
    let mut words = Vec::new();
    for (i, ch) in value.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => depth -= 1,
            c if c.is_whitespace() && depth == 0 => {
                if start < i {
                    words.push(&value[start..i]);
                }
                start = i + c.len_utf8();
            }
            _ => {}
        }
    }
    if start < value.len() {
        words.push(&value[start..]);
    }
    words.into_iter()
}

/// viewBox の 4 つの数（最小の x・y、幅、高さ）。読めない・幅か高さが 0 以下なら None
fn view_box(v: &[u8]) -> Option<[f32; 4]> {
    let s = std::str::from_utf8(v).ok()?;
    let n: Vec<f32> = s
        .split(|c: char| c.is_ascii_whitespace() || c == ',')
        .filter(|p| !p.is_empty())
        .map(str::parse)
        .collect::<Result<_, _>>()
        .ok()?;
    match n[..] {
        [x, y, w, h] if w > 0. && h > 0. => Some([x, y, w, h]),
        _ => None,
    }
}

/// jade-rs: SVG の大きさを、一番外の svg の頭の札（width・height・viewBox）だけで求める（svg_with_default_size と同じ決まり）。
/// 図形を丸ごと読む（usvg。受け取った PlantUML の図で 1 つ 9〜17ms）より速いので、画面のスレッドで大きさだけを知るときに使う。
/// px 以外の単位（cm・em など）や、札を読めないときは None（呼ぶ側が usvg で読む）
pub fn svg_head_size(bytes: &[u8]) -> Option<(f32, f32)> {
    let tag = root_svg_tag(bytes)?;
    let head = &bytes[tag];
    let length = |name: &[u8]| match svg_attr(head, name) {
        None => Ok(None),
        Some((_, v)) => svg_length(v),
    };
    let (Ok(w), Ok(h)) = (length(b"width"), length(b"height")) else {
        return None;
    };
    let vb = svg_attr(head, b"viewBox").and_then(|(_, v)| view_box(v));
    Some(match (w, h, vb) {
        (Some(w), Some(h), _) => (w, h),
        (Some(w), None, Some([_, _, vw, vh])) => (w, w * vh / vw),
        (Some(w), None, None) => (w, 150.),
        (None, Some(h), Some([_, _, vw, vh])) => (h * vw / vh, h),
        (None, Some(h), None) => (300., h),
        (None, None, Some([_, _, vw, vh])) => (vw, vh),
        (None, None, None) => (300., 150.),
    })
}

/// svg_with_default_size の大きさの部分
fn svg_with_size(bytes: &[u8]) -> Cow<'_, [u8]> {
    let Some(tag) = root_svg_tag(bytes) else {
        return Cow::Borrowed(bytes);
    };
    let head = &bytes[tag.clone()];
    let width = svg_attr(head, b"width");
    let height = svg_attr(head, b"height");
    let length = |a: &Option<(std::ops::Range<usize>, &[u8])>| -> Result<Option<f32>, ()> {
        match a {
            None => Ok(None),
            Some((_, v)) => svg_length(v),
        }
    };
    let (Ok(w), Ok(h)) = (length(&width), length(&height)) else {
        return Cow::Borrowed(bytes);
    };
    let ratio = svg_attr(head, b"viewBox").and_then(|(_, v)| view_box_ratio(v));
    let (w, h) = match (w, h, ratio) {
        (Some(_), Some(_), _) => return Cow::Borrowed(bytes),
        (Some(w), None, Some(r)) => (w, w / r),
        (Some(w), None, None) => (w, 150.),
        (None, Some(h), Some(r)) => (h * r, h),
        (None, Some(h), None) => (300., h),
        (None, None, Some(_)) => return Cow::Borrowed(bytes),
        (None, None, None) => (300., 150.),
    };
    // 頭の札から、今の width・height（% のもの）を外し、「<svg」の直後に新しい大きさを入れる
    let mut drop: Vec<std::ops::Range<usize>> = [width, height]
        .into_iter()
        .flatten()
        .map(|(r, _)| r)
        .collect();
    drop.sort_by_key(|r| r.start);
    let at = tag.start + 4;
    let mut out = Vec::with_capacity(bytes.len() + 40);
    out.extend_from_slice(&bytes[..at]);
    out.extend_from_slice(format!(r#" width="{w}" height="{h}""#).as_bytes());
    let mut from = at;
    for r in drop {
        out.extend_from_slice(&bytes[from..tag.start + r.start]);
        from = tag.start + r.end;
    }
    out.extend_from_slice(&bytes[from..]);
    Cow::Owned(out)
}

/// 頭の札 `head` の属性 `name` の、範囲（前の空白から閉じの引用符まで。札の頭からの位置）と値。無ければ None
fn svg_attr<'a>(head: &'a [u8], name: &[u8]) -> Option<(std::ops::Range<usize>, &'a [u8])> {
    let mut i = 0;
    while i + name.len() < head.len() {
        let start = i;
        i += 1;
        if !head[start].is_ascii_whitespace() || !head[start + 1..].starts_with(name) {
            continue;
        }
        let mut j = start + 1 + name.len();
        let skip_ws = |j: &mut usize| {
            while head.get(*j).is_some_and(u8::is_ascii_whitespace) {
                *j += 1;
            }
        };
        skip_ws(&mut j);
        if head.get(j) != Some(&b'=') {
            continue;
        }
        j += 1;
        skip_ws(&mut j);
        let quote = *head.get(j)?;
        if quote != b'"' && quote != b'\'' {
            continue;
        }
        let value_start = j + 1;
        let len = head[value_start..].iter().position(|&b| b == quote)?;
        return Some((start..value_start + len + 1, &head[value_start..value_start + len]));
    }
    None
}

/// 幅・高さの値。数（px は付いてよい）なら Some、% なら None（無いものとみなす）。ほかの単位は Err（usvg に任せる）
fn svg_length(v: &[u8]) -> Result<Option<f32>, ()> {
    let s = std::str::from_utf8(v).map_err(|_| ())?.trim();
    if s.ends_with('%') {
        return Ok(None);
    }
    let n: f32 = s.strip_suffix("px").unwrap_or(s).trim().parse().map_err(|_| ())?;
    if n > 0. && n.is_finite() { Ok(Some(n)) } else { Err(()) }
}

/// viewBox の縦横比（幅 / 高さ）。読めない・幅か高さが 0 以下なら None
fn view_box_ratio(v: &[u8]) -> Option<f32> {
    let s = std::str::from_utf8(v).ok()?;
    let n: Vec<f32> = s
        .split(|c: char| c.is_ascii_whitespace() || c == ',')
        .filter(|p| !p.is_empty())
        .map(str::parse)
        .collect::<Result<_, _>>()
        .ok()?;
    match n[..] {
        [_, _, w, h] if w > 0. && h > 0. => Some(w / h),
        _ => None,
    }
}

/// 一番外の svg の頭の札（「<svg」から「>」の前まで）の範囲。見つからなければ None
fn root_svg_tag(bytes: &[u8]) -> Option<std::ops::Range<usize>> {
    let mut i = 0;
    while let Some(off) = bytes[i..].windows(4).position(|w| w == b"<svg") {
        let start = i + off;
        let next = *bytes.get(start + 4)?;
        if next.is_ascii_whitespace() || next == b'>' || next == b'/' {
            let end = start + bytes[start..].iter().position(|&b| b == b'>')?;
            return Some(start..end);
        }
        i = start + 4;
    }
    None
}

/// A unique identifier for the image cache
#[derive(Copy, Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct ImageId(pub usize);

#[derive(PartialEq, Eq, Hash, Clone)]
pub(crate) struct RenderImageParams {
    pub(crate) image_id: ImageId,
    pub(crate) frame_index: usize,
}

/// A cached and processed image, in BGRA format
pub struct RenderImage {
    /// The ID associated with this image
    pub id: ImageId,
    /// The scale factor of this image on render.
    pub(crate) scale_factor: f32,
    data: SmallVec<[Frame; 1]>,
}

impl PartialEq for RenderImage {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl Eq for RenderImage {}

impl RenderImage {
    /// Create a new image from the given data.
    pub fn new(data: impl Into<SmallVec<[Frame; 1]>>) -> Self {
        static NEXT_ID: AtomicUsize = AtomicUsize::new(0);

        Self {
            id: ImageId(NEXT_ID.fetch_add(1, SeqCst)),
            scale_factor: 1.0,
            data: data.into(),
        }
    }

    /// Convert this image into a byte slice.
    pub fn as_bytes(&self, frame_index: usize) -> Option<&[u8]> {
        self.data
            .get(frame_index)
            .map(|frame| frame.buffer().as_raw().as_slice())
    }

    /// Get the size of this image, in pixels.
    pub fn size(&self, frame_index: usize) -> Size<DevicePixels> {
        let (width, height) = self.data[frame_index].buffer().dimensions();
        size(width.into(), height.into())
    }

    /// Get the size of this image, in pixels for display, adjusted for the scale factor.
    pub(crate) fn render_size(&self, frame_index: usize) -> Size<Pixels> {
        self.size(frame_index)
            .map(|v| (v.0 as f32 / self.scale_factor).into())
    }

    /// Get the delay of this frame from the previous
    pub fn delay(&self, frame_index: usize) -> Delay {
        self.data[frame_index].delay()
    }

    /// Get the number of frames for this image.
    pub fn frame_count(&self) -> usize {
        self.data.len()
    }
}

impl fmt::Debug for RenderImage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ImageData")
            .field("id", &self.id)
            .field("size", &self.size(0))
            .finish()
    }
}
