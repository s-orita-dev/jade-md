//! 案 B: Win32 API を直接使う（windows クレート 0.61。GPUI 0.2.2 と同じ版なので、新たに build するものは無い）。
//!
//! GPUI のループは GetMessageW(None) / DispatchMessageW で、スレッド宛て（hwnd が NULL）のメッセージは
//! 誰にも配られない。そのため RegisterHotKey も Shell_NotifyIconW も、自分の隠しウィンドウに届くようにする。
//! メッセージ専用ウィンドウ（HWND_MESSAGE）にすると、エクスプローラーが作り直されたときの
//! "TaskbarCreated" の一斉通知が届かず、アイコンが消えたままになるので、ふつうの見えないウィンドウにする。

use std::cell::{Cell, RefCell};

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM},
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Input::KeyboardAndMouse::{
                MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, RegisterHotKey, UnregisterHotKey,
                VK_SPACE,
            },
            Shell::{
                NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
                NOTIFYICONIDENTIFIER, Shell_NotifyIconGetRect, Shell_NotifyIconW,
            },
            WindowsAndMessaging::{
                AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu,
                DestroyWindow, GetCursorPos, IDI_APPLICATION, LoadIconW, MF_STRING, PostMessageW,
                RegisterClassW, RegisterWindowMessageW, SetForegroundWindow, TPM_RETURNCMD,
                TPM_RIGHTBUTTON, TrackPopupMenu, WINDOW_EX_STYLE, WM_APP, WM_HOTKEY, WM_LBUTTONUP,
                WM_NULL, WM_RBUTTONUP, WNDCLASSW, WS_OVERLAPPED,
            },
        },
    },
    core::w,
};

use crate::{Cmd, Tx, log};

const WM_TRAY: u32 = WM_APP + 1;
const TRAY_ID: u32 = 1;
const HOTKEY_ID: i32 = 1;
const MENU_OPEN: usize = 1;
const MENU_QUIT: usize = 2;

thread_local! {
    // ウィンドウプロシージャは引数で状態を受け取れないので、作ったスレッド（GPUI のメインスレッド）に置く
    static TX: RefCell<Option<Tx>> = const { RefCell::new(None) };
    static TASKBAR_CREATED: Cell<u32> = const { Cell::new(0) };
}

pub struct Guard {
    pub hwnd: HWND,
}

// 終わるときにアイコンを消す。消さないと、マウスを乗せるまで幽霊のアイコンが残る
impl Drop for Guard {
    fn drop(&mut self) {
        unsafe {
            let nid = NOTIFYICONDATAW {
                cbSize: size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: self.hwnd,
                uID: TRAY_ID,
                ..Default::default()
            };
            let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
            let _ = UnregisterHotKey(Some(self.hwnd), HOTKEY_ID);
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

pub fn start(tx: Tx) -> Guard {
    TX.with(|t| *t.borrow_mut() = Some(tx));
    unsafe {
        TASKBAR_CREATED.set(RegisterWindowMessageW(w!("TaskbarCreated")));
        let hinst = GetModuleHandleW(None).expect("モジュールのハンドルが取れません");
        let class = w!("JadeTrayHotkeySpike");
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: hinst.into(),
            lpszClassName: class,
            ..Default::default()
        });
        // WS_VISIBLE を付けないので画面には出ない
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class,
            w!(""),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(hinst.into()),
            None,
        )
        .expect("隠しウィンドウを作れません");

        add_icon(hwnd);

        let candidates = [
            ("Ctrl+Shift+Space", MOD_CONTROL | MOD_SHIFT),
            ("Ctrl+Alt+Space", MOD_CONTROL | MOD_ALT),
        ];
        for (label, mods) in candidates {
            match RegisterHotKey(
                Some(hwnd),
                HOTKEY_ID,
                mods | MOD_NOREPEAT,
                VK_SPACE.0 as u32,
            ) {
                Ok(()) => {
                    log(&format!("win32: ホットキー {label} を登録しました"));
                    break;
                }
                Err(e) => log(&format!("win32: ホットキー {label} を登録できません: {e}")),
            }
        }

        let id = NOTIFYICONIDENTIFIER {
            cbSize: size_of::<NOTIFYICONIDENTIFIER>() as u32,
            hWnd: hwnd,
            uID: TRAY_ID,
            ..Default::default()
        };
        if let Ok(r) = Shell_NotifyIconGetRect(&id) {
            log(&format!(
                "win32: アイコンの位置 {},{} 大きさ {}x{}",
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top
            ));
        }
        Guard { hwnd }
    }
}

unsafe fn add_icon(hwnd: HWND) {
    let mut nid = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: TRAY_ID,
        uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
        uCallbackMessage: WM_TRAY,
        hIcon: unsafe { LoadIconW(None, IDI_APPLICATION) }.unwrap_or_default(),
        ..Default::default()
    };
    let tip: Vec<u16> = "tray-hotkey（案 B: Win32）".encode_utf16().collect();
    nid.szTip[..tip.len()].copy_from_slice(&tip);
    let ok = unsafe { Shell_NotifyIconW(NIM_ADD, &nid) }.as_bool();
    log(&format!("win32: トレイにアイコンを足す: {ok}"));
}

fn send(cmd: Cmd) {
    TX.with(|t| {
        if let Some(t) = t.borrow().as_ref() {
            let _ = t.unbounded_send(cmd);
        }
    });
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_HOTKEY if wparam.0 == HOTKEY_ID as usize => {
            log("win32: ホットキー");
            send(Cmd::Toggle);
            LRESULT(0)
        }
        WM_TRAY => {
            match lparam.0 as u32 {
                WM_LBUTTONUP => {
                    log("win32: アイコンを左クリック");
                    send(Cmd::Toggle);
                }
                WM_RBUTTONUP => unsafe { show_menu(hwnd) },
                _ => {}
            }
            LRESULT(0)
        }
        m if m == TASKBAR_CREATED.get() => {
            // エクスプローラーが作り直されたら、アイコンを足し直す
            unsafe { add_icon(hwnd) };
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

unsafe fn show_menu(hwnd: HWND) {
    unsafe {
        let Ok(menu) = CreatePopupMenu() else { return };
        let _ = AppendMenuW(menu, MF_STRING, MENU_OPEN, w!("開く"));
        let _ = AppendMenuW(menu, MF_STRING, MENU_QUIT, w!("終了"));
        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        // 前に出しておかないと、メニューの外をクリックしてもメニューが閉じない（Win32 の決まった手順）
        let _ = SetForegroundWindow(hwnd);
        let picked = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            pt.x,
            pt.y,
            Some(0),
            hwnd,
            None,
        );
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
        let cmd = match picked.0 as usize {
            MENU_OPEN => Cmd::Open,
            MENU_QUIT => Cmd::Quit,
            _ => return,
        };
        log(&format!("win32: メニュー {cmd:?}"));
        send(cmd);
    }
}
