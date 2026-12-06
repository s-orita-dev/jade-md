//! 画面の状態の記憶（次の起動で同じ状態に戻す）。
//!
//! 置き場所は `%APPDATA%\jade-gpui\ui-state.json`。Electron 版の設定（`%APPDATA%\Jade\`）とは分け、
//! Electron 版のファイルには書かない（どちらを使っても、互いの設定を壊さないため）。
//! 読めない・壊れているときは、そのファイルを `ui-state.json.broken-日時` に残してから既定の状態で始める
//! （次の保存で上書きして、下書きの本文などを消さないため）。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

#[derive(Debug, Clone, PartialEq)]
pub struct UiState {
    pub zoom: f32,
    /// 共有モード中の本文の倍率（`shareZoom`。無ければ既定の 150%。zoom.js 15〜18 行）
    pub share_zoom: Option<f32>,
    pub show_sidebar: bool,
    /// 狭い窓の分割で、サイドバーを描く上で先に畳んでいたか（`sidebarYielded`）と、畳んだままトグル・検索で見せていたか
    ///   （`sidebarForced`）。jade-rs だけの項目（Electron 版は畳まない）。畳むかの境は前のコマで畳んでいたかで変わる（幅の
    ///   ゆとり）ので、覚えないと再起動の前後で見えている物が変わった（2026-12-03 の無作為の操作の種 41・42。app/sidebar.rs）
    pub sidebar_yielded: bool,
    pub sidebar_forced: bool,
    pub show_panel: bool,
    /// 閉じているフォルダ（仮想パス）
    pub collapsed: Vec<String>,
    /// タグ欄で子を閉じているタグ（小文字）
    pub tags_closed: Vec<String>,
    /// 最近開いたメモ（仮想パス。新しい順。先頭は次の起動で開く）
    pub recent: Vec<String>,
    /// ダークテーマか（記憶が無ければ None。Electron 版のテーマから決める）
    pub dark: Option<bool>,
    /// 開いていたタブ（仮想パス。並びのまま）。分割していたときは左のペインのタブ
    pub tabs: Vec<String>,
    /// 分割していたときの、右のペインのタブ（空なら分割していない）
    pub right_tabs: Vec<String>,
    /// 分割していたときに、右のペインを操作していた
    pub active_right: bool,
    /// 分割したときの左のペインの幅の割合（仕切りをドラッグして変えたときだけ。無ければ半分ずつ）
    pub pane_ratio: Option<f32>,
    /// サイドバーの幅（仕切りをドラッグして変えたときだけ。無ければ既定の 280px。Electron 版の sidebarWidth）
    pub sidebar_width: Option<f32>,
    /// サイドバーのタグ欄を開いているか（Electron 版の tagPaneOpen）
    pub tag_pane_open: bool,
    /// サイドバーのステータスの欄を開いているか（Electron 版の statusPaneOpen）
    pub status_pane_open: bool,
    /// サイドバーのお気に入りの欄を開いているか（Electron 版の favoritesOpen）
    pub favorites_open: bool,
    /// サイドバーの欄の高さ（仕切りをドラッグして変えたものだけ。Electron 版の sidePaneHeights）
    pub pane_heights: PaneHeights,
    /// ピン留めしたタブ（仮想パス）
    pub pinned: Vec<String>,
    /// 閲覧専用にしたメモ（仮想パス）
    pub locked: Vec<String>,
    /// 最近使ったコマンド（名前。新しい順）
    pub recent_commands: Vec<String>,
    /// ウィンドウの位置と大きさ（閉じたときのもの）
    pub window: Option<WindowRect>,
    /// お気に入り（仮想パス）。この版でまだ変えていなければ None（Electron 版のお気に入りを使う）
    pub favorites: Option<Vec<String>>,
    /// 変数付きコピーで最後に入れた値（変数名 → 値。パスワードなどは入れない）
    pub var_values: BTreeMap<String, String>,
    /// 未保存の下書き（終了・クラッシュしても、次の起動でタブとして戻す。Electron 版の drafts と同じ）
    pub drafts: Vec<Draft>,
    /// 開くフォルダ（表示名, 場所）。この版でまだ変えていなければ None（Electron 版の roots.json を使う）
    pub roots: Option<Vec<(String, PathBuf)>>,
    /// 一覧の並び順（`name` / `updated`。Electron 版の sortKey と同じ）
    pub sort_key: String,
    /// 隠したフォルダ（仮想パス。中のメモ・下のフォルダごと一覧と検索に出さない）
    pub hidden_folders: Vec<String>,
    /// 設定（prefs.rs。None はまだ持っていない = 初めての起動。Electron 版の設定を写して始める）
    pub prefs: Option<crate::prefs::PrefMap>,
}

/// 未保存の下書き
#[derive(Debug, Clone, PartialEq)]
pub struct Draft {
    /// 既存のメモの仮想パス（新しいメモは None）
    pub file: Option<String>,
    /// 入っているフォルダの仮想パス（新しいメモの保存先。元のファイルが見つからないときにも使う）
    pub folder: String,
    pub body: String,
    /// 編集を始めた時点のファイルの更新日時（終了している間にほかのアプリで更新されたかを、保存のときに確かめる）
    pub base_updated_ms: Option<f64>,
    /// テンプレートから作った新しいメモの名前（最初の保存でこの名前にする）
    pub title: Option<String>,
    /// frontmatter の元の文字（テンプレートから作った新しいメモと、元のファイルが見つからず新しいメモとして戻すときに使う）
    pub raw_frontmatter: Option<String>,
    /// 元のファイルが見つからず、新しいメモとして戻した下書きの、元のファイル（仮想パス。このとき `file` は None）。
    /// 次の起動でも元のパスを知らせ、見つかれば元のメモに戻すために覚える（Electron 版 drafts.js 15〜17 行の orphan）
    pub orphan: Option<String>,
}

