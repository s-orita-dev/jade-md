//! Electron 版の share.test.js を書き起こしたケース（tools/e2e/cases/share.test.mjs）が使う、状態と命令。
//! 足し方は tools/e2e/README.md の「状態の出口を足す」。
//! 編集欄の見え方（`editor_view`）は、lock.rs・foreign.rs の段でも使う。

use super::prelude::*;

/// 状態の `share` の段: 共有モードか（`sharing`）、共有の範囲のフォルダ（`scope`）、開いているメモの編集欄の見え方（`editor`）、
/// 分割しているか（`split`）、開いている編集欄ごとの選択（`selections`）
pub(super) fn state(
    app: &mut JadeApp,
    _window: &mut Window,
    cx: &mut Context<JadeApp>,
) -> Option<Value> {
    Some(json!({
        "sharing": crate::share::is_sharing(),
        "scope": crate::share::scope(),
        "editor": editor_view(app, cx),
        "split": app.other.is_some(),
        // 開いている編集欄ごとの選択（仮想パス → UTF-16 の [anchor, head]）。出していないタブの選択も、タブを移らずに読む
        "selections": app
            .editors
            .iter()
            .map(|(file, o)| (file.clone(), json!(o.editor.read(cx).e2e_selection())))
            .collect::<serde_json::Map<String, Value>>(),
    }))
}

/// 開いているメモの編集欄の見え方（メモを開いていなければ null）
///   - `zoom`: 本文の倍率（Electron 版の --zoom）
///   - `lines`: 前の描画で文字として描いた行 [{ ix, text }]（隠した記号は含まず、伏せ字は伏せた字のまま）
///   - `completion`: 入力補完の候補の名前（出ていなければ null）
///   - `find`: メモ内の検索の欄の文字（開いていなければ null）
///   - `wiki_links`: 本文の [[ ]] リンクの数
///   - `menu`: 本文の右クリックのメニューを出しているか（項目は #ctx-item-0-<番号> の要素）
pub(super) fn editor_view(app: &JadeApp, cx: &App) -> Value {
    let Some(d) = app.doc.as_ref() else {
        return Value::Null;
    };
    let e = d.editor.read(cx);
    let lines: Vec<Value> = e
        .e2e_drawn_lines()
        .into_iter()
        .map(|(ix, text)| json!({ "ix": ix, "text": text }))
        .collect();
    json!({
        "zoom": e.zoom(),
        "lines": lines,
        "completion": e.e2e_completion(),
        "find": e.e2e_find_text(cx),
        "wiki_links": e.e2e_wiki_links(),
        "menu": e.e2e_context_menu().is_some(),
    })
}

/// `share.<名前>` の命令（知らない名前なら None）
///   - `range` {from, to}: 本文の from〜to（UTF-16。同じ行の中）の、前の描画での枠 { x, y, w, h }（描いていなければ null）。
///     本文の中のリンク・タグを押す所に使う
///   - `keyup` {key}: キーを離した出来事だけを送る（Enter で開いた画面のボタンが、離した Enter で押されないかを見る）
///   - `clear_notice`: 出ているお知らせを消す（Electron 版のケースの `#toast` の textContent を空にするのと同じ。
///     同じ文のお知らせがもう一度出たことを、notices で見られるようにする）
pub(super) fn command(
    app: &mut JadeApp,
    name: &str,
    req: &Value,
    window: &mut Window,
    cx: &mut Context<JadeApp>,
) -> Option<Result<Value, String>> {
    match name {
        "range" => {
            let num = |n: &str| req.get(n).and_then(Value::as_u64).map(|v| v as usize);
            let (Some(from), Some(to)) = (num("from"), num("to")) else {
                return Some(Err("from と to が要ります".into()));
            };
            let Some(d) = app.doc.as_ref() else {
                return Some(Err("メモを開いていません".into()));
            };
            let b = d.editor.read(cx).e2e_range_bounds(from, to);
            Some(Ok(b.map_or(
                Value::Null,
                |[x, y, w, h]| json!({ "x": x, "y": y, "w": w, "h": h }),
            )))
        }
        // キーを離した出来事だけを送る（GPUI は、フォーカスのある要素の Enter・Space のクリックを、離したときに送る。
        //   E2E の key は押した出来事しか送らないので、Enter で開いた画面のボタンが、離した Enter で押されないかを見るのに使う）。
        //   この命令は JadeApp を更新している最中に呼ばれるので、今の更新が終わってから送る
        "keyup" => {
            let key = req["key"].as_str().unwrap_or_default();
            let keystroke = match gpui::Keystroke::parse(key) {
                Ok(k) => k,
                Err(e) => return Some(Err(format!("キー「{key}」: {e}"))),
            };
            window.defer(cx, move |window, cx| {
                window.dispatch_event(
                    gpui::PlatformInput::KeyUp(gpui::KeyUpEvent { keystroke }),
                    cx,
                );
            });
            Some(Ok(Value::Null))
        }
        "clear_notice" => {
            app.e2e_clear_notices();
            cx.notify();
            Some(Ok(Value::Null))
        }
        _ => None,
    }
}
