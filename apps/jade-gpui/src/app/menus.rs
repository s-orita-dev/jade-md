//! お気に入りと右クリックのメニュー（タブ・タブの帯の空き所・一覧のメモ・メモ以外のファイル）。
//! 項目と並びは Electron 版と同じ: タブは renderer/nav.js 515〜570 行、一覧のメモは renderer/list.js 880〜905 行、
//! ファイルは renderer/extensions/fileviewer/index.js 120〜130 行。
//! 項目の木は `tab_entries`・`pane_entries`・`memo_entries`・`file_entries` が組み、tools/menus/electron-menus.json（Electron 版から取り出したもの）とテストで比べる

use super::ctx_menu::Entry;
use super::*;
use crate::export::Kind;
use crate::i18n::{tf, tr};

/// メニューの項目を押したときの動き
#[derive(Clone)]
pub(super) enum Act {
    NewMemo,
    Pin,
    Lock,
    Keep,
    Favorite,
    Status(Option<Status>),
    ExportMd,
    Export(Kind),
    History,
    Reveal,
    BoxOpen,
    BoxCopy,
    CopyPath,
    SplitRight,
    SplitLeft,
    MoveToOther,
    Unsplit,
    Close,
    CloseOthers,
    Open,
    /// 既定のアプリで開く（メモ以外のファイル）
    OpenExternal,
    Template(usize),
    TemplateSettings,
    MoveTo(String),
    Rename,
    Delete,
    /// 押しても何もしない（「（移動先がありません）」）
    Nothing,
    /// 操作中のペインの n 番目のタブを選ぶ（「⋯」のタブの一覧）
    GoTab(usize),
}

/// メモについての項目を出すための、メモの様子
pub(super) struct MemoInfo {
    pub favorite: bool,
    /// ステータスを変えられるなら、今のステータス（変えられなければ None）
    pub status: Option<Option<Status>>,
    /// Box Drive の中のファイルか
    pub boxed: bool,
}

/// タブの右クリックのための、タブとペインの様子
pub(super) struct TabInfo {
    pub pinned: bool,
    /// 閲覧専用を切り替えられるか（画像のタブ・文字コードが読めないファイルは切り替えない）
    pub can_lock: bool,
    pub locked: bool,
    pub preview: bool,
    /// 保存したメモのタブなら、そのメモの様子（保存前の新しいメモ・画像には無い）
    pub memo: Option<MemoInfo>,
    pub split: bool,
    /// このタブのあるペインのタブの数
    pub pane_tabs: usize,
    /// 「他のタブを閉じる」で閉じるタブがあるか
    pub has_others: bool,
    /// 画像のファイルのタブなら、そのファイルの様子
    pub file: Option<FileInfo>,
}

/// メモ以外のファイルの項目のための、ファイルの様子
pub(super) struct FileInfo {
    /// タブに開ける（画像）で、今のペインに出していない
    pub can_open: bool,
    /// Box Drive の中のファイルか
    pub boxed: bool,
}

/// 一覧のメモの右クリックのための、テンプレートと移動先
pub(super) struct MemoMenuInfo {
    pub memo: MemoInfo,
    /// テンプレートフォルダを選んでいれば、テンプレート（メモの番号と名前）
    pub templates: Option<Vec<(usize, String)>>,
    /// 移動先（仮想パス・深さ）
    pub targets: Vec<(String, usize)>,
}

fn favorite_item(m: &MemoInfo) -> Entry<Act> {
    let label = if m.favorite {
        tr("お気に入りから外す")
    } else {
        tr("お気に入りに追加")
    };
    Entry::item(label, Icon::Star, Act::Favorite)
}

/// 「ステータス」の下の段（statusedit.js の statusMenu。今のものに ✓）
fn status_menu(cur: Option<Status>) -> Entry<Act> {
    Entry::sub(
        tr("ステータス"),
        Icon::StatusActive,
        status_entries(cur, Act::Status),
    )
}

