//! shape.rs の子: 帳面のまとまり（Electron 版 shape.test.js の「帳面の道具立て」「帳面: 選択・コールアウト・レ点・題」。
//! tools/e2e/cases/shape-ledger.test.mjs）が使う状態と命令。
//! 色と寸法は、ケースが描いた結果（painted・target）から読む。ここは、描いた結果に出ない物と、ケースから開けない画面を開く口だけを持つ。

use std::path::PathBuf;

use super::super::prelude::*;

/// 状態の `shape.ledger_` の段:
///   `ui_size`・`doc_size`: 画面・本文の文字の大きさの設定（px）、`marks`: 記号を常に表示する設定、
///   `import`: 取り込みの確認が開いているか、`history`: 履歴の画面が開いているか
pub(super) fn state(
    app: &mut JadeApp,
    _window: &mut Window,
    _cx: &mut Context<JadeApp>,
) -> Option<Value> {
    Some(json!({
        "ui_size": crate::prefs::f64_or("uiSize", 14.0),
        "doc_size": crate::prefs::f64_or("docSize", 16.0),
        "marks": crate::prefs::always_show_marks(),
        "import": app.import.is_some(),
        "history": app.history.is_some(),
    }))
}

/// `shape.<名前>` の命令のうち、このまとまりのもの（知らない名前なら None）
///   `ledger_set_pref { key, value }`: 設定を 1 つ変える（Electron 版の setPref。uiSize・alwaysShowMarks に使う）
///   `ledger_import { path }`: そのファイルを取り込む確認を開く（OS のファイルを選ぶ画面の代わり。importer.js の取り込み）
///   `ledger_history`: 開いているメモの履歴の画面を開く（Electron 版の履歴のダイアログ）
///   `ledger_ask { message, title? }`: 確認の画面を開き、答えを待たずに返す（Electron 版の dialogs.js の ask）
pub(super) fn command(
    app: &mut JadeApp,
    name: &str,
    req: &Value,
    window: &mut Window,
    cx: &mut Context<JadeApp>,
) -> Option<Result<Value, String>> {
    Some(match name {
        "ledger_set_pref" => match req["key"].as_str() {
            Some(key) => {
                crate::prefs::set(key, Some(req["value"].clone()));
                app.apply_prefs(cx);
                app.save_ui(cx);
                app.redraw_editors(cx);
                cx.notify();
                Ok(Value::Null)
            }
            None => Err("key がありません".into()),
        },
        "ledger_import" => match req["path"].as_str() {
            Some(path) => {
                app.start_import(vec![PathBuf::from(path)], None, cx);
                Ok(Value::Null)
            }
            None => Err("path がありません".into()),
        },
        "ledger_history" => {
            app.open_history(window, cx);
            Ok(Value::Null)
        }
        "ledger_ask" => match req["message"].as_str() {
            Some(message) => {
                // 答えはケースがボタンを押して決める。受け手を捨てても、確認の画面は答えるまで出たまま。
                //   title があれば題を付ける（Electron 版の ask(message, { title })）
                let title = req["title"].as_str().map(str::to_owned);
                drop(app.ask_titled(message, title, &["OK"], false, window, cx));

                Ok(Value::Null)
            }
            None => Err("message がありません".into()),
        },
        _ => return None,
    })
}
