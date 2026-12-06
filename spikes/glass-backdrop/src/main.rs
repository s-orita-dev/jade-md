//! T3 の検証: GPUI 0.2.2 の窓で、Windows の背景の効果（すりガラス）が使えるか。
//! 使い方: `glass-backdrop <mode> [light]`
//!   none … 不透明（比べる基準）
//!   gpui … GPUI の WindowBackgroundAppearance::Blurred（SetWindowCompositionAttribute の Acrylic）
//!   dwm  … 窓は Transparent にし、DwmSetWindowAttribute(DWMWA_SYSTEMBACKDROP_TYPE = 3 Acrylic)。Electron の backgroundMaterial: 'acrylic' と同じ
//!   mica … dwm と同じで、値を 2（Mica）にする
use gpui::{
    App, Application, Bounds, Context, Window, WindowBackgroundAppearance, WindowBounds,
    WindowOptions, div, prelude::*, px, rgba, size,
};

struct Glass {
    mode: String,
    light: bool,
}

impl Render for Glass {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        // Electron 版の themes.css の dark / light の data-glass の地色
        let (bg, side, text) = if self.light {
            (rgba(0xffffffd1), rgba(0xf3f4f6d1), rgba(0x1f2328ff))
        } else {
            (rgba(0x1f2023db), rgba(0x18191cdb), rgba(0xd7d9deff))
        };
        div()
            .size_full()
            .flex()
            .text_color(text)
            .child(
                div()
                    .w(px(240.))
                    .h_full()
                    .bg(side)
                    .p_4()
                    .child("サイドバー（.86）"),
            )
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .bg(bg)
                    .p_4()
                    .child(format!("mode = {}  light = {}", self.mode, self.light)),
            )
    }
}

#[cfg(windows)]
fn apply_dwm(window: &Window, backdrop: i32, light: bool) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows::Win32::{
        Foundation::HWND,
        Graphics::Dwm::{
            DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_USE_IMMERSIVE_DARK_MODE, DwmExtendFrameIntoClientArea,
            DwmSetWindowAttribute,
        },
        UI::Controls::MARGINS,
    };
    let Ok(h) = HasWindowHandle::window_handle(window) else {
        eprintln!("HWND を取れない");
        return;
    };
    let RawWindowHandle::Win32(h) = h.as_raw() else {
        return;
    };
    let hwnd = HWND(h.hwnd.get() as *mut _);
    let dark: i32 = (!light).into();
    // SAFETY: 自分の窓の HWND を、窓を持つスレッドから使う
    unsafe {
        let r1 = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark as *const _ as _,
            4,
        );
        let m = MARGINS {
            cxLeftWidth: -1,
            cxRightWidth: -1,
            cyTopHeight: -1,
            cyBottomHeight: -1,
        };
        let r2 = DwmExtendFrameIntoClientArea(hwnd, &m);
        let r3 = DwmSetWindowAttribute(
            hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE,
            &backdrop as *const _ as _,
            4,
        );
        println!("dark_mode={r1:?} extend={r2:?} backdrop={r3:?}");
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let mode = args.next().unwrap_or_else(|| "none".into());
    let light = args.next().as_deref() == Some("light");
    Application::new().run(move |cx: &mut App| {
        let background = match mode.as_str() {
            "gpui" => WindowBackgroundAppearance::Blurred,
            "dwm" | "mica" => WindowBackgroundAppearance::Transparent,
            _ => WindowBackgroundAppearance::Opaque,
        };
        let bounds = Bounds::centered(None, size(px(720.), px(420.)), cx);
        let m = mode.clone();
        let window = cx
            .open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    window_background: background,
                    ..Default::default()
                },
                move |_, cx| cx.new(|_| Glass { mode: m, light }),
            )
            .unwrap();
        #[cfg(windows)]
        if matches!(mode.as_str(), "dwm" | "mica") {
            let backdrop = if mode == "mica" { 2 } else { 3 };
            let _ = window.update(cx, |_, window, _| apply_dwm(window, backdrop, light));
        }
        let _ = window;
        cx.activate(true);
    });
}
