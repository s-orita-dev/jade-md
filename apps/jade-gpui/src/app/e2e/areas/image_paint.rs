//! Electron 版の image-paint.test.js を書き起こしたケース（tools/e2e/cases/image-paint.test.mjs）が使う、状態と命令。
//! 足し方は tools/e2e/README.md の「状態の出口を足す」。
//! 速さを測る道具（tools/bench-svg/bench-jade.mjs）も、ここの命令でコマの時間と SVG を画素にした記録を読む。

use super::prelude::*;

/// 状態の `image-paint` の段
///   - `svg_shrinks`: 見えていないタブの粗い絵を、小さい絵に持ち替えた記録
///     `[[図の番号, 最後に描いた, 描き直しを頼んだ, 縮め始め, 持ち替え終わり]]`（アプリの中の時計。マイクロ秒。
///     editor/svg_tiles.rs の note_shrink）。命令でなく状態で出す: 命令は返す前に窓の全部を描き直させるので、待つ間に
///     読み続けると、描かない窓で起きること（捨てた GPU のテクスチャが返るのが遅れる）が、E2E では起きなくなる
pub(super) fn state(
    _app: &mut JadeApp,
    _window: &mut Window,
    _cx: &mut Context<JadeApp>,
) -> Option<Value> {
    Some(json!({ "svg_shrinks": crate::editor::e2e_svg_shrinks() }))
}

/// `image-paint.<名前>` の命令（知らない名前なら None）
///   - `now`: 起動の初めからの時刻（マイクロ秒。`frames` の since に渡す）
///   - `frames` {since}: since より後に描き終えたコマ `[[描き終えた時刻, draw の µs, present の µs]]`（vendor/gpui/src/e2e.rs）
///   - `svg_renders`: SVG を画素にした記録 `[{ at, us, w, h, ok }]`（アイコンも含む）
///   - `fail_textures_above` {side}: 1 辺が side より大きいテクスチャを、作るのに失敗させる（0 で止める。
///     起動のときの JADE_E2E_FAIL_TEXTURE_ABOVE を、途中で変える。失敗が止んだ後に出直すかを見るため）
///   - `fail_retry_builds` {on}: 割り当てに失敗した物を試し直すときに、画素を作るのに失敗させる
///   - `slow_svg_renders` {ms}: 拡大表示・画像のタブの図を画素にする前に、ms ミリ秒待たせる（0 で止める。
///     editor/svg_tiles.rs。絵が出るのが遅れる間を作る）
pub(super) fn command(
    _app: &mut JadeApp,
    name: &str,
    req: &Value,
    _window: &mut Window,
    _cx: &mut Context<JadeApp>,
) -> Option<Result<Value, String>> {
    match name {
        "now" => Some(Ok(json!(gpui::e2e_now_us()))),
        "frames" => {
            let since = req.get("since").and_then(Value::as_u64).unwrap_or(0);
            let list: Vec<Value> = gpui::e2e_frame_times(since)
                .into_iter()
                .map(|f| json!([f.at_us, f.draw_us, f.present_us]))
                .collect();
            Some(Ok(Value::Array(list)))
        }
        "svg_renders" => {
            let list: Vec<Value> = gpui::e2e_svg_renders()
                .into_iter()
                .map(|r| json!({ "at": r.at_us, "us": r.took_us, "w": r.width, "h": r.height, "ok": r.ok }))
                .collect();
            Some(Ok(Value::Array(list)))
        }
        // 調べるときだけ（機能 alloc-count）: このプロセスの私用の領域とヒープの範囲（crate::alloc_count::mem_map）
        #[cfg(all(feature = "alloc-count", windows))]
        "mem_map" => Some(Ok(crate::alloc_count::mem_map())),
        "fail_textures_above" => {
            let Some(side) = req.get("side").and_then(Value::as_u64) else {
                return Some(Err("side（0 以上の整数）が要ります".into()));
            };
            gpui::e2e_fail_textures_above(side as u32);
            Some(Ok(Value::Null))
        }
        "fail_retry_builds" => {
            let Some(on) = req.get("on").and_then(Value::as_bool) else {
                return Some(Err("on（true か false）が要ります".into()));
            };
            gpui::e2e_fail_retry_builds(on);
            Some(Ok(Value::Null))
        }
        "slow_svg_renders" => {
            let Some(ms) = req.get("ms").and_then(Value::as_u64) else {
                return Some(Err("ms（0 以上の整数）が要ります".into()));
            };
            crate::editor::e2e_slow_svg_renders(ms);
            Some(Ok(Value::Null))
        }
        _ => None,
    }
}
