//! Electron 版の lock.test.js を書き起こしたケース（tools/e2e/cases/lock.test.mjs）が使う、状態と命令。
//! 足し方は tools/e2e/README.md の「状態の出口を足す」。

use super::prelude::*;

/// 状態の `lock` の段（Electron 版の look() にあたるもの）
///   - `tabs`: タブごとの閲覧専用（core の tabs と同じ並び。Electron 版の .tab.locked）
///   - `status`: 本文の右下の保存の状態の文字（Electron 版の .e-save。帯の設定のときは帯の文字の扱いが違うので、帯でないときの文字）
///   - `title_editable`: 題の欄を書き換えられるか（app/render.rs の title_editable。Electron 版の .e-title の readOnly の逆）
///   - `history`: 「このメモの履歴」の画面 { restorable: 「この版に戻す」を押せるか, reason: 押せない理由を出しているか }（開いていなければ null）
///   - `accent`: 強調色（#rrggbbaa）。`accent_text`: 字・細い印の強調色（鍵のボタンを押してある見た目は、鍵の印をこの色で描く。Electron 版の aria-pressed は --accent。R173）
///   - `editor`: 編集欄の見え方（share.rs の editor_view）
pub(super) fn state(
    app: &mut JadeApp,
    _window: &mut Window,
    cx: &mut Context<JadeApp>,
) -> Option<Value> {
    let tabs: Vec<bool> = app
        .tabs
        .items()
        .iter()
        .map(|t| t.id.read(cx).is_locked())
        .collect();
    let doc = app.doc.as_ref().map(|d| {
        let e = d.editor.read(cx);
        let status = crate::doc_stats::save_status(e.is_new, e.is_dirty(), e.last_save.as_ref());
        let tip = crate::doc_stats::save_status_tip(e.is_new, e.is_dirty(), e.last_save.as_ref());
        let (status, _) = crate::doc_stats::with_lock(status, tip, e.is_locked());
        let broken = app.memo_idx(d).is_some_and(|idx| app.memo_broken(idx));
        json!({
            "status": status.map(|(t, _)| t),
            "title_editable": crate::app::render::title_editable(broken, e.is_locked(), crate::share::is_sharing()),
        })
    });
    let history = app.history.as_ref().map(|h| {
        // history.rs の render と同じ見方（ほかのアプリでの更新との差分は、閲覧専用でも読み直せる）
        let locked = !h.outdated && h.editor.read(cx).is_locked();
        json!({ "restorable": !locked, "reason": locked })
    });
    Some(json!({
        "tabs": tabs,
        "status": doc.as_ref().and_then(|d| d.get("status").cloned()),
        "title_editable": doc.as_ref().and_then(|d| d.get("title_editable").cloned()),
        "history": history,
        "accent": super::super::hex(crate::theme::accent().into()),
        // （jade-rs）鍵の印などの字・細い印の色（--accent-text。R173）
        "accent_text": super::super::hex(crate::theme::accent_text().into()),
        "editor": super::share::editor_view(app, cx),
    }))
}

/// `lock.<名前>` の命令（知らない名前なら None）
pub(super) fn command(
    _app: &mut JadeApp,
    _name: &str,
    _req: &Value,
    _window: &mut Window,
    _cx: &mut Context<JadeApp>,
) -> Option<Result<Value, String>> {
    None
}
