//! すりガラス（設定の `windowGlass`）を窓に当てる。出典は Electron 版の main/glass.js と、main/window.js の backgroundMaterial・themeSource。
//! Electron 版と同じ OS の仕組みを使う: DWM の下地つきの Acrylic（DWMWA_SYSTEMBACKDROP_TYPE = 3。backgroundMaterial: 'acrylic'）と、
//! テーマの明暗に合わせた窓の明暗（DWMWA_USE_IMMERSIVE_DARK_MODE。nativeTheme.themeSource = schemeOf(theme)。main/window.js 125 行）。
//! 下地は窓の明暗で決まり（明 #f3f3f3 / 暗 #202020。themes.css 306〜308 行）、窓が前面でないとき・Windows が Acrylic を描かない
//! PC（透明効果がオフ・省電力など）では、OS がその単色に戻す。どちらも Electron 版と同じ。
//! 前は GPUI の `WindowBackgroundAppearance::Blurred`（下地の無いぼかし）を使っていた。後ろが暗いと明るいテーマが灰色に沈み、
//! 後ろが赤いとピンクに染まり、前面でなくても単色に戻らなかった（R92。tools/visual/glass.ps1 で測った）。
//! DWM の下地を頼めない Windows（10 など）では、前の方式（Blurred）に戻す。地色を半透明にするのは theme.rs（すりガラスの表）

use std::cell::Cell;
use std::rc::Rc;

use gpui::{Context, Window, WindowBackgroundAppearance};

use crate::app::JadeApp;

/// DWMWA_SYSTEMBACKDROP_TYPE の値: DWMSBT_NONE（下地なし）
const BACKDROP_NONE: i32 = 1;
/// DWMWA_SYSTEMBACKDROP_TYPE の値: DWMSBT_TRANSIENTWINDOW（Acrylic。Electron の backgroundMaterial: 'acrylic'）
const BACKDROP_ACRYLIC: i32 = 3;

/// OS に頼む、窓の後ろの見た目
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Request {
    /// DWM の下地（DWMWA_SYSTEMBACKDROP_TYPE）
    pub system_backdrop: i32,
    /// 窓を暗い色の扱いにするか（DWMWA_USE_IMMERSIVE_DARK_MODE）
    pub dark_mode: bool,
}

/// すりガラスの設定とテーマの明暗から、OS に頼む中身を決める
pub fn request_of(glass: bool, dark_theme: bool) -> Request {
    Request {
        system_backdrop: if glass {
            BACKDROP_ACRYLIC
        } else {
            BACKDROP_NONE
        },
        // すりガラスがオフでも合わせる（Electron 版はテーマを変えるたびに、すりガラスの有無によらず themeSource を変える。main/window.js 218 行）
        dark_mode: dark_theme,
    }
}

/// 今の設定を窓に当て、以後は設定を変えるたびに当て直す（JadeApp が描き直しを知らせたとき。変わったときだけ OS を呼ぶ）
pub fn follow_prefs(window: &mut Window, cx: &mut Context<JadeApp>) {
    let applied = Rc::new(Cell::new(None));
    // DWM に一度でも頼んだか。すりガラスを一度もオンにしていなければ、DWM は呼ばない（前の版と同じく Opaque にするだけ）。
    // オフのまま起動するたびに DWM の窓の属性を変えると、E2E の隠した窓で、起動が open_window の後で止まることがあった
    let dwm_used = Rc::new(Cell::new(false));
    let sync = Rc::new(move |window: &mut Window, force: bool| {
        let req = request_of(crate::prefs::window_glass(), crate::theme::is_dark());
        if !force && applied.get() == Some(req) {
            return;
        }
        applied.set(Some(req));
        if req.system_backdrop == BACKDROP_NONE && !dwm_used.get() {
            window.set_background_appearance(WindowBackgroundAppearance::Opaque);
            return;
        }
        dwm_used.set(true);
        apply(window, req);
    });
    sync(window, false);
    let on_prefs = sync.clone();
    cx.observe_in(&cx.entity(), window, move |_, _, window, _| {
        on_prefs(window, false)
    })
    .detach();
    // OS の明暗が変わると、GPUI が窓の明暗を OS に合わせて塗り直す（vendor/gpui/src/platform/windows/events.rs 1160〜1163 行）。
    // 塗り直すのは、この知らせを呼んだ後なので、次のコマでテーマの明暗に戻す
    cx.observe_window_appearance(window, move |_, window, _| {
        let sync = sync.clone();
        window.on_next_frame(move |window, _| sync(window, true));
        window.refresh();
    })
    .detach();
}

