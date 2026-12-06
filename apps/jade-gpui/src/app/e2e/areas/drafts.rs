//! Electron 版の drafts.test.js を書き起こしたケース（tools/e2e/cases/drafts.test.mjs）が使う、状態と命令。
//! 足し方は tools/e2e/README.md の「状態の出口を足す」。

use super::prelude::*;

/// 状態の `drafts` の段
///   - `orphans`: 元のファイルが見つからず、新しいメモとして戻した下書き（Electron 版の state.edits の orphan）。
///     [{ file: 元のファイル（仮想パス）, title: 題の欄, body: 本文, new: 新しいメモ（まだ保存していない）か, open: タブがあるか }]
///   - `tabs`: 開いているタブ [{ file, body, new, title }]（出していないタブの本文も読む。title は題の欄）
///   - `errors`: 今出ている、閉じるまで残すエラーのお知らせ（Electron 版の .toast-item.error）
pub(super) fn state(
    app: &mut JadeApp,
    _window: &mut Window,
    cx: &mut Context<JadeApp>,
) -> Option<Value> {
    let orphans: Vec<Value> = app
        .orphan_drafts
        .iter()
        .map(|o| {
            let (file, editor) = o.e2e_view();
            let e = editor.read(cx);
            json!({
                "file": file,
                "title": e.title_input().read(cx).text(),
                "body": e.body_text(),
                "new": e.is_new,
                "open": app.tabs.items().iter().any(|t| &t.id == editor),
            })
        })
        .collect();
    // 開いているタブの本文（出していないタブも。Electron 版の state.edits の doc）
    let tabs: Vec<Value> = app
        .tabs
        .items()
        .iter()
        .map(|t| {
            let e = t.id.read(cx);
            json!({
                "file": e.file,
                "body": e.body_text(),
                "new": e.is_new,
                "title": e.title_input().read(cx).text(),
            })
        })
        .collect();
    Some(json!({
        "orphans": orphans,
        "tabs": tabs,
        "errors": app.notice_clock.e2e_errors(),
    }))
}

/// `drafts.<名前>` の命令（知らない名前なら None）
pub(super) fn command(
    _app: &mut JadeApp,
    _name: &str,
    _req: &Value,
    _window: &mut Window,
    _cx: &mut Context<JadeApp>,
) -> Option<Result<Value, String>> {
    None
}
