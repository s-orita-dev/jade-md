//! どの領域のケースも使う状態（状態の上の段に置く）。
//! 足すのは、ほとんどのファイルのケースが見るものだけにする。1 つのファイルのケースだけが見るものは、そのファイルの領域に足す。

use super::prelude::*;

pub(super) fn state(app: &mut JadeApp, window: &mut Window, cx: &mut Context<JadeApp>) -> Value {
    let memo_file = |idx: usize| {
        app.vault
            .as_ref()
            .and_then(|v| v.memos().get(idx))
            .map(|m| m.file.clone())
    };
    let active = app.tabs.active().cloned();
    let tabs: Vec<Value> = app
        .tabs
        .items()
        .iter()
        .map(|t| {
            let e = t.id.read(cx);
            json!({
                "file": e.file,
                "dirty": e.is_dirty(),
                "pinned": t.pinned,
                // 仮開き（Electron 版の .tab.preview。名前を斜体で出す）
                "preview": t.preview,
                "active": active.as_ref() == Some(&t.id),
            })
        })
        .collect();
    let doc = app.doc.as_ref().map(|d| {
        let e = d.editor.read(cx);
        json!({
            "file": e.file,
            "title": e.title_input().read(cx).text(),
            "dirty": e.is_dirty(),
            "locked": e.is_locked(),
            "text": e.body_text(),
            // 選択（UTF-16 の [anchor, head]。Electron 版の selection.main）
            "selection": e.e2e_selection(),
            // 画像の幅のつまみを運んでいる途中か（editor/image_view.rs。GPUI の運びとは別に覚えている）
            "image_drag": e.e2e_image_drag(),
        })
    });
    // 一覧の行（検索していなければツリー、検索中は一致したメモ）
    let rows: Vec<String> = if app.tree_rows.is_empty() {
        app.results
            .iter()
            .filter_map(|&i| memo_file(i).map(|f| format!("memo:{f}")))
            .collect()
    } else {
        app.tree_rows
            .iter()
            .filter_map(|r| match r {
                TreeRow::Dir { path, .. } => Some(format!("dir:{path}")),
                TreeRow::Memo { idx, .. } => memo_file(*idx).map(|f| format!("memo:{f}")),
                _ => None,
            })
            .collect()
    };
    let focus = if app.search.focus_handle(cx).is_focused(window) {
        "search"
    } else if app
        .quick
        .as_ref()
        .is_some_and(|q| q.input.focus_handle(cx).is_focused(window))
    {
        "quick"
    } else if app
        .doc
        .as_ref()
        .is_some_and(|d| d.editor.focus_handle(cx).contains_focused(window, cx))
    {
        "editor"
    } else {
        "other"
    };
    // 読み込んだメモ（Electron 版の state.memos）
    let memos: Vec<Value> = app
        .vault
        .as_ref()
        .map(|v| {
            v.memos()
                .iter()
                // broken: UTF-8 として読めないメモ（開くと閲覧専用。保存しない）
                .map(|m| json!({ "file": m.file, "title": m.title, "broken": m.broken }))
                .collect()
        })
        .unwrap_or_default();
    let window_bounds = {
        let (b, maximized) = match window.window_bounds() {
            gpui::WindowBounds::Windowed(b) => (b, false),
            gpui::WindowBounds::Maximized(b) | gpui::WindowBounds::Fullscreen(b) => (b, true),
        };
        json!({
            "x": f32::from(b.origin.x), "y": f32::from(b.origin.y),
            "w": f32::from(b.size.width), "h": f32::from(b.size.height), "maximized": maximized,
        })
    };
    let mods = window.modifiers();
    let modifiers = json!({ "control": mods.control, "alt": mods.alt, "shift": mods.shift, "platform": mods.platform });
    json!({
        "ready": app.vault.is_some(),
        "memos": memos,
        "focus": focus,
        // ウィンドウの中のどこかにフォーカスがあるか（focus の other は、サイドバーなどにあるときも含むので、
        // どこにも無いことはこれで見る。無作為の操作のテスト tools/e2e/random/app.mjs が、何も押していないときに見る）
        "has_focus": window.focused(cx).is_some(),
        // 上に出ている画面（app/share.rs の overlays! の名前。app/focus.rs の top_modal）
        "modal": app.top_modal(),
        "tabs": tabs,
        // 分割しているときの、もう一方のペインのタブ（ファイル）と、操作中のペインが左か。
        // 無作為の操作のテストが、再起動の前後で両方のペインのタブを比べる（tools/e2e/random/app.mjs）
        "other_tabs": app.other.as_ref().map(|p| p.tabs.items().iter().map(|t| t.id.read(cx).file.clone()).collect::<Vec<_>>()),
        "active_left": app.active_left,
        // 左右のペインのタブと出している本文の、編集欄の番号（同じ編集欄が両方のペインに入っていないか・出している本文がその
        //   ペインのタブにあるかを、E2E が見る。保存前のメモはファイルの名前が空なので、名前では見分けられない）
        "panes": {
            "tabs": app.tabs.items().iter().map(|t| t.id.entity_id().as_u64()).collect::<Vec<_>>(),
            "doc": app.doc.as_ref().map(|d| d.editor.entity_id().as_u64()),
            "other_tabs": app.other.as_ref().map(|p| p.tabs.items().iter().map(|t| t.id.entity_id().as_u64()).collect::<Vec<_>>()),
            "other_doc": app.other.as_ref().and_then(|p| p.doc.as_ref()).map(|d| d.editor.entity_id().as_u64()),
        },
        // もう一方のペインの選んだタブの番号（other_tabs の何番目か。E2E が帯の見える所に入っているかを見る）
        "other_active": app.other.as_ref().and_then(|p| {
            let a = p.tabs.active()?;
            p.tabs.items().iter().position(|t| &t.id == a)
        }),
        "doc": doc,
        "search": app.search.read(cx).text(),
        "rows": rows,
        // GPUI が何かを運んでいる途中か（タブ・お気に入り・仕切り・外からのファイル。cx.active_drag）
        "drag": cx.has_active_drag(),
        "notice": app.notice,
        "ask": app.ask.as_ref().map(|a| {
            let (message, buttons) = a.e2e_view();
            json!({ "message": message, "buttons": buttons })
        }),
        "settings": app.settings.as_ref().map(|s| s.e2e_page()),
        "quick": app.quick.as_ref().map(|q| q.input.read(cx).text().to_owned()),
        "tree_input": app.tree_input.is_some(),
        // 選択中のフォルダ（新しいメモ・フォルダを作る先）
        "focus_folder": app.focus_folder.get(),
        "theme": crate::theme::current().key,
        "scale": window.scale_factor(),
        // 窓の中のマウスの位置（E2E が流した出来事で動く。起動の直後は窓の外の -10000）と、押している修飾キー
        "mouse": [f32::from(window.mouse_position().x), f32::from(window.mouse_position().y)],
        "modifiers": modifiers,
        // 起動してから描いた回数と、SVG を画素にした回数（アイコンも含む。vendor/gpui/src/e2e.rs）
        "frames": gpui::e2e_frame_count(),
        "key_ups": gpui::e2e_key_up_count(),
        "translated_keys": gpui::e2e_translated_keys(),
        // 読む前の描き直しの待ちが上限で切れた回数（0 でなければ、どこかで前の画のまま読んだ。e2e/mod.rs の settle）
        "settle_timeouts": super::super::settle_timeouts(),
        "svg_renders": gpui::e2e_svg_render_count(),
        // 図・式を描き終えた（描けなかったものも含む）結果の数（webview/mod.rs の e2e_results）
        "webview_results": crate::webview::e2e_results(),
        // アトラスに入れるのに失敗した回数（失敗した物は覚えて作り直さないので、描き続けても増えない。vendor/gpui/src/e2e.rs）
        "atlas_failures": gpui::e2e_atlas_failure_count(),
        // 生きているアトラスのテクスチャの [数, バイト数]（操作をくり返して増え続けないか。tools/bench-svg/soak-jade.mjs）
        "atlas_textures": gpui::e2e_atlas_textures(),
        // 調べるときだけ（機能 alloc-count）: Rust の生きている割り当て [全部, 1 MiB 以上, 最大]（MiB）。既定の版では null
        "rust_heap": rust_heap(),
        // 前に失敗した物を、もう一度作ろうとして失敗した回数（作り直した回数。0 のままが正しい。vendor/gpui/src/e2e.rs）
        "atlas_repeat_failures": gpui::e2e_atlas_repeat_failure_count(),
        // 割り当てに失敗した物を、時間が過ぎて試し直し、また失敗した回数（vendor/gpui/src/e2e.rs）
        "atlas_retries": gpui::e2e_atlas_retry_count(),
        // 窓の位置と大きさ（OS の窓の外枠。覚えて次の起動で戻すもの。論理ピクセル）
        "window_bounds": window_bounds,
        // 窓の中の大きさ [幅, 高さ]（論理ピクセル。命令 resize で変える）
        "viewport": [f32::from(window.viewport_size().width), f32::from(window.viewport_size().height)],
        // 出したファイル・フォルダを選ぶ画面（出した順。OS の画面は出さない。e2e_outside.rs）
        "picks": picks_json(),
        // E2E のクリップボードの文字（OS のクリップボードは使わない。vendor/gpui/src/e2e.rs）
        "clipboard": gpui::e2e_read_clipboard().and_then(|c| c.text()),
        // 書式付きコピーの HTML（win_clip.rs の write_rich が文字に添える）
        "clipboard_html": gpui::e2e_read_clipboard().and_then(|c| c.metadata().cloned()),
    })
}

