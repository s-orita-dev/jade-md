//! 設定（Electron 版の renderer/prefs.js の ui.prefs）。
//! - jade-gpui の ui-state.json の `prefs` に持つ。項目の名前と値の形は Electron 版と同じ（`lineNumbers`・`autoSaveDelay` など）
//! - jade-gpui の `prefs` がまだ無ければ（初めての起動）、Electron 版の `%APPDATA%\Jade\ui-state.json` の `prefs` を写して始める。
//!   Electron 版のファイルは読むだけで、書き換えない。その後は別々に持つ（Electron 版で変えても入らない）
//! - 知らない項目（まだ使っていないもの）も、そのまま持って書き戻す
//! - 読み込み（裏のスレッド）からも読むので、アプリ全体で 1 つを持つ

use std::path::{Path, PathBuf};
use std::sync::RwLock;
use std::time::Duration;

use serde_json::{Map, Value};

use crate::shapes_gen::{DEFAULT_SHAPE, STANDARD_SHAPES};
use crate::themes_gen::{DROPPED_THEMES, MD_KEYS, THEMES};

/// 設定の中身（項目名 → 値）
pub type PrefMap = Map<String, Value>;

static PREFS: RwLock<Option<PrefMap>> = RwLock::new(None);

/// 起動時に一度だけ: jade-gpui の設定（無ければ Electron 版の設定を写したもの）を使い始める
pub fn init(saved: Option<PrefMap>) {
    let mut p = saved.unwrap_or_else(|| electron_prefs().unwrap_or_default());
    migrate_glass(&mut p);
    *PREFS.write().unwrap_or_else(|e| e.into_inner()) = Some(p);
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
const DISPLAY_KEYS: &[&str] = &[
    "theme",
    "shape",
    // （jade-rs）強調の色（Electron 版に無い）
    "accentColor",
    "windowGlass",
    "mdColors",
    "mdSchemeOf",
    "letterSpacing",
];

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

/// テーマの名前（`theme`。表に無い値・無しは "dark"。Electron 版の古い `term` も dark。jade は light・jade-deep は dark）
pub fn theme_key() -> String {
    theme_key_of(str_of("theme").as_deref())
}

/// （jade-rs）強調の色（`accentColor`。Electron 版に無い。無し・候補に無い値は、既定の翡翠。theme::set_accent が確かめる）。
/// Electron 版に戻しても、知らない項目として設定ファイルに残る（Electron 版の色は翡翠のまま）
pub fn accent_color() -> String {
    str_of("accentColor").unwrap_or_else(|| crate::theme::DEFAULT_ACCENT.to_owned())
}

/// 選んだ形（`shape`。窓枠 frame・ブロック block。表に無い値・無しは既定の frame。
/// 帳面はテーマ ledger が決める形で、ここには入らない。Electron 版の prefs.js と同じ）
pub fn shape_key() -> &'static str {
    shape_key_of(str_of("shape").as_deref())
}

fn shape_key_of(value: Option<&str>) -> &'static str {
    STANDARD_SHAPES
        .iter()
        .find(|k| Some(**k) == value)
        .copied()
        .unwrap_or(DEFAULT_SHAPE)
}

/// （jade-rs）出さないテーマ（Jade・Deep Jade。2026-12-01 のユーザーの決め）は、読み替える先（DROPPED_THEMES。
/// Light・Dark）として読む。Electron 版の OLD_THEMES（prefs.js 299 行）と同じく読むときだけ読み替え、設定ファイルの
/// 値は書き換えない（Electron 版に戻せば、元のテーマで開く）
fn theme_key_of(value: Option<&str>) -> String {
    let value = DROPPED_THEMES
        .iter()
        .find(|(k, _)| Some(*k) == value)
        .map_or(value, |(_, to)| Some(*to));
    match value {
        Some(k) if THEMES.iter().any(|t| t.key == k) => k.to_owned(),
        _ => "dark".to_owned(),
    }
}

