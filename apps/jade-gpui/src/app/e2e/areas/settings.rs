//! Electron 版の settings.test.js を書き起こしたケース（tools/e2e/cases/settings.test.mjs）が使う、状態と命令。
//! 足し方は tools/e2e/README.md の「状態の出口を足す」。
//!
//! 状態の `settings` の段は、core の設定画面の頁の名前（s.settings）と重なるので出さない。命令 `settings.info` で読む。
//! 画面の欄・見出し・選択肢・テーマの表の行は、settings.rs が描くときに e2e::target で名前を付ける
//! （`head:見出し`・`item:設定の名前`・`input:設定の名前`・`choice:設定の名前:表示の名前`・`theme:キー:中身`）

use super::prelude::*;

/// 状態の段は出さない（上のとおり）
pub(super) fn state(
    _app: &mut JadeApp,
    _window: &mut Window,
    _cx: &mut Context<JadeApp>,
) -> Option<Value> {
    None
}

/// `settings.<名前>` の命令（知らない名前なら None）
/// - `info`: 今の見た目を決めている値（Electron 版の data-theme・data-shape・--md-*・--font-ui・--font-doc にあたる）。
///   `theme`・`shape`: 使っているテーマと形のキー。`md`: 書式の色（上書きを重ねた後。#rrggbb）。
///   `md_override`: 今のテーマで選んだ書式の色（Electron 版の :root の --md-*。選んでいなければ空）。
///   `font_ui`・`font_doc`: 画面と本文の字体の並び（theme.rs の ui_font・doc_font が使う並び）。
///   `installed_fonts`: PC に入っている字体の名前（並べ替え済み）。
///   `schemes`: 保存した配色の名前。`scheme`: 今のテーマに当てている配色の id。
///   `keys`・`toggles`: 設定の定義の一覧の名前と、そのうちオン・オフの欄の名前（窓の中の大きさは core の viewport）。
///   `focused`: 設定の画面の中でフォーカスのある所の名前（無ければ null）
/// - `keyup` { key }: キーを離した出来事だけを送る（ボタンを Enter・Space で押すとき、key の後に送る）
/// - `set_md_color` { key, color: "#rrggbb" }: 書式の色を選ぶ（色の箱で選んだときと同じく、color_box.rs の apply_color_box の
///   手順で当てて覚える）。Electron 版のケースも色の画面は使わず、色の欄の値を変えて change を起こしている
///   （E2E では、色の箱の HEX の欄を押してもフォーカスが入らないため。報告に書いた）
pub(super) fn command(
    app: &mut JadeApp,
    name: &str,
    req: &Value,
    window: &mut Window,
    cx: &mut Context<JadeApp>,
) -> Option<Result<Value, String>> {
    if name == "keyup" {
        // キーを離した出来事だけを送る（GPUI は、フォーカスのある要素の Enter・Space のクリックを、離したときに送る。
        //   E2E の key は押した出来事しか送らないので、ボタンを Enter で押すケースは、key の後にこれを送る）
        let key = req["key"].as_str().unwrap_or_default();
        let keystroke = match gpui::Keystroke::parse(key) {
            Ok(k) => k,
            Err(e) => return Some(Err(format!("キー「{key}」: {e}"))),
        };
        // この命令は JadeApp を更新している最中に呼ばれるので、そのまま送ると、クリックの受け手が JadeApp を
        //   更新し直そうとして落ちる。今の更新が終わってから送る
        window.defer(cx, move |window, cx| {
            window.dispatch_event(
                gpui::PlatformInput::KeyUp(gpui::KeyUpEvent { keystroke }),
                cx,
            );
        });
        return Some(Ok(Value::Null));
    }
    if name == "set_md_color" {
        let key = req["key"].as_str().unwrap_or_default();
        let Some(rgb) = req["color"]
            .as_str()
            .and_then(|c| u32::from_str_radix(c.trim_start_matches('#'), 16).ok())
        else {
            return Some(Err("color は #rrggbb で書きます".into()));
        };
        let theme = crate::prefs::theme_key();
        crate::prefs::set_md_color(&theme, key, Some(rgb));
        super::super::super::settings::activate_theme();
        app.save_ui(cx);
        app.redraw_editors(cx);
        cx.notify();
        return Some(Ok(Value::Null));
    }
    if name != "info" {
        return None;
    }
    let theme = crate::theme::current().key;
    let mut md = crate::theme::md();
    let md: serde_json::Map<String, Value> = crate::themes_gen::MD_KEYS
        .iter()
        .filter_map(|(k, _)| {
            let c = *crate::theme::md_slot(&mut md, k)?;
            Some(((*k).to_owned(), json!(format!("#{:06x}", c >> 8))))
        })
        .collect();
    let pref = |k: &str| crate::prefs::str_of(k).unwrap_or_default();
    let stack = |main: &str, latin: &str| crate::pref_items::font_stack(&pref(main), &pref(latin));
    // 設定の画面の中で、フォーカスのある所の名前（app/settings.rs の TabStops。page:番号・select:名前・input:名前 など）
    let focused = app
        .settings
        .as_ref()
        .and_then(|b| b.tab_stops().focused(window));
    let color_focus = app
        .color_box_mut()
        .and_then(|b| b.e2e_focused_field(window, cx));
    // PC に入っている字体の名前（設定の字体の一覧が並べる元。settings.rs の fonts と同じ）。字体の名前を決め打ちするケースが、
    //   その字体の無い PC で黙って落ちないよう、入っている物から選ぶ・飛ばすのに使う（字体の一覧の欄はスクロールするので、
    //   見えている選択肢の名前だけでは決められない）
    let mut installed_fonts = cx.text_system().all_font_names();
    installed_fonts.sort();
    Some(Ok(json!({
        // 色の箱の値の欄のうち、フォーカスのあるものの位置（箱が無い・どれにも無ければ null）
        "color_field_focus": color_focus,
        "focused": focused,
        // キーで動かした後か（フォーカスの印を出しているか。Electron 版の :focus-visible）
        "kb_focus": app.settings.as_ref().map(|b| b.kb_focus()),
        "theme": theme,
        "shape": crate::shape::current().key,
        "md": md,
        "md_override": crate::prefs::md_colors_of(theme),
        "font_ui": stack("uiFont", "uiFontLatin"),
        "font_doc": stack("docFont", "docFontLatin"),
        "installed_fonts": installed_fonts,
        "schemes": crate::prefs::saved_schemes().into_iter().map(|s| s.name).collect::<Vec<_>>(),
        "scheme": crate::prefs::md_scheme_of(theme),
        // 設定の定義の一覧（pref_items::ITEMS）の名前と、オン・オフの欄の名前（Electron 版の ITEMS にあたる）
        "keys": crate::pref_items::ITEMS.iter().map(|it| it.key).collect::<Vec<_>>(),
        "toggles": crate::pref_items::ITEMS
            .iter()
            .filter(|it| matches!(it.kind, crate::pref_items::Kind::Toggle { .. }))
            .map(|it| it.key)
            .collect::<Vec<_>>(),
    })))
}