/// ステータスの 4 つと「なし」の項目（statusedit.js の statusMenu の sub。今のものに ✓）。
/// 一覧の右クリックの「ステータス」の下の段と、タイトルの下の札のメニュー（tagfield.js 57 行）が使う
pub(super) fn status_entries<A>(
    cur: Option<Status>,
    act: fn(Option<Status>) -> A,
) -> Vec<Entry<A>> {
    let mark = |on: bool, label: &str| format!("{}{label}", if on { "✓ " } else { "" });
    let mut items: Vec<Entry<A>> = Status::ALL
        .iter()
        .map(|&s| {
            let ic = match s {
                Status::Active => Icon::StatusActive,
                Status::OnHold => Icon::StatusHold,
                Status::Done => Icon::StatusDone,
                Status::Dropped => Icon::StatusDropped,
            };
            Entry::item(mark(cur == Some(s), s.display()), ic, act(Some(s)))
        })
        .collect();
    items.push(Entry::Sep);
    items.push(Entry::item(
        mark(cur.is_none(), tr("なし")),
        Icon::File,
        act(None),
    ));
    items
}

/// 「このメモを出力」の下の段（export.js の exportMenu）
fn export_menu() -> Entry<Act> {
    Entry::sub(
        tr("このメモを出力"),
        Icon::Download,
        vec![
            Entry::item(tr("Markdown（.md）"), Icon::Download, Act::ExportMd),
            Entry::item(
                tr("HTML（画像も埋め込み）"),
                Icon::Download,
                Act::Export(Kind::Html),
            ),
            Entry::item("PDF", Icon::Download, Act::Export(Kind::Pdf)),
        ],
    )
}

/// エクスプローラーで表示・パスのコピー。Box Drive の中なら、Box の 2 つを「エクスプローラーで表示」の後に出す
/// （Electron 版の拡張機能 Box は、2 つとも reveal の項目。extensions/box/index.js 42・43 行、registry.js の extRevealItems）
/// 絵は、メモが Open、ファイルが FolderOpen（Electron 版の nav.js と fileviewer で違う）
fn place_items(boxed: bool, reveal_icon: Icon, out: &mut Vec<Entry<Act>>) {
    out.push(Entry::item(
        tr("エクスプローラーで表示"),
        reveal_icon,
        Act::Reveal,
    ));
    if boxed {
        out.push(Entry::item(tr("Box.com で表示"), Icon::Globe, Act::BoxOpen));
        out.push(Entry::item(
            tr("Box のリンクをコピー"),
            Icon::Link,
            Act::BoxCopy,
        ));
    }
    out.push(Entry::item(tr("パスのコピー"), Icon::Copy, Act::CopyPath));
}

/// タブの右クリックの項目（nav.js 527〜555 行と同じ並び）
pub(super) fn tab_entries(t: &TabInfo) -> Vec<Entry<Act>> {
    let mut out = vec![
        Entry::item(tr("新規メモを追加"), Icon::FilePlus, Act::NewMemo),
        Entry::Sep,
        Entry::item(
            if t.pinned {
                tr("ピン留めを外す")
            } else {
                tr("ピン留めする")
            },
            Icon::Pin,
            Act::Pin,
        ),
    ];
    if t.can_lock {
        out.push(if t.locked {
            Entry::item(tr("編集できるようにする"), Icon::LockOpen, Act::Lock)
        } else {
            Entry::item(tr("閲覧専用にする"), Icon::Lock, Act::Lock)
        });
    }
    if t.preview {
        out.push(Entry::item(tr("開いたままにする"), Icon::Check, Act::Keep));
    }
    if let Some(m) = &t.memo {
        out.push(favorite_item(m));
        if let Some(cur) = m.status {
            out.push(status_menu(cur));
        }
        out.push(Entry::Sep);
        out.push(export_menu());
        out.push(Entry::item(
            tr("このメモの履歴（以前の版に戻す）"),
            Icon::History,
            Act::History,
        ));
        out.push(Entry::Sep);
        place_items(m.boxed, Icon::Open, &mut out);
    }
    // 画像のタブ: ファイルの項目（nav.js の ext.tab.menu）
    if let Some(f) = &t.file {
        out.push(Entry::Sep);
        out.extend(file_entries(f));
    }
    out.push(Entry::Sep);
    // 分割の項目（nav.js の splitItems）
    if t.split {
        out.push(Entry::item(
            tr("もう一方のペインへ移動"),
            Icon::Move,
            Act::MoveToOther,
        ));
        out.push(Entry::item(tr("分割を閉じる"), Icon::X, Act::Unsplit));
    } else if t.pane_tabs < 2 {
        out.push(Entry::item(
            tr("右に分割（空のペインを開く）"),
            Icon::Columns,
            Act::SplitRight,
        ));
    } else {
        out.push(Entry::item(
            tr("右に分割して移動"),
            Icon::Columns,
            Act::SplitRight,
        ));
        out.push(Entry::item(
            tr("左に分割して移動"),
            Icon::Columns,
            Act::SplitLeft,
        ));
    }
    out.push(Entry::Sep);
    out.push(Entry::item(tr("タブを閉じる"), Icon::X, Act::Close));
    if t.has_others {
        out.push(Entry::item(
            tr("他のタブを閉じる（ピン留め以外）"),
            Icon::X,
            Act::CloseOthers,
        ));
    }
    out
}

