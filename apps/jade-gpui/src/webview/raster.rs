//! SVG を画像にする（resvg）。GPUI の画像は BGRA（透明度は乗算前）なので、その形で返す。

use crate::i18n::{tf, tr};
use image::RgbaImage;
use resvg::{tiny_skia, usvg};

use super::job::Scale;

/// 画像の 1 辺の上限（画素）。これを超えるときは、収まる倍率に下げる（巨大な画像でメモリを使い切らないため）
pub const MAX_SIDE: f32 = 8192.;

/// フォントを持った SVG の描き手。フォントを読む（Windows のフォントが約 90ms）ので、1 つを使い回す
pub struct Raster {
    opt: usvg::Options<'static>,
    katex_loaded: bool,
}

/// 描いた画像（BGRA）と、SVG の大きさ（CSS px）
pub struct Rendered {
    pub image: RgbaImage,
    pub size: (f32, f32),
}

impl Raster {
    pub fn new() -> Self {
        let mut opt = usvg::Options::default();
        opt.fontdb_mut().load_system_fonts();
        Self {
            opt,
            katex_loaded: false,
        }
    }

    /// KaTeX のフォント（TTF）のフォルダを、まだなら fontdb に足す。数式を描くときに呼ぶ（図だけのメモでは読まない）。
    /// KaTeX の TTF は、斜体の字体も OS/2 では「標準」と名乗る（ブラウザは katex.css の @font-face で斜体と知る）。
    /// そのまま読むと resvg が立体の数字に斜体の字体を選ぶので、PostScript 名から斜体を付け直して登録する
    pub fn ensure_katex_fonts(&mut self, dir: &std::path::Path) {
        if self.katex_loaded {
            return;
        }
        self.katex_loaded = true;
        let mut katex = usvg::fontdb::Database::new();
        katex.load_fonts_dir(dir);
        for face in katex.faces() {
            let mut face = face.clone();
            if face.post_script_name.contains("Italic") {
                face.style = usvg::fontdb::Style::Italic;
            }
            self.opt.fontdb_mut().push_face_info(face);
        }
    }

    /// SVG を `scale` 倍の画像にする
    pub fn render(&self, svg: &str, scale: Scale) -> Result<Rendered, String> {
        let tree = usvg::Tree::from_str(svg, &self.opt)
            .map_err(|e| tf!("SVG を読めません: {e}", e = e))?;
        let (w, h) = (tree.size().width(), tree.size().height());
        if !(w > 0. && h > 0.) {
            return Err(tr("SVG の大きさが 0 です").into());
        }
        let k = scale.as_f32().min(MAX_SIDE / w).min(MAX_SIDE / h);
        let (pw, ph) = ((w * k).ceil().max(1.) as u32, (h * k).ceil().max(1.) as u32);
        let mut pixmap = tiny_skia::Pixmap::new(pw, ph).ok_or(tr("画像を作れません"))?;
        resvg::render(
            &tree,
            tiny_skia::Transform::from_scale(k, k),
            &mut pixmap.as_mut(),
        );
        let mut data = pixmap.take();
        for px in data.as_chunks_mut::<4>().0 {
            // tiny-skia は透明度を乗算した RGBA。GPUI は乗算前の BGRA を使う
            let a = px[3] as u32;
            if a != 0 && a != 255 {
                for c in &mut px[..3] {
                    *c = ((*c as u32 * 255 + a / 2) / a).min(255) as u8;
                }
            }
            px.swap(0, 2);
        }
        let image = RgbaImage::from_raw(pw, ph, data).ok_or(tr("画像を作れません"))?;
        Ok(Rendered {
            image,
            size: (w, h),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED_HALF: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="4" viewBox="0 0 10 4">
        <rect width="5" height="4" fill="#ff0000"/></svg>"##;

    #[test]
    fn 倍率に応じた大きさの_bgra_画像になる() {
        let r = Raster {
            opt: usvg::Options::default(),
            katex_loaded: false,
        };
        let one = r.render(RED_HALF, Scale::from_factor(1.)).unwrap();
        assert_eq!(one.size, (10., 4.));
        assert_eq!(one.image.dimensions(), (10, 4));
        // 左半分は不透明の赤（BGRA なので、先頭から 青・緑・赤・透明度）
        assert_eq!(one.image.get_pixel(1, 1).0, [0, 0, 255, 255]);
        // 右半分は透明
        assert_eq!(one.image.get_pixel(8, 1).0[3], 0);
        let two = r.render(RED_HALF, Scale::from_factor(2.)).unwrap();
        assert_eq!(two.size, (10., 4.));
        assert_eq!(two.image.dimensions(), (20, 8));
    }

    #[test]
    fn 半透明は乗算前の値に戻す() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="2" height="2">
            <rect width="2" height="2" fill="#ff0000" fill-opacity="0.5"/></svg>"##;
        let r = Raster {
            opt: usvg::Options::default(),
            katex_loaded: false,
        };
        let p = r
            .render(svg, Scale::from_factor(1.))
            .unwrap()
            .image
            .get_pixel(0, 0)
            .0;
        // 赤のまま（乗算したままだと 128 前後に暗くなる）で、透明度だけが半分
        assert_eq!((p[0], p[1], p[2]), (0, 0, 255));
        assert!((127..=129).contains(&p[3]), "{p:?}");
    }

    #[test]
    fn 巨大な図は上限に収まる倍率に下げる() {
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="6000" height="100"/>"#;
        let r = Raster {
            opt: usvg::Options::default(),
            katex_loaded: false,
        };
        let out = r.render(svg, Scale::from_factor(4.)).unwrap();
        assert_eq!(out.size, (6000., 100.));
        assert!(out.image.width() <= 8192, "{}", out.image.width());
    }

    #[test]
    fn 壊れた_svg_は理由つきで失敗する() {
        let r = Raster {
            opt: usvg::Options::default(),
            katex_loaded: false,
        };
        assert!(r.render("<svg", Scale::from_factor(1.)).is_err());
    }

    #[test]
    fn katex_の斜体を付け直す() {
        let mut r = Raster {
            opt: usvg::Options::default(),
            katex_loaded: false,
        };
        r.ensure_katex_fonts(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/webview/katex/fonts"),
        );
        let faces = r
            .opt
            .fontdb
            .faces()
            .filter(|f| f.post_script_name.contains("Italic"));
        let mut n = 0;
        for f in faces {
            assert_eq!(
                f.style,
                usvg::fontdb::Style::Italic,
                "{}",
                f.post_script_name
            );
            n += 1;
        }
        assert!(n >= 4, "{n}");
    }
}
