//! 予期しないエラーの記録（Electron 版の `logs\errors.log` と同じ考え方）。
//!
//! 置き場所は `%APPDATA%\jade-gpui\logs\errors.log`（1 行 1 件の JSON。Electron 版と同じ形）。メモの本文は書かない（エラーの文に
//! ファイルのパスが入ることはある）。この PC の外には送らない。
//! 記録が増えていたら、次の起動で画面下に知らせる（知らせた所までの大きさを `notified` に残す）。

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

pub fn dir() -> Option<PathBuf> {
    // 単体テストは、記録を書かない（None）。cargo test を回すたびに、テストの作り物の失敗が本物の記録に残り、
    // ユーザーが不具合として読んだ（2026-12-02）。cfg(test) は、このクレートの単体テストの全部で効く。
    // E2E は release 版の exe を別のプロセスで動かし、APPDATA を一時フォルダにしている（tools/e2e/lib.mjs）ので、ここを通る
    if cfg!(test) {
        return None;
    }
    std::env::var_os("APPDATA").map(|d| Path::new(&d).join("jade-gpui").join("logs"))
}

pub fn log_path() -> Option<PathBuf> {
    dir().map(|d| d.join("errors.log"))
}

/// 記録の 1 行。Electron 版の main/errorlog.js 30〜41 行と同じく、1 行 1 件の JSON
/// （t: 時刻（UTC の ISO の形）・version: アプリの版・source: 起きた所・kind: 種類・message: 文・stack: 呼び出しの並び（あれば））。
/// 文の改行は JSON の \n になるので、1 件は必ず 1 行に収まる
fn line(t: &str, source: &str, kind: &str, msg: &str, stack: Option<&str>) -> String {
    let message: String = msg.chars().take(MAX_MESSAGE).collect();
    let mut v = serde_json::json!({
        "t": t,
        "version": env!("CARGO_PKG_VERSION"),
        "source": source,
        "kind": kind,
        "message": message,
    });
    if let Some(stack) = stack {
        v["stack"] = stack.chars().take(MAX_STACK).collect::<String>().into();
    }
    format!("{v}\n")
}

/// 1 回の起動で記録する件数の上限と、同じ文を記録する回数の上限（Electron 版の main/errorlog.js 11〜15 行と同じ）。
/// 描くたび・入力のたびに起きるエラーが続いても、記録が膨らまないように
const MAX_PER_SESSION: usize = 100;
const MAX_SAME: u32 = 5;
/// 記録する文の長さ（文字。main/errorlog.js 14 行）
const MAX_MESSAGE: usize = 500;
/// 呼び出しの並びの長さ（文字）。Electron 版の main/errorlog.js 15 行は 2000 字だが、Rust の関数の名前は長く
/// （GPUI の型引数で 1 段 200 字ほど）、50 段を残すには足りないので広げる
const MAX_STACK: usize = 12000;
/// 先頭の仕組みの段を探す範囲（段の数）
const SKIP_SCAN: usize = 25;
/// 残す呼び出しの段の数（先頭の仕組みの段を飛ばした後の、落ちた所から）
const MAX_FRAMES: usize = 50;
/// これを超えたら errors.1.log に回し、1 世代だけ残す
const MAX_BYTES: u64 = 1024 * 1024;

/// この起動で記録したものの数え
#[derive(Default)]
struct Limiter {
    count: usize,
    same: std::collections::HashMap<String, u32>,
}

impl Limiter {
    /// この文を記録してよいか（数えも進める）
    fn admit(&mut self, msg: &str) -> bool {
        // 上限に達したら、数えの表にも足さない（違う文が来るたびに表が大きくならないように）
        if self.count >= MAX_PER_SESSION {
            return false;
        }
        let n = self.same.entry(msg.to_owned()).or_insert(0);
        *n += 1;
        if self.count >= MAX_PER_SESSION || *n > MAX_SAME {
            return false;
        }
        self.count += 1;
        true
    }
}

/// 1 行を足す（大きくなっていれば、先に errors.1.log に回す）
fn append(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(d) = path.parent() {
        fs::create_dir_all(d)?;
    }
    if fs::metadata(path).is_ok_and(|m| m.len() > MAX_BYTES) {
        fs::rename(path, path.with_file_name("errors.1.log"))?;
        // 知らせた所（大きさ）も始めからにする（残すと、新しい記録が前の大きさを超えるまで知らせなくなる）
        let _ = fs::remove_file(path.with_file_name("notified"));
    }
    let mut f = OpenOptions::new().create(true).append(true).open(path)?;
    f.write_all(text.as_bytes())
}