/// タブの帯の空き所・メモを開いていない画面の右クリックの項目（nav.js 545〜559 行）
pub(super) fn pane_entries(split: bool) -> Vec<Entry<Act>> {
    let mut out = vec![Entry::item(
        tr("新規メモを追加"),
        Icon::FilePlus,
        Act::NewMemo,
    )];
    if split {
        out.push(Entry::Sep);
        out.push(Entry::item(tr("分割を閉じる"), Icon::X, Act::Unsplit));
    }
    out
}

/// 帯の「⋯」のメニュー: たたんだ道具（`folded`。＋・閲覧専用・分割を閉じる）と、入りきらないタブの一覧（`tabs` は
/// （題, 選んでいるか）。入りきるときは空）。`lock` は閲覧専用を切り替えられるなら、今の閲覧専用か
pub(super) fn more_entries(
    folded: super::panes::Folded,
    lock: Option<bool>,
    tabs: &[(String, bool)],
) -> Vec<Entry<Act>> {
    let mut out = Vec::new();
    if folded.new_tab {
        out.extend(pane_entries(false));
    }
    if folded.lock
        && let Some(locked) = lock
    {
        out.push(if locked {
            Entry::item(tr("編集できるようにする"), Icon::LockOpen, Act::Lock)
        } else {
            Entry::item(tr("閲覧専用にする"), Icon::Lock, Act::Lock)
        });
    }
    if folded.unsplit {
        if !out.is_empty() {
            out.push(Entry::Sep);
        }
        out.push(Entry::item(tr("分割を閉じる"), Icon::X, Act::Unsplit));
    }
    if !tabs.is_empty() && !out.is_empty() {
        out.push(Entry::Sep);
    }
    // 選んでいるタブには印を付ける（ブラウザのタブの一覧と同じ）
    out.extend(tabs.iter().enumerate().map(|(i, (title, on))| {
        Entry::item(
            title.clone(),
            if *on { Icon::Check } else { Icon::File },
            Act::GoTab(i),
        )
    }));
    out
}

/// メモ以外のファイルの項目（一覧の行・画像のタブ。fileviewer/index.js の menu）
pub(super) fn file_entries(f: &FileInfo) -> Vec<Entry<Act>> {
    let mut out = Vec::new();
    if f.can_open {
        out.push(Entry::item(tr("開く"), Icon::Open, Act::Open));
    }
    out.push(Entry::item(
        tr("既定のアプリで開く"),
        Icon::Open,
        Act::OpenExternal,
    ));
    place_items(f.boxed, Icon::FolderOpen, &mut out);
    out
}

/// テンプレートの項目（templates.js の templateMenu）。一覧のメモ・フォルダ・サイドバーの空き所の右クリックで使う。
/// `templates` はテンプレート（メモの番号と名前。テンプレートフォルダを選んでいなければ None）
pub(super) fn template_entry<A>(
    templates: &Option<Vec<(usize, String)>>,
    pick: impl Fn(usize) -> A,
    settings: A,
) -> Entry<A> {
    match templates {
        None => Entry::item(
            tr("テンプレートから新規メモ…（設定でテンプレートフォルダを選ぶ）"),
            Icon::FilePlus,
            settings,
        ),
        Some(list) if list.is_empty() => Entry::item(
            tr(
                "テンプレートから新規メモ…（テンプレートがありません。置き場所のフォルダにメモを置いてください）",
            ),
            Icon::FilePlus,
            settings,
        ),
        Some(list) => Entry::sub(
            tr("テンプレートから新規メモ"),
            Icon::FilePlus,
            list.iter()
                .map(|(i, title)| Entry::item(title.clone(), Icon::File, pick(*i)))
                .collect(),
        ),
    }
}

