//! Electron 版の motion.test.js を書き起こしたケース（tools/e2e/cases/motion.test.mjs）が使う、状態と命令。
//! 足し方は tools/e2e/README.md の「状態の出口を足す」。
//!
//! 動きの記録は motion.rs が描くたびに残す（E2E のときだけ）。Electron 版のケースが getAnimations() で読む
//! 「始まった動きの名前」と「いま動いているか」を、ここから読む。

use super::prelude::*;

/// 動きの記録（id → { kind, t, k, starts }）
fn tracks_json() -> Value {
    let map: serde_json::Map<String, Value> = crate::motion::e2e_tracks()
        .into_iter()
        .map(|(id, t)| {
            (
                id,
                json!({ "kind": t.kind, "t": t.t, "k": t.k, "starts": t.starts }),
            )
        })
        .collect();
    Value::Object(map)
}

/// 状態の `motion` の段:
///   `setting`: 設定「動き」（Electron 版の html の data-motion）、`on`: 動きを付けるか（設定と、真似た Windows の設定）、
///   `booted`: 起動の直後を過ぎたか（Electron 版の body.booted）、
///   `tracks`: 動きの記録 { 要素の id: { kind: 動きの名前, t: 最後の描画での進み（1 で動き終え）, k: パネルの幅の割合, starts: 始まった回数 } }
pub(super) fn state(
    _app: &mut JadeApp,
    _window: &mut Window,
    _cx: &mut Context<JadeApp>,
) -> Option<Value> {
    let (on, booting) = crate::motion::e2e_status();
    Some(json!({
        "setting": crate::prefs::bool_or("motion", true),
        "on": on,
        "booted": !booting,
        "tracks": tracks_json(),
    }))
}

/// id（`親/子` なら親から順の id の終わりの部分）が合う、前の描画の要素の枠。見えているものを先に選ぶ
fn rect_json(id: &str) -> Value {
    let suffix = format!("/{id}");
    let all: Vec<_> = gpui::painted_elements()
        .into_iter()
        .filter(|e| e.id == id || e.path == id || e.path.ends_with(&suffix))
        .collect();
    let b = |v: gpui::Bounds<Pixels>| {
        json!([
            f32::from(v.origin.x),
            f32::from(v.origin.y),
            f32::from(v.size.width),
            f32::from(v.size.height)
        ])
    };
    all.iter()
        .find(|e| e.visible.is_some())
        .or(all.first())
        .map_or(
            Value::Null,
            |e| json!({ "bounds": b(e.bounds), "visible": e.visible.map(b) }),
        )
}

/// `motion.<名前>` の命令（知らない名前なら None）
///   - `clear`: 動きの始まった回数を 0 に戻す（このあとの操作で始まった動きだけを数える）
///   - `system` {on}: Windows の「アニメーション効果」がオン・オフのときを真似る（Electron 版の prefers-reduced-motion の真似）
///   - `read` {ids}: 前の描画の、動きの記録と要素の枠と窓の中の大きさを、同じ描画から一度に読む
///     （動きは本物の時計で進むので、記録と枠を別の命令で読むと、間に描画が入って食い違う）
///   - `notice` {text}: お知らせを出す（Electron 版の window.alert）
///   - `memo_menu` {title, x, y}: 一覧のメモの右クリックのメニューを、窓の中の (x, y) に出す
///     （Electron 版が clientX・clientY を決めて contextmenu を送るのと同じ）
///   - `pref_group` {key}: 設定の項目が、設定画面のどの見出しの下にあるか（pref_items.rs）
pub(super) fn command(
    app: &mut JadeApp,
    name: &str,
    req: &Value,
    window: &mut Window,
    cx: &mut Context<JadeApp>,
) -> Option<Result<Value, String>> {
    let num = |n: &str| {
        req.get(n)
            .and_then(Value::as_f64)
            .ok_or_else(|| format!("{n} がありません"))
    };
    let str_arg = |n: &str| req.get(n).and_then(Value::as_str).unwrap_or("");
    Some(match name {
        "clear" => {
            crate::motion::e2e_clear();
            Ok(Value::Null)
        }
        "system" => {
            crate::motion::e2e_set_system(req.get("on").and_then(Value::as_bool).unwrap_or(true));
            window.refresh();
            Ok(Value::Null)
        }
        "read" => {
            let ids: Vec<&str> = req
                .get("ids")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(Value::as_str).collect())
                .unwrap_or_default();
            let rects: serde_json::Map<String, Value> = ids
                .iter()
                .map(|id| ((*id).to_owned(), rect_json(id)))
                .collect();
            let vp = window.viewport_size();
            Ok(json!({
                "tracks": tracks_json(),
                "rects": rects,
                "viewport": [f32::from(vp.width), f32::from(vp.height)],
            }))
        }
        "notice" => {
            app.notify(str_arg("text").to_owned());
            cx.notify();
            Ok(Value::Null)
        }
        "memo_menu" => (|| {
            let title = str_arg("title");
            let idx = app
                .vault
                .as_ref()
                .and_then(|v| v.memos().iter().position(|m| m.title == title))
                .ok_or_else(|| format!("メモがありません: {title}"))?;
            let r = app
                .memo_ref(idx)
                .ok_or_else(|| format!("メモを指せません: {title}"))?;
            let at = gpui::point(px(num("x")? as f32), px(num("y")? as f32));
            app.memo_menu = Some((at, r));
            cx.notify();
            Ok(Value::Null)
        })(),
        "pref_group" => {
            let key = str_arg("key");
            crate::pref_items::ITEMS
                .iter()
                .find(|it| it.key == key)
                .map(|it| json!(it.group))
                .ok_or_else(|| format!("設定の項目がありません: {key}"))
        }
        _ => return None,
    })
}
