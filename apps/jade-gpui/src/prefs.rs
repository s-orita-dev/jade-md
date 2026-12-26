//! 設定（Electron 版の renderer/prefs.js の ui.prefs）。
//! - jade-gpui の ui-state.json の `prefs` に持つ。項目の名前と値の形は Electron 版と同じ（`lineNumbers`・`autoSaveDelay` など）
//! - jade-gpui の `prefs` がまだ無ければ（初めての起動）、Electron 版の `%APPDATA%\Jade\ui-state.json` の `prefs` を写して始める。
//!   Electron 版のファイルは読むだけで、書き換えない。その後は別々に持つ（Electron 版で変えても入らない）
//! - 知らない項目（まだ使っていないもの）も、そのまま持って書き戻す
//! - 読み込み（裏のスレッド）からも読むので、アプリ全体で 1 つを持つ

use crate::i18n::{tf, tr};
use std::path::{Path, PathBuf};
use std::sync::RwLock;
use std::time::Duration;

use serde_json::{Map, Value};

use std::sync::atomic::{AtomicBool, Ordering};

use crate::theme_table::MD_KEYS;

/// 明暗の選び方の項目名（Electron 版に無い）
const APPEARANCE_KEY: &str = "appearance";

/// 設定の中身（項目名 → 値）
pub type PrefMap = Map<String, Value>;

static PREFS: RwLock<Option<PrefMap>> = RwLock::new(None);

/// 起動時に一度だけ: jade-gpui の設定（無ければ Electron 版の設定を写したもの）を使い始める
pub fn init(saved: Option<PrefMap>, old_dark: Option<bool>) {
    let mut p = starting_prefs(saved, old_dark, electron_prefs);
    migrate_glass(&mut p);
    *PREFS.write().unwrap_or_else(|e| e.into_inner()) = Some(p);
}

/// 始めの設定: jade-gpui の設定（`saved`）、無ければ Electron 版の設定を写したもの、どちらも無ければ空。
/// 言語（`language`）を選んでいなければ、ここで決めて書く（2026-12-09 のユーザーの決め。docs/i18n.md の「言語の決め方」）:
/// - 今の利用者（jade-gpui の設定がある・Electron 版から引き継いだ）は `ja`。更新しても日本語のまま
/// - 新しく入れた人（どちらも無い）は `system`（Windows の表示言語に従う）
///
/// 「無ければ ja と見なす」を毎回の読みでせず、値を書くのは、新しく入れた人の 2 回目の起動（保存した設定はあるが
/// 言語の鍵が無い）を、今の利用者と取り違えないため。書いた後は、設定の「言語 / Language」で選び直せる
///
/// 明暗（`appearance`）も同じ形で決めて書く（2026-12-22 のユーザーの決め「明暗ひきついだほうがいいよ」）:
/// - 今の利用者は、前の版が見せていた明暗（old_brightness）。`old_dark` は、もっと前の版の ui.dark
/// - 新しく入れた人は `system`（Windows の明暗に従う）
fn starting_prefs(
    saved: Option<PrefMap>,
    old_dark: Option<bool>,
    electron: impl FnOnce() -> Option<PrefMap>,
) -> PrefMap {
    let from_jade_rs = saved.is_some();
    let (mut p, existing) = match saved.map(|p| (p, true)) {
        Some(found) => found,
        None => electron().map_or_else(|| (PrefMap::new(), false), |p| (p, true)),
    };
    if !p.contains_key(crate::i18n::PREF_KEY) {
        let lang = if existing { "ja" } else { "system" };
        p.insert(
            crate::i18n::PREF_KEY.to_owned(),
            Value::String(lang.to_owned()),
        );
    }
    if !p.contains_key(APPEARANCE_KEY) {
        let appearance = if existing || old_dark.is_some() {
            old_brightness(p.get("theme").and_then(Value::as_str), old_dark)
        } else {
            Appearance::System
        };
        p.insert(APPEARANCE_KEY.to_owned(), Value::from(appearance.key()));
        // 書式の色も、明暗を初めて決めるこの 1 回だけ移す。毎回移すと、Electron 版から来た人が 2 回目の起動で jade-rs の読み方に
        // 変わり、外した配色も戻る
        migrate_md_schemes(&mut p, from_jade_rs);
    }
    refresh_presets(&mut p);
    p
}

/// 前の版と Electron 版で選べたテーマと、その明暗。明暗の引き継ぎ（old_brightness）と、書式の色の引き継ぎ（migrate_md_schemes）の
/// 両方がここを見る（別々の表だったとき、solarized-okinawa の明暗が食い違った。2026-12-22）
const OLD_THEMES: [(&str, Appearance); 9] = [
    ("light", Appearance::Light),
    ("jade", Appearance::Light),
    ("ledger", Appearance::Light),
    ("stone-light", Appearance::Light),
    ("dark", Appearance::Dark),
    ("jade-deep", Appearance::Dark),
    ("solarized-osaka", Appearance::Dark),
    ("solarized-okinawa", Appearance::Dark),
    ("stone-dark", Appearance::Dark),
];

/// 前の版が使っていたテーマと、その明暗。無い・知らない値（Electron 版の古い term など）は、前の版と同じく dark
fn old_theme(theme: Option<&str>) -> (&'static str, Appearance) {
    OLD_THEMES
        .into_iter()
        .find(|(key, _)| Some(*key) == theme)
        .unwrap_or(("dark", Appearance::Dark))
}

/// 前の版が見せていた明暗。ui.dark（明暗の 2 つだけだった版の値）があれば、前の版と同じくそれが勝つ。
/// `theme` は読むだけで書き換えない
fn old_brightness(theme: Option<&str>, old_dark: Option<bool>) -> Appearance {
    match old_dark {
        Some(true) => Appearance::Dark,
        Some(false) => Appearance::Light,
        None => old_theme(theme).1,
    }
}

/// Electron 版の設定（`%APPDATA%\Jade\ui-state.json` の `prefs`）。読めなければ None
fn electron_prefs() -> Option<PrefMap> {
    let path = Path::new(&std::env::var_os("APPDATA")?)
        .join("Jade")
        .join("ui-state.json");
    prefs_from_ui_state(&std::fs::read_to_string(path).ok()?)
}

/// ui-state.json の中身から `prefs` を取り出す
fn prefs_from_ui_state(text: &str) -> Option<PrefMap> {
    let v = crate::ui_state::parse_json(text).ok()?;
    v.get("prefs")?.as_object().cloned()
}

/// 今の設定のすべて（ui-state.json に書く）
pub fn snapshot() -> PrefMap {
    PREFS
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
        .unwrap_or_default()
}

/// 1 項目の値（無ければ None）
pub fn get(key: &str) -> Option<Value> {
    PREFS
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()?
        .get(key)
        .cloned()
}

/// 1 項目を変える（覚えるのは呼び出し側の save_ui）。`None` は項目を消す（既定に戻す）
pub fn set(key: &str, value: Option<Value>) {
    let mut p = PREFS.write().unwrap_or_else(|e| e.into_inner());
    let p = p.get_or_insert_with(PrefMap::new);
    match value {
        Some(v) => p.insert(key.to_owned(), v),
        None => p.remove(key),
    };
}

/// 「表示を既定に戻す」で消す設定のうち、設定画面の項目の表（pref_items.rs）に無いもの（Electron 版の DISPLAY_KEYS）。
/// 書式の色は、当てた配色（mdSchemeOf）も一緒に外す。保存した配色の一覧（mdSchemes）は戻さない
/// 前の版のテーマ・形・強調の色（theme・shape・accentColor）は読まないので、ここでも消さない（Electron 版の値として残す）
const DISPLAY_KEYS: &[&str] = &["windowGlass", "mdColors", "mdSchemeOf", "letterSpacing"];

/// 表示を既定に戻す: 外観・本文のページの設定だけを消す（消した設定は、読むときに既定値になる）。
/// ほかのページの設定（自動保存・呼び出しのキーなど）と、保存した配色は残す（Electron 版の pref-reset と同じ）
pub fn reset_display() {
    if let Some(p) = PREFS.write().unwrap_or_else(|e| e.into_inner()).as_mut() {
        reset_display_of(p);
    }
}

