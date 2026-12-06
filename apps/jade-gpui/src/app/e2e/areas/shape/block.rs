//! shape.rs の子: このまとまりのケース（tools/e2e/cases/shape.test.mjs）が使う状態と命令。
//! ブロックのベタ塗りと字の読みやすさ・ブロックの部品・本文の部品（コードブロック・コールアウト）。
//! Electron 版の shape.test.js 2023〜2539 行。

use super::super::prelude::*;
use crate::quick_open::Mode;

/// 色を `#rrggbbaa` にする。描いた物の色（e2e の painted）と同じく Hsla を通してから丸める
/// （Rgba のまま丸めると、描いた物の色と 1 つずれることがある）
fn hex(c: gpui::Rgba) -> String {
    let r = gpui::Rgba::from(gpui::Hsla::from(c));
    let k = |v: f32| (v.clamp(0., 1.) * 255.).round() as u8;
    format!("#{:02x}{:02x}{:02x}{:02x}", k(r.r), k(r.g), k(r.b), k(r.a))
}

/// 探し方の種類の名前（Electron 版の #cmd の data-kind）
fn kind_key(mode: Mode) -> &'static str {
    match mode {
        Mode::Memo => "memo",
        Mode::Command => "cmd",
        Mode::Outline | Mode::AllHeadings => "head",
    }
}

/// 状態の `shape.block_` の段。
///   `colors`: ケースが期待の値に使う、今のテーマの色（Electron 版が `var(--…)` を計算して比べる所。
///     paper: --bg（本文の紙）・accent_fill: --accent-fill・blk: --blk・sub: --sub・side_sub: --side-sub・
///     danger: --danger・side_bg: サイドバーの地・tag_paper: --tag-paper・kind_bg: ブロックの探し方の札の地（--bar-bg）。
///     探し方の札の地は paint_path で塗るので、描いた物の四角（painted の quads）には出ない）
///   `kind_colors`: 探し方の種類ごとの札の字の色（--kind-memo・--kind-cmd・--kind-head）
///   `palette`: パレットを開いている間だけ。入力から決まる探し方（title: 札・箱の名前、kind: 種類）
pub(super) fn state(
    app: &mut JadeApp,
    _window: &mut Window,
    cx: &mut Context<JadeApp>,
) -> Option<Value> {
    use super::super::super::super::quick::kind_color;
    let palette = app.quick.as_ref().map(|q| {
        let (mode, _) = Mode::parse(q.input.read(cx).text());
        json!({ "title": mode.title(), "kind": kind_key(mode) })
    });
    Some(json!({
        "colors": {
            "paper": hex(theme::bg()),
            "accent_fill": hex(crate::shape::accent_fill()),
            "blk": hex(crate::shape::blk()),
            "sub": hex(theme::muted()),
            "side_sub": hex(theme::side_muted()),
            "danger": hex(theme::error()),
            "side_bg": hex(theme::side_bg()),
            "tag_paper": hex(crate::shape::tag_paper()),
            "kind_bg": hex(theme::bar_bg()),
        },
        "kind_colors": {
            "memo": hex(kind_color(Mode::Memo)),
            "cmd": hex(kind_color(Mode::Command)),
            "head": hex(kind_color(Mode::Outline)),
        },
        "palette": palette,
    }))
}

/// `shape.<名前>` の命令のうち、このまとまりのもの（知らない名前なら None）。名前の頭は `block_`。
///   `block_ask_danger`: 危険なボタンの確認の画面を出す（Electron 版の ask('ごみ箱に移しますか', { ok: '移す', danger: true })）
///   `block_pref { key, on }`: オン・オフの設定を変える（statusBar・alwaysShowMarks。設定画面のチェックと同じく、当てて描き直す）
pub(super) fn command(
    app: &mut JadeApp,
    name: &str,
    req: &Value,
    window: &mut Window,
    cx: &mut Context<JadeApp>,
) -> Option<Result<Value, String>> {
    Some(match name {
        "block_ask_danger" => {
            // 答えは使わない（受け手を捨てても、画面はボタンを押すまで残る）
            drop(app.ask(
                "ごみ箱に移しますか",
                &["移す", "キャンセル"],
                true,
                window,
                cx,
            ));
            Ok(Value::Null)
        }
        "block_pref" => match (req["key"].as_str(), req["on"].as_bool()) {
            (Some(key), Some(on)) => {
                crate::prefs::set(key, Some(Value::Bool(on)));
                app.apply_prefs(cx);
                app.save_ui(cx);
                app.redraw_editors(cx);
                cx.notify();
                Ok(Value::Bool(on))
            }
            _ => Err("key と on がありません".into()),
        },
        _ => return None,
    })
}
