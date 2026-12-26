//! 色と文字の大きさ。テーマは Stone Light・Stone Dark の 2 つ（色の表は theme_table.rs）
//!
//! 色は描画のたびにこの関数から取る。使うテーマは全体で 1 つなので、グローバルに持つ
//! （各部品にテーマを渡して回らずに済むため。切り替えたら画面を描き直す）。
//! 関数の名前は使う場所の言い方で、Electron 版の CSS の変数に次のように対応する:
//! bg→--bg、border→--line、text→--text、muted→--sub、accent→--accent、hover_bg→--hover、
//! selected_bg・selection→--selection、code_bg→--code-inline-bg、code_block_bg→--code-bg、
//! found→--mark-bg、error→--danger、diff_added・diff_removed→--add-bg・--del-bg、syntax→--syn-*、
//! bar_bg→--bar-bg（タブの帯・下の帯・右の情報パネル）、side_*→--side-*（左のサイドバー）、
//! callout→コールアウトの --co。ほかは変数の名前のまま（panel→--panel、warn→--warn など）。
//! color-mix(in srgb, 色 N%, transparent) は tint で作る（タグの札の地は accent の 12% など）。
//! 書式の色（code_text・link・link_missing・tag）は、書式の色の設定（上書き）を解決した値。
//! すりガラスがオンの間は、地色が半透明の表（GLASS_THEMES）から取る（窓の Acrylic は glass.rs）。
//! ただし bg（浮く物・部品の地）は不透明のまま。GPUI には CSS の backdrop-filter が無く、
//! 半透明にすると下の文字がぼけずに透けて読めなくなるため。半透明の地は ground・window_bg だけ

use std::sync::RwLock;

use gpui::{BoxShadow, Hsla, Rgba, point, px, rgba};

use crate::theme_table::{FONT_UI, GLASS_THEMES, MD_KEYS, MdColors, THEMES, Theme};

/// 画面の字体（--font-gothic の先頭。続きの字体は style::JadeStyled::font_ui）
pub const UI_FONT: &str = FONT_UI[0];

/// 画面の字体を付ける（設定の「外観」の uiFont・uiFontLatin。選んでいなければテーマの既定）。
/// 子の要素・子の画面（編集欄など）は、この字体を受け継ぐ
pub fn ui_font<E: gpui::Styled>(el: E) -> E {
    with_pref_fonts(el, "uiFont", "uiFontLatin")
}

/// 本文とタイトルの字体を付ける（設定の「本文」の docFont・docFontLatin）
pub fn doc_font<E: gpui::Styled>(el: E) -> E {
    with_pref_fonts(el, "docFont", "docFontLatin")
}

fn with_pref_fonts<E: gpui::Styled>(el: E, main: &str, latin: &str) -> E {
    let pref = |k: &str| crate::prefs::str_of(k).unwrap_or_default();
    crate::style::with_fonts(
        el,
        &crate::pref_items::font_stack(&pref(main), &pref(latin)),
    )
}

/// 表を 'static に置く（THEMES は const なので、そのままでは実行時の番号で 'static の参照を取れない）
static TABLE: [Theme; THEMES.len()] = THEMES;
static GLASS_TABLE: [Theme; GLASS_THEMES.len()] = GLASS_THEMES;

/// 知らないテーマのときは Stone Dark
const DEFAULT_INDEX: usize = 1;

/// 使っているテーマと、上書きを解決した書式の色
#[derive(Clone, Copy)]
struct Active {
    theme: &'static Theme,
    /// 同じテーマの、すりガラスがオフの色（不透明の地。bg が使う）
    solid: &'static Theme,
    md: MdColors,
}

static ACTIVE: RwLock<Active> = RwLock::new(Active {
    theme: &TABLE[DEFAULT_INDEX],
    solid: &TABLE[DEFAULT_INDEX],
    md: THEMES[DEFAULT_INDEX].md,
});

/// key のテーマ（知らない名前は Stone Dark）。glass ならすりガラスの色
fn find(key: &str, glass: bool) -> &'static Theme {
    let table = if glass { &GLASS_TABLE } else { &TABLE };
    table
        .iter()
        .find(|t| t.key == key)
        .unwrap_or(&table[DEFAULT_INDEX])
}