fn reset_display_of(p: &mut PrefMap) {
    use crate::pref_items::{ITEMS, Page};
    // 言語は外観のページに置くが、見た目ではないので戻さない（英語の人が押して日本語に変わると、戻し方が読めない）
    let page_keys = ITEMS
        .iter()
        .filter(|it| matches!(it.page, Page::Look | Page::Editor))
        .filter(|it| it.key != crate::i18n::PREF_KEY)
        .map(|it| it.key);
    let keys: Vec<&str> = DISPLAY_KEYS.iter().copied().chain(page_keys).collect();
    p.retain(|k, _| !keys.contains(&k.as_str()));
    // 明暗は消さずに既定を書く。消すと、次の起動で starting_prefs が前のテーマの明暗を入れ直す
    p.insert(
        APPEARANCE_KEY.to_owned(),
        Value::from(Appearance::System.key()),
    );
}

/// オン・オフの項目（無ければ `def`）
pub fn bool_or(key: &str, def: bool) -> bool {
    get(key).and_then(|v| v.as_bool()).unwrap_or(def)
}

/// 数の項目（無ければ `def`）
pub fn f64_or(key: &str, def: f64) -> f64 {
    get(key).and_then(|v| v.as_f64()).unwrap_or(def)
}

/// 文字の項目（無ければ None）
pub fn str_of(key: &str) -> Option<String> {
    get(key).and_then(|v| v.as_str().map(str::to_owned))
}

// ---------- 項目ごとの読み方（既定値は Electron 版と同じ） ----------

/// 除外するもの（`ignore`。1 行に 1 つ。無ければ None = 既定の node_modules）
pub fn ignore_text() -> Option<String> {
    str_of("ignore")
}

/// ツリーに出す拡張子（`treeExts`。空白・カンマで区切る。既定は空）
pub fn tree_exts() -> String {
    str_of("treeExts").unwrap_or_default()
}

/// 明暗の選び方（`appearance`。jade-rs だけの項目）。テーマは Stone Light と Stone Dark の 2 つで、どちらを使うかをこれで決める
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Appearance {
    /// Windows の明暗に合わせる（既定）
    System,
    Light,
    Dark,
}

impl Appearance {
    /// 設定画面の並び
    pub const ALL: [Appearance; 3] = [Appearance::System, Appearance::Light, Appearance::Dark];

    /// 設定ファイルの値
    pub fn key(self) -> &'static str {
        match self {
            Appearance::System => "system",
            Appearance::Light => "light",
            Appearance::Dark => "dark",
        }
    }

    /// 設定画面の名前（訳す前の文）
    pub fn label(self) -> &'static str {
        match self {
            Appearance::System => crate::i18n::n_("システムに合わせる"),
            Appearance::Light => crate::i18n::n_("ライト"),
            Appearance::Dark => crate::i18n::n_("ダーク"),
        }
    }

    /// 設定ファイルの値を読む。無い・知らない値はシステムに合わせる
    fn of(value: Option<&str>) -> Self {
        Self::ALL
            .into_iter()
            .find(|a| Some(a.key()) == value)
            .unwrap_or(Appearance::System)
    }
}

/// 今の明暗の選び方（無ければ starting_prefs が起動のときに書く）
pub fn appearance() -> Appearance {
    Appearance::of(str_of(APPEARANCE_KEY).as_deref())
}

/// Windows が暗い表示か（窓の明暗。起動のときと、Windows の明暗が変わったときに set_system_dark で入れる）
static SYSTEM_DARK: AtomicBool = AtomicBool::new(false);

/// Windows の明暗を入れる（main.rs が、窓を開いたときと明暗が変わったときに呼ぶ）
pub fn set_system_dark(dark: bool) {
    SYSTEM_DARK.store(dark, Ordering::Relaxed);
}

/// 使うテーマの名前（stone-light・stone-dark）。前の版の `theme`（Light・Dark・Solarized・Ledger など）・`shape`・`accentColor` は
/// 読まない（theme の明暗だけは、起動のときに starting_prefs が appearance に移す）。設定ファイルのそれらの値は書き換えないので、
/// Electron 版に戻せば元のテーマで開く
pub fn theme_key() -> String {
    theme_key_of(appearance(), SYSTEM_DARK.load(Ordering::Relaxed)).to_owned()
}

fn theme_key_of(appearance: Appearance, system_dark: bool) -> &'static str {
    let dark = match appearance {
        Appearance::System => system_dark,
        Appearance::Light => false,
        Appearance::Dark => true,
    };
    if dark { "stone-dark" } else { "stone-light" }
}

/// 書式の色の、テーマごとの上書き（`mdColors[テーマ]` の `#rrggbb` だけ。MD_KEYS の位置と 0xRRGGBBAA）
pub fn md_overrides(theme: &str) -> Vec<(usize, u32)> {
    md_overrides_of(get("mdColors").as_ref(), theme)
}

/// テーマごとの表（`mdColors`・`mdSchemeOf`）から、そのテーマの分を引く
fn theme_entry<'a>(table: Option<&'a Value>, theme: &str) -> Option<&'a Value> {
    table?.get(theme)
}

fn md_overrides_of(md_colors: Option<&Value>, theme: &str) -> Vec<(usize, u32)> {
    let Some(colors) = theme_entry(md_colors, theme).and_then(Value::as_object) else {
        return Vec::new();
    };
    MD_KEYS
        .iter()
        .enumerate()
        .filter_map(|(i, (key, _))| {
            let hex = colors.get(*key)?.as_str()?.strip_prefix('#')?;
            // 形の違う値（3 桁・名前など）は捨てる（Electron 版の applyMdColors と同じ）
            if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                return None;
            }
            Some((i, (u32::from_str_radix(hex, 16).ok()? << 8) | 0xff))
        })
        .collect()
}

/// そのテーマに最後に当てた配色の id（`mdSchemeOf[テーマ]`。無ければ空）
pub fn md_scheme_of(theme: &str) -> String {
    theme_entry(get("mdSchemeOf").as_ref(), theme)
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default()
}

/// 保存した配色（`mdSchemes` の `{ id, name, colors }`。`theme` は使わない）
pub struct SavedScheme {
    pub id: String,
    pub name: String,
    /// 項目のキー → `#rrggbb`
    pub colors: Map<String, Value>,
}

/// 保存した配色の一覧（形の違うものは飛ばす）
pub fn saved_schemes() -> Vec<SavedScheme> {
    let Some(Value::Array(list)) = get("mdSchemes") else {
        return Vec::new();
    };
    list.iter()
        .filter_map(|s| {
            Some(SavedScheme {
                id: s.get("id")?.as_str()?.to_owned(),
                name: s.get("name")?.as_str()?.to_owned(),
                colors: s.get("colors")?.as_object()?.clone(),
            })
        })
        .collect()
}

/// 配色をそのテーマに当てる（`mdColors[テーマ]` と `mdSchemeOf[テーマ]` を変える。ほかのテーマの分は残す）。
/// 「テーマの色」に戻すときは、`id` を空・`colors` を空にする
pub fn set_scheme(theme: &str, id: &str, colors: Map<String, Value>) {
    for (key, value) in [
        ("mdColors", Value::Object(colors)),
        ("mdSchemeOf", Value::String(id.to_owned())),
    ] {
        let next = with_theme_entry(get(key), theme, value);
        set(key, Some(next));
    }
}

/// そのテーマで選んだ書式の色（`mdColors[テーマ]`。項目のキー → `#rrggbb`）
pub fn md_colors_of(theme: &str) -> Map<String, Value> {
    theme_entry(get("mdColors").as_ref(), theme)
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default()
}

/// 書式の色を 1 項目だけ変える（`color` が None ならテーマの色に戻す）。いまのテーマの分だけを書き換え、
/// 当てた配色（`mdSchemeOf`）はそのまま（Electron 版の setMdColor と同じ。配色から変えたことは画面で示す）
pub fn set_md_color(theme: &str, key: &str, color: Option<u32>) {
    let mut colors = md_colors_of(theme);
    match color {
        Some(c) => colors.insert(key.to_owned(), Value::String(format!("#{c:06x}"))),
        None => colors.remove(key),
    };
    let next = with_theme_entry(get("mdColors"), theme, Value::Object(colors));
    set("mdColors", Some(next));
}

/// 2 つの色の組が同じか（項目の順・大文字小文字は問わない。Electron 版の sameColors）
pub fn same_colors(a: &Map<String, Value>, b: &Map<String, Value>) -> bool {
    let norm = |m: &Map<String, Value>, k: &str| {
        m.get(k)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_ascii_lowercase()
    };
    a.keys().chain(b.keys()).all(|k| norm(a, k) == norm(b, k))
}

