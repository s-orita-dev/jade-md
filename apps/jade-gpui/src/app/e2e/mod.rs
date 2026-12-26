//! E2E テスト（tools/e2e）の操り手と、画面の状態の出口。
//!
//! 環境変数 `JADE_E2E` が `1` のときだけ動く。無ければ何もしない（ふつうの起動・打鍵の処理には入らない）。
//! E2E のときは、窓を出さずに起動し（ユーザーの画面・フォーカスを取らない）、標準入力から 1 行 1 つの命令（JSON）を読み、
//! キー・文字・マウスの出来事を、OS を通さずに GPUI の窓へ直に流す。結果は標準出力に `@e2e ` で始まる 1 行の JSON で返す。
//! 命令と状態は、Electron 版の E2E のファイルごとに `areas/` に分けて足す（`areas/mod.rs`）。
//!
//! 命令（`{"id": 1, "cmd": "key", ...}`。返事は `{"id": 1, "ok": true, "value": ...}` か `{"id": 1, "ok": false, "error": "..."}`）
//! - `state`: 今の状態（areas の state を合わせたもの）
//! - `frame`: 描き直しを 1 回待つ
//! - `key` {keys}: GPUI の書き方のキー（`ctrl-shift-p`。空白で区切ると続けて押す）
//! - `text` {text}: IME で確定した文字として入れる（Electron 版の insertText）
//! - `keytext` {text}: 1 字ずつキーとして押す（Electron 版の keyText）
//! - `mouse` {kind: down・up・move, x, y, button, clicks, mods}: マウスの出来事を 1 つ
//! - `click` {target か x・y, button, clicks, mods}: 動かして・押して・離す
//! - `scroll` {target か x・y, dx, dy}: 量をピクセルで渡すスクロール（タッチパッドと同じ形。論理ピクセル）
//! - `wheel` {target か x・y, notches, mods}: マウスのホイールを notches 目盛り回す（正は手前＝下へ。Windows が送るのと同じ形）
//! - `activate` {active}: 窓が active になった・外れたことにする
//! - `painted` {target か x・y・w・h}: その枠に重なる、描いた四角・文字・下線・影・パス・色つきの絵
//! - `pixels` {target か x・y・w・h}: その枠の、描いた画面の画素（表示する前の画を写し取る。{ w, h, scale, rgba: base64 }）
//! - `resize` {w, h}: 窓の中の大きさを w×h（論理ピクセル）にする（隠したまま・前に出さない。画面より大きくもできる）。
//!   中の大きさが変わるまで待ち、[幅, 高さ] を返す（Electron 版の Emulation.setDeviceMetricsOverride）
//! - `close`: 窓の × と同じく閉じる（未保存の確認・下書きの保存を通る）
//! - `timed` {inner}: inner の命令の処理の時間と、その後に描いた 1 コマの時間（アプリの中の時計。tools/perf/run.mjs）
//! - `stall` {reset}: 画面のスレッドが 1 回でふさがった時間の一番長いもの（ミリ秒。start_stall_meter）
//! - `<領域>.<名前>`: 領域ごとの命令（areas）

mod areas;

use std::cell::RefCell;
use std::io::{BufRead, Write as _};
use std::sync::OnceLock;

use futures::StreamExt as _;
use gpui::{
    AnyWindowHandle, AsyncApp, Bounds, Keystroke, Modifiers, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, PlatformInput, Point, ScrollDelta, ScrollWheelEvent, TouchPhase,
    WindowHandle, point, size,
};
use serde_json::{Value, json};

use super::*;

/// E2E テストの最中か（環境変数 `JADE_E2E` が `1` か）
pub(crate) fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("JADE_E2E").is_some_and(|v| v == "1"))
}

/// E2E で、GPU のテクスチャの 1 辺の上限を小さく見せかける（`JADE_E2E_MAX_TEXTURE_SIDE`）・それより 1 辺が大きい
/// テクスチャを作るのに失敗させる（`JADE_E2E_FAIL_TEXTURE_ABOVE`）。値は画素。上限の小さい装置（Direct3D の機能の水準
/// 10_x は 8192）と、割り当ての失敗を、この PC の GPU で起こすため（tools/e2e/cases/image-large.test.mjs）。
/// 値が 1 以上の整数でなければ Err（ケースの書き間違いで、見せかけずに通らないように）
pub(crate) fn apply_texture_env() -> Result<(), String> {
    if let Some(side) = texture_side_env("JADE_E2E_MAX_TEXTURE_SIDE")? {
        gpui::e2e_set_max_texture_side(side);
    }
    if let Some(side) = texture_side_env("JADE_E2E_FAIL_TEXTURE_ABOVE")? {
        gpui::e2e_fail_textures_above(side);
    }
    Ok(())
}

/// 環境変数 `name` の画素の値（無ければ None。1 以上の整数でなければ Err）
fn texture_side_env(name: &str) -> Result<Option<u32>, String> {
    let Some(value) = std::env::var_os(name) else {
        return Ok(None);
    };
    value
        .to_str()
        .and_then(|s| s.trim().parse::<u32>().ok())
        .filter(|&n| n > 0)
        .map(Some)
        .ok_or_else(|| format!("{name} は 1 以上の整数にします（{value:?}）"))
}

/// E2E で画面の動きを付けるか（環境変数 `JADE_E2E_MOTION` が `1`。動きを確かめるケースだけが付ける）。
/// 付けても、設定「動き」と Windows の「アニメーション効果」に従う
pub(crate) fn motion_on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("JADE_E2E_MOTION").is_some_and(|v| v == "1"))
}

/// E2E で動かしてよい APPDATA か。ユーザーの本当の APPDATA（Windows の Roaming のフォルダ）なら Err。
/// tools/e2e/lib.mjs は、ケースごとの一時フォルダを APPDATA・LOCALAPPDATA にして起動する
pub(crate) fn check_appdata() -> Result<(), String> {
    let given = std::env::var_os("APPDATA").ok_or("APPDATA がありません")?;
    #[cfg(windows)]
    {
        use windows::Win32::System::Com::CoTaskMemFree;
        use windows::Win32::UI::Shell::{
            FOLDERID_RoamingAppData, KF_FLAG_DEFAULT, SHGetKnownFolderPath,
        };
        // SAFETY: 返った文字列は読んだ後に CoTaskMemFree で返す
        let real = unsafe {
            let p = SHGetKnownFolderPath(&FOLDERID_RoamingAppData, KF_FLAG_DEFAULT, None)
                .map_err(|e| format!("ユーザーの APPDATA を調べられません: {e}"))?;
            let s = p.to_string();
            CoTaskMemFree(Some(p.0 as *const _));
            s.map_err(|e| e.to_string())?
        };
        let norm = |p: &std::path::Path| p.to_string_lossy().trim_end_matches('\\').to_lowercase();
        if norm(std::path::Path::new(&given)) == norm(std::path::Path::new(&real)) {
            return Err(format!(
                "APPDATA がユーザーのフォルダ（{real}）のままです。E2E は tools/e2e の一時フォルダで動かします"
            ));
        }
    }
    Ok(())
}

