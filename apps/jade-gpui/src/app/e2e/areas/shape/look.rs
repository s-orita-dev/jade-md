//! shape.rs の子: このまとまりのケース（tools/e2e/cases/shape-look.test.mjs）が使う状態と命令。
//! 画面の形・状態の印・アウトラインの番号・分割表示・形とほかの規則のぶつかり・一覧のスクロールバー。
//!
//! 色と寸法は、なるべくケースの側で描いた結果（app.painted）から読む。ここに出すのは、描いた結果から読めないものだけ:
//!   - 形の宣言（shapes_gen.rs の SHAPES を、Electron 版の themelist.js の look と同じ書き方にしたもの）
//!   - 描いた結果と比べる色（今のテーマの強調色・注意の色など。Electron 版が var(--…) を当てた見本の要素で読む値）
//!   - 見本の要素（Electron 版の probe）: 形の関数に空の div を通して、付いた太さ・影を読む。
//!     GPUI の描いた結果の記録には、影と字の太さが無いため
//!   - 状態の印の中身（アイコンの名前・角印の字。アイコンの線と字の形は、描いた結果から読めないため）
//!   - 最近開いたメモの並び（ホームの「最近開いたメモ」の行が、どのメモかを知るため）

use super::super::prelude::*;
use crate::shape::{Head, ShapeDef, TabLook};

/// 色を、描いた結果（painted）と同じ `#rrggbbaa` にする（Hsla を通して、同じ丸め方にする）
fn hex(c: gpui::Rgba) -> String {
    super::super::super::hex(c.into())
}

/// 形の宣言を、Electron 版の themelist.js の look（shape.test.js の N1_SHAPE など）と同じ書き方にする。
/// focus（入力欄のフォーカスの輪）と影の層の数は、jade-rs の宣言に無い（描画の側で決めている）ので出さない
fn decl(s: &ShapeDef) -> Value {
    let px = |v: f32| format!("{v}px");
    json!({
        "radius": px(s.radius),
        "radiusLg": px(s.radius_lg),
        "radiusChip": px(s.radius_chip),
        // 選択中のメモの「角丸 影 文字の太さ」。角丸は --radius、影は付けない
        "sel": format!("{} none {}", px(s.radius), if s.sel_bold { 700 } else { 400 }),
        "selBg": if s.sel_accent { "accent" } else { "theme" },
        // 選択中のタブ: 窓枠は線で囲んだ箱（Electron 版は内側の 1px の影）、ブロックは塗るだけ、帳面は罫の箱（影は 0）
        "tab": match s.tab {
            TabLook::Outline => "0px 0px 0px 1px inset",
            TabLook::Fill => "none",
            TabLook::Ledger => "0px 0px 0px 0px inset",
        },
        "tabBorder": if s.tab == TabLook::Ledger { "line" } else { "none" },
        "mark": if s.seal { "seal" } else { "icon" },
        "frame": if s.pane_frame { format!("line {}", px(s.radius)) } else { "none 0px".to_owned() },
        "head": match s.head {
            Head::Line => "line",
            Head::Cut => "cut",
            Head::Band => "band",
            Head::Plain => "plain",
        },
        // 影は、ぼかすかどうかだけ（層の数はテーマの --shadow で決まる）
        "shadow": if s.hard_shadow { "hard" } else { "blur" },
    })
}