/// 配色の id（Electron 版の newSchemeId と同じく、時刻と乱数の 36 進）
fn new_scheme_id() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    // 乱数の代わりに、ミリ秒より下の桁を 4 文字にする
    format!(
        "{}{}",
        base36(nanos / 1_000_000, 1),
        base36(nanos % 1_000_000 % 36u128.pow(4), 4)
    )
}

/// 36 進の文字（`width` 桁まで 0 で埋める）
fn base36(mut n: u128, width: usize) -> String {
    let mut s = Vec::new();
    while n > 0 || s.len() < width {
        s.push(char::from_digit((n % 36) as u32, 36).unwrap_or('0'));
        n /= 36;
    }
    s.into_iter().rev().collect()
}

/// いまのテーマの色を、名前を付けて配色として保存し、そのテーマに当てる（Electron 版の schemeAction('save')）。
/// 名前が空・標準の配色や保存した配色と同じ名前なら、知らせる文を返す
pub fn save_scheme(theme: &str, name: &str, preset_names: &[&str]) -> Result<(), String> {
    let name = name.trim();
    if name.is_empty() {
        return Err(tr("名前を入れてください").into());
    }
    if preset_names.contains(&name) || saved_schemes().iter().any(|s| s.name == name) {
        return Err(tf!(
            "「{name}」という配色は、もうあります。別の名前にするか、「上書き保存」を使ってください",
            name = name
        ));
    }
    let id = new_scheme_id();
    let scheme = serde_json::json!({
        "id": id,
        "name": name,
        "theme": theme,
        "colors": md_colors_of(theme),
    });
    let mut list = match get("mdSchemes") {
        Some(Value::Array(l)) => l,
        _ => Vec::new(),
    };
    list.push(scheme);
    set("mdSchemes", Some(Value::Array(list)));
    let of = with_theme_entry(get("mdSchemeOf"), theme, Value::String(id));
    set("mdSchemeOf", Some(of));
    Ok(())
}

/// 保存した配色 `id` を、いまのテーマの色で上書きする（Electron 版の schemeAction('overwrite')）
pub fn overwrite_scheme(theme: &str, id: &str) {
    let colors = Value::Object(md_colors_of(theme));
    update_schemes(|list| {
        for s in list.iter_mut().filter(|s| s["id"] == id) {
            s["theme"] = Value::String(theme.to_owned());
            s["colors"] = colors.clone();
        }
    });
}

/// 保存した配色 `id` を消す。当てていたテーマは、色はそのままで「当てた配色」だけ外す（Electron 版と同じ）
pub fn delete_scheme(id: &str) {
    update_schemes(|list| list.retain(|s| s["id"] != id));
    if let Some(Value::Object(mut of)) = get("mdSchemeOf") {
        of.retain(|_, v| v != id);
        set("mdSchemeOf", Some(Value::Object(of)));
    }
}

fn update_schemes(f: impl FnOnce(&mut Vec<Value>)) {
    if let Some(Value::Array(mut list)) = get("mdSchemes") {
        f(&mut list);
        set("mdSchemes", Some(Value::Array(list)));
    }
}

/// 設定の項目（テーマ → 値の表）の、そのテーマの分だけを入れ替える（表でなければ作り直す）
fn with_theme_entry(table: Option<Value>, theme: &str, value: Value) -> Value {
    let mut map = match table {
        Some(Value::Object(m)) => m,
        _ => Map::new(),
    };
    map.insert(theme.to_owned(), value);
    Value::Object(map)
}

/// 自動保存（`autoSave` がオンなら、`autoSaveDelay` 秒。既定 1.5 秒。0.5〜60 秒に収める）
pub fn auto_save() -> Option<Duration> {
    auto_save_of(bool_or("autoSave", false), f64_or("autoSaveDelay", 1.5))
}

fn auto_save_of(on: bool, secs: f64) -> Option<Duration> {
    on.then(|| Duration::from_secs_f64(secs.clamp(0.5, 60.0)))
}

/// Markdown の記号を常に表示する（`alwaysShowMarks`。既定はオフ）
pub fn always_show_marks() -> bool {
    bool_or("alwaysShowMarks", false)
}

/// 行番号を出す（`lineNumbers`。既定はオフ）
pub fn line_numbers() -> bool {
    bool_or("lineNumbers", false)
}

/// 長い行を枠の中で折り返す（`lineWrap`。既定はオン）。jade-rs だけの設定（Electron 版は mdeditor.js 144 行で
/// EditorView.lineWrapping をいつも入れている）。Electron 版に戻すと、読まれずに設定ファイルに残る（accentColor と同じ）
pub fn line_wrap() -> bool {
    bool_or("lineWrap", true)
}

/// カーソルのある行を強調する（`activeLine`。既定はオフ）
pub fn active_line() -> bool {
    bool_or("activeLine", false)
}

/// ウィンドウをすりガラスにする（`windowGlass`。既定はオフ）
pub fn window_glass() -> bool {
    bool_or("windowGlass", false)
}

/// Electron 版の前の版の `glass`（既定オン。Jade・Deep Jade にだけ効いた）を `windowGlass` に読み替える。
/// Electron 版の glassOf（main/glass.js）と同じく、`windowGlass` が無ければ、Jade・Deep Jade を使っていて
/// `glass` をオフにしていないときだけオンにする（Light などを使っている人を、更新しただけで透けさせない）。
/// Electron 版の画面と同じく、読み替えた値を `windowGlass` に入れ、`glass` は残さない
fn migrate_glass(p: &mut PrefMap) {
    if p.get("windowGlass").is_some_and(Value::is_boolean) {
        return;
    }
    let legacy_on = p.get("glass").and_then(Value::as_bool) != Some(false);
    let jade = matches!(
        p.get("theme").and_then(Value::as_str),
        Some("jade" | "jade-deep")
    );
    p.insert("windowGlass".to_owned(), Value::Bool(legacy_on && jade));
    p.remove("glass");
}

/// 移し替え専用: 消した標準の配色（若竹・翠夜）の色（MD_KEYS の並び。0xRRGGBB）。選んだだけの人と、色を変えた人を見分けるのに使う。
/// 配色を当てると 9 色がまとめて設定に入るので、全部同じなら選んだだけ。出典は design/before-stone の themes_gen.rs で、
/// Electron 版でも jade-rs でも、値は一度も変わっていない
const DROPPED_PRESETS: [(&str, [u32; 9]); 2] = [
    (
        "preset-wakatake",
        [
            0x5f8f7c, 0x0f5d47, 0x0b1f17, 0x14211c, 0x7b8f87, 0x9a3412, 0x1d5fa3, 0x3f9575,
            0xc2410c,
        ],
    ),
    (
        "preset-suiya",
        [
            0x74b39b, 0xffd38a, 0xffffff, 0xbfe6d6, 0x86a399, 0xffb98a, 0x8cc8ff, 0x3f9a78,
            0x5ee0b0,
        ],
    ),
];

