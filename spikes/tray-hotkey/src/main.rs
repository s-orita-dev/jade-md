//! GPUI 0.2.2 の窓と、トレイ・どのアプリの上でも効くホットキーが一緒に動くかを確かめる使い捨ての検証アプリ。
//!
//! 使い方: `tray-hotkey crates`（案 A: tray-icon と global-hotkey）か `tray-hotkey win32`（案 B: Win32 API を直接）。
//! 起きたことは `%TEMP%\tray-hotkey-spike.log` に 1 行ずつ書く（画面の確認と突き合わせるため）。
//!
//! 2 つの案は、トレイ・ホットキーの知らせを `Cmd` にしてチャネルへ送るところまでが違い、
//! GPUI 側（窓を隠す・出す・終わる）は同じコードを通る。

// コンソールの窓を出さない（本体と同じ）。記録は %TEMP% の tray-hotkey-spike.log に書く
#![windows_subsystem = "windows"]

mod backend_crates;
mod backend_win32;
mod input;
mod text_offset;

use std::io::Write as _;

use futures::StreamExt as _;
use gpui::{
    App, Application, Bounds, Focusable, KeyBinding, Window, WindowBounds, WindowOptions,
    prelude::*, px, size,
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::Win32::{
    Foundation::HWND,
    UI::WindowsAndMessaging::{GetForegroundWindow, IsWindowVisible, SW_HIDE, SW_SHOW, ShowWindow},
};

use input::*;

#[derive(Debug, Clone, Copy)]
pub enum Cmd {
    /// トレイのメニューの「開く」
    Open,
    /// ホットキー・アイコンの左クリック: 前面に出ていれば隠し、そうでなければ前に出す（Electron 版の toggleWindow と同じ）
    Toggle,
    /// トレイのメニューの「終了」
    Quit,
}

pub type Tx = futures::channel::mpsc::UnboundedSender<Cmd>;

pub fn log(line: &str) {
    let t = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    let line = format!("{}.{:03} {line}", t.as_secs(), t.subsec_millis());
    eprintln!("{line}");
    let path = std::env::temp_dir().join("tray-hotkey-spike.log");
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(f, "{line}");
    }
}

fn hwnd_of(window: &Window) -> HWND {
    match HasWindowHandle::window_handle(window)
        .expect("窓のハンドルが取れません")
        .as_raw()
    {
        RawWindowHandle::Win32(h) => HWND(h.hwnd.get() as *mut _),
        other => panic!("Windows の窓ではありません: {other:?}"),
    }
}

fn hide(hwnd: HWND) {
    unsafe {
        let _ = ShowWindow(hwnd, SW_HIDE);
    }
}

/// 隠した窓を出して前面に出す。前面に出すのは GPUI の activate_window に任せる
/// （別のアプリが前にあると SetForegroundWindow が拒まれるのを、GPUI が入力の真似で回避している）
fn show(hwnd: HWND, window: &mut Window) {
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
    }
    window.activate_window();
}

fn main() {
    let mode = std::env::args().nth(1).unwrap_or_else(|| "crates".into());
    log(&format!("起動: 案 {mode}"));
    Application::new().run(move |cx: &mut App| {
        cx.bind_keys([
            KeyBinding::new("backspace", Backspace, None),
            KeyBinding::new("delete", Delete, None),
            KeyBinding::new("left", Left, None),
            KeyBinding::new("right", Right, None),
            KeyBinding::new("shift-left", SelectLeft, None),
            KeyBinding::new("shift-right", SelectRight, None),
            KeyBinding::new("ctrl-a", SelectAll, None),
            KeyBinding::new("ctrl-v", Paste, None),
            KeyBinding::new("ctrl-c", Copy, None),
            KeyBinding::new("ctrl-x", Cut, None),
            KeyBinding::new("ctrl-l", ClearLog, None),
            KeyBinding::new("home", Home, None),
            KeyBinding::new("end", End, None),
            KeyBinding::new("ctrl-q", Quit, None),
        ]);
        cx.on_action(|_: &Quit, cx| cx.quit());

        let (tx, mut rx) = futures::channel::mpsc::unbounded();
        // トレイとホットキーは、GPUI のメインスレッド（このコールバックの中）で作る。
        // どちらの案も、このスレッドの隠しウィンドウにメッセージが届き、GPUI のループがそれを配る
        let mut guard: Option<Box<dyn std::any::Any>> = Some(match mode.as_str() {
            "win32" => Box::new(backend_win32::start(tx)),
            _ => Box::new(backend_crates::start(tx)),
        });

        let bounds = Bounds::centered(None, size(px(720.0), px(520.0)), cx);
        let window = cx
            .open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    ..Default::default()
                },
                |_, cx| cx.new(TextInput::new),
            )
            .expect("ウィンドウを開けませんでした");

        let hwnd = window
            .update(cx, |view, window, cx| {
                window.focus(&view.focus_handle(cx));
                cx.activate(true);
                let hwnd = hwnd_of(window);
                // × では閉じずに隠す（Electron 版の closeToTray と同じ）
                window.on_window_should_close(cx, move |_, _| {
                    log("× を押した: 窓を隠す");
                    hide(hwnd);
                    false
                });
                hwnd
            })
            .expect("窓の用意に失敗しました");
        log(&format!("窓: {:?}", hwnd.0));

        cx.spawn(async move |cx| {
            while let Some(cmd) = rx.next().await {
                let visible = unsafe { IsWindowVisible(hwnd).as_bool() };
                let front = unsafe { GetForegroundWindow() } == hwnd;
                log(&format!(
                    "命令 {cmd:?}（見えている {visible}・前面 {front}）"
                ));
                let quit = matches!(cmd, Cmd::Quit);
                let _ = window.update(cx, |view, window, cx| match cmd {
                    Cmd::Toggle if visible && front => hide(hwnd),
                    Cmd::Open | Cmd::Toggle => {
                        show(hwnd, window);
                        // 出し直したあとも入力欄にフォーカスを戻す（IME の入力先になるように）
                        window.focus(&view.focus_handle(cx));
                    }
                    Cmd::Quit => {}
                });
                if quit {
                    // 先にトレイのアイコンとホットキーを片付けてから終わる
                    guard.take();
                    log("終了");
                    let _ = cx.update(|cx| cx.quit());
                    break;
                }
            }
        })
        .detach();
    });
}
