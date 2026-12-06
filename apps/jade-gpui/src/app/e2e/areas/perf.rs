//! 性能の測り（tools/perf/run.mjs。Electron 版の test/perf の書き起こし）が使う命令。状態の段は持たない。
//! 時間は、mod.rs の `timed` で包んで測る（処理の時間と、その後に描いた 1 コマの時間）。

use super::prelude::*;

pub(super) fn state(
    _app: &mut JadeApp,
    _window: &mut Window,
    _cx: &mut Context<JadeApp>,
) -> Option<Value> {
    None
}

/// `perf.<名前>` の命令
///   - `focus_toggle`: フォーカスを、本文の編集欄と一覧の検索欄の間で動かす（Electron 版の focusMs。動かした先を返す）
///   - `reload`: フォルダを読み直す（外のアプリでファイルが変わったときと同じ読み直し）
///   - `loading`: 読み直しの途中か
pub(super) fn command(
    app: &mut JadeApp,
    name: &str,
    _req: &Value,
    window: &mut Window,
    cx: &mut Context<JadeApp>,
) -> Option<Result<Value, String>> {
    match name {
        "focus_toggle" => {
            let Some(editor) = app.doc.as_ref().map(|d| d.editor.focus_handle(cx)) else {
                return Some(Err("メモを開いていません".into()));
            };
            let to = if editor.contains_focused(window, cx) {
                window.focus(&app.search.focus_handle(cx));
                "search"
            } else {
                window.focus(&editor);
                "editor"
            };
            cx.notify();
            Some(Ok(json!(to)))
        }
        "reload" => {
            app.start_loading(cx);
            Some(Ok(Value::Null))
        }
        "loading" => Some(Ok(json!(app.reloading))),
        _ => None,
    }
}
