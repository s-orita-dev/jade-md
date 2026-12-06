//! Electron 版の shape.test.js を書き起こしたケース（tools/e2e/cases/shape.test.mjs）が使う、状態と命令。
//! 足し方は tools/e2e/README.md の「状態の出口を足す」。
//!
//! ケースが多い（86 件）ので、Electron 版の describe のまとまりごとに子のモジュールに分ける。
//! この shape.rs は、どのまとまりも使う口（テーマと形を変える・今の見た目）と、子への振り分けだけを持つ。

use super::prelude::*;

/// 窓枠の線の上の位置・ブロックの状態の帯・本文の表・ブロックの札の濃さ
mod bars;
/// ブロックのベタ塗りと字の読みやすさ・ブロックの部品・本文の部品（コードブロック・コールアウト）
mod block;
/// ダイアログの部品・強制配色・欄の区切りの線・選択中の示し方・選択中とマウスを乗せた行
mod dialog;
/// 窓枠の線の上に乗る物と枠の線・サイドバーの欄の高さと件数
mod frame;
/// 帳面の道具立て・帳面の選択とコールアウトとレ点と題
mod ledger;
/// 画面の形・状態の印・アウトラインの番号・分割表示・形とほかの規則のぶつかり・一覧のスクロールバー
mod look;

/// 状態の `shape` の段: `look`（今のテーマと画面の形）と、子のモジュールの段（何も出さない子は省く）
pub(super) fn state(
    app: &mut JadeApp,
    window: &mut Window,
    cx: &mut Context<JadeApp>,
) -> Option<Value> {
    let mut out = serde_json::Map::new();
    out.insert(
        "look".into(),
        json!({
            "theme": crate::prefs::theme_key(),
            // 画面に付いている形（帳面は選んだ形によらず ledger）と、設定で選んだ形
            "shape": crate::shape::current().key,
            "chosen": crate::prefs::shape_key(),
        }),
    );
    for (name, v) in [
        ("look", look::state(app, window, cx)),
        ("dialog", dialog::state(app, window, cx)),
        ("ledger", ledger::state(app, window, cx)),
        ("frame", frame::state(app, window, cx)),
        ("block", block::state(app, window, cx)),
        ("bars", bars::state(app, window, cx)),
    ] {
        if let Some(v) = v {
            // 子の段は、名前の頭に子の名前を付けて並べる（look は上の look と分ける）
            out.insert(format!("{name}_"), v);
        }
    }
    Some(Value::Object(out))
}

/// `shape.<名前>` の命令（知らない名前なら None）
///   `set_theme { key }`: テーマを変える（設定画面でテーマを選んだのと同じ道。Electron 版の setPref('theme')）
///   `set_shape { key }`: 形の設定を変える（frame・block。設定画面の「形」と同じ道。Electron 版の setPref('shape')）
pub(super) fn command(
    app: &mut JadeApp,
    name: &str,
    req: &Value,
    window: &mut Window,
    cx: &mut Context<JadeApp>,
) -> Option<Result<Value, String>> {
    match name {
        "set_theme" => Some(match req["key"].as_str() {
            Some(key) => {
                app.apply_theme(key, cx);
                Ok(json!(crate::prefs::theme_key()))
            }
            None => Err("key がありません".into()),
        }),
        "set_shape" => Some(match req["key"].as_str() {
            Some(key) => {
                crate::prefs::set("shape", Some(Value::String(key.to_owned())));
                app.apply_prefs(cx);
                app.save_ui(cx);
                app.redraw_editors(cx);
                cx.notify();
                Ok(json!(crate::prefs::shape_key()))
            }
            None => Err("key がありません".into()),
        }),
        _ => look::command(app, name, req, window, cx)
            .or_else(|| dialog::command(app, name, req, window, cx))
            .or_else(|| ledger::command(app, name, req, window, cx))
            .or_else(|| frame::command(app, name, req, window, cx))
            .or_else(|| block::command(app, name, req, window, cx))
            .or_else(|| bars::command(app, name, req, window, cx)),
    }
}
