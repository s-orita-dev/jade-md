//! 画像をクリップボードへコピーする形にする（Electron 版の imagecopy.js。GPUI に依存しない部分）。
//! - 画像は PNG にしてから入れる（SVG・WebP もそのまま貼れるように。Excel・Teams などは PNG なら貼れる）
//! - SVG は、小さすぎないよう 2 倍の解像度で描き、背景を白で塗る（透明のままだと、暗い画面に貼ったとき線が見えない）
//! - 「見えている範囲をコピー」は、拡大表示で見ている所だけを、見ている大きさで切り出す（`Crop`）
//! - クリップボードには PNG と DIB の両方を入れる（PNG を読まないアプリ（ペイントなど）のため）

use std::path::Path;

use image::RgbaImage;
use image::metadata::Orientation;
use resvg::{tiny_skia, usvg};

/// 出す画像の 1 辺の上限（大きすぎると、貼り付け先が受け付けない）
pub const MAX_SIDE: f32 = 8192.;
/// SVG を描く倍率
const SVG_SCALE: f32 = 2.;
/// 大きさを持たない SVG の大きさ（ブラウザの既定と同じ）
const FALLBACK: (f32, f32) = (300., 150.);

/// 切り出す範囲（元の画像の画素）と、出す倍率
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Crop {
    pub sx: f32,
    pub sy: f32,
    pub sw: f32,
    pub sh: f32,
    pub scale: f32,
}

fn is_svg(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("svg"))
}

/// SVG を読む（文字のために、システムのフォントも読む。中の画像は SVG のフォルダから探す）
fn load_svg(path: &Path) -> Result<usvg::Tree, String> {
    let data = std::fs::read(path).map_err(|e| e.to_string())?;
    // 字形は、描くときと同じ一覧（開いたままの字形。gpui::svg_font_db）を使う。
    //   前はコピーのたびにシステムの字形を読み直し、字を組むたびに字形のファイルを開き直していた
    let opt = usvg::Options {
        resources_dir: path.parent().map(Path::to_path_buf),
        fontdb: gpui::svg_font_db(),
        ..Default::default()
    };
    // 大きさを持たない SVG は 300×150（ブラウザと同じ。描く側の vendor/gpui の svg_renderer.rs とそろえる）
    usvg::Tree::from_data(&gpui::svg_with_default_size(&data), &opt).map_err(|e| e.to_string())
}

/// 画像の元の大きさ（画素。SVG は図の大きさ。写真は EXIF の向きを当てた後の大きさ）
pub fn natural_size(path: &Path) -> Option<(f32, f32)> {
    if is_svg(path) {
        // 頭の札（一番外の svg の width・height・viewBox）だけで分かれば、ファイルの頭だけを読み、図形を丸ごと読まない
        //   （本文・拡大表示が、画面のスレッドで、ファイルごとに 1 回呼ぶ。受け取った図で、全体を読むと 1 つ 5〜17ms）
        if let Some(size) = svg_head(path).and_then(|head| gpui::svg_head_size(&head)) {
            return Some(size);
        }
        let data = std::fs::read(path).ok()?;
        let tree = usvg::Tree::from_data(
            &gpui::svg_with_default_size(&data),
            &usvg::Options::default(),
        )
        .ok()?;
        let s = tree.size();
        return Some((s.width(), s.height()));
    }
    raster_size(path)
}

/// SVG のファイルの頭（一番外の svg の頭の札が入る長さ）
fn svg_head(path: &Path) -> Option<Vec<u8>> {
    use std::io::Read as _;
    let mut head = Vec::with_capacity(16 * 1024);
    std::fs::File::open(path)
        .ok()?
        .take(16 * 1024)
        .read_to_end(&mut head)
        .ok()?;
    Some(head)
}

/// 画素の画像（SVG でないもの）の、EXIF の向きを当てた後の大きさ。読めなければ None
pub fn raster_size(path: &Path) -> Option<(f32, f32)> {
    let (w, h) = image::image_dimensions(path).ok()?;
    let (w, h) = (w as f32, h as f32);
    Some(if sideways(orientation(path)) {
        (h, w)
    } else {
        (w, h)
    })
}

thread_local! {
    /// 画像のファイルの EXIF の向き（描くたびに読まないよう、ファイルごとに 1 回だけ読む）
    static ORIENTATIONS: std::cell::RefCell<std::collections::HashMap<std::path::PathBuf, Orientation>> =
        Default::default();
}

