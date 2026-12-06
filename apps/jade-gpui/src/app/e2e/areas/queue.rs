//! 保存の列（save_queue.rs）と、開いている編集欄の保存の印（editor/save_state.rs）を出す。無作為の操作（tools/e2e/random/app.mjs）が、
//! 毎回の確かめで「保存を頼んだのに列に無い・列にあるのに進まない・書き終えたのに印が落ちない」を見つける（R162 の 3）。

use super::prelude::*;

/// 状態の `queue` の段: { pending, done, running_ms, editors: [{ file, dirty, writing, held, again, busy_ms }] }
pub(super) fn state(
    app: &mut JadeApp,
    _window: &mut Window,
    cx: &mut Context<JadeApp>,
) -> Option<Value> {
    let (pending, done, running_ms) = crate::save_queue::e2e_status();
    let mut editors: Vec<Value> = app
        .editors
        .values()
        .map(|o| {
            let e = o.editor.read(cx);
            let (writing, held, again, busy_ms) = e.e2e_saving();
            json!({
                "file": e.file,
                "dirty": e.is_dirty(),
                "writing": writing,
                "held": held,
                "again": again,
                "busy_ms": busy_ms,
            })
        })
        .collect();
    editors.sort_by(|a, b| a["file"].as_str().cmp(&b["file"].as_str()));
    Some(json!({
        "pending": pending,
        "done": done,
        "running_ms": running_ms,
        "editors": editors,
    }))
}

/// `queue.<名前>` の命令（無い）
pub(super) fn command(
    _app: &mut JadeApp,
    _name: &str,
    _req: &Value,
    _window: &mut Window,
    _cx: &mut Context<JadeApp>,
) -> Option<Result<Value, String>> {
    None
}