/// 前の版（ライト・ダークの 2 つだけだった）の `ui.dark` を、テーマに引き継ぐ。
/// `theme` の明暗と違うときだけ、`theme` を "dark"・"light" にする（合っていれば、選んだテーマをそのまま使う）
pub fn migrate_dark(dark: bool) {
    let theme_dark = THEMES
        .iter()
        .find(|t| t.key == theme_key())
        .is_some_and(|t| t.dark);
    if let Some(key) = migrated_theme(dark, theme_dark) {
        set("theme", Some(Value::String(key.to_owned())));
    }
}

fn migrated_theme(dark: bool, theme_dark: bool) -> Option<&'static str> {
    (dark != theme_dark).then_some(if dark { "dark" } else { "light" })
}

/// 書式の色の、テーマごとの上書き（`mdColors[テーマ]` の `#rrggbb` だけ。MD_KEYS の位置と 0xRRGGBBAA）
pub fn md_overrides(theme: &str) -> Vec<(usize, u32)> {
    md_overrides_of(get("mdColors").as_ref(), theme)
}

/// テーマごとの表（`mdColors`・`mdSchemeOf`）から、そのテーマの分を引く。
/// （jade-rs）そのテーマの分が無く、そのテーマへ読み替える出さないテーマ（Jade → Light・Deep Jade → Dark。DROPPED_THEMES）の
/// 分があれば、それを使う。Jade のときに当てていた書式の色・配色（若竹など）が、Light として読んでも当たるように（R170）。
/// 読むときだけで、書くときはそのテーマの鍵に書く（その後はそちらが勝つ。設定ファイルの jade の分は残り、Electron 版に戻せば使われる）
fn theme_entry<'a>(table: Option<&'a Value>, theme: &str) -> Option<&'a Value> {
    let table = table?;
    table.get(theme).or_else(|| {
        DROPPED_THEMES
            .iter()
            .filter(|(_, to)| *to == theme)
            .find_map(|(from, _)| table.get(*from))
    })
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
        return Err("名前を入れてください".into());
    }
    if preset_names.contains(&name) || saved_schemes().iter().any(|s| s.name == name) {
        return Err(format!(
            "「{name}」という配色は、もうあります。別の名前にするか、「上書き保存」を使ってください"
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
        f64_or("pageWidth", 900.0),
        bool_or("pageFit", true),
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

/// 書き留め窓のキーの既定（S7 の呼び出しのキーの候補と重ならないもの）
pub const DEFAULT_CAPTURE_HOTKEY: &str = "CommandOrControl+Shift+N";

/// 書き留め窓のキーの候補。設定画面の表（pref_items.rs）との一致をテストで確かめる
#[cfg(test)]
pub const CAPTURE_HOTKEYS: [&str; 2] = [DEFAULT_CAPTURE_HOTKEY, "CommandOrControl+Alt+N"];

/// 書き留め窓のキー（`captureHotkey`。jade-gpui だけの項目。無ければ既定。空文字は「使わない」で None）
pub fn capture_hotkey() -> Option<String> {
    key_or(get("captureHotkey").as_ref(), DEFAULT_CAPTURE_HOTKEY)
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
        use serde_json::json;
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

    #[test]
    fn theme_key_falls_back_to_dark() {
        assert_eq!(theme_key_of(Some("solarized-osaka")), "solarized-osaka");
        assert_eq!(theme_key_of(Some("ledger")), "ledger");
        assert_eq!(theme_key_of(Some("term")), "dark");
        assert_eq!(theme_key_of(Some("知らない")), "dark");
        assert_eq!(theme_key_of(None), "dark");
    }

    /// （jade-rs）Jade・Deep Jade は出さない（2026-12-01 のユーザーの決め）。設定に残っている人は、
    /// 知らない値（dark）とせず、明るい Jade は Light、暗い Deep Jade は Dark として読む
    #[test]
    fn dropped_jade_themes_read_as_light_and_dark() {
        assert_eq!(theme_key_of(Some("jade")), "light");
        assert_eq!(theme_key_of(Some("jade-deep")), "dark");
        assert!(
            !THEMES
                .iter()
                .any(|t| t.key == "jade" || t.key == "jade-deep")
        );
    }

    #[test]
    fn shape_key_falls_back_to_frame() {
        assert_eq!(shape_key_of(Some("block")), "block");
        assert_eq!(shape_key_of(Some("frame")), "frame");
        // 帳面は選ぶ値ではない（テーマが決める）。知らない値・無しは窓枠
        assert_eq!(shape_key_of(Some("ledger")), "frame");
        assert_eq!(shape_key_of(Some("知らない")), "frame");
        assert_eq!(shape_key_of(None), "frame");
    }

    #[test]
    fn migrates_dark_only_when_theme_tone_differs() {
        // 明暗が合っていれば、選んだテーマをそのまま使う
        assert_eq!(migrated_theme(true, true), None);
        assert_eq!(migrated_theme(false, false), None);
        // 違うときは、前の版の明暗に合わせて dark・light にする
        assert_eq!(migrated_theme(true, false), Some("dark"));
        assert_eq!(migrated_theme(false, true), Some("light"));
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

    /// （jade-rs）出さないテーマ（Jade・Deep Jade）の書式の色は、読み替える先（Light・Dark）の分が設定に無いときだけ、
    /// 読むときに引き継ぐ（R170。Jade のときに選んでいた色・若竹などの配色が当たらなくならないように）。
    /// 読み替える先の分があれば、そちらが勝つ（空の表でも。「このテーマの色をすべて戻す」の後）
    #[test]
    fn dropped_theme_md_colors_carry_over_when_target_has_none() {
        let idx = |k: &str| MD_KEYS.iter().position(|(key, _)| *key == k).unwrap();
        let v: Value = serde_json::from_str(
            r##"{"jade":{"heading":"#0f5d47"},"jade-deep":{"heading":"#ffd38a"}}"##,
        )
        .unwrap();
        assert_eq!(
            md_overrides_of(Some(&v), "light"),
            [(idx("heading"), 0x0f5d47ff)]
        );
        assert_eq!(
            md_overrides_of(Some(&v), "dark"),
            [(idx("heading"), 0xffd38aff)]
        );
        let v: Value =
            serde_json::from_str(r##"{"light":{},"jade":{"heading":"#0f5d47"}}"##).unwrap();
        assert_eq!(md_overrides_of(Some(&v), "light"), []);
        // ほかのテーマには引き継がない
        let v: Value = serde_json::from_str(r##"{"jade":{"heading":"#0f5d47"}}"##).unwrap();
        assert_eq!(md_overrides_of(Some(&v), "ledger"), []);
    }

    #[test]
    fn scheme_entry_replaces_only_that_theme() {
        let table: Value =
            serde_json::from_str(r##"{"dark":{"link":"#111111"},"light":{}}"##).unwrap();
        let next = with_theme_entry(Some(table), "light", serde_json::json!({"mark": "#2563eb"}));
        assert_eq!(next["light"]["mark"], "#2563eb");
        // ほかのテーマの分は残る
        assert_eq!(next["dark"]["link"], "#111111");
        // 表が無ければ作る
        assert_eq!(
            with_theme_entry(None, "jade", Value::String("id".into())),
            serde_json::json!({"jade": "id"})
        );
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

    /// 「表示を既定に戻す」は外観・本文のページの設定だけを消す（ほかのページの設定・保存した配色・知らない項目は残す）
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
        p.insert("theme".into(), Value::from("ledger"));
        reset_display_of(&mut p);
        let mut keys: Vec<_> = p.keys().cloned().collect();
        keys.sort();
        assert_eq!(keys, ["autoSaveDelay", "language", "知らない項目"]);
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
        assert_eq!(
            key_or(None, DEFAULT_CAPTURE_HOTKEY).as_deref(),
            Some("CommandOrControl+Shift+N")
        );
        assert_eq!(key_or(Some(&Value::String(String::new())), "x"), None);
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
