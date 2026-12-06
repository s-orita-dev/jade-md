//! Electron 版の search.test.js を書き起こしたケース（tools/e2e/cases/search.test.mjs）が使う、状態と命令。
//! 足し方は tools/e2e/README.md の「状態の出口を足す」。

use super::prelude::*;

/// 状態の `search` の段は出さない（上の段の `search` が検索欄の文字なので、同じ名前の段を出すと消してしまう）。
/// 検索欄の下の案内は、状態の `sidebar.search_errors` に出す（areas/sidebar.rs）
pub(super) fn state(
    _app: &mut JadeApp,
    _window: &mut Window,
    _cx: &mut Context<JadeApp>,
) -> Option<Value> {
    None
}

/// `search.<名前>` の命令（知らない名前なら None）
///   - `set` {q}: 検索欄の文字を q にする（Electron 版の、#search に value を入れて input を送るのと同じ。絞り込みも打ったときと同じ道を通る）
pub(super) fn command(
    app: &mut JadeApp,
    name: &str,
    req: &Value,
    _window: &mut Window,
    cx: &mut Context<JadeApp>,
) -> Option<Result<Value, String>> {
    match name {
        "set" => {
            let q = req
                .get("q")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            app.search.update(cx, |input, cx| input.set_text(q, cx));
            Some(Ok(Value::Null))
        }
        _ => None,
    }
}
