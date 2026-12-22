//! 貼り付け・ドロップした画像の保存（GPUI に依存しない部分）。
//! Electron 版の `main/store.js`（saveImage・importImageFiles）と `main/vault.js`（syncImages）と同じ規則にする。
//! - 画像は、いったん一時置き場（`%APPDATA%\Jade\images`。Electron 版と同じ場所）に「時刻-乱数.拡張子」の名前で置く
//! - メモを保存したときに、本文が参照する画像を、メモのフォルダの `images` へ移す
//! - 本文からは `![画像](images/名前)` で参照する（VS Code などでもそのまま表示できる）

use crate::i18n::{tf, tr};
use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::{SystemTime, UNIX_EPOCH};

use regex::Regex;

/// メモに入れられる画像の拡張子（Electron 版の IMAGE_EXTS と同じ）
pub const IMAGE_EXTS: [&str; 7] = ["png", "jpg", "jpeg", "gif", "webp", "bmp", "svg"];
/// 入れられる画像の大きさの上限（20MB）
pub const MAX_IMAGE: u64 = 20 * 1024 * 1024;
/// メモのフォルダの中の画像の置き場所
pub const IMAGE_DIR: &str = "images";

/// 画像のファイル名に使える文字: 文字（日本語を含む）・数字・結合文字・`_`・`.`・`-`。
/// パスの区切りや `:` は含まないので、images フォルダの外は指せない
const IMAGE_NAME: &str = r"[\p{L}\p{N}\p{M}_.\-]+";
static IMAGE_NAME_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(r"^{IMAGE_NAME}\.(?i:{})$", IMAGE_EXTS.join("|"))).expect("固定の正規表現")
});
/// 本文の `![…](images/名前)`（`./images/` も同じ）
static IMAGE_REF_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"!\[[^\]]*\]\((?:\./)?images/({IMAGE_NAME}\.(?i:{}))\)",
        IMAGE_EXTS.join("|")
    ))
    .expect("固定の正規表現")
});

/// 一時置き場（保存前の画像を置く。Electron 版と共通）
pub fn staging_dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|d| Path::new(&d).join("Jade").join(IMAGE_DIR))
}

/// 画像のファイルか（拡張子で見る）
pub fn is_image_path(p: &Path) -> bool {
    p.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| IMAGE_EXTS.contains(&e.to_ascii_lowercase().as_str()))
}

/// 画像のファイル名として使える名前か
pub fn is_image_name(name: &str) -> bool {
    IMAGE_NAME_RE.is_match(name)
}

/// 新しい画像の名前（`1732680000000-k3x9qa.png` の形。Electron 版と同じ）
fn new_image_name(ext: &str) -> String {
    let ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    // 乱数は、毎回変わる種の hasher から作る（同じミリ秒に続けて作っても重ならないように）
    let mut h = RandomState::new().build_hasher();
    h.write_u128(ms);
    let mut n = h.finish();
    let digits = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let rand: String = (0..6)
        .map(|_| {
            let c = digits[(n % 36) as usize] as char;
            n /= 36;
            c
        })
        .collect();
    format!("{ms}-{rand}.{ext}")
}

/// 画像を `dir` に保存して、ファイル名を返す
pub fn save_image_in(dir: &Path, data: &[u8], ext: &str) -> Result<String, String> {
    if data.len() as u64 > MAX_IMAGE {
        return Err(tr("画像が大きすぎます（20MBまで）").into());
    }
    if !IMAGE_EXTS.contains(&ext) {
        return Err(tr("この形式の画像は貼り付けられません").into());
    }
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let name = new_image_name(ext);
    jade_core::slow_io::pause();
    std::fs::write(dir.join(&name), data).map_err(|e| e.to_string())?;
    Ok(name)
}

/// 取り込んだ画像
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Imported {
    /// 保存したファイル名
    pub name: String,
    /// 元のファイル名（拡張子なし）。画像の説明にする
    pub alt: String,
}

