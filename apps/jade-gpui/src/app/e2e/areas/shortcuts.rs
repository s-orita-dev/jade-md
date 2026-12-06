//! Electron 版の shortcuts.test.js を書き起こしたケース（tools/e2e/cases/shortcuts.test.mjs）が使う、状態と命令。
//! 足し方は tools/e2e/README.md の「状態の出口を足す」。

use super::prelude::*;

/// 状態の `shortcuts` の段:
///   `sidebar`: サイドバーを出しているか（Electron 版の body.sidebar-collapsed の逆）
///   `panes`: ペインの数（分割していれば 2。Electron 版の state.panes.length）
///   `zoom`: 本文の倍率（1.0 が 100%。右下の倍率の札の元）
pub(super) fn state(
    app: &mut JadeApp,
    _window: &mut Window,
    _cx: &mut Context<JadeApp>,
) -> Option<Value> {
    Some(json!({
        "sidebar": app.show_sidebar,
        "panes": 1 + usize::from(app.other.is_some()),
        "zoom": app.zoom,
    }))
}

/// `shortcuts.<名前>` の命令（知らない名前なら None）
pub(super) fn command(
    _app: &mut JadeApp,
    _name: &str,
    _req: &Value,
    _window: &mut Window,
    _cx: &mut Context<JadeApp>,
) -> Option<Result<Value, String>> {
    None
}
