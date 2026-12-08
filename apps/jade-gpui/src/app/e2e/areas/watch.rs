//! Electron 版の watch.test.js を書き起こしたケース（tools/e2e/cases/watch.test.mjs）が使う、状態と命令。
//! 足し方は tools/e2e/README.md の「状態の出口を足す」。

use super::prelude::*;

/// 状態の `watch` の段
///   - `cache_save_pending`: 一覧の控え（scan_cache.rs）を書く予約があり、まだ書いていないか（loading.rs の schedule_cache_save）
///   - `reloading`: フォルダを読み直している最中か
///   - `load_seq`・`load_done`: 始めた読み直しの数と、終わった読み直しの番号
///   - `last_reread`: 直近の読み直しで実際に読んだファイルの数（変わっていないファイルは読まない）
///   - `missing`: 監視を始められず、始め直しを待っているルートの名前（監視していなければ null）
pub(super) fn state(
    app: &mut JadeApp,
    _window: &mut Window,
    _cx: &mut Context<JadeApp>,
) -> Option<Value> {
    let missing = app.watcher.as_ref().map(|w| {
        w.missing_roots()
            .into_iter()
            .map(|r| r.name)
            .collect::<Vec<_>>()
    });
    Some(json!({
        "cache_save_pending": app.cache_save_pending,
        "reloading": app.reloading,
        "load_seq": app.load_seq,
        "load_done": app.load_done,
        "last_reread": app.last_reread,
        "missing": missing,
    }))
}

/// `watch.<名前>` の命令（知らない名前なら None）
///   - `flush_cache_save`: 窓を閉じるとき（main.rs）と同じく、書く予約のある一覧の控えを今すぐ書く。
///     画面のスレッドが止まった時間を `{ ms }` で返す（トレイに隠すときも同じだけ止まる）
///   - `remove_root`（`name`）: ルートをサイドバーから外す（確かめの窓を通した後と同じ）
pub(super) fn command(
    app: &mut JadeApp,
    name: &str,
    req: &Value,
    _window: &mut Window,
    cx: &mut Context<JadeApp>,
) -> Option<Result<Value, String>> {
    match name {
        "flush_cache_save" => {
            let start = std::time::Instant::now();
            app.flush_cache_save();
            Some(Ok(json!({ "ms": start.elapsed().as_secs_f64() * 1000.0 })))
        }
        "remove_root" => {
            let root = req.get("name").and_then(Value::as_str).unwrap_or("");
            app.remove_root(root, cx);
            Some(Ok(Value::Null))
        }
        _ => None,
    }
}