/// 色の不透明度に割合をかける（color-mix(in srgb, 色 N%, transparent) と同じ）
fn fade(color: u32, ratio: f32) -> u32 {
    let a = (color & 0xff) as f32;
    (color & !0xff) | (a * ratio).round() as u32
}

/// 書式の色の項目（MD_KEYS のキー）の欄
pub fn md_slot<'a>(md: &'a mut MdColors, key: &str) -> Option<&'a mut u32> {
    Some(match key {
        "mark" => &mut md.mark,
        "heading" => &mut md.heading,
        "strong" => &mut md.strong,
        "em" => &mut md.em,
        "strike" => &mut md.strike,
        "code" => &mut md.code,
        "link" => &mut md.link,
        "quote" => &mut md.quote,
        "accent" => &mut md.accent,
        _ => return None,
    })
}

/// テーマと書式の色の上書きから、使う色を決める
fn resolve(key: &str, glass: bool, md_override: &[(usize, u32)], always_marks: bool) -> Active {
    let theme = find(key, glass);
    let mut md = theme.md;
    // 記号を常に見せる設定では、記号の色をさらに薄くする（style.css 587 行。選んだ色があればそのまま）
    if always_marks && !md_override.iter().any(|&(i, _)| MD_KEYS[i].0 == "mark") {
        md.mark = fade(md.mark, 0.62);
    }
    for &(i, color) in md_override {
        if let Some(slot) = MD_KEYS.get(i).and_then(|(k, _)| md_slot(&mut md, k)) {
            *slot = color;
        }
    }
    Active {
        theme,
        solid: find(key, false),
        md,
    }
}

/// 使うテーマを決める。`glass` は「ウィンドウをすりガラスにする」設定、
/// `md_override` は書式の色の上書き（MD_KEYS の位置と色）、`always_marks` は「記号を常に表示する」設定
pub fn activate(key: &str, glass: bool, md_override: &[(usize, u32)], always_marks: bool) {
    *ACTIVE.write().unwrap_or_else(|e| e.into_inner()) =
        resolve(key, glass, md_override, always_marks);
}

/// 今のテーマ
pub fn current() -> &'static Theme {
    active().theme
}

/// 今のテーマが暗いか（--scheme が dark）
pub fn is_dark() -> bool {
    current().dark
}

/// 書式の色（テーマの既定に、選んだ色を重ねたもの）
pub fn md() -> MdColors {
    active().md
}

fn active() -> Active {
    *ACTIVE.read().unwrap_or_else(|e| e.into_inner())
}

/// color-mix(in srgb, 色 N%, transparent)。`percent` は 0〜100
pub fn tint(color: Rgba, percent: f32) -> Rgba {
    Rgba {
        a: color.a * percent / 100.0,
        ..color
    }
}

/// filter: brightness(k)（明るさを k 倍にする。1 を超えた分は 1 で止める）
pub fn brighten(color: Rgba, k: f32) -> Rgba {
    let f = |x: f32| (x * k).min(1.0);
    Rgba {
        r: f(color.r),
        g: f(color.g),
        b: f(color.b),
        a: color.a,
    }
}

/// color-mix(in srgb, a N%, b)。`percent` は 0〜100
pub fn mix(a: Rgba, b: Rgba, percent: f32) -> Rgba {
    let t = percent / 100.0;
    let m = |x: f32, y: f32| x * t + y * (1.0 - t);
    Rgba {
        r: m(a.r, b.r),
        g: m(a.g, b.g),
        b: m(a.b, b.b),
        a: m(a.a, b.a),
    }
}

