//! Jade の Vault を GPUI で閲覧・検索するアプリ（段階3）。
//!
//! ```powershell
//! cargo run --release -p jade-gpui                    # Electron 版 Jade が開いているフォルダを開く
//! cargo run --release -p jade-gpui -- D:\Vault D:\Work # フォルダを指定して開く
//! ```
//!
//! 閲覧専用。ファイルには書き込まない。

// release 版は GUI のアプリにする。コンソールのアプリのままだと、エクスプローラーなどから起動するたびに
// OS がコンソールの窓を用意し、main に入るまでに約 180 ms かかって、その窓も出ていた（docs/PERF.md の R25）。
// debug 版は、開発中に eprintln! の出力を見られるよう、コンソールのアプリのままにする
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod ai_guide;
#[cfg(feature = "alloc-count")]
mod alloc_count;
mod app;
mod box_link;
mod callout;
mod capture;
mod clock;
mod color;
mod delete;
mod doc;
// 日本語と英語の 2 つの版がある文書（ヘルプ・書式ガイド）を照らし合わせる、単体テストの道具
#[cfg(test)]
mod doc_parity;
mod doc_splice;
mod doc_stats;
mod e2e_outside;
mod editor;
mod ellipsis;
mod errlog;
mod export;
mod file_pick;
mod focus_folder;
mod folder_export;
mod glass;
mod grapheme_hit;
mod highlight;
mod history_move;
mod history_view;
mod href;
mod i18n;
mod icons;
mod icons_gen;
mod image;
mod image_copy;
mod image_stamps;
mod image_store;
mod import_plan;
mod inline;
mod jank;
mod link_preview;
mod memo_marks;
mod memo_ref;
mod migrate;
mod motion;
mod nav;
mod palette;
mod pan_zoom;
mod pref_items;
mod prefs;
mod quick_open;
mod resident;
mod reveal;
mod rich_copy;
mod roots;
mod save_queue;
mod scan_cache;
mod scrollbar;
mod secrets;
mod self_update;
mod shape;
mod share;
mod single;
mod style;
mod table;
mod tabs;
mod tag_rename;
mod templates;
mod text_input;
mod theme;
mod theme_table;
// タイトルバーまわりの寸法とロゴ
mod titlebar_dims;
mod tooltip;
mod tree;
mod ui_state;
mod update_check;
mod vars;
mod vpath;
mod watch;
mod webview;
mod win_clip;

use futures::StreamExt as _;
use gpui::{
    App, Application, Bounds, TitlebarOptions, WindowBounds, WindowOptions, prelude::*, px, size,
};

/// ウィンドウを閉じる前に、位置と大きさ・未保存の下書きを記憶する。
/// 未保存の変更は下書きとして残し、次の起動でタブとして戻すので、閉じるときに確かめない（Electron 版と同じ）
fn confirm_close_with_unsaved(window: &mut gpui::Window, cx: &mut gpui::Context<app::JadeApp>) {
    let app = cx.entity();
    window.on_window_should_close(cx, move |window, cx| {
        // 裏でメモを書いている途中（タグの名前の変更など）は閉じない（途中で終わると、一部だけ書き換わる）
        if app.read(cx).is_writing() {
            return false;
        }
        let bounds = app::JadeApp::window_now(window);
        app.update(cx, |a, cx| {
            // 表のセルに打った、まだ確定していない字を本文へ入れてから、下書き（未保存の中身）を覚える
            a.commit_pending_cells(cx);
            a.remember_window(bounds, cx);
            // 書く予約のある読み込みのキャッシュを書き出す（窓を閉じると終わるため。トレイに隠すときも書いて困らない）
            a.flush_cache_save();
        });
        // 設定しだいで、× では終わらずトレイに隠す（トレイが作れていなければ終わる）
        let hidden = app.read(cx).closes_to_tray() && resident::hide_window(window);
        if hidden {
            app.read(cx).hinted_tray();
        } else {
            // 終わる: 予約の書き込みが裏で書いている途中なら、書き終わるのを待つ（途中で終わると、その回の控えが書かれない）
            scan_cache::wait_for_writes();
            // メモの保存を裏で書いている途中なら、書き終えるまで待つ（版を履歴のスレッドに頼むので、履歴を待つより先に）。
            //   書き終えた本文は下書きに残さないよう、画面の状態を書き直す（drafts_to_save の written_now）
            app.update(cx, |a, cx| {
                a.wait_saves_for_exit(cx);
                a.remember_window(bounds, cx)
            });
            // 履歴の移し替え（名前の変更・移動）が裏で途中なら、移し終えるまで待つ
            history_move::wait_idle();
            // 一番新しい画面の状態（ui-state.json。書けていない本文の下書きを含む）を、裏の書き込みを待たずに、ここで書く
            ui_state::write_now_for_exit();
        }
        !hidden
    });
}
/// 起動の時間を分けて測るための記録。環境変数 JADE_STARTUP_TRACE にファイルの場所があるときだけ、
/// 「Unix 時刻の ms　main からの ms　区切りの名前」を 1 行ずつ足す（tools/bench-ui.ps1 -Scene window が読む。ふだんは何もしない）
fn trace_startup(what: &str) {
    use std::io::Write as _;
    use std::sync::OnceLock;
    use std::time::{Instant, SystemTime, UNIX_EPOCH};
    static START: OnceLock<Instant> = OnceLock::new();
    let since_main = START.get_or_init(Instant::now).elapsed();
    let Some(path) = std::env::var_os("JADE_STARTUP_TRACE") else {
        return;
    };
    // 同じ区切りは最初の 1 回だけ書く（測る道具が読むのは最初の 1 回。一覧の読み直しのたびに書くと、保存の列がディスクを
    //   使っている間に、画面のスレッドがこの書き込みで待った。R162 の 3）
    static SEEN: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
    {
        let mut seen = SEEN
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if seen.iter().any(|s| s == what) {
            return;
        }
        seen.push(what.to_owned());
    }
    let wall = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(f, "{wall}\t{:.1}\t{what}", since_main.as_secs_f64() * 1000.);
    }
}

