//! 画面全体: 左に検索と一覧、中央にメモ、右にバックリンクとリンク、下に状態。

mod ai_guide;
mod ask;
mod box_ops;
mod busy;
mod choices;
mod color_box;
mod ctx_menu;
mod dialog_box;
mod drafts;
pub(crate) mod e2e;
mod export_ops;
mod ext_chips;
mod files;
mod first_load;
mod focus;
mod folder_ops;
pub(crate) mod help;
mod history;
mod home;
mod import;
mod import_apply;
mod info_panel;
mod loading;
mod menus;
mod modal;
mod move_memo;
mod notice;
mod open;
mod panes;
mod quick;
mod quit;
mod reach;
mod rename;
mod render;
mod resident;
mod roots_edit;
mod select_keys;
mod settings;
mod share;
mod side_panes;
mod sidebar;
mod tab_prune;
mod tag_field;
mod template_menu;
mod titlebar;
/// 一番上の段の高さ（アプリの外の部品が、段の下に置くため。editor/lightbox.rs）
pub(crate) use titlebar::TOP_H;
mod undo;
mod update;
mod view_state;
mod write_jobs;
mod write_wait;

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, Context, DispatchPhase, Entity, FocusHandle, Focusable, FontWeight,
    KeyBinding, ListState, MouseButton, NavigationDirection, Pixels, Point, ScrollStrategy,
    ScrollWheelEvent, SharedString, Subscription, UniformListScrollHandle, Window, actions,
    anchored, canvas, deferred, div, list, prelude::*, px, uniform_list,
};
use jade_core::links::WikiTarget;
use jade_core::{IgnoreMatcher, Query, ScanCache, ScanError, Status, TagNode, Vault};

use crate::doc::SpanKind;
use crate::editor::{Editor, EditorEvent, EditorInit};
use crate::icons::{Icon, icon};
use crate::memo_ref::MemoRef;
use crate::quick_open;
use crate::roots::Root;
use crate::text_input::{InputEvent, TextInput};
use crate::tree::{self, TreeRow};
use crate::watch::{self, RootWatcher};
use crate::{shape, style, theme};

actions!(
    jade,
    [
        FocusSearch,
        SelectNext,
        SelectPrev,
        NewMemo,
        OpenQuick,
        CloseQuick,
        ZoomIn,
        ZoomOut,
        ZoomReset,
        ToggleSidebar,
        TogglePanel,
        NavBack,
        NavForward,
        CloseTab,
        NextTab,
        PrevTab,
        Tab1,
        Tab2,
        Tab3,
        Tab4,
        Tab5,
        Tab6,
        Tab7,
        Tab8,
        TabLast,
        ToggleLock,
        OpenPalette,
        SplitRight,
        PaneLeft,
        PaneRight,
        CloseHistory,
        CancelTagAdd,
        OpenSettings,
        CloseSettings,
        SettingsTabNext,
        SettingsTabPrev,
        CloseSelect,
        OpenHelp,
        ToggleShare,
        FindInMemo,
        ReplaceInMemo,
        SaveMemo
    ]
);

/// アプリ全体のキー割り当て
pub fn bind_keys(cx: &mut App) {
    cx.bind_keys(key_bindings());
}

/// アプリ全体のキー割り当ての一覧（共有モード中に止めるキーのテストも、これを使う）
fn key_bindings() -> Vec<KeyBinding> {
    vec![
        KeyBinding::new("ctrl-shift-f", FocusSearch, None),
        KeyBinding::new("ctrl-k", FocusSearch, None),
        // 本文の外（サイドバーの検索欄・一覧・タグの入力欄）にフォーカスがあっても、開いているメモに効かせる
        // （Electron 版の app.js。本文の中では、編集欄の同じキーの割り当てが先に効く）
        KeyBinding::new("ctrl-f", FindInMemo, None),
        KeyBinding::new("ctrl-h", ReplaceInMemo, None),
        KeyBinding::new("ctrl-s", SaveMemo, None),
        KeyBinding::new("ctrl-n", NewMemo, None),
        KeyBinding::new("ctrl-p", OpenQuick, None),
        KeyBinding::new("ctrl-shift-p", OpenPalette, None),
        // 画面の分割（Electron 版と同じキー）
        KeyBinding::new("ctrl-\\", SplitRight, None),
        KeyBinding::new("ctrl-alt-left", PaneLeft, None),
        KeyBinding::new("ctrl-alt-right", PaneRight, None),
        KeyBinding::new("escape", CloseHistory, Some("HistoryBox")),
        // 設定画面（Electron 版と同じ Ctrl+,）。入力欄の中の Esc も、入力欄を消さずに設定画面を閉じる
        KeyBinding::new("ctrl-,", OpenSettings, None),
        // ヘルプ（Electron 版と同じ F1）
        KeyBinding::new("f1", OpenHelp, None),
        // 共有モード（Electron 版と同じ F5。PowerPoint のスライドショーと同じキー）
        KeyBinding::new("f5", ToggleShare, None),
        KeyBinding::new("escape", CloseSettings, Some("SettingsBox")),
        // 設定の画面の中は、Tab・Shift+Tab で欄から欄へ移る（Electron 版のフォーカスの順。app/settings.rs の TabStops）
        KeyBinding::new("tab", SettingsTabNext, Some("SettingsBox")),
        KeyBinding::new("shift-tab", SettingsTabPrev, Some("SettingsBox")),
        KeyBinding::new("escape", CloseSettings, Some("SettingsBox > TextInput")),
        // 設定の選択欄では、Esc は開いた一覧を閉じる（閉じていれば設定を閉じる。app/settings.rs の render_select）
        KeyBinding::new("escape", CloseSelect, Some("SettingsSelect")),
        // 本文の拡大・縮小（Electron 版と同じキー）
        KeyBinding::new("ctrl-;", ZoomIn, None),
        KeyBinding::new("ctrl-=", ZoomIn, None),
        // 「+」のキー（日本語配列の Ctrl+Shift+;、英語配列の Ctrl+Shift+=。Electron 版の zoom.js 53〜55 行）。
        // GPUI は Shift と記号のキーを Shift を外した「Shift 後の文字」で受ける
        KeyBinding::new("ctrl-+", ZoomIn, None),
        KeyBinding::new("ctrl--", ZoomOut, None),
        KeyBinding::new("ctrl-0", ZoomReset, None),
        KeyBinding::new("ctrl-shift-b", ToggleSidebar, None),
        KeyBinding::new("ctrl-shift-o", TogglePanel, None),
        KeyBinding::new("alt-left", NavBack, None),
        KeyBinding::new("alt-right", NavForward, None),
        // タブ（Electron 版と同じキー）
        KeyBinding::new("ctrl-w", CloseTab, None),
        KeyBinding::new("ctrl-tab", NextTab, None),
        KeyBinding::new("ctrl-pagedown", NextTab, None),
        KeyBinding::new("ctrl-shift-tab", PrevTab, None),
        KeyBinding::new("ctrl-pageup", PrevTab, None),
        KeyBinding::new("ctrl-1", Tab1, None),
        KeyBinding::new("ctrl-2", Tab2, None),
        KeyBinding::new("ctrl-3", Tab3, None),
        KeyBinding::new("ctrl-4", Tab4, None),
        KeyBinding::new("ctrl-5", Tab5, None),
        KeyBinding::new("ctrl-6", Tab6, None),
        KeyBinding::new("ctrl-7", Tab7, None),
        KeyBinding::new("ctrl-8", Tab8, None),
        KeyBinding::new("ctrl-9", TabLast, None),
        // このタブを閲覧専用にする・編集できるようにする（Electron 版と同じキー）
        KeyBinding::new("ctrl-shift-e", ToggleLock, None),
        // Ctrl+P の欄では Esc で閉じる（入力欄の「消す」より後に登録して、こちらを優先させる）
        KeyBinding::new("escape", CloseQuick, Some("QuickOpen > TextInput")),
        // タイトルの下のタグ欄の「+ タグ」の入力欄では、Esc でやめる
        KeyBinding::new("escape", CancelTagAdd, Some("TagAdd > TextInput")),
        // 検索欄で上下キーを押すと、一覧の選択を動かす
        KeyBinding::new("down", SelectNext, Some("TextInput")),
        KeyBinding::new("up", SelectPrev, Some("TextInput")),
    ]
}

/// 読み込みの状態
enum Load {
    Loading,
    Ready,
    Failed(String),
}

/// バックグラウンドで読み込んだ結果
struct Loaded {
    vault: Vault,
    errors: Vec<ScanError>,
    elapsed: Duration,
    /// 読み始めた時刻（これより後に保存した編集欄には、この中身を当てない。outdated::read_before_save）
    started: Instant,
    /// 次の読み直しで使う、ルートごとの前回の結果
    caches: Vec<ScanCache>,
    /// 実際に読んだファイルの数
    reread: usize,
    /// フォルダの仮想パス（空のフォルダも含む。ツリーに出す）
    dirs: Vec<String>,
    /// メモ以外でツリーに出すファイル（設定の「ツリーに出す拡張子」のもの）
    files: Vec<jade_core::FileEntry>,
    /// ツリーに出していないファイルの拡張子ごとの件数（全ルートの合計。設定の「ツリーに出す拡張子」の候補）
    ext_counts: std::collections::BTreeMap<String, usize>,
    /// 起動の 1 段目（キャッシュだけで作った一覧。first_load.rs）か。続けてフォルダを読み直す
    from_cache: bool,
}

/// ルートを読む。`caches` は前回の結果（ルートと同じ順。初回は空）で、変わっていないファイルは読まない。
/// 前回の結果が無いルートは、前の起動で残したキャッシュ（scan_cache.rs）を使う。
/// `progress` には見つけたメモの数を足していく（読み込み中の件数の表示）
fn load_all(roots: &[Root], caches: Vec<ScanCache>, progress: &AtomicUsize) -> Loaded {
    // ツリーに出す拡張子（メモ以外のファイル）は、設定から読む（読み直すたびに読む）
    let exts = jade_core::parse_exts(&crate::prefs::tree_exts());
    load_roots(roots, caches, &exts, progress, |dir| {
        reach::probe(dir, reach::PROBE_TIMEOUT)
    })
}

