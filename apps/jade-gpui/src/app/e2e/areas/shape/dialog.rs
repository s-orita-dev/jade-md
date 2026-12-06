//! shape.rs の子: ダイアログの部品・強制配色・欄の区切りの線・選択中の示し方・選択中とマウスを乗せた行のケース
//! （tools/e2e/cases/shape-dialog.test.mjs。Electron 版の shape.test.js 478〜1004 行）が使う状態と命令。

use super::super::prelude::*;

/// 状態の `shape.dialog_` の段。
///   `accent`: 今のテーマの強調色（`#rrggbbaa`。painted の色と同じ書き方）。Electron 版のケースが
///   `color: var(--accent)` の仮の要素で読む値で、チェックボックスの塗りと比べる相手にする
pub(super) fn state(
    _app: &mut JadeApp,
    _window: &mut Window,
    _cx: &mut Context<JadeApp>,
) -> Option<Value> {
    Some(json!({ "accent": super::super::super::hex(crate::theme::accent().into()) }))
}

/// `shape.<名前>` の命令のうち、このまとまりのもの（知らない名前なら None）
///   `dialog_import { paths }`: そのファイルを選んだことにして、取り込みの確認の画面を出す
///   （OS のファイルを選ぶ画面を通さない。メニューの「ファイルを取り込む」で選んだ後と同じ道）
pub(super) fn command(
    app: &mut JadeApp,
    name: &str,
    req: &Value,
    _window: &mut Window,
    cx: &mut Context<JadeApp>,
) -> Option<Result<Value, String>> {
    Some(match name {
        "dialog_import" => match req["paths"].as_array() {
            Some(list) => {
                let paths: Vec<std::path::PathBuf> = list
                    .iter()
                    .filter_map(Value::as_str)
                    .map(std::path::PathBuf::from)
                    .collect();
                if paths.is_empty() {
                    Err("paths が空です".into())
                } else {
                    app.start_import(paths, None, cx);
                    Ok(Value::Null)
                }
            }
            None => Err("paths がありません".into()),
        },
        _ => return None,
    })
}
