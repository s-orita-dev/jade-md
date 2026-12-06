//! 見えない WebView2。専用のスレッド（STA）で動かし、DevTools の Runtime.evaluate で JS を呼んで結果を受け取る。
//! WebView2 の完了通知はこのスレッドのメッセージで届くので、待つ間は wait_with_pump でメッセージを回す。

use std::path::Path;
use std::sync::mpsc;
use std::time::Instant;

use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, Interface, PCWSTR, w};

pub type Res<T> = std::result::Result<T, String>;

fn err<E: std::fmt::Debug>(e: E) -> String {
    format!("{e:?}")
}

pub struct Startup {
    pub env_ms: f64,
    pub controller_ms: f64,
    pub navigate_ms: f64,
    pub ready_ms: f64,
    pub versions: String,
    pub browser_pid: u32,
}

pub struct WebView {
    _hwnd: HWND,
    controller: ICoreWebView2Controller,
    webview: ICoreWebView2,
}

extern "system" fn wndproc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(h, m, w, l) }
}

/// 表示しない親ウィンドウ。WebView2 のコントローラーは親の HWND が要る
fn hidden_window() -> Res<HWND> {
    unsafe {
        let hinst = GetModuleHandleW(None).map_err(err)?;
        let class = w!("JadeWebViewSpikeHost");
        let wc = WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: hinst.into(), lpszClassName: class, ..Default::default() };
        RegisterClassW(&wc);
        // SPIKE_OFFSCREEN: 画面の外に置いて「表示」する（タスクバーにも出さない）。表示しない窓との差を比べる
        let offscreen = std::env::var("SPIKE_OFFSCREEN").is_ok();
        let (ex, style, x) = if offscreen {
            (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, WS_POPUP, -20000)
        } else {
            (WINDOW_EX_STYLE(0), WS_OVERLAPPEDWINDOW, 0)
        };
        let hwnd = CreateWindowExW(
            ex,
            class,
            w!("webview-render host"),
            style,
            x,
            0,
            1600,
            1200,
            None,
            None,
            Some(hinst.into()),
            None,
        )
        .map_err(err)?;
        if offscreen {
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }
        Ok(hwnd)
    }
}

impl WebView {
    /// 起こして、page_url を開き、JS の spikeReady（ライブラリとフォントの読み込み）まで待つ
    pub fn start(user_data: &Path, web_root: &Path) -> Res<(WebView, Startup)> {
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().map_err(err)? };
        let hwnd = hidden_window()?;