impl Draft {
    fn from_json(v: &Value) -> Option<Self> {
        Some(Self {
            file: v["file"].as_str().map(str::to_owned),
            folder: v["folder"].as_str().unwrap_or_default().to_owned(),
            body: v["body"].as_str()?.to_owned(),
            // 元のファイルが見つからない下書きは、基準の更新日時を orphan の中に持つ（drafts.js 55 行）
            base_updated_ms: v["baseUpdated"]
                .as_f64()
                .or_else(|| v["orphan"]["baseUpdated"].as_f64()),
            title: v["title"]
                .as_str()
                .filter(|t| !t.is_empty())
                .map(str::to_owned),
            raw_frontmatter: v["meta"]["#raw"].as_str().map(str::to_owned),
            orphan: v["orphan"]["file"].as_str().map(str::to_owned),
        })
    }

    /// frontmatter は Electron 版の下書きと同じ形（`meta` の `#raw` に元の文字）で書く。
    /// 元のファイルが見つからない下書きも Electron 版と同じ形で、`orphan: { file, baseUpdated }` に元のパスと基準を書く
    /// （drafts.js 17・58 行。新しいメモの下書きなので、外の baseUpdated は持たない）
    fn to_json(&self) -> Value {
        let mut v = json!({ "file": self.file, "folder": self.folder, "body": self.body, "baseUpdated": self.base_updated_ms });
        if let Some(o) = &self.orphan {
            v["baseUpdated"] = Value::Null;
            v["orphan"] = json!({ "file": o, "baseUpdated": self.base_updated_ms });
        }
        if let Some(t) = &self.title {
            v["title"] = json!(t);
        }
        if let Some(raw) = &self.raw_frontmatter {
            v["meta"] = json!({ "#raw": raw });
        }
        v
    }
}

impl Default for UiState {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            share_zoom: None,
            show_sidebar: true,
            sidebar_yielded: false,
            sidebar_forced: false,
            // 情報パネルは閉じて始まる（Electron 版の infopanel.js 191 行。ui.infoOpen が無ければ閉じる）
            show_panel: false,
            collapsed: Vec::new(),
            tags_closed: Vec::new(),
            recent: Vec::new(),
            dark: None,
            tabs: Vec::new(),
            right_tabs: Vec::new(),
            active_right: false,
            pane_ratio: None,
            sidebar_width: None,
            tag_pane_open: true,
            status_pane_open: true,
            favorites_open: true,
            pane_heights: PaneHeights::default(),
            pinned: Vec::new(),
            locked: Vec::new(),
            recent_commands: Vec::new(),
            window: None,
            favorites: None,
            var_values: BTreeMap::new(),
            drafts: Vec::new(),
            roots: None,
            sort_key: "name".into(),
            hidden_folders: Vec::new(),
            prefs: None,
        }
    }
}

/// ウィンドウの位置と大きさ（論理ピクセル）
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WindowRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub maximized: bool,
}

/// はじめて開く本体の窓の大きさ（幅, 高さ。Electron 版 main/window.js 41 行の DEFAULT_SIZE。1366×768 の画面にも収まる）
const WINDOW_DEFAULT: (f32, f32) = (1100., 720.);
/// E2E テスト（tools/e2e）のときの、はじめの窓の大きさ。ケースは、この大きさの窓で位置と高さを決めて書いてある
/// （tools/e2e/README.md。1100×720 にすると、shape・sidebar・linenumbers の 10 件ほどが窓の高さの違いで落ちる）
const WINDOW_DEFAULT_E2E: (f32, f32) = (1280., 800.);

/// はじめて開く本体の窓の大きさ（幅, 高さ）
pub fn window_default(e2e: bool) -> (f32, f32) {
    if e2e {
        WINDOW_DEFAULT_E2E
    } else {
        WINDOW_DEFAULT
    }
}
/// 本体の窓の最小の大きさ（Electron 版 main/window.js 39・40 行の MIN_WIDTH・MIN_HEIGHT。これより狭いと、サイドバーと本文が並ばない）
pub const WINDOW_MIN: (f32, f32) = (760., 480.);

/// 窓の位置と大きさを覚え直すときに書く値。`now` は今の値で、最小化中は None。
/// 最小化中は覚えない（最大化した窓を最小化すると、GPUI は Windowed の値を返すので、覚えると最大化が外れる。
/// Electron 版 main/window.js 97 行の isMinimized）。前に覚えた値と同じなら None（書かない。window.js の sameAsSaved）
pub fn window_to_write(prev: Option<WindowRect>, now: Option<WindowRect>) -> Option<WindowRect> {
    now.filter(|n| prev != Some(*n))
}

impl WindowRect {
    /// 開き直すときの大きさ（幅, 高さ）。前の版が最小より小さく覚えていても、最小まで広げる
    /// （Electron 版 main/window.js 75 行の savedBounds）
    pub fn size_to_open(&self) -> (f32, f32) {
        (self.w.max(WINDOW_MIN.0), self.h.max(WINDOW_MIN.1))
    }

    /// 前回の位置で開いてよいか: どれかの画面（x, y, 幅, 高さ）に、つかんで動かせるだけ重なっているか。
    /// 画面を外した後などに、見えない場所へ戻さないため（Electron 版 main/window.js 64〜69 行の onScreen。
    /// Electron 版は作業領域で見るが、GPUI は画面全体しか返さないので、画面全体で見る）
    pub fn on_screen(&self, screens: impl IntoIterator<Item = (f32, f32, f32, f32)>) -> bool {
        screens.into_iter().any(|(x, y, w, h)| {
            let overlap_w = (x + w).min(self.x + self.w) - x.max(self.x);
            let overlap_h = (y + h).min(self.y + self.h) - y.max(self.y);
            // タイトルバーが画面の上に隠れていないこと
            self.y + 40. >= y && overlap_w >= 160. && overlap_h >= 80.
        })
    }

    fn from_json(v: &Value) -> Option<Self> {
        let n = |k: &str| v[k].as_f64().map(|f| f as f32);
        let r = Self {
            x: n("x")?,
            y: n("y")?,
            w: n("w")?,
            h: n("h")?,
            maximized: v["maximized"].as_bool().unwrap_or(false),
        };
        // 小さすぎる・壊れた値は使わない（既定の大きさで開く）
        (r.w >= 400.0 && r.h >= 300.0 && r.x.is_finite() && r.y.is_finite()).then_some(r)
    }

