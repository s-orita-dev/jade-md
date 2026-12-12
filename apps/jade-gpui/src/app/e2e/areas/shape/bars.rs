//! shape.rs の子: 窓枠の線の上の位置・ブロックの状態の帯・本文の表・ブロックの札の濃さのケース
//! （tools/e2e/cases/shape-bars.test.mjs。Electron 版の shape.test.js 2540〜3136 行）が使う状態と命令。
//! 色と寸法は、ケースが描いた結果（app.painted・app.target）から読む。ここは描いた結果から読めない物
//! （帯・位置の札の文字、本文のスクロールの量、比べる相手の色の宣言）だけを出す。

use super::super::prelude::*;

/// 状態の `shape.bars_` の段。
///   `colors`: 比べる相手の色の宣言（`#rrggbbaa`。Electron 版のケースが `color: var(--accent-fill)` などの仮の要素で読む値）
///   `pos`: 一覧の位置の札の文字（窓枠の #list-pos。sidebar.rs の list_pos。出さないときは null）
///   `status_bar`: 設定「状態の帯」、`window`: 窓の中身の大きさ [幅, 高さ]（論理ピクセル）
///   `doc`: 開いているメモ（無ければ null）の、帯の札の文字と本文のスクロール。
///     `mode`（編集・閲覧専用）・`count`（文字数の文字）・`st`（メモのステータスの名前）・`pct`（本文の位置。スクロールしなければ null）、
///     `scroll`: { top, max, view: [左, 上, 幅, 高さ] }（本文の行の並びの見えている所と、見積もったスクロールの量。scrollbar.rs の list_metrics）
pub(super) fn state(
    app: &mut JadeApp,
    _window: &mut Window,
    cx: &mut Context<JadeApp>,
) -> Option<Value> {
    let hex = |c: gpui::Rgba| super::super::super::hex(c.into());
    let colors = json!({
        "accent_fill": hex(crate::shape::accent_fill()),
        "warn_fill": hex(crate::shape::warn_fill()),
        "on_accent": hex(crate::theme::on_accent()),
        "blk": hex(crate::shape::blk()),
        "fr_rest": hex(crate::shape::fr_rest()),
        "selection": hex(crate::theme::selection()),
    });
    let doc = app.doc.as_ref().map(|d| {
        let st = app
            .memo_idx(d)
            .and_then(|i| app.vault.as_ref()?.status_of(i))
            .map(|s| s.search_name());
        let e = d.editor.read(cx);
        let (chars, lines, selected) = e.doc_stats();
        let list = e.list_state();
        let (_, max, top) = crate::scrollbar::list_metrics(&list);
        let b = list.viewport_bounds();
        let view = [b.origin.x, b.origin.y, b.size.width, b.size.height].map(f32::from);
        json!({
            "mode": if e.is_locked() { "閲覧専用" } else { "編集" },
            "count": crate::doc_stats::stats_text(chars, lines, selected),
            "st": st,
            "pct": crate::doc_stats::scroll_position(top, max),
            "scroll": {
                "top": top,
                "max": max,
                "view": view,
            },
        })
    });
    Some(json!({
        "colors": colors,
        "pos": app.list_pos(),
        "status_bar": crate::prefs::status_bar(),
        "doc": doc,
    }))
}

/// `shape.<名前>` の命令のうち、このまとまりのもの（知らない名前なら None）。
///   `bars_scroll { to }`: 本文をスクロールする（to は 'mid'（途中）・'end'（末尾）か、上からの px。Electron 版の s.scrollTop = …）
///   `bars_status_bar { on }`: 設定「状態の帯」を変える（パレットの「状態の帯」と同じ道。Electron 版の setPref('statusBar')）
///   `bars_tag_rename { tag }`: タグの名前を変える画面を開く（題のあるダイアログ。Electron 版の dialog > h2 を測るため）
///   `bars_swap`: 本文を「一」「二」と入れ替えて元に戻すのを、間に描画をはさまずに続けて行う（Electron 版の setState を 3 回）
pub(super) fn command(
    app: &mut JadeApp,
    name: &str,
    req: &Value,
    window: &mut Window,
    cx: &mut Context<JadeApp>,
) -> Option<Result<Value, String>> {
    let editor = || {
        app.doc
            .as_ref()
            .map(|d| d.editor.clone())
            .ok_or_else(|| "メモを開いていません".to_owned())
    };
    Some(match name {
        "bars_scroll" => editor().and_then(|e| {
            let list = e.read(cx).list_state();
            let (_, max, _) = crate::scrollbar::list_metrics(&list);
            // 末尾は、最後の行が見えるまで（見積もった長さへ動かすと、行の高さの見積もりの分だけ末尾に届かない）
            if req["to"] == "end" {
                list.scroll_to_reveal_item(list.item_count().saturating_sub(1));
                cx.notify();
                return Ok(json!(max));
            }
            let to = match &req["to"] {
                Value::String(s) if s == "mid" => max / 2.,
                v => v.as_f64().ok_or("to がありません")? as f32,
            };
            crate::scrollbar::list_set(&list, to.clamp(0., max));
            cx.notify();
            Ok(json!(to))
        }),
        "bars_status_bar" => match req["on"].as_bool() {
            Some(on) => {
                crate::prefs::set("statusBar", Some(Value::Bool(on)));
                app.apply_prefs(cx);
                app.save_ui(cx);
                cx.notify();
                Ok(json!(crate::prefs::status_bar()))
            }
            None => Err("on がありません".into()),
        },
        "bars_tag_rename" => match req["tag"].as_str() {
            Some(t) => {
                app.open_tag_rename(t.to_owned(), window, cx);
                Ok(Value::Null)
            }
            None => Err("tag がありません".into()),
        },
        "bars_swap" => editor().map(|e| {
            e.update(cx, |e, cx| {
                let before = e.body_text().to_string();
                e.e2e_set_doc("一", Some(0), cx);
                e.e2e_set_doc("二", Some(0), cx);
                e.e2e_set_doc(&before, Some(0), cx);
            });
            Value::Null
        }),
        _ => return None,
    })
}
