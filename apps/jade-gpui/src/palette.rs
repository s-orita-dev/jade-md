//! コマンドパレット（Ctrl+Shift+P）のコマンドの一覧と絞り込み（GPUI に依存しない部分）。
//! 名前・並び・出す条件は Electron 版の `renderer/palette.js` の commands() に合わせる。
//! jade-gpui で足したコマンド（拡大・伏せ字の出力 など）は、近い項目の後ろに置く

use jade_core::Status;

use crate::i18n::{n_, tf, tr};

use crate::editor::table_edit::{Align, TableOp};
use crate::editor::transform::TextOp;
use crate::export::Kind;
use crate::icons::Icon;

/// コマンドを選んだときにすること
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    /// 共有モードを始める・終える（F5）
    ToggleShare,
    NewMemo,
    /// 新規メモ（名前を決めて作成）。一覧に名前の欄を出す（app/folder_ops.rs）
    NewNamedMemo,
    /// 新規フォルダ。一覧に名前の欄を出す（app/folder_ops.rs）
    NewFolder,
    Save,
    Find,
    /// 文書内を置換（Ctrl+H）
    Replace,
    /// すべてのメモを検索（サイドバーの検索欄へ。Ctrl+Shift+F）
    SearchAll,
    CloseTab,
    ToggleLock,
    NavBack,
    NavForward,
    ToggleSidebar,
    TogglePanel,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    ToggleTheme,
    OpenErrorLog,
    History,
    /// このメモを .md に書き出す
    ExportMd,
    /// HTML・PDF に出力する・印刷する（true なら秘密の値を伏せ字にする）
    Export(crate::export::Kind, bool),
    CopyPath,
    Reveal,
    RenameMemo,
    DeleteMemo,
    /// このメモをお気に入りに入れる・外す
    ToggleFavorite,
    /// このメモのステータスを変える（None は外す）
    SetStatus(Option<Status>),
    /// 選んだ行（無ければコードブロックの中身）を変換する
    Transform(TextOp),
    /// カーソルのある表の行・列の操作
    Table(TableOp),
    /// 選んだ行（タブ・カンマ区切り）を表にする
    SelectionToTable,
    /// ファイルを取り込む（.md・.txt）
    Import,
    /// フォルダを開く（サイドバーに足す）
    OpenFolder,
    /// AI 向けの書式ガイド（AGENTS.md・CLAUDE.md）を置く
    PlaceAiGuide,
    /// 画面を右に分割（Ctrl+\）
    SplitRight,
    /// このタブをもう一方のペインへ移す
    MoveTabToOther,
    /// もう一方のペインへ移る
    OtherPane,
    /// 分割を閉じる
    CloseSplit,
    /// Markdown の記号を常に表示する（true）・カーソルの所だけ（false）
    SetMarks(bool),
    /// カーソルのある行を強調する（true）・やめる（false）
    SetActiveLine(bool),
    /// 状態の帯を表示する（true）・隠して右下に重ねる（false）
    SetStatusBar(bool),
    /// テーマを選ぶ（入力欄を「>テーマ: 」にして、テーマごとの候補を出す）
    PickTheme,
    /// 見出しへ移動（false: このメモ・true: すべてのメモ）
    GotoHeading(bool),
    /// 次の同じ文字を選択に追加（Ctrl+D）
    SelectNextOccurrence,
    /// 設定画面を開く
    Settings,
    /// ヘルプを開く（F1）
    Help,
    /// 更新を確認する（結果を必ず知らせる）
    CheckUpdate,
    /// このメモを Box.com で表示する
    OpenInBox,
    /// このメモの Box のリンクをコピーする
    CopyBoxUrl,
    /// テンプレートを選ぶ（入力欄を「>テンプレート: 」にして、テンプレートごとの候補を出す）
    PickTemplate,
    /// 名前を変えるタグを選ぶ（入力欄を「>タグの名前: 」にして、タグごとの候補を出す）
    PickTagToRename,
}

impl Command {
    /// 候補の行の左のアイコン（Electron 版の palette.js・statusedit.js・extensions/box の icon）。
    /// 本文の大きさ（ZoomIn など）は Electron 版のパレットに無いので、近い絵（＋・−・検索）にした
    pub fn icon(self) -> Icon {
        match self {
            Self::ToggleShare => Icon::Present,
            Self::NewMemo | Self::NewNamedMemo | Self::PlaceAiGuide | Self::PickTemplate => {
                Icon::FilePlus
            }
            Self::NewFolder => Icon::FolderPlus,
            Self::Save => Icon::Save,
            Self::Find | Self::Replace | Self::SearchAll | Self::SelectNextOccurrence => {
                Icon::Search
            }
            Self::CloseTab | Self::CloseSplit => Icon::X,
            Self::ToggleLock => Icon::Lock,
            Self::NavBack | Self::NavForward | Self::History => Icon::History,
            Self::ToggleSidebar => Icon::Sidebar,
            Self::TogglePanel => Icon::Panel,
            Self::ZoomIn => Icon::Plus,
            Self::ZoomOut => Icon::Minus,
            Self::ZoomReset => Icon::Search,
            Self::ToggleTheme | Self::PickTheme => Icon::Palette,
            Self::OpenErrorLog => Icon::Info,
            Self::Export(Kind::Print, _) => Icon::Printer,
            Self::Export(..) | Self::ExportMd | Self::CheckUpdate => Icon::Download,
            Self::CopyPath => Icon::Copy,
            Self::Reveal => Icon::Open,
            Self::RenameMemo => Icon::Edit,
            Self::DeleteMemo => Icon::Trash,
            Self::ToggleFavorite => Icon::Star,
            Self::SetStatus(Some(Status::Active)) => Icon::StatusActive,
            Self::SetStatus(Some(Status::OnHold)) => Icon::StatusHold,
            Self::SetStatus(Some(Status::Done)) => Icon::StatusDone,
            Self::SetStatus(Some(Status::Dropped)) => Icon::StatusDropped,
            Self::SetStatus(None) => Icon::File,
            Self::Transform(_) => Icon::Braces,
            Self::Table(_) | Self::SelectionToTable => Icon::Table,
            Self::Import => Icon::Upload,
            Self::OpenFolder => Icon::FolderOpen,
            Self::SplitRight | Self::OtherPane => Icon::Columns,
            Self::MoveTabToOther => Icon::Move,
            Self::SetMarks(_) | Self::SetActiveLine(_) => Icon::Code,
            Self::SetStatusBar(_) => Icon::Panel,
            Self::GotoHeading(_) => Icon::Heading,
            Self::Settings => Icon::Settings,
            Self::Help => Icon::Help,
            Self::OpenInBox => Icon::Globe,
            Self::CopyBoxUrl => Icon::Link,
            Self::PickTagToRename => Icon::Hash,
        }
    }
}

