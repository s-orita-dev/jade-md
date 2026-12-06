//! W0: 見えない WebView2 で Mermaid と KaTeX を描き、GPUI の窓に出す使い捨ての検証。
//!   案 A: WebView2 で SVG にする → resvg で PNG にする
//!   案 B: WebView2 に Electron 版と同じ描き方で置き、DevTools のスクリーンショットで PNG にする
//!   案 C: Rust だけで SVG にする（rustonly.rs）→ resvg で PNG にする
//! 結果の数は out/metrics.json に書く。窓は閉じるまで開いたまま（その間に measure.ps1 がメモリを測る）。

mod rustonly;
mod webview;

use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use gpui::{
    App, Application, Bounds, Context, Image, ImageFormat, SharedString, Window, WindowBounds, WindowOptions, div, img,
    prelude::*, px, rgb, size,
};
use resvg::{tiny_skia, usvg};
use serde_json::json;
use webview::{Res, WebView, ms};

/// 画像は 2 倍の解像度で作り、窓には CSS の大きさで出す
const SCALE: f32 = 2.0;
/// 温まった後の繰り返しの回数
pub const WARM_N: usize = 20;

struct Shot {
    label: String,
    png: Arc<Image>,
    w: f32,
    h: f32,
}

struct Row {
    name: String,
    shots: Vec<Shot>,
}

struct Report {
    rows: Vec<Row>,
    lines: Vec<String>,
}

#[derive(Clone, Copy)]
enum Kind {
    Mermaid,
    Math { display: bool },
}

struct Sample {
    name: &'static str,
    file: &'static str,
    kind: Kind,
}

const SAMPLES: &[Sample] = &[
    Sample { name: "Mermaid flowchart（日本語）", file: "sample-flow.mmd", kind: Kind::Mermaid },
    Sample { name: "Mermaid sequence", file: "sample-seq.mmd", kind: Kind::Mermaid },
    Sample { name: "数式 1（積分・分数・根号）", file: "sample-math.tex", kind: Kind::Math { display: true } },
    Sample { name: "数式 2（総和・行列）", file: "sample-math2.tex", kind: Kind::Math { display: true } },
];

fn main() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let out = root.join("out");
    let web = out.join("web");
    if let Err(e) = prepare_web(&root, &web) {
        eprintln!("準備に失敗: {e}");
        std::process::exit(1);
    }

    let t_process = Instant::now();
    // --no-window: 窓を出さずに測って終わる（画面を使わずに、起動の時間を何度も測るため）
    if std::env::args().any(|a| a == "--no-window") {
        match run_webview(&out, &web, t_process) {
            Ok((_report, wv)) => {
                drop(wv);
                std::process::exit(0)
            }
            Err(e) => {
                eprintln!("失敗: {e}");
                std::process::exit(1);
            }
        }
    }
    let (tx, rx) = mpsc::channel::<Res<Report>>();
    std::thread::spawn(move || {
        match run_webview(&out, &web, t_process) {
            Ok((report, wv)) => {
                let _ = tx.send(Ok(report));
                // WebView2 を生かしたまま待つ（メモリを測るため）
                let _keep = wv;
                webview::pump_forever();
            }
            Err(e) => {
                eprintln!("失敗: {e}");
                let _ = tx.send(Err(e));
            }
        }
    });

    Application::new().run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(1560.), px(1000.)), cx);
        cx.open_window(
            WindowOptions { window_bounds: Some(WindowBounds::Windowed(bounds)), ..Default::default() },
            |_, cx| {
                cx.new(|cx| {
                    // WebView2 のスレッドの結果を待つ（GPUI の描画は止めない）
                    cx.spawn(async move |this, cx| {
                        loop {
                            cx.background_executor().timer(Duration::from_millis(50)).await;
                            match rx.try_recv() {
                                Ok(r) => {
                                    let _ = this.update(cx, |v: &mut Viewer, cx| {
                                        v.result = Some(r);
                                        cx.notify();
                                    });
                                    break;
                                }
                                Err(mpsc::TryRecvError::Empty) => continue,
                                Err(_) => break,
                            }
                        }
                    })
                    .detach();
                    Viewer { result: None }
                })
            },
        )
        .unwrap();
        cx.activate(true);
    });
}