/// 浮く物（ダイアログ・メニュー・検索欄）と部品の地。すりガラスの間も不透明
pub fn bg() -> Rgba {
    rgba(active().solid.c.bg)
}
/// 本文の欄（ペイン・窓枠の箱）の地。すりガラスの間は半透明（themes.css の .content の --bg）
pub fn ground() -> Rgba {
    rgba(current().c.bg)
}
/// 窓全体の地。すりガラスの間は塗らない（themes.css の `:root[data-glass] body`）。
/// 半透明の地を重ねると、そこだけ濃く透けなくなるので、地は本文の欄（ground）とサイドバー・帯に任せる
pub fn window_bg() -> Rgba {
    if is_glass() { rgba(0) } else { bg() }
}
/// すりガラスの色を使っているか（地が半透明）
pub fn is_glass() -> bool {
    let a = active();
    a.theme.c.bg != a.solid.c.bg
}
/// 本文の紙のまわりとタブの段の下に敷く地。すりガラスの間は敷かない: 半透明の紙と重なって、紙が透けなくなる。
/// 代わりに、紙の外の所（タブの段・紙の間の空き）が自分で塗る（gap_bg）
pub fn around_paper() -> Rgba {
    if is_glass() { rgba(0) } else { bar_bg() }
}
/// 紙の外の所が自分で塗る地。すりガラスでなければ、下に敷いた地（around_paper）があるので塗らない
pub fn gap_bg() -> Rgba {
    if is_glass() { bar_bg() } else { rgba(0) }
}
/// タブの帯・下の帯・右の情報パネルの地
pub fn bar_bg() -> Rgba {
    rgba(current().c.bar_bg)
}
/// 左のサイドバーの地
pub fn side_bg() -> Rgba {
    rgba(current().c.side_bg)
}
pub fn border() -> Rgba {
    rgba(current().c.line)
}
/// 本文の表の線と区切り線。部品の線（border）は、面の色の差と一緒に見せる前提で薄く、地の上に線だけを引くと暗いテーマで
/// 見えない（白の 4%）ので、字の色を少し混ぜる
pub fn rule() -> Rgba {
    mix(text(), border(), 6.)
}
/// マウスを乗せた・開いた・フォーカスのある部品の線。ふだんの線より一段だけ濃い（墨や白の線にすると地から浮くので、字の色を 25% だけ混ぜる）
pub fn border_strong() -> Rgba {
    mix(text(), border(), 25.)
}
/// フォーカスのある部品の線（入力欄の枠・キーで動かしたフォーカスの印）。強調色（オレンジ）は使わず、乗せた線より
/// もう一段濃い灰色の 1px にする（2026-12-22。どこに字が入るかは、線の濃さとカーソルで分かる）
pub fn focus_border() -> Rgba {
    mix(text(), border(), 50.)
}
/// 入れ子のリストの字下げ線（--list-guide）
pub fn list_guide() -> Rgba {
    rgba(current().c.list_guide)
}
pub fn text() -> Rgba {
    rgba(current().c.text)
}
pub fn muted() -> Rgba {
    rgba(current().c.sub)
}
pub fn accent() -> Rgba {
    rgba(current().c.accent)
}
/// （jade-rs）強調色を字・細い印に使う所の色（--accent-text。Electron 版は --accent）。塗り・線・フォーカスの輪は accent() のまま。
/// Light・Dark は、地と面・すりガラスの実測の下地で 4.5 にした値（overrides.css・accents.css。R173）。ほかのテーマは --accent と同じ
pub fn accent_text() -> Rgba {
    rgba(current().c.accent_text)
}
/// オンのチェックボックスの塗り。上の印は on_fill()
pub fn check() -> Rgba {
    rgba(current().c.check)
}
/// 危険なボタンの塗り。上の字は on_fill()
pub fn danger_fill() -> Rgba {
    rgba(current().c.danger_fill)
}
/// 色の付いた塗り（check・danger_fill）の上の字と印。明暗のどちらも白
pub fn on_fill() -> Rgba {
    rgba(0xffffffff)
}
/// 強調色の上の文字の色（--on-accent）
pub fn on_accent() -> Rgba {
    rgba(current().c.on_accent)
}
/// 塗りつぶした地 `fill` の上の字・印の色。白と墨のうち、地と見分けやすい方。
/// 白に決め打ちすると、Stone Dark のほぼ白の強調色や、「書式の色」で選んだ明るい色の上で見えない（2026-12-22）
pub fn ink_on(fill: Rgba) -> Rgba {
    const WHITE: u32 = 0xffffffff;
    const INK: u32 = 0x191919ff;
    let bg = u32::from(fill) >> 8;
    let ratio = |c: u32| crate::color::contrast(c >> 8, bg);
    rgba(if ratio(WHITE) >= ratio(INK) {
        WHITE
    } else {
        INK
    })
}
/// 帳面の札の薄い黄（--chip。帳面のほかは --hover）
pub fn chip() -> Rgba {
    rgba(current().c.chip)
}
/// いちばん濃い文字の色（--text-strong）
pub fn text_strong() -> Rgba {
    rgba(current().c.text_strong)
}
/// 選んだ行の地。字の選択（selection）とは別の色
pub fn selected_bg() -> Rgba {
    rgba(current().c.row_sel_bg)
}
/// 入力欄の地（--input-bg。タイトルバーのパンくず）
pub fn input_bg() -> Rgba {
    rgba(current().c.input_bg)
}
pub fn hover_bg() -> Rgba {
    rgba(current().c.hover)
}
/// インラインコードの地
pub fn code_bg() -> Rgba {
    rgba(current().c.code_inline_bg)
}
/// 本文のインラインコード・{{変数}}・伏せ字の地（--code-inline-veil。地の色の上で --code-inline-bg に見える半透明の色で、
/// 下の選択の色を透かす。style.css 558・595・815・816 行、themes.css 54・73・154・183・217・313 行）
pub fn code_veil() -> Rgba {
    rgba(current().c.code_inline_veil)
}
/// 失敗の知らせの地（--danger-bg。style.css 940 行の取込の読めなかったファイルの箱）
pub fn danger_bg() -> Rgba {
    rgba(danger_bg_of(current()))
}
fn danger_bg_of(t: &Theme) -> u32 {
    t.c.danger_bg
}
/// コードブロックの行の地
pub fn code_block_bg() -> Rgba {
    rgba(current().c.code_bg)
}
pub fn code_text() -> Rgba {
    rgba(md().code)
}
pub fn found() -> Rgba {
    rgba(current().c.mark_bg)
}
/// 一致した語の印の文字（--mark-text）
pub fn mark_text() -> Rgba {
    rgba(current().c.mark_text)
}
/// 検索の今の一致の地と文字（--mark-cur-bg・--mark-cur-text。style.css 819 行 .cm-find-cur）
pub fn found_current() -> Rgba {
    rgba(current().c.mark_cur_bg)
}
pub fn found_current_text() -> Rgba {
    rgba(current().c.mark_cur_text)
}
pub fn selection() -> Rgba {
    rgba(current().c.selection)
}
pub fn error() -> Rgba {
    rgba(current().c.danger)
}
pub fn link() -> Hsla {
    rgba(md().link).into()
}
/// リンク先が無い [[リンク]]（リンクの色を薄くしたもの）
pub fn link_missing() -> Hsla {
    rgba(fade(md().link, 0.55)).into()
}
pub fn tag() -> Hsla {
    rgba(md().accent).into()
}
/// 差分の、足した行・消した行の地色
pub fn diff_added() -> Rgba {
    rgba(current().c.add_bg)
}
pub fn diff_removed() -> Rgba {
    rgba(current().c.del_bg)
}

