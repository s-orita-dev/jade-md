//! 画像の貼り付け・ドロップ（Electron 版の `imagepaste.js` と `editor.js` の insertFileLinks）。
//! 画像は一時置き場に保存し、本文に `![画像](images/名前)` を入れる。
//! メモを保存したときに、保存のスレッドで、メモのフォルダの images へ移す（input.rs の `start_save` から `image_store::sync_images`）

use crate::i18n::tr;
use gpui::{ClipboardEntry, ClipboardItem, ImageFormat};

use super::*;
use crate::image_store;

/// 保存する画像（バイト列と拡張子）
struct ClipImage {
    bytes: Vec<u8>,
    ext: &'static str,
}

/// PNG にする（そのまま保存しない形式のため）
fn to_png(bytes: &[u8], format: image::ImageFormat) -> Result<Vec<u8>, String> {
    let img = image::load_from_memory_with_format(bytes, format).map_err(|e| e.to_string())?;
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok(out.into_inner())
}

/// クリップボードの画像を、保存する形にする。PNG・JPEG・GIF（動きを残す）・WebP・SVG はそのまま、ほかは PNG にする
fn from_clipboard(img: &gpui::Image) -> Result<ClipImage, String> {
    let keep = match img.format {
        ImageFormat::Png => Some("png"),
        ImageFormat::Jpeg => Some("jpg"),
        ImageFormat::Gif => Some("gif"),
        ImageFormat::Webp => Some("webp"),
        ImageFormat::Svg => Some("svg"),
        _ => None,
    };
    if let Some(ext) = keep {
        return Ok(ClipImage {
            bytes: img.bytes.clone(),
            ext,
        });
    }
    let format = match img.format {
        ImageFormat::Bmp => image::ImageFormat::Bmp,
        ImageFormat::Tiff => image::ImageFormat::Tiff,
        _ => return Err(tr("この形式の画像は貼り付けられません").into()),
    };
    Ok(ClipImage {
        bytes: to_png(&img.bytes, format)?,
        ext: "png",
    })
}

/// DIB（PrintScreen など）を PNG にする
fn from_dib(dib: &[u8]) -> Result<ClipImage, String> {
    let bmp = image_store::dib_to_bmp(dib).ok_or(tr("画像を読めませんでした"))?;
    Ok(ClipImage {
        bytes: to_png(&bmp, image::ImageFormat::Bmp)?,
        ext: "png",
    })
}

impl Editor {
    /// 貼り付け（Ctrl+V）で画像を入れる。`item` は GPUI が読んだクリップボード（文字が無いとき）。
    /// 表として貼れる文字があれば表を先にする（Excel のセルは画像としてもコピーされるため。Electron 版と同じ順）
    pub(super) fn paste_image(&mut self, item: Option<&ClipboardItem>, cx: &mut Context<Self>) {
        // 閲覧専用では、本文より先にファイルを作ってしまわないよう、ここで止める
        if self.readonly || self.locked {
            return;
        }
        let image = item.and_then(|i| {
            i.entries().iter().find_map(|e| match e {
                ClipboardEntry::Image(img) => Some(img),
                _ => None,
            })
        });
        if image.is_some()
            && let Some(text) = crate::win_clip::text()
            && self.paste_table(&jade_core::textfile::normalize_newlines(&text), cx)
        {
            return;
        }
        let got = match image {
            Some(img) => from_clipboard(img),
            None => match crate::win_clip::dib() {
                Some(dib) => from_dib(&dib),
                None => return, // 画像も文字も無い
            },
        };
        let saved = got.and_then(|img| {
            let dir = image_store::staging_dir().ok_or(tr("画像の置き場所が分かりません"))?;
            image_store::save_image_in(&dir, &img.bytes, img.ext)
        });
        match saved {
            Ok(name) => {
                let text = format!("\n{}\n", image_store::image_markdown(tr("画像"), &name));
                self.insert(&text, EditKind::Other, cx);
            }
            Err(e) => cx.emit(EditorEvent::SaveFailed(crate::i18n::tf!(
                "画像を貼り付けられませんでした。\n{e}",
                e = e
            ))),
        }
    }

    /// エクスプローラーからドロップしたファイルを入れる。`at` はドロップした位置（分からなければカーソルの位置）。
    /// .md はタブで開く（`as_links` なら、ほかのファイルと同じくリンクにする）。
    /// 画像はメモの画像として取り込み、それ以外のファイルはリンクにして、1 行に 1 つずつ入れる
    pub(super) fn drop_files(
        &mut self,
        paths: &[PathBuf],
        at: Option<usize>,
        as_links: bool,
        cx: &mut Context<Self>,
    ) {
        let (docs, paths): (Vec<PathBuf>, Vec<PathBuf>) = paths
            .iter()
            .cloned()
            .partition(|p| !as_links && crate::app::loose::is_markdown(p));
        if !docs.is_empty() {
            cx.emit(EditorEvent::OpenDocs(docs));
        }
        if paths.is_empty() || self.readonly || self.locked {
            return;
        }
        let (images, others): (Vec<PathBuf>, Vec<PathBuf>) = paths
            .iter()
            .cloned()
            .partition(|p| image_store::is_image_path(p));
        let mut parts: Vec<String> = Vec::new();
        if !images.is_empty() {
            let imported = image_store::staging_dir()
                .ok_or_else(|| tr("画像の置き場所が分かりません").to_owned())
                .and_then(|dir| image_store::import_image_files_in(&dir, &images));
            match imported {
                Ok(v) => parts.extend(
                    v.iter()
                        .map(|i| image_store::image_markdown(&i.alt, &i.name)),
                ),
                // 画像を取り込めなくても、ほかのファイルのリンクは入れる（Electron 版と同じ）
                Err(e) => cx.emit(EditorEvent::SaveFailed(crate::i18n::tf!(
                    "画像を取り込めませんでした。\n{e}",
                    e = e
                ))),
            }
        }
        // 画像でないファイル（フォルダも）は、そのファイルへのリンクにする
        parts.extend(
            others
                .iter()
                .map(|p| link::file_link_text(&p.to_string_lossy())),
        );
        if parts.is_empty() {
            return;
        }
        let text = parts.join("\n");
        if let Some(at) = at {
            let at = at.min(self.buffer.len());
            self.selection = Selection::caret(at);
            self.extra.clear();
        }
        self.insert(&text, EditKind::Other, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dib_becomes_png() {
        // 2x1・32 ビット・BI_RGB の DIB（下から上の行の順。青・緑・赤・予備の順）
        let mut dib = vec![0u8; 40];
        dib[0] = 40;
        dib[4] = 2;
        dib[8] = 1;
        dib[12] = 1;
        dib[14] = 32;
        dib.extend_from_slice(&[0, 0, 255, 0, 255, 0, 0, 0]);
        let img = from_dib(&dib).unwrap();
        assert_eq!(img.ext, "png");
        let back = image::load_from_memory(&img.bytes).unwrap().to_rgb8();
        assert_eq!(back.dimensions(), (2, 1));
        assert_eq!(back.get_pixel(0, 0).0, [255, 0, 0]);
        assert_eq!(back.get_pixel(1, 0).0, [0, 0, 255]);
    }
}