/// Windows の「一度にスクロールする行数」（読めなければ既定の 3）
fn wheel_lines() -> u32 {
    #[cfg(windows)]
    {
        use windows::Win32::UI::WindowsAndMessaging::{
            SPI_GETWHEELSCROLLLINES, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
        };
        let mut v: u32 = 3;
        // SAFETY: u32 を 1 つ書く。v はその間だけ生きる
        let ok = unsafe {
            SystemParametersInfoW(
                SPI_GETWHEELSCROLLLINES,
                0,
                Some(&mut v as *mut u32 as *mut _),
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            )
        };
        if ok.is_ok() { v } else { 3 }
    }
    #[cfg(not(windows))]
    {
        3
    }
}

/// main.rs から、窓を開いた直後に呼ぶ。命令を読む繰り返しを始める
pub(crate) fn start(window: WindowHandle<JadeApp>, cx: &mut App) {
    let any: AnyWindowHandle = window.into();
    // JadeApp を借りずに窓を触る（active になったときの動きが JadeApp を借りるため）。
    // 窓の位置と大きさは、main.rs が決めたもの（覚えた位置と大きさ。無ければ真ん中の 1280×800）を、隠したまま使う（vendor/gpui の windows/window.rs）
    let _ = cx.update_window(any, |_, window, cx| {
        // 隠した窓は active にならないが、ユーザーが使っている窓と同じに扱う（フォーカスの出来事を流すため）
        window.emulate_activation(true, cx);
    });
    // 出たお知らせを、アプリがお知らせを変えた時に覚える（描いた時でなく。Electron 版のお知らせは DOM に出た時点で数えられ、
    // 裏の処理が 1 コマより速く終わって次のお知らせに替わっても、出したことは数える。「Box.com を開いています…」など）
    if let Ok(view) = window.entity(cx) {
        let mut last: Option<String> = None;
        cx.observe(&view, move |view, cx| {
            let now = view.read(cx).notice.clone();
            if now != last {
                if let Some(text) = &now {
                    log_notice(text);
                }
                last = now;
            }
        })
        .detach();
    }
    start_stall_meter(cx);
    // 環境変数 JADE_E2E_SLOW_DISK_MS（ミリ秒。"300" か、ばらつく "0-500"）があれば、ディスクの読み書きを遅く見せかける
    // （jade_core::slow_io。R162）
    if let Some((min, max)) = std::env::var("JADE_E2E_SLOW_DISK_MS")
        .ok()
        .and_then(|v| jade_core::slow_io::parse_spec(&v))
    {
        jade_core::slow_io::set_delay_range_ms(min, max);
    }
    // JADE_E2E_SLOW_UI_STATE_MS があれば、画面の状態（ui-state.json。下書きもここに入る）を書くときだけ、遅れを別にする
    if let Some((min, max)) = std::env::var("JADE_E2E_SLOW_UI_STATE_MS")
        .ok()
        .and_then(|v| jade_core::slow_io::parse_spec(&v))
    {
        jade_core::slow_io::set_ui_state_delay_range_ms(min, max);
    }
    // JADE_E2E_SLOW_UI_STATE_RENAME_MS があれば、画面の状態の置き換え（rename）の直前に待つ
    if let Some(ms) = std::env::var("JADE_E2E_SLOW_UI_STATE_RENAME_MS")
        .ok()
        .and_then(|v| v.trim().parse().ok())
    {
        jade_core::slow_io::set_ui_state_rename_delay_ms(ms);
    }
    // JADE_E2E_EXIT_WRITE_LIMIT_MS があれば、終えるときに画面の状態を書き終えるのを待つ上限を縮める（ふだんは 60 秒）
    if let Some(ms) = std::env::var("JADE_E2E_EXIT_WRITE_LIMIT_MS")
        .ok()
        .and_then(|v| v.trim().parse().ok())
    {
        crate::ui_state::set_exit_write_limit_ms(ms);
    }
    let (tx, mut rx) = futures::channel::mpsc::unbounded::<String>();
    // 標準入力は閉じるまで止まるので、別のスレッドで読む
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines() {
            let Ok(line) = line else { break };
            if tx.unbounded_send(line).is_err() {
                break;
            }
        }
    });
    cx.spawn(async move |cx| {
        // 命令の受け付けを始めたこと（起動に失敗したとき、lib がアプリの出力として添える）
        eprintln!("E2E: 命令の受け付けを始めた");
        while let Some(line) = rx.next().await {
            let (id, reply) = match serde_json::from_str::<Value>(&line) {
                Ok(req) => {
                    let id = req.get("id").cloned().unwrap_or(Value::Null);
                    let began = std::time::Instant::now();
                    let reply = run(&req, window, any, cx).await;
                    // 1 秒を超えた命令は書き残す（返事が遅れた訳を、後から追えるように）
                    let took = began.elapsed();
                    if took > std::time::Duration::from_secs(1) {
                        let cmd = req.get("cmd").and_then(Value::as_str).unwrap_or("");
                        eprintln!("E2E: 命令 {cmd} に {} ms かかった", took.as_millis());
                    }
                    (id, reply)
                }
                Err(e) => (Value::Null, Err(format!("命令を読めません: {e}: {line}"))),
            };
            let out = match reply {
                Ok(value) => json!({ "id": id, "ok": true, "value": value }),
                Err(error) => json!({ "id": id, "ok": false, "error": error }),
            };
            let mut stdout = std::io::stdout().lock();
            // 書けないのはテストの側が閉じたときなので、終わる
            if writeln!(stdout, "@e2e {out}")
                .and_then(|_| stdout.flush())
                .is_err()
            {
                break;
            }
        }
        // 標準入力が閉じた（テストの側が終わった・落ちた）: 隠した窓のまま残らないよう、終わる。
        // 裏で書いている途中なら、書き終えてから（app/quit.rs）
        let _ = window.update(cx, |view, _, cx| view.quit_after_writes(|_, _| {}, cx));
    })
    .detach();
}

/// 止まりの計器が起きる間隔。画面のスレッドが空いていれば、この間隔（と OS のタイマーの粗さ。Windows は 1〜16ms）で起きる
const STALL_TICK: std::time::Duration = std::time::Duration::from_millis(4);

/// 止まりの計器の値（画面のスレッドだけで触る）
#[derive(Clone, Copy)]
struct StallState {
    /// 前に起きた時刻
    last: Option<std::time::Instant>,
    /// `stall` で消してからの、起きる間の一番長い空き
    max: std::time::Duration,
    /// その一番長い空きの始まりと終わり（その間の画面のスレッドの仕事を、jank の区間で出す。R162）
    window: Option<(std::time::Instant, std::time::Instant)>,
}

thread_local! {
    static STALL: std::cell::Cell<StallState> = const {
        std::cell::Cell::new(StallState { last: None, max: std::time::Duration::ZERO, window: None })
    };
}