/// load_all の中身。`exts` はツリーに出す拡張子、`reachable` はルートに届くか（届かなければ理由）
fn load_roots(
    roots: &[Root],
    caches: Vec<ScanCache>,
    exts: &[String],
    progress: &AtomicUsize,
    reachable: impl Fn(&Path) -> Result<(), String>,
) -> Loaded {
    let started = Instant::now();
    // 「除外するもの」は、設定から読む（読み直すたびに読む）
    let mut files = Vec::new();
    let mut ext_counts = std::collections::BTreeMap::<String, usize>::new();
    let ignore = crate::prefs::ignore_text()
        .map_or_else(IgnoreMatcher::default, |t| IgnoreMatcher::from_text(&t));
    let mut memos = Vec::new();
    let mut errors = Vec::new();
    let mut next = Vec::new();
    let mut reread = 0;
    let mut dirs = Vec::new();
    let mut caches = caches.into_iter();
    for root in roots {
        let prev = caches
            .next()
            .unwrap_or_else(|| crate::scan_cache::load(root));
        // 届かないルート（切断されたネットワークドライブ・回線の切れた Box Drive など）は読まず、前の読み込み（キャッシュ）の
        // 中身をそのまま残す。メモを「消えた」と扱わない（タブを外さない・ファイルが消えた知らせを出さない）。
        // ルートを読めなかったエラーにして、「「名前」を読み込めませんでした: 理由」と知らせる（新しく届かなくなったときだけ）
        if let Err(why) = reachable(&root.dir) {
            let kept: Vec<jade_core::Memo> = prev.entries().map(|(_, _, m)| m.clone()).collect();
            // メモ以外のファイル（画像など）も、前の読み込みのものを残す（ツリーに出し、画像のタブを外さない）
            let kept_files = first_load::cached_files([&prev], exts);
            dirs.extend(first_load::dirs_of_memos(
                kept.iter()
                    .map(|m| m.folder.as_str())
                    .chain(kept_files.iter().map(|f| f.folder.as_str())),
            ));
            memos.extend(kept);
            files.extend(kept_files);
            errors.push(ScanError {
                path: root.dir.clone(),
                message: format!("フォルダを読めませんでした: {why}"),
            });
            next.push(prev);
            continue;
        }
        let (r, cache) =
            jade_core::scan_root_progress(&root.dir, &root.name, &ignore, &prev, exts, progress);
        reread += r.reread;
        memos.extend(r.memos);
        errors.extend(r.errors);
        dirs.extend(r.dirs);
        files.extend(r.files);
        for (ext, n) in r.ext_counts {
            *ext_counts.entry(ext).or_default() += n;
        }
        next.push(cache);
    }
    Loaded {
        vault: Vault::new(memos),
        errors,
        elapsed: started.elapsed(),
        started,
        caches: next,
        reread,
        dirs,
        files,
        ext_counts,
        from_cache: false,
    }
}

/// 描いた画像の書き換わりの見比べの、今の様子
#[derive(Clone, Copy, PartialEq, Eq)]
enum ImageCheck {
    Idle,
    Running,
    /// 走っている間に、また読み直しがあった（終わったら、もう 1 回走る）
    Again,
}

/// フォルダの変更を確かめる間隔（変更があれば、この間隔でまとめて読み直す）
const RESCAN_INTERVAL: Duration = Duration::from_millis(400);
/// 監視を始められなかったルートを始め直す間隔（Electron 版の main/vault.js 450 行の WATCH_RETRY）
const WATCH_RETRY: Duration = Duration::from_secs(5);
/// 読み込み中の件数を描き直す間隔
const PROGRESS_INTERVAL: Duration = Duration::from_millis(250);
/// 読み直してから、読み込みのキャッシュをファイルに書くまでの間（Electron 版と同じ 3 秒）
const CACHE_SAVE_DELAY: Duration = Duration::from_secs(3);

/// メモを開いたときに、どこを見せるか
enum Jump {
    /// 前に開いていた位置のまま（初めてなら先頭）
    Keep,
    Top,
    /// 本文の位置（バイト）を含む行
    Offset(usize),
    /// 見出し（大文字・小文字は区別しない）
    Heading(String),
    /// 戻る・進むの行き先（カーソルがその位置のままなら、スクロールも前のまま）
    Restore(usize),
}

struct BacklinkRow {
    source: MemoRef,
    title: String,
    snippet: String,
    line_start: usize,
}

struct LinkRow {
    label: String,
    target: Option<MemoRef>,
}

/// 開いているメモ
struct OpenDoc {
    /// Vault の中のメモ（まだファイルの無い新しいメモ・画像・ヘルプは None）。番号は読み直しで変わるので、使うたびに引き直す
    memo: Option<MemoRef>,
    editor: Entity<Editor>,
    backlinks: Vec<BacklinkRow>,
    links: Vec<LinkRow>,
}

/// 分割したときの、操作中でない方のペイン（操作するペインを替えると、本体の doc・tabs と入れ替える）
struct Pane {
    doc: Option<OpenDoc>,
    tabs: crate::tabs::Tabs<Entity<Editor>>,
}

/// 開いたことのあるメモの編集欄（未保存の変更を、別のメモへ移っても残すため）
struct OpenEditor {
    editor: Entity<Editor>,
    _subscription: Subscription,
}

