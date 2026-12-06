//! Electron 版の wikiheading.test.js を書き起こしたケース（tools/e2e/cases/wikiheading.test.mjs）が使う、状態と命令。
//! 足し方は tools/e2e/README.md の「状態の出口を足す」。

use super::prelude::*;

/// 状態の `wikiheading` の段: 出ている補完の候補の名前（`completion`。Electron 版の .cm-tooltip-autocomplete li。
///   出ていなければ null）。メモを開いていなければ None
pub(super) fn state(
    app: &mut JadeApp,
    _window: &mut Window,
    cx: &mut Context<JadeApp>,
) -> Option<Value> {
    let doc = app.doc.as_ref()?;
    Some(json!({ "completion": doc.editor.read(cx).e2e_completion() }))
}

/// `wikiheading.<名前>` の命令は無い（本文の位置は core.point。lib の app.point）
pub(super) fn command(
    _app: &mut JadeApp,
    _name: &str,
    _req: &Value,
    _window: &mut Window,
    _cx: &mut Context<JadeApp>,
) -> Option<Result<Value, String>> {
    None
}
