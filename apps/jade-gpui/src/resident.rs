//! 常駐（S7）: トレイのアイコン・メニューと、どのアプリの上でも効く呼び出しのキー。
//! 出典は Electron 版の main/window.js（closeToTray・toggleWindow・applyHotkey・createTray）。
//! 作りの根拠と確かめた結果は spikes/tray-hotkey/README.md にある。
//!
//! - トレイとホットキーは、GPUI のメインスレッドで作る。どちらもそのスレッドの隠しウィンドウにメッセージを受け、
//!   GPUI のループ（GetMessageW / DispatchMessageW）がそこへ配るので、別のスレッドもループも要らない
//! - 知らせは `Cmd` にしてチャネルへ送る。窓を隠す・出す・終わる処理は、受け取る側（main.rs）が行う
//! - サインアウト・シャットダウンでは WM_CLOSE が窓に来ないので、隠さずに終わる（Electron 版の query-session-end の手当ては要らない）

use crate::i18n::{tf, tr};
use futures::channel::mpsc::UnboundedSender;

/// トレイ・ホットキーからの知らせ
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cmd {
    /// トレイのメニューの「開く」
    Open,
    /// ホットキー・アイコンの左クリック: 前面に出ていれば隠し、そうでなければ前に出す（Electron 版の toggleWindow と同じ）
    Toggle,
    /// トレイのメニューの「書き留める」・書き留め窓のキー: 書き留め窓（capture.rs）を出す・隠す
    Capture,
    /// トレイのメニューの「終了」
    Quit,
}

pub type Tx = UnboundedSender<Cmd>;

/// どのアプリの上でも効くキーの枠
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hotkey {
    /// 本体を出す・隠す（S7 の呼び出しのキー）
    Main,
    /// 書き留め窓を出す・隠す（X1）
    Capture,
}

impl Hotkey {
    #[cfg_attr(not(windows), allow(dead_code))]
    const ALL: [Hotkey; 2] = [Hotkey::Main, Hotkey::Capture];

    /// 押されたときに送る知らせ
    #[cfg_attr(not(windows), allow(dead_code))]
    fn cmd(self) -> Cmd {
        match self {
            Hotkey::Main => Cmd::Toggle,
            Hotkey::Capture => Cmd::Capture,
        }
    }
}

/// 呼び出しのキーの表示（Electron 版の hotkeyLabel。CommandOrControl は Windows では Ctrl）
pub fn hotkey_label(key: &str) -> String {
    key.replace("CommandOrControl", "Ctrl")
}

/// 呼び出しのキーを登録できなかったときの知らせ（Electron 版の文と同じ）
#[cfg_attr(not(windows), allow(dead_code))]
fn conflict_message(key: &str) -> String {
    tf!(
        "「{key}」は、他のアプリが使っているため登録できませんでした。\n別のキーを選んでください。",
        key = hotkey_label(key)
    )
}

/// 呼び出しのキーとして読めなかったときの知らせ
#[cfg_attr(not(windows), allow(dead_code))]
fn unusable_message(key: &str) -> String {
    tf!(
        "「{key}」は、呼び出しのキーに使えません。別のキーを選んでください。",
        key = hotkey_label(key)
    )
}

/// 初めてトレイに隠したときの知らせ（題, 本文）。Electron 版 main/window.js の hintTray と同じ文
fn tray_hint_text(hotkey: Option<&str>) -> (&'static str, String) {
    let call = match hotkey {
        Some(k) => tf!(
            "{key} かトレイのアイコンで呼び出せます。",
            key = hotkey_label(k)
        ),
        None => tr("トレイのアイコンから開けます。").to_owned(),
    };
    (
        tr("Jade はトレイに残っています"),
        tf!(
            "{call}\n× で終了するように、設定 → ウィンドウ → 常駐 で変えられます",
            call = call
        ),
    )
}

/// トレイの知らせを出したことの印（Electron 版は窓の状態の trayHintShown。jade-gpui は印のファイルで覚える）
#[cfg_attr(not(windows), allow(dead_code))]
fn tray_hint_marker() -> Option<std::path::PathBuf> {
    std::env::var_os("APPDATA").map(|d| {
        std::path::Path::new(&d)
            .join("jade-gpui")
            .join("tray-hint-shown")
    })
}

