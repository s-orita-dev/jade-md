//! Electron 版の pointer.test.js を書き起こしたケース（tools/e2e/cases/pointer.test.mjs）が使う、状態と命令。
//! 足し方は tools/e2e/README.md の「状態の出口を足す」。

use super::prelude::*;

/// 状態の `pointer` の段: 今のマウスの位置で、窓が OS に頼んでいるポインターの形（`cursor`）。
///   Electron 版の getComputedStyle(el).cursor と比べられるよう、CSS の名前にする（Arrow → default、IBeam → text、
///   PointingHand → pointer。ほかは GPUI の名前のまま）。GPUI のポインターは形の種類だけで、画像を指定できない
pub(super) fn state(
    _app: &mut JadeApp,
    window: &mut Window,
    _cx: &mut Context<JadeApp>,
) -> Option<Value> {
    let cursor = match window.e2e_cursor_style() {
        gpui::CursorStyle::Arrow => "default".to_owned(),
        gpui::CursorStyle::IBeam => "text".to_owned(),
        gpui::CursorStyle::PointingHand => "pointer".to_owned(),
        other => format!("{other:?}"),
    };
    Some(json!({ "cursor": cursor }))
}

/// `pointer.<名前>` の命令（知らない名前なら None）
///   `controls` { points: [[x, y], …] }: 前の描画で、点ごとに当たる「つかんで動かす所・窓のボタン」の種類
///   （"drag"・"min"・"max"・"close"、無ければ null）。OS の WM_NCHITTEST が窓の中で聞くのと同じ決め方（一番上の段の約束。tools/e2e/topbar.mjs）
pub(super) fn command(
    _app: &mut JadeApp,
    name: &str,
    req: &Value,
    window: &mut Window,
    _cx: &mut Context<JadeApp>,
) -> Option<Result<Value, String>> {
    if name != "controls" {
        return None;
    }
    let Some(points) = req["points"].as_array() else {
        return Some(Err("points（[[x, y], …]）がありません".into()));
    };
    let mut out = Vec::with_capacity(points.len());
    for p in points {
        let (Some(x), Some(y)) = (p[0].as_f64(), p[1].as_f64()) else {
            return Some(Err(format!("点の形が違います: {p}")));
        };
        let area = window.e2e_window_control_at(gpui::point(px(x as f32), px(y as f32)));
        out.push(match area {
            Some(gpui::WindowControlArea::Drag) => json!("drag"),
            Some(gpui::WindowControlArea::Min) => json!("min"),
            Some(gpui::WindowControlArea::Max) => json!("max"),
            Some(gpui::WindowControlArea::Close) => json!("close"),
            None => Value::Null,
        });
    }
    Some(Ok(json!(out)))
}
