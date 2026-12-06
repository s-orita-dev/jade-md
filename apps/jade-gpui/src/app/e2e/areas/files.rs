//! Electron 版の files.test.js を書き起こしたケース（tools/e2e/cases/files.test.mjs）が使う、状態と命令。
//! 足し方は tools/e2e/README.md の「状態の出口を足す」。

use super::prelude::*;

/// 状態の `files` の段:
///   `save`: 右下の保存の状態の文（Electron 版の .e-save。何も出していなければ null）
///   `outdated`: ほかのアプリで更新された帯を出しているか（.e-outdated）
///   `broken`: 読めないファイルの帯を出しているか（.e-broken）
///   `history`: 「このメモの履歴」の画面に並んだ版の数（画面を出していなければ null。#hist-list li）
pub(super) fn state(
    app: &mut JadeApp,
    _window: &mut Window,
    cx: &mut Context<JadeApp>,
) -> Option<Value> {
    let doc = app.doc.as_ref();
    let save = doc.and_then(|d| {
        let e = d.editor.read(cx);
        crate::doc_stats::save_status(e.is_new, e.is_dirty(), e.last_save.as_ref()).map(|s| s.0)
    });
    let outdated = doc.is_some_and(|d| d.editor.read(cx).outdated().is_some());
    let broken = doc.is_some_and(|d| app.memo_of(d).is_some_and(|m| m.broken));
    let history = app.history.as_ref().map(|h| h.versions.len());
    Some(json!({ "save": save, "outdated": outdated, "broken": broken, "history": history }))
}

/// `files.<名前>` の命令（知らない名前なら None）
pub(super) fn command(
    _app: &mut JadeApp,
    _name: &str,
    _req: &Value,
    _window: &mut Window,
    _cx: &mut Context<JadeApp>,
) -> Option<Result<Value, String>> {
    None
}
