//! Electron 版の status.test.js を書き起こしたケース（tools/e2e/cases/status.test.mjs）が使う、状態と命令。
//! 足し方は tools/e2e/README.md の「状態の出口を足す」。

use super::prelude::*;

/// 状態の `status` の段:
/// - `marks`: 一覧のメモの行の印。「題:状態（薄いなら *）」。印の無い行は「題:-」。題の順（Electron 版の marks()）。
///   印と薄さは、sidebar.rs の TreeRow::Memo を描く所と同じ決め方（vault.status_of・完了と中止は薄い）
/// - `pane`: サイドバーのステータスの欄の行「名前 件数（絞り込み中なら *）」。欄が出ていなければ null
///   （side_panes.rs の status_pane と同じ決め方: 件数が 1 以上の状態だけ。絞り込み中は status: の値か名前）
/// - `chip`: 開いているメモのタイトルの下のステータスの札の名前（押せないなら末尾に !）。札が無ければ null
/// - `add`: 「+ ステータス」を出しているか
/// - `row`: タイトルの下の欄に並ぶ物の文字（札・#タグ・「+ タグ」）。欄ごと出ていなければ null
/// - `tag_input`: タグの入力欄を出していれば、その文字
///   （chip・add・row は tag_field.rs の render_tag_field と同じ決め方）
pub(super) fn state(
    app: &mut JadeApp,
    _window: &mut Window,
    cx: &mut Context<JadeApp>,
) -> Option<Value> {
    let vault = app.vault.clone()?;
    let mut marks: Vec<String> = app
        .tree_rows
        .iter()
        .filter_map(|r| match r {
            TreeRow::Memo { idx, .. } => {
                let m = vault.memos().get(*idx)?;
                let st = vault.status_of(*idx);
                let dim = matches!(st, Some(Status::Done | Status::Dropped));
                Some(format!(
                    "{}:{}{}",
                    m.title,
                    st.map_or("-", |s| s.key()),
                    if dim { "*" } else { "" }
                ))
            }
            _ => None,
        })
        .collect();
    marks.sort();
    let query = app.search.read(cx).text().to_owned();
    let used: Vec<(Status, usize)> = app
        .status_counts
        .iter()
        .copied()
        .filter(|(_, n)| *n > 0)
        .collect();
    let pane = (!used.is_empty()).then(|| {
        used.iter()
            .map(|(s, n)| {
                let active = query
                    .split_whitespace()
                    .filter_map(|t| t.strip_prefix("status:"))
                    .any(|v| v == s.key() || v == s.search_name());
                format!("{} {n}{}", s.search_name(), if active { " *" } else { "" })
            })
            .collect::<Vec<_>>()
    });
    let open = app.doc.as_ref().and_then(|d| app.memo_idx(d));
    let (chip, add, row) = match open {
        Some(idx) => {
            let status = vault.status_of(idx);
            let uses_status = app.status_counts.iter().any(|(_, n)| *n > 0);
            let locked = app.meta_locked_reason(idx, cx).is_some();
            let chip =
                status.map(|s| format!("{}{}", s.search_name(), if locked { "!" } else { "" }));
            let add = status.is_none() && uses_status && !locked;
            let mut row: Vec<String> = Vec::new();
            if let Some(s) = status {
                row.push(s.search_name().to_owned());
            } else if add {
                row.push("+ ステータス".to_owned());
            }
            if !locked {
                row.extend(app.meta_tags_of(idx).into_iter().map(|t| format!("#{t}")));
                if app.tag_add.is_none() {
                    row.push("+ タグ".to_owned());
                }
            }
            let row = (!row.is_empty() || app.tag_add.is_some()).then_some(row);
            (chip, add, row)
        }
        None => (None, false, None),
    };
    let tag_input = app.tag_add.as_ref().map(|t| t.e2e_text(cx));
    Some(json!({
        "marks": marks,
        "pane": pane,
        "chip": chip,
        "add": add,
        "row": row,
        "tag_input": tag_input,
    }))
}

/// `status.<名前>` の命令（知らない名前なら None）
pub(super) fn command(
    _app: &mut JadeApp,
    _name: &str,
    _req: &Value,
    _window: &mut Window,
    _cx: &mut Context<JadeApp>,
) -> Option<Result<Value, String>> {
    None
}