/// 前に使っていた版の画面で見えていた書式の色（`mdColors`）と配色（`mdSchemeOf`）を、明暗の同じ Stone に引き継ぐ（2026-12-21 に
/// テーマを Stone Light・Stone Dark だけにした）。使っていたテーマ（old_theme）が明暗の合うテーマならその分を、でなければ
/// Light・Dark の分を写す。Stone に選んだ分があれば上書きしない。前の版の分は消さない（Electron 版に戻したときのため）。
/// - `from_jade_rs`（前の jade-rs の設定から来た人）: 前の jade-rs は Jade を Light、Deep Jade を Dark として読み、その分が
///   無ければ Jade・Deep Jade の分を使った。色と配色は別々に読んでいた（design/before-stone の theme_entry）ので、ここでも別々に読む
/// - Electron 版から来た人: 選んだテーマの分だけを読む
///
/// 消した標準の配色（若竹・翠夜）を選んでいれば、明暗で Dawn・Dusk に替える。色は、元の配色のままならその配色の色にし、
/// 変えていればそのまま残す（自分で選んだ色を黙って消さない。画面では「変更あり」になる）
fn migrate_md_schemes(p: &mut PrefMap, from_jade_rs: bool) {
    let (used, used_side) = old_theme(p.get("theme").and_then(Value::as_str));
    for (target, side, standard, jade, preset) in [
        (
            "stone-light",
            Appearance::Light,
            "light",
            "jade",
            "preset-asazakura",
        ),
        (
            "stone-dark",
            Appearance::Dark,
            "dark",
            "jade-deep",
            "preset-yoizuki",
        ),
    ] {
        // Stone そのものを使っていた人の分は、もう target にある
        let own = if used_side == side && used != target {
            used
        } else {
            standard
        };
        // 見る順の鍵
        let sources: &[&str] = if from_jade_rs && [standard, jade].contains(&own) {
            &[standard, jade]
        } else {
            &[own]
        };
        for key in ["mdColors", "mdSchemeOf"] {
            let Some(Value::Object(table)) = p.get_mut(key) else {
                continue;
            };
            if !table.contains_key(target)
                && let Some(v) = sources.iter().find_map(|k| table.get(*k)).cloned()
            {
                table.insert(target.to_owned(), v);
            }
        }
        let chosen = theme_entry(p.get("mdSchemeOf"), target).and_then(Value::as_str);
        let Some((_, old)) = DROPPED_PRESETS.iter().find(|(id, _)| Some(*id) == chosen) else {
            continue;
        };
        let old = color_map(old);
        let untouched = theme_entry(p.get("mdColors"), target)
            .and_then(Value::as_object)
            .is_some_and(|colors| same_colors(colors, &old));
        let mut next = vec![("mdSchemeOf", Value::String(preset.to_owned()))];
        if untouched {
            next.push(("mdColors", Value::Object(preset_colors(preset))));
        }
        for (key, value) in next {
            let table = with_theme_entry(p.remove(key), target, value);
            p.insert(key.to_owned(), table);
        }
    }
}

/// 2.15.0 までの Dawn・Dusk の色（MD_KEYS の並び。0xRRGGBB）。配色を当てると 9 色が設定に写るので、表の色を変えただけでは、
/// 前から使っている人の色は変わらず「色を変えています」と出てしまう
const OLD_PRESETS: [(&str, [u32; 9]); 2] = [
    (
        "preset-asazakura",
        [
            0x2563eb, 0xdb2777, 0x1f2937, 0x1f2937, 0x1f2937, 0x1f2937, 0x0f766e, 0x8291a7,
            0x7c3aed,
        ],
    ),
    (
        "preset-yoizuki",
        [
            0x9cb383, 0xe0c393, 0xe9d9b5, 0xb5c4a5, 0x8a8a86, 0xc7c5b3, 0x8fb3e8, 0x627685,
            0x7fb5a6,
        ],
    ),
];

/// Dawn・Dusk を前の色のまま使っている人の色を、いまの色に替える。1 色でも変えていれば触らない。
/// 替えた後は前の色と合わなくなるので、起動のたびに呼んでよい
fn refresh_presets(p: &mut PrefMap) {
    for theme in ["stone-light", "stone-dark"] {
        let chosen = theme_entry(p.get("mdSchemeOf"), theme).and_then(Value::as_str);
        let Some((id, old)) = OLD_PRESETS.iter().find(|(id, _)| Some(*id) == chosen) else {
            continue;
        };
        let untouched = theme_entry(p.get("mdColors"), theme)
            .and_then(Value::as_object)
            .is_some_and(|colors| same_colors(colors, &color_map(old)));
        if untouched {
            let table = with_theme_entry(
                p.remove("mdColors"),
                theme,
                Value::Object(preset_colors(id)),
            );
            p.insert("mdColors".to_owned(), table);
        }
    }
}

/// 9 色（MD_KEYS の並び。0xRRGGBB）を、設定ファイルの形（項目のキー → `#rrggbb`）にする
fn color_map(colors: &[u32; 9]) -> Map<String, Value> {
    MD_KEYS
        .iter()
        .zip(colors)
        .map(|((k, _), c)| ((*k).to_owned(), Value::String(format!("#{c:06x}"))))
        .collect()
}

/// 標準の配色の色を、設定ファイルの形（項目のキー → `#rrggbb`）にする
fn preset_colors(id: &str) -> Map<String, Value> {
    crate::theme_table::PRESET_SCHEMES
        .iter()
        .find(|s| s.id == id)
        .map(|s| {
            s.colors
                .iter()
                .map(|(k, c)| ((*k).to_owned(), Value::String(format!("#{:06x}", c >> 8))))
                .collect()
        })
        .unwrap_or_default()
}

/// 画面の出し入れに動きを付ける（`motion`。既定はオン）。Electron 版と同じく、Windows の「アニメーション効果」が
/// オフのとき（prefers-reduced-motion）は、設定がオンでも動かさない
pub fn motion() -> bool {
    bool_or("motion", true) && system_animations()
}

#[cfg(windows)]
fn system_animations() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{
        SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
    };
    let mut on = windows::core::BOOL(1);
    // SAFETY: SPI_GETCLIENTAREAANIMATION は BOOL を 1 つ書く。on はその間だけ生きる
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&raw mut on).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    // 読めなければ、動きを付ける（Electron 版も、分からなければ no-preference）
    ok.is_err() || on.as_bool()
}

#[cfg(not(windows))]
fn system_animations() -> bool {
    true
}

/// 一覧でクリックしたメモを仮開きのタブで開く（`previewTabs`。既定はオン）
pub fn preview_tabs() -> bool {
    bool_or("previewTabs", true)
}

/// 保存の状態・文字数を、ペインの下の帯に出す（`statusBar`。既定はオフ = 右下に重ねて出す）
pub fn status_bar() -> bool {
    bool_or("statusBar", false)
}

/// 書式ツールバーを出す（`formatBar`。既定はオフ）
pub fn format_bar() -> bool {
    bool_or("formatBar", false)
}

/// カーソルを当てた行の実際のパスをサイドバーの下に出す（`sidePath`。既定はオフ）
pub fn side_path() -> bool {
    bool_or("sidePath", false)
}

/// 文字の設定（本文・タイトル・画面の文字の大きさ・行間・本文の幅・本文の領域。既定値は Electron 版と同じ）
pub fn text_prefs() -> crate::style::TextPrefs {
    crate::style::TextPrefs::from_values(
        f64_or("docSize", 16.0),
        f64_or("titleSize", 28.0),
        f64_or("uiSize", 14.0),
        f64_or("lineHeight", 1.8),
        f64_or("pageWidth", 780.0),
        bool_or("pageFit", false),
    )
}

/// テンプレートフォルダ（`templateFolder`。仮想パス。空・無しなら None）
pub fn template_folder() -> Option<String> {
    str_of("templateFolder").filter(|s| !s.is_empty())
}

/// 新規メモの保存先（`newMemoFolder`。仮想パス。空・無しなら None）
pub fn new_memo_folder() -> Option<String> {
    str_of("newMemoFolder").filter(|s| !s.is_empty())
}

/// 新規メモの初期タイトルの種類（`newMemoTitle`。空・`date`・`datetime`）
pub fn new_memo_title_kind() -> String {
    str_of("newMemoTitle").unwrap_or_default()
}

/// 起動したときに、前回のタブを開かない（`startup` が `welcome`）
pub fn startup_welcome() -> bool {
    str_of("startup").as_deref() == Some("welcome")
}

/// 呼び出しのキーの既定（Electron のアクセラレータの書き方。CommandOrControl は Windows では Ctrl）
pub const DEFAULT_HOTKEY: &str = "CommandOrControl+Shift+Space";

/// 呼び出しのキーの候補（Electron 版の HOTKEYS と同じ）。設定画面の表（pref_items.rs）は文字列を直に書くので、一致をテストで確かめる
#[cfg(test)]
pub const HOTKEYS: [&str; 5] = [
    DEFAULT_HOTKEY,
    "CommandOrControl+Alt+Space",
    "CommandOrControl+Shift+J",
    "CommandOrControl+Alt+J",
    "CommandOrControl+Alt+M",
];

/// 呼び出しのキー（`hotkey`。無ければ既定。空文字は「使わない」で None）
pub fn hotkey() -> Option<String> {
    hotkey_of(get("hotkey").as_ref())
}

fn hotkey_of(v: Option<&Value>) -> Option<String> {
    key_or(v, DEFAULT_HOTKEY)
}

/// キーの設定の値（無ければ `def`。空文字は「使わない」で None）
fn key_or(v: Option<&Value>, def: &str) -> Option<String> {
    match v.and_then(Value::as_str) {
        Some("") => None,
        Some(key) => Some(key.to_owned()),
        None => Some(def.to_owned()),
    }
}