fn apply(window: &mut Window, req: Request) {
    // GPUI の窓の背景はいつも Opaque（SetWindowCompositionAttribute の ACCENT_DISABLED）。GPUI の窓は premultiplied の
    // swap chain なので、Opaque でも半透明の地色の後ろに DWM の下地が見える。Transparent（ACCENT_ENABLE_TRANSPARENTGRADIENT）だと、
    // 前面のときも DWM の Acrylic が後ろを透かさず、単色になった（2026-11-30 に glass.ps1 で測った）
    window.set_background_appearance(WindowBackgroundAppearance::Opaque);
    #[cfg(windows)]
    if !dwm::apply(window, req) && req.system_backdrop == BACKDROP_ACRYLIC {
        // DWM の下地を頼めない（Windows 10・11 の 22H2 より前）: 前の方式の、下地の無いぼかしにする
        window.set_background_appearance(WindowBackgroundAppearance::Blurred);
    }
}

#[cfg(windows)]
mod dwm {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Dwm::{
        DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_USE_IMMERSIVE_DARK_MODE, DwmExtendFrameIntoClientArea,
        DwmSetWindowAttribute,
    };
    use windows::Win32::UI::Controls::MARGINS;
    use windows::core::BOOL;

    use super::{BACKDROP_ACRYLIC, Request};

    /// 窓の明暗・DWM の下地を頼む。下地を頼めたら true
    pub fn apply(window: &gpui::Window, req: Request) -> bool {
        let hwnd = match HasWindowHandle::window_handle(window).map(|h| h.as_raw()) {
            Ok(RawWindowHandle::Win32(h)) => HWND(h.hwnd.get() as *mut _),
            _ => return false,
        };
        // SAFETY: 自分の窓の HWND を、窓を持つスレッド（GPUI のメインスレッド）から使う。渡す値はこの関数の中で生きている
        unsafe {
            let dark = BOOL::from(req.dark_mode);
            if let Err(e) = DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                &dark as *const _ as _,
                std::mem::size_of::<BOOL>() as u32,
            ) {
                crate::errlog::record("すりガラス", &format!("窓の明暗を変えられません: {e}"));
            }
            let backdrop = req.system_backdrop;
            // 下地を窓の中まで広げる（-1 は窓全体）。すりガラスでないときは戻す
            let all = if backdrop == BACKDROP_ACRYLIC { -1 } else { 0 };
            let margins = MARGINS {
                cxLeftWidth: all,
                cxRightWidth: all,
                cyTopHeight: all,
                cyBottomHeight: all,
            };
            if let Err(e) = DwmExtendFrameIntoClientArea(hwnd, &margins) {
                crate::errlog::record(
                    "すりガラス",
                    &format!("下地を窓の中まで広げられません: {e}"),
                );
            }
            // DWMWA_SYSTEMBACKDROP_TYPE は Windows 11 の 22H2 から。それより前は失敗する（記録はしない。呼び出し側が前の方式に戻す）
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_SYSTEMBACKDROP_TYPE,
                &backdrop as *const _ as _,
                std::mem::size_of::<i32>() as u32,
            )
            .is_ok()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Electron 版で、窓を明るい扱いにするテーマ（main/window.js 18 行の LIGHT_THEMES）と、
    /// jade-rs だけの明るいテーマ（themes/extra.css の stone-light）
    const ELECTRON_LIGHT_THEMES: [&str; 4] = ["light", "jade", "ledger", "stone-light"];

    /// すりガラスがオンなら、Electron 版の backgroundMaterial: 'acrylic' と同じく、DWM の下地つきの Acrylic
    /// （DWMSBT_TRANSIENTWINDOW = 3）を頼む。下地の無いぼかし（GPUI の Blurred）では、後ろが暗いと明るいテーマが
    /// 灰色に沈み、後ろが赤いとピンクに染まる。前面でないときも単色に戻らない（R92）
    #[test]
    fn glass_asks_dwm_acrylic_with_backdrop() {
        assert_eq!(request_of(true, false).system_backdrop, 3);
        assert_eq!(request_of(true, true).system_backdrop, 3);
    }

    /// すりガラスがオフなら、下地は頼まない（DWMSBT_NONE = 1）。地色は不透明で塗る
    #[test]
    fn no_glass_asks_no_backdrop() {
        assert_eq!(request_of(false, false).system_backdrop, 1);
    }

    /// 窓の明暗はテーマの明暗に合わせる（Electron 版の nativeTheme.themeSource = schemeOf(theme)）。
    /// Acrylic の下地の色は窓の明暗で決まる（明 #f3f3f3 / 暗 #202020。themes.css 306〜308 行）。
    /// テーマの明暗は、Electron 版の LIGHT_THEMES と同じであること
    #[test]
    fn window_scheme_follows_theme_like_electron() {
        for t in crate::theme_table::THEMES.iter() {
            let light = ELECTRON_LIGHT_THEMES.contains(&t.key);
            assert_eq!(t.dark, !light, "{} の明暗が Electron 版と違う", t.key);
            for glass in [true, false] {
                assert_eq!(
                    request_of(glass, t.dark).dark_mode,
                    t.dark,
                    "{}（すりガラス {glass}）",
                    t.key
                );
            }
        }
    }
}