/// 一覧のメモの右クリックの項目（list.js 884〜905 行と同じ並び。「名前を変更…」だけ、この版で足した）
pub(super) fn memo_entries(info: &MemoMenuInfo) -> Vec<Entry<Act>> {
    let template = template_entry(&info.templates, Act::Template, Act::TemplateSettings);
    // 移動先（list.js の moveTargets。深さの分だけ全角の空白で字下げ）
    let targets = if info.targets.is_empty() {
        vec![Entry::item(
            tr("（移動先がありません）"),
            Icon::Folder,
            Act::Nothing,
        )]
    } else {
        info.targets
            .iter()
            .map(|(path, depth)| {
                let name = path.rsplit('/').next().unwrap_or(path);
                let ic = if *depth == 0 {
                    Icon::FolderOpen
                } else {
                    Icon::Folder
                };
                Entry::item(
                    format!("{}{name}", "　".repeat(*depth)),
                    ic,
                    Act::MoveTo(path.clone()),
                )
            })
            .collect()
    };
    let m = &info.memo;
    let mut out = vec![
        Entry::item(tr("開く"), Icon::Open, Act::Open),
        template,
        Entry::sub(tr("ファイルを移動"), Icon::Move, targets),
        // Electron 版はタイトルの欄を書き換えて名前を変える。この版はここから変える
        Entry::item(tr("名前を変更…"), Icon::Edit, Act::Rename),
        favorite_item(m),
    ];
    if let Some(cur) = m.status {
        out.push(status_menu(cur));
    }
    out.extend([
        Entry::Sep,
        export_menu(),
        Entry::Sep,
        Entry::item(
            tr("このメモの履歴（以前の版に戻す）"),
            Icon::History,
            Act::History,
        ),
        Entry::Sep,
    ]);
    place_items(m.boxed, Icon::Open, &mut out);
    out.push(Entry::Sep);
    out.push(Entry::danger(tr("メモを削除"), Icon::Trash, Act::Delete));
    out
}

impl JadeApp {
    /// お気に入りに入っているメモか
    pub(super) fn is_favorite(&self, idx: usize) -> bool {
        self.vault
            .as_ref()
            .and_then(|v| v.memos().get(idx))
            .is_some_and(|m| self.favorites.contains(&m.file))
    }

    /// お気に入りに追加する・外す（この版の記憶に残す。Electron 版のお気に入りは書き換えない）
    pub(super) fn toggle_favorite(&mut self, idx: usize, cx: &mut Context<Self>) {
        let Some((file, title)) = self
            .vault
            .as_ref()
            .and_then(|v| v.memos().get(idx))
            .map(|m| (m.file.clone(), m.title.clone()))
        else {
            return;
        };
        // 知らせの文は Electron 版の list.js 833 行と同じ
        if let Some(pos) = self.favorites.iter().position(|f| *f == file) {
            self.favorites.remove(pos);
            self.notify(tf!("「{title}」をお気に入りから外しました", title = title));
        } else {
            self.favorites.push(file);
            self.notify(tf!("「{title}」をお気に入りに追加しました", title = title));
        }
        self.favorites_chosen = true;
        self.save_ui(cx);
        cx.notify();
    }

    /// メモについての項目の様子
    fn memo_info(&self, idx: usize, cx: &App) -> MemoInfo {
        let status = self
            .meta_locked_reason(idx, cx)
            .is_none()
            .then(|| self.vault.as_ref().and_then(|v| v.status_of(idx)));
        MemoInfo {
            favorite: self.is_favorite(idx),
            status,
            boxed: self
                .memo_real_path(idx)
                .is_some_and(|p| crate::box_link::is_in_box(&p)),
        }
    }

    /// タブのメモの番号（保存前の新しいメモ・画像なら None）
    fn tab_memo(&self, editor: &Entity<Editor>, cx: &App) -> Option<usize> {
        let file = editor.read(cx).file.clone();
        self.vault.as_ref()?.find(&file)
    }