/// 画像のファイルの EXIF の向き（スマートフォンの縦の写真は、横のまま画素を持ち、この向きで縦に見せる。
/// Electron 版（Chromium）は、CSS の image-orientation: from-image が既定で、向きを当てて出す）。読めなければ向きなし
pub fn orientation(path: &Path) -> Orientation {
    ORIENTATIONS.with(|m| {
        *m.borrow_mut().entry(path.to_path_buf()).or_insert_with(|| {
            image::ImageReader::open(path)
                .and_then(|r| r.with_guessed_format())
                .ok()
                .and_then(|r| r.into_decoder().ok())
                .and_then(|mut d| image::ImageDecoder::orientation(&mut d).ok())
                .unwrap_or(Orientation::NoTransforms)
        })
    })
}

/// 書き換わったファイルの向きの覚えを忘れる
pub fn forget_orientations(paths: &[std::path::PathBuf]) {
    ORIENTATIONS.with(|m| {
        let mut m = m.borrow_mut();
        for p in paths {
            m.remove(p);
        }
    });
}

/// 向きで縦横が入れ替わるか（90 度・270 度回すもの）
pub fn sideways(o: Orientation) -> bool {
    matches!(
        o,
        Orientation::Rotate90
            | Orientation::Rotate270
            | Orientation::Rotate90FlipH
            | Orientation::Rotate270FlipH
    )
}

/// 画像を解き、EXIF の向きを当てる（向きの無い画像は、image::load_from_memory と同じ）
pub fn decode_oriented(bytes: &[u8]) -> image::ImageResult<image::DynamicImage> {
    let mut decoder = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()?
        .into_decoder()?;
    let o = image::ImageDecoder::orientation(&mut decoder).unwrap_or(Orientation::NoTransforms);
    let mut img = image::DynamicImage::from_decoder(decoder)?;
    img.apply_orientation(o);
    Ok(img)
}

/// 出す大きさの倍率（1 辺が上限を超えるなら、収まる倍率に下げる）
fn fit_scale(scale: f32, sw: f32, sh: f32) -> f32 {
    scale.min(MAX_SIDE / sw.max(1.)).min(MAX_SIDE / sh.max(1.))
}

/// 画像を描く（`crop` が無ければ全体。SVG は 2 倍、ほかは元の大きさ）
pub fn render(path: &Path, crop: Option<Crop>) -> Result<RgbaImage, String> {
    if is_svg(path) {
        let tree = load_svg(path)?;
        let s = tree.size();
        let (w, h) = if s.width() > 0. && s.height() > 0. {
            (s.width(), s.height())
        } else {
            FALLBACK
        };
        let c = crop.unwrap_or(Crop {
            sx: 0.,
            sy: 0.,
            sw: w,
            sh: h,
            scale: SVG_SCALE,
        });
        let k = fit_scale(c.scale, c.sw, c.sh);
        let (ow, oh) = (
            (c.sw * k).round().max(1.) as u32,
            (c.sh * k).round().max(1.) as u32,
        );
        let mut pixmap = tiny_skia::Pixmap::new(ow, oh).ok_or("画像が大きすぎます")?;
        pixmap.fill(tiny_skia::Color::WHITE);
        let t = tiny_skia::Transform::from_scale(k, k).pre_translate(-c.sx, -c.sy);
        resvg::render(&tree, t, &mut pixmap.as_mut());
        // 白で塗った上に描いたので、すべて不透明（乗算済みの値がそのまま色になる）
        return RgbaImage::from_raw(ow, oh, pixmap.take())
            .ok_or_else(|| "画像を作れませんでした".into());
    }
    // コピーも、見えている向き（EXIF の向きを当てたもの）にする
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let img = decode_oriented(&bytes)
        .map_err(|e| e.to_string())?
        .to_rgba8();
    let Some(c) = crop else {
        let k = fit_scale(1., img.width() as f32, img.height() as f32);
        if k >= 1. {
            return Ok(img);
        }
        let (ow, oh) = (
            (img.width() as f32 * k).round().max(1.) as u32,
            (img.height() as f32 * k).round().max(1.) as u32,
        );
        return Ok(image::imageops::resize(
            &img,
            ow,
            oh,
            image::imageops::FilterType::Triangle,
        ));
    };
    // 切り出す範囲は、画素の境目に広げて画像の中に収める
    let x0 = (c.sx.floor().max(0.) as u32).min(img.width().saturating_sub(1));
    let y0 = (c.sy.floor().max(0.) as u32).min(img.height().saturating_sub(1));
    let x1 = ((c.sx + c.sw).ceil() as u32).clamp(x0 + 1, img.width());
    let y1 = ((c.sy + c.sh).ceil() as u32).clamp(y0 + 1, img.height());
    let sub = image::imageops::crop_imm(&img, x0, y0, x1 - x0, y1 - y0).to_image();
    let k = fit_scale(c.scale, c.sw, c.sh);
    let (ow, oh) = (
        (c.sw * k).round().max(1.) as u32,
        (c.sh * k).round().max(1.) as u32,
    );
    if (ow, oh) == sub.dimensions() {
        return Ok(sub);
    }
    Ok(image::imageops::resize(
        &sub,
        ow,
        oh,
        image::imageops::FilterType::Triangle,
    ))
}