        let t = Instant::now();
        let (tx, rx) = mpsc::channel();
        let opts = CoreWebView2EnvironmentOptions::default();
        // 比べるため、Chromium に渡す引数を環境変数で変えられるようにする
        // 既定は --disable-gpu。GPU の合成を使うと、表示しない窓ではフレームが出ず、Page.captureScreenshot が 1 回 1.1〜1.6 秒かかる（W0 で確かめた）
        let args = std::env::var("SPIKE_BROWSER_ARGS").unwrap_or_else(|_| "--disable-gpu".into());
        unsafe { opts.set_additional_browser_arguments(args) };
        let options: ICoreWebView2EnvironmentOptions = opts.into();
        let udf = HSTRING::from(user_data.as_os_str());
        CreateCoreWebView2EnvironmentCompletedHandler::wait_for_async_operation(
            Box::new(move |handler| unsafe {
                CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(), &udf, &options, &handler).map_err(Error::WindowsError)
            }),
            Box::new(move |code, env| {
                code?;
                tx.send(env).expect("send");
                Ok(())
            }),
        )
        .map_err(err)?;
        let env = rx.recv().map_err(err)?.ok_or("environment が空")?;
        let env_ms = ms(t);

        let t = Instant::now();
        let (tx, rx) = mpsc::channel();
        CreateCoreWebView2ControllerCompletedHandler::wait_for_async_operation(
            Box::new(move |handler| unsafe { env.CreateCoreWebView2Controller(hwnd, &handler).map_err(Error::WindowsError) }),
            Box::new(move |code, controller| {
                code?;
                tx.send(controller).expect("send");
                Ok(())
            }),
        )
        .map_err(err)?;
        let controller = rx.recv().map_err(err)?.ok_or("controller が空")?;
        let controller_ms = ms(t);

        let webview = unsafe {
            controller.SetBounds(RECT { left: 0, top: 0, right: 1600, bottom: 1200 }).map_err(err)?;
            // コントローラーは「見える」にする。親の窓は一度も表示しないので画面には出ない。
            // 「見えない」にすると Chromium が描画を止め、Page.captureScreenshot が E_INVALIDARG で失敗する（W0 で確かめた）
            controller.SetIsVisible(std::env::var("SPIKE_HIDDEN").is_err()).map_err(err)?;
            controller.CoreWebView2().map_err(err)?
        };
        unsafe {
            // ローカルのフォルダを https://spike.example/ として読ませる（file:// だと ES Module とフォントが読めない）。
            // 名前を .local にすると、部品を読むたびに mDNS の名前解決を待って約 2 秒遅れる（W0 で確かめた）
            webview
                .cast::<ICoreWebView2_3>()
                .map_err(err)?
                .SetVirtualHostNameToFolderMapping(
                    w!("spike.example"),
                    &HSTRING::from(web_root.as_os_str()),
                    COREWEBVIEW2_HOST_RESOURCE_ACCESS_KIND_ALLOW,
                )
                .map_err(err)?;
        }
        let mut browser_pid = 0u32;
        unsafe { webview.BrowserProcessId(&mut browser_pid).map_err(err)? };

        let wv = WebView { _hwnd: hwnd, controller, webview };
        let t = Instant::now();
        wv.navigate("https://spike.example/page.html")?;
        let navigate_ms = ms(t);
        let t = Instant::now();
        let versions = wv.eval("spikeReady().then(v => JSON.stringify(v))")?;
        if std::env::var("SPIKE_DEBUG").is_ok() {
            eprintln!("nav timing {}", wv.eval("JSON.stringify(performance.getEntriesByType('navigation')[0].toJSON())")?);
            eprintln!("resources {}", wv.eval("JSON.stringify(performance.getEntriesByType('resource').map(r => [r.name, Math.round(r.startTime), Math.round(r.duration)]))")?);
        }
        let ready_ms = ms(t);
        Ok((wv, Startup { env_ms, controller_ms, navigate_ms, ready_ms, versions, browser_pid }))
    }

    pub fn navigate(&self, url: &str) -> Res<()> {
        let (tx, rx) = mpsc::channel::<()>();
        let mut token = 0i64;
        let handler = NavigationCompletedEventHandler::create(Box::new(move |_, _| {
            let _ = tx.send(());
            Ok(())
        }));
        unsafe {
            self.webview.add_NavigationCompleted(&handler, &mut token).map_err(err)?;
            self.webview.Navigate(&HSTRING::from(url)).map_err(err)?;
        }
        wait_with_pump(rx).map_err(err)?;
        unsafe { self.webview.remove_NavigationCompleted(token).map_err(err)? };
        Ok(())
    }

    /// DevTools のメソッドを呼んで、返った JSON を受け取る
    pub fn cdp(&self, method: &str, params: &serde_json::Value) -> Res<serde_json::Value> {
        let (tx, rx) = mpsc::channel();
        let method = HSTRING::from(method);
        let params = HSTRING::from(params.to_string());
        let webview = self.webview.clone();
        CallDevToolsProtocolMethodCompletedHandler::wait_for_async_operation(
            Box::new(move |handler| unsafe {
                webview.CallDevToolsProtocolMethod(&method, &params, &handler).map_err(Error::WindowsError)
            }),
            Box::new(move |code, json| {
                tx.send(code.map(|_| json)).expect("send");
                Ok(())
            }),
        )
        .map_err(err)?;
        let json = rx.recv().map_err(err)?.map_err(err)?;
        serde_json::from_str(&json).map_err(err)
    }

    /// JS の式を評価する。Promise は解決するまで待つ。結果は文字列で返させる
    pub fn eval(&self, expr: &str) -> Res<String> {
        let v = self.cdp(
            "Runtime.evaluate",
            &serde_json::json!({ "expression": expr, "awaitPromise": true, "returnByValue": true }),
        )?;
        if let Some(ex) = v.get("exceptionDetails") {
            return Err(format!("JS の例外: {ex}"));
        }
        match &v["result"]["value"] {
            serde_json::Value::String(s) => Ok(s.clone()),
            other => Ok(other.to_string()),
        }
    }

    /// ページの一部を PNG で撮る（案 B）。scale は拡大率
    pub fn screenshot(&self, x: f64, y: f64, w: f64, h: f64, scale: f64) -> Res<Vec<u8>> {
        let v = self.cdp(
            "Page.captureScreenshot",
            &serde_json::json!({
                "format": "png",
                "clip": { "x": x, "y": y, "width": w, "height": h, "scale": scale },
                "captureBeyondViewport": std::env::var("SPIKE_BEYOND").is_ok(),
                "fromSurface": true
            }),
        )?;
        let b64 = v["data"].as_str().ok_or("data が無い")?;
        decode_base64(b64)
    }

    pub fn print_pdf(&self, path: &Path) -> Res<()> {
        let (tx, rx) = mpsc::channel();
        let wv7 = self.webview.cast::<ICoreWebView2_7>().map_err(err)?;
        let path = HSTRING::from(path.as_os_str());
        PrintToPdfCompletedHandler::wait_for_async_operation(
            Box::new(move |handler| unsafe {
                wv7.PrintToPdf(&path, None::<&ICoreWebView2PrintSettings>, &handler).map_err(Error::WindowsError)
            }),
            Box::new(move |code, ok| {
                tx.send(code.map(|_| ok)).expect("send");
                Ok(())
            }),
        )
        .map_err(err)?;
        match rx.recv().map_err(err)?.map_err(err)? {
            true => Ok(()),
            false => Err("PrintToPdf が失敗を返した".into()),
        }
    }
}

/// 用が済んだあとも、WebView2 の通知を受けるためにメッセージを回し続ける（窓が開いている間のメモリを測るため）
pub fn pump_forever() {
    let mut msg = MSG::default();
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

pub fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}

fn decode_base64(s: &str) -> Res<Vec<u8>> {
    let val = |c: u8| -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        } as u32)
    };
    let bytes: Vec<u8> = s.bytes().filter(|&c| c != b'=').collect();
    let mut out = Vec::with_capacity(bytes.len() * 3 / 4);
    for chunk in bytes.chunks(4) {
        let mut n = 0u32;
        for (i, &c) in chunk.iter().enumerate() {
            n |= val(c).ok_or("base64 が壊れている")? << (18 - 6 * i);
        }
        out.push((n >> 16) as u8);
        if chunk.len() > 2 {
            out.push((n >> 8) as u8);
        }
        if chunk.len() > 3 {
            out.push(n as u8);
        }
    }
    Ok(out)
}

impl Drop for WebView {
    // 閉じずにプロセスを終えると、msedgewebview2.exe が残ってユーザーデータのフォルダを掴み続ける（次の起動が 0x800700AA で失敗する）
    fn drop(&mut self) {
        unsafe {
            let _ = self.controller.Close();
        }
    }
}
