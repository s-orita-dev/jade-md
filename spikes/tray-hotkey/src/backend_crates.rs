//! 案 A: tray-icon（トレイとメニュー）と global-hotkey（ホットキー）を使う。
//!
//! どちらも、作ったスレッド（ここでは GPUI のメインスレッド）に隠しウィンドウを作り、
//! そこに届くメッセージで知らせを出す。GPUI の GetMessageW / DispatchMessageW のループが
//! そのウィンドウへのメッセージも配るので、別のスレッドもループも要らない。

use global_hotkey::{
    GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState,
    hotkey::{Code, HotKey, Modifiers},
};
use tray_icon::{
    Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
    menu::{Menu, MenuEvent, MenuItem},
};

use crate::{Cmd, Tx, log};

/// 落とすとトレイのアイコンとホットキーが消えるので、アプリが動く間は持ち続ける
pub struct Guard {
    pub tray: TrayIcon,
    _hotkeys: GlobalHotKeyManager,
}

pub fn start(tx: Tx) -> Guard {
    let open = MenuItem::new("開く", true, None);
    let quit = MenuItem::new("終了", true, None);
    let menu = Menu::new();
    menu.append_items(&[&open, &quit])
        .expect("メニューを作れません");
    let (open_id, quit_id) = (open.id().clone(), quit.id().clone());

    let tray = TrayIconBuilder::new()
        .with_tooltip("tray-hotkey（案 A: クレート）")
        .with_icon(icon())
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false)
        .build()
        .expect("トレイのアイコンを作れません");

    let t = tx.clone();
    MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |e: MenuEvent| {
        let cmd = if e.id == open_id {
            Cmd::Open
        } else if e.id == quit_id {
            Cmd::Quit
        } else {
            return;
        };
        log(&format!("crates: メニュー {cmd:?}"));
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
            log("crates: アイコンを左クリック");
            let _ = t.unbounded_send(Cmd::Toggle);
        }
    }));

    let hotkeys = GlobalHotKeyManager::new().expect("ホットキーの管理を作れません");
    // 先に Ctrl+Shift+Space を試し、ほかのアプリ（Electron 版 Jade など）が使っていれば Ctrl+Alt+Space に替える
    let candidates = [
        (
            "Ctrl+Shift+Space",
            HotKey::new(Some(Modifiers::CONTROL | Modifiers::SHIFT), Code::Space),
        ),
        (
            "Ctrl+Alt+Space",
            HotKey::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::Space),
        ),
    ];
    for (label, key) in candidates {
        match hotkeys.register(key) {
            Ok(()) => {
                log(&format!("crates: ホットキー {label} を登録しました"));
                break;
            }
            Err(e) => log(&format!("crates: ホットキー {label} を登録できません: {e}")),
        }
    }
    GlobalHotKeyEvent::set_event_handler(Some(move |e: GlobalHotKeyEvent| {
        if e.state == HotKeyState::Pressed {
            log("crates: ホットキー");
            let _ = tx.unbounded_send(Cmd::Toggle);
        }
    }));

    if let Some(r) = tray.rect() {
        log(&format!(
            "crates: アイコンの位置 {},{} 大きさ {}x{}",
            r.position.x, r.position.y, r.size.width, r.size.height
        ));
    }
    Guard {
        tray,
        _hotkeys: hotkeys,
    }
}

/// 16x16 の緑の四角（検証用。本体ではアプリのアイコンを使う）
fn icon() -> Icon {
    let rgba = [0x2e, 0x9e, 0x6b, 0xff].repeat(16 * 16);
    Icon::from_rgba(rgba, 16, 16).expect("アイコンを作れません")
}