/// Electron 版の同梱物を、ページの隣へ写す。ネットからは取らない
fn prepare_web(root: &Path, web: &Path) -> Res<()> {
    let jade = PathBuf::from(std::env::var("JADE_ELECTRON_DIR").unwrap_or_else(|_| r"C:\projects\Jade".into()));
    let fonts = web.join("katex").join("fonts");
    std::fs::create_dir_all(&fonts).map_err(|e| e.to_string())?;
    let copy = |from: PathBuf, to: PathBuf| std::fs::copy(&from, &to).map(|_| ()).map_err(|e| format!("{}: {e}", from.display()));
    copy(jade.join(r"renderer\vendor\mermaid.min.js"), web.join("mermaid.min.js"))?;
    copy(jade.join(r"renderer\vendor\katex.js"), web.join("katex.js"))?;
    let kdist = jade.join(r"node_modules\katex\dist");
    copy(kdist.join("katex.min.css"), web.join(r"katex\katex.min.css"))?;
    for e in std::fs::read_dir(kdist.join("fonts")).map_err(|e| e.to_string())? {
        let p = e.map_err(|e| e.to_string())?.path();
        copy(p.clone(), fonts.join(p.file_name().unwrap()))?;
    }
    for e in std::fs::read_dir(root.join("assets")).map_err(|e| e.to_string())? {
        let p = e.map_err(|e| e.to_string())?.path();
        copy(p.clone(), web.join(p.file_name().unwrap()))?;
    }
    Ok(())
}

pub struct Stats {
    n: usize,
    min: f64,
    median: f64,
    p95: f64,
}

fn stats(mut v: Vec<f64>) -> Stats {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let at = |q: f64| v[((v.len() as f64 - 1.0) * q).round() as usize];
    Stats { n: v.len(), min: v[0], median: at(0.5), p95: at(0.95) }
}

fn stats_json(s: &Stats) -> serde_json::Value {
    json!({ "n": s.n, "min": s.min, "median": s.median, "p95": s.p95 })
}

fn fmt_stats(s: &Stats) -> String {
    format!("中央値 {:.1}ms（最小 {:.1}・p95 {:.1}・{}回）", s.median, s.min, s.p95, s.n)
}

pub fn time_n<T>(n: usize, mut f: impl FnMut() -> Res<T>) -> Res<(Stats, T)> {
    let mut v = Vec::with_capacity(n);
    let mut last = None;
    for _ in 0..n {
        let t = Instant::now();
        last = Some(f()?);
        v.push(ms(t));
    }
    Ok((stats(v), last.unwrap()))
}

/// SVG を PNG にする。返り値は (PNG, CSS の幅, CSS の高さ)
// resvg の内訳（読む・描く・PNG にする）。どこが時間を食うかを見るため
static PHASES: std::sync::Mutex<Vec<[f64; 3]>> = std::sync::Mutex::new(Vec::new());

fn take_phases() -> serde_json::Value {
    let v = std::mem::take(&mut *PHASES.lock().unwrap());
    let med = |i: usize| stats(v.iter().map(|p| p[i]).collect()).median;
    json!({ "parse_ms": med(0), "render_ms": med(1), "encode_ms": med(2) })
}

