//! 線のアイコン（Electron 版の icons.js）と、アプリのロゴ。
//! アイコンの表は icons_gen.rs と assets/icons/（tools/gen-themes.mjs）、ロゴは titlebar_gen.rs（tools/gen-titlebar.mjs）
//!
//! 形は SVG を画面の倍率で描き、色は文字の色で塗る（icons.js の stroke="currentColor" と同じ）。
//! テーマを替えても描き直すだけで色が追従する。SVG の中身は AssetSource として GPUI に渡す（`icons/<名前>.svg`）

use std::borrow::Cow;
use std::sync::{Arc, LazyLock};

use gpui::{
    AssetSource, Div, Image, ImageFormat, ParentElement, SharedString, Styled,
    TransformationMatrix, canvas, div, img, px,
};

use crate::icons_gen::ICONS;
pub use crate::icons_gen::Icon;
use crate::titlebar_gen::LOGO_SVG;

const PREFIX: &str = "icons/";

impl Icon {
    /// icons.js の名前
    pub fn name(self) -> &'static str {
        ICONS[self as usize].0
    }
}

/// GPUI に渡すアイコンの置き場（Application::with_assets）
pub struct Icons;

impl AssetSource for Icons {
    fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
        // 待っている間のくるくる回る印（spinner）
        if let Some(svg) = spinner_asset(path) {
            return Ok(Some(Cow::Borrowed(svg.as_bytes())));
        }
        // 帳面の傾けた角印（ledger.rs の seal_done）
        if let Some(svg) = crate::ledger::seal_asset(path) {
            return Ok(Some(Cow::Borrowed(svg.as_bytes())));
        }
        Ok(path
            .strip_prefix(PREFIX)
            .and_then(|p| p.strip_suffix(".svg"))
            .and_then(|name| ICONS.iter().find(|(n, _)| *n == name))
            .map(|(_, svg)| Cow::Borrowed(svg.as_bytes())))
    }

    fn list(&self, path: &str) -> gpui::Result<Vec<SharedString>> {
        Ok(ICONS
            .iter()
            .map(|(n, _)| SharedString::from(format!("{PREFIX}{n}.svg")))
            .filter(|p| p.starts_with(path))
            .collect())
    }
}

/// くるくる回る印の、薄い輪と、濃い上の弧（10px 四方。枠の太さ 2px の輪を、線の真ん中で描く）
const SPINNER_RING: &str = "spinner/ring.svg";
const SPINNER_ARC: &str = "spinner/arc.svg";

fn spinner_asset(path: &str) -> Option<&'static str> {
    match path {
        SPINNER_RING => Some(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><circle cx="5" cy="5" r="4" fill="none" stroke="#000" stroke-width="2"/></svg>"##,
        ),
        // CSS の border-top-color の届く所（左上の角から右上の角まで、上の 4 分の 1）
        SPINNER_ARC => Some(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><path d="M2.172 2.172A4 4 0 0 1 7.828 2.172" fill="none" stroke="#000" stroke-width="2"/></svg>"##,
        ),
        _ => None,
    }
}

/// 待っている間のくるくる回る印（style.css 720 行の .spinner: 10px の輪、枠 2px の 35% の色と、上だけ濃い色。
/// 0.8 秒で 1 回り）。左右に 2px あけて、14px のアイコンと同じ幅にする。`id` は動きの名前、`color` は濃い色
pub fn spinner(id: impl Into<gpui::ElementId>, color: gpui::Rgba) -> impl gpui::IntoElement {
    use gpui::{Animation, AnimationExt as _, Styled as _};
    let faint = gpui::Rgba {
        a: color.a * 0.35,
        ..color
    };
    div()
        .relative()
        .flex_none()
        .size(px(10.))
        .mx(px(2.))
        .child(
            gpui::svg()
                .path(SPINNER_RING)
                .absolute()
                .size_full()
                .text_color(faint),
        )
        .child(
            gpui::svg()
                .path(SPINNER_ARC)
                .absolute()
                .size_full()
                .text_color(color)
                .with_animation(
                    id,
                    Animation::new(std::time::Duration::from_millis(800)).repeat(),
                    |svg, t| {
                        svg.with_transformation(gpui::Transformation::rotate(gpui::radians(
                            t * std::f32::consts::TAU,
                        )))
                    },
                ),
        )
}

/// 線のアイコン（icons.js の icon(name, size)）。`size` 四方の箱。
/// 色は、この箱か親に付けた文字の色（text_color）。GPUI の svg() は自分に付けた色しか見ないので、
/// 描くときに受け継いだ文字の色を読んで塗る（CSS の currentColor と同じ）
pub fn icon(icon: Icon, size: f32) -> Div {
    let path = SharedString::from(format!("{PREFIX}{}.svg", icon.name()));
    div().size(px(size)).flex_none().child(
        canvas(
            |_, _, _| (),
            move |bounds, _, window, cx| {
                let color = window.text_style().color;
                if let Err(e) = window.paint_svg(
                    bounds,
                    path.clone(),
                    TransformationMatrix::unit(),
                    color,
                    cx,
                ) {
                    crate::errlog::record("error", &format!("アイコン {path} を描けません: {e}"));
                }
            },
        )
        .size_full(),
    )
}