/// パレットを開いたときの状態（コマンドを出すかを決める）
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Ctx {
    /// メモ（保存したもの）を開いている（Electron 版の savedMemo）
    pub has_memo: bool,
    /// 編集欄を開いている（保存前の新しいメモも。Electron 版の isEditing）
    pub editing: bool,
    pub in_table: bool,
    /// 開いているメモが Box Drive の中にある
    pub in_box: bool,
    pub sharing: bool,
    /// 今のタブが閲覧専用
    pub locked: bool,
    pub split: bool,
    /// 開いているメモがお気に入り
    pub favorite: bool,
    /// フォルダを 1 つ以上開いている
    pub has_roots: bool,
    /// Markdown の記号を常に表示する設定
    pub marks_always: bool,
    /// カーソルのある行を強調する設定
    pub active_line: bool,
    /// 状態の帯を表示する設定
    pub status_bar: bool,
    /// 開いているメモのステータス
    pub status: Option<Status>,
}

/// コマンドを出す条件（Electron 版の when）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum When {
    Always,
    Memo,
    Editing,
    Table,
    BoxMemo,
    Locked,
    Unlocked,
    Sharing,
    NotSharing,
    Split,
    /// 分割していて、編集欄を開いている
    SplitEditing,
    NotSplit,
    Favorite,
    NotFavorite,
    HasRoots,
    MarksAlways,
    MarksCursor,
    ActiveLineOn,
    ActiveLineOff,
    StatusBarOn,
    StatusBarOff,
    /// 保存したメモを開いていて、ステータスがそれでない（Electron 版 statusedit.js 59 行）
    StatusNot(Status),
    /// 保存したメモを開いていて、ステータスがある（statusedit.js 60 行）
    HasStatus,
}

impl When {
    pub fn holds(self, c: &Ctx) -> bool {
        match self {
            Self::Always => true,
            Self::Memo => c.has_memo,
            Self::Editing => c.editing,
            Self::Table => c.editing && c.in_table,
            Self::BoxMemo => c.has_memo && c.in_box,
            Self::Locked => c.editing && c.locked,
            Self::Unlocked => c.editing && !c.locked,
            Self::Sharing => c.sharing,
            Self::NotSharing => !c.sharing,
            Self::Split => c.split,
            Self::SplitEditing => c.split && c.editing,
            Self::NotSplit => !c.split,
            Self::Favorite => c.has_memo && c.favorite,
            Self::NotFavorite => c.has_memo && !c.favorite,
            Self::HasRoots => c.has_roots,
            Self::MarksAlways => c.marks_always,
            Self::MarksCursor => !c.marks_always,
            Self::ActiveLineOn => c.active_line,
            Self::ActiveLineOff => !c.active_line,
            Self::StatusBarOn => c.status_bar,
            Self::StatusBarOff => !c.status_bar,
            // 閲覧専用のタブでは、ステータスを変えられない（statusedit.js 12 行の canSetStatus の isMetaLocked）
            Self::StatusNot(s) => c.has_memo && !c.locked && c.status != Some(s),
            Self::HasStatus => c.has_memo && !c.locked && c.status.is_some(),
        }
    }
}

pub struct Entry {
    pub label: &'static str,
    /// ショートカットキー（右に出す）
    pub key: &'static str,
    /// 絞り込みに使う別名（空白区切り）
    pub keys: &'static str,
    pub command: Command,
    pub when: When,
    /// 共有モード中にも出す（見せても困らない・編集しないもの。Electron 版の share）
    pub share: bool,
    /// 最近使ったコマンドとして覚える名前（状態で名前が入れ替わるコマンド。Electron 版の id）
    pub id: Option<&'static str>,
}

impl Entry {
    /// 最近使ったコマンドとして覚える名前
    pub fn recent_key(&self) -> &'static str {
        self.id.unwrap_or(self.label)
    }

    pub fn shown(&self, c: &Ctx) -> bool {
        self.when.holds(c) && (!c.sharing || self.share)
    }
}

const fn e(
    label: &'static str,
    key: &'static str,
    keys: &'static str,
    command: Command,
    when: When,
) -> Entry {
    Entry {
        label,
        key,
        keys,
        command,
        when,
        share: false,
        id: None,
    }
}