/// 書き留め窓のキーの候補（呼び出しのキーの候補と重ならないもの）。設定画面の表（pref_items.rs）との一致をテストで確かめる。
/// Ctrl+Shift+N は入れない: PC 全体で取ると、ブラウザーやエクスプローラーの同じキーが効かなくなる
pub const CAPTURE_HOTKEYS: [&str; 1] = ["CommandOrControl+Alt+N"];

/// 書き留め窓のキー（`captureHotkey`。jade-gpui だけの項目。既定は「使わない」で None）
pub fn capture_hotkey() -> Option<String> {
    capture_hotkey_of(get("captureHotkey").as_ref())
}

/// 候補に無い値（前の版で選べた Ctrl+Shift+N など）は「使わない」とみなす
fn capture_hotkey_of(v: Option<&Value>) -> Option<String> {
    v.and_then(Value::as_str)
        .filter(|key| CAPTURE_HOTKEYS.contains(key))
        .map(str::to_owned)
}

/// × でトレイに隠す（`closeAction` が `quit` でなければ。既定は隠す）
pub fn close_to_tray() -> bool {
    close_to_tray_of(get("closeAction").as_ref())
}

fn close_to_tray_of(v: Option<&Value>) -> bool {
    v.and_then(Value::as_str) != Some("quit")
}

/// 更新の確認先（`updateDir`。前後の空白を除き、空なら None = 確認しない）
pub fn update_dir() -> Option<PathBuf> {
    update_dir_of(str_of("updateDir").as_deref())
}