#[cfg(windows)]
pub use imp::{Resident, hide_window, is_foreground, is_minimized, pin_on_top, show_window};
#[cfg(not(windows))]
pub use stub::{Resident, hide_window, is_foreground, is_minimized, pin_on_top, show_window};

#[cfg(windows)]
mod imp {
    use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState, hotkey::HotKey};
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use tray_icon::{
        Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
        menu::{Menu, MenuEvent, MenuItem},
    };
    use windows::Win32::{
        Foundation::HWND,
        UI::WindowsAndMessaging::{
            GWL_EXSTYLE, GetForegroundWindow, GetWindowLongPtrW, HWND_TOPMOST, IsIconic,
            IsWindowVisible, SW_HIDE, SW_RESTORE, SW_SHOW, SWP_FRAMECHANGED, SWP_NOACTIVATE,
            SWP_NOMOVE, SWP_NOSIZE, SetWindowLongPtrW, SetWindowPos, ShowWindow, WS_EX_APPWINDOW,
            WS_EX_TOOLWINDOW,
        },
    };

    use std::sync::{Arc, Mutex};

    use super::{Cmd, Hotkey, Tx, conflict_message, unusable_message};
    use crate::i18n::{tf, tr};

    /// トレイのアイコン（Electron 版の build/icon.png を 32x32 に縮めたもの）
    const ICON_PNG: &[u8] = include_bytes!("../assets/tray-icon.png");

    /// 1 つのキーの枠の登録の状態
    #[derive(Default)]
    struct Registration {
        /// 登録しているキー（設定の書き方のまま）
        registered: Option<(String, HotKey)>,
        /// 登録できなかったキー。設定を変えるたびに同じお知らせを出し直さないために覚える
        failed: Option<String>,
    }

    /// 落とすとトレイのアイコンとホットキーが消えるので、アプリが動く間は持ち続ける
    pub struct Resident {
        _tray: TrayIcon,
        hotkeys: GlobalHotKeyManager,
        /// 枠ごとの登録（`Hotkey` の順）
        slots: [Registration; 2],
        /// 枠ごとの登録しているキーの id。押されたキーの知らせ（別のハンドラー）がどの枠かを決めるのに使う
        ids: Arc<Mutex<[Option<u32>; 2]>>,
    }

    impl Resident {
        /// トレイのアイコンとメニューを作り、知らせを `tx` へ送るようにする。呼び出しのキーは `apply_hotkey` で入れる
        pub fn start(tx: Tx) -> Result<Resident, String> {
            let open = MenuItem::new(tr("開く"), true, None);
            let capture = MenuItem::new(tr("書き留める"), true, None);
            let quit = MenuItem::new(tr("終了"), true, None);
            let menu = Menu::new();
            menu.append_items(&[&open, &capture, &quit])
                .map_err(|e| tf!("トレイのメニューを作れません: {e}", e = e))?;
            let (open_id, capture_id, quit_id) =
                (open.id().clone(), capture.id().clone(), quit.id().clone());

            let tray = TrayIconBuilder::new()
                .with_tooltip("Jade")
                .with_icon(icon()?)
                .with_menu(Box::new(menu))
                .with_menu_on_left_click(false)
                .build()
                .map_err(|e| tf!("トレイのアイコンを作れません: {e}", e = e))?;
            let hotkeys = GlobalHotKeyManager::new()
                .map_err(|e| tf!("呼び出しのキーの管理を作れません: {e}", e = e))?;

            // 送り先が無くなった後（終わる途中）に届いた知らせは捨てる
            let t = tx.clone();
            MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |e: MenuEvent| {
                let cmd = if e.id == open_id {
                    Cmd::Open
                } else if e.id == capture_id {
                    Cmd::Capture
                } else if e.id == quit_id {
                    Cmd::Quit
                } else {
                    return;
                };
                let _ = t.unbounded_send(cmd);
            })));
            let t = tx.clone();
            TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| {
                if let TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } = e
                {
                    let _ = t.unbounded_send(Cmd::Toggle);
                }
            }));
            let ids: Arc<Mutex<[Option<u32>; 2]>> = Arc::default();
            let pressed = ids.clone();
            GlobalHotKeyEvent::set_event_handler(Some(move |e: GlobalHotKeyEvent| {
                if e.state != HotKeyState::Pressed {
                    return;
                }
                let ids = *pressed.lock().unwrap_or_else(|p| p.into_inner());
                if let Some(i) = ids.iter().position(|id| *id == Some(e.id)) {
                    let _ = tx.unbounded_send(Hotkey::ALL[i].cmd());
                }
            }));

            Ok(Resident {
                _tray: tray,
                hotkeys,
                slots: Default::default(),
                ids,
            })
        }

        /// 初めて × でトレイに隠したときだけ、常駐していることを知らせる（Electron 版の hintTray。窓が消えて戸惑わないように）。
        /// 知らせられなくても常駐には影響しないので、記録だけ残す
        pub fn hint_tray_once(&self) {
            let Some(marker) = super::tray_hint_marker() else {
                return;
            };
            if marker.exists() {
                return;
            }
            let wrote = marker
                .parent()
                .map_or(Ok(()), std::fs::create_dir_all)
                .and_then(|()| std::fs::write(&marker, b""));
            if let Err(e) = wrote {
                crate::errlog::record("error", &format!("トレイの知らせの印を書けません: {e}"));
            }
            let (title, body) = super::tray_hint_text(crate::prefs::hotkey().as_deref());
            if let Err(e) = self.balloon(title, &body) {
                crate::errlog::record("error", &format!("トレイの知らせを出せません: {e}"));
            }
        }

        /// トレイのアイコンから吹き出し（Windows 11 では通知）を出す。tray-icon には吹き出しが無いので、
        /// tray-icon のアイコンの窓に向けて Shell_NotifyIconW（NIF_INFO）を呼ぶ。アイコンの番号は tray-icon の中の
        /// 番号札（ID を作るときにも進む）で決まり外から読めないので、小さい番号から試す。その窓にあるのは
        /// このアプリのアイコン 1 つだけなので、合うのは 1 つ
        fn balloon(&self, title: &str, body: &str) -> Result<(), String> {
            use windows::Win32::UI::Shell::{
                NIF_INFO, NIIF_LARGE_ICON, NIIF_USER, NIM_MODIFY, NOTIFYICONDATAW,
                Shell_NotifyIconW,
            };
            fn fill<const N: usize>(dst: &mut [u16; N], s: &str) {
                for (d, c) in dst.iter_mut().zip(s.encode_utf16().take(N - 1)) {
                    *d = c;
                }
            }
            let mut data = NOTIFYICONDATAW {
                cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: HWND(self._tray.window_handle() as *mut _),
                uFlags: NIF_INFO,
                // アイコンは、トレイのアイコンと同じもの（Electron 版もアプリのアイコンを出す）
                dwInfoFlags: NIIF_USER | NIIF_LARGE_ICON,
                ..Default::default()
            };
            fill(&mut data.szInfoTitle, title);
            fill(&mut data.szInfo, body);
            for id in 1..=16 {
                data.uID = id;
                // SAFETY: data は呼び出しの間だけ使われる、初期化した構造体
                if unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) }.as_bool() {
                    return Ok(());
                }
            }
            Err(tr("トレイのアイコンが見つかりません（Shell_NotifyIconW が失敗しました）").into())
        }

        /// `which` の枠のキーを登録し直す（`None` は使わない）。同じキーを続けて渡しても何も起きない。
        /// 他のアプリが使っているキーは登録できないので、そのときは Err で知らせる（Electron 版の applyHotkey が false を返すのと同じ）
        pub fn apply_hotkey(&mut self, which: Hotkey, key: Option<&str>) -> Result<(), String> {
            let i = which as usize;
            let slot = &mut self.slots[i];
            let current = slot.registered.as_ref().map(|(k, _)| k.as_str());
            if current == key || (current.is_none() && key == slot.failed.as_deref()) {
                return Ok(());
            }
            if let Some((_, old)) = slot.registered.take() {
                // 外せなくても、新しいキーの登録は続ける
                let _ = self.hotkeys.unregister(old);
            }
            slot.failed = None;
            self.ids.lock().unwrap_or_else(|p| p.into_inner())[i] = None;
            let Some(key) = key else {
                return Ok(());
            };
            let hotkey = key.parse::<HotKey>().map_err(|_| {
                slot.failed = Some(key.to_owned());
                unusable_message(key)
            })?;
            self.hotkeys.register(hotkey).map_err(|_| {
                slot.failed = Some(key.to_owned());
                conflict_message(key)
            })?;
            slot.registered = Some((key.to_owned(), hotkey));
            self.ids.lock().unwrap_or_else(|p| p.into_inner())[i] = Some(hotkey.id());
            Ok(())
        }
    }

    fn icon() -> Result<Icon, String> {
        let img = image::load_from_memory_with_format(ICON_PNG, image::ImageFormat::Png)
            .map_err(|e| tf!("トレイのアイコンを読めません: {e}", e = e))?
            .into_rgba8();
        let (w, h) = img.dimensions();
        Icon::from_rgba(img.into_raw(), w, h)
            .map_err(|e| tf!("トレイのアイコンを作れません: {e}", e = e))
    }

    /// GPUI の窓の HWND（GPUI 0.2.2 には窓を隠す・出す API が無いので、Win32 を直接呼ぶ）
    fn hwnd_of(window: &gpui::Window) -> Option<HWND> {
        match HasWindowHandle::window_handle(window).ok()?.as_raw() {
            RawWindowHandle::Win32(h) => Some(HWND(h.hwnd.get() as *mut _)),
            _ => None,
        }
    }

    /// 窓を隠す。HWND が取れなければ false（呼び出し側は隠さずに閉じる）
    pub fn hide_window(window: &gpui::Window) -> bool {
        let Some(hwnd) = hwnd_of(window) else {
            return false;
        };
        // SAFETY: 自分の窓の HWND を、窓を持つスレッド（GPUI のメインスレッド）から使う
        unsafe {
            let _ = ShowWindow(hwnd, SW_HIDE);
        }
        true
    }

    /// 窓が最小化されているか（GPUI の window_bounds は、最小化中は Windowed を返すので見分けられない）
    pub fn is_minimized(window: &gpui::Window) -> bool {
        // SAFETY: 読み取りだけの呼び出し
        hwnd_of(window).is_some_and(|hwnd| unsafe { IsIconic(hwnd).as_bool() })
    }

    /// 窓が見えていて、かつ前面にあるか（Electron 版の `isVisible() && isFocused()`）
    pub fn is_foreground(window: &gpui::Window) -> bool {
        let Some(hwnd) = hwnd_of(window) else {
            return false;
        };
        // SAFETY: 読み取りだけの呼び出し
        unsafe { IsWindowVisible(hwnd).as_bool() && GetForegroundWindow() == hwnd }
    }

    /// 隠した窓（最小化した窓も）を出して前に出す。前面にするのは GPUI の activate_window に任せる
    /// （別のアプリが前にあると SetForegroundWindow が拒まれるのを、GPUI が入力の真似で回避している）
    pub fn show_window(window: &mut gpui::Window) {
        // E2E のときは、隠した窓をユーザーの画面に出さず、出したことだけを記録する（2 つ目の起動の合図・書き留め窓。e2e_outside.rs）
        if crate::e2e_outside::opened("show", "window") {
            return;
        }
        if let Some(hwnd) = hwnd_of(window) {
            // SAFETY: 自分の窓の HWND を、窓を持つスレッドから使う
            unsafe {
                let cmd = if IsIconic(hwnd).as_bool() {
                    SW_RESTORE
                } else {
                    SW_SHOW
                };
                let _ = ShowWindow(hwnd, cmd);
            }
        }
        window.activate_window();
    }

    /// 窓をほかのアプリの窓より上に置いたままにし、タスクバーに出さない（書き留め窓）。
    /// GPUI 0.2.2 の WindowKind::PopUp は WS_EX_TOOLWINDOW を付けるだけで最前面にならず、
    /// 枠が無く大きさも変えられないので、Normal の窓に Win32 で付ける。タスクバーに出さないため、最初は出す前に呼ぶ
    pub fn pin_on_top(window: &gpui::Window) {
        let Some(hwnd) = hwnd_of(window) else {
            return;
        };
        // SAFETY: 自分の窓の HWND を、窓を持つスレッドから使う
        unsafe {
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            let ex = (ex & !(WS_EX_APPWINDOW.0 as isize)) | WS_EX_TOOLWINDOW.0 as isize;
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex);
            // 最前面にできなくても、窓はふつうに使える
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::prefs::{CAPTURE_HOTKEYS, HOTKEYS};

        #[test]
        fn every_candidate_parses_as_hotkey() {
            for key in HOTKEYS.iter().chain(&CAPTURE_HOTKEYS) {
                assert!(key.parse::<HotKey>().is_ok(), "{key} を読めない");
            }
        }

        #[test]
        fn tray_icon_decodes() {
            assert!(icon().is_ok());
        }
    }
}

