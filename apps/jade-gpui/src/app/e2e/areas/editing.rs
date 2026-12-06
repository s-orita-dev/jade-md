//! Electron 版の editing.test.js を書き起こしたケース（tools/e2e/cases/editing.test.mjs）が使う、状態と命令。
//! 足し方は tools/e2e/README.md の「状態の出口を足す」。
//! selection.test.mjs のケースも、この状態と命令を使う。

use super::prelude::*;

/// 状態の `editing` の段: 開いているメモの編集欄の中（editor/e2e.rs の e2e_view。メモを開いていなければ None）。
///   lines（描いた行の、画面に出した文字と枠）・kinds（行の種類）・hidden（畳んで隠した行）・folds・
///   completion（補完の候補）・selections（すべての選択）・zoom・cell（編集しているセル）・cells（表示中の表のセルの枠）・find（文書内検索）・
///   menu（本文の右クリックのメニューの項目）。
///   prefs: 本文の表示の設定（設定画面のチェックは、この値から描く。Electron 版の #pref-… の checked）
pub(super) fn state(
    app: &mut JadeApp,
    window: &mut Window,
    cx: &mut Context<JadeApp>,
) -> Option<Value> {
    let editor = app.doc.as_ref()?.editor.clone();
    let mut view = editor.read(cx).e2e_view(window, cx);
    if let Value::Object(map) = &mut view {
        map.insert(
            "prefs".into(),
            json!({
                "alwaysShowMarks": crate::prefs::always_show_marks(),
                "activeLine": crate::prefs::active_line(),
                "lineNumbers": crate::prefs::line_numbers(),
            }),
        );
    }
    Some(view)
}

/// `editing.<名前>` の命令（知らない名前なら None）
///   - `select_ranges` {ranges: [[anchor, head], …]}: いくつもの範囲を選び、本文にフォーカスする（先頭が主の選択）
///   - `format` {label}: 書式の一覧（format.js の COMMANDS にあたる）の項目を実行する（「区切り線」「装飾を解除」など）
///   - `bad_edit` {from, to, text}: 本文のバイトの位置 from..to を text に置き換える口へ、範囲を確かめずに流す（editor の e2e_bad_edit。
///     成り立たない範囲での守り（Buffer::replace の Err・reject_edit）を確かめる。tools/e2e/cases/buffer-guard.test.mjs）
///   - `spoil_next_edit`: 次の置き換え（1 か所でも、まとめてでも）の範囲を本文の外に向ける（editor の e2e_spoil_next_edit）。
///     置換・補完・足したカーソル・行の移動のふつうの操作の道で守りを働かせ、断られた後を確かめる（同じケース）
///   - `clock` {freeze, advance_ms}: 元に戻すのまとめ方が見る時計を止める・進める・動かす（editor/buffer.rs の e2e_clock）。
///     人の速さの間を sleep で作ると、命令が遅れたときに揺れるので、間は時計を進めて作る（tools/e2e/cases/cm-parity-undo.test.mjs）
pub(super) fn command(
    app: &mut JadeApp,
    name: &str,
    req: &Value,
    window: &mut Window,
    cx: &mut Context<JadeApp>,
) -> Option<Result<Value, String>> {
    if name == "clock" {
        let freeze = req.get("freeze").and_then(Value::as_bool).unwrap_or(false);
        let advance = req.get("advance_ms").and_then(Value::as_u64).unwrap_or(0);
        crate::editor::buffer::e2e_clock(freeze, advance);
        return Some(Ok(Value::Null));
    }
    if !matches!(
        name,
        "select_ranges" | "format" | "bad_edit" | "spoil_next_edit"
    ) {
        return None;
    }
    let Some(editor) = app.doc.as_ref().map(|d| d.editor.clone()) else {
        return Some(Err("メモを開いていません".into()));
    };
    let result = match name {
        "spoil_next_edit" => {
            editor.update(cx, |e, _| e.e2e_spoil_next_edit());
            Ok(Value::Null)
        }
        "bad_edit" => {
            let at = |k: &str| req.get(k).and_then(Value::as_u64).unwrap_or(0) as usize;
            let text = req
                .get("text")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            let (from, to) = (at("from"), at("to"));
            editor.update(cx, |e, cx| e.e2e_bad_edit(from, to, &text, cx));
            Ok(Value::Null)
        }
        "select_ranges" => {
            let ranges: Vec<[usize; 2]> = req
                .get("ranges")
                .and_then(|r| serde_json::from_value(r.clone()).ok())
                .unwrap_or_default();
            if ranges.is_empty() {
                return Some(Err("ranges が要ります".into()));
            }
            editor.update(cx, |e, cx| e.e2e_select_ranges(&ranges, cx));
            window.focus(&editor.focus_handle(cx));
            Ok(Value::Null)
        }
        _ => {
            let label = req.get("label").and_then(Value::as_str).unwrap_or("");
            if editor.update(cx, |e, cx| e.e2e_run_format(label, window, cx)) {
                Ok(Value::Null)
            } else {
                Err(format!("書式の一覧に「{label}」がありません"))
            }
        }
    };
    Some(result)
}