/// 共有モード中にも出すもの
const fn s(
    label: &'static str,
    key: &'static str,
    keys: &'static str,
    command: Command,
    when: When,
) -> Entry {
    Entry {
        share: true,
        ..e(label, key, keys, command, when)
    }
}

/// 状態で名前が入れ替わるもの（`id` で最近使ったコマンドに覚える）
const fn toggle(id: &'static str, entry: Entry) -> Entry {
    Entry {
        id: Some(id),
        ..entry
    }
}

/// 表の操作（カーソルが表の中にあるときだけ出す）
const fn table(label: &'static str, key: &'static str, op: TableOp) -> Entry {
    e(label, key, "table hyou", Command::Table(op), When::Table)
}

/// 選んだ行・コードブロックの変換（Electron 版の edittools.js の textCommands）
const fn text(label: &'static str, keys: &'static str, op: TextOp) -> Entry {
    e(label, "", keys, Command::Transform(op), When::Editing)
}

pub const COMMANDS: &[Entry] = &[
    toggle(
        "share",
        s(
            n_("共有モードを開始（ウェブ会議の画面共有向け）"),
            "F5",
            "share kyouyuu present",
            Command::ToggleShare,
            When::NotSharing,
        ),
    ),
    toggle(
        "share",
        s(
            n_("共有モードを終了"),
            "F5",
            "share kyouyuu present",
            Command::ToggleShare,
            When::Sharing,
        ),
    ),
    e(
        n_("新規メモ（名前・保存先は保存時に決める）"),
        "Ctrl+N",
        "new memo shinki",
        Command::NewMemo,
        When::Always,
    ),
    e(
        n_("新規メモ（名前を決めて作成）"),
        "",
        "new memo name shinki namae",
        Command::NewNamedMemo,
        When::Always,
    ),
    e(
        n_("テンプレートから新規メモ…"),
        "",
        "template tenpureeto new shinki",
        Command::PickTemplate,
        When::Always,
    ),
    e(
        n_("新規フォルダ"),
        "",
        "new folder shinki foruda",
        Command::NewFolder,
        When::Always,
    ),
    e(
        n_("保存"),
        "Ctrl+S",
        "save hozon",
        Command::Save,
        When::Editing,
    ),
    toggle(
        "lock",
        e(
            n_("閲覧専用にする"),
            "Ctrl+Shift+E",
            "lock readonly etsuran",
            Command::ToggleLock,
            When::Unlocked,
        ),
    ),
    toggle(
        "lock",
        e(
            n_("閲覧専用を解除（編集できるようにする）"),
            "Ctrl+Shift+E",
            "lock readonly etsuran",
            Command::ToggleLock,
            When::Locked,
        ),
    ),
    e(
        n_("このメモを削除"),
        "",
        "delete trash sakujo",
        Command::DeleteMemo,
        When::Memo,
    ),
    e(
        n_("このメモの名前を変更"),
        "",
        "rename namae",
        Command::RenameMemo,
        When::Memo,
    ),
    e(
        n_("このメモをお気に入りに追加"),
        "",
        "favorite okiniiri star",
        Command::ToggleFavorite,
        When::NotFavorite,
    ),
    e(
        n_("このメモをお気に入りから外す"),
        "",
        "favorite okiniiri star",
        Command::ToggleFavorite,
        When::Favorite,
    ),
    e(
        n_("このメモのステータス: 進行中"),
        "",
        "status active shinkou",
        Command::SetStatus(Some(Status::Active)),
        When::StatusNot(Status::Active),
    ),
    e(
        n_("このメモのステータス: 保留"),
        "",
        "status hold horyuu",
        Command::SetStatus(Some(Status::OnHold)),
        When::StatusNot(Status::OnHold),
    ),
    e(
        n_("このメモのステータス: 完了"),
        "",
        "status done kanryou",
        Command::SetStatus(Some(Status::Done)),
        When::StatusNot(Status::Done),
    ),
    e(
        n_("このメモのステータス: 中止"),
        "",
        "status dropped chuushi",
        Command::SetStatus(Some(Status::Dropped)),
        When::StatusNot(Status::Dropped),
    ),
    e(
        n_("このメモのステータスを外す"),
        "",
        "status none",
        Command::SetStatus(None),
        When::HasStatus,
    ),
    s(
        n_("文書内を検索"),
        "Ctrl+F",
        "find search kensaku",
        Command::Find,
        When::Editing,
    ),
    e(
        n_("文書内を置換"),
        "Ctrl+H",
        "replace chikan",
        Command::Replace,
        When::Editing,
    ),
    e(
        n_("すべてのメモを検索（サイドバー）"),
        "Ctrl+Shift+F",
        "search all kensaku",
        Command::SearchAll,
        When::Always,
    ),
    e(
        n_("このメモの履歴（以前の版に戻す）"),
        "",
        "history rireki diff",
        Command::History,
        When::Memo,
    ),
    e(
        n_("このメモのパスをコピー"),
        "",
        "copy path pasu",
        Command::CopyPath,
        When::Memo,
    ),
    e(
        n_("エクスプローラーで表示"),
        "",
        "reveal explorer folder",
        Command::Reveal,
        When::Memo,
    ),
    s(
        n_("このメモを Box.com で表示"),
        "",
        "box web browser",
        Command::OpenInBox,
        When::BoxMemo,
    ),
    s(
        n_("このメモの Box のリンクをコピー"),
        "",
        "box link url copy",
        Command::CopyBoxUrl,
        When::BoxMemo,
    ),
    s(
        n_("このメモを出力（.md）"),
        "",
        "export markdown md shutsuryoku",
        Command::ExportMd,
        When::Memo,
    ),
    s(
        n_("このメモを出力（HTML・画像も埋め込み）"),
        "",
        "export html shutsuryoku",
        Command::Export(Kind::Html, false),
        When::Editing,
    ),
    s(
        n_("このメモを出力（HTML・伏せ字にする）"),
        "",
        "export html secret shutsuryoku",
        Command::Export(Kind::Html, true),
        When::Editing,
    ),
    s(
        n_("このメモを出力（PDF）"),
        "",
        "export pdf shutsuryoku",
        Command::Export(Kind::Pdf, false),
        When::Editing,
    ),
    s(
        n_("このメモを出力（PDF・伏せ字にする）"),
        "",
        "export pdf secret shutsuryoku",
        Command::Export(Kind::Pdf, true),
        When::Editing,
    ),
    s(
        n_("このメモを印刷"),
        "",
        "print insatsu printer",
        Command::Export(Kind::Print, false),
        When::Editing,
    ),
    s(
        n_("このメモを印刷（伏せ字にする）"),
        "",
        "print secret insatsu printer",
        Command::Export(Kind::Print, true),
        When::Editing,
    ),
    e(
        n_("ファイルを取り込む"),
        "",
        "import torikomi file md txt",
        Command::Import,
        When::Always,
    ),
    e(
        n_("フォルダを開く（サイドバーに追加）"),
        "",
        "open folder root hiraku",
        Command::OpenFolder,
        When::Always,
    ),
    e(
        n_("AI 向けの書式ガイドをフォルダに置く（AGENTS.md）"),
        "",
        "ai agents claude guide shoshiki",
        Command::PlaceAiGuide,
        When::HasRoots,
    ),
    e(
        n_("タブを閉じる"),
        "Ctrl+W",
        "close tab",
        Command::CloseTab,
        When::Editing,
    ),
    e(
        n_("画面を右に分割"),
        "Ctrl+\\",
        "split pane bunkatsu",
        Command::SplitRight,
        When::NotSplit,
    ),
    e(
        n_("このタブをもう一方のペインへ移動"),
        "",
        "move tab pane idou",
        Command::MoveTabToOther,
        When::SplitEditing,
    ),
    e(
        n_("もう一方のペインへ移る"),
        "Ctrl+Alt+← / →",
        "pane focus",
        Command::OtherPane,
        When::Split,
    ),
    e(
        n_("分割を閉じる"),
        "",
        "split close unsplit",
        Command::CloseSplit,
        When::Split,
    ),
    e(
        n_("情報パネル（アウトライン・バックリンク・タグ）の開閉"),
        "Ctrl+Shift+O",
        "panel info outline",
        Command::TogglePanel,
        When::Always,
    ),
    e(
        n_("サイドバーの開閉"),
        "Ctrl+Shift+B",
        "sidebar",
        Command::ToggleSidebar,
        When::Always,
    ),
    s(
        n_("拡大"),
        "Ctrl+;",
        "zoom in kakudai",
        Command::ZoomIn,
        When::Always,
    ),
    s(
        n_("縮小"),
        "Ctrl+-",
        "zoom out shukushou",
        Command::ZoomOut,
        When::Always,
    ),
    s(
        n_("倍率を戻す"),
        "Ctrl+0",
        "zoom reset",
        Command::ZoomReset,
        When::Always,
    ),
    // Markdown の記号の見せ方・カーソルの行の強調（設定 → 本文 と同じ）。いまの設定の反対を出す
    toggle(
        "marks",
        e(
            n_("Markdown の記号をカーソルの所だけ表示する"),
            "",
            "markdown marks kigou",
            Command::SetMarks(false),
            When::MarksAlways,
        ),
    ),
    toggle(
        "marks",
        e(
            n_("Markdown の記号を常に表示する"),
            "",
            "markdown marks kigou",
            Command::SetMarks(true),
            When::MarksCursor,
        ),
    ),
    toggle(
        "active-line",
        e(
            n_("カーソルのある行の強調をやめる"),
            "",
            "active line kyouchou",
            Command::SetActiveLine(false),
            When::ActiveLineOn,
        ),
    ),
    toggle(
        "active-line",
        e(
            n_("カーソルのある行を強調する"),
            "",
            "active line kyouchou",
            Command::SetActiveLine(true),
            When::ActiveLineOff,
        ),
    ),
    toggle(
        "status-bar",
        e(
            n_("状態の帯を隠す（文字数などは右下に重ねて出す）"),
            "",
            "status bar obi",
            Command::SetStatusBar(false),
            When::StatusBarOn,
        ),
    ),
    toggle(
        "status-bar",
        e(
            n_("状態の帯を表示する（保存の状態・文字数を下の帯に）"),
            "",
            "status bar obi",
            Command::SetStatusBar(true),
            When::StatusBarOff,
        ),
    ),
    s(
        n_("テーマを選ぶ…"),
        "",
        "theme teema color",
        Command::PickTheme,
        When::Always,
    ),
    s(
        n_("テーマを切り替える（ライト / ダーク）"),
        "",
        "theme dark light teema",
        Command::ToggleTheme,
        When::Always,
    ),
    e(
        n_("タグの名前を変える…"),
        "",
        "tag rename tagu namae",
        Command::PickTagToRename,
        When::Always,
    ),
    s(
        n_("戻る（前に見ていた場所へ）"),
        "Alt+←",
        "back modoru",
        Command::NavBack,
        When::Always,
    ),
    s(
        n_("進む"),
        "Alt+→",
        "forward susumu",
        Command::NavForward,
        When::Always,
    ),
    s(
        n_("見出しへ移動（このメモ）"),
        "Ctrl+P → @",
        "heading outline midashi",
        Command::GotoHeading(false),
        When::Editing,
    ),
    s(
        n_("見出しへ移動（すべてのメモ）"),
        "Ctrl+P → #",
        "heading midashi",
        Command::GotoHeading(true),
        When::Always,
    ),
    e(
        n_("次の同じ文字を選択に追加"),
        "Ctrl+D",
        "select next occurrence",
        Command::SelectNextOccurrence,
        When::Editing,
    ),
    text(
        n_("行を並べ替え（昇順）"),
        "sort lines narabekae",
        TextOp::SortAsc,
    ),
    text(
        n_("行を並べ替え（降順）"),
        "sort lines desc narabekae",
        TextOp::SortDesc,
    ),
    text(
        n_("重複した行を削除"),
        "dedup unique duplicate lines chouhuku",
        TextOp::Dedup,
    ),
    text(
        n_("JSON を整形"),
        "json format pretty seikei",
        TextOp::JsonPretty,
    ),
    text(
        n_("JSON を 1 行にまとめる"),
        "json minify compact",
        TextOp::JsonCompact,
    ),
    e(
        n_("選択範囲を表に変換（タブ・カンマ区切り）"),
        "",
        "table csv tsv hyou henkan",
        Command::SelectionToTable,
        When::Editing,
    ),
    // 表の操作（Electron 版と同じ名前・キー）
    table(n_("表: 右に列を追加"), "Shift+Alt+→", TableOp::ColRight),
    table(n_("表: 左に列を追加"), "Shift+Alt+←", TableOp::ColLeft),
    table(n_("表: 下に行を追加"), "Shift+Alt+↓", TableOp::RowBelow),
    table(n_("表: 上に行を追加"), "Shift+Alt+↑", TableOp::RowAbove),
    table(n_("表: 列を左へ移動"), "", TableOp::ColMoveLeft),
    table(n_("表: 列を右へ移動"), "", TableOp::ColMoveRight),
    table(n_("表: この列で並べ替え（昇順）"), "", TableOp::SortAsc),
    table(n_("表: この列で並べ替え（降順）"), "", TableOp::SortDesc),
    table(n_("表: この行を削除"), "", TableOp::DeleteRow),
    table(n_("表: この列を削除"), "", TableOp::DeleteCol),
    table(
        n_("表: 列の寄せ方を指定なしに"),
        "",
        TableOp::Align(Align::None),
    ),
    table(n_("表: 列を左寄せに"), "", TableOp::Align(Align::Left)),
    table(n_("表: 列を中央寄せに"), "", TableOp::Align(Align::Center)),
    table(n_("表: 列を右寄せに"), "", TableOp::Align(Align::Right)),
    table(
        n_("表: 表を整える（列の幅をそろえる）"),
        "Shift+Alt+F",
        TableOp::Format,
    ),
    e(
        n_("設定を開く"),
        "Ctrl+,",
        "settings preferences settei",
        Command::Settings,
        When::Always,
    ),
    s(
        n_("ヘルプを開く"),
        "F1",
        "help manual tsukaikata herupu",
        Command::Help,
        When::Always,
    ),
    e(
        n_("更新を確認（共有フォルダ）"),
        "",
        "update koushin version",
        Command::CheckUpdate,
        When::Always,
    ),
    e(
        n_("エラーの記録を開く"),
        "",
        "error log",
        Command::OpenErrorLog,
        When::Always,
    ),
];

