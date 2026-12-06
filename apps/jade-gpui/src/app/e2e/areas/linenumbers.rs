//! Electron 版の linenumbers.test.js を書き起こしたケース（tools/e2e/cases/linenumbers.test.mjs）が使う、状態と命令。
//! 足し方は tools/e2e/README.md の「状態の出口を足す」。

use super::prelude::*;

/// 状態の `linenumbers` の段（何も出さない。行番号と本文の行の枠は、要素の id（ln-num・ln-row・ln-line）で読む）
pub(super) fn state(
    _app: &mut JadeApp,
    _window: &mut Window,
    _cx: &mut Context<JadeApp>,
) -> Option<Value> {
    None
}

/// `linenumbers.<名前>` の命令は無い（設定を変えるのは core.set_prefs、本文の倍率は core.zoom。lib の app.setPrefs・app.zoom）
pub(super) fn command(
    _app: &mut JadeApp,
    _name: &str,
    _req: &Value,
    _window: &mut Window,
    _cx: &mut Context<JadeApp>,
) -> Option<Result<Value, String>> {
    None
}
