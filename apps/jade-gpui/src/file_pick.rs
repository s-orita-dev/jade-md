//! ファイル・フォルダを選ぶ OS の窓（開く・保存）。
//! GPUI の prompt_for_paths・prompt_for_new_path は使わず、ここで Windows の窓を直に開く。
//! - 持ち主はいつも Jade のウィンドウにする（GPUI は GetActiveWindow で探すので、取れないと持ち主なしで開き、
//!   窓を出している間も本体を押して打てる。そのとき字が 2 回ずつ本文に入った。ask.rs の頭の説明と同じ現象）
//! - 種類の絞り込みを付けられる（取り込むファイルは Electron 版の main/files.js 92 行と同じく .md・.txt）
//! - 窓を出している間は `is_open` が true（本体の入力を止めるのに使う）
//! - E2E（tools/e2e）のときは OS の窓を出さず、ケースが前もって決めた答えを返す（e2e_outside.rs。Electron 版の KM_TEST_PICK_DIRS・
//!   KM_TEST_EXPORT_DIR にあたる）

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

/// OS のファイルの窓を出している間 true
static OPEN: AtomicBool = AtomicBool::new(false);

/// OS のファイルの窓を出しているか
pub fn is_open() -> bool {
    OPEN.load(Ordering::Relaxed)
}

/// 窓を出している間だけ `OPEN` を立てる（途中で戻っても下ろす）
struct OpenGuard;
impl OpenGuard {
    fn new() -> Self {
        OPEN.store(true, Ordering::Relaxed);
        OpenGuard
    }
}
impl Drop for OpenGuard {
    fn drop(&mut self) {
        OPEN.store(false, Ordering::Relaxed);
    }
}

/// 窓の持ち主にする Jade のウィンドウ。前に出ているのが Jade の窓（GPUI の Zed::Window）ならそれ、
/// ほかのアプリが前なら Jade の見えている本体の窓（道具の窓は除く。drive.ps1 の MainOf と同じ決まり）。無ければ None
fn jade_owner() -> Option<windows::Win32::Foundation::HWND> {
    use windows::Win32::Foundation::{HWND, LPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GWL_EXSTYLE, GetClassNameW, GetForegroundWindow, GetWindowLongW,
        GetWindowThreadProcessId, IsWindowVisible, WS_EX_TOOLWINDOW,
    };
    fn is_jade_main(h: HWND) -> bool {
        unsafe {
            let mut pid = 0u32;
            GetWindowThreadProcessId(h, Some(&mut pid));
            let mut cls = [0u16; 64];
            let n = GetClassNameW(h, &mut cls) as usize;
            pid == std::process::id()
                && IsWindowVisible(h).as_bool()
                && String::from_utf16_lossy(&cls[..n]) == "Zed::Window"
                && (GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0) == 0
        }
    }
    unsafe extern "system" fn each(h: HWND, found: LPARAM) -> windows::core::BOOL {
        if is_jade_main(h) {
            unsafe { *(found.0 as *mut isize) = h.0 as isize };
            return false.into();
        }
        true.into()
    }
    let fg = unsafe { GetForegroundWindow() };
    if !fg.is_invalid() && is_jade_main(fg) {
        return Some(fg);
    }
    let mut found: isize = 0;
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut found as *mut isize as isize));
    }
    (found != 0).then_some(HWND(found as *mut _))
}

/// 開く窓の選び方
#[derive(Default)]
pub struct Open<'a> {
    /// 種類の絞り込み（表示名, `*.md;*.txt` の形のパターン）。無ければすべてのファイル
    pub filter: Option<(&'a str, &'a str)>,
    /// 複数を選べる
    pub multiple: bool,
    /// フォルダを選ぶ
    pub folders: bool,
    /// OK のボタンの文（無ければ OS の既定）
    pub ok_label: Option<&'a str>,
}

/// ファイル（フォルダ）を選ぶ窓を開く。持ち主は Jade のウィンドウ（OS の窓が Jade の後ろに隠れず、ほかのアプリの子にも
/// ならず、出している間は本体を押せないように。jade_owner）。やめたら None
pub fn pick_open(opts: Open) -> Result<Option<Vec<PathBuf>>, String> {
    if let Some(r) = crate::e2e_outside::pick_open(&opts) {
        return Ok(r);
    }
    use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
    use windows::Win32::UI::Shell::{
        FILEOPENDIALOGOPTIONS, FOS_ALLOWMULTISELECT, FOS_FILEMUSTEXIST, FOS_PICKFOLDERS,
        FileOpenDialog, IFileOpenDialog,
    };
    use windows::core::{HSTRING, PCWSTR};

    let _guard = OpenGuard::new();
    let dialog: IFileOpenDialog = create(&FileOpenDialog)?;
    let mut flags = FILEOPENDIALOGOPTIONS(0) | FOS_FILEMUSTEXIST;
    if opts.multiple {
        flags |= FOS_ALLOWMULTISELECT;
    }
    if opts.folders {
        flags |= FOS_PICKFOLDERS;
    }
    unsafe {
        dialog.SetOptions(flags).map_err(err)?;
        if let Some((name, spec)) = opts.filter {
            let (name, spec) = (HSTRING::from(name), HSTRING::from(spec));
            dialog
                .SetFileTypes(&[COMDLG_FILTERSPEC {
                    pszName: PCWSTR(name.as_ptr()),
                    pszSpec: PCWSTR(spec.as_ptr()),
                }])
                .map_err(err)?;
        }
        if let Some(label) = opts.ok_label {
            dialog
                .SetOkButtonLabel(&HSTRING::from(label))
                .map_err(err)?;
        }
        if dialog.Show(jade_owner()).is_err() {
            return Ok(None); // やめた
        }
        let results = dialog.GetResults().map_err(err)?;
        let count = results.GetCount().map_err(err)?;
        let mut paths = Vec::with_capacity(count as usize);
        for i in 0..count {
            paths.push(item_path(&results.GetItemAt(i).map_err(err)?)?);
        }
        Ok((!paths.is_empty()).then_some(paths))
    }
}

