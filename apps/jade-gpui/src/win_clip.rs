//! GPUI が扱わないクリップボードの形式を、Windows の API で直接読み書きする。
//! - DIB（PrintScreen・一部のアプリが画像を入れる形。GPUI は PNG・JPEG・GIF・SVG しか読まない）
//! - 文字（GPUI は、画像と文字の両方があると片方しか返さないので、画像のときに文字も見るため）
//! - 書式付きの文字の書き込み（GPUI は文字だけしか入れないので、文字と HTML を一緒に入れるため）
//! - 画像の書き込み（GPUI は PNG しか入れないので、PNG を読まないアプリのために DIB も入れる）

#[cfg(windows)]
mod imp {
    use std::time::{Duration, Instant};

    use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL};
    use windows::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardSequenceNumber,
        IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
    };
    use windows::Win32::System::Memory::{
        GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
    };
    use windows::core::w;

    use crate::i18n::tr;

    const CF_DIB: u32 = 8;
    const CF_UNICODETEXT: u32 = 13;
    /// ほかのプロセスがクリップボードを開いている間、開き直すまでの間と上限
    const RETRY_GAP: Duration = Duration::from_millis(30);
    const RETRY_LIMIT: Duration = Duration::from_secs(1);

    /// クリップボードを開いて、その形式の中身を `f` に渡す（無い・開けないときは None）
    fn with_data<R>(format: u32, f: impl FnOnce(&[u8]) -> R) -> Option<R> {
        // SAFETY: 開いたクリップボードは必ず閉じる。中身は GlobalLock している間だけ読む
        unsafe {
            IsClipboardFormatAvailable(format).ok()?;
            OpenClipboard(None).ok()?;
            let out = GetClipboardData(format).ok().and_then(|h| {
                let g = HGLOBAL(h.0);
                let ptr = GlobalLock(g) as *const u8;
                if ptr.is_null() {
                    return None;
                }
                let r = f(std::slice::from_raw_parts(ptr, GlobalSize(g)));
                let _ = GlobalUnlock(g);
                Some(r)
            });
            let _ = CloseClipboard();
            out
        }
    }

    pub fn dib() -> Option<Vec<u8>> {
        with_data(CF_DIB, <[u8]>::to_vec)
    }

    pub fn text() -> Option<String> {
        with_data(CF_UNICODETEXT, |b| {
            let wide: Vec<u16> = b
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| u16::from_le_bytes(*c))
                .take_while(|&c| c != 0)
                .collect();
            String::from_utf16_lossy(&wide)
        })
    }

    /// `data` を形式 `format` で入れる（開いたクリップボードの中で呼ぶ）
    unsafe fn set(format: u32, data: &[u8]) -> Result<(), String> {
        // SAFETY: 確保したメモリに書いてから渡す。渡せなかったときは自分で解放する
        unsafe {
            let g = GlobalAlloc(GMEM_MOVEABLE, data.len()).map_err(|e| e.to_string())?;
            let ptr = GlobalLock(g) as *mut u8;
            if ptr.is_null() {
                let _ = GlobalFree(Some(g));
                return Err(tr("メモリを確保できませんでした").into());
            }
            std::ptr::copy_nonoverlapping(data.as_ptr(), ptr, data.len());
            let _ = GlobalUnlock(g);
            if let Err(e) = SetClipboardData(format, Some(HANDLE(g.0))) {
                let _ = GlobalFree(Some(g));
                return Err(e.to_string());
            }
            Ok(())
        }
    }

    /// 画像を PNG と DIB の両方で入れる
    pub fn write_image(png: &[u8], dib: &[u8]) -> Result<(), String> {
        // SAFETY: write_all が開いたクリップボードの中で呼ぶ
        write_all(|| unsafe {
            set(RegisterClipboardFormatW(w!("PNG")), png).and_then(|_| set(CF_DIB, dib))
        })
    }

    /// 文字と HTML（「HTML Format」の中身）を一緒に入れる
    pub fn write_rich(text: &str, cf_html: &[u8]) -> Result<(), String> {
        let wide: Vec<u8> = text
            .encode_utf16()
            .chain([0])
            .flat_map(u16::to_le_bytes)
            .collect();
        // SAFETY: write_all が開いたクリップボードの中で呼ぶ
        write_all(|| unsafe {
            set(CF_UNICODETEXT, &wide)
                .and_then(|_| set(RegisterClipboardFormatW(w!("HTML Format")), cf_html))
        })
    }

    /// クリップボードの中身が替わるたびに増える番号
    pub fn sequence() -> u32 {
        // SAFETY: 引数も後始末も無い
        unsafe { GetClipboardSequenceNumber() }
    }

    /// クリップボードを空にして、`put` で入れる。ほかのプロセスが開いている間は、少し待って開き直す
    fn write_all(put: impl FnOnce() -> Result<(), String>) -> Result<(), String> {
        let end = Instant::now() + RETRY_LIMIT;
        // SAFETY: 開いたクリップボードは必ず閉じる
        unsafe {
            while OpenClipboard(None).is_err() {
                if Instant::now() >= end {
                    // Electron 版の main/clipboard.js 37 行と同じ文
                    return Err(tr("クリップボードに書き込めませんでした（ほかのアプリがクリップボードを使っている可能性があります）").into());
                }
                std::thread::sleep(RETRY_GAP);
            }
            let r = EmptyClipboard()
                .map_err(|e| e.to_string())
                .and_then(|_| put());
            let _ = CloseClipboard();
            r
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use crate::i18n::tr;

    pub fn dib() -> Option<Vec<u8>> {
        None
    }
    pub fn text() -> Option<String> {
        None
    }
    pub fn write_image(_png: &[u8], _dib: &[u8]) -> Result<(), String> {
        Err(tr("この OS では画像をコピーできません").into())
    }
    pub fn write_rich(_text: &str, _cf_html: &[u8]) -> Result<(), String> {
        Err(tr("この OS では書式付きでコピーできません").into())
    }
    pub fn sequence() -> u32 {
        0
    }
}

/// DIB（E2E のときは、ユーザーの OS のクリップボードを読まない。E2E のクリップボードに DIB は無い）
pub fn dib() -> Option<Vec<u8>> {
    if gpui::e2e_enabled() {
        return None;
    }
    imp::dib()
}

/// 文字（E2E のときは、E2E のクリップボード。app/e2e）
pub fn text() -> Option<String> {
    if gpui::e2e_enabled() {
        return gpui::e2e_read_clipboard().and_then(|c| c.text());
    }
    imp::text()
}

/// 文字と、貼り付ける HTML の断片を入れる（E2E のときは、E2E のクリップボードの文字に、断片を添える）
pub fn write_rich(text: &str, fragment: &str) -> Result<(), String> {
    if gpui::e2e_enabled() {
        gpui::e2e_write_clipboard(gpui::ClipboardItem::new_string_with_metadata(
            text.to_owned(),
            fragment.to_owned(),
        ));
        return Ok(());
    }
    imp::write_rich(text, &crate::rich_copy::cf_html(fragment))
}

/// クリップボードの番号。待っている間に、ほかのコピーがあったかを見分ける（E2E のときは、ユーザーのコピーを見ない）
pub fn sequence() -> u32 {
    if gpui::e2e_enabled() {
        return 0;
    }
    imp::sequence()
}

/// 画像を入れる（E2E のときは、E2E のクリップボードに PNG として入れる）
pub fn write_image(png: &[u8], dib: &[u8]) -> Result<(), String> {
    if gpui::e2e_enabled() {
        gpui::e2e_write_clipboard(gpui::ClipboardItem::new_image(&gpui::Image::from_bytes(
            gpui::ImageFormat::Png,
            png.to_vec(),
        )));
        return Ok(());
    }
    imp::write_image(png, dib)
}