/// 浮く物（メニュー・パレット・検索の箱）の地（--panel）。bg と同じ理由で、すりガラスの間も不透明
pub fn panel() -> Rgba {
    rgba(active().solid.c.panel)
}
/// ボタンの地（--btn-bg）
pub fn btn_bg() -> Rgba {
    rgba(current().c.btn_bg)
}
/// 注意の色（--warn。保留のステータスなど）
pub fn warn() -> Rgba {
    rgba(current().c.warn)
}
/// 欄の中の区切りの線（--line-soft。外枠の --line より一段薄い）
pub fn line_soft() -> Rgba {
    rgba(current().c.line_soft)
}
/// ダイアログの後ろを暗くする幕（--backdrop）
pub fn backdrop() -> Rgba {
    rgba(current().c.backdrop)
}
/// お知らせ（トースト）の地と文字（--toast-bg・--toast-text）
pub fn toast_bg() -> Rgba {
    rgba(current().c.toast_bg)
}
pub fn toast_text() -> Rgba {
    rgba(current().c.toast_text)
}
/// コールアウトの種類の色（--co。線・名前・地の元。地は tint(callout(k), 10.0)）
pub fn callout(kind: crate::callout::CalloutKind) -> Rgba {
    use crate::callout::CalloutKind as K;
    let co = &current().co;
    rgba(match kind {
        K::Note => co.note,
        K::Tip => co.tip,
        K::Important => co.important,
        K::Warning => co.warning,
        K::Danger => co.danger,
    })
}
/// 浮く物の影（--shadow の層。帳面はぼかさない影）
pub fn shadow() -> Vec<BoxShadow> {
    current()
        .shadow
        .iter()
        .map(|l| BoxShadow {
            color: rgba(l.color).into(),
            offset: point(px(l.x), px(l.y)),
            blur_radius: px(l.blur),
            spread_radius: px(l.spread),
        })
        .collect()
}