/// 保存先を選ぶ窓を開く。`dir` は最初に出すフォルダ、`name` は最初に入れておく名前。やめたら None
pub fn pick_save(dir: &Path, name: Option<&str>) -> Result<Option<PathBuf>, String> {
    if let Some(r) = crate::e2e_outside::pick_save(dir, name) {
        return r;
    }
    use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
    use windows::Win32::UI::Shell::{
        FileSaveDialog, IFileSaveDialog, IShellItem, SHCreateItemFromParsingName,
    };
    use windows::core::{HSTRING, PCWSTR, w};

    let _guard = OpenGuard::new();
    let dialog: IFileSaveDialog = create(&FileSaveDialog)?;
    unsafe {
        // 最初に出すフォルダ（無い・読めないときは OS の既定のまま）
        if let Ok(full) = std::path::absolute(dir)
            && full.is_dir()
            && let Ok(item) = SHCreateItemFromParsingName::<_, _, IShellItem>(
                &HSTRING::from(full.as_os_str()),
                None,
            )
        {
            let _ = dialog.SetFolder(&item);
        }
        if let Some(name) = name {
            let _ = dialog.SetFileName(&HSTRING::from(name));
        }
        let all = HSTRING::from(crate::i18n::tr("すべてのファイル"));
        dialog
            .SetFileTypes(&[COMDLG_FILTERSPEC {
                pszName: PCWSTR(all.as_ptr()),
                pszSpec: w!("*.*"),
            }])
            .map_err(err)?;
        if dialog.Show(jade_owner()).is_err() {
            return Ok(None); // やめた
        }
        Ok(Some(item_path(&dialog.GetResult().map_err(err)?)?))
    }
}

/// COM の窓を作る。GPUI の画面のスレッドは COM を初期化済み（済んでいれば何もしない。失敗しても続ける）
fn create<T: windows::core::Interface>(clsid: &windows::core::GUID) -> Result<T, String> {
    use windows::Win32::System::Com::{
        CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    };
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    unsafe { CoCreateInstance(clsid, None, CLSCTX_ALL) }.map_err(err)
}

/// 選んだものの実際のパス
fn item_path(item: &windows::Win32::UI::Shell::IShellItem) -> Result<PathBuf, String> {
    use windows::Win32::UI::Shell::SIGDN_FILESYSPATH;
    unsafe {
        let p = item.GetDisplayName(SIGDN_FILESYSPATH).map_err(err)?;
        let path = p.to_string().map_err(|e| e.to_string());
        windows::Win32::System::Com::CoTaskMemFree(Some(p.0 as *const _));
        Ok(PathBuf::from(path?))
    }
}

fn err(e: windows::core::Error) -> String {
    e.to_string()
}

#[cfg(test)]
mod tests {
    /// OS のファイルの窓は、ここ（持ち主を Jade のウィンドウにし、出している間は入力を止める）からだけ開く。
    /// GPUI の prompt_for_paths・prompt_for_new_path を使うと、持ち主なしで開くことがあり、窓を出している間に本体へ字が 2 回ずつ入る
    #[test]
    fn os_file_dialogs_open_only_here() {
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut found = Vec::new();
        let mut stack = vec![src];
        while let Some(dir) = stack.pop() {
            for e in std::fs::read_dir(&dir).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    stack.push(p);
                } else if p.extension().is_some_and(|x| x == "rs")
                    && p.file_name().is_some_and(|n| n != "file_pick.rs")
                {
                    let text = std::fs::read_to_string(&p).unwrap();
                    for (i, line) in text.lines().enumerate() {
                        let code = line.split("//").next().unwrap_or("");
                        if code.contains(".prompt_for_paths(")
                            || code.contains(".prompt_for_new_path(")
                        {
                            found.push(format!("{}:{}", p.display(), i + 1));
                        }
                    }
                }
            }
        }
        assert!(
            found.is_empty(),
            "file_pick::pick_open・pick_save を使う: {found:?}"
        );
    }
}
