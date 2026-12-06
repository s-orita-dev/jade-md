//! 色と文字の大きさ。テーマは Electron 版の themes.css の 7 つ（色の表は tools/gen-themes.mjs が作る themes_gen.rs）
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

use crate::themes_gen::{
    ACCENT_GLASS_THEMES, ACCENT_OF, ACCENT_THEMES, ACCENTS, FONT_UI, GLASS_THEMES, MD_KEYS,
    MdColors, THEMES, Theme,
};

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

/// 知らないテーマのときは dark（Electron 版の既定。`term` は Electron 版の OLD_THEMES で dark）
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

// ---------- （jade-rs）強調の色（設定の accentColor。Electron 版に無い。apps/jade-gpui/themes/accents.css） ----------
static ACCENT_TABLE: [Theme; ACCENT_THEMES.len()] = ACCENT_THEMES;
static ACCENT_GLASS_TABLE: [Theme; ACCENT_GLASS_THEMES.len()] = ACCENT_GLASS_THEMES;
/// 既定の強調の色（翡翠。テーマのそのままの色）
pub const DEFAULT_ACCENT: &str = "jade";
static ACCENT: RwLock<&'static str> = RwLock::new(DEFAULT_ACCENT);

/// 強調の色を選べるテーマか（Light・Dark。ほかのテーマは、色そのものが持ち味なので選べない）
pub fn accent_selectable(theme: &str) -> bool {
    matches!(theme, "light" | "dark")
}

/// 設定の値を候補の名前にする（候補に無い名前・無しは、既定の翡翠）
fn accent_key(key: &str) -> &'static str {
    ACCENTS
        .iter()
        .map(|(k, _)| *k)
        .find(|k| *k == key)
        .unwrap_or(DEFAULT_ACCENT)
}

/// 強調の色を決める（候補に無い名前は、既定の翡翠）。色は、次の activate で決め直す
pub fn set_accent(key: &str) {
    *ACCENT.write().unwrap_or_else(|e| e.into_inner()) = accent_key(key);
}

/// key のテーマ（知らない名前は dark）。glass ならすりガラスの色。今の強調の色を当てる
fn find(key: &str, glass: bool) -> &'static Theme {
    find_with(
        key,
        glass,
        *ACCENT.read().unwrap_or_else(|e| e.into_inner()),
    )
}

/// find の本体。Light・Dark で強調の色（accent）を選んでいれば、その色を当てた表（ACCENT_THEMES）から取る
fn find_with(key: &str, glass: bool, accent: &str) -> &'static Theme {
    if accent != DEFAULT_ACCENT && accent_selectable(key) {
        let table = if glass {
            &ACCENT_GLASS_TABLE
        } else {
            &ACCENT_TABLE
        };
        if let Some((t, _)) = table
            .iter()
            .zip(ACCENT_OF)
            .find(|(t, of)| t.key == key && *of == accent)
        {
            return t;
        }
    }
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

/// パレットの探し方の種類（ブロックの形の、入力欄の右端の札）
#[derive(Clone, Copy)]
pub enum PaletteKind {
    Memo,
    Command,
    Heading,
}