/// 画面のスレッドが 1 回でふさがった時間の一番長いものを測る計器（`stall` 命令で読む）。
/// 画面のスレッドの上で STALL_TICK ごとに起きる仕事を回し、起きる間の空きを覚える。画面のスレッドが同期の処理
/// （ファイルの入出力・OS の呼び出し・一覧の作り直しなど）でふさがっている間は起きられないので、空きが、
/// 使う人から見て画面が固まった長さになる（描く仕事・E2E の命令の処理も含む）。
/// 画面のスレッドの仕事の区間（crate::jank）の記録も、ここで始める
fn start_stall_meter(cx: &mut App) {
    crate::jank::enable();
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(STALL_TICK).await;
            let now = std::time::Instant::now();
            STALL.with(|s| {
                let mut st = s.get();
                if let Some(last) = st.last {
                    let gap = now - last;
                    if gap > st.max {
                        st.max = gap;
                        st.window = Some((last, now));
                    }
                }
                st.last = Some(now);
                s.set(st);
            });
        }
    })
    .detach();
}

/// `stall` {reset, detail}: 前に消してからの、画面のスレッドが 1 回でふさがった時間の一番長いもの（ミリ秒）。reset が true なら、
/// 読んだ後に消す。detail が true なら { ms, spans: [[名前, 深さ, 始まり（止まりの始まりからの ms）, 長さ ms]], other_ms } を返す
/// （other_ms は、区間に入っていない時間。GPUI の組み立て・描く・送るなど、区間を付けていない仕事）
fn read_stall(reset: bool, detail: bool) -> Value {
    STALL.with(|s| {
        let st = s.get();
        if reset {
            // 消した時を起点にする（消す前の空きを、消した後の値に入れない）
            s.set(StallState {
                last: st.last.map(|_| std::time::Instant::now()),
                max: std::time::Duration::ZERO,
                window: None,
            });
        }
        let ms = st.max.as_secs_f64() * 1000.0;
        if !detail {
            return json!(ms);
        }
        let Some((from, to)) = st.window else {
            return json!({ "ms": ms, "spans": [], "other_ms": ms });
        };
        let spans = crate::jank::spans_between(from, to);
        let top: f64 = spans
            .iter()
            .filter(|x| x.depth == spans.iter().map(|y| y.depth).min().unwrap_or(0))
            .map(|x| {
                x.end
                    .min(to)
                    .duration_since(x.start.max(from))
                    .as_secs_f64()
                    * 1000.0
            })
            .sum();
        let list: Vec<Value> = spans
            .iter()
            .map(|x| {
                json!([
                    x.name,
                    x.depth,
                    (x.start.max(from).duration_since(from).as_secs_f64() * 1000.0).round(),
                    (x.end.duration_since(x.start).as_secs_f64() * 1000.0 * 10.0).round() / 10.0,
                ])
            })
            .collect();
        json!({ "ms": ms, "spans": list, "other_ms": (ms - top).max(0.0).round() })
    })
}

/// GPUI の窓の HWND（Win32 を直接呼ぶ所で使う）
#[cfg(windows)]
fn hwnd_of(window: &Window) -> Result<windows::Win32::Foundation::HWND, String> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match HasWindowHandle::window_handle(window)
        .map_err(|e| e.to_string())?
        .as_raw()
    {
        RawWindowHandle::Win32(h) => Ok(windows::Win32::Foundation::HWND(h.hwnd.get() as *mut _)),
        _ => Err("窓の HWND が取れません".into()),
    }
}

/// 窓の中の大きさを変える手順（窓の HWND・外の大きさ・中の大きさ。物理ピクセル）
struct ResizePlan {
    #[cfg(windows)]
    hwnd: isize,
    outer: (i32, i32),
    inner: (i32, i32),
}

/// 中の大きさを w×h（論理ピクセル）にするための、外の大きさを決める（窓の外枠の分を足す）
fn resize_plan(window: &Window, w: f32, h: f32) -> Result<ResizePlan, String> {
    let k = window.scale_factor();
    let inner = ((w * k).round() as i32, (h * k).round() as i32);
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::RECT;
        use windows::Win32::UI::WindowsAndMessaging::{GetClientRect, GetWindowRect};
        let hwnd = hwnd_of(window)?;
        let (mut o, mut c) = (RECT::default(), RECT::default());
        // SAFETY: 自分の窓の HWND の、外と中の枠を読むだけ
        unsafe {
            GetWindowRect(hwnd, &mut o).map_err(|e| e.to_string())?;
            GetClientRect(hwnd, &mut c).map_err(|e| e.to_string())?;
        }
        let edge = (
            (o.right - o.left) - (c.right - c.left),
            (o.bottom - o.top) - (c.bottom - c.top),
        );
        Ok(ResizePlan {
            hwnd: hwnd.0 as isize,
            outer: (inner.0 + edge.0, inner.1 + edge.1),
            inner,
        })
    }
    #[cfg(not(windows))]
    Ok(ResizePlan {
        outer: inner,
        inner,
    })
}

/// 窓の大きさを変え、中の大きさの知らせを置く（隠したまま・前に出さない）。
/// OS は画面より大きな窓を縮めるので、知らせには頼んだ中の大きさをそのまま書く（Electron 版と同じく、画面より高い中身も作れる）
fn apply_resize(plan: ResizePlan) -> Result<(), String> {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
        use windows::Win32::UI::WindowsAndMessaging::{
            PostMessageW, SIZE_RESTORED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOZORDER, SetWindowPos,
            WM_SIZE,
        };
        let hwnd = HWND(plan.hwnd as *mut _);
        // SAFETY: 自分の窓の HWND に、大きさだけを変える指定と、大きさの知らせを送る
        unsafe {
            SetWindowPos(
                hwnd,
                None,
                0,
                0,
                plan.outer.0,
                plan.outer.1,
                SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
            )
            .map_err(|e| e.to_string())?;
            let size = (plan.inner.1 << 16) | (plan.inner.0 & 0xffff);
            PostMessageW(
                Some(hwnd),
                WM_SIZE,
                WPARAM(SIZE_RESTORED as usize),
                LPARAM(size as isize),
            )
            .map_err(|e| e.to_string())?;
        }
    }
    #[cfg(not(windows))]
    let _ = plan;
    Ok(())
}

/// キーを押して離した知らせ（WM_KEYDOWN・WM_KEYUP）を、自分の窓に置く。vk は仮想キーコード、scan はスキャンコード
fn post_key(window: &Window, vk: u16, scan: u8) -> Result<(), String> {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::{LPARAM, WPARAM};
        use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_KEYDOWN, WM_KEYUP};
        let hwnd = hwnd_of(window)?;
        // 下の 16 ビットはくり返しの数（1）、その上の 8 ビットがスキャンコード。離した知らせは上の 2 ビットが立つ
        let down = 1 | (isize::from(scan) << 16);
        let up = down | (0b11 << 30);
        // SAFETY: 自分の窓の HWND に、キーの知らせを置くだけ
        unsafe {
            PostMessageW(Some(hwnd), WM_KEYDOWN, WPARAM(vk.into()), LPARAM(down))
                .and_then(|()| PostMessageW(Some(hwnd), WM_KEYUP, WPARAM(vk.into()), LPARAM(up)))
                .map_err(|e| e.to_string())?;
        }
    }
    #[cfg(not(windows))]
    let _ = (window, vk, scan);
    Ok(())
}