/// 「テンプレートから新規メモ…」で入力欄に入れておく語（テンプレートごとの候補の名前の頭）
pub const TEMPLATE_PREFIX: &str = n_("テンプレート: ");
/// 「テーマを選ぶ…」で入力欄に入れておく語（テーマごとの候補の名前の頭）
pub const THEME_PREFIX: &str = n_("テーマ: ");
/// 「タグの名前を変える…」で入力欄に入れておく語（タグごとの候補の名前の頭）
pub const TAG_PREFIX: &str = n_("タグの名前: ");

/// 段を選ぶコマンド（テンプレート・テーマ・タグの名前）で、パレットの入力欄に入れる文字（None なら段を選ぶコマンドではない）。
/// 入れた文字から「>」を除いた語が、段ごとの候補（Sub）の名前の頭になる
pub fn pick_text(command: Command) -> Option<&'static str> {
    match command {
        Command::PickTemplate => Some(tr(">テンプレート: ")),
        Command::PickTheme => Some(tr(">テーマ: ")),
        Command::PickTagToRename => Some(tr(">タグの名前: ")),
        _ => None,
    }
}

/// メモ・設定で中身が変わる候補（Electron 版の palette.js の、テンプレートごと・テーマごと・形・タグごとの項目）。
/// COMMANDS とは別に、パレットを開くたびに作る
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Sub {
    /// テンプレートから新しいメモを作る（`memo` はテンプレートのメモの番号）
    Template { memo: usize, title: String },
    /// テーマを変える（今のテーマは作らない）
    Theme {
        key: &'static str,
        name: &'static str,
    },
    /// 形を変える（今の形と、形の決まったテーマの間は作らない）
    Shape {
        key: &'static str,
        name: &'static str,
    },
    /// タグの名前を変える（`memos` はそのタグの付いたメモの数）
    RenameTag { tag: String, memos: usize },
    /// 用意した新しい版で起動し直す（用意できたときだけ作る）
    InstallUpdate { version: String },
}