// テストで、記録しようとした物（種類, 文）。書く先は無いので、テストを回しているスレッドの中に溜め、
// 「この操作はエラーとして記録しない」ことを確かめるのに使う
#[cfg(test)]
thread_local! {
    static RECORDED: std::cell::RefCell<Vec<(String, String)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// このスレッドで記録しようとした物を取り出す（空にする）
#[cfg(test)]
pub fn take_recorded() -> Vec<(String, String)> {
    RECORDED.with(|r| std::mem::take(&mut *r.borrow_mut()))
}

/// エラーを記録する（書けなくても、元の処理は止めない）
pub fn record(kind: &str, msg: &str) {
    record_with_stack(kind, msg, None);
}

fn record_with_stack(kind: &str, msg: &str, stack: Option<&str>) {
    #[cfg(test)]
    RECORDED.with(|r| r.borrow_mut().push((kind.to_owned(), msg.to_owned())));
    static LIMITER: std::sync::LazyLock<std::sync::Mutex<Limiter>> =
        std::sync::LazyLock::new(Default::default);
    if !LIMITER.lock().is_ok_and(|mut l| l.admit(msg)) {
        return;
    }
    let Some(path) = log_path() else {
        return;
    };
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| crate::clock::iso_utc(d.as_millis() as f64))
        .unwrap_or_default();
    // 起きた所: スレッドの名前（画面のスレッドは main。Electron 版の source は main・renderer）
    let current = std::thread::current();
    let source = current.name().unwrap_or("thread");
    if let Err(e) = append(&path, &line(&now, source, kind, msg, stack)) {
        eprintln!("エラーを記録できませんでした: {e}（{kind}: {msg}）");
    }
}

/// 落ちたとき（panic）の内容も記録する。元の表示（標準エラー）もそのまま出す。
/// 呼び出しの並びも添える（どの操作の道で落ちたかを、次に落ちたときの 1 件で分かるように）
pub fn install_panic_hook() {
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let trace = std::backtrace::Backtrace::force_capture();
        let stack = stack_text(&format!("{trace:#}"), exe_base());
        record_with_stack("panic", &info.to_string(), Some(&stack));
        prev(info);
    }));
}

/// 呼び出しの並び（`Backtrace` の `{:#}` の文）を、記録に残す形にする。
/// - 「at ソースのパス:行」の行は落とす（ビルドした PC のパスに人の名前が入るのと、長さのため）。残るのは段の番号・番地・関数の名前
/// - 配る exe には PDB が無いので、関数の名前は `<unknown>` になる。exe の読み込み先（base）を先頭に書き、
///   番地 − base を、同じ版をビルドした PDB で引けるようにする
/// - 先頭の、呼び出しの並びを取る・panic を扱う仕組みの段（Backtrace・panic の受け止め・std::panicking など 10 段ほど）は
///   飛ばし、落ちた所から MAX_FRAMES 段を残す。名前が引けない（`<unknown>`）ときは、どれが仕組みの段か分からないので飛ばさない。
///   飛ばした数は先頭に書く（skip=）
fn stack_text(full: &str, base: Option<usize>) -> String {
    // 段ごとに分ける（段の頭「12: 」と、インライン展開の続きの名前の行）
    let mut frames: Vec<Vec<&str>> = Vec::new();
    for l in full.lines() {
        let t = l.trim_start();
        if t.is_empty() || t.starts_with("at ") {
            continue;
        }
        let head = t
            .split_once(": ")
            .is_some_and(|(n, _)| n.parse::<usize>().is_ok());
        match frames.last_mut() {
            Some(f) if !head => f.push(t),
            _ => frames.push(vec![t]),
        }
    }
    // 仕組みの段: 先頭の SKIP_SCAN 段の中で、最後にこれらの名前を含む段まで
    let machinery = |f: &Vec<&str>| {
        f.iter().any(|l| {
            [
                "std::backtrace",
                "backtrace_rs",
                "std::panicking",
                "core::panicking",
                "std::sys::backtrace",
                "errlog::install_panic_hook",
                "rust_begin_unwind",
            ]
            .iter()
            .any(|m| l.contains(m))
        })
    };
    let skip = frames
        .iter()
        .take(SKIP_SCAN)
        .rposition(machinery)
        .map_or(0, |i| i + 1);
    let mut out = base.map_or_else(|| "base=?".to_owned(), |b| format!("base={b:#x}"));
    out.push_str(&format!(" skip={skip}"));
    for f in frames.iter().skip(skip).take(MAX_FRAMES) {
        for l in f {
            out.push('\n');
            out.push_str(l);
        }
    }
    out
}