    fn to_json(self) -> Value {
        json!({ "x": self.x, "y": self.y, "w": self.w, "h": self.h, "maximized": self.maximized })
    }
}
/// ペインの幅の割合の下限（Electron 版の panes.js の RATIO_MIN と同じ。片方が細くなりすぎないように）
const RATIO_MIN: f32 = 0.2;

/// 左のペインの幅の割合を、両方のペインが下限より細くならない範囲に収める
pub fn clamp_ratio(r: f32) -> f32 {
    if r.is_finite() {
        r.clamp(RATIO_MIN, 1.0 - RATIO_MIN)
    } else {
        0.5
    }
}

/// サイドバーの高さを変えられる欄（Electron 版の list.js 979 行の PANE_BODY のキー）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaneKey {
    Fav,
    Status,
    Tag,
}

impl PaneKey {
    pub const ALL: [PaneKey; 3] = [PaneKey::Fav, PaneKey::Status, PaneKey::Tag];

    /// ui-state.json の sidePaneHeights のキー
    pub fn key(self) -> &'static str {
        match self {
            PaneKey::Fav => "fav",
            PaneKey::Status => "status",
            PaneKey::Tag => "tag",
        }
    }
}

/// 欄の中身の高さ（仕切りで決めたものだけ。None は style.css の既定の高さ。list.js 984〜1005 行）
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PaneHeights {
    pub fav: Option<f32>,
    pub status: Option<f32>,
    pub tag: Option<f32>,
}

impl PaneHeights {
    pub fn get(&self, key: PaneKey) -> Option<f32> {
        match key {
            PaneKey::Fav => self.fav,
            PaneKey::Status => self.status,
            PaneKey::Tag => self.tag,
        }
    }

    /// 高さを決める（四捨五入して覚える。list.js 998 行）。None で既定に戻す
    pub fn set(&mut self, key: PaneKey, h: Option<f32>) {
        let h = h.map(f32::round);
        match key {
            PaneKey::Fav => self.fav = h,
            PaneKey::Status => self.status = h,
            PaneKey::Tag => self.tag = h,
        }
    }

    /// ファイルは手で書き換えられるので、正の数だけを使う（list.js 985〜989 行）
    fn from_json(v: &Value) -> Self {
        let mut out = Self::default();
        for key in PaneKey::ALL {
            let h = v[key.key()]
                .as_f64()
                .map(|h| h as f32)
                .filter(|h| h.is_finite() && *h > 0.0);
            out.set(key, h);
        }
        out
    }

    /// 決めた欄だけを書く。どれも決めていなければ null
    fn to_json(self) -> Value {
        let map: serde_json::Map<String, Value> = PaneKey::ALL
            .iter()
            .filter_map(|&k| self.get(k).map(|h| (k.key().to_owned(), json!(h))))
            .collect();
        if map.is_empty() {
            Value::Null
        } else {
            Value::Object(map)
        }
    }
}

/// サイドバーの欄の高さの下限（Electron 版の list.js の PANE_MIN と同じ。0 にすると、畳んだのと見分けがつかない）
pub const PANE_MIN: f32 = 30.0;

pub fn default_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|d| Path::new(&d).join("jade-gpui").join("ui-state.json"))
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|s| s.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

/// 設定のファイルの JSON を読む。メモ帳などで直すと先頭に BOM が付くので、Electron 版（store.js 11 行）と同じく除く
pub fn parse_json(text: &str) -> serde_json::Result<Value> {
    serde_json::from_str(text.trim_start_matches('\u{FEFF}'))
}

/// 読めなかったファイルを `<名前>.broken-日時` に移して残す（同じ名前があれば番号を付ける）。移せなければ記録する
fn keep_broken(path: &Path, why: &str) {
    let stamp = crate::clock::now()
        .map(|t| format!("{}-{:02}{:02}", t.date(), t.hour, t.minute))
        .unwrap_or_else(|| "unknown".into());
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let mut to = path.with_file_name(format!("{name}.broken-{stamp}"));
    let mut n = 2;
    while to.exists() {
        to = path.with_file_name(format!("{name}.broken-{stamp}-{n}"));
        n += 1;
    }
    let msg = match std::fs::rename(path, &to) {
        Ok(()) => format!(
            "{} を読めないので {} に残し、既定の状態で始めます（{why}）",
            path.display(),
            to.display()
        ),
        Err(e) => format!(
            "{} を読めず、残すこともできませんでした（{why}。{e}）",
            path.display()
        ),
    };
    eprintln!("{msg}");
    // テストでは、使っている人のエラーの記録（%APPDATA%\jade-gpui\logs）に書かない
    if !cfg!(test) {
        crate::errlog::record("ui-state", &msg);
    }
}