impl Sub {
    pub fn label(&self) -> String {
        match self {
            // 頭の語は pick_text で入力欄に入れる語と同じ（英語でも「>」を除いてそろう。単体テストが確かめる）
            Self::Template { title, .. } => format!("{}{title}", tr(TEMPLATE_PREFIX)),
            Self::Theme { name, .. } => format!("{}{name}", tr(THEME_PREFIX)),
            Self::Shape { name, .. } => tf!("形を「{name}」にする", name = tr(name)),
            Self::RenameTag { tag, memos } => format!(
                "{}{}",
                tr(TAG_PREFIX),
                tf!("#{tag}（{memos} メモ）", tag = tag, memos = memos)
            ),
            Self::InstallUpdate { version } => {
                tf!("新しい版（{version}）に入れ替えて再起動", version = version)
            }
        }
    }

    pub fn icon(&self) -> Icon {
        match self {
            Self::Template { .. } => Icon::File,
            Self::Theme { .. } | Self::Shape { .. } => Icon::Palette,
            Self::RenameTag { .. } => Icon::Hash,
            Self::InstallUpdate { .. } => Icon::Download,
        }
    }

    /// 一覧で後ろに続けるコマンド（Electron 版の並び）
    fn anchor(&self) -> Command {
        match self {
            Self::Template { .. } => Command::PickTemplate,
            Self::Theme { .. } | Self::Shape { .. } => Command::PickTheme,
            Self::RenameTag { .. } => Command::PickTagToRename,
            Self::InstallUpdate { .. } => Command::OpenErrorLog,
        }
    }