    /// タブの右クリックのメニュー
    pub(super) fn render_tab_menu(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let (pos, editor) = self.tab_menu.clone()?;
        // 右クリックしたタブは操作中のペインにある（もう一方のペインを押すと、先にそちらへ移る）
        let tab = self.tabs.items().iter().find(|t| t.id == editor)?;
        let e = editor.read(cx);
        let memo = self.tab_memo(&editor, cx);
        let info = TabInfo {
            pinned: tab.pinned,
            can_lock: !e.is_image_tab() && !memo.is_some_and(|i| self.memo_broken(i)),
            locked: e.is_locked(),
            preview: tab.preview,
            memo: memo.map(|i| self.memo_info(i, cx)),
            split: self.other.is_some(),
            pane_tabs: self.tabs.items().len(),
            has_others: !self.tabs.others_unpinned(&editor).is_empty(),
            file: self
                .tab_file(&editor, cx)
                .map(|idx| self.file_info(idx, cx)),
        };
        Some(self.render_ctx_menu(
            pos,
            tab_entries(&info),
            Self::run_tab_act,
            |this| this.tab_menu = None,
            cx,
        ))
    }

    /// 画像のタブのファイルの番号（メモのタブなら None）
    fn tab_file(&self, editor: &Entity<Editor>, cx: &App) -> Option<usize> {
        let e = editor.read(cx);
        if !e.is_image_tab() {
            return None;
        }
        self.files.iter().position(|f| f.file == e.file)
    }

    /// ファイルの項目の様子
    fn file_info(&self, idx: usize, cx: &App) -> FileInfo {
        let f = &self.files[idx];
        let shown = self.doc.as_ref().is_some_and(|d| {
            let e = d.editor.read(cx);
            e.is_image_tab() && e.file == f.file
        });
        FileInfo {
            can_open: crate::image_store::is_image_path(Path::new(&f.name)) && !shown,
            boxed: self
                .real_path(&f.file)
                .is_some_and(|p| crate::box_link::is_in_box(&p)),
        }
    }

    /// メモ以外のファイルの、今の一覧での番号
    fn file_idx(&self, file: &str) -> Option<usize> {
        self.files.iter().position(|f| f.file == file)
    }

    /// 一覧のメモ以外のファイルの右クリックのメニュー
    pub(super) fn render_file_menu(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let (pos, file) = self.file_menu.as_ref()?;
        // 読み直しでファイルが無くなっていれば出さない
        let idx = self.file_idx(file)?;
        let pos = *pos;
        Some(self.render_ctx_menu(
            pos,
            file_entries(&self.file_info(idx, cx)),
            |this, act, window, cx| {
                if let Some(idx) = this.file_menu.as_ref().and_then(|(_, f)| this.file_idx(f)) {
                    this.run_file_act(idx, act, window, cx);
                }
            },
            |this| this.file_menu = None,
            cx,
        ))
    }

    /// 帯の「⋯」のメニューの項目。入りきらないタブがあるときは、操作中のペインのタブを全部並べる
    pub(super) fn more_menu_entries(
        &self,
        folded: super::panes::Folded,
        cx: &Context<Self>,
    ) -> Vec<Entry<Act>> {
        let tabs: Vec<(String, bool)> = if folded.tabs {
            let active = self.tabs.active();
            self.tabs
                .items()
                .iter()
                .map(|t| (self.tab_name(&t.id, cx), active == Some(&t.id)))
                .collect()
        } else {
            Vec::new()
        };
        more_entries(folded, self.lock_state(cx), &tabs)
    }

    /// タブの帯の空き所・メモを開いていない画面の右クリックのメニュー（右クリックしたペインは、先に操作中になっている）
    pub(super) fn render_pane_menu(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let pos = self.pane_menu?;
        let split = self.other.is_some();
        let entries = match self.pane_more {
            Some(folded) => self.more_menu_entries(folded, cx),
            None => pane_entries(split),
        };
        Some(self.render_ctx_menu(
            pos,
            entries,
            |this, act, window, cx| match act {
                Act::NewMemo => window.dispatch_action(Box::new(NewMemo), cx),
                Act::Unsplit => this.close_split(cx),
                Act::Lock => this.toggle_lock(&ToggleLock, window, cx),
                Act::GoTab(i) => {
                    if let Some(e) = this.tabs.items().get(i).map(|t| t.id.clone()) {
                        this.activate_tab(e, cx);
                    }
                }
                _ => {}
            },
            |this| this.pane_menu = None,
            cx,
        ))
    }