pub struct JadeApp {
    focus_handle: FocusHandle,
    search: Entity<TextInput>,
    roots: Vec<Root>,
    load: Load,
    vault: Option<Rc<Vault>>,
    scan_errors: Vec<ScanError>,
    /// 読み込み・監視の問題のお知らせを閉じたときの文（同じ問題の間は出さない）
    hidden_problems: Option<String>,
    /// 検索に一致したメモの番号（一覧の並び）
    results: Rc<Vec<usize>>,
    /// 検索している間の一覧の行（一致したメモと、そのフォルダ。list.js の buildRows）
    search_rows: Rc<Vec<TreeRow>>,
    query_errors: Vec<jade_core::search::QueryError>,
    /// 一覧で選んでいる位置（results の添字）
    cursor: usize,
    list_scroll: UniformListScrollHandle,
    /// タブの帯の横のスクロール（左・右のペイン）と、見える所に欠けずに入ったのを確かめた選んだタブ（選んだタブが変わったときだけ流す。
    ///   R161。確かめるのは帯の配置が決まった後の measure なので、描く所と分け持つ）
    tab_strip_scroll: [gpui::ScrollHandle; 2],
    tab_revealed: [std::rc::Rc<std::cell::Cell<Option<gpui::EntityId>>>; 2],
    /// 検索中の結果の一覧（メモごとに高さが違うので uniform_list ではなく list を使う）
    result_list: ListState,
    doc: Option<OpenDoc>,
    /// 一時的なお知らせ（リンク先が無いなど）
    notice: Option<String>,
    /// お知らせが消えるまでの時間（app/notice.rs）
    notice_clock: notice::NoticeClock,
    /// トレイとホットキー（作れなければ None。持ち主はここだけ）
    resident: Option<crate::resident::Resident>,
    /// ルートごとの前回の読み込み結果（読み直しで、変わっていないファイルを読まないため）
    caches: Vec<ScanCache>,
    /// メモ以外でツリーに出すファイル（画像はタブで開き、それ以外は既定のアプリで開く）
    files: Rc<Vec<jade_core::FileEntry>>,
    /// フォルダにあって、ツリーに出していない拡張子の件数（設定の候補の札。ext_chips.rs）
    ext_counts: Rc<std::collections::BTreeMap<String, usize>>,
    /// 処理中の箱（取込の読み込み・フォルダの書き出しの間。busy.rs）
    busy: Option<busy::Busy>,
    /// 裏でメモを書いている処理の数と、書いている途中に求められた終わり（quit.rs）
    quit_gate: quit::QuitGate,
    /// 始めた読み直しの数と、終わった読み直しの番号（書き終えた箱を読み直しまで出すため。busy.rs）
    load_seq: u64,
    load_done: u64,
    /// 直近の読み直しで実際に読んだファイルの数（変わっていないファイルは読まない。E2E の状態）
    last_reread: usize,
    /// フォルダの右クリックの「再読み込み」の知らせ（この番号以上の読み直しが終わったら出す。フォルダの名前。loading.rs）
    reload_notice: Option<(u64, String)>,
    /// 書いている途中に求められた終わり（書き終えてから行う。quit.rs）
    pending_quit: Option<quit::QuitAction>,
    /// 書けなかったメモの知らせ（次に描くときに確認の窓で出す。write_jobs.rs）
    pending_report: Option<String>,
    /// 読み込み中に見つけたメモの数（読み込み中の件数の表示）
    load_progress: Arc<AtomicUsize>,
    /// 読み込みのキャッシュをファイルに書く予約の番号（続けて読み直したら、前の予約は捨てる）
    cache_save_seq: u64,
    /// 読み込みのキャッシュを書く予約があり、まだ書いていないか（終わるときに書き出す。flush_cache_save）
    cache_save_pending: bool,
    watcher: Option<RootWatcher>,
    /// 描いた画像の書き換わりの見比べ（loading.rs の refresh_images。重ねて走らせない）
    image_check: ImageCheck,
    /// 読み直しの最中か。最中に変更があれば、終わってからもう一度読み直す
    reloading: bool,
    reload_again: bool,
    /// フォルダの仮想パス（空のフォルダも含む）
    dirs: Vec<String>,
    /// 閉じているフォルダ（仮想パス）
    collapsed: HashSet<String>,
    /// 検索していないときに一覧に出すツリーの行（検索中は空）
    tree_rows: Rc<Vec<TreeRow>>,
    /// 今の検索の条件（一覧に、一致した行を出すのに使う）
    query: Rc<Query>,
    /// サイドバーの下のタグ欄・ステータス欄
    tag_tree: Rc<Vec<TagNode>>,
    /// 情報パネルの「すべてのタグ」（タグ, (付いたメモの数, 使った数)）。読み込みのときに作り、描くたびには数えない
    all_tags: Rc<Vec<choices::TagCount>>,
    status_counts: Vec<(Status, usize)>,
    /// タグ欄で子を閉じているタグ（小文字の `親/子`）
    tags_closed: HashSet<String>,
    tag_pane_open: bool,
    /// サイドバーの欄の中身の高さ（仕切りをドラッグして変えたものだけ。Electron 版の sidePaneHeights）
    pane_heights: crate::ui_state::PaneHeights,
    /// ドラッグ中の欄の仕切り（押したときの高さ。side_panes.rs）
    pane_drag: Option<side_panes::PaneDrag>,
    /// 前の描画で測った欄の中身とツリーの高さ（仕切りを押したときに使う）
    pane_sizes: Rc<side_panes::PaneSizes>,
    /// エクスプローラーのファイルを重ねているお気に入りの行（その行の番号, 取り込み先のフォルダ）。
    /// 取り込み先のフォルダの行がツリーに描かれていれば、その行に印を付ける（importer.js 162〜165 行）
    fav_drop: Option<(usize, String)>,
    /// ツリーで前の描画に描いた行の範囲（uniform_list は見えている行しか描かない。[始め, 終わり)）
    tree_drawn: Rc<std::cell::Cell<(usize, usize)>>,
    status_pane_open: bool,
    /// 開いたことのあるメモの編集欄（仮想パス → 編集欄。保存前の新しいメモは仮の名前）
    editors: HashMap<String, OpenEditor>,
    /// 新しいメモを作った回数（仮の名前に使う）
    new_count: usize,
    /// Ctrl+P の欄（開いているときだけ）
    quick: Option<QuickOpen>,
    /// 最近開いたメモ（仮想パス。新しい順）
    recent: Vec<String>,
    /// 次の描画で、開いているメモの編集欄にフォーカスを移す（ウィンドウを持たない処理から頼む）
    focus_doc: bool,
    /// 本文の倍率（1.0 が 100%。すべての編集欄に同じ倍率を使う）。共有モード中は share_zoom を使う（cur_zoom）
    zoom: f32,
    /// 共有モード中の本文の倍率（None なら既定の 150%。zoom.js 15〜18 行）
    share_zoom: Option<f32>,
    /// サイドバー・右の情報パネルを出しているか
    show_sidebar: bool,
    /// 窓が狭くて分割しているので、サイドバーを描く上で先に畳んでいるか（設定の開閉は変えない。sidebar.rs の sidebar_yields）
    side_yield: bool,
    /// 畳んでいる間に、トグルなどで開いたか（広げる・分割を閉じると外す）
    side_force: bool,
    /// 前のコマで分割していたか（分割を閉じた＝2 つのペインが 1 つになったときに、side_yield・side_force を外す）
    was_split: bool,
    show_panel: bool,
    /// 画面の状態を記憶するファイル（%APPDATA% が無ければ記憶しない）
    ui_path: Option<PathBuf>,
    /// 戻る・進むの履歴
    nav: crate::nav::NavHistory,
    /// 戻る・進むでメモを開いている最中（その間は履歴に足さない）
    navigating: bool,
    /// 一覧のメモの右クリックのメニュー（出した位置, メモ）
    memo_menu: Option<(Point<Pixels>, MemoRef)>,
    /// 「ファイルを移動」の移動先の一覧（出した位置, メモ）
    move_menu: Option<(Point<Pixels>, MemoRef)>,
    /// 「テンプレートから新規メモ…」の一覧（出した位置, 作るフォルダ）
    template_menu: Option<(Point<Pixels>, String)>,
    /// 取込の確認の画面（出しているときだけ）
    import: Option<import::ImportBox>,
    /// フォルダの行の右クリックのメニュー（出した位置, フォルダの仮想パス, ルートか）
    folder_menu: Option<(Point<Pixels>, String, bool)>,
    /// 一覧の何も無い所の右クリックのメニュー（出した位置。app/folder_ops.rs）
    blank_menu: Option<Point<Pixels>>,
    /// 一覧の中の名前の欄（新しいメモ・新しいフォルダ・フォルダの名前の変更。出しているときだけ）
    tree_input: Option<folder_ops::TreeInput>,
    /// 一覧の並び順（名前順・更新日時の新しい順）
    sort_key: tree::SortKey,
    /// 隠したフォルダ（仮想パス。中のメモ・下のフォルダごと一覧と検索に出さない）
    hidden_folders: Vec<String>,
    /// jade-gpui で選んだ開くフォルダ（ui-state.json に書く。まだ選んでいなければ None）
    ui_roots: Option<Vec<(String, PathBuf)>>,
    /// 引数でフォルダを渡して起動した（フォルダを変えても覚えない）
    roots_from_args: bool,
    /// 画面下の「元に戻す」で戻せる、直前の操作（削除・タグの名前の変更・ステータスの変更）
    /// お知らせは重ねて出すので、お知らせの文ごとに持つ（app/notice.rs）
    undo: Vec<undo::UndoBox>,
    /// お知らせに付けるボタン（そのお知らせの文と、ボタン）。「元に戻す」は undo の側。お知らせの文ごとに持つ
    notice_button: Vec<(String, notice::NoticeButton)>,
    /// 用意した新しい版と、手元に写したインストーラー（「今すぐ再起動」・パレットの「新しい版（…）に入れ替えて再起動」に使う）
    update_ready: Option<crate::self_update::PreparedUpdate>,
    /// 更新の確認が走っているか（走っている間は、次の確認を始めない。app/update.rs の UpdateCheck）
    update_check: update::UpdateCheck,
    /// 見つけたが自動では入れ替えられない新しい版（今の版, 新しい版）。設定の情報のページの更新の状態に出す
    update_manual: Option<(String, String)>,
    /// 開いたばかりのフォルダ（ルートの名前）。読み終えたら中のメモの数を知らせる（loading.rs の opened_root_notice）
    opened_root: Option<String>,
    /// Ctrl+ホイールでためた量（1 目盛り分で 1 段変える）
    wheel_acc: f32,
    /// 名前の変更の欄（開いているときだけ）
    rename: Option<RenameBox>,
    /// 開いている確認の画面（app/ask.rs）
    ask: Option<ask::Ask>,
    /// タイトルの下のタグ欄の「+ タグ」の入力欄（出しているときだけ）
    tag_add: Option<tag_field::TagAdd>,
    /// 開いているタブ（編集欄の並び）
    tabs: crate::tabs::Tabs<Entity<Editor>>,
    /// 分割しているときの、もう一方のペイン
    other: Option<Pane>,
    /// タブの右クリックのメニュー（出した位置, タブ）
    tab_menu: Option<(Point<Pixels>, Entity<Editor>)>,
    /// タイトルの下のタグの札の右クリックのメニュー（出した位置, タグ）
    tag_menu: Option<(Point<Pixels>, String)>,
    /// タイトルの下のステータスの札（「+ ステータス」）を押して出したメニュー（出す所と、メモの仮想パス）
    status_menu: Option<(Point<Pixels>, String)>,
    /// 最後の入力がマウス（押した）か。キーを押すと false（Chromium の :focus-visible の決め方。設定を開いたときの「閉じる」の印）
    pointer_last: bool,
    /// 処理中の箱の番号（始めるたびに増やすだけ。busy.rs の next_busy_seq）
    busy_seq: u64,
    /// 右クリックのメニューで、下の段を出している項目の位置（app/ctx_menu.rs）
    ctx_sub: Option<usize>,
    /// 右クリックのメニューの本体の枠と、下の段の枠（前に描いたもの。下の段を本体の横に出す・下の段を押したのを外と見ない。app/ctx_menu.rs）
    ctx_body: Rc<std::cell::Cell<gpui::Bounds<Pixels>>>,
    ctx_sub_box: Rc<std::cell::Cell<gpui::Bounds<Pixels>>>,
    /// 一覧のメモ以外のファイルの右クリックのメニュー（出した位置, ファイルの仮想パス。番号は読み直しで変わる）
    file_menu: Option<(Point<Pixels>, String)>,
    /// タブの帯の空き所・メモを開いていない画面の右クリックのメニュー（出した位置）
    pane_menu: Option<Point<Pixels>>,
    /// pane_menu を、狭い帯でたたんだ「…」から出したか（項目に閲覧専用を足す。menus.rs の more_entries）
    pane_more: bool,
    /// 「このメモの履歴」の画面（開いているときだけ）
    history: Option<HistoryBox>,
    /// 開いている設定画面
    settings: Option<settings::SettingsBox>,
    /// 操作中のペインが左か（分割していないときは true）
    active_left: bool,
    /// 起動して最初に読み込んだ後に、開き直すタブ（前回の記憶）。分割していたときは左のペインのタブ
    restore_tabs: Vec<String>,
    /// 分割していたときの、右のペインのタブと、右を操作していたか（前回の記憶）
    restore_right_tabs: Vec<String>,
    /// 前回のタブの開き直しを、起動の 2 段目まで待っているか（1 段目の控えだけの一覧では開き直せないタブがある。R107）
    restore_waiting: bool,
    restore_active_right: bool,
    /// 分割したときの左のペインの幅の割合（仕切りをドラッグして変えたときだけ。無ければ半分ずつ）
    pane_ratio: Option<f32>,
    /// サイドバーの幅（仕切りをドラッグして変えたときだけ。無ければ既定の幅。窓の幅に収めるのは sidebar.rs の side_width）
    side_w: Option<f32>,
    /// サイドバーの仕切りをドラッグしている間の、押したときのマウスの横の位置と幅（sidebar.rs）
    side_drag: Option<(f32, f32)>,
    /// 前回の未保存の下書き（最初の読み込みの後にタブとして戻すまで持つ）
    pending_drafts: Option<Vec<crate::ui_state::Draft>>,
    /// 置くフォルダが無く、次の起動まで持ち越す下書き
    carried_drafts: Vec<crate::ui_state::Draft>,
    /// 元のファイルが見つからず、新しいメモとして戻した下書き（読み直して見つかったら、元のメモに戻す。app/drafts.rs）
    orphan_drafts: Vec<drafts::Orphan>,
    /// 起動の 1 段目（前回の一覧の控え）で元のメモに結び付けて戻した下書きの編集欄。2 段目の読み直しで元のファイルが
    /// 無ければ、新しいメモにする（app/drafts.rs の orphan_unverified。Electron 版の drafts.js 92 行の unverified）
    unverified_drafts: Vec<Entity<Editor>>,
    draft_seq: u64,
    /// 下書きを戻している間（自動保存を予約しない）
    restoring_drafts: bool,
    restore_pinned: Vec<String>,
    /// 前回のタブを開き直したか（最初の読み込みが終わるまでは false。その間は前回のタブを書く）
    tabs_restored: bool,
    /// 「#」の見出しの候補（作ったときの Vault・共有モードの範囲と。app/quick.rs の all_heading_hits）
    heading_cache: Option<HeadingCache>,
    /// フォーカスのある所が無くなったら戻す仕組み（app/focus.rs）
    focus_lost: Option<Subscription>,
    /// 選択中のフォルダ（新しいメモ・フォルダを作る場所。Electron 版の state.focusFolder。focus_folder.rs）
    focus_folder: crate::focus_folder::FocusFolder,
    /// 一覧でメモ以外のファイルの行を押した（同じ押し下げで、一覧の何も無い所の側が選択を外さないため）
    pressed_file_row: bool,
    /// 一覧で押して選んだ、画像以外のファイル（仮想パス。ダブルクリックか「開く」で既定のアプリで開く。
    /// Electron 版の fileviewer/index.js 61 行の picked）。一覧のほかの所を押すと外す
    picked_file: Option<String>,
    /// 既定のアプリで開いている途中のファイル（仮想パス → 開けて、窓が裏に回るのを待っているか。一覧の行にくるくる回る印を出す。
    /// fileviewer/index.js 25 行の opening）
    opening: HashMap<String, bool>,
    /// この窓が前にあるか（rescan_on_activate が窓の active の知らせで書く）
    window_active: bool,
    /// 保存前のメモの「無題 N」の通し番号（最後に振った番号, 編集欄ごとの番号。描くときに振るので RefCell）
    untitled: std::cell::RefCell<(usize, HashMap<gpui::EntityId, usize>)>,
    /// 共有モードで閲覧専用にした編集欄（終えたら元に戻す）
    share_locked: Vec<Entity<Editor>>,
    /// 閲覧専用にしたメモ（仮想パス。編集欄を作るときに閲覧専用にする）
    locked_files: HashSet<String>,
    /// frontmatter をこのアプリが書いたときのファイルの更新日時（仮想パス → ms。一覧の読み直しの前に続けて変えるとき。meta_fresh）
    ///   値は（更新日時, 書いたときの load_seq）。書いた後に始めた読み直しが終わったら捨てる（busy.rs の reload_done）
    meta_written: HashMap<String, (f64, u64)>,
    /// このアプリが書いたファイル（仮想パス）。次の読み直しで、キャッシュの覚えを古いことにして必ず読む（loading.rs の mark_written_stale）
    reread_files: HashSet<String>,
    /// ウィンドウの位置と大きさ（動かした後と、閉じるときに記憶する）
    window_rect: Option<crate::ui_state::WindowRect>,
    /// 窓を動かした後の記憶の予約の番号（続けて動かしている間は、最後の予約だけが覚える。view_state.rs）
    window_save_seq: u64,
    /// お気に入り（仮想パス）。この版で変えるまでは Electron 版のお気に入りを見せる
    favorites: Vec<String>,
    favorites_chosen: bool,
    favorites_open: bool,
    /// 情報パネルで畳んだ節（"outline"・"backlinks"・"tags"・"links"。Electron 版の ui.infoFolded。覚えない）
    info_folded: HashSet<&'static str>,
    /// カーソルを当てている一覧の行の仮想パス（設定「フルパス」がオンのときだけ使う）
    side_hover: Option<String>,
    /// 次の読み直しの後に開くメモ（リンクから作ったメモなど）
    pending_open: Option<String>,
    /// 最近使ったコマンド（名前。新しい順。何も打たずにパレットを開くと先頭に出す）
    recent_commands: Vec<String>,
    /// 自動保存の間隔（Electron 版の設定でオンのときだけ）
    auto_save: Option<Duration>,
    /// 自動保存の予約の番号（入力が続いたら、前の予約は捨てる）
    autosave_seq: open::AutoSaveSeqs<gpui::EntityId>,
    /// 書き終えるのを待っている操作（仮想パスごと。名前の変更・移動・削除・タブを閉じる・ステータス。R162 の 3。write_wait.rs）
    idle_waiters: HashMap<String, Vec<futures::channel::oneshot::Sender<()>>>,
    /// ステータス・タグを裏で書いている途中のメモ（仮想パス。終わるまで、同じメモへの次の書き込み・保存を待たせる）
    meta_writing: HashSet<String>,
    /// 書き終えてから閉じるのを待っているタブ（2 回閉じるを頼まれても、閉じる・聞くのは 1 回）
    closing_after_save: HashSet<gpui::EntityId>,
    /// ごみ箱へ移している途中のメモ・フォルダ（仮想パス。画面のスレッドの外で移している間に、同じものをもう一度消さない。rename.rs の delete_memo・folder_ops.rs の delete_folder）
    deleting: HashSet<String>,
    /// 編集欄の [[ の補完の候補（見えるメモだけ。`choices::shown`）
    link_names: Rc<Vec<crate::editor::complete::LinkName>>,
    /// Vault 全体のタグと、付いたメモの数（タグの名前を変えるときの重なりの確かめ・Ctrl+P の名前の変更）
    tag_names: Rc<Vec<(String, usize)>>,
    /// 編集欄の # の補完の候補（見えるメモのタグと、付いたメモの数。`choices::shown`）
    tag_choices: Rc<Vec<(String, usize)>>,
    /// 見せてよいメモだけの Vault（情報パネルの「すべてのタグ」。`choices::shown`）
    shown_vault: Option<Rc<Vault>>,
    _subscription: Subscription,
}