/// テーマ t の、探し方の札の字の色（--kind-memo・--kind-cmd・--kind-head）: 種類の色を、濃い字の色へ 3 割寄せる。
/// 見出しの種類は、強調色の字（--accent-text）から作る
/// （titlebar_gen の BLOCK_CMD_KIND_MIX）
pub fn palette_kind_of(t: &Theme, kind: PaletteKind) -> Rgba {
    let base = match kind {
        PaletteKind::Memo => t.c.syn.func,
        PaletteKind::Command => t.c.warn,
        // 見出しの種類は字なので、強調色の字（--accent-text。R173。Electron 版は --accent）から作る
        PaletteKind::Heading => t.c.accent_text,
    };
    mix(
        rgba(base),
        rgba(t.c.text_strong),
        crate::titlebar_gen::BLOCK_CMD_KIND_MIX,
    )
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
    let a = active();
    if a.theme.c.bg == a.solid.c.bg {
        bg()
    } else {
        rgba(0)
    }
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
/// 強調色の上の文字の色（--on-accent）
pub fn on_accent() -> Rgba {
    rgba(current().c.on_accent)
}
/// 現在地の丸（--here。帳面は朱）
pub fn here() -> Rgba {
    rgba(current().c.here)
}
/// 帳面の朱（--shu。帳面のほかは --danger）
pub fn shu() -> Rgba {
    rgba(current().c.shu)
}
/// 帳面の札の薄い黄（--chip。帳面のほかは --hover）
pub fn chip() -> Rgba {
    rgba(current().c.chip)
}
/// いちばん濃い文字の色（--text-strong）
pub fn text_strong() -> Rgba {
    rgba(current().c.text_strong)
}
pub fn selected_bg() -> Rgba {
    rgba(current().c.selection)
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
/// サイドバーの欄の中の区切りの線（--side-line-soft）
pub fn side_line_soft() -> Rgba {
    rgba(current().c.side_line_soft)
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

    /// Electron 版の並びから、jade-rs で出さない Jade・Deep Jade を除いた 5 つ（2026-12-01 のユーザーの決め）
    #[test]
    fn five_themes_in_electron_order_without_jade() {
        let keys: Vec<&str> = TABLE.iter().map(|t| t.key).collect();
        assert_eq!(
            keys,
            [
                "light",
                "dark",
                "solarized-osaka",
                "solarized-okinawa",
                "ledger"
            ]
        );
        let glass: Vec<&str> = GLASS_TABLE.iter().map(|t| t.key).collect();
        assert_eq!(glass, keys);
        // 初期値の番号は dark
        assert_eq!(TABLE[DEFAULT_INDEX].key, "dark");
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
    fn unknown_theme_is_dark() {
        let a = resolve("知らないテーマ", false, &[], false);
        assert_eq!(a.theme.key, "dark");
        assert!(a.theme.dark);
        assert_eq!(resolve("term", false, &[], false).theme.key, "dark");
        assert_eq!(resolve("ledger", false, &[], false).theme.key, "ledger");
    }

    #[test]
    fn md_override_wins() {
        let heading = MD_KEYS.iter().position(|(k, _)| *k == "heading").unwrap();
        let base = resolve("light", false, &[], false);
        let over = resolve("light", false, &[(heading, 0x112233ff)], false);
        assert_eq!(over.md.heading, 0x112233ff);
        // 選んでいない項目はテーマの色のまま
        assert_eq!(over.md.link, base.md.link);
        // 範囲の外の番号は無視する
        assert_eq!(
            resolve("light", false, &[(99, 1)], false).md.heading,
            base.md.heading
        );
    }

    #[test]
    fn always_marks_fades_only_default_mark() {
        let plain = resolve("dark", false, &[], false);
        let faded = resolve("dark", false, &[], true);
        assert_eq!(plain.md.mark & 0xff, 0xff);
        assert_eq!(faded.md.mark & 0xff, 0x9e); // 255 * 0.62 = 158.1
        assert_eq!(faded.md.mark & !0xff, plain.md.mark & !0xff);
        // 色を選んでいれば、薄くしない
        let chosen = resolve("dark", false, &[(mark_index(), 0x9cb383ff)], true);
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
        // 切り替えは activate の glass で決まり、知らないテーマはすりガラスの dark。
        // 浮く物の地（solid）は、すりガラスの間も不透明
        //   （jade-rs）Light の地は紙の色へ半分寄せた #f9f8f6、Dark の地は Slate の #373b41（overrides.css。2026-12-01 のユーザーの決め）
        let on = resolve("light", true, &[], false);
        assert_eq!(on.theme.c.bg, 0xf9f8f6d1);
        assert_eq!(on.solid.c.bg, 0xf9f8f6ff);
        assert_eq!(resolve("light", false, &[], false).theme.c.bg, 0xf9f8f6ff);
        assert_eq!(resolve("知らない", true, &[], false).theme.c.bg, 0x373b41e0);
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

    #[test]
    fn callout_colors_follow_style_css_and_ledger() {
        // style.css 605〜611 行の --co（どの標準テーマでも同じ）
        let light = resolve("light", false, &[], false).theme;
        let co = &light.co;
        assert_eq!(
            [co.note, co.tip, co.important, co.warning, co.danger],
            [0x4a8fe0ff, 0x2ea36bff, 0x9a6bd8ff, 0xd99a23ff, 0xe0524aff]
        );
        // 帳面は墨（--text）で、注意・警告だけ朱（themes.css 608・609 行）
        let ledger = &resolve("ledger", false, &[], false).theme.co;
        assert_eq!(ledger.note, 0x111111ff);
        assert_eq!(ledger.danger, 0xd7391fff);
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

    #[test]
    fn shadow_layers_from_theme() {
        // ライトは近い影と遠い影の 2 層、帳面はぼかさない 1 層（themes.css 74・219 行）
        let light = resolve("light", false, &[], false).theme;
        assert_eq!(light.shadow.len(), 2);
        assert_eq!((light.shadow[1].y, light.shadow[1].blur), (10.0, 28.0));
        let ledger = resolve("ledger", false, &[], false).theme;
        assert_eq!(ledger.shadow.len(), 1);
        assert_eq!((ledger.shadow[0].x, ledger.shadow[0].blur), (3.0, 0.0));
    }
    /// 失敗の知らせの地は themes.css のテーマごとの --danger-bg（46・67 行など。ダーク #3a1f1d、ライト #fdecea）
    #[test]
    fn danger_bg_from_themes_css_for_every_theme() {
        let by = |table: &'static [Theme], key: &str| table.iter().find(|t| t.key == key).unwrap();
        assert_eq!(danger_bg_of(by(&TABLE, "dark")), 0x3a1f1dff);
        assert_eq!(danger_bg_of(by(&TABLE, "light")), 0xfdeceaff);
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
        let by =
            |table: &'static [Theme], key: &str| &table.iter().find(|t| t.key == key).unwrap().c;
        // rgba(161, 172, 195, .1)・rgba(12, 41, 84, .07)
        assert_eq!(by(&TABLE, "dark").code_inline_veil, 0xa1acc31a);
        assert_eq!(by(&TABLE, "light").code_inline_veil, 0x0c295412);
        // 不透明のテーマでは、地の色の上に重ねる前提なので --code-inline-bg とは違う
        assert_ne!(
            by(&TABLE, "dark").code_inline_veil,
            by(&TABLE, "dark").code_inline_bg
        );
    }

    /// （jade-rs）強調の色: 既定（翡翠）・知らない値は今の色のまま。選べるのは Light・Dark だけで、
    /// ほかのテーマは選んでいても、そのテーマの色のまま
    #[test]
    fn accent_defaults_to_jade_and_applies_only_to_light_dark() {
        let plain = |k: &str| THEMES.iter().find(|t| t.key == k).unwrap();
        for k in ["light", "dark"] {
            assert_eq!(
                find_with(k, false, DEFAULT_ACCENT).c.accent,
                plain(k).c.accent
            );
        }
        // 既定の翡翠の強調色（塗り・線・字のもと）は、Electron 版の値のまま（ユーザーの決め「既定は今の色」）。
        //   字のために見直すのは --accent-text の方（R173）。すりガラスのオン・オフとも同じ
        for glass in [false, true] {
            assert_eq!(
                find_with("light", glass, DEFAULT_ACCENT).c.accent,
                0x23876aff
            );
            assert_eq!(
                find_with("dark", glass, DEFAULT_ACCENT).c.accent,
                0x3fb58cff
            );
            assert_eq!(find_with("light", glass, DEFAULT_ACCENT).c.here, 0x23876aff);
            assert_eq!(find_with("dark", glass, DEFAULT_ACCENT).c.here, 0x3fb58cff);
        }
        assert_eq!(accent_key("amber"), DEFAULT_ACCENT);
        assert_eq!(accent_key(""), DEFAULT_ACCENT);
        assert_eq!(accent_key("indigo"), "indigo");
        // Light は 600（線・塗り）と 700（字）、Dark は 400 と 300
        let li = find_with("light", false, "indigo");
        assert_eq!((li.c.accent, li.md.link), (0x3a4fd1ff, 0x3245acff));
        let ds = find_with("dark", true, "sky");
        assert_eq!((ds.c.accent, ds.md.link), (0x6ba8d9ff, 0x8ec4f1ff));
        // 塗り（ブロックの選んだタブ・行）も、選んだ色から作る
        assert_ne!(li.sh.accent_fill, plain("light").sh.accent_fill);
        // 地は Light・Dark の見直した値のまま（強調の色は地を変えない）
        assert_eq!(li.c.bg, plain("light").c.bg);
        for k in ["solarized-osaka", "solarized-okinawa", "ledger"] {
            assert_eq!(
                find_with(k, false, "coral").c.accent,
                plain(k).c.accent,
                "{k}"
            );
        }
        // 候補ごとに、Light・Dark のすりガラスのオン・オフがそろっている
        for (a, _) in ACCENTS {
            for k in ["light", "dark"] {
                for glass in [false, true] {
                    assert_eq!(find_with(k, glass, a).key, k);
                    assert_ne!(
                        find_with(k, glass, a).c.accent,
                        find_with(k, glass, DEFAULT_ACCENT).c.accent,
                        "{k}@{a}（すりガラス {glass}）"
                    );
                }
            }
        }
    }

    /// gpui の色（0〜1）を 0xRRGGBBAA にする
    fn to_u32(c: Rgba) -> u32 {
        let b = |v: f32| (v * 255.).round() as u32;
        (b(c.r) << 24) | (b(c.g) << 16) | (b(c.b) << 8) | b(c.a)
    }

    /// パレットの見出しの種類の字（ブロックの札）は字なので、強調色の字（--accent-text）から作り、塗りの強調色（--accent）
    /// からは作らない（R173。Light・Dark の全部の候補・すりガラスのオン・オフ）
    #[test]
    fn palette_heading_kind_uses_accent_text() {
        let mix_strong = |base: u32, t: &Theme| {
            to_u32(mix(
                rgba(base),
                rgba(t.c.text_strong),
                crate::titlebar_gen::BLOCK_CMD_KIND_MIX,
            ))
        };
        for glass in [false, true] {
            for k in ["light", "dark"] {
                for a in std::iter::once(DEFAULT_ACCENT).chain(ACCENTS.iter().map(|(a, _)| *a)) {
                    let t = find_with(k, glass, a);
                    let got = to_u32(palette_kind_of(t, PaletteKind::Heading));
                    assert_eq!(
                        got,
                        mix_strong(t.c.accent_text, t),
                        "{k}@{a}（すりガラス {glass}）"
                    );
                    assert_ne!(
                        got,
                        mix_strong(t.c.accent, t),
                        "{k}@{a}（すりガラス {glass}）"
                    );
                }
            }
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

    /// （jade-rs）地を見直した Light・Dark と、強調の色を当てた Light・Dark（全部の候補）は、どの組でも字・印と地の比が
    /// 下限を保つ（字は補足の字も強調色の字も 4.5・印と線 3。ブロックの選択・タブのベタ塗りの上の字も）。
    /// 字の強弱（本文と補足）と、暗い地の窓枠の選んだ行の見分けも見る（R171〜R174）。
    /// すりガラスは、2026-12-01 に実機で測った窓の下地（窓の明暗ごとに黒・白・青の壁紙。tools/visual/glass.ps1。
    /// .audit/theme-indigo/proposals.md の 0 章）に重ねて測る
    #[test]
    fn accent_themes_keep_contrast() {
        let light_unders = [[134.; 3], [227.; 3], [148., 173., 243.]];
        let dark_unders = [[55.; 3], [145.; 3], [50., 89., 212.]];
        let mut problems = Vec::new();
        let mut rows: Vec<(String, &Theme, bool)> = Vec::new();
        for glass in [false, true] {
            for k in ["light", "dark"] {
                rows.push((k.to_owned(), find_with(k, glass, DEFAULT_ACCENT), glass));
                for (a, _) in ACCENTS {
                    rows.push((format!("{k}@{a}"), find_with(k, glass, a), glass));
                }
            }
        }
        for (label, t, glass) in rows {
            let jade = !label.contains('@');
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
                        "ブロックの選択の字 / 塗り",
                        t.sh.on_side_fill,
                        over(t.sh.side_fill, side),
                        4.5,
                    ),
                    (
                        "ブロックのタブの字 / 塗り",
                        t.c.on_accent,
                        over(t.sh.accent_fill, bg),
                        4.5,
                    ),
                    (
                        "窓枠の選択の字 / 地",
                        t.c.side_sel_text,
                        over(t.c.side_sel_bg, side),
                        4.5,
                    ),
                    // 字の強弱（R172）: 補足の字は、本文の字・一覧の名前から明るさで見分けられる
                    //   （Electron 版の Dark は 2.29・2.33。Slate に替えた後の Dark は 1.57・1.30、すりガラスは 1.00 だった）
                    ("本文の字 / 補足の字", t.c.text, ch(t.c.sub), 1.7),
                    // パレットの見出しの種類の字（ブロックの札。帯の地の上。R173）
                    (
                        "パレットの見出しの種類の字 / 帯の地",
                        to_u32(palette_kind_of(t, PaletteKind::Heading)),
                        over(t.c.bar_bg, u),
                        4.5,
                    ),
                    ("一覧の名前 / 件数", t.c.side_text, ch(t.c.side_sub), 1.7),
                ];
                // 強調色を字・細い印に使う所（--accent-text。Aa のオン・鍵の印・「共有中 — 終了」など。R173）は、
                //   すりガラスの実測の下地でも 4.5
                pairs.push(("強調色の字 / 地", t.c.accent_text, bg, 4.5));
                pairs.push(("強調色の字 / 面", t.c.accent_text, panel, 4.5));
                // 窓枠の一覧の選んだ行（R171）: 暗い地では、選んだ行が地より明るく、乗せた行より目立つ
                //   （Electron 版の Dark は地との比 1.43・乗せた行との比 1.23。Slate に替えた後は 1.01〜1.11 で地に溶けた）。
                //   明るい地は、Electron 版も色合いで見分ける（地との比 1.06）ので外す
                if t.dark {
                    let sel = over(t.c.side_sel_bg, side);
                    let hover = over(t.c.side_hover, side);
                    let min = if glass { 1.3 } else { 1.5 };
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
                // 外す組（理由つき）:
                //   ・既定（翡翠）の強調の役の色（リンク・タグ・強調色・引用の線）は、Electron 版の値のまま
                //     （強調の色の既定は今の色、というユーザーの決め）。その値は Electron 版でも下限を割る組がある
                //     （Light のタグは白い地で 4.43:1）。見直すなら、強調の色の表と同じ段の決まりで別に決める
                //   ・保留の印（注意の色）は、強調の色に関わらない Electron 版の値のまま
                //   強調色を字に使う所（「強調色の字」）は既定でも外さない。地を替えたのは jade-rs で、Electron 版の Dark
                //   では 6.36 あった（R173）
                let kept = |name: &str| {
                    (jade
                        && ["リンク / 地", "タグ / 地", "強調色 / 地", "引用の線 / 地"]
                            .contains(&name))
                        || name == "保留の印 / サイドバーの地"
                };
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