    /// 画像のタブの右クリックで選んだ、ファイルの項目（一覧の行の右クリックの run_file_act と同じ）
    pub(super) fn run_image_file_act(
        &mut self,
        file: &str,
        act: crate::editor::ImageFileAct,
        cx: &mut Context<Self>,
    ) {
        use crate::editor::ImageFileAct as A;
        let Some(idx) = self.file_idx(file) else {
            return;
        };
        let Some(path) = self.real_path(file) else {
            return;
        };
        match act {
            A::OpenExternal => self.open_external(idx, cx),
            A::Reveal => self.reveal_real(&path, cx),
            A::CopyPath => self.copy_real_path(&path, cx),
            A::BoxOpen => self.open_in_box(path, cx),
            A::BoxCopy => self.copy_box_url(path, cx),
        }
    }

    /// メモ以外のファイルについての項目（一覧の行と画像のタブで共通）
    fn run_file_act(&mut self, idx: usize, act: Act, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.files.get(idx).and_then(|f| self.real_path(&f.file)) else {
            return;
        };
        match act {
            // メニューの「開く」は普通のタブ（メモの「開く」と同じ）
            Act::Open => self.open_file(idx, false, window, cx),
            Act::OpenExternal => self.open_external(idx, cx),
            Act::Reveal => self.reveal_real(&path, cx),
            Act::CopyPath => self.copy_real_path(&path, cx),
            Act::BoxOpen => self.open_in_box(path, cx),
            Act::BoxCopy => self.copy_box_url(path, cx),
            _ => {}
        }
    }

    pub(super) fn memo_broken(&self, idx: usize) -> bool {
        self.vault
            .as_ref()
            .and_then(|v| v.memos().get(idx))
            .is_some_and(|m| m.broken)
    }

    fn run_tab_act(&mut self, act: Act, window: &mut Window, cx: &mut Context<Self>) {
        let Some((_, editor)) = self.tab_menu.clone() else {
            return;
        };
        let memo = self.tab_memo(&editor, cx);
        match act {
            Act::NewMemo => window.dispatch_action(Box::new(NewMemo), cx),
            Act::Pin => {
                self.tabs.toggle_pin(&editor);
                self.save_ui(cx);
            }
            Act::Lock => {
                self.activate_tab(editor, cx);
                self.toggle_lock(&ToggleLock, window, cx);
            }
            Act::Keep => {
                self.tabs.pin(&editor);
                self.save_ui(cx);
            }
            Act::History => {
                self.activate_tab(editor, cx);
                self.open_history(window, cx);
            }
            Act::SplitRight | Act::SplitLeft => {
                self.activate_tab(editor, cx);
                self.split_tab(matches!(act, Act::SplitLeft), cx);
            }
            Act::MoveToOther => {
                let to_left = !self.active_left;
                self.drop_tab(editor, to_left, None, cx);
            }
            Act::Unsplit => self.close_split(cx),
            Act::Close => self.close_tab(editor, window, cx),
            Act::CloseOthers => {
                let others = self.tabs.others_unpinned(&editor);
                self.close_tabs(others, window, cx);
            }
            act => {
                if let Some(idx) = memo {
                    self.run_memo_act(idx, act, window, cx);
                } else if let Some(idx) = self.tab_file(&editor, cx) {
                    self.run_file_act(idx, act, window, cx);
                }
            }
        }
    }

    /// 右クリックの「テンプレートから新規メモ」に出すテンプレート（メモの番号と名前。テンプレートフォルダを選んでいなければ None）
    pub(super) fn template_list(&self) -> Option<Vec<(usize, String)>> {
        crate::prefs::template_folder().map(|_| {
            let vault = self.vault.as_ref();
            self.template_memos()
                .into_iter()
                .filter_map(|t| Some((t, vault?.memos().get(t)?.title.clone())))
                .collect()
        })
    }

    pub(super) fn render_memo_menu(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let (pos, memo) = self.memo_menu.as_ref()?;
        // 読み直しでファイルが無くなっていれば出さない
        let idx = memo.resolve(self.vault.as_deref()?)?;
        let pos = *pos;
        let info = MemoMenuInfo {
            memo: self.memo_info(idx, cx),
            templates: self.template_list(),
            targets: self.move_targets(idx),
        };
        Some(self.render_ctx_menu(
            pos,
            memo_entries(&info),
            |this, act, window, cx| {
                if let Some(idx) = this.memo_menu.as_ref().and_then(|(_, m)| this.ref_idx(m)) {
                    this.run_memo_act(idx, act, window, cx);
                }
            },
            |this| this.memo_menu = None,
            cx,
        ))
    }