fn rasterize(svg: &str, opt: &usvg::Options) -> Res<(Vec<u8>, f32, f32)> {
    let t = Instant::now();
    let tree = usvg::Tree::from_str(svg, opt).map_err(|e| e.to_string())?;
    let parse = ms(t);
    let t = Instant::now();
    let s = tree.size();
    let (w, h) = ((s.width() * SCALE).ceil() as u32, (s.height() * SCALE).ceil() as u32);
    let mut pixmap = tiny_skia::Pixmap::new(w.max(1), h.max(1)).ok_or("pixmap を作れない")?;
    pixmap.fill(tiny_skia::Color::WHITE);
    resvg::render(&tree, tiny_skia::Transform::from_scale(SCALE, SCALE), &mut pixmap.as_mut());
    let render = ms(t);
    let t = Instant::now();
    let png = pixmap.encode_png().map_err(|e| e.to_string())?;
    PHASES.lock().unwrap().push([parse, render, ms(t)]);
    Ok((png, s.width(), s.height()))
}

fn png_size(png: &[u8]) -> (f32, f32) {
    // IHDR の幅と高さ（ビッグエンディアン）
    let w = u32::from_be_bytes(png[16..20].try_into().unwrap());
    let h = u32::from_be_bytes(png[20..24].try_into().unwrap());
    (w as f32 / SCALE, h as f32 / SCALE)
}

fn shot(label: String, png: Vec<u8>, w: f32, h: f32) -> Shot {
    Shot { label, png: Arc::new(Image::from_bytes(ImageFormat::Png, png)), w, h }
}

