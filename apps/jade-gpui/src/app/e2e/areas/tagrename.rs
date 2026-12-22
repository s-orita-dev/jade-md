//! Electron 版の tagrename.test.js を書き起こしたケース（tools/e2e/cases/tagrename.test.mjs）が使う、状態と命令。
//! 足し方は tools/e2e/README.md の「状態の出口を足す」。

use super::prelude::*;

/// 状態の `tagrename` の段
///   - `dialog`: タグの名前を変える確認の画面（Electron 版の #tagrename-dialog）。出ていなければ null。
///     { from: 「#infra」, to: 入れた名前, children: 子のタグを選ぶ欄があるか, summary: 書き換える数, msg: 名前の確かめの文,
///     skip: 未保存の編集があるため変えないメモ, applyDisabled: 「名前を変える」を押せないか }
///   - `editor_menu`: 本文の右クリックのメニューの、上の段の項目（出ていなければ null。Electron 版の #ctxmenu .ctx-item）
pub(super) fn state(
    app: &mut JadeApp,
    _window: &mut Window,
    cx: &mut Context<JadeApp>,
) -> Option<Value> {
    let dialog = app.rename.as_ref().and_then(|r| {
        let to = r.input.read(cx).text().to_owned();
        let v = r.tag.as_ref()?.e2e_view(&to);
        Some(json!({
            "from": format!("#{}", v.from),
            "to": to,
            "children": v.children.is_some(),
            "summary": v.summary,
            "msg": v.msg,
            "skip": v.skip,
            "applyDisabled": !v.can_apply,
        }))
    });
    let editor_menu = app
        .doc
        .as_ref()
        .and_then(|d| d.editor.read(cx).e2e_context_menu());
    // 出ているお知らせの文（重ねて残しているものから、いちばん下の今のものまで。Electron 版の #toast .toast-item）
    let toasts: Vec<String> = app
        .notice_clock
        .older()
        .iter()
        .map(|t| t.text.clone())
        .chain(app.notice.clone())
        .collect();
    Some(json!({ "dialog": dialog, "editor_menu": editor_menu, "toasts": toasts }))
}

/// `tagrename.<名前>` の命令（知らない名前なら None）
///   - `row` {tag}: サイドバーのタグ欄の、そのタグの行の要素の id（`#tag-…`。app/side_panes.rs の pane_row の id）
///   - `open` {tag}: タグの名前を変える画面を開く（スクロールバーのケースが、書き換えるメモの一覧を測る。scrollbar-drag-panels）
pub(super) fn command(
    app: &mut JadeApp,
    name: &str,
    req: &Value,
    window: &mut Window,
    cx: &mut Context<JadeApp>,
) -> Option<Result<Value, String>> {
    match name {
        "open" => Some(match req.get("tag").and_then(Value::as_str) {
            Some(t) => {
                app.open_tag_rename(t.to_owned(), window, cx);
                Ok(Value::Null)
            }
            None => Err("tag が要ります".into()),
        }),
        "row" => {
            let Some(tag) = req.get("tag").and_then(Value::as_str) else {
                return Some(Err("tag が要ります".into()));
            };
            // 行の id は、タグの名前を小文字にしたものから作る（side_panes.rs の render の key）
            Some(Ok(json!(format!(
                "#tag-{}",
                stable_id(&tag.to_lowercase())
            ))))
        }
        _ => None,
    }
}