/// ロゴを描いておく大きさ（px。画面の倍率 3.5 までの 18px を、縮めて描ける）
const LOGO_RASTER: u32 = 64;

/// アプリのロゴ（jade.svg。色の付いた絵なので、svg() ではなく画像として描く）。
/// GPUI 0.2.2 は SVG の画像を resvg の RGBA のまま BGRA として描き、赤と青が入れ替わる（翡翠の緑が黄緑になる）。
/// そこで自分で PNG にしてから渡す（PNG は GPUI が並びを直して描く）
pub fn logo(size: f32) -> gpui::Img {
    static LOGO: LazyLock<Arc<Image>> = LazyLock::new(|| {
        let png = logo_png().unwrap_or_else(|e| {
            crate::errlog::record("error", &format!("ロゴを描けませんでした: {e}"));
            Vec::new()
        });
        Arc::new(Image::from_bytes(ImageFormat::Png, png))
    });
    img(LOGO.clone()).size(px(size)).flex_none()
}

/// jade.svg を LOGO_RASTER 四方の PNG にする
fn logo_png() -> Result<Vec<u8>, String> {
    use resvg::{tiny_skia, usvg};
    let tree =
        usvg::Tree::from_str(LOGO_SVG, &usvg::Options::default()).map_err(|e| e.to_string())?;
    let mut pixmap = tiny_skia::Pixmap::new(LOGO_RASTER, LOGO_RASTER).ok_or("画像を作れません")?;
    let k = LOGO_RASTER as f32 / tree.size().width();
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(k, k),
        &mut pixmap.as_mut(),
    );
    // tiny-skia は透明度を掛けた値で持つので、PNG の並び（掛けない値）に戻す
    let rgba = pixmap
        .pixels()
        .iter()
        .flat_map(|p| {
            let c = p.demultiply();
            [c.red(), c.green(), c.blue(), c.alpha()]
        })
        .collect();
    let img =
        image::RgbaImage::from_raw(LOGO_RASTER, LOGO_RASTER, rgba).ok_or("画像を作れません")?;
    crate::image_copy::to_png(&img)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_every_icon_by_its_asset_path() {
        for (name, svg) in ICONS {
            let got = Icons.load(&format!("icons/{name}.svg")).unwrap();
            assert_eq!(got.as_deref(), Some(svg.as_bytes()));
        }
        assert!(Icons.load("icons/nope.svg").unwrap().is_none());
        assert!(Icons.load("win-min.svg").unwrap().is_none());
    }

    #[test]
    fn icon_names_follow_icons_js() {
        // icons.js の 70 個と、jade-rs だけの 1 個（gen-themes.mjs の JADE_RS_ICONS）
        assert_eq!(ICONS.len(), 71);
        assert_eq!(Icon::RefreshCw.name(), "refresh-cw");
        assert_eq!(Icon::Folder.name(), "folder");
        assert_eq!(Icon::StatusHold.name(), "status-hold");
        assert_eq!(Icon::WinClose.name(), "win-close");
    }

    #[test]
    fn every_icon_draws_something() {
        use resvg::{tiny_skia, usvg};
        for (name, svg) in ICONS {
            let tree = usvg::Tree::from_str(svg, &usvg::Options::default())
                .unwrap_or_else(|e| panic!("{name} が読めません: {e}"));
            let mut pixmap = tiny_skia::Pixmap::new(24, 24).unwrap();
            resvg::render(&tree, tiny_skia::Transform::default(), &mut pixmap.as_mut());
            assert!(
                pixmap.pixels().iter().any(|p| p.alpha() > 0),
                "{name} が何も描きません"
            );
        }
    }

    #[test]
    fn logo_keeps_jade_green_not_swapped() {
        let png = logo_png().unwrap();
        let img = image::load_from_memory(&png).unwrap().to_rgba8();
        assert_eq!(img.dimensions(), (LOGO_RASTER, LOGO_RASTER));
        // 勾玉の面の色は #3FB58C（緑が強く、青が赤より強い）。赤と青が入れ替わると #8CB53F（黄緑）になる
        let body = img
            .pixels()
            .filter(|p| p[3] == 255)
            .find(|p| p[1] > 150 && p[1] < 200)
            .copied()
            .expect("勾玉の面の画素がありません");
        assert!(body[2] > body[0], "青より赤が強い: {body:?}");
    }
}
