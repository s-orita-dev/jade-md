//! Electron 版の calloutfold.test.js を書き起こしたケース（tools/e2e/cases/calloutfold.test.mjs）が使う、状態と命令。
//! 足し方は tools/e2e/README.md の「状態の出口を足す」。

use super::prelude::*;

/// 状態の `calloutfold` の段: 開いているメモの本文のうち、畳まずに出している行（`shown`。Electron 版の
///   contentDOM.textContent にあたる。行は改行でつなぐ）。メモを開いていなければ None
pub(super) fn state(
    app: &mut JadeApp,
    _window: &mut Window,
    cx: &mut Context<JadeApp>,
) -> Option<Value> {
    let doc = app.doc.as_ref()?;
    Some(json!({ "shown": doc.editor.read(cx).e2e_shown_text() }))
}

/// `calloutfold.<名前>` の命令（知らない名前なら None）
pub(super) fn command(
    _app: &mut JadeApp,
    _name: &str,
    _req: &Value,
    _window: &mut Window,
    _cx: &mut Context<JadeApp>,
) -> Option<Result<Value, String>> {
    None
}