    /// 語を打ったときだけ出す（Electron 版の sub。形の切り替えは、いつも出す）
    fn typed_only(&self) -> bool {
        !matches!(self, Self::Shape { .. } | Self::InstallUpdate { .. })
    }

    /// 共有モード中にも出す（テーマ・形だけ）
    fn share(&self) -> bool {
        matches!(self, Self::Theme { .. } | Self::Shape { .. })
    }
}

/// パレットの候補の 1 行。候補の添字は、COMMANDS の添字の後に `subs` の添字を続けたもの
pub enum Pick<'a> {
    Command(&'static Entry),
    Sub(&'a Sub),
}

/// 候補の添字が指すもの
pub fn pick(i: usize, subs: &[Sub]) -> Option<Pick<'_>> {
    match i.checked_sub(COMMANDS.len()) {
        None => COMMANDS.get(i).map(Pick::Command),
        Some(j) => subs.get(j).map(Pick::Sub),
    }
}

/// 検索語に合う候補の添字（[`pick`] で引く）。語ごとに、名前か別名のどこかに含まれるもの。
/// 名前・別名の前方一致を先に、それ以外を後に（それぞれ一覧の順）。`c` の状態で出さないものと、
/// 何も打っていないときの `subs` の語を打ったときだけ出すものは除く。`subs` は続けるコマンドの後ろに並ぶ
pub fn matches(query: &str, c: &Ctx, subs: &[Sub]) -> Vec<usize> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    let mut prefix = Vec::new();
    let mut rest = Vec::new();
    // 名前は今の言語の名前で探す（画面に出ている語で絞り込む）
    let mut consider = |i: usize, label: &str, keys: &str| {
        let hay = format!("{label} {keys}").to_lowercase();
        if !words.iter().all(|w| hay.contains(w.as_str())) {
            return;
        }
        let starts = words.first().is_some_and(|w| {
            label.to_lowercase().starts_with(w.as_str())
                || keys.split_whitespace().any(|k| k.starts_with(w.as_str()))
        });
        if starts { prefix.push(i) } else { rest.push(i) }
    };
    for (i, entry) in COMMANDS.iter().enumerate() {
        if entry.shown(c) {
            consider(i, tr(entry.label), entry.keys);
        }
        // 同じコマンドの 2 つ目（名前が入れ替わるもの）の後ろには続けない
        if COMMANDS[i + 1..].iter().any(|n| n.command == entry.command) {
            continue;
        }
        for (j, sub) in subs.iter().enumerate() {
            let hidden = (sub.typed_only() && words.is_empty()) || (c.sharing && !sub.share());
            if sub.anchor() == entry.command && !hidden {
                consider(COMMANDS.len() + j, &sub.label(), "");
            }
        }
    }
    prefix.extend(rest);
    prefix
}

#[cfg(test)]
mod tests {
    use super::*;

    /// メモを開いて編集している、ふつうの状態
    fn editing() -> Ctx {
        Ctx {
            has_memo: true,
            editing: true,
            has_roots: true,
            ..Ctx::default()
        }
    }