fn run_webview(out: &Path, web: &Path, t_process: Instant) -> Res<(Report, WebView)> {
    let mut lines = Vec::new();
    let mut metrics = serde_json::Map::new();

    // resvg のフォント（Windows のフォントと KaTeX のフォント）。一度だけ読む
    let t = Instant::now();
    let mut opt = usvg::Options::default();
    opt.fontdb_mut().load_system_fonts();
    // KaTeX の TTF は、斜体の字体も OS/2 では「標準」と名乗る（ブラウザは katex.css の @font-face で斜体と知る）。
    // そのまま読むと resvg が立体の数字に斜体の字体を選ぶので、PostScript 名から斜体を付け直して登録する
    let mut katex = usvg::fontdb::Database::new();
    katex.load_fonts_dir(web.join(r"katex\fonts"));
    for f in katex.faces() {
        let mut f = f.clone();
        if f.post_script_name.contains("Italic") {
            f.style = usvg::fontdb::Style::Italic;
        }
        opt.fontdb_mut().push_face_info(f);
    }
    let fontdb_ms = ms(t);

    let since_process = t_process.elapsed().as_secs_f64() * 1000.0;
    let t_start = Instant::now();
    let (wv, st) = WebView::start(&out.join("wvdata"), web)?;
    let startup_ms = ms(t_start);
    lines.push(format!(
        "WebView2 を起こす: 合計 {startup_ms:.0}ms（環境 {:.0} + コントローラー {:.0} + ページ {:.0} + JS とフォントの読み込み {:.0}）。版 {}",
        st.env_ms, st.controller_ms, st.navigate_ms, st.ready_ms, st.versions
    ));
    metrics.insert(
        "startup".into(),
        json!({ "total_ms": startup_ms, "env_ms": st.env_ms, "controller_ms": st.controller_ms,
                "navigate_ms": st.navigate_ms, "ready_ms": st.ready_ms, "versions": st.versions,
                "browser_pid": st.browser_pid, "process_to_start_ms": since_process }),
    );
    metrics.insert("fontdb_ms".into(), json!(fontdb_ms));

    // DevTools を 1 往復するだけの時間（呼び出しの下限）
    let (noop, _) = time_n(WARM_N, || wv.eval("1"))?;
    lines.push(format!("JS を 1 回呼ぶだけ: {}。resvg のフォントを読む: {fontdb_ms:.0}ms", fmt_stats(&noop)));
    metrics.insert("cdp_noop".into(), stats_json(&noop));

    // スクリーンショットの背景を透明でなく白にそろえる
    wv.cdp("Emulation.setDefaultBackgroundColorOverride", &json!({ "color": { "r": 255, "g": 255, "b": 255, "a": 1 } }))?;

    let mut rows = Vec::new();
    let mut per_sample = Vec::new();
    for s in SAMPLES {
        let src = std::fs::read_to_string(web.join(s.file)).map_err(|e| e.to_string())?;
        let js_src = serde_json::to_string(&src).unwrap();
        let stem = s.file.trim_end_matches(".mmd").trim_end_matches(".tex");
        let mut shots = Vec::new();
        let mut m = serde_json::Map::new();

        // 案 A
        let expr_a = match s.kind {
            Kind::Mermaid => format!("mermaidSvg({js_src})"),
            Kind::Math { display } => format!("mathSvg({js_src}, {display})"),
        };
        let t = Instant::now();
        let svg = wv.eval(&expr_a)?;
        let cold = ms(t);
        let (warm, _) = time_n(WARM_N, || wv.eval(&expr_a))?;
        PHASES.lock().unwrap().clear();
        let (ras, (png, w, h)) = time_n(WARM_N, || rasterize(&svg, &opt))?;
        let phases = take_phases();
        std::fs::write(out.join(format!("{stem}-a.svg")), &svg).map_err(|e| e.to_string())?;
        std::fs::write(out.join(format!("{stem}-a.png")), &png).map_err(|e| e.to_string())?;
        lines.push(format!(
            "[A] {}: 初回 {cold:.0}ms / SVG にする {} / resvg {}（内訳の中央値: 読む {:.1}・描く {:.1}・PNG {:.1}）",
            s.name,
            fmt_stats(&warm),
            fmt_stats(&ras),
            phases["parse_ms"].as_f64().unwrap_or(0.0),
            phases["render_ms"].as_f64().unwrap_or(0.0),
            phases["encode_ms"].as_f64().unwrap_or(0.0)
        ));
        m.insert("a".into(), json!({ "cold_ms": cold, "warm": stats_json(&warm), "resvg": stats_json(&ras), "resvg_phases": phases, "svg_bytes": svg.len() }));
        shots.push(shot("A: WebView2 → SVG → resvg".into(), png, w, h));

        // 案 B
        let expr_b = match s.kind {
            Kind::Mermaid => format!("placeMermaid({js_src}).then(JSON.stringify)"),
            Kind::Math { display } => format!("JSON.stringify(placeMath({js_src}, {display}))"),
        };
        let (bstats, png) = time_n(WARM_N.min(10), || {
            let b: serde_json::Value = serde_json::from_str(&wv.eval(&expr_b)?).map_err(|e| e.to_string())?;
            let f = |k: &str| b[k].as_f64().unwrap_or(0.0);
            wv.screenshot(f("x"), f("y"), f("width"), f("height"), SCALE as f64).map_err(|e| format!("screenshot: {e}"))
        })?;
        std::fs::write(out.join(format!("{stem}-b.png")), &png).map_err(|e| e.to_string())?;
        let (w, h) = png_size(&png);
        lines.push(format!("[B] {}: 置いて撮る {}", s.name, fmt_stats(&bstats)));
        m.insert("b".into(), json!({ "warm": stats_json(&bstats) }));
        shots.push(shot("B: WebView2 のスクリーンショット".into(), png, w, h));

        // 案 C
        for c in rustonly::render(s.kind, &src) {
            match c.result {
                Ok((svg, st)) => match rasterize(&svg, &opt) {
                    Ok((png, w, h)) => {
                        std::fs::write(out.join(format!("{stem}-c-{}.svg", c.id)), &svg).map_err(|e| e.to_string())?;
                        std::fs::write(out.join(format!("{stem}-c-{}.png", c.id)), &png).map_err(|e| e.to_string())?;
                        lines.push(format!("[C:{}] {}: SVG にする {}", c.id, s.name, fmt_stats(&st)));
                        m.insert(format!("c_{}", c.id), json!({ "warm": stats_json(&st), "svg_bytes": svg.len() }));
                        shots.push(shot(format!("C: {}", c.label), png, w, h));
                    }
                    Err(e) => lines.push(format!("[C:{}] {}: resvg で失敗 {e}", c.id, s.name)),
                },
                Err(e) => {
                    lines.push(format!("[C:{}] {}: 失敗 {e}", c.id, s.name));
                    m.insert(format!("c_{}", c.id), json!({ "error": e }));
                }
            }
        }

        per_sample.push(json!({ "name": s.name, "file": s.file, "results": m }));
        rows.push(Row { name: s.name.into(), shots });
    }
    metrics.insert("samples".into(), json!(per_sample));

    // PDF（Electron 版と同じ描き方のページを印刷する）
    let t = Instant::now();
    wv.navigate("https://spike.example/pdf.html")?;
    wv.eval("new Promise(r => { const f = () => window.pdfReady ? r('ok') : setTimeout(f, 10); f(); })")?;
    let pdf_load = ms(t);
    let pdf = out.join("sample.pdf");
    let t = Instant::now();
    wv.print_pdf(&pdf)?;
    let pdf_ms = ms(t);
    let pdf_bytes = std::fs::metadata(&pdf).map(|m| m.len()).unwrap_or(0);
    lines.push(format!("PDF: ページを読んで描く {pdf_load:.0}ms + PrintToPdf {pdf_ms:.0}ms → {} ({pdf_bytes} バイト)", pdf.display()));
    metrics.insert("pdf".into(), json!({ "load_ms": pdf_load, "print_ms": pdf_ms, "bytes": pdf_bytes }));
    // 後で図を描くときに備えて、描画のページへ戻しておく
    wv.navigate("https://spike.example/page.html")?;
    wv.eval("spikeReady().then(() => 'ok')")?;

    metrics.insert("done_at_ms_since_process".into(), json!(t_process.elapsed().as_secs_f64() * 1000.0));
    let mj = serde_json::Value::Object(metrics);
    std::fs::write(out.join("metrics.json"), serde_json::to_string_pretty(&mj).unwrap()).map_err(|e| e.to_string())?;
    for l in &lines {
        println!("{l}");
    }
    Ok((Report { rows, lines }, wv))
}