/// ドロップされた画像ファイルを `dir` にコピーする。画像でないもの・大きすぎるもの・読めないものは飛ばす
pub fn import_image_files_in(dir: &Path, paths: &[PathBuf]) -> Result<Vec<Imported>, String> {
    let mut out = Vec::new();
    for p in paths {
        let ext = p
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();
        let fits = std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.len() <= MAX_IMAGE);
        if !IMAGE_EXTS.contains(&ext.as_str()) || !fits {
            continue;
        }
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let name = new_image_name(&ext);
        std::fs::copy(p, dir.join(&name)).map_err(|e| e.to_string())?;
        let alt = p
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        out.push(Imported { name, alt });
    }
    Ok(out)
}

/// 本文に入れる画像の書き方。説明の `[` `]` `|` は書き方を崩すので取り除く
pub fn image_markdown(alt: &str, name: &str) -> String {
    let alt: String = alt
        .chars()
        .filter(|c| !matches!(c, '[' | ']' | '|'))
        .collect();
    format!("![{alt}](images/{name})")
}

/// 本文が参照する、images フォルダの画像の名前
pub fn referenced_images(body: &str) -> Vec<&str> {
    IMAGE_REF_RE
        .captures_iter(body)
        .filter_map(|c| c.get(1).map(|m| m.as_str()))
        .collect()
}

/// 本文が参照する画像のうち、メモのフォルダの images に無く、一時置き場にあるものを移す。
/// 移せなかったものがあっても残りは続け、最初の失敗を返す
pub fn sync_images(body: &str, staging: &Path, memo_dir: &Path) -> Result<(), String> {
    let mut first_err = None;
    for name in referenced_images(body) {
        let dest = memo_dir.join(IMAGE_DIR).join(name);
        let staged = staging.join(name);
        // 画像があるかを見る前に、遅いディスクの見せかけ（E2E のときだけ。save-prep-stall.test.mjs）
        jade_core::slow_io::pause();
        if dest.exists() || !staged.is_file() {
            continue;
        }
        let moved = std::fs::create_dir_all(memo_dir.join(IMAGE_DIR))
            .and_then(|_| move_file(&staged, &dest));
        if let Err(e) = moved {
            first_err.get_or_insert(tf!(
                "画像 {name} を移せませんでした: {e}",
                name = name,
                e = e
            ));
        }
    }
    first_err.map_or(Ok(()), Err)
}

/// メモを別のフォルダへ移したとき: 本文が参照する画像のうち、新しいフォルダの images に無いものを、
/// 元のフォルダの images からコピーする（元の画像は、同じフォルダのほかのメモも使っているかもしれないので残す。
/// Electron 版の syncImages と同じ）。コピーできなかったものがあっても残りは続け、最初の失敗を返す
pub fn copy_images(body: &str, src_dir: &Path, dest_dir: &Path) -> Result<(), String> {
    let mut first_err = None;
    for name in referenced_images(body) {
        let from = src_dir.join(IMAGE_DIR).join(name);
        let dest = dest_dir.join(IMAGE_DIR).join(name);
        if dest.exists() || !from.is_file() {
            continue;
        }
        let r = std::fs::create_dir_all(dest_dir.join(IMAGE_DIR))
            .and_then(|_| std::fs::copy(&from, &dest).map(|_| ()));
        if let Err(e) = r {
            first_err.get_or_insert(tf!(
                "画像 {name} をコピーできませんでした: {e}",
                name = name,
                e = e
            ));
        }
    }
    first_err.map_or(Ok(()), Err)
}

/// ファイルを移す（別のドライブへは rename できないので、コピーしてから消す）。
///   コピーに切り替えるのは別のドライブのときだけ（main/vault.js 594〜602 行の EXDEV）。
///   ほかのアプリが開いているなどで失敗したときにコピーすると、元を消せずに両方に残るため
pub fn move_file(src: &Path, dest: &Path) -> std::io::Result<()> {
    match std::fs::rename(src, dest) {
        Ok(()) => return Ok(()),
        // ERROR_NOT_SAME_DEVICE（17）
        Err(e)
            if e.kind() == std::io::ErrorKind::CrossesDevices || e.raw_os_error() == Some(17) => {}
        Err(e) => return Err(e),
    }
    std::fs::copy(src, dest)?;
    if let Err(e) = std::fs::remove_file(src) {
        // 元を消せなければ、写しを消して失敗を返す（同じメモが 2 つにならないように）
        let _ = std::fs::remove_file(dest);
        return Err(e);
    }
    Ok(())
}

