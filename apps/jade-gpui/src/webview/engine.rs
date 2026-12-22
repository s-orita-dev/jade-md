//! 見えない WebView2 の専用スレッド（Windows のみ）。
//!
//! WebView2 は、作ったスレッド（STA）でしか触れず、完了の通知もそのスレッドのメッセージで届く。
//! そのため専用のスレッドを 1 つ持ち、仕事が来たら `WM_APP` で起こす（寝て待つので、ポーリングしない）。
//! スレッドは、WebView2 を起こす → 待ち行列の仕事を空になるまで描く → メッセージを待つ、を繰り返す。
//! 終わるときは必ず `Close()` を呼ぶ（呼ばずにプロセスを終えると msedgewebview2.exe が残り、次の起動が 0x800700AA で失敗する）。

use crate::i18n::{tf, tr};
use std::panic::AssertUnwindSafe;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use gpui::RenderImage;
use image::Frame;
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, Interface, PCWSTR, w};

use super::Shared;
use super::assets;
use super::job::{Done, Hit, HitAction, Job, Kind, error_line};
use super::output::{self, PdfLayout, Task};
use super::raster::{MAX_SIDE, Raster};
use super::sanitize;

type Res<T> = std::result::Result<T, String>;

fn err<E: std::fmt::Debug>(e: E) -> String {
    format!("{e:?}")
}

/// WebView2 のスレッドへの取っ手
pub struct Engine {
    thread_id: u32,
    quit: Arc<AtomicBool>,
    /// スレッドが終わったときに届く
    done: mpsc::Receiver<()>,
}

impl Engine {
    /// スレッドを起こす。WebView2 を起こすのはスレッドの中（約 0.4 秒）で、ここでは待たない
    pub fn start(shared: &'static Shared) -> Res<Self> {
        let (ready_tx, ready_rx) = mpsc::channel();
        let (done_tx, done) = mpsc::channel();
        let quit = Arc::new(AtomicBool::new(false));
        let q = quit.clone();
        std::thread::Builder::new()
            .name("jade-webview".into())
            .spawn(move || {
                run(shared, ready_tx, &q);
                let _ = done_tx.send(());
            })
            .map_err(|e| tf!("スレッドを起こせません: {e}", e = e))?;
        let thread_id = ready_rx
            .recv()
            .map_err(|_| tr("スレッドが起きる前に終わりました").to_owned())?;
        Ok(Self {
            thread_id,
            quit,
            done,
        })
    }

    /// 仕事が増えたことを知らせて起こす
    pub fn wake(&self) {
        unsafe {
            let _ = PostThreadMessageW(self.thread_id, WM_APP, WPARAM(0), LPARAM(0));
        }
    }

    /// WebView2 を閉じてスレッドを終える。`timeout` までに終わらなければ待たない
    pub fn close(&self, timeout: Duration) {
        self.quit.store(true, Ordering::SeqCst);
        self.wake();
        let _ = self.done.recv_timeout(timeout);
    }
}