/// 「このメモの履歴」の画面
struct HistoryBox {
    editor: Entity<Editor>,
    /// 版（保存した時刻のミリ秒, 本文（frontmatter を除く））。新しい順
    versions: Vec<(u64, String)>,
    cursor: usize,
    focus: FocusHandle,
    /// ほかのアプリでの更新との差分として出す（版は 1 つで、ファイルの最新の中身）
    outdated: bool,
    /// 選んだ版の差分（開いたときと、版を選び直したときに求める。history.rs の refresh_diff）
    rows: Vec<history::PaneRow>,
    /// 下の帯のボタンのうち、フォーカスのあるもの（0: 閉じる・1: この版に戻す）。開いたときは閉じる
    /// （Electron 版の showModal は、中の最初の押せる部品へフォーカスを移す。index.html 353 行）
    foot: usize,
}

/// 名前の変更の欄
struct RenameBox {
    input: Entity<TextInput>,
    /// タグの名前を変える確認の画面（タグの名前の変更のときだけ。そのとき file は使わない）
    tag: Option<rename::TagRename>,
    /// 名前を変えるメモ（仮想パス）
    file: String,
    /// 名前が使えないときの理由
    error: Option<String>,
    _subscription: Subscription,
}

/// 名前を変えた後に、[[旧い名前]] を書き換えるメモ 1 件
struct LinkRewrite {
    file: String,
    path: PathBuf,
    raw_frontmatter: Option<String>,
    body: String,
    updated_ms: f64,
    /// 書き換える前の中身（frontmatter, 本文）。計画を作った元（一覧か、追いついていなければディスク。R86）と同じもの。
    /// 元に戻すときは、これを書き戻す
    before: (Option<String>, String),
    /// 書き換える所の数（確認の文の「N か所」）
    count: usize,
}

/// 「#」の見出しの候補と、作ったときの Vault・共有モードの範囲
type HeadingCache = (Rc<Vault>, Option<String>, Rc<Vec<quick_open::HeadingHit>>);

/// Ctrl+P の欄
struct QuickOpen {
    input: Entity<TextInput>,
    /// 見出しの候補（`@`・`#` で始めたとき。そのとき items はこの添字）
    hits: Option<Rc<Vec<quick_open::HeadingHit>>>,
    /// 候補（メモの番号か、コマンドの添字。コマンドの添字は palette::pick で引く）
    items: Vec<usize>,
    /// コマンドパレットの、語を打ったときだけ出す候補（テンプレートごと・タグごと）
    subs: Vec<crate::palette::Sub>,
    /// items の先頭の、お気に入りのメモ・最近使ったコマンドの数（何も打っていないときだけ）
    pinned: usize,
    cursor: usize,
    scroll: gpui::ScrollHandle,
    _subscriptions: [Subscription; 2],
}

