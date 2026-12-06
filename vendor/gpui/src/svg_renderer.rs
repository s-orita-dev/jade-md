use crate::{AssetSource, DevicePixels, IsZero, Result, SharedString, Size};
use resvg::tiny_skia::Pixmap;
use std::{
    hash::Hash,
    sync::{Arc, LazyLock},
};

/// When rendering SVGs, we render them at twice the size to get a higher-quality result.
pub const SMOOTH_SVG_SCALE_FACTOR: f32 = 2.;

#[derive(Clone, PartialEq, Hash, Eq)]
pub(crate) struct RenderSvgParams {
    pub(crate) path: SharedString,
    pub(crate) size: Size<DevicePixels>,
}

/// SVG を画素にするもの（jade-rs: 本文の SVG を描く幅で画素にするのに、アプリから使う）
#[derive(Clone)]
pub struct SvgRenderer {
    asset_source: Arc<dyn AssetSource>,
    usvg_options: Arc<usvg::Options<'static>>,
}

/// 画素にする大きさ
pub enum SvgSize {
    /// この幅にする（高さは縦横比のまま）
    Size(Size<DevicePixels>),
    /// 図の大きさにこの倍率を掛ける
    ScaleFactor(f32),
}

/// SVG の文字に使う字形の一覧（システムの字形。はじめて使うときに 1 回だけ読む）。
/// jade-rs: どの字形のファイルも、開いたまま（写像して）共有する。fontdb は字形のファイルを、中身を見るたびに
/// 開き直して写像し直す。usvg は文字ごとに、代わりの字形を探して一覧の字形の中身を次々に見るので、日本語の流れ図
/// （文字 110 個・システムの字形 432 個）で、字を組むだけで 1 枚 10〜55 秒かかっていた（開いたままなら 0.05〜0.4 秒）。
/// 写像は中身を読み込まない（見た所だけを OS がファイルのキャッシュに読む）ので、Private のメモリは増えない（見立て）
static FONT_DB: LazyLock<Arc<usvg::fontdb::Database>> = LazyLock::new(|| {
    let mut db = usvg::fontdb::Database::new();
    db.load_system_fonts();
    let ids: Vec<_> = db.faces().map(|f| f.id).collect();
    for id in ids {
        // SAFETY: fontdb の決まりで、写像したファイルを外から書き換えてはいけない。Windows では、写像している
        //   ファイルは消す・縮めることができない（字形のアンインストール・入れ直しは、Jade を終えるまで失敗するはず。
        //   確かめていない）ので、読んでいる途中に中身が無くなることは無い。ただし、その場での上書きは止められない。
        //   システムの字形のファイルをその場で上書きする道具は知られていないので、この危険は受け入れる。
        //   開けなかった字形は、今までどおり使うたびに開く形のまま残る
        unsafe {
            db.make_shared_face_data(id);
        }
    }
    Arc::new(db)
});

/// jade-rs: SVG の文字に使う字形の一覧（描く・画像をコピーするの両方で同じものを使う）
pub fn svg_font_db() -> Arc<usvg::fontdb::Database> {
    FONT_DB.clone()
}

impl SvgRenderer {
    /// 作る。`asset_source` は、アイコンなどの SVG を読む元
    pub fn new(asset_source: Arc<dyn AssetSource>) -> Self {
        let default_font_resolver = usvg::FontResolver::default_font_selector();
        let font_resolver = Box::new(
            move |font: &usvg::Font, db: &mut Arc<usvg::fontdb::Database>| {
                if db.is_empty() {
                    *db = FONT_DB.clone();
                }
                default_font_resolver(font, db)
            },
        );
        let options = usvg::Options {
            font_resolver: usvg::FontResolver {
                select_font: font_resolver,
                select_fallback: usvg::FontResolver::default_fallback_selector(),
            },
            ..Default::default()
        };
        Self {
            asset_source,
            usvg_options: Arc::new(options),
        }
    }

    pub(crate) fn render(
        &self,
        params: &RenderSvgParams,
    ) -> Result<Option<(Size<DevicePixels>, Vec<u8>)>> {
        anyhow::ensure!(!params.size.is_zero(), "can't render at a zero size");

        // Load the tree.
        let Some(bytes) = self.asset_source.load(&params.path)? else {
            return Ok(None);
        };

        let pixmap = self.render_pixmap(&bytes, SvgSize::Size(params.size))?;

        // Convert the pixmap's pixels into an alpha mask.
        let size = Size::new(
            DevicePixels(pixmap.width() as i32),
            DevicePixels(pixmap.height() as i32),
        );
        let alpha_mask = pixmap
            .pixels()
            .iter()
            .map(|p| p.alpha())
            .collect::<Vec<_>>();
        Ok(Some((size, alpha_mask)))
    }

    /// SVG の中身 `bytes` を、大きさ `size` の画素（色に α を掛けた RGBA）にする
    pub fn render_pixmap(&self, bytes: &[u8], size: SvgSize) -> Result<Pixmap, usvg::Error> {
        self.render_pixmap_with_scale(bytes, size)
            .map(|(pixmap, _)| pixmap)
    }

    /// jade-rs: render_pixmap と同じ。使った倍率も返す。`ScaleFactor` のときは、画素の 1 辺・画素数が
    /// 上限（assets.rs の fit_image_scale）に収まるよう、倍率を小さくする（元は図の 1 辺が 8192 を超えると、
    /// 2 倍で 16384 を超え、テクスチャにできずに描けなかった）
    pub fn render_pixmap_with_scale(
        &self,
        bytes: &[u8],
        size: SvgSize,
    ) -> Result<(Pixmap, f32), usvg::Error> {
        // jade-rs の E2E: SVG を画素にした回数を数える（e2e.rs。E2E でなければ何もしない）
        crate::e2e::count_svg_render();
        // jade-rs の E2E: 画素にした大きさと時間を残す（e2e.rs の log_svg_render）
        let started = std::time::Instant::now();
        // jade-rs: 大きさを持たない SVG は 300×150（ブラウザと同じ。assets.rs の svg_with_default_size）
        let tree = usvg::Tree::from_data(&crate::svg_with_default_size(bytes), &self.usvg_options)?;
        let svg_size = tree.size();
        let scale = match size {
            SvgSize::Size(size) => size.width.0 as f32 / svg_size.width(),
            SvgSize::ScaleFactor(scale) => {
                crate::fit_image_scale(svg_size.width(), svg_size.height(), scale)
            }
        };
        let (width, height) = (
            (svg_size.width() * scale) as u32,
            (svg_size.height() * scale) as u32,
        );

        // Render the SVG to a pixmap with the specified width and height.
        let Some(mut pixmap) = resvg::tiny_skia::Pixmap::new(width, height) else {
            crate::e2e::log_svg_render(started.elapsed(), width, height, false);
            return Err(usvg::Error::InvalidSize);
        };

        let transform = resvg::tiny_skia::Transform::from_scale(scale, scale);

        resvg::render(&tree, transform, &mut pixmap.as_mut());
        crate::e2e::log_svg_render(started.elapsed(), width, height, true);

        Ok((pixmap, scale))
    }
}