/// `core.<名前>` の命令
///   - `set_doc` {text, pos}: 本文を置き換え、本文にフォーカスする（Electron 版の setDoc）
///   - `select` {from, to}: 本文を選び、本文にフォーカスする（Electron 版の select）
///   - `set_clipboard` {text}: E2E のクリップボードに文字を入れる（ほかのアプリでコピーしたのと同じ）
///   - `panic`: アプリをわざと落とす（tools/e2e-lib.test.mjs が、落ちたら NG になることを確かめる）
///   - `pick` {answers}: ファイル・フォルダを選ぶ画面の答えを後ろに並べる（[[パス, …] か null（やめた）, …]）
///   - `set_prefs` {prefs}: 設定を変えて、すぐ画面に当てる（{ 名前: 値 }。Electron 版の prefs.js の setPref。設定の画面を通さない）。
///     テーマ・形も、設定の画面と同じく、入れてからテーマを決め直して描き直す
///   - `zoom` {step}: 本文の倍率を 1 段上げる（1）・下げる（-1）・100% に戻す（0）（Electron 版の zoom.js）。返す値は新しい倍率
///   - `point` {pos}: 本文の位置（UTF-16）にカーソルを描く所 [x, 上, 高さ]（前の描画。その行を描いていなければ null）
///   - `open` {file}: 仮想パスのメモを普通のタブで開く（一覧の行を押すのと同じ開き方。メモ以外のファイルは、ツリーの行を押すのと同じ）
pub(super) fn command(
    app: &mut JadeApp,
    name: &str,
    req: &Value,
    window: &mut Window,
    cx: &mut Context<JadeApp>,
) -> Option<Result<Value, String>> {
    let num = |n: &str| req.get(n).and_then(Value::as_u64).map(|v| v as usize);
    if name == "panic" {
        panic!("E2E: core.panic の命令で、わざと落とした");
    }
    if name == "pick" {
        let Some(list) = req.get("answers").and_then(Value::as_array) else {
            return Some(Err("answers（答えの並び）が要ります".into()));
        };
        let mut book = crate::e2e_outside::book();
        for a in list {
            book.push(a.as_array().map(|paths| {
                paths
                    .iter()
                    .filter_map(Value::as_str)
                    .map(std::path::PathBuf::from)
                    .collect()
            }));
        }
        return Some(Ok(Value::Null));
    }
    if name == "set_prefs" {
        let Some(prefs) = req.get("prefs").and_then(Value::as_object) else {
            return Some(Err("prefs（{ 名前: 値 }）が要ります".into()));
        };
        for (k, v) in prefs {
            crate::prefs::set(k, Some(v.clone()));
        }
        // apply_prefs はテーマも決め直す（設定の画面の apply_theme・apply_shape と同じ結果）
        app.apply_prefs(cx);
        app.redraw_editors(cx);
        app.save_ui(cx);
        cx.notify();
        return Some(Ok(Value::Null));
    }
    if name == "open" {
        // 一覧の行を押さずに開く（実データの点検 tools/realdata/run.mjs が、ツリーで畳まれた・見えていないメモも順に開くため）
        let Some(file) = req.get("file").and_then(Value::as_str) else {
            return Some(Err("file（仮想パス）が要ります".into()));
        };
        if let Some(idx) = app.vault.as_ref().and_then(|v| v.find(file)) {
            app.open_memo_as(idx, Jump::Top, false, cx);
        } else if let Some(idx) = app.files.iter().position(|f| f.file == file) {
            app.open_file(idx, false, window, cx);
        } else {
            return Some(Err(format!("{file} がありません")));
        }
        return Some(Ok(Value::Null));
    }
    if name == "zoom" {
        let step = req.get("step").and_then(Value::as_i64).unwrap_or(0);
        let zoom = if step == 0 {
            1.0
        } else {
            crate::style::step_zoom(app.zoom, step as i32)
        };
        app.set_zoom(zoom, cx);
        return Some(Ok(json!(app.zoom)));
    }
    if name == "set_clipboard" {
        let text = req
            .get("text")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        gpui::e2e_write_clipboard(gpui::ClipboardItem::new_string(text));
        return Some(Ok(Value::Null));
    }
    let Some(editor) = app.doc.as_ref().map(|d| d.editor.clone()) else {
        return Some(Err("メモを開いていません".into()));
    };
    match name {
        "point" => {
            let pos = num("pos").unwrap_or(0);
            return Some(Ok(json!(editor.read(cx).e2e_point(pos))));
        }
        "set_doc" => {
            let text = req
                .get("text")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            editor.update(cx, |e, cx| e.e2e_set_doc(&text, num("pos"), cx));
        }
        "load_doc" => {
            let text = req
                .get("text")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            editor.update(cx, |e, cx| e.e2e_load_doc(&text, cx));
        }
        "select" => {
            let (Some(from), Some(to)) = (num("from"), num("to")) else {
                return Some(Err("from と to が要ります".into()));
            };
            editor.update(cx, |e, cx| e.e2e_select(from, to, cx));
        }
        _ => return None,
    }
    window.focus(&editor.focus_handle(cx));
    Some(Ok(Value::Null))
}

/// 出した選ぶ画面（状態の picks）
fn picks_json() -> Value {
    use crate::e2e_outside::Asked;
    let book = crate::e2e_outside::book();
    Value::Array(
        book.asked()
            .iter()
            .map(|a| match a {
                Asked::Open { folders, multiple, filter, ok_label } => json!({
                    "kind": "open", "folders": folders, "multiple": multiple, "filter": filter, "ok_label": ok_label,
                }),
                Asked::Save { dir, name } => json!({ "kind": "save", "dir": dir, "name": name }),
            })
            .collect(),
    )
}

/// Rust の生きている割り当て（機能 alloc-count のときだけ。crate::alloc_count）
fn rust_heap() -> serde_json::Value {
    #[cfg(feature = "alloc-count")]
    return serde_json::json!(crate::alloc_count::snapshot());
    #[cfg(not(feature = "alloc-count"))]
    serde_json::Value::Null
}
