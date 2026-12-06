//! Electron 版のデータ（`%APPDATA%\Jade`）の引き継ぎ（乗り換え）。
//!
//! - jade-gpui を初めて起動したとき（`%APPDATA%\jade-gpui\ui-state.json` が無いとき）に 1 回だけ、
//!   Electron 版の `ui-state.json`（タブ・下書き・最近開いたメモ・閉じたフォルダなど）と `window.json`（窓の位置）を
//!   jade-gpui の ui-state.json の形に写して書く。書いたファイルがあることが「写した」印で、2 回目からは写さない
//! - Electron 版のファイルは読むだけで、書き換えない
//! - 設定（prefs）・開くフォルダ（roots.json）・お気に入りは写さない。jade-gpui に無いあいだは Electron 版のものを
//!   使う作りが prefs.rs・roots.rs に既にある（同じことを 2 か所に書かない）
//! - 写さない項目と理由は docs/distribution.md の「Electron 版からの乗り換え」の表にある

use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Map, Value, json};

use crate::ui_state::{self, UiState};

/// 引き継ぎの結果
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// 写して、jade-gpui の ui-state.json を書いた
    Migrated,
    /// jade-gpui の ui-state.json が既にある（前に写したか、jade-gpui を使っている）。何もしない
    AlreadyHave,
    /// Electron 版のデータが無い。何もしない（既定の状態で始まる）
    NoElectron,
}

/// 起動の最初に呼ぶ: `%APPDATA%\Jade` から `%APPDATA%\jade-gpui\ui-state.json` へ写す（要るときだけ）。
/// 失敗してもアプリは既定の状態で始まるので、エラーの記録に残すだけにする
pub fn run_once() {
    let Some(appdata) = std::env::var_os("APPDATA") else {
        return;
    };
    let Some(target) = ui_state::default_path() else {
        return;
    };
    match migrate(&Path::new(&appdata).join("Jade"), &target) {
        Ok(Outcome::Migrated) => eprintln!("Electron 版の画面の状態を引き継ぎました"),
        Ok(Outcome::AlreadyHave | Outcome::NoElectron) => {}
        Err(e) => crate::errlog::record(
            "migrate",
            &format!("Electron 版の画面の状態を引き継げませんでした: {e}"),
        ),
    }
}

/// `electron_dir`（`%APPDATA%\Jade`）から `target`（jade-gpui の ui-state.json）へ写す。
/// `target` があれば何もしない。Electron 版の `ui-state.json` と `window.json` がどちらも無ければ何もしない
pub fn migrate(electron_dir: &Path, target: &Path) -> Result<Outcome, String> {
    if target.exists() {
        return Ok(Outcome::AlreadyHave);
    }
    let ui_path = electron_dir.join("ui-state.json");
    let window_path = electron_dir.join("window.json");
    if !ui_path.exists() && !window_path.exists() {
        return Ok(Outcome::NoElectron);
    }
    let converted = convert(&read_json(&ui_path), &read_json(&window_path));
    UiState::from_json(&converted.to_string()).save(target)?;
    Ok(Outcome::Migrated)
}

/// Electron 版と同じく BOM を除いて読む。読めない・壊れているときは Null（画面の状態が既定になるだけ）
fn read_json(path: &Path) -> Value {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Value::Null;
    };
    serde_json::from_str(text.trim_start_matches('\u{FEFF}')).unwrap_or(Value::Null)
}

/// ファイルのパスではないタブのキー（ヘルプ・拡張機能のタブ・まだ保存していない新しいメモ）か
fn is_file_key(key: &str) -> bool {
    static EXT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^ext\.[\w-]+:").unwrap());
    !(key == "help:" || key.starts_with("new:") || EXT.is_match(key))
}

/// 文字列の配列から、ファイルのパスだけを順番のまま重複なしで取り出す（文字列でないものは無視）
fn file_keys<'a>(values: impl IntoIterator<Item = &'a Value>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for key in values.into_iter().filter_map(Value::as_str) {
        if is_file_key(key) && !out.iter().any(|k| k == key) {
            out.push(key.to_owned());
        }
    }
    out
}