    /// メモについての項目（一覧のメモとタブで共通）
    fn run_memo_act(&mut self, idx: usize, act: Act, window: &mut Window, cx: &mut Context<Self>) {
        match act {
            Act::Open => self.open_memo_as(idx, Jump::Keep, false, cx),
            Act::Favorite => self.toggle_favorite(idx, cx),
            Act::Status(s) => self.set_status(idx, s, cx),
            Act::ExportMd => self.export_memo_md(idx, window, cx),
            Act::Export(kind) => self.export_memo(idx, kind, window, cx),
            Act::History => {
                // 開いていなければ開いてから見せる（list.js と同じ）
                self.open_memo_as(idx, Jump::Keep, false, cx);
                self.open_history(window, cx);
            }
            Act::Reveal => self.reveal(Some(idx), cx),
            Act::CopyPath => self.copy_path(Some(idx), cx),
            Act::BoxOpen => {
                if let Some(p) = self.memo_real_path(idx) {
                    self.open_in_box(p, cx);
                }
            }
            Act::BoxCopy => {
                if let Some(p) = self.memo_real_path(idx) {
                    self.copy_box_url(p, cx);
                }
            }
            Act::Template(t) => {
                let folder = self
                    .vault
                    .as_ref()
                    .and_then(|v| v.memos().get(idx))
                    .map(|m| m.folder.clone());
                if let Some(folder) = folder {
                    self.new_from_template(t, folder, window, cx);
                }
            }
            Act::TemplateSettings => {
                self.open_settings_page(crate::pref_items::Page::Memo, window, cx)
            }
            Act::MoveTo(folder) => self.move_memo(idx, &folder, cx),
            Act::Rename => self.open_rename(idx, window, cx),
            Act::Delete => self.request_delete(idx, window, cx),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::ctx_menu::labels;
    use super::*;
    use serde_json::Value;

    /// Electron 版の右クリックのメニュー（node tools/menus/electron-menus.js で取り出した物）
    fn electron(name: &str) -> Value {
        let all: Value =
            serde_json::from_str(include_str!("../../../../tools/menus/electron-menus.json"))
                .unwrap();
        all[name].clone()
    }

    /// 取り出したときの Electron 版のメモ（保存済み・お気に入りでない・ステータスなし・Box の外）
    fn plain_memo() -> MemoInfo {
        MemoInfo {
            favorite: false,
            status: Some(None),
            boxed: false,
        }
    }

    fn tab(pane_tabs: usize, split: bool) -> TabInfo {
        TabInfo {
            pinned: false,
            can_lock: true,
            locked: false,
            preview: true,
            memo: Some(plain_memo()),
            split,
            pane_tabs,
            has_others: pane_tabs > 1,
            file: None,
        }
    }

    fn file(can_open: bool) -> FileInfo {
        FileInfo {
            can_open,
            boxed: false,
        }
    }

    #[test]
    fn file_row_menu_matches_electron() {
        // 開いていない画像は「開く」から。ビューアの無い PDF は既定のアプリで開くだけ
        assert_eq!(
            labels(&file_entries(&file(true))),
            electron("file_row_image")
        );
        assert_eq!(
            labels(&file_entries(&file(false))),
            electron("file_row_pdf")
        );
    }

    #[test]
    fn image_tab_menu_matches_electron() {
        let t = TabInfo {
            can_lock: false,
            memo: None,
            file: Some(file(false)),
            ..tab(1, false)
        };
        assert_eq!(labels(&tab_entries(&t)), electron("tab_image"));
    }

    #[test]
    fn pane_menu_matches_electron() {
        assert_eq!(labels(&pane_entries(false)), electron("pane_empty"));
        assert_eq!(labels(&pane_entries(false)), electron("topbar_single"));
        assert_eq!(labels(&pane_entries(true)), electron("topbar_split"));
    }

    #[test]
    fn たたんだ_more_は_たたんだ道具とタブの一覧だけを出す() {
        use super::super::panes::Folded;
        let all = Folded {
            new_tab: true,
            lock: true,
            unsplit: true,
            tabs: false,
        };
        // たたんだ ＋・鍵・分割と同じことが、どれもできる
        let got = |f, lock| labels(&more_entries(f, lock, &[])).to_string();
        assert!(got(all, Some(false)).contains("新規メモを追加"));
        assert!(got(all, Some(false)).contains("閲覧専用にする"));
        assert!(got(all, Some(true)).contains("編集できるようにする"));
        assert!(got(all, None).contains("分割を閉じる"));
        // たたんでいない道具は出さない（帯に出ている）
        let lock_only = Folded {
            lock: true,
            ..Folded::default()
        };
        assert_eq!(
            labels(&more_entries(lock_only, Some(false), &[])),
            serde_json::json!(["閲覧専用にする"])
        );
        // タブの一覧は、道具の後ろに区切って並べる
        let tabs = [("a".to_owned(), false), ("b".to_owned(), true)];
        let l = labels(&more_entries(lock_only, Some(false), &tabs));
        assert_eq!(l, serde_json::json!(["閲覧専用にする", "-", "a", "b"]));
        // 開くときに送る先は、選んでいるタブ（印の付いた行）
        let e = more_entries(lock_only, Some(false), &tabs);
        assert_eq!(super::super::ctx_menu::checked_row(&e), Some(3));
    }

    #[test]
    fn file_box_items_follow_reveal() {
        let f = FileInfo {
            can_open: false,
            boxed: true,
        };
        let l = labels(&file_entries(&f));
        assert_eq!(l[1], "エクスプローラーで表示");
        assert_eq!(l[2], "Box.com で表示");
        assert_eq!(l[3], "Box のリンクをコピー");
        assert_eq!(l[4], "パスのコピー");
    }

    #[test]
    fn tab_menu_matches_electron_with_one_tab() {
        assert_eq!(
            labels(&tab_entries(&tab(1, false))),
            electron("tab_preview_single")
        );
    }

    #[test]
    fn tab_menu_matches_electron_with_two_tabs() {
        assert_eq!(
            labels(&tab_entries(&tab(2, false))),
            electron("tab_preview_two")
        );
    }

    #[test]
    fn tab_menu_matches_electron_while_split() {
        assert_eq!(labels(&tab_entries(&tab(1, true))), electron("tab_split"));
    }

    #[test]
    fn memo_menu_matches_electron_except_rename() {
        let info = MemoMenuInfo {
            memo: plain_memo(),
            templates: None,
            targets: Vec::new(),
        };
        let mut ours = labels(&memo_entries(&info));
        // 「名前を変更…」はこの版だけの項目（Electron 版はタイトルの欄で変える）
        let rename = ours
            .as_array()
            .unwrap()
            .iter()
            .position(|v| v == "名前を変更…")
            .unwrap();
        ours.as_array_mut().unwrap().remove(rename);
        assert_eq!(ours, electron("memo_row"));
    }

    #[test]
    fn unsaved_tab_has_no_memo_items() {
        let t = TabInfo {
            memo: None,
            ..tab(1, false)
        };
        let l = labels(&tab_entries(&t)).to_string();
        assert!(!l.contains("このメモを出力"));
        assert!(!l.contains("パスのコピー"));
        assert!(l.contains("タブを閉じる"));
    }

    #[test]
    fn box_items_follow_reveal() {
        let t = TabInfo {
            memo: Some(MemoInfo {
                boxed: true,
                ..plain_memo()
            }),
            ..tab(1, false)
        };
        let l = labels(&tab_entries(&t));
        let l: Vec<&str> = l
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|v| v.as_str())
            .collect();
        let at = l
            .iter()
            .position(|s| *s == "エクスプローラーで表示")
            .unwrap();
        assert_eq!(
            &l[at..at + 4],
            [
                "エクスプローラーで表示",
                "Box.com で表示",
                "Box のリンクをコピー",
                "パスのコピー"
            ]
        );
    }

    #[test]
    fn current_status_is_checked() {
        let s = labels(&[status_menu(Some(Status::Done))]);
        assert_eq!(s[0]["sub"][2], "✓ 完了");
        assert_eq!(s[0]["sub"][5], "なし");
    }

    #[test]
    fn move_targets_are_indented_by_depth() {
        let info = MemoMenuInfo {
            memo: plain_memo(),
            templates: Some(vec![(3, "議事録".into())]),
            targets: vec![("V".into(), 0), ("V/仕事".into(), 1)],
        };
        let l = labels(&memo_entries(&info));
        assert_eq!(l[1]["label"], "テンプレートから新規メモ");
        assert_eq!(l[1]["sub"][0], "議事録");
        assert_eq!(l[2]["sub"][0], "V");
        assert_eq!(l[2]["sub"][1], "　仕事");
    }
}