/// 一時置き場にある画像（`images/名前` の参照で、メモのフォルダに無いとき。保存前のメモに貼った画像）
pub fn staged_image(href: &str) -> Option<PathBuf> {
    let name = href
        .strip_prefix("./")
        .unwrap_or(href)
        .strip_prefix("images/")?;
    if !is_image_name(name) {
        return None;
    }
    let p = staging_dir()?.join(name);
    p.is_file().then_some(p)
}

/// クリップボードの DIB（ヘッダーと画素。PrintScreen などが入れる形）を、BMP のファイルの形にする。
/// 先頭に BITMAPFILEHEADER（14 バイト）を付け、画素の始まりの位置を計算する
pub fn dib_to_bmp(dib: &[u8]) -> Option<Vec<u8>> {
    let u32_at = |i: usize| Some(u32::from_le_bytes(dib.get(i..i + 4)?.try_into().ok()?));
    let header = u32_at(0)?;
    let bit_count = u16::from_le_bytes(dib.get(14..16)?.try_into().ok()?);
    let compression = u32_at(16)?;
    let clr_used = u32_at(32)?;
    let colors = match clr_used {
        0 if bit_count <= 8 => 1u32 << bit_count,
        n => n,
    };
    // BITMAPINFOHEADER（40 バイト）の BI_BITFIELDS（3）・BI_ALPHABITFIELDS（6）は、ヘッダーの後ろに色の区切りがある
    let masks = match (header, compression) {
        (40, 3) => 12,
        (40, 6) => 16,
        _ => 0,
    };
    // ヘッダーの長さと色の数は外から来る値なので、あふれたら読めない DIB とする
    let offset = colors
        .checked_mul(4)?
        .checked_add(masks)?
        .checked_add(header)?
        .checked_add(14)?;
    let size = u32::try_from(14 + dib.len()).ok()?;
    let mut out = Vec::with_capacity(dib.len() + 14);
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&size.to_le_bytes());
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(&offset.to_le_bytes());
    out.extend_from_slice(dib);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// ほかのアプリが削除の共有を許さずに開いているメモは、移せずに元の場所だけに残る（両方に残らない）。
    /// Electron 版の main/vault.js 594〜602 行は、別のドライブのときだけコピーに切り替える
    #[cfg(windows)]
    #[test]
    fn move_failure_leaves_no_copy() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = std::env::temp_dir().join(format!("jade-gpui-move-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("b")).unwrap();
        let (src, dest) = (dir.join("メモ.md"), dir.join("b").join("メモ.md"));
        std::fs::write(&src, "本文").unwrap();
        // 読み取りの共有だけを許して開いておく（同期の道具やエディタが開いているのと同じ）
        let held = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&src)
            .unwrap();
        let r = move_file(&src, &dest);
        let (src_left, dest_made) = (src.exists(), dest.exists());
        drop(held);
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(r.is_err());
        assert!(src_left);
        assert!(!dest_made, "移せなかったのに、移動先に写しができた");
    }

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("jade-gpui-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn names_are_ascii_and_unique() {
        let a = new_image_name("png");
        let b = new_image_name("png");
        assert_ne!(a, b);
        assert!(is_image_name(&a));
        assert!(a.is_ascii() && a.ends_with(".png"));
        // 区切り・空白・知らない拡張子は名前として使えない
        assert!(is_image_name("図_1.PNG"));
        assert!(!is_image_name("../a.png"));
        assert!(!is_image_name("a b.png"));
        assert!(!is_image_name("a.exe"));
    }

    #[test]
    fn markdown_and_refs() {
        assert_eq!(image_markdown("図[1]|x", "a.png"), "![図1x](images/a.png)");
        let body = "![画像](images/a.png)\n![図|300](./images/b.JPG)\n![外](other/c.png)\n![x](images/../d.png)";
        assert_eq!(referenced_images(body), vec!["a.png", "b.JPG"]);
    }

    #[test]
    fn save_import_and_sync() {
        let staging = temp("img-staging");
        let memo_dir = temp("img-memo");
        // 保存: 大きすぎ・知らない形式は断る
        let name = save_image_in(&staging, b"png", "png").unwrap();
        assert!(staging.join(&name).is_file());
        assert!(save_image_in(&staging, b"x", "exe").is_err());

        // 取り込み: 画像だけをコピーし、元のファイル名を説明にする
        let src = memo_dir.join("スクショ.jpg");
        std::fs::write(&src, b"jpg").unwrap();
        let txt = memo_dir.join("a.txt");
        std::fs::write(&txt, b"t").unwrap();
        let got = import_image_files_in(&staging, &[src.clone(), txt]).unwrap();
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].alt, "スクショ");
        assert!(src.is_file(), "元のファイルは残す");

        // 保存のとき: 参照している画像だけをメモのフォルダへ移す
        let body = format!("{}\n", image_markdown("画像", &name));
        sync_images(&body, &staging, &memo_dir).unwrap();
        assert!(memo_dir.join("images").join(&name).is_file());
        assert!(!staging.join(&name).exists());
        assert!(
            staging.join(&got[0].name).exists(),
            "参照していないものは残す"
        );
        // 2 回目は何もしない
        sync_images(&body, &staging, &memo_dir).unwrap();

        std::fs::remove_dir_all(&staging).unwrap();
        std::fs::remove_dir_all(&memo_dir).unwrap();
    }

    #[test]
    fn copies_images_when_moved() {
        let src = temp("img-move-src");
        let dest = temp("img-move-dest");
        std::fs::create_dir_all(src.join("images")).unwrap();
        std::fs::write(src.join("images").join("a.png"), b"a").unwrap();
        copy_images("![x](images/a.png) ![y](images/none.png)", &src, &dest).unwrap();
        assert!(dest.join("images").join("a.png").is_file());
        assert!(src.join("images").join("a.png").is_file(), "元の画像は残す");
        std::fs::remove_dir_all(&src).unwrap();
        std::fs::remove_dir_all(&dest).unwrap();
    }

    #[test]
    fn dib_header_offsets() {
        // 32 ビット・BI_BITFIELDS の BITMAPINFOHEADER（1x1）: 14 + 40 + 12 の位置から画素
        let mut dib = vec![0u8; 40];
        dib[0] = 40;
        dib[4] = 1; // 幅
        dib[8] = 1; // 高さ
        dib[12] = 1; // 面
        dib[14] = 32; // ビット数
        dib[16] = 3; // BI_BITFIELDS
        dib.extend_from_slice(&[0, 0, 0xff, 0, 0, 0xff, 0, 0, 0xff, 0, 0, 0]);
        dib.extend_from_slice(&[1, 2, 3, 0]);
        let bmp = dib_to_bmp(&dib).unwrap();
        assert_eq!(&bmp[..2], b"BM");
        assert_eq!(u32::from_le_bytes(bmp[10..14].try_into().unwrap()), 66);
        assert_eq!(bmp.len(), dib.len() + 14);
        // 8 ビットは色の表（256 色）の後ろから
        let mut dib8 = vec![0u8; 40];
        dib8[0] = 40;
        dib8[14] = 8;
        let bmp8 = dib_to_bmp(&dib8).unwrap();
        assert_eq!(
            u32::from_le_bytes(bmp8[10..14].try_into().unwrap()),
            14 + 40 + 1024
        );
        assert_eq!(dib_to_bmp(&[0; 4]), None);
    }

    /// クリップボードの値は外から来るので、壊れた色の数・ヘッダーの長さでもあふれずに None を返す（レビュー 3 の細かい 12）
    #[test]
    fn broken_dib_sizes_do_not_overflow() {
        let mut dib = vec![0u8; 40];
        dib[0..4].copy_from_slice(&40u32.to_le_bytes());
        dib[14..16].copy_from_slice(&24u16.to_le_bytes());
        dib[32..36].copy_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
        assert_eq!(dib_to_bmp(&dib), None);
        let mut dib = vec![0u8; 40];
        dib[0..4].copy_from_slice(&0xFFFF_FFF0u32.to_le_bytes());
        dib[14..16].copy_from_slice(&24u16.to_le_bytes());
        dib[32..36].copy_from_slice(&4u32.to_le_bytes());
        assert_eq!(dib_to_bmp(&dib), None);
    }
}