fn update_dir_of(v: Option<&str>) -> Option<PathBuf> {
    let v = v?.trim();
    (!v.is_empty()).then(|| PathBuf::from(v))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// 始めの設定で決まる言語（英語の Windows の上で）。`again` は、その設定を保存して次に起動したときの言語
    fn lang_on_english_windows(
        saved: Option<PrefMap>,
        electron: Option<PrefMap>,
    ) -> (crate::i18n::Lang, crate::i18n::Lang) {
        use crate::i18n::{Lang, PREF_KEY, resolve};
        let lang = |p: &PrefMap| resolve(p.get(PREF_KEY).and_then(Value::as_str), || Lang::En);
        let first = starting_prefs(saved, None, || electron);
        // 保存した設定（ui-state.json の prefs）で、もう一度起動する
        let again = starting_prefs(Some(first.clone()), None, || None);
        (lang(&first), lang(&again))
    }

    fn map(v: serde_json::Value) -> PrefMap {
        v.as_object().cloned().unwrap()
    }

    /// 今の利用者（jade-gpui の設定があって、言語を選んでいない人）は、英語の Windows でも、更新した後も日本語のまま
    ///   （2026-12-09 のユーザーの決め「今の利用者は何もしなくても日本語のまま」。docs/i18n.md）
    #[test]
    fn 設定があって言語の無い人は_英語のwindowsでも日本語() {
        use crate::i18n::Lang;
        let saved = map(serde_json::json!({ "theme": "dark" }));
        assert_eq!(
            lang_on_english_windows(Some(saved), None),
            (Lang::Ja, Lang::Ja)
        );
    }

    /// 新しく入れた人（jade-gpui の設定も Electron 版の設定も無い）は、Windows の表示言語に従う。次の起動でも同じ
    #[test]
    fn 設定の無い人は_英語のwindowsで英語() {
        use crate::i18n::Lang;
        assert_eq!(lang_on_english_windows(None, None), (Lang::En, Lang::En));
    }

    /// Electron 版から引き継いで初めて起動する人も、今の利用者。日本語のまま。次の起動でも同じ
    #[test]
    fn electron版から引き継いだ人は日本語() {
        use crate::i18n::Lang;
        let electron = map(serde_json::json!({ "theme": "sepia", "lineNumbers": true }));
        assert_eq!(
            lang_on_english_windows(None, Some(electron)),
            (Lang::Ja, Lang::Ja)
        );
    }

    /// 言語を選んだ人は、選んだまま（「システムに合わせる」を選び直せば、Windows に従う）
    #[test]
    fn 言語を選んだ人は選んだまま() {
        use crate::i18n::Lang;
        let with = |v: &str| Some(map(serde_json::json!({ "language": v })));
        assert_eq!(
            lang_on_english_windows(with("en"), None),
            (Lang::En, Lang::En)
        );
        assert_eq!(
            lang_on_english_windows(with("ja"), None),
            (Lang::Ja, Lang::Ja)
        );
        assert_eq!(
            lang_on_english_windows(with("system"), None),
            (Lang::En, Lang::En)
        );
    }

    /// 前の版と Electron 版で選べたテーマの全部で、開く明暗と、書式の色・配色の移し先が同じ側になる。
    /// 反対の側には、Light・Dark の分が入る。テーマが無い・知らない値（Electron 版の古い term など）は、前の版と同じく Dark
    ///   （solarized-okinawa は暗いのに、色だけ stone-light に写っていた。2026-12-22 のレビュー）
    #[test]
    fn md_colors_go_to_the_side_the_old_theme_opens_in() {
        let keys = [
            "light",
            "dark",
            "jade",
            "jade-deep",
            "solarized-osaka",
            "solarized-okinawa",
            "ledger",
            "term",
        ];
        // どのテーマの分かが分かる色と配色を、全部のテーマに入れておく
        let colors: PrefMap = keys
            .iter()
            .map(|k| ((*k).to_owned(), json!({ "heading": k })))
            .collect();
        let schemes: PrefMap = keys
            .iter()
            .map(|k| ((*k).to_owned(), json!(format!("s-{k}"))))
            .collect();
        // テーマの値、前の版が使っていた分の鍵、開く側、反対の側
        for (theme, used, side, other, standard) in [
            (Some("light"), "light", "light", "dark", "dark"),
            (Some("jade"), "jade", "light", "dark", "dark"),
            (Some("ledger"), "ledger", "light", "dark", "dark"),
            (Some("dark"), "dark", "dark", "light", "light"),
            (Some("jade-deep"), "jade-deep", "dark", "light", "light"),
            (
                Some("solarized-osaka"),
                "solarized-osaka",
                "dark",
                "light",
                "light",
            ),
            (
                Some("solarized-okinawa"),
                "solarized-okinawa",
                "dark",
                "light",
                "light",
            ),
            (Some("term"), "dark", "dark", "light", "light"),
            (Some("知らないテーマ"), "dark", "dark", "light", "light"),
            (None, "dark", "dark", "light", "light"),
        ] {
            let mut old = map(json!({ "mdColors": colors, "mdSchemeOf": schemes }));
            if let Some(t) = theme {
                old.insert("theme".to_owned(), json!(t));
            }
            // 前の jade-rs は、Jade を Light、Deep Jade を Dark として読んでいた
            let used_in_jade_rs = match used {
                "jade" => "light",
                "jade-deep" => "dark",
                k => k,
            };
            for (p, used) in [
                (
                    starting_prefs(Some(old.clone()), None, || None),
                    used_in_jade_rs,
                ),
                (starting_prefs(None, None, || Some(old.clone())), used),
            ] {
                assert_eq!(p["appearance"], side, "{theme:?} の開く明暗");
                for (side, from) in [(side, used), (other, standard)] {
                    let stone = format!("stone-{side}");
                    assert_eq!(
                        p["mdColors"][&stone]["heading"], from,
                        "{theme:?} の {stone} の色"
                    );
                    assert_eq!(
                        p["mdSchemeOf"][&stone],
                        format!("s-{from}"),
                        "{theme:?} の {stone} の配色"
                    );
                }
            }
        }
    }

    /// Stone に選んだ分があれば、前の版の分で上書きしない
    #[test]
    fn md_colors_keep_what_stone_already_has() {
        let p = starting_prefs(
            Some(map(json!({
                "mdColors": {
                    "dark": { "heading": "#445566" },
                    "stone-dark": { "heading": "#000000" }
                },
                "mdSchemeOf": { "dark": "s-dark", "stone-dark": "" }
            }))),
            None,
            || None,
        );
        assert_eq!(p["mdColors"]["stone-dark"], json!({ "heading": "#000000" }));
        assert_eq!(p["mdSchemeOf"]["stone-dark"], "");
    }

    /// 前の版で消した配色の色（design/before-stone の themes_gen.rs の若竹・翠夜）
    fn old_preset(id: &str) -> Value {
        match id {
            "preset-wakatake" => json!({
                "mark": "#5f8f7c", "heading": "#0f5d47", "strong": "#0b1f17", "em": "#14211c", "strike": "#7b8f87",
                "code": "#9a3412", "link": "#1d5fa3", "quote": "#3f9575", "accent": "#c2410c"
            }),
            "preset-suiya" => json!({
                "mark": "#74b39b", "heading": "#ffd38a", "strong": "#ffffff", "em": "#bfe6d6", "strike": "#86a399",
                "code": "#ffb98a", "link": "#8cc8ff", "quote": "#3f9a78", "accent": "#5ee0b0"
            }),
            _ => panic!("{id}"),
        }
    }

    /// 前の版の設定を作る。colors・schemes は、テーマの鍵 → 値
    fn old_md(theme: &str, colors: &[(&str, Value)], schemes: &[(&str, &str)]) -> PrefMap {
        let colors: PrefMap = colors
            .iter()
            .map(|(k, v)| ((*k).to_owned(), v.clone()))
            .collect();
        let schemes: PrefMap = schemes
            .iter()
            .map(|(k, v)| ((*k).to_owned(), json!(v)))
            .collect();
        map(json!({ "theme": theme, "mdColors": colors, "mdSchemeOf": schemes }))
    }

    /// (出さないテーマ、読み替える先、移し先の Stone、消した配色、替える配色)
    const JADES: [(&str, &str, &str, &str, &str); 2] = [
        (
            "jade",
            "light",
            "stone-light",
            "preset-wakatake",
            "preset-asazakura",
        ),
        (
            "jade-deep",
            "dark",
            "stone-dark",
            "preset-suiya",
            "preset-yoizuki",
        ),
    ];

    /// Jade・Deep Jade を選んでいた人には、前に使っていた版の画面で見えていた書式の色と配色を移す。
    /// 前の jade-rs（theme_entry）は、色と配色を別々に、light・dark の分、無ければ jade・jade-deep の分を読んだ。
    /// Electron 版は、選んだテーマの分だけを読む
    #[test]
    fn jade_users_keep_the_colors_they_saw() {
        for (jade, std, stone, _, _) in JADES {
            let (a, b) = (
                json!({ "heading": "#aaaaaa" }),
                json!({ "heading": "#bbbbbb" }),
            );
            let both = [(std, a.clone()), (jade, b.clone())];
            let both_s = [(std, "s-std"), (jade, "s-jade")];
            // 場面、前の設定、前の jade-rs で見えていた色と配色、Electron 版で見えていた色と配色（無しは None）
            let cases = [
                (
                    "light・dark だけ",
                    old_md(jade, &both[..1], &both_s[..1]),
                    (Some(&a), Some("s-std")),
                    (None, None),
                ),
                (
                    "両方",
                    old_md(jade, &both, &both_s),
                    (Some(&a), Some("s-std")),
                    (Some(&b), Some("s-jade")),
                ),
                (
                    "jade・jade-deep だけ",
                    old_md(jade, &both[1..], &both_s[1..]),
                    (Some(&b), Some("s-jade")),
                    (Some(&b), Some("s-jade")),
                ),
                // 色はそのままで「別名で保存」（save_scheme は配色だけを書く）
                (
                    "別名で保存",
                    old_md(jade, &both[1..], &both_s),
                    (Some(&b), Some("s-std")),
                    (Some(&b), Some("s-jade")),
                ),
                // 色を 1 つだけ変えた（set_md_color は色だけを書く）
                (
                    "1 色だけ変えた",
                    old_md(jade, &both, &both_s[1..]),
                    (Some(&a), Some("s-jade")),
                    (Some(&b), Some("s-jade")),
                ),
            ];
            for (name, old, jade_rs, electron) in cases {
                for (from, p, (color, scheme)) in [
                    (
                        "jade-rs",
                        starting_prefs(Some(old.clone()), None, || None),
                        jade_rs,
                    ),
                    (
                        "Electron 版",
                        starting_prefs(None, None, || Some(old.clone())),
                        electron,
                    ),
                ] {
                    assert_eq!(
                        p["mdColors"].get(stone),
                        color,
                        "{jade}・{name}・{from} の色"
                    );
                    assert_eq!(
                        p["mdSchemeOf"].get(stone).and_then(Value::as_str),
                        scheme,
                        "{jade}・{name}・{from} の配色"
                    );
                    // 前の版の分は残す（Electron 版に戻したときのため）
                    assert_eq!(p["mdColors"].get(jade), old["mdColors"].get(jade));
                    assert_eq!(p["mdColors"].get(std), old["mdColors"].get(std));
                    // 移すのは 1 回だけ。2 回目の起動は jade-rs の設定から始まるが、読み方を変えて入れ直さない
                    assert_eq!(
                        starting_prefs(Some(p.clone()), None, || None),
                        p,
                        "{jade}・{name}・{from} の 2 回目の起動"
                    );
                }
            }
        }
    }

    /// 移した後に配色を外した人（delete_scheme は、その配色の分を消す）に、次の起動で前の版の配色を入れ直さない
    #[test]
    fn removed_scheme_does_not_come_back() {
        let old = old_md("jade", &[], &[("light", "s-own"), ("jade", "s-jade")]);
        let mut p = starting_prefs(Some(old), None, || None);
        p["mdSchemeOf"]
            .as_object_mut()
            .unwrap()
            .retain(|_, v| v != "s-own");
        let p = starting_prefs(Some(p), None, || None);
        assert_eq!(p["mdSchemeOf"].get("stone-light"), None);
    }

    /// 消した標準の配色（若竹・翠夜）を選んでいた人は、配色の名前を明暗で Dawn・Dusk に替える。色は、元の配色のままなら
    /// 替えた配色の色にし、1 つでも変えていれば（消していても）そのまま移す（自分で選んだ色を黙って消さない）
    #[test]
    fn dropped_presets_switch_to_dawn_or_dusk_but_keep_changed_colors() {
        for (jade, std, stone, dropped, preset) in JADES {
            let original = old_preset(dropped);
            let mut upper = original.clone();
            upper["heading"] = json!(original["heading"].as_str().unwrap().to_ascii_uppercase());
            let mut changed = original.clone();
            changed["link"] = json!("#123456");
            let mut removed = original.clone();
            removed.as_object_mut().unwrap().remove("link");
            let new = Value::Object(preset_colors(preset));
            assert_eq!(new.as_object().unwrap().len(), MD_KEYS.len());
            // Jade の人も Light・Dark の人も同じ扱い
            for theme in [jade, std] {
                for (name, color, want) in [
                    ("元のまま", &original, &new),
                    ("大文字で書いた同じ色", &upper, &new),
                    ("1 色変えた", &changed, &changed),
                    ("1 色をテーマの色に戻した", &removed, &removed),
                ] {
                    let old = old_md(theme, &[(theme, color.clone())], &[(theme, dropped)]);
                    for p in [
                        starting_prefs(Some(old.clone()), None, || None),
                        starting_prefs(None, None, || Some(old.clone())),
                    ] {
                        assert_eq!(p["mdSchemeOf"][stone], preset, "{theme}・{name}");
                        assert_eq!(&p["mdColors"][stone], want, "{theme}・{name}");
                    }
                }
            }
            // jade の配色のまま 1 色だけ変えた人（色は light・dark の分、配色は jade・jade-deep の分）
            let old = old_md(
                jade,
                &[(jade, original), (std, changed.clone())],
                &[(jade, dropped)],
            );
            let p = starting_prefs(Some(old), None, || None);
            assert_eq!(p["mdSchemeOf"][stone], preset);
            assert_eq!(p["mdColors"][stone], changed);
        }
    }

    /// 2.15.0 までの Dawn・Dusk の色をそのまま使っている人は、新しい色になる。1 色でも変えた人・外した人・ほかの配色の人は
    /// そのまま。2 回目の起動でも変わらない
    #[test]
    fn untouched_dawn_and_dusk_follow_the_new_colors() {
        let old_dawn = json!({
            "mark": "#2563eb", "heading": "#db2777", "strong": "#1f2937", "em": "#1f2937", "strike": "#1f2937",
            "code": "#1f2937", "link": "#0f766e", "quote": "#8291a7", "accent": "#7c3aed"
        });
        let old_dusk = json!({
            "mark": "#9cb383", "heading": "#e0c393", "strong": "#e9d9b5", "em": "#b5c4a5", "strike": "#8a8a86",
            "code": "#c7c5b3", "link": "#8fb3e8", "quote": "#627685", "accent": "#7fb5a6"
        });
        // 設定の一覧では、どちらのテーマにも両方の配色を選べる
        for (stone, id, old) in [
            ("stone-light", "preset-asazakura", old_dawn.clone()),
            ("stone-dark", "preset-yoizuki", old_dusk.clone()),
            ("stone-dark", "preset-asazakura", old_dawn),
            ("stone-light", "preset-yoizuki", old_dusk),
        ] {
            let new = Value::Object(preset_colors(id));
            assert_ne!(new, old, "{id}: 色が前の版のまま");
            let mut changed = old.clone();
            changed["link"] = json!("#123456");
            let mut removed = old.clone();
            removed.as_object_mut().unwrap().remove("link");
            for (name, scheme, color, want) in [
                ("元のまま", id, &old, &new),
                ("1 色変えた", id, &changed, &changed),
                ("1 色をテーマの色に戻した", id, &removed, &removed),
                ("配色を外した", "", &old, &old),
                ("自分の配色", "s-own", &old, &old),
            ] {
                // 明暗を決め終えた人（一度 Stone に移った後の設定）
                let saved = map(json!({
                    "appearance": "system", "language": "ja",
                    "mdColors": { stone: color }, "mdSchemeOf": { stone: scheme }
                }));
                let once = starting_prefs(Some(saved), None, || None);
                assert_eq!(&once["mdColors"][stone], want, "{id}・{name}");
                assert_eq!(once["mdSchemeOf"][stone], scheme, "{id}・{name}");
                let twice = starting_prefs(Some(once.clone()), None, || None);
                assert_eq!(twice, once, "{id}・{name}: 2 回目の起動で変わる");
            }
        }
    }

    fn glass_after_migrate(v: serde_json::Value) -> (Option<Value>, Option<Value>) {
        let mut p = v.as_object().cloned().unwrap();
        migrate_glass(&mut p);
        (p.get("windowGlass").cloned(), p.get("glass").cloned())
    }

    /// Electron 版の ui-state.json に BOM があっても、設定を引き継ぐ（store.js 11 行と同じく除く）
    #[test]
    fn electron_prefs_with_bom() {
        let p = prefs_from_ui_state("\u{FEFF}{\"prefs\":{\"docSize\":18}}").expect("読める");
        assert_eq!(p.get("docSize"), Some(&Value::from(18)));
    }

    #[test]
    fn migrates_legacy_glass_like_electron() {
        let on = (Some(Value::Bool(true)), None);
        let off = (Some(Value::Bool(false)), None);
        // windowGlass があれば、そのまま（テーマによらない）
        assert_eq!(
            glass_after_migrate(json!({"windowGlass": true, "theme": "light"})).0,
            Some(Value::Bool(true))
        );
        // 前の版の glass（既定オン）は Jade・Deep Jade のときだけオン
        assert_eq!(glass_after_migrate(json!({"theme": "jade"})), on);
        assert_eq!(
            glass_after_migrate(json!({"theme": "jade-deep", "glass": true})),
            on
        );
        assert_eq!(
            glass_after_migrate(json!({"theme": "jade", "glass": false})),
            off
        );
        assert_eq!(
            glass_after_migrate(json!({"theme": "light", "glass": true})),
            off
        );
        assert_eq!(glass_after_migrate(json!({})), off);
    }

    #[test]
    fn reads_electron_prefs() {
        let p =
            prefs_from_ui_state(r#"{"prefs":{"ignore":"node_modules\n*.log","lineNumbers":true}}"#)
                .unwrap();
        assert_eq!(p["ignore"], "node_modules\n*.log");
        assert_eq!(p["lineNumbers"], true);
        assert_eq!(prefs_from_ui_state(r#"{"tabs":[]}"#), None);
        assert_eq!(prefs_from_ui_state("壊れた"), None);
    }

    /// 明暗の選び方の既定は「システムに合わせる」。前の版の値（theme・shape・accentColor）は読まない
    #[test]
    fn appearance_defaults_to_system() {
        assert_eq!(Appearance::of(None), Appearance::System);
        assert_eq!(Appearance::of(Some("知らない")), Appearance::System);
        assert_eq!(Appearance::of(Some("light")), Appearance::Light);
        assert_eq!(Appearance::of(Some("dark")), Appearance::Dark);
        assert_eq!(Appearance::of(Some("system")), Appearance::System);
    }

    #[test]
    fn theme_follows_appearance_and_system() {
        assert_eq!(theme_key_of(Appearance::System, false), "stone-light");
        assert_eq!(theme_key_of(Appearance::System, true), "stone-dark");
        assert_eq!(theme_key_of(Appearance::Light, true), "stone-light");
        assert_eq!(theme_key_of(Appearance::Dark, false), "stone-dark");
    }

    /// 消したテーマ・形・強調の色を選んでいた設定ファイル（前の版と Electron 版）を読んでも、Stone で開き、
    /// その値は書き換えずに残る（Electron 版に戻せば元のテーマで開く）。明暗は existing_user_keeps_the_brightness_of_the_old_theme
    #[test]
    fn dropped_theme_and_shape_open_as_stone_default() {
        for old in [
            "light",
            "dark",
            "jade",
            "jade-deep",
            "solarized-osaka",
            "solarized-okinawa",
            "ledger",
            "term",
        ] {
            let p =
                map(serde_json::json!({ "theme": old, "shape": "block", "accentColor": "indigo" }));
            let p = starting_prefs(Some(p), None, || None);
            assert_eq!(p["theme"], old);
            assert_eq!(p["shape"], "block");
            assert_eq!(p["accentColor"], "indigo");
        }
    }

    /// 始めの設定で決まる明暗。`again` は、その設定を保存して次に起動したときの明暗
    fn appearance_at_start(
        saved: Option<PrefMap>,
        old_dark: Option<bool>,
        electron: Option<PrefMap>,
    ) -> (Appearance, Appearance) {
        let of = |p: &PrefMap| Appearance::of(p.get("appearance").and_then(Value::as_str));
        let theme = |p: &PrefMap| p.get("theme").cloned();
        let before = saved.as_ref().or(electron.as_ref()).and_then(theme);
        let first = starting_prefs(saved, old_dark, || electron);
        // 前のテーマの値は書き換えない（Electron 版に戻せば、元のテーマで開く）
        assert_eq!(theme(&first), before);
        let again = starting_prefs(Some(first.clone()), None, || None);
        (of(&first), of(&again))
    }

    /// 今の利用者は、前の版が見せていた明暗を引き継ぐ（2026-12-22 のユーザーの決め「明暗ひきついだほうがいいよ」）。
    /// 前の版は、theme が無い・知らない値（Electron 版の古い term など）なら Dark で見せていた
    #[test]
    fn existing_user_keeps_the_brightness_of_the_old_theme() {
        use Appearance::{Dark, Light};
        for (old, want) in [
            (json!({}), Dark),
            (json!({ "theme": "term" }), Dark),
            (json!({ "theme": "dark" }), Dark),
            (json!({ "theme": "jade-deep" }), Dark),
            (json!({ "theme": "solarized-osaka" }), Dark),
            (json!({ "theme": "solarized-okinawa" }), Dark),
            (json!({ "theme": "stone-dark" }), Dark),
            (json!({ "theme": "light" }), Light),
            (json!({ "theme": "jade" }), Light),
            (json!({ "theme": "ledger" }), Light),
            (json!({ "theme": "stone-light" }), Light),
        ] {
            let p = map(old.clone());
            let saved = appearance_at_start(Some(p.clone()), None, None);
            assert_eq!(saved, (want, want), "jade-rs の設定 {old}");
            let electron = appearance_at_start(None, None, Some(p));
            assert_eq!(electron, (want, want), "Electron 版の設定 {old}");
        }
    }

    /// 新しく入れた人（設定が何も無い）は、システムに合わせる。2 回目の起動で、今の利用者と取り違えない
    #[test]
    fn new_user_follows_the_system_also_on_the_second_start() {
        use Appearance::System;
        assert_eq!(appearance_at_start(None, None, None), (System, System));
    }

    /// 明暗を選んだ人は、前のテーマ・ui.dark によらず選んだまま
    #[test]
    fn chosen_appearance_wins_over_the_old_theme() {
        for a in Appearance::ALL {
            let p = map(json!({ "theme": "ledger", "appearance": a.key() }));
            assert_eq!(appearance_at_start(Some(p), Some(true), None), (a, a));
        }
    }

    /// もっと前の版（明暗の 2 つだけ）の ui.dark は、前の版と同じく theme より勝つ
    #[test]
    fn older_ui_dark_wins_over_the_old_theme() {
        use Appearance::{Dark, Light};
        let theme = |t: &str| Some(map(json!({ "theme": t })));
        assert_eq!(
            appearance_at_start(theme("dark"), Some(false), None),
            (Light, Light)
        );
        assert_eq!(
            appearance_at_start(theme("light"), Some(true), None),
            (Dark, Dark)
        );
        assert_eq!(appearance_at_start(None, Some(false), None), (Light, Light));
    }

    #[test]
    fn md_overrides_keep_only_rrggbb() {
        let v: Value = serde_json::from_str(
            r##"{"light":{"heading":"#db2777","link":"#abc","mark":"red","em":"#1F2937","quote":5,"nokey":"#000000"},"dark":{"strong":"#000000"}}"##,
        )
        .unwrap();
        let idx = |k: &str| MD_KEYS.iter().position(|(key, _)| *key == k).unwrap();
        assert_eq!(
            md_overrides_of(Some(&v), "light"),
            [(idx("heading"), 0xdb2777ff), (idx("em"), 0x1f2937ff)]
        );
        assert_eq!(md_overrides_of(Some(&v), "jade"), []);
        assert_eq!(md_overrides_of(None, "light"), []);
        // 表の形でなければ空
        assert_eq!(md_overrides_of(Some(&Value::from(3)), "light"), []);
    }

    /// 書式の色と保存した配色は、Electron 版と同じ形（mdColors・mdSchemes・mdSchemeOf）に書く。
    /// 設定はアプリ全体で 1 つなので、ほかのテストと重ならないテーマ名を使い、続けて確かめる
    #[test]
    fn md_colors_and_schemes_use_electron_shape() {
        let t = "テスト用のテーマ";
        set_md_color(t, "heading", Some(0xdb2777));
        set_md_color(t, "link", Some(0x0f766e));
        set_md_color(t, "link", None);
        assert_eq!(
            get("mdColors").unwrap()[t],
            serde_json::json!({"heading": "#db2777"})
        );
        // 標準の配色と同じ名前・空の名前は保存しない
        assert!(save_scheme(t, "宵月", &["宵月"]).is_err());
        assert!(save_scheme(t, "  ", &[]).is_err());
        save_scheme(t, "自分の配色", &[]).unwrap();
        let id = md_scheme_of(t);
        let saved = saved_schemes().into_iter().find(|s| s.id == id).unwrap();
        assert_eq!(saved.name, "自分の配色");
        assert_eq!(saved.colors["heading"], "#db2777");
        assert!(save_scheme(t, "自分の配色", &[]).is_err());
        // 上書き保存で、いまの色が配色に入る
        set_md_color(t, "em", Some(0x112233));
        overwrite_scheme(t, &id);
        let saved = saved_schemes().into_iter().find(|s| s.id == id).unwrap();
        assert_eq!(saved.colors["em"], "#112233");
        // 消すと、当てていたテーマの「当てた配色」も外れ、色は残る
        delete_scheme(&id);
        assert!(saved_schemes().iter().all(|s| s.id != id));
        assert_eq!(md_scheme_of(t), "");
        assert_eq!(md_colors_of(t)["em"], "#112233");
    }

    /// 「表示を既定に戻す」は外観・本文のページの設定だけを消す（ほかのページの設定・保存した配色・知らない項目は残す）。
    /// 前の版の theme は、Electron 版が読むので残す
    #[test]
    fn reset_display_keeps_other_pages() {
        let mut p = PrefMap::new();
        for (k, v) in [
            ("docFontLatin", Value::from("consolas")),
            ("pageFit", Value::from(false)),
            ("autoSaveDelay", Value::from(3)),
            ("知らない項目", Value::from(1)),
            // 言語は外観のページにあるが、見た目を戻しても読めない言語に変わらないよう残す
            ("language", Value::from("en")),
        ] {
            p.insert(k.to_owned(), v);
        }
        p.insert("appearance".into(), Value::from("dark"));
        p.insert("theme".into(), Value::from("ledger"));
        reset_display_of(&mut p);
        let mut keys: Vec<_> = p.keys().cloned().collect();
        keys.sort();
        assert_eq!(
            keys,
            [
                "appearance",
                "autoSaveDelay",
                "language",
                "theme",
                "知らない項目"
            ]
        );
        // 明暗は消さずに「システムに合わせる」と書く（消すと、次の起動で前のテーマの明暗に戻る）
        assert_eq!(p["appearance"], "system");
        assert_eq!(
            starting_prefs(Some(p), None, || None)["appearance"],
            "system"
        );
    }

    #[test]
    fn same_colors_ignores_case_and_missing() {
        let m = |v: Value| v.as_object().cloned().unwrap();
        assert!(same_colors(
            &m(serde_json::json!({"a": "#ABCDEF"})),
            &m(serde_json::json!({"a": "#abcdef"}))
        ));
        assert!(!same_colors(
            &m(serde_json::json!({"a": "#abcdef"})),
            &m(serde_json::json!({}))
        ));
        assert_eq!(base36(0, 4), "0000");
        assert_eq!(base36(35, 1), "z");
    }

    #[test]
    fn auto_save_setting() {
        assert_eq!(auto_save_of(false, 1.5), None);
        assert_eq!(auto_save_of(true, 1.5), Some(Duration::from_millis(1500)));
        // 短すぎる値は 0.5 秒に
        assert_eq!(auto_save_of(true, 0.0), Some(Duration::from_millis(500)));
    }

    #[test]
    fn hotkey_setting() {
        let s = |t: &str| Value::String(t.into());
        // 項目が無ければ既定
        assert_eq!(hotkey_of(None).as_deref(), Some(DEFAULT_HOTKEY));
        assert_eq!(
            hotkey_of(Some(&s("CommandOrControl+Alt+J"))).as_deref(),
            Some("CommandOrControl+Alt+J")
        );
        // 空文字は「使わない」
        assert_eq!(hotkey_of(Some(&s(""))), None);
        // 文字でない値は既定
        assert_eq!(
            hotkey_of(Some(&Value::from(3))).as_deref(),
            Some(DEFAULT_HOTKEY)
        );
    }

    #[test]
    fn capture_hotkey_setting() {
        let s = |t: &str| Value::String(t.into());
        // 項目が無ければ「使わない」
        assert_eq!(capture_hotkey_of(None), None);
        assert_eq!(capture_hotkey_of(Some(&s(""))), None);
        assert_eq!(
            capture_hotkey_of(Some(&s("CommandOrControl+Alt+N"))).as_deref(),
            Some("CommandOrControl+Alt+N")
        );
        // 前の版で選んだ Ctrl+Shift+N が残っていても、登録しない
        assert_eq!(
            capture_hotkey_of(Some(&s("CommandOrControl+Shift+N"))),
            None
        );
        // 書き留め窓のキーの候補は、呼び出しのキーの候補と重ならない（同じキーは 2 つの枠に登録できない）
        assert!(CAPTURE_HOTKEYS.iter().all(|k| !HOTKEYS.contains(k)));
    }

    #[test]
    fn update_dir_ignores_blank() {
        assert_eq!(update_dir_of(None), None);
        assert_eq!(update_dir_of(Some("")), None);
        assert_eq!(update_dir_of(Some("  \t ")), None);
        assert_eq!(
            update_dir_of(Some(r" \server\share\Jade ")),
            Some(PathBuf::from(r"\server\share\Jade"))
        );
    }

    #[test]
    fn close_to_tray_unless_quit() {
        let s = |t: &str| Value::String(t.into());
        assert!(close_to_tray_of(None));
        assert!(close_to_tray_of(Some(&s("tray"))));
        assert!(!close_to_tray_of(Some(&s("quit"))));
        // 知らない値は隠す（Electron 版の `!== 'quit'` と同じ）
        assert!(close_to_tray_of(Some(&s("知らない"))));
    }
}