/// PNG にする
pub fn to_png(img: &RgbaImage) -> Result<Vec<u8>, String> {
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok(out.into_inner())
}

/// クリップボードの DIB（BITMAPINFOHEADER + 下の行からの BGRA）にする。
/// 透明な所は白と混ぜる（DIB の 4 バイト目を透明度として読まないアプリで、黒くならないように）
pub fn to_dib(img: &RgbaImage) -> Vec<u8> {
    let (w, h) = img.dimensions();
    let mut out = Vec::with_capacity(40 + (w * h * 4) as usize);
    // ヘッダーの大きさ・幅・高さ（正なので下の行から）・面の数・ビット数・圧縮なし（BI_RGB）・画素のバイト数
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&w.to_le_bytes());
    out.extend_from_slice(&h.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&(w * h * 4).to_le_bytes());
    // 解像度・色の数（使わない）
    out.extend_from_slice(&[0; 16]);
    for y in (0..h).rev() {
        for x in 0..w {
            let [r, g, b, a] = img.get_pixel(x, y).0;
            let mix = |c: u8| ((c as u32 * a as u32 + 255 * (255 - a as u32)) / 255) as u8;
            out.extend_from_slice(&[mix(b), mix(g), mix(r), 255]);
        }
    }
    out
}

/// 画像のファイルをクリップボードへコピーする（時間がかかるので、裏の処理から呼ぶ）
pub fn copy_file(path: &Path, crop: Option<Crop>) -> Result<(), String> {
    let img = render(path, crop)?;
    crate::win_clip::write_image(&to_png(&img)?, &to_dib(&img))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("jade-gpui-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// SVG の文字を組むとき、字形のファイルを文字ごとに開き直さない。開き直すと、日本語の流れ図（文字 110 個）で
    /// 1 枚 10〜55 秒かかっていた（システムの字形 432 個を、代わりの字形を探すたびに開く）。字形の一覧の字形は、
    /// みな開いたまま共有する形（SharedFile）にする
    #[test]
    fn svg_fonts_stay_mapped() {
        use resvg::usvg::fontdb::Source;
        let db = gpui::svg_font_db();
        assert!(!db.is_empty(), "システムの字形を読めていません");
        // 開けない字形のファイル（読む権限が無いなど）は、写像できずに開き直す形のまま残ってよい
        let reopened: Vec<String> = db
            .faces()
            .filter(|f| matches!(&f.source, Source::File(p) if std::fs::File::open(p).is_ok()))
            .map(|f| format!("{:?}", f.source))
            .take(3)
            .collect();
        assert!(
            reopened.is_empty(),
            "使うたびに開き直す字形があります（先頭 3 つ）: {reopened:?}"
        );
    }

    #[test]
    fn svg_without_any_size_is_300_by_150_like_the_browser() {
        // 幅・高さ・viewBox のどれも無い SVG は、ブラウザの既定と同じ 300×150（Electron 版の panzoom.js 10 行の FALLBACK_SIZE）。
        //   viewBox だけの SVG は、viewBox の大きさ
        let d = temp("svg-nosize");
        let none = d.join("none.svg");
        std::fs::write(
            &none,
            r#"<svg xmlns="http://www.w3.org/2000/svg"><rect width="50" height="50"/></svg>"#,
        )
        .unwrap();
        assert_eq!(natural_size(&none), Some((300., 150.)));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// 幅・高さの片方か両方が無い SVG の大きさは、Chromium（Electron 版）の img の naturalWidth・naturalHeight と同じ。
    /// 無い所は既定の 300×150 で補い、% の幅・高さは無いものとみなす。viewBox だけのものは viewBox の大きさ（下の注）。
    /// 値は Electron 版で測ったもの（tools/bench-svg/probe-sizes-electron.mjs。2026-11-30。画像のタブ・拡大表示の大きさ）
    #[test]
    fn svg_size_follows_chromium_when_width_or_height_is_missing() {
        let d = temp("svg-sizes");
        let cases = [
            // viewBox だけは、viewBox の大きさ（Electron 版は 300×10・200×150・38×150・300×150 に収めて小さく出す。
            //   合わせると図が読めないので、合わせない。assets.rs の svg_with_default_size）
            ("viewbox-wide", r#"viewBox="0 0 1200 40""#, (1200., 40.)),
            ("viewbox-square", r#"viewBox="0 0 400 300""#, (400., 300.)),
            ("viewbox-tall", r#"viewBox="0 0 100 400""#, (100., 400.)),
            ("viewbox-small", r#"viewBox="0 0 60 30""#, (60., 30.)),
            ("width-only", r#"width="500""#, (500., 150.)),
            ("height-only", r#"height="200""#, (300., 200.)),
            (
                "width-vb",
                r#"width="500" viewBox="0 0 1000 250""#,
                (500., 125.),
            ),
            (
                "percent",
                r#"width="100%" height="100%" viewBox="0 0 800 200""#,
                (800., 200.),
            ),
            ("both", r#"width="640" height="480""#, (640., 480.)),
        ];
        for (name, attrs, want) in cases {
            let p = d.join(format!("{name}.svg"));
            std::fs::write(
                &p,
                format!(r#"<svg xmlns="http://www.w3.org/2000/svg" {attrs}><rect width="50" height="40"/></svg>"#),
            )
            .unwrap();
            assert_eq!(natural_size(&p), Some(want), "{name}（{attrs}）");
            // 頭の札だけで求めた大きさ（svg_head_size）は、図形を丸ごと読んだ大きさと同じ
            let data = std::fs::read(&p).unwrap();
            let tree = usvg::Tree::from_data(
                &gpui::svg_with_default_size(&data),
                &usvg::Options::default(),
            )
            .unwrap();
            let s = tree.size();
            assert_eq!(
                gpui::svg_head_size(&data),
                Some((s.width(), s.height())),
                "{name}"
            );
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    /// 測る道具: SVG の大きさを読む（natural_size。本文・拡大表示の画面のスレッドで、ファイルごとに 1 回）のにかかる時間。
    /// JADE_SVG_TIMING_DIR のフォルダの *.svg を読む。cargo test -p jade-gpui --release svg_natural_size_timing -- --ignored --nocapture
    #[test]
    #[ignore]
    fn svg_natural_size_timing() {
        let Ok(dir) = std::env::var("JADE_SVG_TIMING_DIR") else {
            return;
        };
        let mut files: Vec<_> = std::fs::read_dir(dir)
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "svg"))
            .collect();
        files.sort();
        for (i, p) in files.iter().enumerate() {
            let t = std::time::Instant::now();
            let data = super::svg_head(p).unwrap();
            let read = t.elapsed().as_secs_f64() * 1000.;
            let head = gpui::svg_head_size(&data);
            let headed = t.elapsed().as_secs_f64() * 1000.;
            let size = natural_size(p);
            let all = t.elapsed().as_secs_f64() * 1000.;
            eprintln!(
                "{i}: {size:?} 読む {read:.2} ms・頭の札 {:.2} ms（{head:?}）・natural_size {:.2} ms",
                headed - read,
                all - headed
            );
        }
    }

    /// 40×20 の JPEG に、EXIF の向き `o` を足したもの（tools/bench-image-lib.mjs の withOrientation と同じ形）
    fn jpeg_with_orientation(o: u8) -> Vec<u8> {
        let mut jpeg = Vec::new();
        image::RgbImage::from_fn(40, 20, |x, _| {
            if x < 10 {
                image::Rgb([0, 0, 255])
            } else {
                image::Rgb([255, 0, 0])
            }
        })
        .write_to(
            &mut std::io::Cursor::new(&mut jpeg),
            image::ImageFormat::Jpeg,
        )
        .unwrap();
        let tiff = [
            0x49, 0x49, 0x2a, 0x00, 0x08, 0x00, 0x00, 0x00, 0x01, 0x00, 0x12, 0x01, 0x03, 0x00,
            0x01, 0x00, 0x00, 0x00, o, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        ];
        let mut body = b"Exif\0\0".to_vec();
        body.extend_from_slice(&tiff);
        let len = (body.len() + 2) as u16;
        let mut out = jpeg[..2].to_vec();
        out.extend_from_slice(&[0xff, 0xe1]);
        out.extend_from_slice(&len.to_be_bytes());
        out.extend_from_slice(&body);
        out.extend_from_slice(&jpeg[2..]);
        out
    }

    /// EXIF の向きが 6（右へ 90 度）の写真は、大きさも中身も縦長にする。向きの無いものはそのまま
    #[test]
    fn exif_orientation_is_applied() {
        let d = temp("exif");
        let tall = d.join("tall.jpg");
        std::fs::write(&tall, jpeg_with_orientation(6)).unwrap();
        assert_eq!(orientation(&tall), Orientation::Rotate90);
        assert_eq!(raster_size(&tall), Some((20., 40.)));
        assert_eq!(natural_size(&tall), Some((20., 40.)));
        let img = decode_oriented(&std::fs::read(&tall).unwrap()).unwrap();
        assert_eq!((img.width(), img.height()), (20, 40));
        // 右へ 90 度回すと、左端の青い帯が上へ来る
        let top = img.to_rgb8().get_pixel(10, 2).0;
        assert!(
            top[2] > 200 && top[0] < 60,
            "上が青になっていません: {top:?}"
        );
        let wide = d.join("wide.jpg");
        std::fs::write(&wide, jpeg_with_orientation(1)).unwrap();
        assert_eq!(raster_size(&wide), Some((40., 20.)));
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn scale_is_capped() {
        assert_eq!(fit_scale(2., 100., 100.), 2.);
        assert_eq!(fit_scale(2., 8192., 10.), 1.);
        assert_eq!(fit_scale(1., 16384., 10.), 0.5);
    }

    #[test]
    fn svg_is_doubled_on_white() {
        let dir = temp("copy-svg");
        let p = dir.join("a.svg");
        std::fs::write(
            &p,
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="5"><rect x="5" width="5" height="5" fill="red"/></svg>"#,
        )
        .unwrap();
        assert_eq!(natural_size(&p), Some((10., 5.)));
        let img = render(&p, None).unwrap();
        assert_eq!(img.dimensions(), (20, 10));
        assert_eq!(img.get_pixel(2, 2).0, [255, 255, 255, 255], "地は白");
        assert_eq!(img.get_pixel(15, 5).0, [255, 0, 0, 255]);
        // 右半分だけを等倍で切り出す
        let crop = Crop {
            sx: 5.,
            sy: 0.,
            sw: 5.,
            sh: 5.,
            scale: 1.,
        };
        let img = render(&p, Some(crop)).unwrap();
        assert_eq!(img.dimensions(), (5, 5));
        assert_eq!(img.get_pixel(0, 0).0, [255, 0, 0, 255]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn raster_crop_and_dib() {
        let dir = temp("copy-png");
        let p = dir.join("a.png");
        let mut img = RgbaImage::new(4, 2);
        img.put_pixel(3, 1, image::Rgba([0, 0, 255, 255]));
        img.put_pixel(0, 0, image::Rgba([255, 0, 0, 0])); // 透明
        img.save(&p).unwrap();
        assert_eq!(natural_size(&p), Some((4., 2.)));
        assert_eq!(render(&p, None).unwrap().dimensions(), (4, 2));
        // 右下の 2x1 を 2 倍で
        let crop = Crop {
            sx: 2.,
            sy: 1.,
            sw: 2.,
            sh: 1.,
            scale: 2.,
        };
        let c = render(&p, Some(crop)).unwrap();
        assert_eq!(c.dimensions(), (4, 2));
        // DIB を BMP に戻して読むと、同じ色（透明は白）になる
        let full = render(&p, None).unwrap();
        let bmp = crate::image_store::dib_to_bmp(&to_dib(&full)).unwrap();
        let back = image::load_from_memory_with_format(&bmp, image::ImageFormat::Bmp)
            .unwrap()
            .to_rgb8();
        assert_eq!(back.dimensions(), (4, 2));
        assert_eq!(back.get_pixel(3, 1).0, [0, 0, 255]);
        assert_eq!(back.get_pixel(0, 0).0, [255, 255, 255]);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
