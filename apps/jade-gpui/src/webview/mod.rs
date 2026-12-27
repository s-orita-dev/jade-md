//! 図（Mermaid）・式（KaTeX）・HTML ブロックを、見えない WebView2 で描いて画像にし、編集欄に出す仕組み（W1〜W4）。
//! 図と式は SVG にして resvg で画像にし、HTML ブロックは無害化して WebView2 に置き、要素の箱を撮る。
//!
//! 使い方は 3 つだけ。
//! - `next_frame()` を、編集欄の描画の頭で 1 回呼ぶ（見えているものを先に描くための印と、通知の取りこぼしを防ぐ番号）。
//! - `lookup()` で結果を頼む。あれば `View::Ready`、無ければ `View::Pending`（裏で描く。文字のまま出しておく）。
//! - `Pending` があったら、`changed(next_frame の番号)` を待ち、解決したら描き直す。
//!
//! 結果はアプリに 1 つの表が持つ（同じ中身は、いくつの編集欄で開いても 1 回しか描かない）。
//! WebView2 は、最初の `lookup` で起こす。起こせなければ、以後の依頼はすべて `View::Failed`（文字のまま）。

#[cfg(windows)]
mod assets;
#[cfg(windows)]
mod engine;
pub mod job;
pub mod output;
mod raster;
pub mod sanitize;

use crate::i18n::tr;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};
use std::time::Duration;

use futures_channel::oneshot;
use gpui::{App, RenderImage};

use self::job::{Book, Done, Job, STORE_CAP, Seen};
pub use self::job::{Hit, HitAction, Kind, Known, Look, Scale, Source, failure_note, html_width};
use self::output::Task;
pub use self::output::{PdfLayout, Piece};
pub use self::raster::SvgPng;

/// 非 Windows には WebView2 が無い。起こそうとすると失敗にして、文字のまま出す
#[cfg(not(windows))]
mod engine {
    use std::time::Duration;

    pub struct Engine;

    impl Engine {
        pub fn start(_: &'static super::Shared) -> Result<Self, String> {
            Err(tr("WebView2 は Windows でだけ使えます").into())
        }
        pub fn wake(&self) {}
        pub fn close(&self, _: Duration) {}
    }
}

use self::engine::Engine;

/// 編集欄に返す結果
pub enum View {
    /// 描けた。`size` は CSS px（本文の倍率を掛けて出す）
    Ready {
        image: Arc<RenderImage>,
        size: (f32, f32),
        /// 上端から文字のベースラインまでの長さ（CSS px。式だけ）
        baseline: f32,
        /// 画像の上の押せる所（HTML ブロックのリンクと `<summary>`）
        hits: Arc<[Hit]>,
        /// false なら、倍率の違う画像を仮に出している（描き直しが終わったら、もう一度描いてもらう）
        exact: bool,
    },
    /// 描いている。文字のまま出す
    Pending,
    /// 描けなかった（理由は 1 行）。文字のまま出す
    Failed(String),
}

/// WebView2 のスレッドの状態
enum Slot {
    NotStarted,
    Running(Engine),
    /// 起こせなかった・終わった。二度と起こさない
    Stopped,
}

struct Inner {
    book: Book<Arc<RenderImage>>,
    /// 結果が増えるたびに 1 増える番号。`changed` の取りこぼし防止に使う
    epoch: u64,
    /// 次に結果が増えたら起こす待ち
    waiters: Vec<oneshot::Sender<()>>,
}