impl UiState {
    /// JSON から読む。無い項目・型の違う項目は既定の値にする
    pub fn from_json(text: &str) -> Self {
        let d = Self::default();
        let Ok(v) = parse_json(text) else {
            return d;
        };
        Self {
            zoom: v["zoom"].as_f64().map_or(d.zoom, |z| {
                (z as f32).clamp(crate::style::ZOOM_MIN, crate::style::ZOOM_MAX)
            }),
            share_zoom: v["shareZoom"]
                .as_f64()
                .map(|z| (z as f32).clamp(crate::style::ZOOM_MIN, crate::style::ZOOM_MAX)),
            show_sidebar: v["showSidebar"].as_bool().unwrap_or(d.show_sidebar),
            sidebar_yielded: v["sidebarYielded"].as_bool().unwrap_or(d.sidebar_yielded),
            sidebar_forced: v["sidebarForced"].as_bool().unwrap_or(d.sidebar_forced),
            show_panel: v["showPanel"].as_bool().unwrap_or(d.show_panel),
            collapsed: strings(&v["collapsed"]),
            tags_closed: strings(&v["tagsClosed"]),
            recent: strings(&v["recent"]),
            dark: v["dark"].as_bool(),
            tabs: strings(&v["tabs"]),
            right_tabs: strings(&v["rightTabs"]),
            active_right: v["activeRight"].as_bool().unwrap_or(false),
            pane_ratio: v["paneRatio"].as_f64().map(|r| clamp_ratio(r as f32)),
            // 手で書き換えられるので、正の数だけを使う（窓の幅に収めるのは描くとき。sidebar.rs の side_width）
            sidebar_width: v["sidebarWidth"]
                .as_f64()
                .map(|w| w as f32)
                .filter(|w| w.is_finite() && *w > 0.0),
            tag_pane_open: v["tagPaneOpen"].as_bool().unwrap_or(true),
            status_pane_open: v["statusPaneOpen"].as_bool().unwrap_or(true),
            favorites_open: v["favoritesOpen"].as_bool().unwrap_or(true),
            pane_heights: PaneHeights::from_json(&v["sidePaneHeights"]),
            pinned: strings(&v["pinned"]),
            locked: strings(&v["locked"]),
            recent_commands: strings(&v["recentCommands"]),
            window: WindowRect::from_json(&v["window"]),
            favorites: v["favorites"].is_array().then(|| strings(&v["favorites"])),
            var_values: v["varValues"]
                .as_object()
                .map(|o| {
                    o.iter()
                        .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_owned())))
                        .collect()
                })
                .unwrap_or_default(),
            drafts: v["drafts"]
                .as_array()
                .map(|a| a.iter().filter_map(Draft::from_json).collect())
                .unwrap_or_default(),
            roots: v["roots"].as_array().map(|a| {
                a.iter()
                    .filter_map(|r| {
                        let name = r["name"]
                            .as_str()
                            .filter(|n| !n.is_empty() && !n.contains('/'))?;
                        let dir = r["dir"].as_str().filter(|d| !d.is_empty())?;
                        Some((name.to_owned(), PathBuf::from(dir)))
                    })
                    .collect()
            }),
            sort_key: v["sortKey"].as_str().unwrap_or("name").to_owned(),
            hidden_folders: strings(&v["hiddenFolders"]),
            prefs: v["prefs"].as_object().cloned(),
        }
    }

    pub fn to_json(&self) -> String {
        json!({
            "zoom": self.zoom,
            "shareZoom": self.share_zoom,
            "showSidebar": self.show_sidebar,
            "sidebarYielded": self.sidebar_yielded,
            "sidebarForced": self.sidebar_forced,
            "showPanel": self.show_panel,
            "collapsed": self.collapsed,
            "tagsClosed": self.tags_closed,
            "recent": self.recent,
            "dark": self.dark,
            "tabs": self.tabs,
            "rightTabs": self.right_tabs,
            "activeRight": self.active_right,
            "paneRatio": self.pane_ratio,
            "sidebarWidth": self.sidebar_width,
            "tagPaneOpen": self.tag_pane_open,
            "statusPaneOpen": self.status_pane_open,
            "favoritesOpen": self.favorites_open,
            "sidePaneHeights": self.pane_heights.to_json(),
            "pinned": self.pinned,
            "locked": self.locked,
            "recentCommands": self.recent_commands,
            "window": self.window.map(WindowRect::to_json),
            "favorites": self.favorites,
            "varValues": self.var_values,
            "drafts": self.drafts.iter().map(Draft::to_json).collect::<Vec<_>>(),
            "roots": self.roots.as_ref().map(|r| {
                r.iter()
                    .map(|(name, dir)| json!({ "name": name, "dir": dir.to_string_lossy() }))
                    .collect::<Vec<_>>()
            }),
            "sortKey": self.sort_key,
            "hiddenFolders": self.hidden_folders,
            "prefs": self.prefs,
        })
        .to_string()
    }

    /// ファイルから読む（無ければ既定の状態。読めなければ残してから既定の状態）
    pub fn load(path: &Path) -> Self {
        match std::fs::read_to_string(path) {
            Ok(text) => match parse_json(&text) {
                Ok(_) => Self::from_json(&text),
                Err(e) => {
                    keep_broken(path, &e.to_string());
                    Self::default()
                }
            },
            // 初めての起動など。既定の状態で始める
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Self::default(),
            // UTF-8 でない・読む権限が無いなど
            Err(e) => {
                keep_broken(path, &e.to_string());
                Self::default()
            }
        }
    }

    /// ファイルに書く（一時ファイルに書いてから置き換える）
    pub fn save(&self, path: &Path) -> Result<(), String> {
        write_json(path, &self.to_json())
    }

    /// 画面のスレッドの外で書く（save_in_background）。中身（JSON）は、ここで作る
    pub fn save_later(&self, path: &Path) {
        save_in_background(path.to_path_buf(), self.to_json());
    }
}

/// JSON を、一時ファイルに書いてから置き換える
fn write_json(path: &Path, json: &str) -> Result<(), String> {
    jade_core::slow_io::pause_ui_state();
    let dir = path.parent().ok_or("保存先のフォルダがありません")?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, json).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())
}

/// 書く画面の状態 1 つ（頼んだ順の番号・場所・中身）
type Job = std::sync::Arc<(u64, PathBuf, String)>;

/// 書くのを待っている画面の状態（一番新しい物だけ）と、裏で書いている途中の物、頼んだ番号。
/// 画面のスレッドも取る鍵なので、中ではディスクに触らない（save_in_background が待たされると画面が止まる。R162）
struct Pending {
    latest: Option<Job>,
    writing: Option<Job>,
    seq: u64,
}

static PENDING: (std::sync::Mutex<Pending>, std::sync::Condvar) = (
    std::sync::Mutex::new(Pending {
        latest: None,
        writing: None,
        seq: 0,
    }),
    std::sync::Condvar::new(),
);

