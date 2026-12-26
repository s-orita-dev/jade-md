//! 今の見た目（テーマの鍵と色・角丸）を出す。色を値でなく役で比べるケース（copy-button・dragghost など）が使う。
//! 足し方は tools/e2e/README.md の「状態の出口を足す」。2026-12-21 に消した `shape` の領域の look の代わり。

use super::prelude::*;

/// 色を `#rrggbbaa` にする
fn hex(c: impl Into<gpui::Rgba>) -> String {
    let r: gpui::Rgba = c.into();
    let k = |v: f32| (v.clamp(0., 1.) * 255.).round() as u8;
    format!("#{:02x}{:02x}{:02x}{:02x}", k(r.r), k(r.g), k(r.b), k(r.a))
}

/// 状態の `look` の段: `{ theme: テーマの鍵, colors: { 役: 色 }, radius, radius_lg, marks, recent }`。
/// `marks` は状態ごとの印の絵の名前（描いた結果からは、絵の形を読めない）、`recent` は最近開いたメモ（ホームの行がどのメモか）
pub(super) fn state(
    app: &mut JadeApp,
    _window: &mut Window,
    _cx: &mut Context<JadeApp>,
) -> Option<Value> {
    use crate::theme as t;
    use jade_core::Status;
    let marks: serde_json::Map<String, Value> = [
        ("active", Status::Active),
        ("on-hold", Status::OnHold),
        ("done", Status::Done),
        ("dropped", Status::Dropped),
    ]
    .into_iter()
    .map(|(k, s)| {
        (
            k.to_owned(),
            json!(format!("{:?}", super::super::super::status_icon(s))),
        )
    })
    .collect();
    Some(json!({
        "theme": crate::prefs::theme_key(),
        "colors": {
            "bg": hex(t::bg()),
            "panel": hex(t::panel()),
            "line": hex(t::border()),
            "btn_bg": hex(t::btn_bg()),
            "text": hex(t::text()),
            "muted": hex(t::muted()),
            "md_mark": hex(gpui::rgba(t::md().mark)),
            "side_bg": hex(t::side_bg()),
            "selected_bg": hex(t::selected_bg()),
            "mark_text": hex(t::mark_text()),
            "accent": hex(t::accent()),
            "check": hex(t::check()),
            "warn": hex(t::warn()),
            "side_warn": hex(t::side_warn()),
            "focus": hex(t::focus_border()),
        },
        "marks": marks,
        "recent": app.marks.recent(),
        "radius": f32::from(crate::shape::radius()),
        "radius_lg": f32::from(crate::shape::radius_lg()),
    }))
}

/// `look.<名前>` の命令:
///   `set_appearance { key }`: 明暗を変える（light・dark・system。設定画面で選んだのと同じ道）
///   `import { paths }`: そのファイルを選んだことにして、取り込みの確認の画面を出す（OS のファイルを選ぶ画面を通さない）
pub(super) fn command(
    app: &mut JadeApp,
    name: &str,
    req: &Value,
    _window: &mut Window,
    cx: &mut Context<JadeApp>,
) -> Option<Result<Value, String>> {
    Some(match name {
        "set_appearance" => match req["key"].as_str() {
            Some(k @ ("light" | "dark" | "system")) => {
                app.apply_appearance(k, cx);
                Ok(Value::Null)
            }
            _ => Err("key は light・dark・system のどれかです".into()),
        },
        "import" => {
            let paths: Vec<std::path::PathBuf> = req["paths"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(std::path::PathBuf::from)
                .collect();
            if paths.is_empty() {
                Err("paths がありません".into())
            } else {
                app.start_import(paths, None, cx);
                Ok(Value::Null)
            }
        }
        _ => return None,
    })
}
