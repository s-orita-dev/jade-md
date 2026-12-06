//! Electron 版の errorlog.test.js を書き起こしたケース（tools/e2e/cases/errorlog.test.mjs）が使う、状態と命令。
//! 足し方は tools/e2e/README.md の「状態の出口を足す」。

use super::prelude::*;

/// 状態の `errorlog` の段（何も出さなければ None）
pub(super) fn state(
    _app: &mut JadeApp,
    _window: &mut Window,
    _cx: &mut Context<JadeApp>,
) -> Option<Value> {
    None
}

/// `errorlog.<名前>` の命令
///   - `raise`: Electron 版のケースが画面側で起こす 3 つのエラーに当たるものを、jade-rs で起こす。
///     ・未処理の例外 → 画面のスレッドでの panic（catch_unwind で受けて、アプリは落とさない）
///     ・Promise の失敗（あとで起きる失敗） → 別のスレッドでの panic
///     ・console.error → errlog::record("error", …)（jade-rs のコードが、予期しない失敗を書く道）
///     どれも errlog.rs の記録の道（panic のフック・record）を通る
pub(super) fn command(
    _app: &mut JadeApp,
    name: &str,
    _req: &Value,
    _window: &mut Window,
    _cx: &mut Context<JadeApp>,
) -> Option<Result<Value, String>> {
    if name != "raise" {
        return None;
    }
    let main = std::panic::catch_unwind(|| panic!("わざと起こした例外"));
    let worker = std::thread::spawn(|| panic!("わざと失敗させた Promise")).join();
    crate::errlog::record("error", r#"わざと書いたエラー {"code":42}"#);
    // どちらも panic したはず（しなければ、ケースの前提が崩れている）
    if main.is_ok() || worker.is_ok() {
        return Some(Err("panic が起きませんでした".into()));
    }
    Some(Ok(Value::Null))
}
