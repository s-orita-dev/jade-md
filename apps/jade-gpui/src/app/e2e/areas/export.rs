//! Electron 版の export.test.js を書き起こしたケース（tools/e2e/cases/export.test.mjs）が使う、状態と命令。
//! 足し方は tools/e2e/README.md の「状態の出口を足す」。

use super::prelude::*;

/// 状態の `export` の段:
///   `busy`: 処理中の箱の文（「書き出しています…」。箱を出していなければ null。Electron 版の #busy-dialog）
pub(super) fn state(
    app: &mut JadeApp,
    _window: &mut Window,
    _cx: &mut Context<JadeApp>,
) -> Option<Value> {
    Some(json!({ "busy": app.busy.as_ref().map(|b| b.e2e_label()) }))
}

/// `export.<名前>` の命令（知らない名前なら None）
pub(super) fn command(
    _app: &mut JadeApp,
    _name: &str,
    _req: &Value,
    _window: &mut Window,
    _cx: &mut Context<JadeApp>,
) -> Option<Result<Value, String>> {
    None
}
