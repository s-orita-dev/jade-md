//! Electron 版の palette.test.js を書き起こしたケース（tools/e2e/cases/palette.test.mjs）が使う、状態と命令。
//! 足し方は tools/e2e/README.md の「状態の出口を足す」。

use super::prelude::*;

/// 状態の `palette` の段: コマンドパレット・Ctrl+P の欄が開いているとき、候補の並び（Electron 版の #cmd-list li）。
///   `items`: [{ t: 名前, recent: 「最近使った」が添えてあるか }]、`cursor`: 選んでいる候補の番号
pub(super) fn state(
    app: &mut JadeApp,
    _window: &mut Window,
    cx: &mut Context<JadeApp>,
) -> Option<Value> {
    let quick = app.quick.as_ref()?;
    // 「>」で始まればコマンド、そうでなければメモ（見出しへの移動の @・# は、まだ出さない）
    let command = quick.input.read(cx).text().starts_with('>');
    let items: Vec<Value> = quick
        .items
        .iter()
        .enumerate()
        .filter_map(|(i, &idx)| {
            let t = if command {
                match crate::palette::pick(idx, &quick.subs)? {
                    crate::palette::Pick::Command(c) => c.label.to_owned(),
                    crate::palette::Pick::Sub(s) => s.label(),
                }
            } else {
                app.vault.as_ref()?.memos().get(idx)?.title.clone()
            };
            Some(json!({ "t": t, "recent": i < quick.pinned }))
        })
        .collect();
    Some(json!({ "items": items, "cursor": quick.cursor }))
}

/// `palette.<名前>` の命令（知らない名前なら None）
///   - `panes`: ペインの数（分割していれば 2。Electron 版の window.__km.state.panes.length）
pub(super) fn command(
    app: &mut JadeApp,
    name: &str,
    _req: &Value,
    _window: &mut Window,
    _cx: &mut Context<JadeApp>,
) -> Option<Result<Value, String>> {
    match name {
        "panes" => Some(Ok(json!(if app.other.is_some() { 2 } else { 1 }))),
        _ => None,
    }
}
