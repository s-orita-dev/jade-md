//! 試作 B: GPUI のテスト用の文脈（TestAppContext）で JadeApp を動かす。コミットしない
use std::time::{Duration, Instant};

use gpui::{Modifiers, MouseButton, TestAppContext, VisualTestContext};

use super::*;

fn fixture(name: &str) -> std::path::PathBuf {
    let tmp = std::env::temp_dir().join(format!("jade-spike-b-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let vault = tmp.join("Vault");
    std::fs::create_dir_all(vault.join("仕事")).unwrap();
    std::fs::write(vault.join("手順書.md"), "# 手順書\n\n本文\n").unwrap();
    std::fs::write(vault.join("仕事").join("会議.md"), "会議\n").unwrap();
    // APPDATA はプロセスで 1 つ（並べたテストが同じ値を見る）
    unsafe { std::env::set_var("APPDATA", tmp.join("appdata")) };
    unsafe { std::env::set_var("JADE_E2E", "1") };
    vault
}

fn launch(cx: &mut TestAppContext, vault: std::path::PathBuf) -> (Entity<JadeApp>, &mut VisualTestContext) {
    cx.update(|cx| {
        crate::text_input::bind_keys(cx);
        bind_keys(cx);
        crate::editor::bind_keys(cx);
    });
    let roots = Ok((vec![crate::roots::Root { name: "Vault".into(), dir: vault }], String::new()));
    let (view, vcx) = cx.add_window_view(|_, cx| JadeApp::new(roots, false, cx));
    vcx.update(|window, cx| view.update(cx, |v, cx| v.focus_search_input(window, cx)));
    (view, vcx)
}

/// 本物のスレッド（読み込み・監視）を待つため、実時間で回しながら待つ
fn wait(cx: &mut VisualTestContext, view: &Entity<JadeApp>, what: &str, f: impl Fn(&JadeApp, &App) -> bool) {
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        cx.run_until_parked();
        if view.read_with(cx, |v, cx| f(v, cx)) {
            return;
        }
        assert!(Instant::now() < end, "待ちの時間切れ: {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[gpui::test]
fn b_new_memo(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let t0 = Instant::now();
    let vault = fixture("new");
    let (view, cx) = launch(cx, vault.clone());
    wait(cx, &view, "読み込み", |v, _| v.vault.is_some());
    eprintln!("B 起動 {:?}", t0.elapsed());
    cx.simulate_keystrokes("ctrl-n");
    wait(cx, &view, "新しいメモ", |v, _| v.doc.is_some());
    cx.simulate_input("E2E の題");
    cx.simulate_keystrokes("enter");
    cx.simulate_input("本文の行");
    cx.simulate_keystrokes("ctrl-s");
    wait(cx, &view, "保存", |v, cx| v.doc.as_ref().is_some_and(|d| d.editor.read(cx).file == "Vault/E2E の題.md" && !d.editor.read(cx).is_dirty()));
    let text = std::fs::read_to_string(vault.join("E2E の題.md")).unwrap();
    assert!(text.contains("本文の行"), "{text}");
    eprintln!("B 新規メモ {:?}", t0.elapsed());
}

#[gpui::test]
fn b_folder_rename(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let t0 = Instant::now();
    let vault = fixture("folder");
    let (view, cx) = launch(cx, vault.clone());
    wait(cx, &view, "読み込み", |v, _| v.vault.is_some());
    // パレットから「新規フォルダ」
    cx.simulate_keystrokes("ctrl-shift-p");
    cx.simulate_input("新規フォルダ");
    cx.simulate_keystrokes("enter");
    wait(cx, &view, "名前の欄", |v, _| v.tree_input.is_some());
    cx.simulate_input("新フォルダ");
    cx.simulate_keystrokes("enter");
    wait(cx, &view, "一覧に新フォルダ", |v, _| v.tree_rows.iter().any(|r| matches!(r, TreeRow::Dir { path, .. } if path == "Vault/新フォルダ")));
    // 右クリック: 行の枠は e2e::target が描画で覚える
    cx.run_until_parked();
    let b = super::e2e::spike_target("row:dir:Vault/新フォルダ").expect("行の枠");
    eprintln!("B 行の枠 {b:?}");
    cx.simulate_click(b.center(), Modifiers::default());
    cx.simulate_event(gpui::MouseDownEvent { button: MouseButton::Right, position: b.center(), modifiers: Modifiers::default(), click_count: 1, first_mouse: false });
    cx.simulate_event(gpui::MouseUpEvent { button: MouseButton::Right, position: b.center(), modifiers: Modifiers::default(), click_count: 1 });
    cx.run_until_parked();
    let m = super::e2e::spike_target("menu:名前を変更").expect("メニューの項目");
    cx.simulate_click(m.center(), Modifiers::default());
    wait(cx, &view, "名前を変える欄", |v, _| v.tree_input.is_some());
    cx.simulate_keystrokes("ctrl-a");
    cx.simulate_input("改名");
    cx.simulate_keystrokes("enter");
    wait(cx, &view, "改名", |v, _| v.tree_rows.iter().any(|r| matches!(r, TreeRow::Dir { path, .. } if path == "Vault/改名")));
    assert!(vault.join("改名").is_dir());
    eprintln!("B フォルダ {:?}", t0.elapsed());
}

#[gpui::test]
fn b_title_width(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let vault = fixture("width");
    let (view, cx) = launch(cx, vault.clone());
    wait(cx, &view, "読み込み", |v, _| v.vault.is_some());
    cx.run_until_parked();
    // 一覧の行の幅と、題の字の幅（偽の文字の仕組みで、何が出るか）
    let row = super::e2e::spike_target("row:memo:Vault/手順書.md").expect("行");
    eprintln!("B 行の枠 {row:?}");
    let layout = cx.update(|window, _| {
        let style = window.text_style();
        let run = style.to_run(9);
        window.text_system().shape_line("手順書 abcdef".into(), gpui::px(14.), &[run], None).width
    });
    eprintln!("B 「手順書 abcdef」の幅 {layout:?}（本物の DirectWrite では 80px ほど）");
}