// ---------- 左のサイドバー（--side-*） ----------

/// サイドバーの入力欄の地（--side-input）
pub fn side_input() -> Rgba {
    rgba(current().c.side_input)
}
pub fn side_text() -> Rgba {
    rgba(current().c.side_text)
}
pub fn side_muted() -> Rgba {
    rgba(current().c.side_sub)
}
pub fn side_border() -> Rgba {
    rgba(current().c.side_line)
}
pub fn side_hover() -> Rgba {
    rgba(current().c.side_hover)
}
pub fn side_selected_bg() -> Rgba {
    rgba(current().c.side_sel_bg)
}
pub fn side_selected_text() -> Rgba {
    rgba(current().c.side_sel_text)
}
pub fn side_accent() -> Rgba {
    rgba(current().c.side_accent)
}
/// サイドバーの一覧・ステータス欄の「保留」の印の色（出すテーマは、どれも --warn。明るい黄にする themes.css 322 行は、jade-rs で出さない Jade だけの規則）
pub fn side_warn() -> Rgba {
    rgba(current().c.side_warn)
}

/// コードブロックの色付けの色（Electron 版の --syn-*）
pub fn syntax(t: crate::highlight::Tok) -> Rgba {
    use crate::highlight::Tok as T;
    let s = &current().c.syn;
    rgba(match t {
        T::Keyword => s.keyword,
        T::String => s.string,
        T::Comment => s.comment,
        T::Number => s.number,
        T::Func => s.func,
        T::Type => s.ty,
        T::Prop => s.prop,
        T::Tag => s.tag,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Electron 版の <dialog> に当たる画面は、どれもテーマの --backdrop で後ろを暗くする（style.css 889 行の
    /// dialog::backdrop。すりガラスは themes.css 301 行で別の色）。黒の半透明を直に書かない
    #[test]
    fn dialogs_dim_with_the_theme_backdrop() {
        for (file, src) in [
            ("app/ask.rs", include_str!("app/ask.rs")),
            ("app/busy.rs", include_str!("app/busy.rs")),
            ("app/history.rs", include_str!("app/history.rs")),
            ("app/import.rs", include_str!("app/import.rs")),
            ("app/rename.rs", include_str!("app/rename.rs")),
            ("app/settings.rs", include_str!("app/settings.rs")),
            (
                "editor/vars_dialog.rs",
                include_str!("editor/vars_dialog.rs"),
            ),
        ] {
            assert!(
                src.contains("backdrop()"),
                "{file} が theme::backdrop() で暗くしていない"
            );
        }
    }

    fn mark_index() -> usize {
        MD_KEYS.iter().position(|(k, _)| *k == "mark").unwrap()
    }

    /// テーマは Stone Light・Stone Dark の 2 つ。すりガラスの表も同じ並び。知らないテーマは Stone Dark
    #[test]
    fn only_stone_light_and_dark() {
        let keys: Vec<&str> = TABLE.iter().map(|t| t.key).collect();
        assert_eq!(keys, ["stone-light", "stone-dark"]);
        let glass: Vec<&str> = GLASS_TABLE.iter().map(|t| t.key).collect();
        assert_eq!(glass, keys);
        assert_eq!(TABLE[DEFAULT_INDEX].key, "stone-dark");
    }

    /// サイドバーの「保留」の印は --warn のまま。すりガラスのオン・オフで変わらない
    /// （明るい黄にする規則は Jade だけの物で、jade-rs は Jade を出さない。themes.css 322 行）
    #[test]
    fn side_on_hold_mark_is_warn_on_every_theme() {
        for t in TABLE.iter().chain(GLASS_TABLE.iter()) {
            assert_eq!(t.c.side_warn, t.c.warn, "{}", t.key);
        }
    }

    #[test]
    fn unknown_theme_is_stone_dark() {
        // 前の版のテーマ（dark・ledger など）も、知らないテーマとして Stone Dark にする
        for k in ["知らないテーマ", "dark", "ledger"] {
            let a = resolve(k, false, &[], false);
            assert_eq!(a.theme.key, "stone-dark", "{k}");
            assert!(a.theme.dark);
        }
    }

    #[test]
    fn md_override_wins() {
        let heading = MD_KEYS.iter().position(|(k, _)| *k == "heading").unwrap();
        let base = resolve("stone-light", false, &[], false);
        let over = resolve("stone-light", false, &[(heading, 0x112233ff)], false);
        assert_eq!(over.md.heading, 0x112233ff);
        // 選んでいない項目はテーマの色のまま
        assert_eq!(over.md.link, base.md.link);
        // 範囲の外の番号は無視する
        assert_eq!(
            resolve("stone-light", false, &[(99, 1)], false).md.heading,
            base.md.heading
        );
    }

    #[test]
    fn always_marks_fades_only_default_mark() {
        let plain = resolve("stone-dark", false, &[], false);
        let faded = resolve("stone-dark", false, &[], true);
        assert_eq!(plain.md.mark & 0xff, 0xff);
        assert_eq!(faded.md.mark & 0xff, 0x9e); // 255 * 0.62 = 158.1
        assert_eq!(faded.md.mark & !0xff, plain.md.mark & !0xff);
        // 色を選んでいれば、薄くしない
        let chosen = resolve("stone-dark", false, &[(mark_index(), 0x9cb383ff)], true);
        assert_eq!(chosen.md.mark, 0x9cb383ff);
    }

    #[test]
    fn glass_switches_to_translucent_ground() {
        // すりガラスの表は、テーマの並びも名前も同じ
        let keys = |t: &[Theme]| t.iter().map(|t| t.key).collect::<Vec<_>>();
        assert_eq!(keys(&GLASS_TABLE), keys(&TABLE));
        for (plain, glass) in TABLE.iter().zip(GLASS_TABLE.iter()) {
            // オフの地色は不透明（GPUI の窓は、Opaque でも半透明の色の後ろを素通しで見せる）
            for c in [plain.c.bg, plain.c.side_bg, plain.c.bar_bg] {
                assert_eq!(c & 0xff, 0xff, "{} の地色が不透明でない", plain.key);
            }
            // オンの地色は半透明で、文字の色は変えない
            for c in [glass.c.bg, glass.c.side_bg, glass.c.bar_bg] {
                assert!(
                    c & 0xff < 0xff,
                    "{} のすりガラスの地色が半透明でない",
                    glass.key
                );
            }
            assert_eq!(plain.c.text, glass.c.text);
        }
        // 切り替えは activate の glass で決まる。浮く物の地（solid）は、すりガラスの間も不透明の同じ色
        for k in ["stone-light", "stone-dark"] {
            let on = resolve(k, true, &[], false);
            let off = resolve(k, false, &[], false);
            assert!(on.theme.c.bg & 0xff < 0xff, "{k}");
            assert_eq!(on.solid.c.bg, off.theme.c.bg, "{k}");
        }
    }

    #[test]
    fn fade_keeps_color() {
        assert_eq!(fade(0x11223344, 0.5), 0x11223322);
        assert_eq!(fade(0x112233ff, 0.55), 0x1122338c);
    }

    #[test]
    fn tint_is_color_mix_with_transparent() {
        let c = tint(rgba(0x23876aff), 12.0);
        assert_eq!(
            (c.r, c.g, c.b),
            (rgba(0x23876aff).r, rgba(0x23876aff).g, rgba(0x23876aff).b)
        );
        assert!((c.a - 0.12).abs() < 1e-6);
    }

    /// brightness(1.08): 各色を 1.08 倍、1 で止める。透明度は変えない
    #[test]
    fn brighten_like_css_filter() {
        let c = brighten(
            Rgba {
                r: 0.5,
                g: 0.95,
                b: 0.0,
                a: 0.4,
            },
            1.08,
        );
        assert!((c.r - 0.54).abs() < 1e-6);
        assert_eq!((c.g, c.b, c.a), (1.0, 0.0, 0.4));
    }

    /// 失敗の知らせの地は、どのテーマにもある（--danger-bg）
    #[test]
    fn danger_bg_for_every_theme() {
        for t in TABLE.iter().chain(GLASS_TABLE.iter()) {
            assert_ne!(danger_bg_of(t), 0, "{}", t.key);
        }
    }
    /// インラインコード・{{変数}}・伏せ字の地は、地の色の上で --code-inline-bg に見える半透明の色（--code-inline-veil）。
    /// 全テーマ・すりガラスのオン・オフで値が入る（themes.css 54・73 行）
    #[test]
    fn code_veil_from_themes_css_for_every_theme() {
        for t in TABLE.iter().chain(GLASS_TABLE.iter()) {
            assert_ne!(t.c.code_inline_veil, 0, "{}", t.key);
        }
        // 不透明のテーマでは、地の色の上に重ねる前提なので --code-inline-bg とは違う
        for t in TABLE.iter() {
            assert_ne!(t.c.code_inline_veil, t.c.code_inline_bg, "{}", t.key);
        }
    }

    fn ch(c: u32) -> [f32; 3] {
        [
            (c >> 24) as f32,
            ((c >> 16) & 0xff) as f32,
            ((c >> 8) & 0xff) as f32,
        ]
    }
    /// 半透明の色を下地に重ねる（0〜255）
    fn over(c: u32, under: [f32; 3]) -> [f32; 3] {
        let a = (c & 0xff) as f32 / 255.;
        let f = ch(c);
        [0, 1, 2].map(|i| f[i] * a + under[i] * (1. - a))
    }
    fn lum(c: [f32; 3]) -> f32 {
        let l = |v: f32| {
            let v = v / 255.;
            if v <= 0.03928 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * l(c[0]) + 0.7152 * l(c[1]) + 0.0722 * l(c[2])
    }
    fn ratio(a: [f32; 3], b: [f32; 3]) -> f32 {
        let (x, y) = (lum(a), lum(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    /// Stone Light・Stone Dark は、すりガラスのオン・オフとも、字・印と地の比が下限を保つ（字は補足の字も 4.5・印と線 3）。
    /// 字の強弱（本文と補足）と、暗い地の選んだ行の見分けも見る。
    /// すりガラスは、2026-12-01 に実機で測った窓の下地（窓の明暗ごとに黒・白・青の壁紙。tools/visual/glass.ps1）に重ねて測る
    #[test]
    fn stone_themes_keep_contrast() {
        let light_unders = [[134.; 3], [227.; 3], [148., 173., 243.]];
        let dark_unders = [[55.; 3], [145.; 3], [50., 89., 212.]];
        let mut problems = Vec::new();
        let rows = [false, true].into_iter().flat_map(|glass| {
            let table = if glass { &GLASS_TABLE } else { &TABLE };
            table.iter().map(move |t| (t.key, t, glass))
        });
        for (label, t, glass) in rows {
            let unders: &[[f32; 3]] = match (glass, t.dark) {
                (false, _) => &[[255.; 3]],
                (true, false) => &light_unders,
                (true, true) => &dark_unders,
            };
            for &u in unders {
                let bg = over(t.c.bg, u);
                let side = over(t.c.side_bg, u);
                let panel = over(t.c.panel, u);
                let mut pairs: Vec<(&str, u32, [f32; 3], f32)> = vec![
                    ("本文の字 / 地", t.c.text, bg, 4.5),
                    // 補足の字（件数・日付・欄の見出し・入力欄の案内）も字なので 4.5（R172。前は 3 で、Dark の補足の字を
                    //   本文の字とほぼ同じ明るさまで上げても止まらなかった。強弱は下の「本文の字 / 補足の字」が見る）
                    ("薄い字 / 地", t.c.sub, bg, 4.5),
                    ("薄い字 / 面", t.c.sub, panel, 4.5),
                    ("リンク / 地", t.md.link, bg, 4.5),
                    ("タグ / 地", t.md.accent, bg, 4.5),
                    ("強調色 / 地", t.c.accent, bg, 3.),
                    ("引用の線 / 地", t.md.quote, bg, 3.),
                    ("サイドバーの字 / 地", t.c.side_text, side, 4.5),
                    ("サイドバーの薄い字 / 地", t.c.side_sub, side, 4.5),
                    ("サイドバーの強調（印） / 地", t.c.side_accent, side, 3.),
                    ("保留の印 / サイドバーの地", t.c.side_warn, side, 3.),
                    (
                        "選んだ行の字 / 地",
                        t.c.side_sel_text,
                        over(t.c.side_sel_bg, side),
                        4.5,
                    ),
                    // 字の強弱（R172）: 補足の字は、本文の字・一覧の名前から明るさで見分けられる。Stone は本文の字を墨より
                    //   一段淡くしている（#3d3d3a）ので、Light のすりガラスで 1.58 になる。それより下がらないことを見る
                    ("本文の字 / 補足の字", t.c.text, over(t.c.sub, bg), 1.5),
                    (
                        "一覧の名前 / 件数",
                        t.c.side_text,
                        over(t.c.side_sub, side),
                        1.7,
                    ),
                ];
                // 強調色を字・細い印に使う所（--accent-text。Aa のオン・鍵の印・「共有中 — 終了」など。R173）は、
                //   すりガラスの実測の下地でも 4.5
                pairs.push(("強調色の字 / 地", t.c.accent_text, bg, 4.5));
                pairs.push(("強調色の字 / 面", t.c.accent_text, panel, 4.5));
                // 一覧の選んだ行（R171）: 暗い地では、選んだ行が地より明るく、乗せた行より目立つ。Stone は選択を控えめな
                //   面の濃淡で示す（2026-12-21 の決め）ので、地との比は 1.32（すりガラスの明るい下地で 1.08）。溶けて見えなく
                //   ならない下限を見る。明るい地は、色合いで見分ける（地との比が小さい）ので外す
                if t.dark {
                    let sel = over(t.c.side_sel_bg, side);
                    let hover = over(t.c.side_hover, side);
                    let min = if glass { 1.05 } else { 1.25 };
                    let r = ratio(sel, side);
                    if r < min {
                        problems.push(format!(
                            "{label}（すりガラス {glass}・下地 {u:?}）選んだ行 / サイドバーの地: {r:.2}"
                        ));
                    }
                    let r = ratio(sel, hover);
                    if r < 1.15 {
                        problems.push(format!(
                            "{label}（すりガラス {glass}・下地 {u:?}）選んだ行 / 乗せた行: {r:.2}"
                        ));
                    }
                }
                // 外す組: 保留の印（注意の色）は、地の色によらない値。引用の線は、Stone では中の灰 #b0aea5 の飾りの線で、
                //   字のように読む物ではない（2026-12-21 の決め。前の 3 の下限は強調の色の線のためのもの）
                let kept =
                    |name: &str| matches!(name, "保留の印 / サイドバーの地" | "引用の線 / 地");
                for (name, fg, back, min) in pairs {
                    if kept(name) {
                        continue;
                    }
                    let r = ratio(over(fg, back), back);
                    if r < min {
                        problems.push(format!(
                            "{label}（すりガラス {glass}・下地 {u:?}）{name}: {r:.2}"
                        ));
                    }
                }
            }
        }
        assert!(problems.is_empty(), "{problems:#?}");
    }
}
