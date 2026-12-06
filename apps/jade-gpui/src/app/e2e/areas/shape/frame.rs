//! shape.rs の子: 窓枠の線の上に乗る物と枠の線・サイドバーの欄の高さと件数のケース
//! （tools/e2e/cases/shape-frame.test.mjs。Electron 版の shape.test.js 1319〜1778 行）が使う状態と命令。

use super::super::prelude::*;

/// 状態の `shape.frame_` の段。
///   `accent`: 今のテーマの強調色（`#rrggbbaa`。painted の色と同じ書き方）。Electron 版のケースが
///   `color: var(--accent)` の仮の要素で読む値で、「操作中の枠だけが強調色」の比べる相手にする
pub(super) fn state(
    _app: &mut JadeApp,
    _window: &mut Window,
    _cx: &mut Context<JadeApp>,
) -> Option<Value> {
    Some(json!({ "accent": super::super::super::hex(crate::theme::accent().into()) }))
}

/// `shape.<名前>` の命令のうち、このまとまりのもの（知らない名前なら None）
///   `frame_notify { text, error }`: お知らせを出す（error なら閉じるまで残る失敗の知らせ。Electron 版の notify(text, { kind: 'error' })）
///   `frame_ask { message }`: 確かめの画面を出す（ボタンは「OK」「キャンセル」。Electron 版の dialogs.js の ask）
///   `frame_tag_rename { tag }`: タグの名前を変える画面を開く（題のあるダイアログ。jade-rs の確かめの画面は題を出さない）
///   `frame_status_bar { on }`: 状態の帯の設定を変える（パレットの「状態の帯」と同じ道。Electron 版の setPref('statusBar')）
pub(super) fn command(
    app: &mut JadeApp,
    name: &str,
    req: &Value,
    window: &mut Window,
    cx: &mut Context<JadeApp>,
) -> Option<Result<Value, String>> {
    let text = |key: &str| {
        req[key]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| format!("{key} がありません"))
    };
    Some(match name {
        "frame_notify" => text("text").map(|t| {
            if req["error"].as_bool().unwrap_or(false) {
                app.notify_error(t);
            } else {
                app.notify_with(t, super::super::super::super::notice::NoticeKind::Info);
            }
            cx.notify();
            Value::Null
        }),
        "frame_ask" => text("message").map(|m| {
            // 答えは使わない（受け手を捨てても、画面はボタンを押すまで残る）
            drop(app.ask(m, &["OK", "キャンセル"], false, window, cx));
            Value::Null
        }),
        // 出ているお知らせを消す（Electron 版のケースが #toast の中身を空にするのにあたる）
        "frame_clear_notice" => {
            app.e2e_clear_notices();
            cx.notify();
            Ok(Value::Null)
        }
        "frame_tag_rename" => text("tag").map(|t| {
            app.open_tag_rename(t, window, cx);
            Value::Null
        }),
        "frame_status_bar" => match req["on"].as_bool() {
            Some(on) => {
                crate::prefs::set("statusBar", Some(Value::Bool(on)));
                app.apply_prefs(cx);
                app.save_ui(cx);
                cx.notify();
                Ok(json!(crate::prefs::status_bar()))
            }
            None => Err("on がありません".into()),
        },
        _ => return None,
    })
}