impl JadeApp {
    pub fn new(
        roots: Result<(Vec<Root>, String), String>,
        from_args: bool,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::guard_keys_in_share(cx);
        Self::guard_keys_under_modal(cx);
        // 設定の字体の一覧に使う、PC に入っている字体の名前を、裏で集めておく（settings.rs の installed_fonts）
        settings::warm_installed_fonts(cx);
        // Electron 版と同じく「検索」だけ。書き方はヘルプ（F1）にある
        let search = cx.new(|cx| {
            let mut input = TextInput::new("", cx);
            input.set_placeholder_key(crate::i18n::n_("検索"));
            input.set_side();
            // 字があるとき右端に消すボタン（index.html 46 行の input type="search"）
            input.set_clearable();
            input
        });
        let subscription = cx.subscribe(&search, |this, _, event: &InputEvent, cx| match event {
            InputEvent::Changed(text) => this.apply_search(text, cx),
            InputEvent::Submitted => this.open_cursor(cx),
        });
        let (roots, load) = match roots {
            Ok((roots, _)) if roots.is_empty() => (
                Vec::new(),
                Load::Failed(crate::i18n::tr(roots_edit::NO_ROOTS).into()),
            ),
            Ok((roots, _)) => (roots, Load::Loading),
            Err(e) => (Vec::new(), Load::Failed(e)),
        };
        // 前回の画面の状態（無ければ既定）
        let ui_path = crate::ui_state::default_path();
        let ui = ui_path
            .as_deref()
            .map(crate::ui_state::UiState::load)
            .unwrap_or_default();
        // 変数付きコピーで前回入れた値
        crate::vars::set_remembered(ui.var_values.clone());
        // 設定（初めての起動なら、Electron 版の設定を写して始める）
        crate::prefs::init(ui.prefs.clone());
        // 画面の言語（設定と Windows の表示言語。docs/i18n.md）
        crate::i18n::apply_pref();
        // ライブプレビュー（記号を隠す）は、「記号を常に表示する」にしていれば使わない
        crate::editor::preview::set_show_marks(crate::prefs::always_show_marks());
        // 行番号・カーソルのある行の強調・書式ツールバー
        crate::editor::preview::set_line_numbers(crate::prefs::line_numbers());
        crate::editor::preview::set_active_line(crate::prefs::active_line());
        crate::editor::preview::set_format_bar(crate::prefs::format_bar());
        crate::editor::preview::set_line_wrap(crate::prefs::line_wrap());
        crate::style::set_text_prefs(crate::prefs::text_prefs());
        // テーマ: 設定の theme を使う。前の版（ライト・ダークだけ）の ui.dark があれば、明暗が違うときだけ引き継ぐ
        if let Some(dark) = ui.dark {
            crate::prefs::migrate_dark(dark);
        }
        settings::activate_theme();
        let mut this = Self {
            focus_handle: cx.focus_handle(),
            search,
            roots,
            load,
            vault: None,
            scan_errors: Vec::new(),
            hidden_problems: None,
            results: Rc::new(Vec::new()),
            search_rows: Rc::new(Vec::new()),
            query_errors: Vec::new(),
            cursor: 0,
            list_scroll: UniformListScrollHandle::new(),
            tab_strip_scroll: Default::default(),
            tab_revealed: Default::default(),
            result_list: ListState::new(0, gpui::ListAlignment::Top, px(200.)),
            doc: None,
            // 前回までに、まだ知らせていないエラーの記録があれば知らせる（Electron 版と同じ）
            notice: crate::errlog::take_unseen().map(notice::previous_errors_text),
            notice_clock: Default::default(),
            resident: None,
            caches: Vec::new(),
            files: Rc::default(),
            ext_counts: Rc::default(),
            busy: None,
            quit_gate: Default::default(),
            load_seq: 0,
            load_done: 0,
            last_reread: 0,
            reload_notice: None,
            pending_quit: None,
            pending_report: None,
            load_progress: Arc::default(),
            cache_save_seq: 0,
            cache_save_pending: false,
            watcher: None,
            image_check: ImageCheck::Idle,
            reloading: false,
            reload_again: false,
            dirs: Vec::new(),
            collapsed: ui.collapsed.iter().cloned().collect(),
            tree_rows: Rc::new(Vec::new()),
            query: Rc::default(),
            tag_tree: Rc::new(Vec::new()),
            all_tags: Rc::default(),
            status_counts: Vec::new(),
            tags_closed: ui.tags_closed.iter().cloned().collect(),
            tag_pane_open: ui.tag_pane_open,
            pane_heights: ui.pane_heights,
            pane_drag: None,
            pane_sizes: Rc::default(),
            fav_drop: None,
            tree_drawn: Rc::default(),
            status_pane_open: ui.status_pane_open,
            editors: HashMap::new(),
            new_count: 0,
            quick: None,
            recent: ui.recent.clone(),
            restore_tabs: ui.tabs.clone(),
            restore_right_tabs: ui.right_tabs.clone(),
            restore_waiting: false,
            restore_active_right: ui.active_right,
            pane_ratio: ui.pane_ratio,
            side_w: ui.sidebar_width,
            side_drag: None,
            pending_drafts: Some(ui.drafts.clone()),
            carried_drafts: Vec::new(),
            orphan_drafts: Vec::new(),
            unverified_drafts: Vec::new(),
            draft_seq: 0,
            restoring_drafts: false,
            restore_pinned: ui.pinned.clone(),
            tabs_restored: false,
            heading_cache: None,
            focus_lost: None,
            focus_folder: Default::default(),
            pressed_file_row: false,
            picked_file: None,
            opening: HashMap::new(),
            window_active: true,
            untitled: Default::default(),
            share_locked: Vec::new(),
            locked_files: ui.locked.iter().cloned().collect(),
            meta_written: HashMap::new(),
            reread_files: HashSet::new(),
            window_rect: ui.window,
            window_save_seq: 0,
            favorites_chosen: ui.favorites.is_some(),
            favorites: ui
                .favorites
                .clone()
                .unwrap_or_else(crate::roots::jade_favorites),
            favorites_open: ui.favorites_open,
            info_folded: HashSet::new(),
            side_hover: None,
            pending_open: None,
            recent_commands: ui.recent_commands.clone(),
            auto_save: crate::prefs::auto_save(),
            autosave_seq: Default::default(),
            idle_waiters: HashMap::new(),
            meta_writing: HashSet::new(),
            closing_after_save: HashSet::new(),
            deleting: HashSet::new(),
            focus_doc: false,
            zoom: ui.zoom,
            share_zoom: ui.share_zoom,
            show_sidebar: ui.show_sidebar,
            // 前回の畳みの状態から始める（畳むかの境の幅のゆとりで、再起動の前後に見えている物が変わらないように）。戻すのは、前回
            //   分割していたとき（右のペインのタブを覚えている）だけ。分割していなければ、印は前の分割の名残なので戻さない
            side_yield: ui.sidebar_yielded && !ui.right_tabs.is_empty(),
            side_force: ui.sidebar_yielded && ui.sidebar_forced && !ui.right_tabs.is_empty(),
            was_split: false,
            show_panel: ui.show_panel,
            ui_path,
            nav: Default::default(),
            navigating: false,
            memo_menu: None,
            move_menu: None,
            template_menu: None,
            import: None,
            folder_menu: None,
            blank_menu: None,
            tree_input: None,
            sort_key: tree::SortKey::from_key(&ui.sort_key),
            hidden_folders: ui.hidden_folders.clone(),
            ui_roots: ui.roots.clone(),
            roots_from_args: from_args,
            undo: Vec::new(),
            notice_button: Vec::new(),
            update_ready: None,
            update_check: Default::default(),
            update_manual: None,
            opened_root: None,
            wheel_acc: 0.0,
            rename: None,
            ask: None,
            tag_add: None,
            tabs: Default::default(),
            other: None,
            tab_menu: None,
            tag_menu: None,
            status_menu: None,
            pointer_last: false,
            busy_seq: 0,
            ctx_sub: None,
            ctx_body: Default::default(),
            ctx_sub_box: Default::default(),
            file_menu: None,
            pane_menu: None,
            pane_more: false,
            history: None,
            settings: None,
            active_left: true,
            link_names: Rc::default(),
            tag_names: Rc::default(),
            tag_choices: Rc::default(),
            shown_vault: None,
            _subscription: subscription,
        };
        // エラーの記録の知らせは、Electron 版では「ログを開く」付きで 10 秒出す
        if let Some(n) = this.notice.clone() {
            this.notify_with(n, notice::NoticeKind::Action);
        }
        if matches!(this.load, Load::Loading) {
            this.start_loading(cx);
        }
        this
    }

    pub fn focus_search_input(&self, window: &mut Window, cx: &App) {
        window.focus(&self.search.focus_handle(cx));
    }
}