/// 状態の `shape.look_` の段
pub(super) fn state(
    app: &mut JadeApp,
    _window: &mut Window,
    cx: &mut Context<JadeApp>,
) -> Option<Value> {
    let looks: serde_json::Map<String, Value> = crate::shape::SHAPES
        .iter()
        .map(|s| (s.key.to_owned(), decl(s)))
        .collect();
    let themes: Vec<Value> = crate::themes_gen::THEMES
        .iter()
        .map(|t| json!({ "key": t.key, "shape": crate::shape::fixed_by(t.key).map(|s| s.key) }))
        .collect();
    // 見本の要素（Electron 版の probe）: 形の関数が付ける太さ・影を読む
    let mut sel = crate::shape::side_selected(div());
    let sel_weight = sel
        .style()
        .text
        .as_ref()
        .and_then(|t| t.font_weight)
        .map_or(400., |w| w.0)
        .round();
    let mut focused = crate::shape::input_frame(div(), true, gpui::rgba(0));
    let focus_shadow = focused.style().box_shadow.as_ref().map_or(0, Vec::len);
    // 浮く物の影（--shadow）: 層ごとに、ぼかしがあるか（Electron 版の shape() の shadow と同じ書き方）
    let layers = crate::theme::current().shadow;
    let shadow = if layers.is_empty() {
        "none".to_owned()
    } else {
        let blurred = layers.iter().any(|l| l.blur > 0.);
        format!("{}×{}", if blurred { "blur" } else { "hard" }, layers.len())
    };
    let sh = &crate::theme::current().sh;
    let colors = json!({
        "accent": hex(crate::theme::accent()),
        // （jade-rs）強調色を字・細い印に使う所の色（--accent-text。R173）
        "accent_text": hex(crate::theme::accent_text()),
        "side_accent": hex(crate::theme::side_accent()),
        "side_fill": hex(gpui::rgba(sh.side_fill)),
        "accent_fill": hex(crate::shape::accent_fill()),
        "warn": hex(crate::theme::warn()),
        "side_warn": hex(crate::theme::side_warn()),
        "side_bg": hex(crate::theme::side_bg()),
        // 地の色（tools/e2e/cases/accent.test.mjs が、Light・Dark の地の見直しを比べるため）
        "bg": hex(crate::theme::bg()),
        // 線（--line）とボタンの地（--btn-bg）。コードブロックのコピーのボタンの枠と地を比べるため（copy-button.test.mjs）
        "line": hex(crate::theme::border()),
        "btn_bg": hex(crate::theme::btn_bg()),
        // 浮く物の地（--panel）。長い文の列のセルのコピーのボタンの地を比べるため（copy-button.test.mjs）
        "panel": hex(crate::theme::panel()),
    });
    // 状態ごとの印の中身: 標準の形はアイコンの名前、帳面は角印の字（どちらも描いた結果からは読めない）
    let marks: serde_json::Map<String, Value> = [
        ("active", jade_core::Status::Active),
        ("on-hold", jade_core::Status::OnHold),
        ("done", jade_core::Status::Done),
        ("dropped", jade_core::Status::Dropped),
    ]
    .into_iter()
    .map(|(k, s)| {
        let v = if crate::shape::current().seal {
            super::super::super::super::seal_look(s, false).0.to_owned()
        } else {
            format!("{:?}", super::super::super::super::status_icon(s))
        };
        (k.to_owned(), json!(v))
    })
    .collect();
    // アウトラインの見出しの文字と節の番号（Electron 版の .ip-h の文字と data-no）。
    //   番号は帳面のときだけ描くので、どのテーマでも読めるよう、情報パネルと同じ作り方（ledger::outline_numbers）で出す
    let outline = app.doc.as_ref().map(|d| {
        let headings = d.editor.read(cx).headings();
        let levels: Vec<u8> = headings.iter().map(|h| h.0).collect();
        let nos = crate::ledger::outline_numbers(&levels);
        headings
            .iter()
            .zip(nos)
            .map(|((_, text, _), no)| json!({ "text": text, "no": no }))
            .collect::<Vec<_>>()
    });
    Some(json!({
        "outline": outline,
        "looks": looks,
        "def": crate::shape::DEFAULT_SHAPE,
        "standard": crate::shape::STANDARD_SHAPES,
        "themes": themes,
        "probe": { "sel_weight": sel_weight, "focus_shadow": focus_shadow, "shadow": shadow },
        "colors": colors,
        "marks": marks,
        "recent": app.recent,
    }))
}

/// `shape.<名前>` の命令のうち、このまとまりのもの（知らない名前なら None）。名前の頭は `look_` にする
pub(super) fn command(
    _app: &mut JadeApp,
    _name: &str,
    _req: &Value,
    _window: &mut Window,
    _cx: &mut Context<JadeApp>,
) -> Option<Result<Value, String>> {
    None
}