fn pending() -> std::sync::MutexGuard<'static, Pending> {
    PENDING
        .0
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// 場所ごとの、置き換え済みの一番新しい番号（アプリの場所は 1 つ。単体テストは場所を変えて並んで書く）。
/// 書く側のスレッド（裏の 1 本と、終えるときの write_now_for_exit の 1 本）だけが取り、置き換え（rename）の間も持つ。
/// 置き換えの順をこの鍵で 1 本にそろえ、古い番号の物が新しい物を上書きしない。画面のスレッドは取らない
static COMMITTED: std::sync::Mutex<Vec<(PathBuf, u64)>> = std::sync::Mutex::new(Vec::new());

/// 頼んだ番号の付いた画面の状態を書く。一時ファイル `tmp_ext` に書いてから、それより新しい番号の物をまだ置き換えて
/// いないときだけ置き換える（裏のスレッドと、終えるときのスレッドが同時に書いても、古い物が新しい物を上書きしない）
fn write_job(job: &Job, tmp_ext: &str) -> Result<(), String> {
    let (seq, path, json) = &**job;
    jade_core::slow_io::pause_ui_state();
    let dir = path.parent().ok_or("保存先のフォルダがありません")?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let tmp = path.with_extension(tmp_ext);
    std::fs::write(&tmp, json).map_err(|e| e.to_string())?;
    let mut committed = COMMITTED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let done = committed
        .iter()
        .find(|(p, _)| p == path)
        .map_or(0, |(_, s)| *s);
    if *seq <= done {
        drop(committed);
        let _ = std::fs::remove_file(&tmp);
        return Ok(());
    }
    jade_core::slow_io::pause_ui_state_rename();
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())?;
    committed.retain(|(x, _)| x != path);
    committed.push((path.clone(), *seq));
    Ok(())
}

/// 画面の状態を、画面のスレッドの外の 1 本のスレッドで書く（R162）。メモを開く・サイドバー・字の大きさ・外の書き換えの
/// 取り込みなど、多くの操作のたびに書くので、画面のスレッドで書くと、ディスクが混んだときに画面が止まった（関門の種で 282ms）。
/// 続けて頼まれたら、まだ書いていない古い物は捨て、最後の物だけを書く（画面の状態は、一番新しい物があればよい）。
/// アプリを終えるときは、一番新しい物を、裏の書き込みの後ろに並ばずに書く（write_now_for_exit）
pub fn save_in_background(path: PathBuf, json: String) {
    static WORKER: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let started = *WORKER.get_or_init(|| {
        std::thread::Builder::new()
            .name("jade-ui-state".into())
            .spawn(|| {
                loop {
                    let job = {
                        let mut p = pending();
                        while p.latest.is_none() {
                            p = PENDING
                                .1
                                .wait(p)
                                .unwrap_or_else(std::sync::PoisonError::into_inner);
                        }
                        let job = p.latest.take().expect("上で待った");
                        p.writing = Some(job.clone());
                        job
                    };
                    // 書く仕事が panic しても、このスレッドは続け、書いている印を必ず下ろす
                    let r = std::panic::catch_unwind(|| write_job(&job, "json.tmp"))
                        .unwrap_or_else(|_| {
                            Err("画面の状態を書く仕事が途中で止まりました".to_owned())
                        });
                    report(&job.1, r);
                    pending().writing = None;
                    PENDING.1.notify_all();
                }
            })
            .map_err(|e| {
                eprintln!("画面の状態を書くスレッドを作れません（画面のスレッドで書きます）: {e}")
            })
            .is_ok()
    });
    let job = {
        let mut p = pending();
        p.seq += 1;
        std::sync::Arc::new((p.seq, path, json))
    };
    if !started {
        report(&job.1, write_job(&job, "json.tmp"));
        return;
    }
    pending().latest = Some(job);
    PENDING.1.notify_all();
}

/// 書けなかったら、知らせと記録に残す（前と同じ文）
fn report(path: &Path, r: Result<(), String>) {
    if let Err(e) = r {
        let msg = format!("画面の状態を記憶できませんでした: {} ({e})", path.display());
        eprintln!("{msg}");
        crate::errlog::record("error", &msg);
    }
}

/// 終えるときに、画面の状態を書き終えるのを待つ上限（ミリ秒）。値はここだけに置く。
/// 60 秒にするのは、次の 2 つを両方満たすため:
/// - 遅いディスク（1 回の書き込みが 12 秒ほど。E2E の JADE_E2E_SLOW_UI_STATE_MS 12000）でも、下書きの入った最後の状態を
///   書き終えてから終わる（save-queue.test.mjs の「画面の状態も同じく遅い」）。
/// - %APPDATA% がつながりの切れたネットワークの上にあり、書き込みが戻らないときも、応答なしのまま固まらずに終われる。
///
/// E2E は JADE_E2E_EXIT_WRITE_LIMIT_MS で縮める（set_exit_write_limit_ms）
static EXIT_WRITE_LIMIT_MS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(60_000);

/// 終えるときの書き込みの待ちの上限を変える（E2E だけ。app/e2e/mod.rs）
pub fn set_exit_write_limit_ms(ms: u64) {
    EXIT_WRITE_LIMIT_MS.store(ms, std::sync::atomic::Ordering::Relaxed);
}