fn main() {
    trace_startup("main");
    // E2E テスト（tools/e2e）のときは、GPUI の E2E の口を何より先に開く（OS のクリップボードなどに触る前に。app/e2e）
    if app::e2e::enabled() {
        // E2E は、ケースの一時フォルダを APPDATA にして動かす。ユーザーの APPDATA のままなら、設定・下書きに触るので始めない
        if let Err(e) = app::e2e::check_appdata() {
            eprintln!("E2E: {e}");
            std::process::exit(2);
        }
        gpui::enable_e2e();
        // テクスチャの上限の見せかけ・割り当ての失敗は、装置を作る（窓を開く）前に決める
        if let Err(e) = app::e2e::apply_texture_env() {
            eprintln!("E2E: {e}");
            std::process::exit(2);
        }
    }
    // 落ちたときの内容を %APPDATA%jade-gpuiogserrors.log に残す
    errlog::install_panic_hook();
    // 同じ設定のフォルダで動いている Jade があれば、その窓を前に出して終わる（Electron 版の requestSingleInstanceLock）。
    // 2 つが同じ ui-state.json・下書きに書くのを防ぐため、設定を読み書きするより前に決める
    let single = match single::config_dir().map(|d| single::claim(&single::pipe_name(&d))) {
        Some(single::Instance::Second) => return,
        Some(single::Instance::First(listener)) => Some(listener),
        None => None,
    };
    // Electron 版のデータがあり、まだ引き継いでいなければ、画面の状態を 1 回だけ写す
    migrate::run_once();
    trace_startup("migrate");
    // Box Drive の同期フォルダの場所を、裏で読み始める（右クリックのメニュー・パレットは、覚えた値で決める。R175）
    box_link::refresh();
    let args = roots::folder_args(std::env::args_os().skip(1));
    // この版で選んだフォルダ（まだ選んでいなければ None。Electron 版の roots.json を使う）
    let saved_roots = ui_state::default_path()
        .map(|p| ui_state::UiState::load(&p))
        .and_then(|s| s.roots)
        .map(|r| {
            r.into_iter()
                .map(|(name, dir)| roots::Root { name, dir })
                .collect()
        });
    let from_args = !args.is_empty();
    let roots = roots::resolve_roots(&args, saved_roots);
    trace_startup("roots");

    // 線のアイコン（icons.rs。icons.js の PATHS から生成した assets/icons）を GPUI に渡す
    let application = Application::new().with_assets(icons::Icons);
    trace_startup("application");
    application.run(move |cx: &mut App| {
        trace_startup("run");
        text_input::bind_keys(cx);
        app::bind_keys(cx);
        editor::bind_keys(cx);
        capture::bind_keys(cx);
        trace_startup("bind_keys");
        // 本体の窓が閉じたら終わる（書き留め窓は × で隠れるだけで残るので、窓の数では決めない）
        cx.on_window_closed(|cx| {
            let only_capture = cx
                .windows()
                .iter()
                .all(|w| w.downcast::<capture::CaptureView>().is_some());
            if only_capture {
                cx.quit(); // 窓が閉じた後（窓の × は、裏で書いている途中は閉じない）
            }
        })
        .detach();
        // 試験のときだけ（tools\dist\check.ps1）: 終わるのが遅い PC をまねる。終わる所で 10 秒待ってから、指定のファイルを書く。
        // インストーラー（--updated のとき、0.3 秒と 1 秒待ち、PowerShell で探してから、動いている Jade を止める。
        // この PC では 3 秒より後だった）を、終わり切る前に起こしていないかを見る
        if let Some(mark) = std::env::var_os("JADE_DIST_CHECK_SLOW_QUIT") {
            cx.on_app_quit(move |_| {
                std::thread::sleep(std::time::Duration::from_secs(10));
                if let Err(e) = std::fs::write(&mark, "done") {
                    eprintln!("終わりの印を書けませんでした: {e}");
                }
                async {}
            })
            .detach();
        }

        // 前回閉じたときの位置と大きさ。その位置がどの画面にも十分重ならなければ（画面を外したなど）、
        // 大きさだけを使って真ん中に開く（Electron 版 main/window.js 72〜79 行）
        let saved = ui_state::default_path()
            .map(|p| ui_state::UiState::load(&p))
            .and_then(|s| s.window);
        let (dw, dh) = ui_state::window_default(app::e2e::enabled());
        let default = Bounds::centered(None, size(px(dw), px(dh)), cx);
        let window_bounds = match saved {
            Some(r) => {
                let (w, h) = r.size_to_open();
                let b = Bounds::new(gpui::point(px(r.x), px(r.y)), size(px(w), px(h)));
                let visible = r.on_screen(cx.displays().iter().map(|d| {
                    let b = d.bounds();
                    (
                        f32::from(b.origin.x),
                        f32::from(b.origin.y),
                        f32::from(b.size.width),
                        f32::from(b.size.height),
                    )
                }));
                let centered = Bounds::centered(None, b.size, cx);
                match (visible, r.maximized) {
                    (false, true) => WindowBounds::Maximized(centered),
                    (false, false) => WindowBounds::Windowed(centered),
                    (true, true) => WindowBounds::Maximized(b),
                    (true, false) => WindowBounds::Windowed(b),
                }
            }
            None => WindowBounds::Windowed(default),
        };
        trace_startup("open_window");
        // E2E テスト（tools/e2e）のときは、窓を出さず、前にも出さない（ユーザーの画面とフォーカスを取らない。app/e2e）
        let e2e = app::e2e::enabled();
        let window = cx
            .open_window(
                WindowOptions {
                    window_bounds: Some(window_bounds),
                    window_min_size: Some(size(
                        px(ui_state::WINDOW_MIN.0),
                        px(ui_state::WINDOW_MIN.1),
                    )),
                    titlebar: Some(TitlebarOptions {
                        title: Some("Jade".into()),
                        appears_transparent: true,
                        ..Default::default()
                    }),
                    show: !e2e,
                    focus: !e2e,
                    ..Default::default()
                },
                |window, cx| {
                    // 「システムに合わせる」のテーマを、最初の画から Windows の明暗にする（JadeApp::new がテーマを決める前に入れる）
                    prefs::set_system_dark(app::is_dark_appearance(window.appearance()));
                    trace_startup("jade_app");
                    let app = cx.new(|cx| app::JadeApp::new(roots, from_args, cx));
                    trace_startup("jade_app_done");
                    app
                },
            )
            .expect("ウィンドウを開けませんでした");
        trace_startup("window_opened");
        window
            .update(cx, |view, window, cx| {
                // キー（Ctrl+P・Ctrl+N など）がすぐ効くように、アプリ全体に置く。サイドバーの検索の欄には置かない（欄は使うときだけ出す）
                window.focus(&gpui::Focusable::focus_handle(view, cx));
                view.restore_focus_when_lost(window, cx);
                glass::follow_prefs(window, cx);
                // Windows の明暗が変わったら、「システムに合わせる」のテーマを、起動し直さずに切り替える
                cx.observe_window_appearance(window, |view, window, cx| {
                    view.follow_system_appearance(window.appearance(), cx)
                })
                .detach();
                cx.activate(true);
                confirm_close_with_unsaved(window, cx);
                // 動かす・大きさを変えるたびに、少しおいて位置と大きさを覚える（app/view_state.rs）
                cx.observe_window_bounds(window, |view, window, cx| {
                    view.schedule_remember_window(app::JadeApp::window_now(window), cx)
                })
                .detach();
                window.on_next_frame(|_, _| trace_startup("first_frame"));
                view.rescan_on_activate(window, cx);
            })
            .expect("検索欄にフォーカスを移せませんでした");
        if e2e {
            app::e2e::start(window, cx);
        }

        // 窓を出してから、トレイと呼び出しのキーを用意する（起動を遅くしない）。GPUI のメインスレッドで作ることが要る
        let (tx, mut rx) = futures::channel::mpsc::unbounded();
        // 2 つ目の起動からの合図で、トレイの「開く」と同じく窓を前に出す（Electron 版の second-instance）
        if let Some(listener) = single {
            listener.listen(tx.clone());
        }
        // E2E のときは、トレイとどのアプリの上でも効くキーを作らない（ユーザーの PC に残り、並べて回すとキーを取り合うため。
        // Electron 版の KM_TEST_HIDDEN と同じ）。× では終わる
        match (!e2e).then(|| resident::Resident::start(tx)) {
            None => {}
            Some(Ok(r)) => {
                let _ = window.update(cx, |view, _, cx| view.set_resident(r, cx));
            }
            Some(Err(e)) => {
                // トレイが無いと隠した窓を戻せないので、× では終わる（closes_to_tray が false になる）
                let _ = window.update(cx, |view, _, cx| view.resident_failed(&e, cx));
            }
        }
        trace_startup("resident");
        // 更新の確認は共有フォルダを読むので、窓を出した後に別のスレッドで行う。
        // E2E のときはしない（PC ごとに結果が違い、お知らせが出るとケースの結果が変わるため）
        if !e2e {
            let _ = window.update(cx, |view, _, cx| view.check_update(cx));
        }
        cx.spawn(async move |cx| {
            let mut capture: capture::Slot = None;
            let target: capture::TargetSource = std::rc::Rc::new(move |cx| {
                window.read(cx).ok().and_then(|view| view.capture_target())
            });
            while let Some(cmd) = rx.next().await {
                if cmd == resident::Cmd::Capture {
                    // 共有中は出さない（隠しても残る書きかけが映り、共有の範囲の外にメモを作るため）。出ていれば隠す
                    if share::is_sharing() {
                        let _ = cx.update(|cx| capture::hide_shown(&capture, cx));
                        let _ = window.update(cx, |view, _, cx| view.capture_refused_in_share(cx));
                    } else {
                        let _ = cx.update(|cx| capture::toggle(&mut capture, &target, cx));
                    }
                    continue;
                }
                let _ = window.update(cx, |view, window, cx| match cmd {
                    // 前面に出ていれば隠し、そうでなければ前に出す（Electron 版の toggleWindow）
                    resident::Cmd::Toggle if resident::is_foreground(window) => {
                        resident::hide_window(window);
                    }
                    resident::Cmd::Open | resident::Cmd::Toggle => resident::show_window(window),
                    resident::Cmd::Capture => {}
                    resident::Cmd::Quit => {
                        let bounds = app::JadeApp::window_now(window);
                        view.remember_window(bounds, cx);
                        // 裏でメモを書いている途中なら、書き終えてから終わる（app/quit.rs）。
                        // 先にトレイのアイコンとホットキーを片付けてから終わる
                        let capture = capture;
                        view.quit_after_writes(
                            move |view, cx| {
                                view.quit_resident();
                                capture::remember_on_quit(&capture, cx);
                            },
                            cx,
                        );
                    }
                });
            }
        })
        .detach();
    });
    // 終わったら、用意した新しい版のインストーラーを起こす（Electron 版 main/updates.js の will-quit）。
    // インストーラーは --updated のとき数秒後に、動いている Jade を止める。on_app_quit の中で起こすと、
    // 後から登録した終わりの処理（書き留め窓の下書きを書く・WebView2 を閉じる）より先に起きてしまい、
    // 終わるのが遅い PC では、それらの途中で止められる。GPUI 0.2.2 の Windows の run は、App::shutdown
    // （on_app_quit をすべて呼ぶ）を終えてから戻るので、ここで起こすと、終わりの処理をすべて終えた後になる。
    // サインアウト・シャットダウンでは run から戻らないので、起こさない（self_update::launch_pending）
    self_update::launch_pending();
}
