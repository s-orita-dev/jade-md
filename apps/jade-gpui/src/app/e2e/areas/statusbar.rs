//! Electron 版の statusbar.test.js を書き起こしたケース（tools/e2e/cases/statusbar.test.mjs）が使う、状態と命令。
//! 足し方は tools/e2e/README.md の「状態の出口を足す」。
//!
//! 帯と中の項目の枠は、描画のコードで付けた id（e-status・e-mode・e-save・e-zoom・e-count。app/panes.rs・ledger.rs）で読む。
//! 描いた字は中身の文字を持たないので、項目の文字はここで、描画（panes.rs の render_doc_footer・render_status_bar）と同じ材料から出す。
//! ケースは、文字の数と、その項目の枠の中に描いた字の数が合うことも見る。

use super::prelude::*;

/// 状態の `statusbar` の段: `{ on: 設定「状態の帯」, split: 分割しているか, panes: [{ pane, mode, save, zoom, count }] }`。
///   `pane`: ペインの要素の id（pane-l・pane-r）。`mode`: 左端の札（帯のときだけ。編集・閲覧専用）、
///   `save`: 保存の状態（出していなければ null）、`zoom`: 倍率（100% のときは null）、`count`: 文字数・行数、
///   `body`: 本文のスクロールする所の枠
pub(super) fn state(
    app: &mut JadeApp,
    _window: &mut Window,
    cx: &mut Context<JadeApp>,
) -> Option<Value> {
    let on = crate::prefs::status_bar();
    let pct = (app.zoom * 100.0).round();
    let zoom = (pct != 100.0).then(|| format!("{pct}%"));
    // 操作中のペインは、左が操作中なら pane-l（panes.rs の render_pane の id）
    let (mine, theirs) = if app.active_left {
        ("pane-l", "pane-r")
    } else {
        ("pane-r", "pane-l")
    };
    let docs = [(mine, app.doc.as_ref())]
        .into_iter()
        .chain(app.other.as_ref().map(|o| (theirs, o.doc.as_ref())));
    let panes: Vec<Value> = docs
        .filter_map(|(pane, doc)| {
            let e = doc?.editor.read(cx);
            if e.is_image_tab() {
                return None;
            }
            let (chars, lines, selected) = e.doc_stats();
            let status =
                crate::doc_stats::save_status(e.is_new, e.is_dirty(), e.last_save.as_ref());
            let locked = e.is_locked();
            let (mode, save) = if on {
                let save = status.map_or_else(|| "保存済み".to_owned(), |(t, _)| t);
                (Some(if locked { "閲覧専用" } else { "編集" }), Some(save))
            } else {
                let (status, _) = crate::doc_stats::with_lock(status, None, locked);
                (None, status.map(|(t, _)| t))
            };
            Some(json!({
                "pane": pane,
                "mode": mode,
                "save": save,
                "zoom": zoom,
                "count": crate::doc_stats::stats_text(chars, lines, selected),
                // 本文のスクロールする所の、前の描画での枠（Electron 版の .e-scroll。[左, 上, 幅, 高さ]）
                "body": super::super::bounds_json(e.list_state().viewport_bounds()),
            }))
        })
        .collect();
    // split: 分割しているか（Electron 版の window.__km.state.panes.length === 2）
    // 窓の中の大きさは core の viewport
    Some(json!({ "on": on, "split": app.other.is_some(), "panes": panes }))
}

/// `statusbar.<名前>` の命令は無い（設定は core.set_prefs、本文の倍率は core.zoom、窓の大きさは core の resize。
///   lib の app.setPrefs・app.zoom・app.resize）
pub(super) fn command(
    _app: &mut JadeApp,
    _name: &str,
    _req: &Value,
    _window: &mut Window,
    _cx: &mut Context<JadeApp>,
) -> Option<Result<Value, String>> {
    None
}