/// 配列でなければ空として扱う
fn items(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}

/// 本文の 1 行目が（先頭の `#` と空白を除いて）タイトルと同じか
fn first_line_is(body: &str, title: &str) -> bool {
    let first = body.lines().next().unwrap_or_default();
    first.trim_start_matches(['#', ' ']).trim() == title
}

/// Electron 版の下書き 1 件を jade-gpui の形にする。本文が文字列でなければ None
fn convert_draft(d: &Value) -> Option<Value> {
    let body = d["body"].as_str()?;
    let orphan = &d["orphan"];
    let file = d["file"]
        .as_str()
        .filter(|f| !f.is_empty())
        .or_else(|| orphan["file"].as_str().filter(|f| !f.is_empty()));
    let base_updated = d["baseUpdated"]
        .as_f64()
        .or_else(|| orphan["baseUpdated"].as_f64());
    let folder = d["folder"].as_str().unwrap_or_default();
    // jade-gpui は新しいメモの名前を本文の 1 行目から付ける。タイトルだけ別に持つ Electron 版のために、
    // 本文の先頭にタイトルを足す（既に 1 行目がタイトルならそのまま）。既存のメモの下書きはタイトルを使わない
    let title = d["title"].as_str().map_or("", str::trim);
    let body = if file.is_none() && !title.is_empty() && !first_line_is(body, title) {
        format!("# {title}\n\n{body}")
    } else {
        body.to_owned()
    };
    Some(json!({ "file": file, "folder": folder, "body": body, "baseUpdated": base_updated }))
}

