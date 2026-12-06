//! Electron 版の tablesort.test.js を書き起こしたケース（tools/e2e/cases/tablesort.test.mjs）が使う、状態と命令。
//! 足し方は tools/e2e/README.md の「状態の出口を足す」。

use super::prelude::*;

/// 状態の `tablesort` の段: 表示中の表の右クリックのメニュー（`table_menu`: 項目の名前。区切りは「-」。i 番目の項目は
///   `#table-menu-{i}`。出ていなければ null）。メモを開いていなければ None
pub(super) fn state(
    app: &mut JadeApp,
    _window: &mut Window,
    cx: &mut Context<JadeApp>,
) -> Option<Value> {
    let doc = app.doc.as_ref()?;
    Some(json!({ "table_menu": doc.editor.read(cx).e2e_table_menu() }))
}

/// `tablesort.<名前>` の命令（知らない名前なら None）
pub(super) fn command(
    _app: &mut JadeApp,
    _name: &str,
    _req: &Value,
    _window: &mut Window,
    _cx: &mut Context<JadeApp>,
) -> Option<Result<Value, String>> {
    None
}
