//! Electron 版の tabname.test.js を書き起こしたケース（tools/e2e/cases/tabname.test.mjs）が使う、状態と命令。
//! 足し方は tools/e2e/README.md の「状態の出口を足す」。

use super::prelude::*;

/// 状態の `tabname` の段（何も出さなければ None）
pub(super) fn state(
    _app: &mut JadeApp,
    _window: &mut Window,
    _cx: &mut Context<JadeApp>,
) -> Option<Value> {
    None
}

/// `tabname.<名前>` の命令（知らない名前なら None）
///   - `activate_other` { index }: もう一方のペインの index 番目のタブを、ペインを替えずに activate_tab する（タブを押した手が、
///     描き直す前の古い画面に届いて、操作中のペインが押したタブのペインと食い違ったときと同じ。2026-12-02 のユーザーの試しで、
///     同じ無題が両方のペインのタブに入った。cases/pane-drag.test.mjs）
pub(super) fn command(
    app: &mut JadeApp,
    name: &str,
    req: &Value,
    _window: &mut Window,
    cx: &mut Context<JadeApp>,
) -> Option<Result<Value, String>> {
    match name {
        "activate_other" => {
            let index = req.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
            let Some(editor) = app
                .other
                .as_ref()
                .and_then(|p| p.tabs.items().get(index))
                .map(|t| t.id.clone())
            else {
                return Some(Err(format!(
                    "もう一方のペインに {index} 番目のタブがありません"
                )));
            };
            app.activate_tab(editor, cx);
            Some(Ok(Value::Null))
        }
        _ => None,
    }
}