/// この exe の読み込み先の番地
#[cfg(windows)]
fn exe_base() -> Option<usize> {
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    // SAFETY: None は、この exe そのものの扱い（解放しなくてよい）を返すだけ
    unsafe { GetModuleHandleW(None) }.ok().map(|h| h.0 as usize)
}

#[cfg(not(windows))]
fn exe_base() -> Option<usize> {
    None
}

/// まだ知らせていない記録があるか（記録の大きさが、前に知らせたときより大きい）
fn has_new(len: u64, notified: u64) -> bool {
    len > notified
}

/// 起動時: まだ知らせていない記録があれば、その件数（行の数）を返し、知らせたことにする
pub fn take_unseen() -> Option<usize> {
    let path = log_path()?;
    let text = fs::read(&path).ok()?;
    let len = text.len() as u64;
    let mark = path.with_file_name("notified");
    let notified = fs::read_to_string(&mark)
        .ok()
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(0);
    if !has_new(len, notified) {
        return None;
    }
    let _ = fs::write(&mark, len.to_string());
    Some(new_lines(&text, notified))
}

/// 前に知らせた所（`notified` バイト目）より後の記録の行の数（1 件は必ずある）
fn new_lines(text: &[u8], notified: u64) -> usize {
    let from = usize::try_from(notified).unwrap_or(0).min(text.len());
    text[from..].iter().filter(|&&b| b == b'\n').count().max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_line_per_error() {
        // Electron 版の main/errorlog.js と同じ項目と並び。改行は JSON の \n にして 1 行に収める
        assert_eq!(
            line("2026-11-27T01:00:00.000Z", "main", "panic", "a\nb", None),
            format!(
                "{{\"t\":\"2026-11-27T01:00:00.000Z\",\"version\":\"{}\",\"source\":\"main\",\"kind\":\"panic\",\"message\":\"a\\nb\"}}\n",
                env!("CARGO_PKG_VERSION")
            )
        );
        // 長い文は 500 文字まで
        let long = line("t", "main", "error", &"あ".repeat(600), None);
        let v: serde_json::Value = serde_json::from_str(&long).unwrap();
        assert_eq!(v["message"].as_str().unwrap().chars().count(), 500);
    }

    #[test]
    fn panic_の記録に呼び出しの並びを添え_ソースのパスは書かない() {
        let full = "   0:     0x7ff6a0001000 - std::backtrace::Backtrace::force_capture\n                               at C:\\Users\\someone\\src\\backtrace.rs:12:5\n   1:     0x7ff6a0002000 - jade_gpui::editor::Editor::show_preview\n                               at C:\\Users\\someone\\jade-rs\\src\\editor\\assist.rs:119:5\n   2:     0x7ff6a0003000 - <unknown>\n";
        let s = stack_text(full, Some(0x7ff6a0000000));
        // 先頭の force_capture の段は仕組みの段なので飛ばす
        assert_eq!(
            s,
            "base=0x7ff6a0000000 skip=1\n1:     0x7ff6a0002000 - jade_gpui::editor::Editor::show_preview\n2:     0x7ff6a0003000 - <unknown>"
        );
        assert!(!s.contains("someone"));
        // 段の数は MAX_FRAMES まで。名前が引けなければ飛ばさない
        let many: String = (0..80)
            .map(|i| format!("  {i}: 0x1 - <unknown>\n"))
            .collect();
        let s2 = stack_text(&many, None);
        assert!(s2.starts_with("base=? skip=0\n0: "));
        assert_eq!(s2.lines().count(), 1 + MAX_FRAMES);
        // JSON の stack に入り、1 件は 1 行のまま。stack の無い記録には項目を足さない
        let l = line("t", "main", "panic", "落ちた", Some(&s));
        assert_eq!(l.matches('\n').count(), 1);
        let v: serde_json::Value = serde_json::from_str(&l).unwrap();
        assert!(v["stack"].as_str().unwrap().contains("show_preview"));
        assert!(!line("t", "main", "error", "x", None).contains("stack"));
    }

    #[test]
    fn panic_の記録は_仕組みの段を飛ばして_落ちた所から残す() {
        // 2.6.0 の自分へのリンクの panic の並び（この PC の release で取った物を縮めた）。インライン展開の段の続きの名前の行も含む
        let full = [
            "   0:     0x1 - std::backtrace_rs::backtrace::win64::trace",
            "          0x1 - std::backtrace::Backtrace::create",
            "   1:     0x2 - std::backtrace::Backtrace::force_capture",
            "   2:     0x3 - jade_gpui::errlog::install_panic_hook::{closure#0}",
            "   3:     0x4 - std::panicking::panic_with_hook",
            "   4:     0x5 - std::sys::backtrace::__rust_end_short_backtrace",
            "   5:     0x6 - core::panicking::panic_fmt",
            "   6:     0x7 - gpui::app::entity_map::double_lease_panic::<jade_gpui::editor::Editor>",
            "   7:     0x8 - <gpui::app::entity_map::EntityMap>::read::<jade_gpui::editor::Editor>",
            "   8:     0x9 - <jade_gpui::editor::Editor>::show_preview",
        ]
        .join("\n");
        let s = stack_text(&full, None);
        let kept: Vec<&str> = s.lines().collect();
        assert_eq!(kept[0], "base=? skip=6");
        assert!(kept[1].contains("double_lease_panic"), "{s}");
        assert!(kept.last().unwrap().contains("show_preview"));
        // 後ろの段に std::panicking があっても（catch_unwind の中など）、先頭の範囲の外は飛ばさない
        let late: String = (0..40)
            .map(|i| {
                format!(
                    "  {i}: 0x1 - {}\n",
                    if i == 30 {
                        "std::panicking::catch_unwind"
                    } else {
                        "app::f"
                    }
                )
            })
            .collect();
        assert!(stack_text(&late, None).starts_with("base=? skip=0\n"));
    }

    #[test]
    fn 同じエラーが続いても_記録は起動ごとに上限までにする() {
        let mut l = Limiter::default();
        let same = (0..10)
            .filter(|_| l.admit("ui-state.json に書けません"))
            .count();
        assert_eq!(same, 5);
        let mut l = Limiter::default();
        let all = (0..300).filter(|i| l.admit(&format!("文 {i}"))).count();
        assert_eq!(all, 100);
        // 上限を超えた後は、違う文が来ても数えの表を大きくしない（範囲の数が毎回違う文で、表が増え続けないように）
        assert!(
            l.same.len() <= MAX_PER_SESSION,
            "数えの表が {} 件",
            l.same.len()
        );
    }

    #[test]
    fn 記録が大きくなったら_一つ前の世代に回す() {
        let dir =
            std::env::temp_dir().join(format!("jade-gpui-errlog-rotate-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("errors.log");
        append(&path, &"x".repeat(MAX_BYTES as usize + 1)).unwrap();
        append(&path, "[a] error: 新しい\n").unwrap();
        // 中身を比べると落ちたときの出力が 1MB になるので、大きさで比べる
        assert_eq!(
            fs::metadata(&path).unwrap().len(),
            "[a] error: 新しい\n".len() as u64
        );
        assert_eq!(
            fs::metadata(dir.join("errors.1.log")).unwrap().len(),
            MAX_BYTES + 1
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    /// 本物の記録（%APPDATA%\jade-gpui\logs\errors.log）は、ユーザーが不具合の記録として読む。単体テストが書くと、
    /// cargo test を回すたびに作り物の失敗（Temp の偽のインストーラーを起こせない、など）が混ざる（2026-12-02。
    /// 11-30 から 6 回残った）。テストの間は、記録の置き場所を本物にしない
    #[test]
    fn テストでは本物の記録の場所に書かない() {
        let Some(appdata) = std::env::var_os("APPDATA") else {
            return; // 本物の置き場所が決まらない環境では、書く先も無い
        };
        let real = Path::new(&appdata).join("jade-gpui").join("logs");
        assert!(
            log_path().is_none_or(|p| !p.starts_with(&real)),
            "テストが本物の記録 {} に書く",
            real.display()
        );
    }

    #[test]
    fn new_records_only() {
        assert!(has_new(10, 0));
        assert!(!has_new(10, 10));
        // 記録を消して小さくなったときは、知らせない
        assert!(!has_new(5, 10));
    }

    #[test]
    fn counts_lines_after_notified() {
        let text = b"[a] error: x\n[b] error: y\n[c] panic: z\n";
        assert_eq!(new_lines(text, 0), 3);
        assert_eq!(new_lines(text, 13), 2);
    }
}