impl Render for JadeApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let _span = crate::jank::span("アプリの画面を組み立てる");
        // 窓が狭くて分割しているときは、サイドバーを描く上で先に畳む（右のペインの帯が、窓の持ち場に取られて何も出せないため）
        let panel_w = if self.show_panel {
            info_panel::panel_width(window)
        } else {
            0.
        };
        // 畳むか（と、畳んだまま見せたかを外すか）は、分割している間だけ決め直す。分割していない間は前の決めを持ち越す（起動した
        //   直後は、右のペインを一覧の読み込みの後で戻すので、初めのコマは 1 つのペインに見える。そこで決め直すと、覚えた畳み・
        //   畳んだまま見せたことが消え、再起動の前後で見えている物が変わった。2026-12-03 の無作為の操作の種 41・42）
        //   分割を閉じた（前のコマは分割していて、今は 1 つのペイン）ときは、畳んだ・畳んだまま見せた印を外す。外さないと、次に
        //   分割したときに前の印が効き、広い窓で隠れたまま・狭い窓で出たままになった（6df6a611 のレビュー）。起動した直後は
        //   1 つ → 2 つの向きなので、覚えた印は外れない
        let split = self.other.is_some();
        if self.was_split && !split {
            self.side_yield = false;
            self.side_force = false;
        }
        self.was_split = split;
        if split {
            self.side_yield = sidebar::sidebar_yields(
                self.side_yield,
                f32::from(window.viewport_size().width) - self.side_width(window) - panel_w,
                2,
                !self.show_panel,
            );
            if !self.side_yield {
                self.side_force = false;
            }
        }
        // 窓（設定・履歴など）を閉じたら、本文へフォーカスを戻す。メモを開いていなければ（ホーム画面など）アプリ全体へ戻す。
        //   戻さないと、閉じた窓にフォーカスが残ったままになり、クリックするまで Ctrl+N などのキーが効かない
        if std::mem::take(&mut self.focus_doc) {
            self.refocus(window, cx);
        }
        // フォーカスは、いつも見えている物に置く（R99）。サイドバーを描かない（隠した・共有モード）のに検索の欄にあると、
        //   キーの行き先が無くなり、Ctrl+P などが効かない（起動のときに検索の欄へ置くので、サイドバーを隠して再起動すると起きた）。
        //   Electron 版は、隠れた欄（display: none）にはフォーカスが入らない
        self.leave_hidden_search(window, cx);
        // 上に画面（処理中の箱・確認の画面・取込・履歴・設定など）が出ている間は、フォーカスをその画面の中か根元に置く（app/focus.rs）
        self.modal_focus_frame(window, cx);
        // 書けなかった知らせを出す（write_jobs.rs）
        self.busy_frame(window, cx);
        self.arm_notice_timer(cx);
        // E2E テストのときだけ、押せる所の枠を描き直しの前に忘れる（app/e2e）
        e2e::clear_targets();
        let sharing = crate::share::is_sharing();
        div()
            .key_context("JadeApp")
            .track_focus(&self.focus_handle)
            // 右クリックのメニューは Esc で閉じる（ほかの Esc の働きより先に受ける。app/ctx_menu.rs）
            // 最後の入力がマウスかキーか（:focus-visible の決め方。app/settings.rs の open_settings）
            .capture_any_mouse_down(cx.listener(|this, _, _, _| this.pointer_last = true))
            // 一番上の段の部品は「つかんで動かす所」の上を隠す（occlude）ので、押しても根の上の capture は届かない。
            //   窓に直に聞いて、押したのがマウスかを覚える（設定の歯車を押して開くと、キーの印が出ていた。E2E settings）
            .child({
                let this = cx.entity().downgrade();
                gpui::canvas(
                    |_, _, _| {},
                    move |_, _, window, _| {
                        let this = this.clone();
                        window.on_mouse_event(move |_: &gpui::MouseDownEvent, phase, _, cx| {
                            if phase == gpui::DispatchPhase::Capture {
                                this.update(cx, |a, _| a.pointer_last = true).ok();
                            }
                        });
                    },
                )
                .absolute()
                .size_0()
            })
            .capture_key_down(cx.listener(|this, _, _, _| this.pointer_last = false))
            .capture_key_down(cx.listener(Self::capture_menu_escape))
            // Ctrl+S は編集欄より先に受けて、タイトルの欄を確かめる（app/rename.rs）
            .capture_action(cx.listener(Self::capture_save))
            .capture_action(cx.listener(Self::capture_save_memo))
            .on_action(cx.listener(Self::focus_search))
            // 本文の外での Ctrl+F・Ctrl+H・Ctrl+S（Electron 版の app.js）。メモを開いていなければ、
            // Ctrl+F は一覧の検索の欄へ（隠れていればサイドバーを開いてから。app.js 52 行の focusSearch）、ほかは何もしない
            .on_action(cx.listener(|this, _: &FindInMemo, window, cx| {
                match &this.doc {
                    Some(doc) => doc
                        .editor
                        .update(cx, |e, cx| e.open_find(false, window, cx)),
                    None => this.focus_search(&FocusSearch, window, cx),
                }
            }))
            .on_action(cx.listener(|this, _: &ReplaceInMemo, window, cx| {
                if let Some(doc) = &this.doc {
                    doc.editor.update(cx, |e, cx| e.open_find(true, window, cx));
                }
            }))
            .on_action(cx.listener(|this, _: &SaveMemo, _, cx| {
                if let Some(doc) = &this.doc {
                    doc.editor.update(cx, |e, cx| e.save_now(cx));
                }
            }))
            .on_action(cx.listener(Self::new_memo))
            .on_action(cx.listener(Self::open_quick))
            .on_action(cx.listener(Self::open_palette))
            .on_action(
                cx.listener(|this, _: &OpenSettings, window, cx| this.open_settings(window, cx)),
            )
            .on_action(cx.listener(|this, _: &OpenHelp, window, cx| this.open_help(window, cx)))
            .on_action(cx.listener(|this, _: &ToggleShare, _, cx| this.toggle_share(cx)))
            .on_action(cx.listener(Self::split_right))
            .on_action(cx.listener(|this, _: &PaneLeft, _, cx| this.focus_pane(true, cx)))
            .on_action(cx.listener(|this, _: &PaneRight, _, cx| this.focus_pane(false, cx)))
            .on_action(cx.listener(Self::close_quick))
            .on_action(cx.listener(Self::cancel_tag_add))
            .on_action(cx.listener(Self::zoom_in))
            .on_action(cx.listener(Self::zoom_out))
            .on_action(cx.listener(Self::zoom_reset))
            .on_action(cx.listener(|this, _: &NavBack, _, cx| this.navigate(true, cx)))
            .on_action(cx.listener(|this, _: &NavForward, _, cx| this.navigate(false, cx)))
            .on_action(cx.listener(Self::close_active_tab))
            .on_action(cx.listener(Self::toggle_lock))
            // 本文の #タグ の右クリックの「タグの名前を変える…」（editor/context_menu.rs）
            .on_action(
                cx.listener(|this, a: &crate::editor::RenameTag, window, cx| {
                    this.open_tag_rename(a.tag.clone(), window, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &NextTab, _, cx| this.go_tab(this.tabs.step(1), cx)))
            .on_action(cx.listener(|this, _: &PrevTab, _, cx| this.go_tab(this.tabs.step(-1), cx)))
            .on_action(cx.listener(|this, _: &Tab1, _, cx| this.go_tab(this.tabs.nth(0), cx)))
            .on_action(cx.listener(|this, _: &Tab2, _, cx| this.go_tab(this.tabs.nth(1), cx)))
            .on_action(cx.listener(|this, _: &Tab3, _, cx| this.go_tab(this.tabs.nth(2), cx)))
            .on_action(cx.listener(|this, _: &Tab4, _, cx| this.go_tab(this.tabs.nth(3), cx)))
            .on_action(cx.listener(|this, _: &Tab5, _, cx| this.go_tab(this.tabs.nth(4), cx)))
            .on_action(cx.listener(|this, _: &Tab6, _, cx| this.go_tab(this.tabs.nth(5), cx)))
            .on_action(cx.listener(|this, _: &Tab7, _, cx| this.go_tab(this.tabs.nth(6), cx)))
            .on_action(cx.listener(|this, _: &Tab8, _, cx| this.go_tab(this.tabs.nth(7), cx)))
            .on_action(
                cx.listener(|this, _: &TabLast, _, cx| this.go_tab(this.tabs.nth(usize::MAX), cx)),
            )
            // マウスの戻る・進むボタン（Windows の XBUTTON1 / XBUTTON2）
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Back),
                cx.listener(|this, _, _, cx| this.navigate(true, cx)),
            )
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Forward),
                cx.listener(|this, _, _, cx| this.navigate(false, cx)),
            )
            .on_action(cx.listener(|this, _: &ToggleSidebar, _, cx| {
                // 見えている物を切り替える（畳んでいる間に押したら、畳むのをやめて開く）
                if this.sidebar_drawn() {
                    this.show_sidebar = false;
                    this.side_force = false;
                } else {
                    this.show_sidebar = true;
                    this.side_force = this.side_yielded();
                }
                // 閉じた検索欄にフォーカスが残ると、キーがアプリに届かず Ctrl+Shift+F などが効かないので、本文へ戻す
                if !this.show_sidebar {
                    this.focus_doc = true;
                }
                this.save_ui(cx);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &TogglePanel, _, cx| {
                this.show_panel = !this.show_panel;
                this.save_ui(cx);
                cx.notify();
            }))
            .relative()
            .on_action(cx.listener(Self::select_next))
            .on_action(cx.listener(Self::select_prev))
            .size_full()
            .flex()
            .flex_col()
            .map(style::root_text)
            .bg(theme::window_bg())
            // アプリバーは置かない。一番上の段は、サイドバーの頭の行・ペインのタブの段・情報パネルの上の段が並んだ 1 本（app/titlebar.rs）。
            //   段の全体の下に「つかんで動かす所」の帯を先に敷き、ボタン・タブ・「…」は上に乗って帯を隠す（occlude）。部品の無い所は、
            //   上の端・帯の余白・窓のボタンの間も、どこでもつかめる（窓枠の形の、ペインの並びの上の 4px がつかめなかった。最大化の間は
            //   OS の上の縁の帯が効かないので、上の端をつかんで下ろせるのはこの帯だけ。束 A のレビュー。tools/e2e/topbar.mjs）
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .h(px(titlebar::TOP_H))
                    .window_control_area(gpui::WindowControlArea::Drag),
            )
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.))
                    .flex()
                    .flex_row()
                    // 共有モード中は、ほかのメモ名が出るサイドバー・情報パネルと、左端の列を隠す（開閉の記憶は変えない）
                    // 左端の列は置かない（サイドバーのトグルは左上の持ち場、設定の歯車はサイドバーの一番上の段の右の端。2026-12-02 のユーザーの決め）
                    // 設定「動き」: サイドバーは左の端の帯の下から、情報パネルは右の端へ、開け閉めのたびに動かす（motion.css）。
                    //   共有モードに入るとき・終えたときは動かさず、すぐ隠す・戻す（他のメモ名を映さない。motion.css 64〜68 行）
                    .children(crate::motion::panel(
                        "sidebar",
                        self.sidebar_drawn(),
                        sharing,
                        self.side_width(window),
                        crate::motion::Edge::Left,
                        || self.render_sidebar(window, cx).into_any_element(),
                        window,
                    ))
                    .child(self.render_panes_area(self.focus_aside(window, cx), window, cx))
                    .children(crate::motion::panel(
                        "info-panel",
                        self.show_panel && !sharing,
                        sharing,
                        info_panel::panel_width(window),
                        crate::motion::Edge::Right,
                        || {
                            // 右上の窓の持ち場の下になる段を空け、つかんで動かす所にする（一番上の段は 1 本）
                            div()
                                .h_full()
                                .flex()
                                .flex_col()
                                .bg(theme::bar_bg())
                                .child(
                                    div()
                                        .flex_none()
                                        .h(px(titlebar::TOP_H))
                                        .occlude()
                                        .window_control_area(gpui::WindowControlArea::Drag),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_h(px(0.))
                                        .flex()
                                        .child(self.render_panel(window, cx)),
                                )
                                .into_any_element()
                        },
                        window,
                    )),
            )
            // 窓の持ち場（右上）と左の持ち場（左上のトグル）は、サイドバー・ペイン・情報パネルの上に重ねる（app/titlebar.rs）
            .child(self.render_top_controls(window, cx))
            .when(!sharing, |d| d.child(self.render_top_corner(cx)))
            .child(self.render_toasts(window, cx))
            .children(self.render_rename(cx))
            .children(self.render_memo_menu(cx))
            .children(self.render_move_menu(cx))
            .children(self.render_template_menu(cx))
            .children(self.render_folder_menu(cx))
            .children(self.render_blank_menu(cx))
            .children(self.render_tab_menu(cx))
            .children(self.render_file_menu(cx))
            .children(self.render_pane_menu(cx))
            .children(self.render_tag_menu(cx))
            .children(self.render_status_menu(cx))
            .children(self.render_settings(cx))
            .children(self.render_history(window, cx))
            // 上に出る画面は、share.rs の modals の下のものから描く（後に描いたものが上に重なる）。
            //   確認の画面（app/ask.rs）は、設定・履歴・取込の上に出す（設定を開いている間の配色の削除の確認など）
            .children(self.render_import(cx))
            .children(self.render_ask(cx))
            .children(self.render_busy())
            .child(self.ctrl_wheel_zoom(cx))
    }
}