    fn labels_in(q: &str, c: &Ctx) -> Vec<&'static str> {
        matches(q, c, &[])
            .into_iter()
            .map(|i| COMMANDS[i].label)
            .collect()
    }

    fn labels(q: &str, has_memo: bool) -> Vec<&'static str> {
        let c = if has_memo { editing() } else { Ctx::default() };
        labels_in(q, &c)
    }

    #[test]
    fn status_commands_hidden_in_read_only_tab() {
        // Electron 版 statusedit.js 12 行の canSetStatus: 閲覧専用（isMetaLocked）のメモは、ステータスを変えられない
        for status in [None, Some(Status::Active)] {
            let locked = Ctx {
                locked: true,
                status,
                ..editing()
            };
            assert!(
                labels_in("このメモのステータス", &locked).is_empty(),
                "閲覧専用のタブに、ステータスのコマンドが出た（{status:?}）"
            );
        }
    }

    #[test]
    fn status_commands_follow_the_current_status() {
        // Electron 版 statusedit.js 58〜61 行: 今のステータスと同じ項目は出さず、ステータスが無ければ「外す」も出さない（レビュー 9 の V08）
        let none = labels_in("このメモのステータス", &editing());
        assert_eq!(
            none,
            vec![
                "このメモのステータス: 進行中",
                "このメモのステータス: 保留",
                "このメモのステータス: 完了",
                "このメモのステータス: 中止",
            ]
        );
        let done = Ctx {
            status: Some(Status::Done),
            ..editing()
        };
        assert_eq!(
            labels_in("このメモのステータス", &done),
            vec![
                "このメモのステータス: 進行中",
                "このメモのステータス: 保留",
                "このメモのステータス: 中止",
                "このメモのステータスを外す",
            ]
        );
    }

    #[test]
    fn filters_by_words() {
        assert_eq!(labels("save", true), vec!["保存"]);
        assert_eq!(
            labels("ステータス 完了", true),
            vec!["このメモのステータス: 完了"]
        );
        assert_eq!(labels("error", false), vec!["エラーの記録を開く"]);
    }

    #[test]
    fn shows_by_state() {
        // 表の操作は、カーソルが表の中にあるときだけ。Box 連携は Box Drive の中のメモだけ
        let tables = COMMANDS.iter().filter(|c| c.when == When::Table).count();
        let in_table = Ctx {
            in_table: true,
            ..editing()
        };
        assert_eq!(
            matches("", &in_table, &[]).len() - matches("", &editing(), &[]).len(),
            tables
        );
        assert!(labels("box", true).is_empty());
        let in_box = Ctx {
            in_box: true,
            ..editing()
        };
        assert_eq!(labels_in("box", &in_box).len(), 2);
        // 閲覧専用・お気に入り・分割・記号の表示は、今の状態の反対だけを出す
        assert_eq!(labels("閲覧専用", true), vec!["閲覧専用にする"]);
        let locked = Ctx {
            locked: true,
            ..editing()
        };
        assert_eq!(
            labels_in("閲覧専用", &locked),
            vec!["閲覧専用を解除（編集できるようにする）"]
        );
        assert_eq!(
            labels("お気に入り", true),
            vec!["このメモをお気に入りに追加"]
        );
        assert_eq!(labels("分割", true), vec!["画面を右に分割"]);
        let split = Ctx {
            split: true,
            ..editing()
        };
        assert_eq!(
            labels_in("ペイン", &split),
            vec!["このタブをもう一方のペインへ移動", "もう一方のペインへ移る"]
        );
        assert_eq!(labels("記号", true), vec!["Markdown の記号を常に表示する"]);
        assert_eq!(
            labels("状態の帯", true),
            vec!["状態の帯を表示する（保存の状態・文字数を下の帯に）"]
        );
        let bar = Ctx {
            status_bar: true,
            ..editing()
        };
        assert_eq!(
            labels_in("状態の帯", &bar),
            vec!["状態の帯を隠す（文字数などは右下に重ねて出す）"]
        );
    }

    #[test]
    fn hides_memo_commands_without_memo() {
        assert!(!labels("保存", false).contains(&"保存"));
        assert_eq!(
            labels("新規メモ", false),
            vec![
                "新規メモ（名前・保存先は保存時に決める）",
                "新規メモ（名前を決めて作成）",
                "テンプレートから新規メモ…"
            ]
        );
    }

    #[test]
    fn sharing_shows_only_share_commands() {
        let c = Ctx {
            sharing: true,
            ..editing()
        };
        let shown = labels_in("", &c);
        assert!(shown.contains(&"共有モードを終了"));
        assert!(shown.contains(&"文書内を検索"));
        assert!(shown.contains(&"テーマを選ぶ…"));
        // 編集・設定・新規メモなど、共有中に見せると困るもの・書き換えるものは出さない
        for hidden in [
            "保存",
            "新規メモ（名前・保存先は保存時に決める）",
            "設定を開く",
            "タグの名前を変える…",
        ] {
            assert!(!shown.contains(&hidden), "{hidden}");
        }
        assert!(COMMANDS.iter().filter(|e| e.shown(&c)).all(|e| e.share));
        // 語を打ったときだけ出す候補も、テーマ・形のほかは出さない
        let subs = [
            Sub::Template {
                memo: 0,
                title: "議事録".into(),
            },
            Sub::Theme {
                key: "light",
                name: "Light",
            },
        ];
        let hits = matches("テ", &c, &subs);
        assert!(!hits.contains(&COMMANDS.len()));
        assert!(hits.contains(&(COMMANDS.len() + 1)));
    }

    #[test]
    fn subs_follow_their_command() {
        let subs = vec![
            Sub::Template {
                memo: 3,
                title: "議事録".into(),
            },
            Sub::RenameTag {
                tag: "会議".into(),
                memos: 2,
            },
            Sub::Shape {
                key: "block",
                name: "ブロック",
            },
        ];
        // 何も打っていなければ、テンプレートごと・タグごとの候補は出さない。形の切り替えは出す（テーマの項目の後ろ）
        let all = matches("", &editing(), &subs);
        assert!(!all.contains(&COMMANDS.len()));
        let shape = all.iter().position(|&i| i == COMMANDS.len() + 2).unwrap();
        assert_eq!(
            pick(all[shape - 1], &subs).map(|p| match p {
                Pick::Command(c) => c.label,
                Pick::Sub(_) => "",
            }),
            Some("テーマを選ぶ…")
        );
        // 段を選ぶコマンドで入力欄に入れる文字は、Electron 版と同じ（palette.js 51・93 行、tagrename.js 190 行）
        assert_eq!(pick_text(Command::PickTemplate), Some(">テンプレート: "));
        assert_eq!(pick_text(Command::PickTheme), Some(">テーマ: "));
        assert_eq!(pick_text(Command::PickTagToRename), Some(">タグの名前: "));
        assert_eq!(pick_text(Command::Save), None);
        // 入れた文字は、コマンドを探す欄で、段ごとの候補の頭の語になる
        for c in [
            Command::PickTemplate,
            Command::PickTheme,
            Command::PickTagToRename,
        ] {
            let text = pick_text(c).unwrap_or_default();
            let (mode, query) = crate::quick_open::Mode::parse(text);
            assert_eq!(mode, crate::quick_open::Mode::Command);
            assert!(
                [TEMPLATE_PREFIX, THEME_PREFIX, TAG_PREFIX].contains(&query),
                "{text}"
            );
        }
        // 「テンプレートから新規メモ…」で入れる語では、テンプレートごとの候補だけ
        let t = matches(TEMPLATE_PREFIX, &editing(), &subs);
        assert_eq!(t, vec![COMMANDS.len()]);
        assert!(matches!(
            pick(t[0], &subs),
            Some(Pick::Sub(Sub::Template { memo: 3, .. }))
        ));
        let g = matches(TAG_PREFIX, &editing(), &subs);
        assert_eq!(g, vec![COMMANDS.len() + 1]);
        assert_eq!(subs[1].label(), "タグの名前: #会議（2 メモ）");
        assert_eq!(subs[2].label(), "形を「ブロック」にする");
        // 親の項目は、語で探せる
        assert_eq!(
            labels("テンプレート", false),
            vec!["テンプレートから新規メモ…"]
        );
        assert_eq!(labels("タグの名前", false), vec!["タグの名前を変える…"]);
    }

    #[test]
    fn install_update_comes_last_once_ready() {
        let subs = [Sub::InstallUpdate {
            version: "0.2.0".into(),
        }];
        // 用意できたら、語を打たなくても一覧の最後（エラーの記録を開くの後ろ）に出す
        let all = matches("", &editing(), &subs);
        assert_eq!(all.last(), Some(&COMMANDS.len()));
        assert_eq!(subs[0].label(), "新しい版（0.2.0）に入れ替えて再起動");
        assert_eq!(
            matches("入れ替えて", &editing(), &subs),
            vec![COMMANDS.len()]
        );
        // 共有モード中は出さない
        let sharing = Ctx {
            sharing: true,
            ..editing()
        };
        assert!(!matches("", &sharing, &subs).contains(&COMMANDS.len()));
    }

    #[test]
    fn toggles_share_a_recent_key() {
        let keys: Vec<_> = COMMANDS
            .iter()
            .filter(|e| e.command == Command::ToggleLock)
            .map(Entry::recent_key)
            .collect();
        assert_eq!(keys, ["lock", "lock"]);
        assert_eq!(COMMANDS[2].recent_key(), COMMANDS[2].label);
    }

    #[test]
    fn prefix_first() {
        // 別名の先頭が一致するもの（template・tab）が、途中に含むものより先に来る（それぞれ一覧の順）
        let l = labels("t", true);
        let at = |label: &str| l.iter().position(|x| *x == label).unwrap();
        assert_eq!(l[0], "テンプレートから新規メモ…");
        assert!(at("タブを閉じる") < at("このメモのパスをコピー"));
    }

    /// 英語でも、段を選ぶコマンドが入力欄に入れる語（pick_text）から「>」を除くと、段ごとの候補の名前の頭と同じ
    /// （違うと、テーマ・テンプレート・タグの候補が絞り込みで消える）
    #[test]
    fn 英語でも段の頭の語がそろう() {
        use crate::i18n::{Lang, tr_in};
        for (cmd, prefix) in [
            (Command::PickTemplate, TEMPLATE_PREFIX),
            (Command::PickTheme, THEME_PREFIX),
            (Command::PickTagToRename, TAG_PREFIX),
        ] {
            let ja = pick_text(cmd).unwrap();
            for lang in [Lang::Ja, Lang::En] {
                let typed = tr_in(lang, ja);
                assert_eq!(
                    typed.strip_prefix('>'),
                    Some(tr_in(lang, prefix)),
                    "{lang:?} {ja}"
                );
            }
            assert!(tr_in(Lang::En, prefix).is_ascii(), "{prefix}");
        }
    }

    /// 英語の名前は、全部のコマンドで表にある（表に無いと、英語の画面に日本語が残る）
    #[test]
    fn 英語の名前が全部のコマンドにある() {
        use crate::i18n::{Lang, tr_in};
        for e in COMMANDS {
            let en = tr_in(Lang::En, e.label);
            let japanese = en
                .chars()
                .any(|c| matches!(c, '\u{3040}'..='\u{30ff}' | '\u{3400}'..='\u{9fff}'));
            assert!(!japanese, "{} → {en}", e.label);
        }
    }
}
