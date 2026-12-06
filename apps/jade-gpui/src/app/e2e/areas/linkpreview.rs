//! Electron 版の linkpreview.test.js を書き起こしたケース（tools/e2e/cases/linkpreview.test.mjs）が使う、状態と命令。
//! 足し方は tools/e2e/README.md の「状態の出口を足す」。

use super::prelude::*;

/// 状態の `linkpreview` の段:
///   `preview`: 開いているメモのリンクのプレビュー（{ shown, target, text, link, area, card }。出していなければ null。editor/assist.rs の e2e_link_preview）。
///     `link` は乗せているリンクの行の四角、`area` は小窓を置く編集欄の四角、`card` は描いた小窓の四角（#link-preview の枠。見えていなければ null）。
///     四角は [左, 上, 幅, 高さ]（ウィンドウの中の論理ピクセル）。`body` は中身の一覧 [描いた高さ, スクロールできる量]（中身が無ければ null）
pub(super) fn state(
    app: &mut JadeApp,
    _window: &mut Window,
    cx: &mut Context<JadeApp>,
) -> Option<Value> {
    let mut preview = app
        .doc
        .as_ref()
        .and_then(|d| d.editor.read(cx).e2e_link_preview(cx));
    // 描いた小窓の四角（置き方の計算の写しではなく、画面に置いた結果。見えていなければ null）
    if let Some(p) = preview.as_mut() {
        let card = gpui::painted_elements()
            .iter()
            .find(|e| e.id == "link-preview")
            .and_then(|e| e.visible)
            .map(|b| [b.origin.x, b.origin.y, b.size.width, b.size.height].map(f32::from));
        p["card"] = json!(card);
    }
    Some(json!({ "preview": preview }))
}

/// `linkpreview.<名前>` の命令は無い（本文の位置は core.point、設定は core.set_prefs。lib の app.charCenter・app.setPrefs）
pub(super) fn command(
    _app: &mut JadeApp,
    _name: &str,
    _req: &Value,
    _window: &mut Window,
    _cx: &mut Context<JadeApp>,
) -> Option<Result<Value, String>> {
    None
}