fn run(shared: &'static Shared, ready: mpsc::Sender<u32>, quit: &AtomicBool) {
    // この呼び出しで、このスレッドのメッセージキューができる（できる前は PostThreadMessage が失敗する）
    let mut msg = MSG::default();
    unsafe {
        let _ = PeekMessageW(&mut msg, None, WM_USER, WM_USER, PM_NOREMOVE);
        let _ = ready.send(GetCurrentThreadId());
        if let Err(e) = CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok() {
            shared.kill(&tf!("COM を初期化できません: {e}", e = format!("{e:?}")));
            return;
        }
    }
    let started = Instant::now();
    let (page, site) = match open_page() {
        Ok(p) => p,
        Err(e) => {
            shared.kill(&tf!("WebView2 を起こせません: {e}", e = e));
            unsafe { CoUninitialize() };
            return;
        }
    };
    let mut raster = Raster::new();
    // 出力の文書を開くページ。最初の PDF・印刷のときに作る
    let mut printer: Option<Page> = None;
    let ready_ms = started.elapsed().as_secs_f64() * 1000.;
    shared.set_ready_ms(ready_ms);
    let mut trace = Trace::open();
    trace.line(&format!("ready {ready_ms:.1}ms"));

    while !quit.load(Ordering::SeqCst) {
        // 待ち行列を空にしてから寝る。描いている間に届いた起こす合図は、内側のメッセージの処理で消えることがあるが、
        // 寝る前にここで必ず見直すので取りこぼさない
        let batch = Instant::now();
        let mut count = 0;
        loop {
            if quit.load(Ordering::SeqCst) {
                break;
            }
            // 出力（W6）の仕事は、図より先にする（頼まれた順。使う人が待っているため）
            if let Some(task) = shared.next_task() {
                let t = Instant::now();
                run_task(&page, &site, &mut printer, task);
                trace.line(&format!("task {:.1}ms", t.elapsed().as_secs_f64() * 1000.));
                continue;
            }
            let Some(job) = shared.next_job() else {
                break;
            };
            let t = Instant::now();
            let result = std::panic::catch_unwind(AssertUnwindSafe(|| {
                run_job(shared, &page, &site, &mut raster, &job)
            }))
            .unwrap_or_else(|_| Err(tr("描画中に異常が起きました").into()));
            trace.line(&format!(
                "job {:?} svg={} ok={} {:.1}ms",
                job.source.kind,
                job.svg.is_some(),
                result.is_ok(),
                t.elapsed().as_secs_f64() * 1000.
            ));
            shared.finish(&job, result);
            count += 1;
        }
        if count > 0 {
            trace.line(&format!(
                "batch {count} jobs {:.1}ms",
                batch.elapsed().as_secs_f64() * 1000.
            ));
        }
        if quit.load(Ordering::SeqCst) {
            break;
        }
        unsafe {
            // 0 は WM_QUIT、-1 は失敗。どちらも終える
            if GetMessageW(&mut msg, None, 0, 0).0 <= 0 {
                break;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    drop(printer);
    drop(page);
    unsafe { CoUninitialize() };
}

/// 同梱物を書き出して、WebView2 を起こす。戻り値: （ページ, 書き出したフォルダ）
fn open_page() -> Res<(Page, PathBuf)> {
    let base = assets::base_dir();
    let site = assets::site_dir(&base);
    assets::export(&site)?;
    let page = Page::start(&assets::profile_dir(&base), &site)?;
    Ok((page, site))
}

/// 仕事 1 つ。SVG があれば WebView を呼ばず、無ければ WebView で SVG にしてから、画像にする
fn run_job(
    shared: &Shared,
    page: &Page,
    site: &Path,
    raster: &mut Raster,
    job: &Job,
) -> Res<Done<Arc<RenderImage>>> {
    if let Kind::Html { width, flips, dir } = &job.source.kind {
        return run_html(shared, page, job, *width, *flips, dir);
    }
    if matches!(job.source.kind, Kind::Math { .. }) {
        // 式の字は KaTeX のフォント。図だけのメモでは読まないよう、最初の式のときに 1 回だけ読む
        raster.ensure_katex_fonts(&site.join("katex").join("fonts"));
    }
    let (svg, baseline): (Arc<str>, f32) = match &job.svg {
        // 描き直し（倍率が変わった）。ベースラインは表が覚えているので、ここでは使わない
        Some(svg) => (svg.clone(), 0.),
        None => {
            shared.count_js_call();
            let text = serde_json::to_string(&*job.source.text).map_err(err)?;
            match job.source.kind {
                Kind::Mermaid => {
                    let expr = format!("mermaidSvg({text}, {})", job.source.look.dark);
                    (page.eval(&expr)?.into(), 0.)
                }
                Kind::Html { .. } => unreachable!("上で HTML を返した"),
                Kind::Math { display } => {
                    let expr = format!(
                        "mathSvg({text}, {display}, \"#{:06x}\")",
                        job.source.look.fg & 0xff_ffff
                    );
                    let out: serde_json::Value =
                        serde_json::from_str(&page.eval(&expr)?).map_err(err)?;
                    let svg = out["svg"].as_str().ok_or(tr("式の SVG がありません"))?;
                    (svg.into(), out["baseline"].as_f64().unwrap_or(0.) as f32)
                }
            }
        }
    };
    let out = raster.render(&svg, job.scale)?;
    Ok(Done {
        svg: Some(svg),
        hits: Vec::new().into(),
        size: out.size,
        baseline,
        image: Arc::new(RenderImage::new(vec![Frame::new(out.image)])),
    })
}

/// 出力（W6）の仕事 1 つ。結果は頼んだ側へ返す（頼んだ側が捨てていても構わない）
fn run_task(page: &Page, site: &Path, printer: &mut Option<Page>, task: Task) {
    // どの仕事も、途中で panic しても、WebView2 のスレッドを巻き込まない
    fn guard<T>(f: impl FnOnce() -> Res<T>) -> Res<T> {
        std::panic::catch_unwind(AssertUnwindSafe(f))
            .unwrap_or_else(|_| Err(tr("出力中に異常が起きました").into()))
    }
    match task {
        Task::Pieces { pieces, reply } => {
            let r = guard(|| {
                let json = page.eval(&output::pieces_expr(&pieces))?;
                Ok(output::parse_pieces(&json, pieces.len()))
            });
            let _ = reply.send(r);
        }
        Task::Pdf {
            html,
            to,
            layout,
            reply,
        } => {
            let r = document_page(page, site, printer)
                .and_then(|p| guard(|| p.html_to_pdf(site, &html, &to, layout)));
            // PDF にしたら、文書のページは要らない（印刷の画面を出したときだけ、画面が閉じるまで残す）
            *printer = None;
            let _ = reply.send(r);
        }
        Task::Print { html, reply } => {
            let r = document_page(page, site, printer).and_then(|p| {
                guard(|| {
                    p.open_document(site, &html)?;
                    // E2E では印刷の画面を出さず（前にも出さず）、出したことを記録する。記録の的は文書の題
                    let title = html
                        .split_once("<title>")
                        .and_then(|(_, rest)| rest.split_once("</title>"))
                        .map_or("", |(t, _)| t);
                    if crate::e2e_outside::opened("print", title) {
                        return Ok(());
                    }
                    p.show_print_ui()?;
                    // 印刷の画面は WebView2 のブラウザのプロセスの窓で、何もしないと jade-gpui の窓の後ろに出る。
                    // 前に出せなくても、印刷の画面は出ているので、失敗にはしない
                    bring_print_ui_to_front(PRINT_UI_WAIT);
                    Ok(())
                })
            });
            if r.is_err() {
                *printer = None;
            }
            let _ = reply.send(r);
        }
    }
}

/// 印刷の画面が出るのを待つ長さ
pub(super) const PRINT_UI_WAIT: Duration = Duration::from_secs(5);

/// 印刷の画面の窓を探す。題は「Microsoft Edge WebView2 - 印刷」（言語によって末尾が変わる）。
/// 自分のプロセスの窓と、見えない窓は除く
pub(super) fn find_print_ui() -> Option<HWND> {
    extern "system" fn each(h: HWND, l: LPARAM) -> windows::core::BOOL {
        unsafe {
            let mut pid = 0u32;
            GetWindowThreadProcessId(h, Some(&mut pid));
            let mut title = [0u16; 200];
            let n = GetWindowTextW(h, &mut title).max(0) as usize;
            let t = String::from_utf16_lossy(&title[..n]);
            let is_print = t.starts_with("Microsoft Edge WebView2")
                && (t.ends_with("印刷") || t.ends_with("Print"));
            if pid != std::process::id() && IsWindowVisible(h).as_bool() && is_print {
                *(l.0 as *mut Option<HWND>) = Some(h);
                return false.into();
            }
        }
        true.into()
    }
    let mut found: Option<HWND> = None;
    unsafe {
        // 見つけて列挙を止めたときも Err が返るので、結果は found で見る
        let _ = EnumWindows(Some(each), LPARAM(&mut found as *mut _ as isize));
    }
    found
}

/// 窓を前面にする。前面にできたら true。
/// 前に出す権利は前面のアプリ（jade-gpui）にある。このスレッドは jade-gpui のプロセスの中なので呼べる。
/// 断られたときは、前面の窓のスレッドに入力を結び付けてからもう一度呼ぶ
pub(super) fn force_foreground(h: HWND) -> bool {
    unsafe {
        if SetForegroundWindow(h).as_bool() || GetForegroundWindow() == h {
            return true;
        }
        let front = GetForegroundWindow();
        let front_thread = GetWindowThreadProcessId(front, None);
        let me = GetCurrentThreadId();
        let attached = front_thread != 0
            && front_thread != me
            && windows::Win32::System::Threading::AttachThreadInput(me, front_thread, true)
                .as_bool();
        let ok = SetForegroundWindow(h).as_bool();
        if attached {
            let _ = windows::Win32::System::Threading::AttachThreadInput(me, front_thread, false);
        }
        ok || GetForegroundWindow() == h
    }
}

/// 印刷の画面が出るのを `wait` まで待ち、出たら前面にする。窓の出現を待つ間も、このスレッドのメッセージは捌く。
/// 戻り値: 前面にした窓（出なかった・前面にできなかったときは None）
pub(super) fn bring_print_ui_to_front(wait: Duration) -> Option<HWND> {
    let limit = Instant::now() + wait;
    loop {
        if let Some(h) = find_print_ui() {
            return force_foreground(h).then_some(h);
        }
        if Instant::now() >= limit {
            return None;
        }
        unsafe {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// 出力する文書を開くページ（描画のページとは別の WebView。同じ環境から作る）。無ければ作る。
/// 描画のページで文書を開くと、印刷の画面が開いている間に図を描けなくなる（ページを移すと、印刷が取り消される）ため分ける
fn document_page<'a>(main: &Page, site: &Path, slot: &'a mut Option<Page>) -> Res<&'a Page> {
    let page = match slot.take() {
        Some(page) => page,
        None => Page::attach(&main.env, site)?,
    };
    Ok(slot.insert(page))
}

/// HTML ブロック 1 つ。無害化して描画のページに置き、要素の箱を撮って画像にする。
/// ページは、リンクと `<summary>` の箱の位置も返す（画像の上でクリックを受けるため）
fn run_html(
    shared: &Shared,
    page: &Page,
    job: &Job,
    width: u32,
    flips: u32,
    dir: &str,
) -> Res<Done<Arc<RenderImage>>> {
    shared.count_js_call();
    let prepared = sanitize::prepare_block(&job.source.text);
    let images = read_images(dir, &prepared.images);
    let html = serde_json::to_string(&prepared.html).map_err(err)?;
    let images = serde_json::to_string(&images).map_err(err)?;
    let look = job.source.look;
    let expr = format!(
        "htmlShot({html}, {images}, {width}, \"#{:06x}\", {}, {flips})",
        look.fg & 0xff_ffff,
        look.dark
    );
    // 撮り終えたら、置いた HTML は必ず片付ける（失敗しても残さない）
    let shot = page.eval(&expr).and_then(|json| {
        let v: serde_json::Value = serde_json::from_str(&json).map_err(err)?;
        let num = |k: &str| v[k].as_f64().ok_or_else(|| tf!("{k} がありません", k = k));
        let (w, h) = (num("w")?, num("h")?);
        // 画面の拡大率（dpr）の窓では、clip の scale に dpr がさらに掛かる（画像の大きさは CSS px × scale × dpr）。
        // 画像を、頼まれた倍率の大きさにするため、dpr で割る
        let dpr = v["dpr"].as_f64().filter(|d| *d > 0.).unwrap_or(1.);
        let k = (job.scale.as_f32() as f64 / dpr)
            .min(MAX_SIDE as f64 / (w.max(1.) * dpr))
            .min(MAX_SIDE as f64 / (h.max(1.) * dpr));
        let png = page.screenshot(w, h, k)?;
        Ok((v, (w as f32, h as f32), png))
    });
    let _ = page.eval("htmlClear()");
    let (v, size, png) = shot?;
    let mut rgba = image::load_from_memory_with_format(&png, image::ImageFormat::Png)
        .map_err(|e| tf!("撮った画像を読めません: {e}", e = e))?
        .to_rgba8();
    // GPUI の画像は BGRA。PNG は透明度を乗算していない RGBA なので、赤と青を入れ替えるだけでよい
    for px in rgba.as_chunks_mut::<4>().0 {
        px.swap(0, 2);
    }
    let hits = v["hits"]
        .as_array()
        .map(|a| a.iter().filter_map(parse_hit).collect::<Vec<_>>())
        .unwrap_or_default();
    Ok(Done {
        svg: None,
        hits: hits.into(),
        size,
        baseline: 0.,
        image: Arc::new(RenderImage::new(vec![Frame::new(rgba)])),
    })
}

/// 1 つの画像の大きさの上限（これを超えるものは読まず、`[画像: …]` にする）
const MAX_IMAGE_BYTES: u64 = 16 * 1024 * 1024;

/// HTML ブロックの画像（メモのフォルダの `images/名前`）を読んで、data: URL にする。
/// 戻り値は、`sanitize::image_token` の値 → data: URL。読めなかった・大きすぎるものは入れない
/// （ページが `[画像: …]` にする）。名前は `sanitize::local_image` が確かめてあり、`/` `\` を含まないので、フォルダの外は読めない
fn read_images(dir: &str, names: &[String]) -> serde_json::Map<String, serde_json::Value> {
    let mut out = serde_json::Map::new();
    if dir.is_empty() {
        return out;
    }
    for name in names {
        let path = Path::new(dir).join("images").join(name);
        let Some(mime) = sanitize::image_mime(name) else {
            continue;
        };
        let small =
            std::fs::metadata(&path).is_ok_and(|m| m.is_file() && m.len() <= MAX_IMAGE_BYTES);
        let Some(bytes) = small.then(|| std::fs::read(&path).ok()).flatten() else {
            continue;
        };
        let url = format!(
            "data:{mime};base64,{}",
            base64::Engine::encode(&base64::engine::general_purpose::STANDARD, bytes)
        );
        out.insert(sanitize::image_token(name), url.into());
    }
    out
}

/// ページが返した押せる所 1 つを読む。`link` があればリンク、`details` があれば開け閉め
fn parse_hit(v: &serde_json::Value) -> Option<Hit> {
    let f = |k: &str| v[k].as_f64().map(|n| n as f32);
    let action = match (v["link"].as_str(), v["details"].as_u64()) {
        (Some(href), _) => HitAction::Link(href.to_owned()),
        (None, Some(n)) => HitAction::Toggle(u32::try_from(n).ok()?),
        _ => return None,
    };
    Some(Hit {
        x: f("x")?,
        y: f("y")?,
        w: f("w")?,
        h: f("h")?,
        action,
    })
}

/// 見えない WebView2 とそのページ
struct Page {
    env: ICoreWebView2Environment,
    hwnd: HWND,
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
        let class = w!("JadeWebViewHost");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: hinst.into(),
            lpszClassName: class,
            ..Default::default()
        };
        // 2 回目以降（同じプロセスで起こし直したとき）は、登録済みで 0 が返る。窓は作れるので無視する
        RegisterClassW(&wc);
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class,
            w!("jade webview host"),
            WS_OVERLAPPEDWINDOW,
            0,
            0,
            1600,
            1200,
            None,
            None,
            Some(hinst.into()),
            None,
        )
        .map_err(err)
    }
}

/// ページを読むための仮想ホスト名。`*.local` にすると、部品を読むたびに mDNS の名前解決を待って約 2 秒遅れる（W0 で確かめた）
const HOST: &str = "jade-render.example";

impl Page {
    /// 起こして、描画のページを開き、`jadeReady()`（ライブラリの読み込み）まで待つ
    fn start(user_data: &Path, site: &Path) -> Res<Page> {
        let (tx, rx) = mpsc::channel();
        let opts = CoreWebView2EnvironmentOptions::default();
        // GPU の合成を使うと、表示しない窓ではフレームが出ず、Page.captureScreenshot が 1 回 1.1〜1.6 秒かかる（W0 で確かめた）。
        // 図と式では撮らないが、W4（HTML ブロック）で撮るので、はじめから切っておく
        unsafe { opts.set_additional_browser_arguments("--disable-gpu".to_owned()) };
        let options: ICoreWebView2EnvironmentOptions = opts.into();
        let udf = HSTRING::from(user_data.as_os_str());
        CreateCoreWebView2EnvironmentCompletedHandler::wait_for_async_operation(
            Box::new(move |handler| unsafe {
                CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(), &udf, &options, &handler)
                    .map_err(Error::WindowsError)
            }),
            Box::new(move |code, env| {
                code?;
                tx.send(env).expect("send");
                Ok(())
            }),
        )
        .map_err(err)?;
        let env = rx.recv().map_err(err)?.ok_or(tr("environment が空です"))?;
        let page = Page::attach(&env, site)?;
        page.open_stage()?;
        Ok(page)
    }

    /// 見えない窓に WebView を 1 つ作り、同梱物のフォルダを仮想ホスト名で読めるようにする（ページはまだ開かない）。
    /// 同じ環境から何枚でも作れる（描画のページと、出力の文書を開くページ）
    fn attach(env: &ICoreWebView2Environment, site: &Path) -> Res<Page> {
        let hwnd = hidden_window()?;
        let (tx, rx) = mpsc::channel();
        let env = env.clone();
        let controller_env = env.clone();
        CreateCoreWebView2ControllerCompletedHandler::wait_for_async_operation(
            Box::new(move |handler| unsafe {
                controller_env
                    .CreateCoreWebView2Controller(hwnd, &handler)
                    .map_err(Error::WindowsError)
            }),
            Box::new(move |code, controller| {
                code?;
                tx.send(controller).expect("send");
                Ok(())
            }),
        )
        .map_err(err)?;
        let controller = rx.recv().map_err(err)?.ok_or(tr("controller が空です"))?;

        let webview = unsafe {
            controller
                .SetBounds(RECT {
                    left: 0,
                    top: 0,
                    right: 1600,
                    bottom: 1200,
                })
                .map_err(err)?;
            // コントローラーは「見える」にする。親の窓は一度も表示しないので画面には出ない。
            // 「見えない」にすると Chromium が描画を止め、Page.captureScreenshot が E_INVALIDARG で失敗する（W0 で確かめた）
            controller.SetIsVisible(true).map_err(err)?;
            controller.CoreWebView2().map_err(err)?
        };
        // 以後は、失敗したら Drop で Close() が呼ばれる
        let page = Page {
            env,
            hwnd,
            controller,
            webview,
        };
        unsafe {
            // ローカルのフォルダを https://<HOST>/ として読ませる（file:// だと ES Module とフォントが読めない）
            page.webview
                .cast::<ICoreWebView2_3>()
                .map_err(err)?
                .SetVirtualHostNameToFolderMapping(
                    &HSTRING::from(HOST),
                    &HSTRING::from(site.as_os_str()),
                    COREWEBVIEW2_HOST_RESOURCE_ACCESS_KIND_ALLOW,
                )
                .map_err(err)?;
        }
        Ok(page)
    }

    /// 描画のページを開いて、ライブラリの読み込みまで待つ。地は透明にする
    /// （HTML ブロックを撮るとき、編集欄の地の上に画像を重ねるため）
    fn open_stage(&self) -> Res<()> {
        self.navigate(&format!("https://{HOST}/page.html"))?;
        self.eval("jadeReady().then(v => JSON.stringify(v))")?;
        self.cdp(
            "Emulation.setDefaultBackgroundColorOverride",
            &serde_json::json!({ "color": { "r": 0, "g": 0, "b": 0, "a": 0 } }),
        )?;
        Ok(())
    }

    /// 出力する HTML を開く。`site/export/` に書いて、同じ仮想ホストから読ませる
    fn open_document(&self, site: &Path, html: &str) -> Res<()> {
        let dir = site.join("export");
        std::fs::create_dir_all(&dir)
            .map_err(|e| tf!("{path} を作れません: {e}", path = dir.display(), e = e))?;
        std::fs::write(dir.join("doc.html"), html)
            .map_err(|e| tf!("出力の HTML を書けません: {e}", e = e))?;
        self.navigate(&format!("https://{HOST}/export/doc.html"))?;
        // 画像と字体が読み終わるまで待つ
        self.eval(
            "(async () => { await document.fonts.ready; await Promise.all([...document.images].map((i) => i.decode().catch(() => null))); return 'ok'; })()",
        )?;
        Ok(())
    }

    /// HTML を PDF にして `to` へ書く
    fn html_to_pdf(&self, site: &Path, html: &str, to: &Path, layout: PdfLayout) -> Res<()> {
        let tmp = site.join("export").join("out.pdf");
        self.open_document(site, html)?;
        self.print_to_pdf(&tmp, layout)?;
        // 保存先へは、できあがってから移す（失敗した書き込みで、保存先に壊れたファイルを残さない）
        std::fs::copy(&tmp, to)
            .map_err(|e| tf!("{path} へ書けません: {e}", path = to.display(), e = e))?;
        let _ = std::fs::remove_file(&tmp);
        Ok(())
    }

    fn show_print_ui(&self) -> Res<()> {
        unsafe {
            self.webview
                .cast::<ICoreWebView2_16>()
                .map_err(err)?
                .ShowPrintUI(COREWEBVIEW2_PRINT_DIALOG_KIND_SYSTEM)
                .map_err(err)
        }
    }

    fn navigate(&self, url: &str) -> Res<()> {
        let (tx, rx) = mpsc::channel::<()>();
        let mut token = 0i64;
        let handler = NavigationCompletedEventHandler::create(Box::new(move |_, _| {
            let _ = tx.send(());
            Ok(())
        }));
        unsafe {
            self.webview
                .add_NavigationCompleted(&handler, &mut token)
                .map_err(err)?;
            self.webview.Navigate(&HSTRING::from(url)).map_err(err)?;
        }
        wait_with_pump(rx).map_err(err)?;
        unsafe {
            self.webview
                .remove_NavigationCompleted(token)
                .map_err(err)?
        };
        Ok(())
    }

    /// DevTools のメソッドを呼ぶ。結果は JSON
    fn cdp(&self, method: &str, params: &serde_json::Value) -> Res<serde_json::Value> {
        let (tx, rx) = mpsc::channel();
        let method = HSTRING::from(method);
        let params = HSTRING::from(params.to_string());
        let webview = self.webview.clone();
        CallDevToolsProtocolMethodCompletedHandler::wait_for_async_operation(
            Box::new(move |handler| unsafe {
                webview
                    .CallDevToolsProtocolMethod(&method, &params, &handler)
                    .map_err(Error::WindowsError)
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

    /// いま開いているページを、PDF にして `to` へ書く。用紙・余白・背景は `layout`
    fn print_to_pdf(&self, to: &Path, layout: PdfLayout) -> Res<()> {
        let settings = unsafe {
            let s = self
                .env
                .cast::<ICoreWebView2Environment6>()
                .map_err(err)?
                .CreatePrintSettings()
                .map_err(err)?;
            s.SetOrientation(COREWEBVIEW2_PRINT_ORIENTATION_PORTRAIT)
                .map_err(err)?;
            s.SetPageWidth(layout.width_in).map_err(err)?;
            s.SetPageHeight(layout.height_in).map_err(err)?;
            s.SetMarginTop(layout.margin_in).map_err(err)?;
            s.SetMarginBottom(layout.margin_in).map_err(err)?;
            s.SetMarginLeft(layout.margin_in).map_err(err)?;
            s.SetMarginRight(layout.margin_in).map_err(err)?;
            s.SetShouldPrintBackgrounds(layout.backgrounds)
                .map_err(err)?;
            s.SetShouldPrintHeaderAndFooter(layout.header_footer)
                .map_err(err)?;
            s
        };
        let (tx, rx) = mpsc::channel();
        let wv7 = self.webview.cast::<ICoreWebView2_7>().map_err(err)?;
        let path = HSTRING::from(to.as_os_str());
        PrintToPdfCompletedHandler::wait_for_async_operation(
            Box::new(move |handler| unsafe {
                wv7.PrintToPdf(&path, &settings, &handler)
                    .map_err(Error::WindowsError)
            }),
            Box::new(move |code, ok| {
                tx.send(code.map(|_| ok)).expect("send");
                Ok(())
            }),
        )
        .map_err(err)?;
        match rx.recv().map_err(err)?.map_err(err)? {
            true => Ok(()),
            false => Err(tr("PDF を作れませんでした").into()),
        }
    }

    /// JS の式を評価する。Promise は解決するまで待つ。結果は文字列で返る
    fn eval(&self, expr: &str) -> Res<String> {
        let v = self.cdp(
            "Runtime.evaluate",
            &serde_json::json!({ "expression": expr, "awaitPromise": true, "returnByValue": true }),
        )?;
        if let Some(ex) = v.get("exceptionDetails") {
            return Err(js_error(ex));
        }
        match &v["result"]["value"] {
            serde_json::Value::String(s) => Ok(s.clone()),
            other => Ok(other.to_string()),
        }
    }

    /// ページの左上から `w`×`h`（CSS px）を、`scale` 倍の PNG で撮る。
    /// 1200px より高いものも撮れるよう、窓の外まで撮る（`captureBeyondViewport`）
    fn screenshot(&self, w: f64, h: f64, scale: f64) -> Res<Vec<u8>> {
        let v = self.cdp(
            "Page.captureScreenshot",
            &serde_json::json!({
                "format": "png",
                "clip": { "x": 0, "y": 0, "width": w, "height": h, "scale": scale },
                "captureBeyondViewport": true,
                "fromSurface": true
            }),
        )?;
        let b64 = v["data"].as_str().ok_or(tr("撮った画像がありません"))?;
        base64::Engine::decode(&base64::engine::general_purpose::STANDARD, b64).map_err(err)
    }
}

/// JS の例外から、利用者に見せる 1 行（Mermaid の構文の誤りなど）を取り出す
fn js_error(details: &serde_json::Value) -> String {
    let text = details["exception"]["description"]
        .as_str()
        .or_else(|| details["exception"]["value"].as_str())
        .or_else(|| details["text"].as_str())
        .unwrap_or(tr("JS の例外"));
    error_line(text)
}

impl Drop for Page {
    fn drop(&mut self) {
        unsafe {
            // 閉じずにプロセスを終えると、msedgewebview2.exe が残ってユーザーデータのフォルダを掴み続ける
            let _ = self.controller.Close();
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

/// 測るための記録。環境変数 JADE_WEBVIEW_TRACE にファイルの場所があるときだけ、仕事ごとの時間を足していく
/// （図を 50 個含むメモを開く時間を測るのに使う。ふだんは何もしない）
struct Trace(Option<std::fs::File>);

impl Trace {
    fn open() -> Self {
        Self(std::env::var_os("JADE_WEBVIEW_TRACE").and_then(|p| {
            std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(p)
                .ok()
        }))
    }

    fn line(&mut self, text: &str) {
        use std::io::Write;
        if let Some(f) = &mut self.0 {
            let _ = writeln!(f, "{text}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ページが返した押せる所を読む() {
        let link =
            serde_json::json!({ "x": 1.5, "y": 2, "w": 30, "h": 18, "link": r"D:\a\b.xlsx" });
        assert_eq!(
            parse_hit(&link),
            Some(Hit {
                x: 1.5,
                y: 2.,
                w: 30.,
                h: 18.,
                action: HitAction::Link(r"D:\a\b.xlsx".into())
            })
        );
        let toggle = serde_json::json!({ "x": 0, "y": 0, "w": 5, "h": 6, "details": 3 });
        assert_eq!(parse_hit(&toggle).unwrap().action, HitAction::Toggle(3));
        // 行き先も番号も無いもの・位置の欠けたものは読まない
        assert_eq!(
            parse_hit(&serde_json::json!({ "x": 0, "y": 0, "w": 5, "h": 6 })),
            None
        );
        assert_eq!(
            parse_hit(&serde_json::json!({ "x": 0, "details": 1 })),
            None
        );
    }

    #[test]
    fn js_の例外は_1_行にして_error_の頭を外す() {
        let d = serde_json::json!({
            "text": "Uncaught (in promise)",
            "exception": { "description": "Error: Parse error on line 2:\n  at foo (bar)" }
        });
        assert_eq!(js_error(&d), "Parse error on line 2:");
        let d = serde_json::json!({ "text": "Uncaught" });
        assert_eq!(js_error(&d), "Uncaught");
    }
}