/// Windows 以外では常駐しない（トレイは作れず、× で終わる）
#[cfg(not(windows))]
mod stub {
    use super::Tx;
    use crate::i18n::tr;

    pub struct Resident;

    impl Resident {
        pub fn start(_tx: Tx) -> Result<Resident, String> {
            Err(tr("トレイへの常駐は Windows でのみ使えます").into())
        }

        pub fn apply_hotkey(
            &mut self,
            _which: super::Hotkey,
            _key: Option<&str>,
        ) -> Result<(), String> {
            Ok(())
        }

        pub fn hint_tray_once(&self) {}
    }

    pub fn hide_window(_window: &gpui::Window) -> bool {
        false
    }

    pub fn is_foreground(_window: &gpui::Window) -> bool {
        false
    }

    pub fn is_minimized(_window: &gpui::Window) -> bool {
        false
    }

    pub fn show_window(window: &mut gpui::Window) {
        // E2E のときは、隠した窓をユーザーの画面に出さず、出したことだけを記録する（2 つ目の起動の合図・書き留め窓。e2e_outside.rs）
        if crate::e2e_outside::opened("show", "window") {
            return;
        }
        window.activate_window();
    }

    pub fn pin_on_top(_window: &gpui::Window) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_slot_sends_its_command() {
        for (i, h) in Hotkey::ALL.iter().enumerate() {
            assert_eq!(*h as usize, i, "ALL の順が枠の番号と合わない");
        }
        assert_eq!(Hotkey::Main.cmd(), Cmd::Toggle);
        assert_eq!(Hotkey::Capture.cmd(), Cmd::Capture);
    }