impl Focusable for JadeApp {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

/// タグの木を、見えている行（節, 深さ）の並びにする（閉じた節の子は出さない）
fn flatten_tags<'a>(
    nodes: &'a [TagNode],
    depth: usize,
    closed: &HashSet<String>,
    out: &mut Vec<(&'a TagNode, usize)>,
) {
    for n in nodes {
        out.push((n, depth));
        if !closed.contains(&n.path.to_lowercase()) {
            flatten_tags(&n.children, depth + 1, closed, out);
        }
    }
}

/// 書かれているタグの種類の数（親の節だけのものは数えない。Electron 版の tagTreeSize と同じ）
fn count_own(nodes: &[TagNode]) -> usize {
    nodes
        .iter()
        .map(|n| usize::from(n.own) + count_own(&n.children))
        .sum()
}
/// メモではないタブの画面（題と、その下の 1 行と、本文）。画像のファイル（ファイル名・仮想パスと、拡大・移動できる画像）と、ヘルプに使う
fn render_file_doc(doc: &OpenDoc, name: String, file: String, cx: &App) -> AnyElement {
    // 乗せている間だけ細いスクロールバー（scrollbar.rs。題を含めた紙全体）
    let page = div()
        .flex_1()
        .h_full()
        .min_w(px(0.))
        .flex()
        .flex_col()
        .child(
            div()
                .px_6()
                .pt_4()
                .pb_2()
                .border_b_1()
                .border_color(theme::border())
                .child(
                    div()
                        .map(theme::doc_font)
                        .text_size(px(crate::style::text_prefs().title_px))
                        .font_weight(FontWeight::BOLD)
                        .child(name),
                )
                .child(div().text_xs().text_color(theme::muted()).child(file)),
        )
        .child(theme::doc_font(div().flex_1().min_h(px(0.))).child(doc.editor.clone()));
    crate::scrollbar::page(page, &doc.editor, cx)
}

/// 今の時刻（時:分。保存のお知らせに使う）
fn chrono_like_now() -> String {
    crate::clock::now().map(|t| t.hm()).unwrap_or_default()
}

/// 状態の印（status.js のアイコン。一覧・ホーム・タイトルの下の札）。色は style.css 139〜141・415・507〜509 行:
/// 進行中は強調色（サイドバーは --side-accent）、保留は --warn、完了・中止は薄い文字の色
fn status_mark(s: Status, place: shape::Place) -> gpui::Div {
    status_mark_on(s, place, false)
}

/// 印の幅（一覧で、印の分だけ行を左へ出すのに使う）。帳面の角印は、アイコンより 2px 大きい
fn status_mark_w() -> f32 {
    if shape::current().seal {
        seal_px()
    } else {
        14.
    }
}

/// 角印の 1 辺（themes.css 376 行の --han: max(16px, --fs-ui + 2px)）
fn seal_px() -> f32 {
    (f32::from(style::fs_ui()) + 2.).max(16.)
}

/// 帳面の角印の字・地・枠・字の色（themes.css 382〜395 行）。`on_dark` は黒地の行（選択中のメモ・絞り込み中のステータス）
fn seal_look(s: Status, on_dark: bool) -> (&'static str, gpui::Rgba, gpui::Rgba, gpui::Rgba) {
    const WHITE: u32 = 0xffffffff;
    const BLACK: u32 = 0x000000ff;
    /// 保留の黄（--amber）と、完了の朱（--shu）
    const AMBER: u32 = 0xf2b400ff;
    const SHU: u32 = 0xd7391fff;
    let clear: gpui::Rgba = gpui::transparent_black().into();
    match s {
        // 進: 緑の塗りに白字。黒地では、緑の縁が沈むので白い枠で囲む
        Status::Active => (
            crate::i18n::tr("進"),
            theme::accent(),
            if on_dark {
                gpui::rgba(WHITE)
            } else {
                theme::accent()
            },
            gpui::rgba(WHITE),
        ),
        // 留: 黄の塗りに黒字
        Status::OnHold => (
            crate::i18n::tr("留"),
            gpui::rgba(AMBER),
            gpui::rgba(BLACK),
            gpui::rgba(BLACK),
        ),
        // 済: 朱の枠と朱の字。黒地では白い地に押す
        Status::Done => (
            crate::i18n::tr("済"),
            if on_dark {
                gpui::rgba(WHITE)
            } else {
                theme::bg()
            },
            gpui::rgba(SHU),
            gpui::rgba(SHU),
        ),
        // 止: 灰の枠と字。黒地では明るい灰にして、地は塗らない
        Status::Dropped if on_dark => (
            crate::i18n::tr("止"),
            clear,
            gpui::rgba(0xc4c4c4ff),
            gpui::rgba(0xc4c4c4ff),
        ),
        Status::Dropped => (
            crate::i18n::tr("止"),
            theme::bg(),
            gpui::rgba(0x858585ff),
            gpui::rgba(0x6b6b6bff),
        ),
    }
}

/// 帳面の角印（themes.css 371〜395 行）。アイコンの代わりに 1 文字の印を出す。字で読めるので、色が見分けられなくても状態が分かる
fn seal_mark(s: Status, on_dark: bool) -> gpui::Div {
    let (ch, bg, line, fg) = seal_look(s, on_dark);
    let size = seal_px();
    // 済は判を押したように傾ける（ledger.rs。字は SVG で描いて回す）
    if s == Status::Done {
        return crate::ledger::seal_done(size, bg, line);
    }
    // 字は --fs-ui の 0.75 倍で、10.5px より小さくしない
    let font = (f32::from(style::fs_ui()) * 0.75).max(10.5);
    style::with_fonts(div(), &["BIZ UDPGothic", "Yu Gothic UI", "Meiryo"])
        .flex_none()
        .size(px(size))
        .flex()
        .items_center()
        .justify_center()
        .border(px(1.5))
        .border_color(line)
        .bg(bg)
        .text_color(fg)
        .text_size(px(font))
        .line_height(px(font))
        .font_weight(FontWeight::BOLD)
        .child(ch)
}

/// `on_dark`: 黒地の行（帳面の選択中のメモ・絞り込み中のステータス）に置く印か。帳面の角印だけが見る
fn status_mark_on(s: Status, place: shape::Place, on_dark: bool) -> gpui::Div {
    if shape::current().seal {
        return seal_mark(s, on_dark);
    }
    let side = matches!(place, shape::Place::Side);
    let (name, color) = match s {
        Status::Active if side => (Icon::StatusActive, theme::side_accent()),
        Status::Active => (Icon::StatusActive, theme::accent_text()),
        Status::OnHold if side => (Icon::StatusHold, theme::side_warn()),
        Status::OnHold => (Icon::StatusHold, theme::warn()),
        Status::Done => (Icon::StatusDone, muted_in(side)),
        Status::Dropped => (Icon::StatusDropped, muted_in(side)),
    };
    icon(name, 14.)
        .text_color(color)
        // ブロックの塗った行では、印の後ろにサイドバーの地の丸を敷く（shapes.css 494・502 行）
        .map(|d| shape::mark_backdrop(d, on_dark && side))
}

/// ステータスの欄の行の印。ブロックの絞り込み中は、印を状態の色でなくサイドバーの文字の色にする（shapes.css 503 行）
fn status_row_mark(s: Status, active: bool) -> gpui::Div {
    if !(active && shape::is_block()) || shape::current().seal {
        return status_mark_on(s, shape::Place::Side, active);
    }
    shape::mark_backdrop(
        icon(status_icon(s), 14.).text_color(theme::side_text()),
        true,
    )
}

fn status_icon(s: Status) -> Icon {
    match s {
        Status::Active => Icon::StatusActive,
        Status::OnHold => Icon::StatusHold,
        Status::Done => Icon::StatusDone,
        Status::Dropped => Icon::StatusDropped,
    }
}

/// 運ぶ間にマウスに付ける札（タブ・お気に入り。on_drag の見た目）。
/// GPUI は札をアプリの根の外で描くので、字の色・字体・大きさを根から受け継がない（決めないと既定の黒い字になる）。
/// 運ぶ札は、どれもこれで作る（tests の drag_views_use_drag_ghost が見る）
pub(super) fn drag_ghost() -> gpui::Div {
    style::root_text(div())
        // 字はタブと同じ大きさ（Electron 版のタブの札は、タブそのものの写し。style.css 348 行の .tab）
        .text_size(style::fs_sm())
        .px_3()
        .py_1()
        .bg(theme::bg())
        .border_1()
        .border_color(theme::accent())
        .rounded(shape::radius())
}

fn muted_in(side: bool) -> gpui::Rgba {
    if side {
        theme::side_muted()
    } else {
        theme::muted()
    }
}

/// タイトルの下の札の種類（style.css 312・499・504 行）
enum ChipKind {
    /// frontmatter のタグ（.tag-chip）
    Tag,
    /// ステータス（.e-stchip。印と名前）
    Status(Status),
    /// 「+ タグ」「+ ステータス」（.e-tag-add。点線の枠だけの控えめな札）
    Add,
}

/// タイトルの下の札。角丸は形の --radius-chip、文字は --fs-xs。
/// 窓枠は線で囲み、ブロックは線を消して面で見せる（shapes.css 708〜714 行）
fn chip(kind: ChipKind, label: impl Into<SharedString>) -> gpui::Div {
    let block = shape::is_block();
    let line = match kind {
        _ if block => gpui::transparent_black().into(),
        ChipKind::Tag => theme::tint(theme::accent(), 30.),
        ChipKind::Status(_) | ChipKind::Add => theme::border(),
    };
    let el = div()
        .flex()
        .items_center()
        // 長い名前の札は、置かれた欄の幅までにして、名前を「…」で切る（欄の枠からはみ出させない）
        .max_w_full()
        .min_w_0()
        .gap(px(shape::CHIP_GAP))
        .py(px(shape::CHIP_PAD_Y))
        .px(px(shape::CHIP_PAD_X))
        .rounded(shape::radius_chip())
        .border_1()
        .border_color(line)
        .text_size(style::fs_xs())
        .text_color(theme::muted());
    let el = match kind {
        ChipKind::Tag => el
            .text_color(theme::tag())
            .bg(theme::tint(theme::accent(), 12.)),
        ChipKind::Status(s) => el
            .pl(px(shape::STATUS_CHIP_PAD_LEFT))
            .when(block, |d| d.bg(shape::blk()))
            .child(status_mark(s, shape::Place::Panel)),
        ChipKind::Add => el.when(!block, |d| d.border_dashed()),
    };
    // 帳面のタグ・ステータスの札は、点線の枠と薄い黄（ledger.rs）
    let el = crate::ledger::chip(el, !matches!(kind, ChipKind::Add));
    el.child(chip_label(label.into()))
}

/// 札の名前（1 行。収まらなければ「…」で切る）。
///   折り返す指定にすると、GPUI は中身の幅を聞かれたときに、前に狭い幅で測って折り返した大きさを返す
///   （vendor/gpui/src/elements/text.rs 373〜377 行）。札がその幅に縮み、折れたまま残った
fn chip_label(label: SharedString) -> gpui::Div {
    div()
        .min_w_0()
        .whitespace_nowrap()
        .child(crate::ellipsis::ellipsis(label))
}

/// タグ名から、要素の ID に使う数を作る（同じ名前なら同じ数）
fn stable_id(s: &str) -> usize {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    s.hash(&mut h);
    h.finish() as usize
}

/// バックリンクの行の抜粋（前後の空白と行頭の記号を除き、90 文字まで。Electron 版 infopanel.js と同じ）
fn snippet(body: &str, line_start: usize) -> String {
    let rest = &body[line_start.min(body.len())..];
    let line = rest.split('\n').next().unwrap_or("");
    let t = line
        .trim()
        .trim_start_matches(['-', '*', '+', '>', '#', ' '])
        .trim();
    let mut out: String = t.chars().take(90).collect();
    if t.chars().count() > 90 {
        out.push('…');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// src の .rs を全部、行のコメントを除いて読む（コメントの中の語で検査を通さないため）
    fn sources_without_comments() -> Vec<String> {
        let mut stack = vec![std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src")];
        let mut out = Vec::new();
        while let Some(d) = stack.pop() {
            for e in std::fs::read_dir(&d).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    stack.push(p);
                } else if p.extension().is_some_and(|x| x == "rs") {
                    let src = std::fs::read_to_string(&p).unwrap();
                    let code: Vec<&str> = src
                        .lines()
                        .map(|l| l.find("//").map_or(l, |i| &l[..i]))
                        .collect();
                    out.push(code.join("\n"));
                }
            }
        }
        out
    }

    /// `name(` を呼ぶ所ごとの、括弧の中身（文字列の頭の `"name(` は、この検査の中の文なので拾わない）
    fn calls<'a>(src: &'a str, name: &str) -> Vec<&'a str> {
        src.match_indices(name)
            .filter(|(i, _)| !src[..*i].ends_with('"'))
            .filter_map(|(i, m)| {
                let rest = &src[i + m.len()..];
                let mut depth = 1;
                let end = rest.char_indices().find_map(|(j, c)| {
                    match c {
                        '(' => depth += 1,
                        ')' => depth -= 1,
                        _ => {}
                    }
                    (depth == 0).then_some(j)
                })?;
                Some(&rest[..end])
            })
            .collect()
    }

    /// 呼ぶ所の中の `cx.new(|…| 型…)` で作る見た目の型。`d.clone()` のように値をそのまま見た目にするときは、
    /// 呼ぶ所の最初の引数の型
    fn view_type(call: &str) -> Option<String> {
        let ident = |s: &str| -> String {
            s.trim_start()
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_' || *c == ':')
                .collect()
        };
        let after = &call[call.find("cx.new(|")? + "cx.new(|".len()..];
        let made = ident(&after[after.find('|')? + 1..]);
        let ty = made
            .split("::")
            .find(|s| s.starts_with(|c: char| c.is_ascii_uppercase()))
            .map(str::to_owned);
        ty.or_else(|| Some(ident(call)))
    }

    /// `impl Render for 型` の中身（行頭の「}」まで）
    fn render_body<'a>(all: &'a [String], ty: &str) -> Option<&'a str> {
        let head = format!("\nimpl Render for {ty} {{");
        all.iter().find_map(|src| {
            let body = &src[src.find(&head)?..];
            Some(&body[..body[1..].find("\n}").map_or(body.len(), |i| i + 1)])
        })
    }

    /// 運ぶ間に出す見た目（on_drag で作る物）は、何も出さない（gpui::Empty）か、drag_ghost で作る。
    ///   札は根の外で描くので、ほかの作り方だと字の色を決め忘れ、暗いテーマで黒い字になる（2.0.0 のタブ・お気に入りの札）。
    ///   型の名前によらず、.on_drag( を呼ぶ所から、作る見た目の型を拾う
    #[test]
    fn drag_views_use_drag_ghost() {
        let all = sources_without_comments();
        let mut bad = Vec::new();
        let mut seen = 0;
        for src in &all {
            for call in calls(src, ".on_drag(") {
                seen += 1;
                let ty = view_type(call).unwrap_or_default();
                match render_body(&all, &ty) {
                    Some(b) if b.contains("gpui::Empty") || b.contains("drag_ghost()") => {}
                    _ => bad.push(ty),
                }
            }
        }
        assert!(seen >= 5, ".on_drag( を呼ぶ所が見つからない（{seen}）");
        assert!(bad.is_empty(), "drag_ghost を通らない運ぶ札: {bad:?}");
    }

    /// 窓の根の見た目（open_window で作る物）は、字の作りを root_text で決める（字体・大きさ・色。決めないと GPUI の既定になる）
    #[test]
    fn window_roots_use_root_text() {
        let all = sources_without_comments();
        let mut bad = Vec::new();
        let mut seen = 0;
        for src in &all {
            for call in calls(src, ".open_window(") {
                seen += 1;
                let ty = view_type(call).unwrap_or_default();
                if !render_body(&all, &ty).is_some_and(|b| b.contains("root_text")) {
                    bad.push(ty);
                }
            }
        }
        assert!(seen >= 2, ".open_window( を呼ぶ所が見つからない（{seen}）");
        assert!(bad.is_empty(), "root_text を通らない窓の根: {bad:?}");
    }

    /// 札の名前は 1 行で、収まらなければ「…」で切る（折り返さない）。
    ///   折り返す指定（white_space: Normal）だと、GPUI は中身の幅を聞かれたときに、前に狭い幅で測って折り返した大きさを
    ///   返す（vendor/gpui/src/elements/text.rs 373〜377 行）。札がその幅に縮み、「進行中」が「進行」「中」に折れて残った
    #[test]
    fn chip_label_does_not_wrap() {
        let mut d = chip_label("進行中".into());
        let ws = d.text_style().as_ref().and_then(|t| t.white_space);
        assert_eq!(ws, Some(gpui::WhiteSpace::Nowrap));
    }

    /// 帳面の角印は、状態を 1 文字で見せる（themes.css 382〜385 行）。黒地の行では、沈まない色に替える（393〜395 行）
    #[test]
    fn ledger_seal_shows_one_letter_per_status() {
        let letter = |s| seal_look(s, false).0;
        assert_eq!(
            [
                letter(Status::Active),
                letter(Status::OnHold),
                letter(Status::Done),
                letter(Status::Dropped)
            ],
            ["進", "留", "済", "止"]
        );
        let white = gpui::rgba(0xffffffff);
        // 進: 黒地では白い枠で囲む。済: 黒地では白い地に押す。止: 黒地では地を塗らない
        assert_eq!(seal_look(Status::Active, true).2, white);
        assert_ne!(seal_look(Status::Active, false).2, white);
        assert_eq!(seal_look(Status::Done, true).1, white);
        assert_eq!(seal_look(Status::Dropped, true).1.a, 0.);
        // 留は、どの地でも黄の塗りに黒字
        assert_eq!(
            seal_look(Status::OnHold, true),
            seal_look(Status::OnHold, false)
        );
    }

    fn node(path: &str, own: bool, children: Vec<TagNode>) -> TagNode {
        TagNode {
            name: path.rsplit('/').next().unwrap().to_owned(),
            path: path.to_owned(),
            count: 1,
            own,
            children,
        }
    }

    #[test]
    fn tag_rows_respect_closed_nodes() {
        let tree = vec![
            node(
                "infra",
                false,
                vec![
                    node("infra/db", true, vec![]),
                    node("infra/net", true, vec![]),
                ],
            ),
            node("todo", true, vec![]),
        ];
        let mut flat = Vec::new();
        flatten_tags(&tree, 0, &HashSet::new(), &mut flat);
        let rows: Vec<_> = flat.iter().map(|(n, d)| (n.path.as_str(), *d)).collect();
        assert_eq!(
            rows,
            [("infra", 0), ("infra/db", 1), ("infra/net", 1), ("todo", 0)]
        );

        let closed: HashSet<String> = ["infra".to_owned()].into();
        let mut flat = Vec::new();
        flatten_tags(&tree, 0, &closed, &mut flat);
        assert_eq!(flat.len(), 2);
        // 親の節だけの infra は種類に数えない
        assert_eq!(count_own(&tree), 3);
    }

    #[test]
    fn snippet_trims_markers_and_length() {
        assert_eq!(snippet("a\n- [[x]] を参照\nb", 2), "[[x]] を参照");
        let long = "あ".repeat(100);
        let s = snippet(&long, 0);
        assert_eq!(s.chars().count(), 91);
        assert!(s.ends_with('…'));
        assert_eq!(snippet("abc", 999), "");
    }
}

#[cfg(test)]
mod shortcut_tests {
    /// Electron 版（app.js）は、メモを開いていれば、本文の外（サイドバーの検索欄・一覧・タグの入力欄）に
    /// フォーカスがあっても Ctrl+F・Ctrl+H・Ctrl+S が効く。アプリ全体（文脈なし）に割り当ててあることを確かめる
    #[test]
    fn find_replace_save_work_outside_the_editor() {
        let src = include_str!("mod.rs");
        for (key, action) in [
            ("ctrl-f", "FindInMemo"),
            ("ctrl-h", "ReplaceInMemo"),
            ("ctrl-s", "SaveMemo"),
        ] {
            let binding = format!("KeyBinding::new(\"{key}\", {action}, None)");
            assert!(src.contains(&binding), "{binding} が無い");
            let listener = format!("_: &{action},");
            assert!(src.contains(&listener), "{action} を受ける所が無い");
        }
    }
}