/// 窓の × と同じく閉じる（OS の WM_CLOSE を送るので、ユーザーが × を押したときと同じ道を通る）
fn post_close(window: &Window) -> Result<(), String> {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::{LPARAM, WPARAM};
        use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE};
        // SAFETY: 自分の窓に WM_CLOSE を置くだけ
        unsafe {
            PostMessageW(Some(hwnd_of(window)?), WM_CLOSE, WPARAM(0), LPARAM(0))
                .map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// 描き直しを 1 回待つ（待った後は、前の描画の枠・描いたものが、それまでの入力を反映している）
async fn next_frame(any: AnyWindowHandle, cx: &mut AsyncApp) -> Result<(), String> {
    frame_after(any, cx, true).await
}

/// 次のコマを 1 回待つ。`refresh` が false なら、画面の全部を描き直させず、汚れた所（notify した物）だけが描かれるのを待つ。
/// 読む前の待ち（settle）・止まり待ち（stable_center）は false にする。全部を描き直すと、ケースが消した記録（motion.clear）の後に、
/// 乗せたままの行の色の動きなどが新しく始まり、見ている物を変えてしまう
async fn frame_after(any: AnyWindowHandle, cx: &mut AsyncApp, refresh: bool) -> Result<(), String> {
    let (tx, rx) = futures::channel::oneshot::channel();
    cx.update_window(any, |_, window, _| {
        if refresh {
            window.refresh();
        }
        // 次の描画の始めに呼ばれる。受け取る側のタスクは、その描画を終えた後に動く
        window.on_next_frame(move |_, _| {
            let _ = tx.send(());
        });
    })
    .map_err(|e| e.to_string())?;
    rx.await
        .map_err(|_| "描き直しを待てませんでした".to_owned())
}

/// 描き直しが残っていれば、描き終えるまで待つ。
/// 状態はアプリの中身から作り、枠・字・画素は最後に描いた画から読むので、中身が変わった直後（ほかのアプリの書き換えなど）は、
/// 状態が画より先に進んでいる。そのまま押すと、前の画の位置を押して外れる（人は、描かれた画を見てから押す）
async fn settle(any: AnyWindowHandle, cx: &mut AsyncApp) -> Result<(), String> {
    let dirty = cx
        .update_window(any, |_, window, _| window.e2e_needs_draw())
        .map_err(|e| e.to_string())?;
    if dirty {
        // 待つのは SETTLE_WAIT まで。起動の直後など、窓がまだ描き始めていない間はコマが来ないので、待ち続けると命令の
        // 返事が止まる（重いときに、起動を待つ state が 10 秒返らなかった）。来なければ、今の画のまま読む
        let timer = cx.background_executor().timer(SETTLE_WAIT);
        let frame = std::pin::pin!(frame_after(any, cx, false));
        let timer = std::pin::pin!(timer);
        match futures::future::select(frame, timer).await {
            futures::future::Either::Left((done, _)) => done?,
            // 上限で切れた: 黙って古い画を読ませないよう、数えて（状態の settle_timeouts）、アプリの出力に書く
            futures::future::Either::Right(_) => {
                let n = SETTLE_TIMEOUTS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
                eprintln!(
                    "E2E: 読む前の描き直しの待ちが {} ms の上限で切れた（{n} 回目）。前の画のまま読む",
                    SETTLE_WAIT.as_millis()
                );
            }
        }
    }
    Ok(())
}

/// 読む前の描き直しの待ちが、上限で切れた回数（状態の settle_timeouts）
static SETTLE_TIMEOUTS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub(crate) fn settle_timeouts() -> u64 {
    SETTLE_TIMEOUTS.load(std::sync::atomic::Ordering::Relaxed)
}

/// 読む前の描き直しを待つ上限（ふだんは 1 コマ。16ms ほど）
const SETTLE_WAIT: std::time::Duration = std::time::Duration::from_millis(500);

/// 動いている物が止まったとみなす、枠が同じままのコマの数（動きの尾の、画素にそろえた止まりを越える数）
const STABLE_FRAMES: u32 = 4;

/// 押す所の名前の真ん中。動いている間（描き直しか次のコマを待ち続けている間）は、枠が続く STABLE_FRAMES コマで同じになるまで待つ
/// （Playwright の「動いていない」の待ちにあたる。人も、止まった物を押す）。動き続けて 2 秒たてば、あきらめて落とす
async fn stable_center(
    name: &str,
    any: AnyWindowHandle,
    cx: &mut AsyncApp,
) -> Result<Point<Pixels>, String> {
    let mut last = target_bounds(name)?;
    let mut same = 0;
    for _ in 0..120 {
        let moving = cx
            .update_window(any, |_, window, _| {
                window.e2e_needs_draw() || window.e2e_frame_requested()
            })
            .map_err(|e| e.to_string())?;
        if !moving {
            return Ok(last.center());
        }
        frame_after(any, cx, false).await?;
        let now = target_bounds(name)?;
        if now == last {
            // 動きの終わり（ease-out の尾）では、位置が画素にそろえられて、2 コマ続けて同じ枠になった後に、
            //   最後の 1 画素（0.8px）だけ動くことがある。続く STABLE_FRAMES コマで同じなら止まったとみなす
            //   （1 回だけで決めると、サイドバーの開く動きの最後の 1 画素手前を押していた。e2e-lib.test.mjs）
            same += 1;
            if same >= STABLE_FRAMES {
                return Ok(now.center());
            }
        } else {
            same = 0;
            last = now;
        }
    }
    Err(format!("「{name}」が動き続けて止まりません"))
}

/// 描いた画を読む命令と、押す所の名前で入力する命令（前に settle を呼ぶ）
const READS_PAINTED: [&str; 9] = [
    "state", "bounds", "elements", "painted", "pixels", "click", "mouse", "wheel", "scroll",
];

/// 1 つの命令を実行する
async fn run(
    req: &Value,
    window: WindowHandle<JadeApp>,
    any: AnyWindowHandle,
    cx: &mut AsyncApp,
) -> Result<Value, String> {
    let cmd = req.get("cmd").and_then(Value::as_str).unwrap_or("");
    let str_arg = |name: &str| req.get(name).and_then(Value::as_str).unwrap_or("");
    let dispatch = |cx: &mut AsyncApp, event: PlatformInput| {
        cx.update_window(any, |_, window, cx| {
            // マウスの出来事は、窓にマウスが乗ったものとして流す（OS なら WM_MOUSEMOVE で立つ。立てないと、リンクの小窓の
            //   見張りが「マウスが窓の外へ出た」とみなし、出てから 250ms で閉じていた。editor/assist.rs の preview_leave_watch）
            if matches!(
                event,
                PlatformInput::MouseMove(_)
                    | PlatformInput::MouseDown(_)
                    | PlatformInput::MouseUp(_)
                    | PlatformInput::ScrollWheel(_)
            ) {
                window.e2e_set_hovered(true);
            }
            window.dispatch_event(event, cx);
        })
        .map_err(|e| e.to_string())
    };
    if READS_PAINTED.contains(&cmd) {
        settle(any, cx).await?;
    }
    match cmd {
        "state" => window
            .update(cx, |app, window, cx| {
                // E2E の道具の仕事（アプリの仕事と分けて、止まりの内訳に出す）
                let _span = crate::jank::span("E2E: 状態を読む");
                app.e2e_state(window, cx)
            })
            .map_err(|e| e.to_string())?,
        "frame" => next_frame(any, cx).await.map(|_| Value::Null),
        "key" => {
            // OS（Windows）は、Shift と数字・記号のキーを「Shift を押した後の文字」で届ける（日本語の配列の Ctrl+Shift+7 は ctrl-'）。
            // アプリの割り当て（editor/mod.rs の shifted_symbol_key）と同じ、今のキー配列の写し方で、OS から届く形にしてから流す
            let mapper = cx
                .update(|cx| cx.keyboard_mapper().clone())
                .map_err(|e| e.to_string())?;
            for k in str_arg("keys").split_whitespace() {
                let ks = Keystroke::parse(k).map_err(|e| format!("キー「{k}」: {e}"))?;
                let ks = gpui::KeybindingKeystroke::new_with_mapper(ks, false, mapper.as_ref())
                    .inner()
                    .clone();
                cx.update_window(any, |_, window, cx| {
                    window.dispatch_keystroke(ks.clone(), cx)
                })
                .map_err(|e| e.to_string())?;
                // 実物と同じく、押した出来事を描いてから、離した出来事を送る（GPUI は、フォーカスのあるボタンの Enter・Space の
                //   クリックを、離した出来事で起こす。押して開いた画面に移ったフォーカスの所で離すのも、実物と同じになる）
                next_frame(any, cx).await?;
                cx.update_window(any, |_, window, cx| {
                    window.dispatch_event(
                        PlatformInput::KeyUp(gpui::KeyUpEvent { keystroke: ks }),
                        cx,
                    );
                })
                .map_err(|e| e.to_string())?;
            }
            next_frame(any, cx).await.map(|_| Value::Null)
        }
        "text" => {
            let text = str_arg("text").to_owned();
            let ok = cx
                .update_window(any, |_, window, cx| window.commit_text(&text, cx))
                .map_err(|e| e.to_string())?;
            if !ok {
                return Err("文字を入れる先（フォーカスのある編集欄）がありません".into());
            }
            next_frame(any, cx).await.map(|_| Value::Null)
        }
        "keytext" => {
            for ch in str_arg("text").chars() {
                let s = ch.to_string();
                let ks = Keystroke {
                    modifiers: Modifiers::default(),
                    key: s.clone(),
                    key_char: Some(s),
                };
                cx.update_window(any, |_, window, cx| window.dispatch_keystroke(ks, cx))
                    .map_err(|e| e.to_string())?;
            }
            next_frame(any, cx).await.map(|_| Value::Null)
        }
        "mouse" => {
            let at = point_of(req)?;
            let button = button_of(req)?;
            let modifiers = mods_of(req)?;
            let clicks = req.get("clicks").and_then(Value::as_u64).unwrap_or(1) as usize;
            let event = match str_arg("kind") {
                "down" => PlatformInput::MouseDown(MouseDownEvent {
                    button,
                    position: at,
                    modifiers,
                    click_count: clicks,
                    first_mouse: false,
                }),
                "up" => PlatformInput::MouseUp(MouseUpEvent {
                    button,
                    position: at,
                    modifiers,
                    click_count: clicks,
                }),
                "move" => PlatformInput::MouseMove(MouseMoveEvent {
                    position: at,
                    pressed_button: req.get("button").map(|_| button),
                    modifiers,
                }),
                k => {
                    return Err(format!(
                        "mouse の kind「{k}」は down・up・move のどれでもありません"
                    ));
                }
            };
            dispatch(cx, event)?;
            // refresh: false なら、画面の全部を描き直させず、汚れた所だけが描かれるのを待つ（実物のマウスと同じ。全部を描き直すと、
            //   notify を取りこぼした所まで描き直されて、見えない不具合がある。編集欄の外を押したときに補完の窓が残った R137）
            let refresh = req.get("refresh").and_then(Value::as_bool).unwrap_or(true);
            frame_after(any, cx, refresh).await.map(|_| Value::Null)
        }
        "click" => {
            let at = match req.get("target").and_then(Value::as_str) {
                Some(name) => stable_center(name, any, cx).await?,
                None => point_of(req)?,
            };
            let button = button_of(req)?;
            let modifiers = mods_of(req)?;
            let clicks = req.get("clicks").and_then(Value::as_u64).unwrap_or(1) as usize;
            dispatch(
                cx,
                PlatformInput::MouseMove(MouseMoveEvent {
                    position: at,
                    pressed_button: None,
                    modifiers,
                }),
            )?;
            // 動かした後の描画で、置いた所の hover が決まる（ふつうのマウスと同じ）
            next_frame(any, cx).await?;
            // ダブルクリックは、1 回目・2 回目を続けて送る（OS と同じく click_count を数える）。
            // 押した後と離した後に描き直しを待つ（実物も、押したときに出た物（メニューなど）を描いてから離す。離した所の当たりを実物と同じにする）
            for n in 1..=clicks {
                dispatch(
                    cx,
                    PlatformInput::MouseDown(MouseDownEvent {
                        button,
                        position: at,
                        modifiers,
                        click_count: n,
                        first_mouse: false,
                    }),
                )?;
                next_frame(any, cx).await?;
                dispatch(
                    cx,
                    PlatformInput::MouseUp(MouseUpEvent {
                        button,
                        position: at,
                        modifiers,
                        click_count: n,
                    }),
                )?;
                next_frame(any, cx).await?;
            }
            // 押した点（論理ピクセル）を返す
            Ok(json!({ "x": f32::from(at.x), "y": f32::from(at.y) }))
        }
        // マウスのホイール。Windows の WM_MOUSEWHEEL と同じく、1 目盛りを「一度にスクロールする行数」の行（Shift のときは
        // 横向き）にして送る（vendor/gpui/src/platform/windows/events.rs の handle_mouse_wheel_msg）
        "wheel" => {
            let at = match req.get("target").and_then(Value::as_str) {
                Some(name) => stable_center(name, any, cx).await?,
                None => point_of(req)?,
            };
            let modifiers = mods_of(req)?;
            let notches = req.get("notches").and_then(Value::as_f64).unwrap_or(1.) as f32;
            // lines を渡せば、OS の設定の代わりにその行数（4294967295 は「1 画面ずつ」）
            let lines = match req.get("lines").and_then(Value::as_u64) {
                Some(n) => u32::try_from(n).map_err(|e| format!("lines: {e}"))?,
                None => wheel_lines(),
            };
            dispatch(
                cx,
                PlatformInput::ScrollWheel(ScrollWheelEvent {
                    position: at,
                    // WM_MOUSEWHEEL は奥へ回すと正。手前（下へ）が正の notches と向きが逆
                    delta: ScrollDelta::from_wheel(-notches, modifiers.shift, lines),
                    modifiers,
                    touch_phase: TouchPhase::Moved,
                }),
            )?;
            next_frame(any, cx).await.map(|_| Value::Null)
        }
        "scroll" => {
            let at = match req.get("target").and_then(Value::as_str) {
                Some(name) => stable_center(name, any, cx).await?,
                None => point_of(req)?,
            };
            let num = |n: &str| req.get(n).and_then(Value::as_f64).unwrap_or(0.) as f32;
            dispatch(
                cx,
                PlatformInput::ScrollWheel(ScrollWheelEvent {
                    position: at,
                    delta: ScrollDelta::Pixels(point(px(num("dx")), px(num("dy")))),
                    modifiers: mods_of(req)?,
                    touch_phase: TouchPhase::Moved,
                }),
            )?;
            next_frame(any, cx).await.map(|_| Value::Null)
        }
        "activate" => {
            let active = req.get("active").and_then(Value::as_bool).unwrap_or(true);
            cx.update_window(any, |_, window, cx| window.emulate_activation(active, cx))
                .map_err(|e| e.to_string())?;
            next_frame(any, cx).await.map(|_| Value::Null)
        }
        "painted" => {
            let rect = match req.get("target").and_then(Value::as_str) {
                Some(name) => target_bounds(name)?,
                None => {
                    let num = |n: &str| req.get(n).and_then(Value::as_f64).unwrap_or(0.) as f32;
                    Bounds::new(
                        point(px(num("x")), px(num("y"))),
                        size(px(num("w").max(1.)), px(num("h").max(1.))),
                    )
                }
            };
            // elements: true のときは、同じ画の id の付いた要素も返す（枠に重なるもの）。要素と描いた物を別々の命令で読むと、
            //   間に次の画が来たとき、違う画どうしを比べてしまう（shape の帳面の道具立て 7、魚尾。2026-12-13）。
            //   描いた物と要素は、どちらも描き終えたときに入れ替わるので、1 つの命令の中で読めば同じ画になる
            let with_elements = req.get("elements").and_then(Value::as_bool) == Some(true);
            cx.update_window(any, |_, window, _| {
                let mut v = painted_in(window, rect);
                if with_elements {
                    v["elements"] = Value::Array(
                        gpui::painted_elements()
                            .into_iter()
                            .filter_map(|e| {
                                let vis = e.visible.filter(|v| v.intersects(&rect))?;
                                Some(json!({ "id": e.id, "path": e.path, "bounds": bounds_json(e.bounds), "visible": bounds_json(vis) }))
                            })
                            .collect(),
                    );
                }
                v
            })
            .map_err(|e| e.to_string())
        }
        "pixels" => {
            let rect = match req.get("target").and_then(Value::as_str) {
                Some(name) => target_bounds(name)?,
                None => {
                    let num = |n: &str| req.get(n).and_then(Value::as_f64).unwrap_or(0.) as f32;
                    Bounds::new(
                        point(px(num("x")), px(num("y"))),
                        size(px(num("w").max(1.)), px(num("h").max(1.))),
                    )
                }
            };
            // 次の描画で写し取るよう頼み、描き直しを起こして待つ（描き終えた後に、写しを受け取る）
            let _ = gpui::e2e_take_capture();
            gpui::e2e_request_capture();
            next_frame(any, cx).await?;
            let mut shot = gpui::e2e_take_capture();
            for _ in 0..10 {
                if shot.is_some() {
                    break;
                }
                next_frame(any, cx).await?;
                shot = gpui::e2e_take_capture();
            }
            let shot = shot.ok_or("描いた画を写し取れませんでした")?;
            let k = cx
                .update_window(any, |_, window, _| window.scale_factor())
                .map_err(|e| e.to_string())?;
            Ok(crop_pixels(&shot, rect, k))
        }
        // 押す所の枠（無ければ null）。{ bounds, visible }（論理ピクセル）
        "bounds" => {
            let name = str_arg("target");
            Ok(match name.strip_prefix('#') {
                Some(id) => find_element(id).map_or(Value::Null, |e| {
                    json!({ "bounds": bounds_json(e.bounds), "visible": e.visible.map(bounds_json) })
                }),
                None => target_bounds(name).map_or(Value::Null, |b| {
                    json!({ "bounds": bounds_json(b), "visible": bounds_json(b) })
                }),
            })
        }
        // id の付いた要素の一覧（id が prefix で始まるもの。既定はすべて）
        "elements" => {
            let prefix = str_arg("prefix");
            Ok(Value::Array(
                gpui::painted_elements()
                    .into_iter()
                    .filter(|e| e.id.starts_with(prefix))
                    .map(|e| json!({ "id": e.id, "path": e.path, "bounds": bounds_json(e.bounds), "visible": e.visible.map(bounds_json) }))
                    .collect(),
            ))
        }
        "resize" => {
            let num = |n: &str| req.get(n).and_then(Value::as_f64).map(|v| v as f32);
            let (Some(w), Some(h)) = (num("w"), num("h")) else {
                return Err("w と h が要ります".into());
            };
            // 大きさの知らせ（WM_SIZE）は、窓を借りていない間に受けないと GPUI に届かない。枠の大きさだけを借りて読み、送るのは返した後
            let plan = cx
                .update_window(any, |_, window, _| resize_plan(window, w, h))
                .map_err(|e| e.to_string())??;
            apply_resize(plan)?;
            // 描く大きさが変わるまで待つ（GPUI がメッセージの繰り返しの中で大きさの知らせを受け取ってから）
            for _ in 0..60 {
                next_frame(any, cx).await?;
                let vp = cx
                    .update_window(any, |_, window, _| window.viewport_size())
                    .map_err(|e| e.to_string())?;
                let (vw, vh) = (f32::from(vp.width), f32::from(vp.height));
                if (vw - w).abs() < 1. && (vh - h).abs() < 1. {
                    return Ok(json!([vw, vh]));
                }
            }
            Err(format!("窓の中の大きさが {w}×{h} になりません"))
        }
        "timed" => timed(req, window, any, cx).await,
        "stall" => Ok(read_stall(
            req.get("reset").and_then(Value::as_bool).unwrap_or(false),
            req.get("detail").and_then(Value::as_bool).unwrap_or(false),
        )),
        "close" => cx
            .update_window(any, |_, window, _| post_close(window))
            .map_err(|e| e.to_string())?
            .map(|_| Value::Null),
        // OS から届くのと同じキーの知らせを窓に置く（`key` は GPUI のキーを直接流すので、窓の手続きを通らない）
        "wmkey" => {
            let vk = req
                .get("vk")
                .and_then(Value::as_u64)
                .ok_or("vk が要ります")?;
            let scan = req.get("scan").and_then(Value::as_u64).unwrap_or(0);
            cx.update_window(any, |_, window, _| post_key(window, vk as u16, scan as u8))
                .map_err(|e| e.to_string())??;
            next_frame(any, cx).await.map(|_| Value::Null)
        }
        _ => match cmd.split_once('.') {
            Some((area, name)) => {
                let value = window
                    .update(cx, |app, window, cx| {
                        let _span = crate::jank::span("E2E: 領域の命令");
                        areas::command(app, area, name, req, window, cx)
                    })
                    .map_err(|e| e.to_string())??;
                // 命令で変わった画面を描いてから返す（続けて読む状態・枠が、命令の後のものになる）
                next_frame(any, cx).await?;
                Ok(value)
            }
            None => Err(format!("知らない命令: {cmd}")),
        },
    }
}

/// `timed` {inner}: inner の命令（`text`・1 つの `key`・`<領域>.<名前>`）を実行し、アプリの中の時計で、
/// 処理の時間（handle_us）と、その後に描いた 1 コマの時間（draw_us・present_us）を返す（tools/perf/run.mjs）。
/// 隠した窓は vsync ごとに描くので、外から返事までを測ると、次の vsync までの待ち（60Hz なら 0〜16ms）が混ざる。
/// 待ちを除いた、アプリが働いた時間だけを測るため。描き直しが無ければ draw_us は null
async fn timed(
    req: &Value,
    window: WindowHandle<JadeApp>,
    any: AnyWindowHandle,
    cx: &mut AsyncApp,
) -> Result<Value, String> {
    let inner = req.get("inner").ok_or("inner（測る命令）が要ります")?;
    let cmd = inner.get("cmd").and_then(Value::as_str).unwrap_or("");
    let arg = |name: &str| inner.get(name).and_then(Value::as_str).unwrap_or("");
    let mut key_up = None;
    let start = std::time::Instant::now();
    let value = match cmd {
        "text" => {
            let text = arg("text").to_owned();
            let ok = cx
                .update_window(any, |_, window, cx| window.commit_text(&text, cx))
                .map_err(|e| e.to_string())?;
            if !ok {
                return Err("文字を入れる先（フォーカスのある編集欄）がありません".into());
            }
            Value::Null
        }
        "key" => {
            let k = arg("keys");
            let mapper = cx
                .update(|cx| cx.keyboard_mapper().clone())
                .map_err(|e| e.to_string())?;
            let ks = Keystroke::parse(k).map_err(|e| format!("キー「{k}」: {e}"))?;
            let ks = gpui::KeybindingKeystroke::new_with_mapper(ks, false, mapper.as_ref())
                .inner()
                .clone();
            cx.update_window(any, |_, window, cx| {
                window.dispatch_keystroke(ks.clone(), cx)
            })
            .map_err(|e| e.to_string())?;
            key_up = Some(ks);
            Value::Null
        }
        _ => match cmd.split_once('.') {
            Some((area, name)) => window
                .update(cx, |app, window, cx| {
                    areas::command(app, area, name, inner, window, cx)
                })
                .map_err(|e| e.to_string())??,
            None => return Err(format!("timed で測れない命令: {cmd}")),
        },
    };
    let handle_us = start.elapsed().as_micros() as u64;
    let since = gpui::e2e_now_us();
    frame_after(any, cx, false).await?;
    let frame = gpui::e2e_frame_times(since).into_iter().next();
    // key は、ふだんの key の命令と同じく、描いてから離した出来事を送る
    if let Some(ks) = key_up {
        cx.update_window(any, |_, window, cx| {
            window.dispatch_event(PlatformInput::KeyUp(gpui::KeyUpEvent { keystroke: ks }), cx);
        })
        .map_err(|e| e.to_string())?;
        next_frame(any, cx).await?;
    }
    Ok(json!({
        "value": value,
        "handle_us": handle_us,
        "draw_us": frame.map(|f| f.draw_us),
        "present_us": frame.map(|f| f.present_us),
    }))
}

fn point_of(req: &Value) -> Result<Point<Pixels>, String> {
    let num = |n: &str| {
        req.get(n)
            .and_then(Value::as_f64)
            .ok_or_else(|| format!("{n} がありません"))
    };
    Ok(point(px(num("x")? as f32), px(num("y")? as f32)))
}

fn button_of(req: &Value) -> Result<MouseButton, String> {
    match req.get("button").and_then(Value::as_str).unwrap_or("left") {
        "left" => Ok(MouseButton::Left),
        "right" => Ok(MouseButton::Right),
        "middle" => Ok(MouseButton::Middle),
        b => Err(format!(
            "button「{b}」は left・right・middle のどれでもありません"
        )),
    }
}

/// `ctrl-shift` のような書き方の修飾キー
fn mods_of(req: &Value) -> Result<Modifiers, String> {
    let m = req.get("mods").and_then(Value::as_str).unwrap_or("");
    if m.is_empty() {
        return Ok(Modifiers::default());
    }
    Keystroke::parse(&format!("{m}-a"))
        .map(|k| k.modifiers)
        .map_err(|e| format!("mods「{m}」: {e}"))
}

/// 枠に重なる、前の描画で描いたもの（論理ピクセル。描いた順）
fn painted_in(window: &Window, rect: Bounds<Pixels>) -> Value {
    let b = |v: Bounds<Pixels>| {
        json!([
            f32::from(v.origin.x),
            f32::from(v.origin.y),
            f32::from(v.size.width),
            f32::from(v.size.height)
        ])
    };
    let quads: Vec<Value> = window
        .painted_quads()
        .into_iter()
        .filter(|q| q.visible.intersects(&rect))
        .map(|q| {
            json!({
                "order": q.order,
                "bounds": b(q.bounds),
                "visible": b(q.visible),
                "background": q.background.map(hex),
                "border_color": hex(q.border_color),
                "border_widths": ([q.border_widths.top, q.border_widths.right, q.border_widths.bottom, q.border_widths.left].map(f32::from)),
                "corner_radii": ([q.corner_radii.top_left, q.corner_radii.top_right, q.corner_radii.bottom_right, q.corner_radii.bottom_left].map(f32::from)),
                "border_style": q.border_style,
            })
        })
        .collect();
    let glyphs: Vec<Value> = window
        .painted_glyphs()
        .into_iter()
        .filter(|g| g.visible.intersects(&rect))
        .map(|g| {
            json!({
                "order": g.order, "bounds": b(g.bounds), "visible": b(g.visible), "color": hex(g.color),
                // 字の書体（アイコンなどの絵は null）
                "font": g.font.map(|f| json!({ "family": f.family, "weight": f.weight, "italic": f.italic, "size": f.size, "text": f.text })),
            })
        })
        .collect();
    let underlines: Vec<Value> = window
        .painted_underlines()
        .into_iter()
        .filter(|u| u.visible.intersects(&rect))
        .map(|u| json!({ "order": u.order, "visible": b(u.visible), "color": hex(u.color), "thickness": f32::from(u.thickness), "wavy": u.wavy }))
        .collect();
    let shadows: Vec<Value> = window
        .painted_shadows()
        .into_iter()
        .filter(|s| s.visible.intersects(&rect))
        .map(|s| {
            json!({
                "order": s.order, "bounds": b(s.bounds), "visible": b(s.visible), "color": hex(s.color),
                "blur_radius": f32::from(s.blur_radius),
                "corner_radii": ([s.corner_radii.top_left, s.corner_radii.top_right, s.corner_radii.bottom_right, s.corner_radii.bottom_left].map(f32::from)),
            })
        })
        .collect();
    let paths: Vec<Value> = window
        .painted_paths()
        .into_iter()
        .filter(|p| p.visible.intersects(&rect))
        .map(|p| json!({ "order": p.order, "bounds": b(p.bounds), "visible": b(p.visible), "color": p.color.map(hex) }))
        .collect();
    let images: Vec<Value> = window
        .painted_images()
        .into_iter()
        .filter(|i| i.visible.intersects(&rect))
        .map(|i| json!({ "order": i.order, "bounds": b(i.bounds), "visible": b(i.visible), "grayscale": i.grayscale, "opacity": i.opacity }))
        .collect();
    json!({ "quads": quads, "glyphs": glyphs, "underlines": underlines, "shadows": shadows, "paths": paths, "images": images })
}

/// 写し取った画から、枠（論理ピクセル）の所を切り出す。返す値: { x, y, w, h（物理ピクセル）, scale, rgba: base64 }。
/// 画素は R・G・B・A の順（写しは B・G・R・A で、A を掛け合わせ済みなので、A で割り戻す）
fn crop_pixels(shot: &gpui::Captured, rect: Bounds<Pixels>, k: f32) -> Value {
    use base64::Engine as _;
    let x0 = (f32::from(rect.origin.x) * k).floor().max(0.) as u32;
    let y0 = (f32::from(rect.origin.y) * k).floor().max(0.) as u32;
    let x1 = ((f32::from(rect.origin.x + rect.size.width) * k).ceil() as u32).min(shot.width);
    let y1 = ((f32::from(rect.origin.y + rect.size.height) * k).ceil() as u32).min(shot.height);
    let (w, h) = (x1.saturating_sub(x0), y1.saturating_sub(y0));
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for y in y0..y1 {
        for x in x0..x1 {
            let i = ((y * shot.width + x) * 4) as usize;
            let (b, g, r, a) = (
                shot.bgra[i],
                shot.bgra[i + 1],
                shot.bgra[i + 2],
                shot.bgra[i + 3],
            );
            let un = |c: u8| {
                if a == 0 {
                    0
                } else {
                    ((c as u32 * 255 + a as u32 / 2) / a as u32).min(255) as u8
                }
            };
            rgba.extend_from_slice(&[un(r), un(g), un(b), a]);
        }
    }
    json!({
        "x": x0, "y": y0, "w": w, "h": h, "scale": k,
        "rgba": base64::engine::general_purpose::STANDARD.encode(rgba),
    })
}

/// 色を `#rrggbbaa` にする（Electron 版の計算済みのスタイルと比べやすいように）
fn hex(c: gpui::Hsla) -> String {
    let r = gpui::Rgba::from(c);
    let k = |v: f32| (v.clamp(0., 1.) * 255.).round() as u8;
    format!("#{:02x}{:02x}{:02x}{:02x}", k(r.r), k(r.g), k(r.b), k(r.a))
}

thread_local! {
    /// 押せる所の名前と、前の描画での枠（ウィンドウの中の論理ピクセル）
    static TARGETS: RefCell<HashMap<String, Bounds<Pixels>>> = RefCell::default();
}

/// E2E テストのときだけ、置いた要素の枠を `name` で覚える部品を返す（親は relative にする）。
/// ふつうの起動では None（何も足さない）
pub(super) fn target(name: impl FnOnce() -> String) -> Option<AnyElement> {
    if !enabled() {
        return None;
    }
    let name = name();
    Some(
        canvas(
            move |b, _, _| TARGETS.with(|t| t.borrow_mut().insert(name.clone(), b)),
            |_, _, _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .into_any_element(),
    )
}

thread_local! {
    /// 出たお知らせ（出た順。同じ文が続けて出たときは 1 つ）
    static NOTICES: RefCell<Vec<String>> = RefCell::default();
}

/// お知らせを覚える（start の見張りが、アプリがお知らせを変えたときに呼ぶ）
fn log_notice(text: &str) {
    NOTICES.with(|n| n.borrow_mut().push(text.to_owned()));
}

/// これまでに出たお知らせ（出た順）
fn notices_json() -> Value {
    NOTICES.with(|n| json!(*n.borrow()))
}

/// アプリを描き直す前に、前の描画の枠を忘れる（閉じたメニューの項目を残さない）
pub(super) fn clear_targets() {
    if enabled() {
        TARGETS.with(|t| t.borrow_mut().clear());
    }
}

/// 押す所の枠。`#` で始まる名前は、`.id(...)` の付いた要素（`#fav-pane`。`#親/子` で親の id も見る）の見えている枠、
/// それ以外は `e2e::target` で覚えた枠
fn target_bounds(name: &str) -> Result<Bounds<Pixels>, String> {
    if let Some(id) = name.strip_prefix('#') {
        return find_element(id)
            .and_then(|e| e.visible)
            .ok_or_else(|| format!("見えている要素がありません: {name}"));
    }
    TARGETS
        .with(|t| t.borrow().get(name).copied())
        .ok_or_else(|| format!("押す所がありません: {name}"))
}

/// id（`親/子` なら親から順の id の終わりの部分）が合う要素。見えているものを先に選ぶ
fn find_element(id: &str) -> Option<gpui::PaintedElement> {
    let suffix = format!("/{id}");
    let all: Vec<_> = gpui::painted_elements()
        .into_iter()
        .filter(|e| e.id == id || e.path == id || e.path.ends_with(&suffix))
        .collect();
    all.iter()
        .find(|e| e.visible.is_some())
        .or(all.first())
        .cloned()
}

fn bounds_json(b: Bounds<Pixels>) -> Value {
    json!([
        f32::from(b.origin.x),
        f32::from(b.origin.y),
        f32::from(b.size.width),
        f32::from(b.size.height)
    ])
}

fn center_of(name: &str) -> Result<Point<Pixels>, String> {
    Ok(target_bounds(name)?.center())
}

/// 覚えている枠（名前 → [左, 上, 幅, 高さ]。論理ピクセル）
fn targets_json() -> Value {
    TARGETS.with(|t| {
        let map: serde_json::Map<String, Value> = t
            .borrow()
            .iter()
            .map(|(k, b)| {
                let v = [b.origin.x, b.origin.y, b.size.width, b.size.height].map(f32::from);
                (k.clone(), json!(v))
            })
            .collect();
        Value::Object(map)
    })
}

impl JadeApp {
    /// 今の画面の状態（領域ごとの状態を合わせたもの。core の項目は上の段に置く）
    fn e2e_state(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Result<Value, String> {
        let mut out = areas::state(self, window, cx)?;
        if let Value::Object(map) = &mut out {
            map.insert("targets".into(), targets_json());
            map.insert("notices".into(), notices_json());
            map.insert("active".into(), json!(window.is_window_active()));
        }
        Ok(out)
    }
}