/// 結果の表と、描くスレッドの取っ手。編集欄（GPUI のスレッド）と WebView2 のスレッドが共有する
pub struct Shared {
    inner: Mutex<Inner>,
    engine: Mutex<Slot>,
    /// 出力（HTML・PDF・印刷）の仕事の待ち行列。図の待ち行列（`book`）とは別で、先にする
    tasks: Mutex<VecDeque<Task>>,
    /// WebView2 を起こすのにかかった時間（ミリ秒。f64 のビット）。測るためだけに持つ
    ready_ms: AtomicU64,
    /// WebView を呼んだ回数。同じ中身を描き直していないことを確かめるために持つ
    js_calls: AtomicUsize,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    // 描くスレッドが落ちても、表は読めるようにする（待ちのままになるだけ）
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Shared {
    fn new() -> Self {
        Self {
            inner: Mutex::new(Inner {
                book: Book::new(STORE_CAP),
                epoch: 0,
                waiters: Vec::new(),
            }),
            engine: Mutex::new(Slot::NotStarted),
            tasks: Mutex::new(VecDeque::new()),
            ready_ms: AtomicU64::new(0),
            js_calls: AtomicUsize::new(0),
        }
    }

    /// 描くスレッドを（まだなら）起こす。いま起こしたなら true
    fn ensure_started(&'static self) -> bool {
        let mut slot = lock(&self.engine);
        if !matches!(*slot, Slot::NotStarted) {
            return false;
        }
        match Engine::start(self) {
            Ok(engine) => {
                *slot = Slot::Running(engine);
                true
            }
            Err(why) => {
                *slot = Slot::Stopped;
                drop(slot);
                self.kill(&why);
                false
            }
        }
    }

    fn lookup(&self, source: &Source, scale: Scale) -> View {
        let (seen, woke) = lock(&self.inner).book.lookup(source, scale);
        if woke && let Slot::Running(engine) = &*lock(&self.engine) {
            engine.wake();
        }
        match seen {
            Seen::Ready {
                image,
                size,
                baseline,
                hits,
                exact,
            } => View::Ready {
                image,
                size,
                baseline,
                hits,
                exact,
            },
            Seen::Pending => View::Pending,
            Seen::Failed(why) => View::Failed(job::error_line(&why)),
        }
    }

    fn next_frame(&self) -> u64 {
        let mut inner = lock(&self.inner);
        inner.book.next_frame();
        inner.epoch
    }

    fn changed(&self, since: u64) -> oneshot::Receiver<()> {
        let (tx, rx) = oneshot::channel();
        let mut inner = lock(&self.inner);
        // 番号を取ってから待ち始めるまでの間に結果が増えていたら、待たずに解決する
        if inner.epoch > since {
            let _ = tx.send(());
        } else {
            inner.waiters.push(tx);
        }
        rx
    }

    /// 以下は、描くスレッドが呼ぶ
    fn next_job(&self) -> Option<Job> {
        lock(&self.inner).book.next_job()
    }

    fn finish(&self, job: &Job, result: Result<Done<Arc<RenderImage>>, String>) {
        let mut inner = lock(&self.inner);
        inner.book.finish(job, result);
        self.bump(inner);
    }

    fn kill(&self, why: &str) {
        // 待っている出力の仕事にも、理由を返す
        let tasks: Vec<Task> = lock(&self.tasks).drain(..).collect();
        for task in tasks {
            task.fail(why);
        }
        let mut inner = lock(&self.inner);
        inner.book.kill(why);
        self.bump(inner);
    }

    fn next_task(&self) -> Option<Task> {
        lock(&self.tasks).pop_front()
    }

    /// 出力の仕事を頼む。WebView2 が使えなければ、すぐ失敗を返す
    fn submit(&'static self, task: Task) {
        self.ensure_started();
        let slot = lock(&self.engine);
        if let Slot::Running(engine) = &*slot {
            lock(&self.tasks).push_back(task);
            engine.wake();
            return;
        }
        drop(slot);
        task.fail(tr("WebView2 を使えません"));
    }

    fn set_ready_ms(&self, ms: f64) {
        self.ready_ms.store(ms.to_bits(), Ordering::Relaxed);
    }

    fn count_js_call(&self) {
        self.js_calls.fetch_add(1, Ordering::Relaxed);
    }

    /// 番号を進めて、待っているものを全部起こす（起こす前に鍵を放す）
    fn bump(&self, mut inner: MutexGuard<'_, Inner>) {
        inner.epoch += 1;
        let waiters = std::mem::take(&mut inner.waiters);
        drop(inner);
        for w in waiters {
            let _ = w.send(());
        }
    }

    /// アプリを終えるときに、WebView2 を閉じる。以後の依頼は失敗にする
    fn shutdown(&self, timeout: Duration) {
        let slot = std::mem::replace(&mut *lock(&self.engine), Slot::Stopped);
        if let Slot::Running(engine) = slot {
            engine.close(timeout);
            self.kill(tr("終了しました"));
        }
    }
}

static SHARED: LazyLock<Shared> = LazyLock::new(Shared::new);

/// 結果を求める（編集欄の描画から呼ぶ）。あれば返し、無ければ頼む。最初の呼び出しで WebView2 を起こす
pub fn lookup(source: &Source, scale: Scale, cx: &mut App) -> View {
    // 閉じずにプロセスを終えると msedgewebview2.exe が残り、次の起動が失敗する。終了の前に閉じる
    // （GPUI は、終了の前に 100ms だけ待つ）
    start_engine(cx);
    SHARED.lookup(source, scale)
}

/// 今の状態を見るだけ（頼まない。WebView2 も起こさない）。見えていない図の行が、描くと高さ 0 になるかを決めるのに使う
pub fn known(source: &Source) -> Known {
    lock(&SHARED.inner).book.known(source)
}

/// 描けなかったものが 1 つでもあるか（job.rs の Book::any_failed）
pub fn any_failed() -> bool {
    lock(&SHARED.inner).book.any_failed()
}

/// E2E: 描き終えた（描けなかったものも含む）結果の数。図の「図を描いています…」の箱が、後から図になって伸びた回を、
///   E2E が書き換えた後の見せ方と見分けるのに使う（tools/e2e/cases/enter-keeps-scroll.test.mjs。R219）
pub fn e2e_results() -> u64 {
    lock(&SHARED.inner).epoch
}

/// 画面の描画の頭で 1 回呼ぶ。以後の `lookup` を「いま見えているもの」として先に描く。
/// 返す番号を `changed` に渡す（これ以後に結果が増えたら解決する。番号を取った後の完了も取りこぼさない）
pub fn next_frame() -> u64 {
    SHARED.next_frame()
}

/// `next_frame` の番号より後に、結果が増えたら解決する
pub fn changed(since: u64) -> oneshot::Receiver<()> {
    SHARED.changed(since)
}

/// WebView2 のスレッドを起こす（まだなら）。アプリを終えるときに閉じる印も付ける
fn start_engine(cx: &mut App) {
    if SHARED.ensure_started() {
        cx.on_app_quit(|_| async {
            SHARED.shutdown(Duration::from_millis(80));
        })
        .detach();
    }
}

/// 出力に埋め込む図と式を作る（頼んだ順に、1 つずつ成功・失敗）。待ってよいので、結果は `await` で受ける。
/// 全体が失敗するのは、WebView2 が使えないときだけ
pub fn render_pieces(
    pieces: Vec<Piece>,
    cx: &mut App,
) -> oneshot::Receiver<Result<Vec<Result<String, String>>, String>> {
    let (reply, rx) = oneshot::channel();
    if pieces.is_empty() {
        let _ = reply.send(Ok(Vec::new()));
        return rx;
    }
    start_engine(cx);
    SHARED.submit(Task::Pieces { pieces, reply });
    rx
}

/// HTML を WebView2 で開いて PDF にし、`to` へ書く
pub fn print_pdf(
    html: String,
    to: std::path::PathBuf,
    layout: PdfLayout,
    cx: &mut App,
) -> oneshot::Receiver<Result<(), String>> {
    let (reply, rx) = oneshot::channel();
    start_engine(cx);
    SHARED.submit(Task::Pdf {
        html,
        to,
        layout,
        reply,
    });
    rx
}

/// HTML を WebView2 で開いて、印刷の画面を出す
pub fn print(html: String, cx: &mut App) -> oneshot::Receiver<Result<(), String>> {
    let (reply, rx) = oneshot::channel();
    start_engine(cx);
    SHARED.submit(Task::Print { html, reply });
    rx
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIGHT: Look = Look {
        dark: false,
        fg: 0x222222,
    };

    fn src(text: &str) -> Source {
        Source::new(Kind::Mermaid, text, LIGHT)
    }

    #[test]
    fn 番号を取った後の完了も取りこぼさない() {
        let s = Shared::new();
        let one = Scale::from_factor(1.);
        s.lookup(&src("a"), one);
        let epoch = s.next_frame();
        // 番号を取った後、待ち始める前に完了した
        let job = s.next_job().unwrap();
        s.finish(&job, Err("x".into()));
        let mut rx = s.changed(epoch);
        assert_eq!(rx.try_recv(), Ok(Some(())));
    }

    #[test]
    fn 待っている間の完了で起こす() {
        let s = Shared::new();
        let one = Scale::from_factor(1.);
        s.lookup(&src("a"), one);
        s.lookup(&src("b"), one);
        let epoch = s.next_frame();
        let mut rx = s.changed(epoch);
        assert_eq!(rx.try_recv(), Ok(None));
        let job = s.next_job().unwrap();
        s.finish(&job, Err("x".into()));
        assert_eq!(rx.try_recv(), Ok(Some(())));
        // 次の番号からは、また待つ
        let epoch = s.next_frame();
        let mut rx = s.changed(epoch);
        assert_eq!(rx.try_recv(), Ok(None));
    }

    #[test]
    fn 起こせなければ待っているものを起こして失敗にする() {
        let s = Shared::new();
        let one = Scale::from_factor(1.);
        assert!(matches!(s.lookup(&src("a"), one), View::Pending));
        let mut rx = s.changed(s.next_frame());
        s.kill("WebView2 が無い");
        assert_eq!(rx.try_recv(), Ok(Some(())));
        assert!(matches!(s.lookup(&src("a"), one), View::Failed(_)));
    }

    /// 実際に WebView2 を起こして、図を SVG → 画像にする。同じ図は WebView を呼ばずに済むことと、時間を出す。
    /// `cargo test -p jade-gpui -- --ignored webview_flowchart --nocapture`
    #[cfg(windows)]
    #[test]
    #[ignore = "WebView2 を起こすので、手で動かす"]
    fn webview_flowchart_renders_and_is_cached() {
        use std::time::Instant;

        let shared: &'static Shared = &SHARED;
        let (one, two) = (Scale::from_factor(1.), Scale::from_factor(2.));
        let warm = src("flowchart LR\n  X --> Y");
        let flow = src(
            "flowchart LR\n  A[開始] --> B{判断}\n  B -->|はい| C[完了]\n  B -->|いいえ| D[やり直し]\n  D --> B",
        );
        shared.next_frame();

        // 呼び出しの待ち（Pending でなくなるまで）。描く側は別のスレッドなので、ここは短く寝て見る
        let wait = |source: &Source, scale: Scale| loop {
            match shared.lookup(source, scale) {
                View::Pending => std::thread::sleep(Duration::from_millis(1)),
                other => break other,
            }
        };
        let ready = |v: View| match v {
            View::Ready { image, size, .. } => (image, size),
            View::Failed(why) => panic!("描けませんでした: {why}"),
            View::Pending => unreachable!(),
        };

        // 1. 起こす（小さい図 1 つを頼んで、WebView2 が立ち上がるまでの時間も含めて測る）
        let t = Instant::now();
        assert!(shared.ensure_started());
        assert!(matches!(shared.lookup(&warm, one), View::Pending));
        ready(wait(&warm, one));
        let first_total = t.elapsed();
        let start_ms = f64::from_bits(shared.ready_ms.load(Ordering::Relaxed));

        // 2. 図 1 つ（WebView で SVG にして、resvg で画像にする）
        let t = Instant::now();
        assert!(matches!(shared.lookup(&flow, one), View::Pending));
        let (img1, size) = ready(wait(&flow, one));
        let render = t.elapsed();
        let calls = shared.js_calls.load(Ordering::Relaxed);
        assert_eq!(calls, 2);
        assert!(size.0 > 50. && size.1 > 20., "{size:?}");
        let px = img1.size(0);
        assert_eq!((px.width.0 as f32 / size.0).round(), 1.);

        // 3. 2 回目（同じ図。待たずに返り、WebView を呼ばない）
        let t = Instant::now();
        let (img2, _) = ready(shared.lookup(&flow, one));
        let again = t.elapsed();
        assert!(Arc::ptr_eq(&img1, &img2));
        assert!(shared.next_job().is_none());
        assert_eq!(shared.js_calls.load(Ordering::Relaxed), calls);

        // 4. 倍率が変わったとき（SVG から画像にするだけ。WebView を呼ばない）
        let t = Instant::now();
        let (near, _) = ready(shared.lookup(&flow, two));
        assert!(
            Arc::ptr_eq(&img1, &near),
            "描き直す間は近い倍率の画像を出す"
        );
        let (img3, _) = ready(wait_new(shared, &flow, two, &img1));
        let rescale = t.elapsed();
        assert_eq!(shared.js_calls.load(Ordering::Relaxed), calls);
        let px2 = img3.size(0);
        assert_eq!((px2.width.0 as f32 / size.0).round(), 2.);

        // 目で見るために、画像を PNG で残す（BGRA を RGBA に戻す）
        let dir = std::env::temp_dir();
        let mut rgba = image::RgbaImage::from_raw(
            px2.width.0 as u32,
            px2.height.0 as u32,
            img3.as_bytes(0).unwrap().to_vec(),
        )
        .unwrap();
        for p in rgba.pixels_mut() {
            p.0.swap(0, 2);
        }
        let png = dir.join("jade-webview-flowchart.png");
        rgba.save(&png).unwrap();

        // 5. 閉じる（msedgewebview2.exe を残さない）
        let t = Instant::now();
        shared.shutdown(Duration::from_secs(3));
        let closing = t.elapsed();

        println!("WebView2 を起こす（スレッド内の合計）: {start_ms:.0}ms");
        println!(
            "起こして小さい図 1 つが画像になるまで: {:.0}ms",
            first_total.as_secs_f64() * 1000.
        );
        println!(
            "図 1 つ（依頼から画像まで）: {:.1}ms（{}x{}px、CSS {:.0}x{:.0}）",
            render.as_secs_f64() * 1000.,
            px.width.0,
            px.height.0,
            size.0,
            size.1
        );
        println!(
            "2 回目（同じ図）: {:.3}ms、WebView の呼び出し 0 回",
            again.as_secs_f64() * 1000.
        );
        println!(
            "倍率 1→2 の描き直し（WebView を呼ばない）: {:.1}ms",
            rescale.as_secs_f64() * 1000.
        );
        println!("閉じる: {:.0}ms", closing.as_secs_f64() * 1000.);
        println!("画像: {}", png.display());
    }

    /// Mermaid の主な図の種類を、明るい・暗い配色で実際に描き、PNG を `%TEMP%\jade-webview-gallery\` に残す
    /// （目で見て、字が消える・黒くつぶれる・矢印が無い・はみ出す、などの崩れが無いか確かめる）。
    /// PNG は編集欄の地の色（明るい: 白、暗い: #1e1e1e）に重ねてある。壊れた図は失敗になり、理由の 1 行が出ることも確かめる。
    /// `cargo test -p jade-gpui -- --ignored webview_gallery --nocapture`
    #[cfg(windows)]
    #[test]
    #[ignore = "WebView2 を起こすので、手で動かす"]
    fn webview_gallery_renders_every_diagram_kind() {
        const KINDS: &[(&str, &str)] = &[
            (
                "flowchart",
                "graph LR\n  A[日本語のノード] --> B(丸い角)\n  B --> C{分岐}\n  C -->|一| D[結果 1]\n  C -->|二| E[結果 2]",
            ),
            (
                "sequence",
                "sequenceDiagram\n  Alice->>Bob: こんにちは\n  Bob-->>Alice: やあ",
            ),
            (
                "class",
                "classDiagram\n  class 動物 {\n    +String 名前\n    +鳴く()\n  }\n  動物 <|-- 犬\n  動物 <|-- 猫",
            ),
            (
                "state",
                "stateDiagram-v2\n  [*] --> 待機\n  待機 --> 実行中: 開始\n  実行中 --> 待機: 停止\n  実行中 --> [*]",
            ),
            (
                "gantt",
                "gantt\n  title 予定\n  dateFormat YYYY-MM-DD\n  section 設計\n  型を決める :a1, 2026-11-01, 3d\n  section 実装\n  作る :after a1, 5d",
            ),
            (
                "pie",
                "pie title 割合\n  \"図\" : 40\n  \"式\" : 35\n  \"HTML\" : 25",
            ),
            (
                "er",
                "erDiagram\n  メモ ||--o{ タグ : 持つ\n  メモ {\n    string 題\n  }",
            ),
            (
                "shapes",
                "flowchart TD\n  A[(\"円柱\")] --> B[/平行四辺形/]\n  B --> C{{六角形}}\n  C -.-> D>旗]\n  style A fill:#f9f,stroke:#333",
            ),
            ("mindmap", "mindmap\n  root((中心))\n    枝 1\n    枝 2"),
            (
                "mindmap2",
                "mindmap\n  root((Jade の機能))\n    編集\n      ライブプレビュー\n      とても長い名前のついた枝で折り返しを確かめる行です\n    図と式\n      Mermaid\n      KaTeX",
            ),
            (
                "journey",
                "journey\n  title 一日\n  section 朝\n    起きる: 3: 私\n    食べる: 5: 私, 猫",
            ),
            (
                "timeline",
                "timeline\n  title 沿革\n  2024 : 開始\n  2025 : 公開 : 改良",
            ),
            (
                "gitgraph",
                "gitGraph\n  commit\n  branch dev\n  checkout dev\n  commit\n  checkout main\n  merge dev",
            ),
            (
                "quadrant",
                "quadrantChart\n  title 優先度\n  x-axis 低 --> 高\n  y-axis 低 --> 高\n  案 A: [0.3, 0.6]\n  案 B: [0.7, 0.2]",
            ),
            (
                "wide",
                "flowchart LR\n  A1[一番目の長いラベル] --> A2[二番目の長いラベル] --> A3[三番目の長いラベル] --> A4[四番目の長いラベル] --> A5[五番目の長いラベル] --> A6[六番目の長いラベル] --> A7[七番目の長いラベル] --> A8[八番目の長いラベル]",
            ),
        ];
        // 構文の誤り（Electron 版は「図を描けませんでした: <1 行目>」を出す）
        const BROKEN: &str = "graph TD\n  A --> \n  これは壊れている ((((";

        let shared: &'static Shared = Box::leak(Box::new(Shared::new()));
        shared.next_frame();
        let one = Scale::from_factor(1.);
        let dir = std::env::temp_dir().join("jade-webview-gallery");
        std::fs::create_dir_all(&dir).unwrap();
        let wait = |source: &Source| {
            let limit = std::time::Instant::now() + Duration::from_secs(60);
            loop {
                match shared.lookup(source, one) {
                    View::Pending => {
                        assert!(std::time::Instant::now() < limit, "時間切れ");
                        std::thread::sleep(Duration::from_millis(2));
                    }
                    other => break other,
                }
            }
        };
        assert!(shared.ensure_started());

        for dark in [false, true] {
            let look = Look { dark, fg: 0 };
            let (name, bg) = if dark {
                ("dark", 0x1e)
            } else {
                ("light", 0xff)
            };
            for (kind, text) in KINDS {
                match wait(&Source::new(Kind::Mermaid, *text, look)) {
                    View::Ready { image, size, .. } => {
                        let px = image.size(0);
                        let mut rgba = image::RgbaImage::from_raw(
                            px.width.0 as u32,
                            px.height.0 as u32,
                            image.as_bytes(0).unwrap().to_vec(),
                        )
                        .unwrap();
                        // BGRA（乗算前）を、編集欄の地に重ねた RGB にする
                        for p in rgba.pixels_mut() {
                            let a = p.0[3] as u32;
                            let over = |c: u8| ((c as u32 * a + bg * (255 - a)) / 255) as u8;
                            p.0 = [over(p.0[2]), over(p.0[1]), over(p.0[0]), 255];
                        }
                        let png = dir.join(format!("{kind}-{name}.png"));
                        rgba.save(&png).unwrap();
                        println!(
                            "{kind:10} {name:5} CSS {:.0}x{:.0}  {}",
                            size.0,
                            size.1,
                            png.display()
                        );
                    }
                    View::Failed(why) => println!("{kind:10} {name:5} 失敗: {why}"),
                    View::Pending => unreachable!(),
                }
            }
        }

        match wait(&Source::new(
            Kind::Mermaid,
            BROKEN,
            Look { dark: false, fg: 0 },
        )) {
            View::Failed(why) => {
                println!("壊れた図: {}", super::failure_note(&why));
                assert!(!why.contains('\n') && !why.is_empty(), "{why:?}");
            }
            _ => panic!("壊れた図が描けてしまいました"),
        }
        // 壊れた図のあとも、次の図が描ける（エラーの絵が残って邪魔をしない）
        assert!(matches!(
            wait(&Source::new(
                Kind::Mermaid,
                "graph LR\n  P --> Q",
                Look { dark: false, fg: 0 }
            )),
            View::Ready { .. }
        ));
        shared.shutdown(Duration::from_secs(3));
    }

    /// KaTeX の主な式の種類を、明るい・暗い配色で実際に描き、PNG を `%TEMP%\jade-math-gallery\` に残す
    /// （目で見て、字が消える・重なる・色が違う・線が無い、などの崩れが無いか確かめる）。
    /// PNG は 2 倍で、編集欄の地の色（明るい: 白、暗い: #1e1e1e）に重ね、ベースライン（文の中に挟むときにそろえる線）を赤い細い線で引いてある。
    /// 1 式を描く時間も出す。
    /// `cargo test -p jade-gpui -- --ignored webview_math_gallery --nocapture`
    #[cfg(windows)]
    #[test]
    #[ignore = "WebView2 を起こすので、手で動かす"]
    fn webview_math_gallery_renders_every_kind() {
        // （名前, 式, 行の式か）
        const KINDS: &[(&str, &str, bool)] = &[
            ("frac", r"\frac{a+b}{c} + \dfrac{1}{2}", true),
            ("sqrt", r"\sqrt{x^2+y^2} + \sqrt[3]{x}", true),
            ("sum", r"\sum_{i=1}^{n} i = \frac{n(n+1)}{2}", true),
            (
                "int",
                r"\int_0^\infty e^{-x^2}\,dx = \frac{\sqrt{\pi}}{2}",
                true,
            ),
            (
                "matrix",
                r"\begin{pmatrix} a & b \\ c & d \end{pmatrix}",
                true,
            ),
            (
                "bmatrix",
                r"\begin{bmatrix} 1 & 0 \\ 0 & 1 \end{bmatrix}",
                true,
            ),
            (
                "leftright",
                r"\left( \frac{a}{b} \right)^2 \left[ \frac{\frac{a}{b}}{c} \right]",
                true,
            ),
            ("color", r"\color{red}{x} + \textcolor{blue}{y} + z", true),
            ("boxed", r"\boxed{E = mc^2}", true),
            ("text-jp", r"\text{日本語の式} = x_{\text{添字}}", true),
            (
                "greek",
                r"\alpha + \beta \le \gamma \to \infty \neq \pm\Omega",
                true,
            ),
            (
                "cases",
                r"f(x) = \begin{cases} 1 & x > 0 \\ 0 & \text{otherwise} \end{cases}",
                true,
            ),
            (
                "accents",
                r"\hat{x} + \overline{AB} + \vec{v} + \tilde{y}",
                true,
            ),
            (
                "arrow",
                r"A \xrightarrow{f} B \xleftarrow[under]{over} C",
                true,
            ),
            (
                "brace",
                r"\underbrace{a+b+c}_{3} + \overbrace{x+y}^{2}",
                true,
            ),
            (
                "fonts",
                r"\mathbf{R}, \mathcal{L}, \mathbb{N}, \mathfrak{g}, \mathsf{A}, \mathtt{x}",
                true,
            ),
            (
                "aligned",
                r"\begin{aligned} a &= b + c \\ d &= e \end{aligned}",
                true,
            ),
            ("binom", r"\binom{n}{k} = \frac{n!}{k!(n-k)!}", true),
            ("lim", r"\lim_{x \to 0} \frac{\sin x}{x} = 1", true),
            ("cancel", r"\cancel{x} + \bcancel{y} + \sout{z}", true),
            ("error", r"\frac{a", true),
            ("unknown-command", r"\unknowncmd{x} + 1", true),
            ("inline-x", r"x^2", false),
            ("inline-sum", r"\sum_{i=1}^n \frac{1}{i}", false),
            ("inline-sub", r"a_{ij}", false),
        ];
        let shared: &'static Shared = Box::leak(Box::new(Shared::new()));
        shared.next_frame();
        let two = Scale::from_factor(2.);
        let dir = std::env::temp_dir().join("jade-math-gallery");
        std::fs::create_dir_all(&dir).unwrap();
        let wait = |source: &Source| {
            let limit = std::time::Instant::now() + Duration::from_secs(60);
            loop {
                match shared.lookup(source, two) {
                    View::Pending => {
                        assert!(std::time::Instant::now() < limit, "時間切れ");
                        std::thread::sleep(Duration::from_millis(2));
                    }
                    other => break other,
                }
            }
        };
        assert!(shared.ensure_started());
        // 最初の式（WebView2 を起こす時間・KaTeX のフォントを全部読む時間を含む）
        let first = std::time::Instant::now();
        assert!(matches!(
            wait(&Source::new(
                Kind::Math { display: false },
                "x",
                Look { dark: false, fg: 0 }
            )),
            View::Ready { .. }
        ));
        println!(
            "最初の式（起動・フォントの読み込みを含む）: {:.0}ms",
            first.elapsed().as_secs_f64() * 1000.
        );
        println!(
            "WebView2 の起動: {:.0}ms",
            f64::from_bits(shared.ready_ms.load(Ordering::Relaxed))
        );

        for dark in [false, true] {
            // 編集欄の文字色と地の色（暗い: 地 #1e1e1e に明るい文字）
            let (name, bg, fg) = if dark {
                ("dark", 0x1e, 0xdddddd)
            } else {
                ("light", 0xff, 0x222222)
            };
            for (kind, tex, display) in KINDS {
                let source = Source::new(Kind::Math { display: *display }, *tex, Look { dark, fg });
                match wait(&source) {
                    View::Ready {
                        image,
                        size,
                        baseline,
                        ..
                    } => {
                        let px = image.size(0);
                        let mut rgba = image::RgbaImage::from_raw(
                            px.width.0 as u32,
                            px.height.0 as u32,
                            image.as_bytes(0).unwrap().to_vec(),
                        )
                        .unwrap();
                        // BGRA（乗算前）を、編集欄の地に重ねた RGB にする
                        for p in rgba.pixels_mut() {
                            let a = p.0[3] as u32;
                            let over = |c: u8| ((c as u32 * a + bg * (255 - a)) / 255) as u8;
                            p.0 = [over(p.0[2]), over(p.0[1]), over(p.0[0]), 255];
                        }
                        // ベースライン（赤い細い線）。画像の左 8 画素だけに引き、式に重ならないようにする
                        let y = (baseline * 2.).round() as u32;
                        for x in 0..8.min(rgba.width()) {
                            if y < rgba.height() {
                                rgba.put_pixel(x, y, image::Rgba([255, 0, 0, 255]));
                            }
                        }
                        let png = dir.join(format!("{kind}-{name}.png"));
                        rgba.save(&png).unwrap();
                        println!(
                            "{kind:16} {name:5} CSS {:.0}x{:.0} baseline {:.1}  {}",
                            size.0,
                            size.1,
                            baseline,
                            png.display()
                        );
                    }
                    View::Failed(why) => println!("{kind:16} {name:5} 失敗: {why}"),
                    View::Pending => unreachable!(),
                }
            }
        }

        // 1 式を描く時間（別々の式を 20 個。フォントは 1 つ目の式で読み込み済み）
        let look = Look {
            dark: false,
            fg: 0x222222,
        };
        let started = std::time::Instant::now();
        for i in 0..20 {
            let tex = format!(r"x_{{{i}}}^2 + \frac{{{i}}}{{y}}");
            assert!(matches!(
                wait(&Source::new(Kind::Math { display: false }, tex, look)),
                View::Ready { .. }
            ));
        }
        println!(
            "1 式（別々の 20 式の平均、2 倍）: {:.1}ms",
            started.elapsed().as_secs_f64() * 1000. / 20.
        );
        // 同じ式は WebView を呼ばない
        let calls = shared.js_calls.load(Ordering::Relaxed);
        for _ in 0..3 {
            wait(&Source::new(
                Kind::Math { display: false },
                r"x_{0}^2 + \frac{0}{y}",
                look,
            ));
        }
        assert_eq!(shared.js_calls.load(Ordering::Relaxed), calls);
        shared.shutdown(Duration::from_secs(3));
    }

    /// HTML ブロックを実際の WebView2 で撮り、PNG を `%TEMP%\jade-html-gallery\` に残す
    /// （目で見て、script が動かない・onclick が無い・style が効かない・画像とリンクが出る、などを確かめる）。
    /// PNG は 2 倍で、編集欄の地の色（明るい: 白、暗い: #1e1e1e）に重ね、押せる所（リンクは赤、`<summary>` は緑）を細い枠で示してある。
    /// 1 ブロックを撮る時間も出す。
    /// `cargo test -p jade-gpui -- --ignored webview_html_gallery --nocapture`
    #[cfg(windows)]
    #[test]
    #[ignore = "WebView2 を起こすので、手で動かす"]
    fn webview_html_gallery_renders_blocks() {
        use super::job::HitAction;

        // （名前, HTML）
        const CASES: &[(&str, &str)] = &[
            (
                "details",
                "<details><summary>クリックで開く</summary>\n<p>中身の<b>太字</b>と<a href=\"https://example.com/a\">リンク</a></p>\n</details>\n<details open><summary>最初から開いている</summary><ul><li>一つ目</li><li>二つ目</li></ul></details>",
            ),
            (
                "table",
                "<table><thead><tr><th>名前</th><th>値</th></tr></thead><tbody><tr><td>りんご</td><td>120</td></tr><tr><td>みかん</td><td>80</td></tr></tbody></table>",
            ),
            (
                "links",
                "<p>メモへ: <a href=\"other.md#見出し\">other</a>、ファイル: <a href=\"D:\\共有\\見積書.xlsx\">見積書.xlsx</a>、<a href=\"file:///D:/docs/a.pdf\">PDF</a>、<a href=\"javascript:alert(1)\">効かないリンク</a></p>",
            ),
            (
                "image",
                "<div>本文の画像: <img src=\"images/pic.png\" alt=\"図\" width=\"120\"> と、外部の画像: <img src=\"https://example.com/x.png\" alt=\"外部\"> と、alt の無い外部: <img src=\"https://example.com/y.png\"> と、無い画像: <img src=\"images/none.png\" alt=\"無い\"></div>",
            ),
            (
                "script",
                "<div><script>document.getElementById('hb').style.color = 'red'; document.body.insertAdjacentText('afterbegin', 'SCRIPT RAN')</script><b onclick=\"document.body.style.background = 'red'\" style=\"color: red; font-size: 40px; position: fixed\">style と onclick は無いはず</b><img src=\"x\" onerror=\"document.getElementById('hb').style.color = 'red'\"> <span id=\"hb\" class=\"lightbox\">id と class は無い</span><style>#hb { color: red }</style></div>",
            ),
            (
                "heading-quote",
                "<h2>見出し</h2><blockquote>引用の<code>code</code></blockquote><hr><p>段落の長い文章が折り返されることを確かめる。日本語の文章は、どこでも折り返せる。Wrapping is checked with a long English sentence as well, which should wrap at the width.</p>",
            ),
        ];
        let long_table = format!(
            "<table>{}</table>",
            (0..70)
                .map(|i| format!("<tr><td>行 {i}</td><td>値 {}</td></tr>", i * 3))
                .collect::<String>()
        );

        let root = std::env::temp_dir().join("jade-html-gallery");
        let memo = root.join("memo");
        std::fs::create_dir_all(memo.join("images")).unwrap();
        // 画像のテスト用に、グラデーションの PNG を置く
        let pic = image::RgbaImage::from_fn(240, 120, |x, y| {
            image::Rgba([(x * 255 / 240) as u8, (y * 255 / 120) as u8, 160, 255])
        });
        pic.save(memo.join("images").join("pic.png")).unwrap();
        let dir: Arc<str> = memo.to_string_lossy().as_ref().into();

        let shared: &'static Shared = Box::leak(Box::new(Shared::new()));
        shared.next_frame();
        let k: f32 = std::env::var("JADE_HTML_SCALE")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(2.);
        let two = Scale::from_factor(k);
        let wait = |source: &Source| {
            let limit = std::time::Instant::now() + Duration::from_secs(60);
            loop {
                match shared.lookup(source, two) {
                    View::Pending => {
                        assert!(std::time::Instant::now() < limit, "時間切れ");
                        std::thread::sleep(Duration::from_millis(1));
                    }
                    other => break other,
                }
            }
        };
        let source = |text: &str, flips: u32, look: Look| {
            Source::new(
                Kind::Html {
                    width: 640,
                    flips,
                    dir: dir.clone(),
                },
                text,
                look,
            )
        };
        let light = Look {
            dark: false,
            fg: 0x222222,
        };
        assert!(shared.ensure_started());
        // 最初の 1 つ（WebView2 を起こす時間を含む）
        let first = std::time::Instant::now();
        assert!(matches!(
            wait(&source("<b>x</b>", 0, light)),
            View::Ready { .. }
        ));
        println!(
            "最初の 1 つ（起動を含む）: {:.0}ms",
            first.elapsed().as_secs_f64() * 1000.
        );

        // PNG にする（BGRA・乗算前を、編集欄の地に重ねた RGB にし、押せる所に枠を引く）
        let save = |view: View, name: &str, bg: u32| -> (f32, f32, usize) {
            let View::Ready {
                image, size, hits, ..
            } = view
            else {
                panic!("{name}: 撮れませんでした");
            };
            let px = image.size(0);
            let mut rgba = image::RgbaImage::from_raw(
                px.width.0 as u32,
                px.height.0 as u32,
                image.as_bytes(0).unwrap().to_vec(),
            )
            .unwrap();
            for p in rgba.pixels_mut() {
                let a = p.0[3] as u32;
                let over = |c: u8| ((c as u32 * a + bg * (255 - a)) / 255) as u8;
                p.0 = [over(p.0[2]), over(p.0[1]), over(p.0[0]), 255];
            }
            for h in hits.iter() {
                let color = match h.action {
                    HitAction::Link(_) => image::Rgba([255, 0, 0, 255]),
                    HitAction::Toggle(_) => image::Rgba([0, 160, 0, 255]),
                };
                // 画像の画素と CSS px の比（頼んだ倍率に等しいはず）
                let k = px.width.0 as f32 / size.0;
                let (x0, y0) = ((h.x * k) as u32, (h.y * k) as u32);
                let (x1, y1) = (
                    (((h.x + h.w) * k) as u32).min(rgba.width() - 1),
                    (((h.y + h.h) * k) as u32).min(rgba.height() - 1),
                );
                for x in x0..=x1 {
                    rgba.put_pixel(x, y0, color);
                    rgba.put_pixel(x, y1, color);
                }
                for y in y0..=y1 {
                    rgba.put_pixel(x0, y, color);
                    rgba.put_pixel(x1, y, color);
                }
            }
            let png = root.join(format!("{name}.png"));
            rgba.save(&png).unwrap();
            println!(
                "{name:20} CSS {:.0}x{:.0} 押せる所 {}  {}",
                size.0,
                size.1,
                hits.len(),
                png.display()
            );
            (size.0, size.1, hits.len())
        };

        for dark in [false, true] {
            let (tag, bg, fg) = if dark {
                ("dark", 0x1e, 0xdddddd)
            } else {
                ("light", 0xff, 0x222222)
            };
            let look = Look { dark, fg };
            for (name, html) in CASES {
                save(wait(&source(html, 0, look)), &format!("{name}-{tag}"), bg);
            }
        }

        // <details>: <summary> が押せる所になり、開け閉めを逆にすると高さが変わる
        let details = CASES[0].1;
        let (_, closed_h, n) = save(wait(&source(details, 0, light)), "details-flip0", 0xff);
        assert_eq!(
            n, 2,
            "2 つの summary だけが押せる所になる（閉じたものの中のリンクは見えない）"
        );
        let (_, flipped_h, _) = save(wait(&source(details, 0b01, light)), "details-flip1", 0xff);
        assert!(
            flipped_h > closed_h,
            "1 つ目を開くと高い: {closed_h} → {flipped_h}"
        );
        let View::Ready { hits, .. } = wait(&source(details, 0, light)) else {
            unreachable!()
        };
        let toggles: Vec<u32> = hits
            .iter()
            .filter_map(|h| match h.action {
                HitAction::Toggle(n) => Some(n),
                _ => None,
            })
            .collect();
        assert_eq!(toggles, [0, 1]);
        let View::Ready { hits, .. } = wait(&source(details, 0b01, light)) else {
            unreachable!()
        };
        assert!(
            hits.iter()
                .any(|h| h.action == HitAction::Link("https://example.com/a".into())),
            "開くとリンクが押せる所になる"
        );

        // リンクの行き先は、書いてあったとおり（javascript: は href を失うので、押せる所にならない）
        let View::Ready { hits, .. } = wait(&source(CASES[2].1, 0, light)) else {
            unreachable!()
        };
        let hrefs: Vec<String> = hits
            .iter()
            .filter_map(|h| match &h.action {
                HitAction::Link(s) => Some(s.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(
            hrefs,
            [
                "other.md#見出し",
                "D:\\共有\\見積書.xlsx",
                "file:///D:/docs/a.pdf"
            ]
        );

        // 窓（1200px）より高いブロックも、切れずに撮れる
        let (_, tall, _) = save(wait(&source(&long_table, 0, light)), "tall-table", 0xff);
        assert!(tall > 1200., "{tall}");

        // 倍率が変わったら撮り直す（SVG が無いので WebView を呼ぶ）
        let calls = shared.js_calls.load(Ordering::Relaxed);
        let s = source(CASES[1].1, 0, light);
        let View::Ready { image: i2, .. } = wait(&s) else {
            unreachable!()
        };
        let three = Scale::from_factor(3.);
        let limit = std::time::Instant::now() + Duration::from_secs(30);
        let i3 = loop {
            match shared.lookup(&s, three) {
                View::Ready {
                    image, exact: true, ..
                } => break image,
                View::Failed(why) => panic!("{why}"),
                _ => {}
            }
            assert!(std::time::Instant::now() < limit, "時間切れ");
            std::thread::sleep(Duration::from_millis(1));
        };
        assert!(i3.size(0).width.0 > i2.size(0).width.0);
        assert_eq!(shared.js_calls.load(Ordering::Relaxed), calls + 1);

        // 1 ブロックを撮る時間（別々の内容を 20 個。2 倍）
        let started = std::time::Instant::now();
        for i in 0..20 {
            let text = format!("<details><summary>題 {i}</summary><p>本文 {i}</p></details>");
            assert!(matches!(wait(&source(&text, 0, light)), View::Ready { .. }));
        }
        println!(
            "1 ブロック（別々の 20 個の平均、2 倍）: {:.1}ms",
            started.elapsed().as_secs_f64() * 1000. / 20.
        );
        // 同じものは WebView を呼ばない
        let calls = shared.js_calls.load(Ordering::Relaxed);
        for _ in 0..3 {
            wait(&source(
                "<details><summary>題 3</summary><p>本文 3</p></details>",
                0,
                light,
            ));
        }
        assert_eq!(shared.js_calls.load(Ordering::Relaxed), calls);
        shared.shutdown(Duration::from_secs(3));
    }

    /// `old` とは別の画像が返るまで待つ
    #[cfg(windows)]
    fn wait_new(shared: &Shared, source: &Source, scale: Scale, old: &Arc<RenderImage>) -> View {
        let limit = std::time::Instant::now() + Duration::from_secs(30);
        loop {
            match shared.lookup(source, scale) {
                View::Ready {
                    image,
                    size,
                    baseline,
                    hits,
                    exact,
                } if !Arc::ptr_eq(&image, old) => {
                    return View::Ready {
                        image,
                        size,
                        baseline,
                        hits,
                        exact,
                    };
                }
                View::Failed(why) => panic!("描けませんでした: {why}"),
                _ => {}
            }
            assert!(std::time::Instant::now() < limit, "時間切れ");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// 受信を待つ（描く側は別のスレッドなので、短く寝て見る）
    #[cfg(windows)]
    fn block_on<T>(mut rx: oneshot::Receiver<T>) -> T {
        let limit = std::time::Instant::now() + Duration::from_secs(60);
        loop {
            if let Ok(Some(v)) = rx.try_recv() {
                return v;
            }
            assert!(std::time::Instant::now() < limit, "時間切れ");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// 出力の試しに使うメモ（日本語・タグ・リンク・文中の式・図・行の式・画像・表・コールアウト・チェックリスト）
    #[cfg(windows)]
    const EXPORT_MEMO: &str = r"# 出力の試し

日本語の本文です。#出力 のタグと [[別のメモ|リンク]] も入れます。文中の式は $e^{i\pi}+1=0$ です。

## 図

```mermaid
flowchart LR
  A[開始] --> B{判断}
  B -->|はい| C[完了]
  B -->|いいえ| D[やり直し]
  D --> B
```

## 式

$$\int_0^1 x^2\,dx = \frac{1}{3}$$

## 画像と表

![サンプル画像|240](images/sample.png)

| 項目 | 値 |
| --- | --- |
| りんご | 120 円 |
| みかん | 80 円 |

> [!TIP] ヒント
> コールアウトも出ます。

> [!NOTE]- 折りたたみ
> 紙では開いて出ます。

- [x] 済んだこと
- [ ] これから
";

    /// 図・式・画像・日本語を含むメモを、実際の WebView2 で HTML と PDF にする。
    /// 出し先は `%TEMP%\jade-export\`（out.html・out.pdf）。PDF を目で見て確かめる。
    /// `cargo test -p jade-gpui -- --ignored webview_export --nocapture`
    #[cfg(windows)]
    #[test]
    #[ignore = "WebView2 を起こすので、手で動かす"]
    fn webview_export_html_and_pdf() {
        use std::time::Instant;

        let shared: &'static Shared = &SHARED;
        let dir = std::env::temp_dir().join("jade-export");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("images")).unwrap();
        // 見て分かる画像（赤から青の横の階調）
        let img = image::RgbaImage::from_fn(240, 90, |x, _| {
            image::Rgba([(255 - x) as u8, 80, x as u8, 255])
        });
        img.save(dir.join("images").join("sample.png")).unwrap();
        let opts = |for_paper| crate::export::Options {
            title: "出力の試し",
            mask_secrets: false,
            for_paper,
            image_dirs: Some((dir.as_path(), Some(dir.as_path()))),
        };

        // 1. HTML（図と式を WebView2 で作って埋め込む）
        let t = Instant::now();
        let plan = crate::export::prepare(EXPORT_MEMO, &opts(false));
        let pieces = plan.pieces().to_vec();
        assert_eq!(pieces.len(), 3, "{pieces:?}");
        let (reply, rx) = oneshot::channel();
        assert!(shared.ensure_started());
        shared.submit(Task::Pieces { pieces, reply });
        let results = block_on(rx).expect("WebView2");
        let html_ms = t.elapsed();
        for r in &results {
            assert!(r.is_ok(), "{r:?}");
        }
        let html = plan.finish(&results);
        let html_path = dir.join("out.html");
        std::fs::write(&html_path, &html).unwrap();
        assert!(html.contains("<svg") && html.contains("<math"));
        assert!(html.contains("data:image/png;base64,"));
        assert!(html.contains("日本語の本文") && !html.contains('\u{E000}'));

        // 2. PDF（紙向けの HTML を、同じ WebView2 で開いて PrintToPdf）
        let plan = crate::export::prepare(EXPORT_MEMO, &opts(true));
        let (reply, rx) = oneshot::channel();
        shared.submit(Task::Pieces {
            pieces: plan.pieces().to_vec(),
            reply,
        });
        let results = block_on(rx).expect("WebView2");
        let paper = plan.finish(&results);
        let pdf_path = dir.join("out.pdf");
        let t = Instant::now();
        let (reply, rx) = oneshot::channel();
        shared.submit(Task::Pdf {
            html: paper,
            to: pdf_path.clone(),
            layout: PdfLayout::A4,
            reply,
        });
        block_on(rx).expect("PDF");
        let pdf_ms = t.elapsed();
        let pdf = std::fs::read(&pdf_path).unwrap();
        assert!(pdf.starts_with(b"%PDF"), "PDF ではない");
        assert!(pdf.len() > 5_000, "{} バイト", pdf.len());

        // 3. PDF を作ったあとも、編集欄の図が描ける（描画のページは、そのまま使える）
        let flow = src("flowchart LR\n  X --> Y");
        let one = Scale::from_factor(1.);
        shared.next_frame();
        assert!(matches!(shared.lookup(&flow, one), View::Pending));
        let limit = Instant::now() + Duration::from_secs(30);
        loop {
            match shared.lookup(&flow, one) {
                View::Ready { .. } => break,
                View::Failed(why) => panic!("PDF のあとに描けません: {why}"),
                View::Pending => {}
            }
            assert!(Instant::now() < limit, "時間切れ");
            std::thread::sleep(Duration::from_millis(2));
        }
        shared.shutdown(Duration::from_secs(3));

        println!(
            "HTML（組み立て、図 1・式 2 を WebView2 で作る。起こす時間を含む）: {:.0}ms",
            html_ms.as_secs_f64() * 1000.
        );
        println!(
            "PDF（文書のページを作り、HTML を開いて PrintToPdf）: {:.0}ms、{} バイト",
            pdf_ms.as_secs_f64() * 1000.,
            pdf.len()
        );
        println!("HTML: {}", html_path.display());
        println!("PDF: {}", pdf_path.display());
    }

    /// 実験: 見えない WebView2 で ShowPrintUI を呼ぶと、印刷の画面が出るか（出たウィンドウの題を並べ、閉じる）
    #[cfg(windows)]
    #[test]
    #[ignore = "WebView2 を起こすので、手で動かす"]
    fn webview_print_ui_probe() {
        use windows::Win32::Foundation::{HWND, LPARAM};
        use windows::Win32::UI::WindowsAndMessaging::*;
        use windows::core::BOOL;

        extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
            unsafe {
                let mut pid = 0u32;
                GetWindowThreadProcessId(h, Some(&mut pid));
                let mut title = [0u16; 200];
                let n = GetWindowTextW(h, &mut title) as usize;
                let mut class = [0u16; 100];
                let c = GetClassNameW(h, &mut class) as usize;
                let t = String::from_utf16_lossy(&title[..n]);
                let k = String::from_utf16_lossy(&class[..c]);
                if pid == std::process::id()
                    || k == "#32770"
                    || t.contains("印刷")
                    || t.contains("Print")
                {
                    let out = &mut *(l.0 as *mut Vec<String>);
                    out.push(
                        format!("hwnd={} ", h.0 as isize)
                            + &format!(
                                "visible={} class={} title={}",
                                IsWindowVisible(h).as_bool(),
                                String::from_utf16_lossy(&class[..c]),
                                String::from_utf16_lossy(&title[..n])
                            ),
                    );
                }
            }
            BOOL(1)
        }
        let list = || {
            let mut out: Vec<String> = Vec::new();
            unsafe {
                let _ = EnumWindows(Some(each), LPARAM(&mut out as *mut _ as isize));
            }
            out
        };

        // 実アプリでは、メニューを選んだ直後で、jade-gpui のプロセスが前面にいる（前に出す権利がある）。
        // テストにはその権利が無いので、Alt キーの合成入力で「最後の入力を受けたプロセス」になる
        #[link(name = "user32")]
        unsafe extern "system" {
            fn keybd_event(vk: u8, scan: u8, flags: u32, extra: usize);
        }
        unsafe {
            keybd_event(0x12, 0, 0, 0);
            keybd_event(0x12, 0, 2, 0);
        }

        let shared: &'static Shared = &SHARED;
        assert!(shared.ensure_started());
        let (reply, rx) = oneshot::channel();
        shared.submit(Task::Print {
            html: "<!doctype html><title>t</title><p>印刷の試し</p>".into(),
            reply,
        });
        let mut rx = rx;
        let mut dialog = false;
        for i in 0..30 {
            std::thread::sleep(Duration::from_millis(500));
            let windows = list();
            println!("--- {}ms", (i + 1) * 500);
            for w in &windows {
                println!("{w}");
            }
            dialog |= windows.iter().any(|w| w.contains("印刷"));
            if let Ok(Some(v)) = rx.try_recv() {
                println!("結果: {v:?}");
            }
            if dialog {
                break;
            }
        }
        assert!(dialog, "印刷の画面が出ませんでした");
        // 印刷の画面を閉じる（Esc と同じ。閉じるまで、描画のページの仕事は待たされる）
        let hwnd = list()
            .iter()
            .find(|w| w.contains("印刷"))
            .and_then(|w| w.strip_prefix("hwnd="))
            .and_then(|w| w.split(' ').next())
            .and_then(|n| n.parse::<isize>().ok())
            .expect("印刷の画面");
        // 印刷の画面が、他の窓の後ろではなく前面にあること
        let front_limit = std::time::Instant::now() + Duration::from_secs(5);
        while unsafe { GetForegroundWindow() }.0 as isize != hwnd
            && std::time::Instant::now() < front_limit
        {
            std::thread::sleep(Duration::from_millis(50));
        }
        let front = unsafe { GetForegroundWindow() }.0 as isize;
        println!("前面の窓: {front}（印刷の画面: {hwnd}）");
        let front_ok = front == hwnd;
        let flow = src("flowchart LR
  P --> Q");
        shared.next_frame();
        let one = Scale::from_factor(1.);
        assert!(matches!(shared.lookup(&flow, one), View::Pending));
        std::thread::sleep(Duration::from_secs(3));
        println!(
            "印刷の画面が開いて 3 秒後、図は {}",
            if matches!(shared.lookup(&flow, one), View::Ready { .. }) {
                "描けた"
            } else {
                "待たされている"
            }
        );
        unsafe {
            let _ = PostMessageW(
                Some(HWND(hwnd as *mut _)),
                WM_CLOSE,
                Default::default(),
                Default::default(),
            );
        }
        let limit = std::time::Instant::now() + Duration::from_secs(30);
        loop {
            match shared.lookup(&flow, one) {
                View::Ready { .. } => break,
                View::Failed(why) => panic!("印刷の画面を閉じても描けません: {why}"),
                View::Pending => {}
            }
            assert!(std::time::Instant::now() < limit, "時間切れ");
            std::thread::sleep(Duration::from_millis(2));
        }
        println!("印刷の画面を閉じたら、図を描けた");
        shared.shutdown(Duration::from_secs(3));
        // 閉じてから確かめる（失敗しても、印刷の画面を残さない）
        assert!(front_ok, "印刷の画面が前面になりませんでした");
    }
}