/// Electron 版の ui-state.json・window.json の中身（読めなければ Null）から、jade-gpui の ui-state.json の中身を作る。
/// 値の検証（型違い・範囲・小さすぎる窓）は `UiState::from_json` に任せる
pub fn convert(electron_ui: &Value, electron_window: &Value) -> Value {
    let mut out = Map::new();
    let mut put = |key: &str, v: Value| {
        out.insert(key.to_owned(), v);
    };

    // 古い形（panes が無い）は、全体を 1 つのペインとして扱う
    let panes: Vec<&Value> = match electron_ui["panes"].as_array() {
        Some(a) if !a.is_empty() => a.iter().collect(),
        _ => vec![electron_ui],
    };
    let tabs = file_keys(items(&panes[0]["tabs"]));
    let right_tabs = panes
        .get(1)
        .map(|p| file_keys(items(&p["tabs"])))
        .unwrap_or_default();
    let active_pane = electron_ui["activePane"].as_u64().unwrap_or(0) as usize;
    put(
        "activeRight",
        json!(active_pane == 1 && !right_tabs.is_empty()),
    );
    put("tabs", json!(tabs));
    put("rightTabs", json!(right_tabs));
    put(
        "pinned",
        json!(file_keys(panes.iter().flat_map(|p| items(&p["pinned"])))),
    );
    put(
        "locked",
        json!(file_keys(panes.iter().flat_map(|p| items(&p["locked"])))),
    );

    // 最近開いたメモの先頭は次の起動で開くので、操作していたペインで開いていたメモを先頭にする
    let mut recent = file_keys(items(&electron_ui["recent"]));
    if let Some(active) = panes
        .get(active_pane)
        .and_then(|p| p["active"].as_str())
        .filter(|a| is_file_key(a))
    {
        recent.retain(|r| r != active);
        recent.insert(0, active.to_owned());
    }
    put("recent", json!(recent));

    // 型が合わないものは from_json が既定にする。ここでは名前の対応だけ
    for (from, to) in [
        ("zoom", "zoom"),
        ("shareZoom", "shareZoom"),
        ("collapsed", "collapsed"),
        ("tagClosed", "tagsClosed"),
        ("hiddenFolders", "hiddenFolders"),
        ("recentCommands", "recentCommands"),
        ("varValues", "varValues"),
        ("paneRatio", "paneRatio"),
        ("sortKey", "sortKey"),
        ("sidebarOpen", "showSidebar"),
        ("infoOpen", "showPanel"),
        // サイドバーの幅・欄の開閉・欄の高さ（list.js 438・949・984 行）。jade-gpui も同じ名前・同じ形で覚える
        ("sidebarWidth", "sidebarWidth"),
        ("favoritesOpen", "favoritesOpen"),
        ("tagPaneOpen", "tagPaneOpen"),
        ("statusPaneOpen", "statusPaneOpen"),
        ("sidePaneHeights", "sidePaneHeights"),
    ] {
        put(to, electron_ui[from].clone());
    }

    // Electron 版は tabKey をキーにしたオブジェクト、jade-gpui は配列
    let mut drafts: Vec<Value> = electron_ui["drafts"]
        .as_object()
        .map(|o| o.values().filter_map(convert_draft).collect())
        .unwrap_or_default();
    // 書くたびに並びが変わらないように（app/drafts.rs と同じ並び）
    let sort_key = |d: &Value| {
        (
            d["file"].as_str().map(str::to_owned),
            d["body"].as_str().map(str::to_owned),
        )
    };
    drafts.sort_by_key(sort_key);
    put("drafts", Value::Array(drafts));

    if electron_window.is_object() {
        put(
            "window",
            json!({
                "x": electron_window["x"],
                "y": electron_window["y"],
                "w": electron_window["width"],
                "h": electron_window["height"],
                "maximized": electron_window["maximized"],
            }),
        );
    }
    Value::Object(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// テスト専用のフォルダ（実際の APPDATA は使わない）
    fn tmp(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("jade-gpui-migrate-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn strs(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| (*s).to_owned()).collect()
    }

    const REALISTIC: &str = r##"{
        "panes": [
            {"tabs": ["V/a.md", "help:", "new:1", "ext.foo-bar:x", "V/b.md", "V/a.md", 5],
             "active": "V/b.md", "pinned": ["V/a.md"], "locked": []},
            {"tabs": ["V/c.md", "ext.x:y"], "active": "V/c.md",
             "pinned": ["V/c.md", "help:"], "locked": ["V/b.md"]}
        ],
        "activePane": 1,
        "paneRatio": 0.4,
        "zoom": 1.25,
        "recent": ["V/a.md", "V/c.md", "V/b.md"],
        "drafts": {
            "V/a.md": {"file": "V/a.md", "title": "A", "folder": "V", "body": "edited", "baseUpdated": 1700000000000},
            "new:1": {"file": null, "title": "新規", "folder": "V/n", "body": "本文", "baseUpdated": null},
            "V/o.md": {"file": null, "title": "o", "folder": "V", "body": "# o\n中", "orphan": {"file": "V/o.md", "baseUpdated": 5}}
        },
        "collapsed": ["V/x"],
        "tagClosed": ["infra"],
        "hiddenFolders": ["V/secret"],
        "recentCommands": ["save"],
        "varValues": {"host": "srv1", "bad": 3},
        "sortKey": "updated",
        "sidebarOpen": false,
        "infoOpen": true,
        "sidebarWidth": 312,
        "favoritesOpen": false,
        "tagPaneOpen": false,
        "statusPaneOpen": false,
        "sidePaneHeights": {"fav": 181, "status": 70, "tag": 90},
        "prefs": {"theme": "sepia"},
        "favorites": ["V/f.md"]
    }"##;

    #[test]
    fn migrates_realistic_state() {
        let dir = tmp("realistic");
        let electron = dir.join("Jade");
        std::fs::create_dir_all(&electron).unwrap();
        std::fs::write(electron.join("ui-state.json"), REALISTIC).unwrap();
        std::fs::write(
            electron.join("window.json"),
            r#"{"x":10,"y":20,"width":1000,"height":700,"maximized":true}"#,
        )
        .unwrap();
        let target = dir.join("jade-gpui").join("ui-state.json");

        assert_eq!(migrate(&electron, &target), Ok(Outcome::Migrated));
        let s = UiState::load(&target);
        assert_eq!(s.tabs, strs(&["V/a.md", "V/b.md"]));
        assert_eq!(s.right_tabs, strs(&["V/c.md"]));
        assert!(s.active_right);
        assert_eq!(s.pinned, strs(&["V/a.md", "V/c.md"]));
        assert_eq!(s.locked, strs(&["V/b.md"]));
        assert_eq!(s.pane_ratio, Some(0.4));
        assert!((s.zoom - 1.25).abs() < 1e-6);
        // 操作していた右のペインのメモが先頭
        assert_eq!(s.recent, strs(&["V/c.md", "V/a.md", "V/b.md"]));
        assert_eq!(s.collapsed, strs(&["V/x"]));
        assert_eq!(s.tags_closed, strs(&["infra"]));
        assert_eq!(s.hidden_folders, strs(&["V/secret"]));
        assert_eq!(s.recent_commands, strs(&["save"]));
        assert_eq!(s.var_values.len(), 1);
        assert_eq!(s.var_values["host"], "srv1");
        assert_eq!(s.sort_key, "updated");
        assert!(!s.show_sidebar);
        assert!(s.show_panel);
        assert_eq!(s.sidebar_width, Some(312.0));
        assert!(!s.favorites_open && !s.tag_pane_open && !s.status_pane_open);
        assert_eq!(
            s.pane_heights,
            crate::ui_state::PaneHeights {
                fav: Some(181.0),
                status: Some(70.0),
                tag: Some(90.0)
            }
        );
        let w = s.window.unwrap();
        assert_eq!(
            (w.x, w.y, w.w, w.h, w.maximized),
            (10.0, 20.0, 1000.0, 700.0, true)
        );

        // 並びは file なし（新しいメモ）→ ファイル順
        assert_eq!(s.drafts.len(), 3);
        assert_eq!(s.drafts[0].file, None);
        assert_eq!(s.drafts[0].folder, "V/n");
        assert_eq!(s.drafts[0].body, "# 新規\n\n本文");
        assert_eq!(s.drafts[0].base_updated_ms, None);
        assert_eq!(s.drafts[1].file.as_deref(), Some("V/a.md"));
        assert_eq!(s.drafts[1].body, "edited");
        assert_eq!(s.drafts[1].base_updated_ms, Some(1700000000000.0));
        // orphan のファイルと更新日時を使い、タイトルは足さない
        assert_eq!(s.drafts[2].file.as_deref(), Some("V/o.md"));
        assert_eq!(s.drafts[2].body, "# o\n中");
        assert_eq!(s.drafts[2].base_updated_ms, Some(5.0));

        assert_eq!(s.prefs, None);
        assert_eq!(s.favorites, None);
        assert_eq!(s.roots, None);
        assert_eq!(s.dark, None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn second_run_does_nothing_and_electron_files_untouched() {
        let dir = tmp("idempotent");
        let electron = dir.join("Jade");
        std::fs::create_dir_all(&electron).unwrap();
        let (ui, win) = (electron.join("ui-state.json"), electron.join("window.json"));
        std::fs::write(&ui, REALISTIC).unwrap();
        std::fs::write(&win, r#"{"x":1,"y":2,"width":900,"height":600}"#).unwrap();
        let target = dir.join("jade-gpui").join("ui-state.json");

        assert_eq!(migrate(&electron, &target), Ok(Outcome::Migrated));
        let written = std::fs::read(&target).unwrap();
        assert_eq!(migrate(&electron, &target), Ok(Outcome::AlreadyHave));
        assert_eq!(std::fs::read(&target).unwrap(), written);
        assert_eq!(std::fs::read(&ui).unwrap(), REALISTIC.as_bytes());
        assert_eq!(
            std::fs::read(&win).unwrap(),
            br#"{"x":1,"y":2,"width":900,"height":600}"#
        );
        let names: Vec<_> = std::fs::read_dir(&electron).unwrap().collect();
        assert_eq!(names.len(), 2);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn bad_input_gives_defaults_without_panic() {
        let dir = tmp("broken");
        let electron = dir.join("Jade");
        std::fs::create_dir_all(&electron).unwrap();
        let target = dir.join("out").join("ui-state.json");

        // 壊れた JSON
        std::fs::write(electron.join("ui-state.json"), "{壊れた").unwrap();
        std::fs::write(electron.join("window.json"), "").unwrap();
        assert_eq!(migrate(&electron, &target), Ok(Outcome::Migrated));
        assert_eq!(UiState::load(&target), UiState::default());
        std::fs::remove_file(&target).unwrap();

        // 型違い
        std::fs::write(
            electron.join("ui-state.json"),
            r#"{"panes":"x","tabs":[1,2,"V/a.md"],"drafts":[1],"zoom":"big","sortKey":3,"sidebarOpen":"no","varValues":[]}"#,
        )
        .unwrap();
        std::fs::write(electron.join("window.json"), "[1]").unwrap();
        assert_eq!(migrate(&electron, &target), Ok(Outcome::Migrated));
        let s = UiState::load(&target);
        assert_eq!(s.tabs, strs(&["V/a.md"]));
        assert!(s.drafts.is_empty());
        assert_eq!(s.sort_key, "name");
        assert!(s.show_sidebar);
        assert_eq!(s.window, None);
        std::fs::remove_file(&target).unwrap();

        // BOM 付きは正しく読める
        std::fs::write(
            electron.join("ui-state.json"),
            "\u{FEFF}{\"recent\":[\"V/bom.md\"]}",
        )
        .unwrap();
        assert_eq!(migrate(&electron, &target), Ok(Outcome::Migrated));
        assert_eq!(UiState::load(&target).recent, strs(&["V/bom.md"]));

        // window.json だけでも写す
        std::fs::remove_file(&target).unwrap();
        std::fs::remove_file(electron.join("ui-state.json")).unwrap();
        std::fs::write(
            electron.join("window.json"),
            r#"{"x":0,"y":0,"width":800,"height":600}"#,
        )
        .unwrap();
        assert_eq!(migrate(&electron, &target), Ok(Outcome::Migrated));
        assert_eq!(UiState::load(&target).window.unwrap().w, 800.0);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn old_format_without_panes() {
        let v = convert(
            &serde_json::from_str(
                r#"{"tabs":["V/a.md","help:","V/b.md"],"active":"V/b.md","recent":["V/a.md"],"pinned":["V/a.md"]}"#,
            )
            .unwrap(),
            &Value::Null,
        );
        let s = UiState::from_json(&v.to_string());
        assert_eq!(s.tabs, strs(&["V/a.md", "V/b.md"]));
        assert!(s.right_tabs.is_empty());
        assert!(!s.active_right);
        assert_eq!(s.recent, strs(&["V/b.md", "V/a.md"]));
        assert_eq!(s.pinned, strs(&["V/a.md"]));
        assert_eq!(s.window, None);
    }

    #[test]
    fn no_electron_files() {
        let dir = tmp("none");
        let target = dir.join("out").join("ui-state.json");
        assert_eq!(migrate(&dir.join("Jade"), &target), Ok(Outcome::NoElectron));
        assert!(!target.exists());
        assert!(!target.parent().unwrap().exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn title_is_prepended_only_for_new_memos() {
        let draft = |d: &str| {
            let ui: Value = serde_json::from_str(&format!(r#"{{"drafts":{{"k":{d}}}}}"#)).unwrap();
            let v = convert(&ui, &Value::Null);
            UiState::from_json(&v.to_string()).drafts[0].body.clone()
        };
        // 1 行目がタイトルと違う → 足す
        assert_eq!(
            draft(r#"{"file":null,"title":" 会議 ","body":"議題","folder":"V"}"#),
            "# 会議\n\n議題"
        );
        // 1 行目が（# を除いて）タイトルと同じ → 足さない
        assert_eq!(
            draft(r###"{"file":null,"title":"会議","body":"## 会議\n議題","folder":"V"}"###),
            "## 会議\n議題"
        );
        assert_eq!(
            draft(r#"{"file":null,"title":"会議","body":"会議","folder":"V"}"#),
            "会議"
        );
        // タイトルが空 → 足さない
        assert_eq!(
            draft(r#"{"file":null,"title":"  ","body":"議題","folder":"V"}"#),
            "議題"
        );
        // 既存のメモの下書きはタイトルを使わない
        assert_eq!(
            draft(r#"{"file":"V/a.md","title":"会議","body":"議題","folder":"V"}"#),
            "議題"
        );
    }
}