/// アプリを終えるとき（main.rs の窓を閉じる・app/quit.rs）: 頼んだ一番新しい画面の状態（下書きを含む）を、別のスレッドで書き、
/// 画面のスレッドは上限（EXIT_WRITE_LIMIT_MS）まで待つ。裏のスレッドが前の物を書いている途中でも、その後ろに並ばない
/// （前は 10 秒で切っていて、下書きの入った最後の状態が前の書き込みの後ろで待ったまま書かれずに終わった。1 人目のレビュー）。
/// 上限で切ったら、書き終えられなかったことを記録に残して戻る（書くスレッドは、終わるときに一緒に止まる）
pub fn write_now_for_exit() {
    // 画面のスレッドで取るのは PENDING だけ（置き換えの間も持つ COMMITTED は取らない。済んだかは書く側が比べる）
    let job = {
        let p = pending();
        p.latest.clone().or_else(|| p.writing.clone())
    };
    let Some(job) = job else {
        return;
    };
    let (tx, rx) = std::sync::mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name("jade-ui-state-exit".into())
        .spawn({
            let job = job.clone();
            move || {
                let _ = tx.send(write_job(&job, "json.exit.tmp"));
            }
        });
    if let Err(e) = spawned {
        eprintln!(
            "終えるときに画面の状態を書くスレッドを作れません（画面のスレッドで書きます）: {e}"
        );
        report(&job.1, write_job(&job, "json.exit.tmp"));
        return;
    }
    let limit = std::time::Duration::from_millis(
        EXIT_WRITE_LIMIT_MS.load(std::sync::atomic::Ordering::Relaxed),
    );
    match rx.recv_timeout(limit) {
        Ok(r) => report(&job.1, r),
        Err(_) => {
            // 文に絶対パスは入れない（errors.log はユーザーが人に見せる。ファイルの名前だけ）
            let name = job
                .1
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let msg = format!(
                "画面の状態（{name}）を書き終えるのを {} 秒待ちましたが、終わらないまま終了します（下書きが残っていないかもしれません）",
                limit.as_secs()
            );
            eprintln!("{msg}");
            crate::errlog::record("error", &msg);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_must_overlap_a_screen_enough_to_grab() {
        // Electron 版 main/window.js 64〜69 行の onScreen: 幅 160・高さ 80 以上重なり、タイトルバーが画面の上に隠れない
        let screen = [(0., 0., 1920., 1080.)];
        let at = |x: f32, y: f32| WindowRect {
            x,
            y,
            w: 1280.,
            h: 800.,
            maximized: false,
        };
        assert!(at(100., 100.).on_screen(screen));
        assert!(at(1920. - 160., 100.).on_screen(screen));
        // 左の 41px だけが見える（レビュー 6 の 13。前は左上から (40, 20) の 1 点だけを見ていた）
        assert!(!at(1920. - 41., 100.).on_screen(screen));
        assert!(!at(100., 1080. - 79.).on_screen(screen));
        // タイトルバーが画面の上に隠れる
        assert!(!at(100., -41.).on_screen(screen));
        assert!(at(100., -40.).on_screen(screen));
        // 2 つ目の画面の中
        assert!(at(2000., 100.).on_screen([(0., 0., 1920., 1080.), (1920., 0., 1920., 1080.)]));
    }

    #[test]
    fn minimized_or_unchanged_window_is_not_rewritten() {
        let max = WindowRect {
            x: 10.,
            y: 20.,
            w: 1100.,
            h: 720.,
            maximized: true,
        };
        // 最大化 → 最小化: 最大化を覚えたまま（書き直さない）
        assert_eq!(window_to_write(Some(max), None), None);
        // 同じ値は書かない
        assert_eq!(window_to_write(Some(max), Some(max)), None);
        // 元に戻すと、戻した値を書く
        let normal = WindowRect {
            maximized: false,
            ..max
        };
        assert_eq!(window_to_write(Some(max), Some(normal)), Some(normal));
        assert_eq!(window_to_write(None, Some(normal)), Some(normal));
    }

    #[test]
    fn first_window_is_electron_default_size() {
        // Electron 版 main/window.js 41 行の DEFAULT_SIZE（前は 1280×800 で、1366×768 の画面では下がはみ出した）
        assert_eq!(window_default(false), (1100., 720.));
    }

    #[test]
    fn reopened_window_is_at_least_the_minimum_size() {
        let rect = |w: f32, h: f32| WindowRect {
            x: 0.,
            y: 0.,
            w,
            h,
            maximized: false,
        };
        assert_eq!(rect(1234., 777.).size_to_open(), (1234., 777.));
        // 前の版（最小の大きさが無かった）で、狭く覚えた窓
        assert_eq!(rect(500., 400.).size_to_open(), WINDOW_MIN);
    }

    #[test]
    fn round_trip() {
        let s = UiState {
            zoom: 1.2,
            share_zoom: Some(1.7),
            show_sidebar: false,
            sidebar_yielded: true,
            sidebar_forced: true,
            show_panel: true,
            collapsed: vec!["V/a".into()],
            tags_closed: vec!["infra".into()],
            recent: vec!["V/x.md".into(), "V/y.md".into()],
            dark: Some(true),
            tabs: vec!["V/x.md".into()],
            right_tabs: vec!["V/y.md".into()],
            active_right: true,
            pane_ratio: Some(0.3),
            sidebar_width: Some(320.0),
            tag_pane_open: false,
            status_pane_open: false,
            favorites_open: false,
            pane_heights: PaneHeights {
                fav: Some(200.0),
                status: Some(70.0),
                tag: Some(120.0),
            },
            pinned: vec!["V/x.md".into()],
            locked: vec!["V/y.md".into()],
            recent_commands: vec!["保存".into()],
            favorites: Some(vec!["V/f.md".into()]),
            var_values: BTreeMap::from([("host".into(), "srv1".into())]),
            drafts: vec![
                Draft {
                    file: Some("V/x.md".into()),
                    folder: "V".into(),
                    body: "書きかけ".into(),
                    base_updated_ms: Some(1700000000000.0),
                    title: None,
                    raw_frontmatter: None,
                    orphan: None,
                },
                Draft {
                    file: None,
                    folder: "V/新規".into(),
                    body: "新しいメモ".into(),
                    base_updated_ms: None,
                    title: Some("議事録 2026-01-15".into()),
                    raw_frontmatter: Some("tags: [会議]".into()),
                    orphan: None,
                },
                // 元のファイルが見つからず、新しいメモとして戻した下書き（元のパスと基準の更新日時を持ち越す）
                Draft {
                    file: None,
                    folder: "V".into(),
                    body: "消えたメモの追記".into(),
                    base_updated_ms: Some(1700000000500.0),
                    title: Some("消えたメモ".into()),
                    raw_frontmatter: None,
                    orphan: Some("V/消えたメモ.md".into()),
                },
            ],
            roots: Some(vec![("Notes".into(), PathBuf::from(r"C:\a\Notes"))]),
            sort_key: "updated".into(),
            hidden_folders: vec!["V/秘密".into()],
            prefs: Some(serde_json::from_str(r#"{"lineNumbers":true,"theme":"sepia"}"#).unwrap()),
            window: Some(WindowRect {
                x: 10.0,
                y: 20.0,
                w: 1000.0,
                h: 700.0,
                maximized: true,
            }),
        };
        let back = UiState::from_json(&s.to_json());
        assert!((back.zoom - 1.2).abs() < 1e-6);
        // 共有モード中の倍率も覚える（zoom.js の ui.shareZoom）
        assert_eq!(back.share_zoom, Some(1.7));
        assert_eq!(UiState::from_json("{}").share_zoom, None);
        assert_eq!(back.collapsed, s.collapsed);
        assert_eq!(back.recent, s.recent);
        assert!(!back.show_sidebar);
        // 狭い窓の分割で畳んでいた・畳んだまま見せていた（再起動の前後で見えている物を同じにする）
        assert!(back.sidebar_yielded && back.sidebar_forced);
        let d = UiState::from_json("{}");
        assert!(!d.sidebar_yielded && !d.sidebar_forced);
        assert_eq!(back.dark, Some(true));
        assert_eq!(back.tabs, s.tabs);
        assert_eq!(back.right_tabs, s.right_tabs);
        assert!(back.active_right);
        assert_eq!(back.pane_ratio, Some(0.3));
        assert!(!back.tag_pane_open);
        assert_eq!(back.pane_heights, s.pane_heights);
        assert_eq!(back.pinned, s.pinned);
        assert_eq!(back.locked, s.locked);
        assert_eq!(back.recent_commands, s.recent_commands);
        assert_eq!(back.window, s.window);
        assert_eq!(back.favorites, s.favorites);
        assert_eq!(back.var_values, s.var_values);
        assert_eq!(back.drafts, s.drafts);
        assert_eq!(back.roots, s.roots);
        assert_eq!(back.prefs, s.prefs);
        assert_eq!(back.sort_key, "updated");
        assert_eq!(back.hidden_folders, s.hidden_folders);
        // まだ選んでいなければ None
        assert_eq!(UiState::from_json("{}").roots, None);
        // 小さすぎる大きさは使わない
        let tiny = UiState::from_json(r#"{"window":{"x":0,"y":0,"w":10,"h":10}}"#);
        assert_eq!(tiny.window, None);
        assert_eq!(
            UiState::from_json(r#"{"paneRatio":0.01}"#).pane_ratio,
            Some(0.2)
        );
        assert_eq!(UiState::from_json("{}").pane_ratio, None);
    }

    /// ステータスの欄の高さも、タグの欄と同じ sidePaneHeights に書く（Electron 版 list.js 979 行の PANE_BODY の status）。
    /// 片方だけ決めたときは、その欄だけを書く
    #[test]
    fn status_pane_height_round_trips_beside_tag() {
        let s = UiState {
            pane_heights: PaneHeights {
                status: Some(90.0),
                ..PaneHeights::default()
            },
            ..UiState::default()
        };
        let back = UiState::from_json(&s.to_json());
        assert_eq!(back.pane_heights.status, Some(90.0));
        assert_eq!(back.pane_heights.tag, None);
        let both = UiState {
            pane_heights: PaneHeights {
                status: Some(90.0),
                tag: Some(120.0),
                ..PaneHeights::default()
            },
            ..UiState::default()
        };
        let json = both.to_json();
        assert!(json.contains(r#""status":90.0"#), "{json}");
        assert!(json.contains(r#""tag":120.0"#), "{json}");
        assert_eq!(
            UiState::from_json(r#"{"sidePaneHeights":{"status":-1}}"#)
                .pane_heights
                .status,
            None
        );
    }

    #[test]
    fn tag_pane_defaults_and_bad_values() {
        let d = UiState::from_json("{}");
        assert!(d.tag_pane_open);
        assert_eq!(d.pane_heights, PaneHeights::default());
        // 真偽値でなければ開いたまま
        assert!(UiState::from_json(r#"{"tagPaneOpen":"no"}"#).tag_pane_open);
        // 0 以下・数でない高さは使わない
        for bad in [
            r#"{"sidePaneHeights":{"tag":0}}"#,
            r#"{"sidePaneHeights":{"tag":-5}}"#,
            r#"{"sidePaneHeights":{"tag":"x"}}"#,
            r#"{"sidePaneHeights":7}"#,
        ] {
            assert_eq!(UiState::from_json(bad).pane_heights.tag, None, "{bad}");
        }
        // お気に入り・ステータスの高さも読み（Electron 版の sidePaneHeights.fav・status）、決めた欄だけを書く
        let s = UiState::from_json(r#"{"sidePaneHeights":{"fav":181,"status":70,"tag":"x"}}"#);
        assert_eq!(
            s.pane_heights,
            PaneHeights {
                fav: Some(181.0),
                status: Some(70.0),
                tag: None
            }
        );
        assert!(
            s.to_json()
                .contains(r#""sidePaneHeights":{"fav":181.0,"status":70.0}"#)
        );
        // 高さを変えていなければ書かない（null）
        assert!(
            UiState::default()
                .to_json()
                .contains(r#""sidePaneHeights":null"#)
        );
    }

    /// 元のファイルが見つからない下書きは、Electron 版と同じく file を null にし、元のパスと基準を orphan に書く
    /// （drafts.js 17・58 行。終了をはさんでも元のパスを失わず、次の起動で元のファイルを探せるように）
    #[test]
    fn orphan_draft_keeps_origin_in_electron_shape() {
        let d = Draft {
            file: None,
            folder: "V".into(),
            body: "追記".into(),
            base_updated_ms: Some(5.0),
            title: Some("消えた".into()),
            raw_frontmatter: None,
            orphan: Some("V/消えた.md".into()),
        };
        let v = d.to_json();
        assert_eq!(v["file"], Value::Null);
        assert_eq!(v["baseUpdated"], Value::Null);
        assert_eq!(
            v["orphan"],
            json!({ "file": "V/消えた.md", "baseUpdated": 5.0 })
        );
        // Electron 版が書いた下書きも、同じに読む
        assert_eq!(Draft::from_json(&v), Some(d));
        assert_eq!(
            Draft::from_json(&json!({ "file": "V/a.md", "body": "x" })).map(|d| d.orphan),
            Some(None)
        );
    }

    /// サイドバーの幅は Electron 版と同じ sidebarWidth に書く。変えていなければ null、壊れた値は使わない
    #[test]
    fn sidebar_width_uses_electron_key() {
        let s = UiState::from_json(r#"{"sidebarWidth": 333.5}"#);
        assert_eq!(s.sidebar_width, Some(333.5));
        assert!(s.to_json().contains(r#""sidebarWidth":333.5"#));
        assert!(
            UiState::default()
                .to_json()
                .contains(r#""sidebarWidth":null"#)
        );
        for bad in [
            r#"{"sidebarWidth":0}"#,
            r#"{"sidebarWidth":-1}"#,
            r#"{"sidebarWidth":"x"}"#,
        ] {
            assert_eq!(UiState::from_json(bad).sidebar_width, None, "{bad}");
        }
    }

    #[test]
    fn broken_or_partial_json_uses_defaults() {
        assert_eq!(UiState::from_json("壊れた"), UiState::default());
        let s = UiState::from_json(r#"{"zoom": 9, "recent": ["a", 1]}"#);
        assert!((s.zoom - 2.0).abs() < 1e-6); // 範囲に収める
        assert_eq!(s.recent, ["a"]);
        assert!(!s.show_panel);
    }

    /// メモ帳などで直すと先頭に BOM が付く。Electron 版（store.js 11 行）と同じく除いて読む
    #[test]
    fn bom_is_ignored() {
        let s = UiState::from_json("\u{FEFF}{\"recent\":[\"V/a.md\"]}");
        assert_eq!(s.recent, ["V/a.md"]);
    }

    /// 読めないファイルは、既定で始める前に別の名前で残す（次の保存で上書きして消さない）
    #[test]
    fn broken_file_is_kept_aside() {
        let dir = std::env::temp_dir().join(format!("jade-gpui-ui-broken-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("ui-state.json");
        let kept = |dir: &Path| -> Vec<Vec<u8>> {
            let mut v: Vec<_> = std::fs::read_dir(dir)
                .unwrap()
                .filter_map(|e| e.ok())
                .filter(|e| {
                    e.file_name()
                        .to_string_lossy()
                        .starts_with("ui-state.json.broken-")
                })
                .map(|e| std::fs::read(e.path()).unwrap())
                .collect();
            v.sort();
            v
        };
        // 壊れた JSON
        std::fs::write(&path, "{\"recent\": [壊れた").unwrap();
        assert_eq!(UiState::load(&path), UiState::default());
        assert_eq!(
            kept(&dir),
            [b"{\"recent\": [\xE5\xA3\x8A\xE3\x82\x8C\xE3\x81\x9F".to_vec()]
        );
        // UTF-8 でない
        std::fs::write(&path, [0xFF, 0xFE, b'{']).unwrap();
        assert_eq!(UiState::load(&path), UiState::default());
        assert_eq!(kept(&dir).len(), 2, "2 つ目も残し、1 つ目を上書きしない");
        // 無いファイルは、残すものが無い
        std::fs::remove_file(&path).ok();
        assert_eq!(UiState::load(&path), UiState::default());
        assert_eq!(kept(&dir).len(), 2);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn save_and_load() {
        let dir = std::env::temp_dir().join(format!("jade-gpui-ui-{}", std::process::id()));
        let path = dir.join("ui-state.json");
        let s = UiState {
            recent: vec!["V/m.md".into()],
            ..UiState::default()
        };
        s.save(&path).unwrap();
        assert_eq!(UiState::load(&path), s);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(UiState::load(&path), UiState::default());
    }

    #[test]
    fn 裏で続けて書くと最後の状態が残る() {
        // 画面の状態は裏のスレッドで書く（R162）。続けて頼んでも、待った後のファイルは最後に頼んだ物
        let tmp = tempfile::Builder::new()
            .prefix("jade-gpui-ui-bg-")
            .tempdir()
            .unwrap();
        let dir = tmp.path().to_path_buf();
        let path = dir.join("ui-state.json");
        // 裏のスレッドが書く前に止まっている間に、頼みを重ねて終える並びを、毎回起こす（遅れが無いと、運のよいときだけ起きた）
        jade_core::slow_io::set_ui_state_delay_range_ms(200, 200);
        for i in 0..20 {
            UiState {
                recent: vec![format!("V/{i}.md")],
                ..UiState::default()
            }
            .save_later(&path);
        }
        write_now_for_exit();
        assert_eq!(UiState::load(&path).recent, vec!["V/19.md".to_string()]);
        // write_now_for_exit は、頼んだ最後の物を自分で書いて戻る。裏のスレッドが前の物を書いている途中だと、フォルダーを
        // 消した後に、そのスレッドが create_dir_all で作り直して、一時フォルダーに残った（2026-12-06 に関門の検査が見つけた）。
        // 裏のスレッドが手を空けるのを待ってから、消す
        wait_until_idle();
        jade_core::slow_io::set_ui_state_delay_range_ms(0, 0);
    }

    /// 裏のスレッドが、待っている物も書いている物も無くなるまで待つ（テストの後始末の前に呼ぶ）
    fn wait_until_idle() {
        let end = std::time::Instant::now() + std::time::Duration::from_secs(30);
        let mut p = pending();
        while p.latest.is_some() || p.writing.is_some() {
            assert!(
                std::time::Instant::now() < end,
                "裏のスレッドが手を空けませんでした"
            );
            p = PENDING
                .1
                .wait_timeout(p, std::time::Duration::from_millis(100))
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .0;
        }
    }
}