    #[test]
    fn label_replaces_command_or_control() {
        assert_eq!(
            hotkey_label("CommandOrControl+Shift+Space"),
            "Ctrl+Shift+Space"
        );
        assert_eq!(hotkey_label("Ctrl+Alt+J"), "Ctrl+Alt+J");
    }

    #[test]
    fn tray_hint_matches_electron() {
        let (title, body) = tray_hint_text(Some("CommandOrControl+Shift+Space"));
        assert_eq!(title, "Jade はトレイに残っています");
        assert_eq!(
            body,
            "Ctrl+Shift+Space かトレイのアイコンで呼び出せます。\n× で終了するように、設定 → ウィンドウ → 常駐 で変えられます"
        );
        // 呼び出しのキーを使わない設定
        let (_, body) = tray_hint_text(None);
        assert!(body.starts_with("トレイのアイコンから開けます。\n"));
    }

    #[test]
    fn messages_match_electron() {
        assert_eq!(
            conflict_message("CommandOrControl+Alt+J"),
            // prefs.js 134 行と同じく、改行して「別のキーを選んでください。」
            "「Ctrl+Alt+J」は、他のアプリが使っているため登録できませんでした。\n別のキーを選んでください。"
        );
        assert_eq!(
            unusable_message("Ctrl+"),
            "「Ctrl+」は、呼び出しのキーに使えません。別のキーを選んでください。"
        );
    }
}