struct Viewer {
    result: Option<Res<Report>>,
}

impl Render for Viewer {
    fn render(&mut self, _: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let body = match &self.result {
            None => div().child("WebView2 で描いています…"),
            Some(Err(e)) => div().text_color(rgb(0xb00020)).child(SharedString::from(format!("失敗: {e}"))),
            Some(Ok(r)) => div()
                .flex()
                .flex_col()
                .gap_3()
                .children(r.rows.iter().map(|row| {
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(div().text_size(px(15.)).font_weight(gpui::FontWeight::BOLD).child(SharedString::from(row.name.clone())))
                        .child(div().flex().flex_row().gap_4().items_start().children(row.shots.iter().map(|s| {
                            div()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(div().text_size(px(12.)).text_color(rgb(0x555555)).child(SharedString::from(s.label.clone())))
                                .child(
                                    div()
                                        .border_1()
                                        .border_color(rgb(0xdddddd))
                                        .child({
                                            // 360×200 の枠に収まるよう縮める（原寸より大きくはしない）
                                            let k = (360. / s.w).min(200. / s.h).min(1.);
                                            img(s.png.clone()).w(px(s.w * k)).h(px(s.h * k))
                                        }),
                                )
                        })))
                }))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .text_size(px(11.))
                        .text_color(rgb(0x333333))
                        .children(r.lines.iter().map(|l| div().child(SharedString::from(l.clone())))),
                ),
        };
        div().size_full().bg(rgb(0xffffff)).p_4().id("scroll").overflow_y_scroll().child(body)
    }
}
