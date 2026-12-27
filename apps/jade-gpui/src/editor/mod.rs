//! メモの編集欄。
//!
//! 本文を行ごとに描き（見えている行だけ）、カーソル・選択・日本語入力（IME）・元に戻す・保存を受け持つ。
//! 表示は閲覧用と同じ行の書式（見出し・コード・太字・リンクなど）で、記号はそのまま見せる。

mod assist;
pub mod autopair;
mod block_nav;
pub mod buffer;
mod cell_edit;
pub mod complete;
mod context_menu;
mod default_keys;
pub mod drag_select;
mod e2e;
pub mod find;
mod find_bar;
pub mod fold;
mod format_bar;
mod image_paste;
mod image_view;
pub mod indent;
mod input;
mod lightbox;
mod line_edit;
pub mod link;
mod link_menu;
pub mod lists;
mod multi;
pub mod outdated;
pub mod page_head;
pub mod preview;
mod render;
mod rich_view;
pub mod save_state;
mod scaled_images;
mod shown_text;
pub mod slash;
mod span_tip;
mod svg_tiles;
pub mod table_edit;
mod table_ops;
mod tags_cache;
mod title_focus;
pub mod transform;
mod vars_dialog;
pub mod visual;

use crate::i18n::tr;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui::{
    App, Bounds, ClipboardItem, Context, ElementInputHandler, EntityInputHandler, EventEmitter,
    FocusHandle, Focusable, KeyBinding, ListAlignment, ListOffset, ListState, MouseButton, Pixels,
    Point, StyledText, TextLayout, UTF16Selection, WeakEntity, Window, actions, anchored, canvas,
    deferred, div, fill, list, point, prelude::*, px, size,
};
use jade_core::save::SaveError;

use self::buffer::{Buffer, Cursors, EditKind, LineSplice, Selection};
pub use self::context_menu::RenameTag;
pub use self::lightbox::lightbox_open;
use self::multi::shift_after;
use crate::doc::{self, DocLine, LineKind, SpanKind};
use crate::text_input::{InputEvent, TextInput};
use crate::{style, theme};

/// メモ内の検索の欄
struct FindBar {
    input: gpui::Entity<TextInput>,
    /// 検索の欄を開いたときの本文の選択（打っている間はここから一致を探し、0 件ならここへ戻す）
    origin: Selection,
    /// 探している語
    query: String,
    /// 一致した所（本文の位置。前から順）
    matches: Vec<Range<usize>>,
    /// 今選んでいる一致の番号
    current: Option<usize>,
    _subscription: gpui::Subscription,
    /// 置換の欄（Ctrl+H で開いたときだけ）
    replace: Option<(gpui::Entity<TextInput>, gpui::Subscription)>,
    /// 探し方（大文字・小文字の区別、正規表現）
    opts: find::FindOpts,
    /// 正規表現が正しくないときの理由
    error: Option<String>,
}

impl FindBar {
    /// 一致を求め直す（正規表現が正しくなければ、一致なしにして理由を残す）
    fn refind(&mut self, text: &str) {
        match find::find_all_with(text, &self.query, self.opts) {
            Ok(m) => {
                self.matches = m;
                self.error = None;
            }
            Err(e) => {
                self.matches = Vec::new();
                self.error = Some(e);
            }
        }
    }
}

actions!(
    editor,
    [
        MoveLeft,
        MoveRight,
        MoveUp,
        MoveDown,
        MoveHome,
        MoveEnd,
        MoveWordLeft,
        MoveWordRight,
        MoveDocStart,
        MoveDocEnd,
        MoveParagraphUp,
        MoveParagraphDown,
        SelectParagraphUp,
        SelectParagraphDown,
        MovePageUp,
        MovePageDown,
        SelectLeft,
        SelectRight,
        SelectUp,
        SelectDown,
        SelectHome,
        SelectEnd,
        SelectWordLeft,
        SelectWordRight,
        SelectDocStart,
        SelectDocEnd,
        SelectPageUp,
        SelectPageDown,
        SelectAll,
        Backspace,
        Delete,
        DeleteWordLeft,
        DeleteWordRight,
        Newline,
        Indent,
        Outdent,
        Undo,
        Redo,
        Copy,
        Cut,
        Paste,
        Save,
        ForceSave,
        ToggleCheck,
        MoveLineUp,
        MoveLineDown,
        DuplicateLineUp,
        DuplicateLineDown,
        DeleteLine,
        UndoSelection,
        RedoSelection,
        SelectLine,
        IndentMore,
        IndentLess,
        CursorMatchingBracket,
        ToggleComment,
        ToggleBlockComment,
        Heading0,
        Heading1,
        Heading2,
        Heading3,
        Heading4,
        BulletList,
        NumberedList,
        CheckList,
        Bold,
        Italic,
        InlineCode,
        Strike,
        InsertLink,
        Find,
        FindNext,
        FindPrev,
        CloseFind,
        CloseCompletion,
        Replace,
        ReplaceAll,
        FindToggleCase,
        FindToggleRegex,
        SelectNextOccurrence,
        SelectAllOccurrences,
        CellNext,
        CellPrev,
        CellCancel,
        CellRowAbove,
        CellRowBelow,
        CellColLeft,
        CellColRight,
        CellSave,
        CellExit,
        CellStay,
        PickLeft,
        PickRight,
        PickUp,
        PickDown,
        PickEnter,
        PickCancel,
        LightboxClose,
        VarsCancel,
        VarsNext,
        VarsPrev,
        TableColLeft,
        TableColRight,
        TableFormat,
        ExitTable,
        FoldHere,
        UnfoldHere,
        FoldAll,
        UnfoldAll,
        AddCursorUp,
        AddCursorDown,
    ]
);

/// 本文の割り当ての文脈。本文の編集欄の中に置いた入力欄（検索・置換の欄）にフォーカスがあるときは外す。
/// 入力欄に割り当ての無いキー（Ctrl+Backspace・Tab・Ctrl+B・Ctrl+Z など）が浅い `Editor` に落ちて、
/// 本文を書き換えないように（Electron 版の検索の欄は CodeMirror の外の `<input>`。find.js 190〜203 行）。
/// `!TextInput` は文脈の並び全体を見る（GPUI の keymap/context.rs の `Not`）
const BODY_KEYS: &str = "Editor && !TextInput";

/// Shift と数字・記号のキーを合わせた割り当て。
/// GPUI（Windows）は Shift と数字・記号のキーを、Shift を外した「Shift 後の文字」で受ける
/// （Ctrl+Shift+[ は `ctrl-{`、日本語配列の Ctrl+Shift+7 は `ctrl-'`）。`KeyBinding::new` のままでは
/// 実際のキーと一致しないので、今のキーボード配列の写し方で、受けるキーの形に直す
fn shifted_symbol_key(
    keys: &str,
    action: impl gpui::Action,
    mapper: &dyn gpui::PlatformKeyboardMapper,
) -> KeyBinding {
    let context = gpui::KeyBindingContextPredicate::parse(BODY_KEYS).expect("固定の名前");
    KeyBinding::load(
        keys,
        Box::new(action),
        Some(Rc::new(context)),
        false,
        None,
        mapper,
    )
    .expect("固定のキー")
}

/// 編集欄のキー割り当て
/// ほかのアプリで書き換わった画像のファイルの、大きさ・向き・中身の見立ての覚えを忘れる（どの編集欄にも共通の覚え）。
/// 編集欄ごとの解いたものは、それぞれの images_changed で捨てる
/// E2E の状態の出口: 写真を解くときに作った画素の入れ物の、いちばん大きい物（バイト。scaled_images.rs）
pub fn e2e_decode_buffer_peak() -> usize {
    scaled_images::e2e_decode_buffer_peak()
}

/// E2E: 拡大表示・画像のタブの図を画素にする前に、ms ミリ秒待たせる（svg_tiles.rs）
pub fn e2e_slow_svg_renders(ms: u64) {
    svg_tiles::e2e_slow_svg_renders(ms);
}

/// E2E の状態の出口: 見えていないタブの粗い絵を、小さい絵に持ち替えた記録（svg_tiles.rs）
pub fn e2e_svg_shrinks() -> Vec<[u64; 5]> {
    svg_tiles::e2e_svg_shrinks()
}

pub fn forget_image_files(paths: &[PathBuf]) {
    image_view::forget_sizes(paths);
    scaled_images::forget_kinds(paths);
    crate::image_copy::forget_orientations(paths);
}

pub fn bind_keys(cx: &mut App) {
    let mapper = cx.keyboard_mapper().clone();
    cx.bind_keys(key_bindings(mapper.as_ref()));
}

/// 編集欄のキー割り当ての一覧（テストで GPUI の `Keymap` に入れて、どのキーがどこで効くかを確かめる）
fn key_bindings(mapper: &dyn gpui::PlatformKeyboardMapper) -> Vec<KeyBinding> {
    let c = Some(BODY_KEYS);
    // 入力欄の中でも効いてよい割り当て（本文を書き換えない。Electron 版でも検索の欄で効く）
    let any = Some("Editor");
    vec![
        KeyBinding::new("left", MoveLeft, c),
        KeyBinding::new("right", MoveRight, c),
        KeyBinding::new("up", MoveUp, c),
        KeyBinding::new("down", MoveDown, c),
        KeyBinding::new("home", MoveHome, c),
        KeyBinding::new("end", MoveEnd, c),
        KeyBinding::new("ctrl-left", MoveWordLeft, c),
        KeyBinding::new("ctrl-right", MoveWordRight, c),
        KeyBinding::new("ctrl-home", MoveDocStart, c),
        KeyBinding::new("ctrl-end", MoveDocEnd, c),
        // Ctrl+↑↓: 前・次の行の頭へ（Electron 版は CodeMirror に割り当てが無く、Chromium の既定の動き。R156）
        KeyBinding::new("ctrl-up", MoveParagraphUp, c),
        KeyBinding::new("ctrl-down", MoveParagraphDown, c),
        KeyBinding::new("ctrl-shift-up", SelectParagraphUp, c),
        KeyBinding::new("ctrl-shift-down", SelectParagraphDown, c),
        KeyBinding::new("shift-left", SelectLeft, c),
        KeyBinding::new("shift-right", SelectRight, c),
        KeyBinding::new("shift-up", SelectUp, c),
        KeyBinding::new("shift-down", SelectDown, c),
        KeyBinding::new("shift-home", SelectHome, c),
        KeyBinding::new("shift-end", SelectEnd, c),
        KeyBinding::new("ctrl-shift-left", SelectWordLeft, c),
        KeyBinding::new("ctrl-shift-right", SelectWordRight, c),
        KeyBinding::new("ctrl-shift-home", SelectDocStart, c),
        KeyBinding::new("ctrl-shift-end", SelectDocEnd, c),
        KeyBinding::new("pageup", MovePageUp, c),
        KeyBinding::new("pagedown", MovePageDown, c),
        KeyBinding::new("shift-pageup", SelectPageUp, c),
        KeyBinding::new("shift-pagedown", SelectPageDown, c),
        KeyBinding::new("ctrl-a", SelectAll, c),
        KeyBinding::new("backspace", Backspace, c),
        KeyBinding::new("delete", Delete, c),
        KeyBinding::new("ctrl-backspace", DeleteWordLeft, c),
        KeyBinding::new("ctrl-delete", DeleteWordRight, c),
        KeyBinding::new("enter", Newline, c),
        KeyBinding::new("tab", Indent, c),
        KeyBinding::new("shift-tab", Outdent, c),
        KeyBinding::new("ctrl-z", Undo, c),
        KeyBinding::new("ctrl-y", Redo, c),
        KeyBinding::new("ctrl-shift-z", Redo, c),
        KeyBinding::new("ctrl-c", Copy, c),
        KeyBinding::new("ctrl-x", Cut, c),
        KeyBinding::new("ctrl-v", Paste, c),
        KeyBinding::new("ctrl-s", Save, any),
        // タイトルの欄（app/render.rs）でも保存する
        KeyBinding::new("ctrl-s", Save, Some("TitleField")),
        KeyBinding::new("ctrl-shift-s", ForceSave, any),
        // メモ内の検索（検索欄にいても効くよう、FindBar の中でも同じキーにする）
        KeyBinding::new("ctrl-enter", ToggleCheck, c),
        KeyBinding::new("alt-up", MoveLineUp, c),
        KeyBinding::new("alt-down", MoveLineDown, c),
        KeyBinding::new("shift-alt-up", DuplicateLineUp, c),
        KeyBinding::new("shift-alt-down", DuplicateLineDown, c),
        KeyBinding::new("ctrl-shift-k", DeleteLine, c),
        // CodeMirror の既定のキー（R47。Electron 版の本文の defaultKeymap・historyKeymap）
        KeyBinding::new("ctrl-u", UndoSelection, c),
        KeyBinding::new("alt-u", RedoSelection, c),
        KeyBinding::new("shift-backspace", Backspace, c),
        KeyBinding::new("alt-l", SelectLine, c),
        KeyBinding::new("ctrl-]", IndentMore, c),
        KeyBinding::new("ctrl-[", IndentLess, c),
        // Ctrl+Shift+\: GPUI は Shift と VK_OEM_5（英語配列の \・日本語配列の ¥）を ctrl-| で渡す。
        // \ をキーボードの写しにかけると、日本語配列では \ も出す ろ キーの ctrl-_ になり、¥ で効かない
        KeyBinding::new("ctrl-|", CursorMatchingBracket, c),
        KeyBinding::new("ctrl-/", ToggleComment, c),
        // CodeMirror の "Alt-A" は、大文字の A なので Shift つき（@codemirror/commands の defaultKeymap。R157）
        KeyBinding::new("shift-alt-a", ToggleBlockComment, c),
        KeyBinding::new("ctrl-alt-0", Heading0, c),
        KeyBinding::new("ctrl-alt-1", Heading1, c),
        KeyBinding::new("ctrl-alt-2", Heading2, c),
        KeyBinding::new("ctrl-alt-3", Heading3, c),
        KeyBinding::new("ctrl-alt-4", Heading4, c),
        shifted_symbol_key("ctrl-shift-7", NumberedList, mapper),
        shifted_symbol_key("ctrl-shift-8", BulletList, mapper),
        shifted_symbol_key("ctrl-shift-9", CheckList, mapper),
        KeyBinding::new("ctrl-b", Bold, c),
        KeyBinding::new("ctrl-i", Italic, c),
        KeyBinding::new("ctrl-e", InlineCode, c),
        KeyBinding::new("ctrl-shift-x", Strike, c),
        // アプリ全体の Ctrl+K（検索へ）より、編集欄の中ではこちらが優先される
        KeyBinding::new("ctrl-k", InsertLink, c),
        KeyBinding::new("ctrl-f", Find, any),
        KeyBinding::new("ctrl-h", Replace, any),
        KeyBinding::new("ctrl-h", Replace, Some("FindBar > TextInput")),
        // 置換の欄で Ctrl+Alt+Enter: すべて置換（VS Code と同じキー）
        KeyBinding::new("ctrl-alt-enter", ReplaceAll, Some("FindBar > TextInput")),
        // 検索の欄の Alt+C（大文字・小文字を区別）・Alt+R（正規表現）。Electron 版の find.js
        KeyBinding::new("alt-c", FindToggleCase, Some("FindBar > TextInput")),
        KeyBinding::new("alt-r", FindToggleRegex, Some("FindBar > TextInput")),
        KeyBinding::new("f3", FindNext, any),
        KeyBinding::new("shift-f3", FindPrev, any),
        KeyBinding::new("shift-enter", FindPrev, Some("FindInput > TextInput")),
        // 置換の欄の Shift+Enter は、Enter と同じく置換（find.js 203 行。本文の ExitTable を当てない）
        KeyBinding::new(
            "shift-enter",
            crate::text_input::Submit,
            Some("ReplaceInput > TextInput"),
        ),
        KeyBinding::new("escape", CloseFind, Some("FindBar > TextInput")),
        KeyBinding::new("tab", find_bar::SwitchField, Some("FindBar > TextInput")),
        KeyBinding::new(
            "shift-tab",
            find_bar::SwitchField,
            Some("FindBar > TextInput"),
        ),
        KeyBinding::new("escape", CloseCompletion, c),
        // 複数カーソル（Electron 版・VS Code と同じキー）
        // 表示中の表のセルの編集（編集中は編集欄の割り当てを外し、これだけにする）
        KeyBinding::new("tab", CellNext, Some("CellEdit > TextInput")),
        KeyBinding::new("shift-tab", CellPrev, Some("CellEdit > TextInput")),
        KeyBinding::new("escape", CellCancel, Some("CellEdit > TextInput")),
        KeyBinding::new("shift-alt-up", CellRowAbove, Some("CellEdit > TextInput")),
        KeyBinding::new("shift-alt-down", CellRowBelow, Some("CellEdit > TextInput")),
        KeyBinding::new("shift-alt-left", CellColLeft, Some("CellEdit > TextInput")),
        KeyBinding::new(
            "shift-alt-right",
            CellColRight,
            Some("CellEdit > TextInput"),
        ),
        KeyBinding::new("shift-enter", CellExit, Some("CellEdit > TextInput")),
        KeyBinding::new("ctrl-s", CellSave, Some("CellEdit > TextInput")),
        // ↑↓・PageUp・PageDown は入力欄の中で止める（Electron 版の入力欄と同じ。素通りするとアプリの割り当て（一覧の移り）に
        //   届き、セルの編集が確定せずに閉じて、打った字が消えた）
        // セルの入力欄は折り返すので（text_input の set_wrap）、↑↓ は見えている行の間を動き、1 段目の ↑・最後の段の ↓ は
        //   動かない（前の 1 行の欄の CellStay と同じく、ほかへ素通りさせない）。Home・End は見えている行の頭と尻（TextInput の
        //   割り当てのまま）、Ctrl+Home・Ctrl+End は値の頭と尻。ほかの入力欄の割り当ては変えない
        KeyBinding::new(
            "up",
            crate::text_input::LineUp,
            Some("CellEdit > TextInput"),
        ),
        KeyBinding::new(
            "down",
            crate::text_input::LineDown,
            Some("CellEdit > TextInput"),
        ),
        KeyBinding::new(
            "shift-up",
            crate::text_input::SelectLineUp,
            Some("CellEdit > TextInput"),
        ),
        KeyBinding::new(
            "shift-down",
            crate::text_input::SelectLineDown,
            Some("CellEdit > TextInput"),
        ),
        KeyBinding::new(
            "shift-home",
            crate::text_input::SelectHome,
            Some("CellEdit > TextInput"),
        ),
        KeyBinding::new(
            "shift-end",
            crate::text_input::SelectEnd,
            Some("CellEdit > TextInput"),
        ),
        KeyBinding::new(
            "ctrl-home",
            crate::text_input::DocHome,
            Some("CellEdit > TextInput"),
        ),
        KeyBinding::new(
            "ctrl-end",
            crate::text_input::DocEnd,
            Some("CellEdit > TextInput"),
        ),
        KeyBinding::new(
            "ctrl-shift-home",
            crate::text_input::SelectDocHome,
            Some("CellEdit > TextInput"),
        ),
        KeyBinding::new(
            "ctrl-shift-end",
            crate::text_input::SelectDocEnd,
            Some("CellEdit > TextInput"),
        ),
        KeyBinding::new("pageup", CellStay, Some("CellEdit > TextInput")),
        KeyBinding::new("pagedown", CellStay, Some("CellEdit > TextInput")),
        // /表 の大きさの選択（出している間は、編集欄の割り当ての代わりにこれを使う）
        KeyBinding::new("left", PickLeft, Some("TablePick")),
        KeyBinding::new("right", PickRight, Some("TablePick")),
        KeyBinding::new("up", PickUp, Some("TablePick")),
        KeyBinding::new("down", PickDown, Some("TablePick")),
        KeyBinding::new("enter", PickEnter, Some("TablePick")),
        KeyBinding::new("escape", PickCancel, Some("TablePick")),
        // 画像の拡大表示（出している間は、編集欄の割り当ての代わりにこれを使う。＋ − 0 1 は打った文字で受ける）
        KeyBinding::new("escape", LightboxClose, Some("Lightbox")),
        // 変数付きコピーの窓（出している間は、編集欄の割り当ての代わりにこれを使う）
        KeyBinding::new("escape", VarsCancel, Some("VarsDialog > TextInput")),
        KeyBinding::new("escape", VarsCancel, Some("VarsDialog")),
        KeyBinding::new("tab", VarsNext, Some("VarsDialog > TextInput")),
        KeyBinding::new("shift-tab", VarsPrev, Some("VarsDialog > TextInput")),
        KeyBinding::new("tab", VarsNext, Some("VarsDialog > VarsChoice")),
        KeyBinding::new("shift-tab", VarsPrev, Some("VarsDialog > VarsChoice")),
        // 表（Electron 版と同じキー。表の外では何もしない）
        KeyBinding::new("shift-alt-left", TableColLeft, c),
        KeyBinding::new("shift-alt-right", TableColRight, c),
        KeyBinding::new("shift-alt-f", TableFormat, c),
        KeyBinding::new("shift-enter", ExitTable, c),
        // 折りたたみ（Electron 版と同じキー）
        shifted_symbol_key("ctrl-shift-[", FoldHere, mapper),
        shifted_symbol_key("ctrl-shift-]", UnfoldHere, mapper),
        KeyBinding::new("ctrl-alt-[", FoldAll, c),
        KeyBinding::new("ctrl-alt-]", UnfoldAll, c),
        KeyBinding::new("ctrl-d", SelectNextOccurrence, c),
        KeyBinding::new("ctrl-shift-l", SelectAllOccurrences, c),
        KeyBinding::new("ctrl-alt-up", AddCursorUp, c),
        KeyBinding::new("ctrl-alt-down", AddCursorDown, c),
    ]
}

/// 編集欄が出すイベント
#[derive(Debug, Clone)]
pub enum EditorEvent {
    /// 中身・未保存の状態が変わった
    Changed,
    Saved,
    /// 他のアプリで更新されていたので保存しなかった（Ctrl+Shift+S で上書き）
    Conflict,
    SaveFailed(String),
    /// 保存はできたが、前の版を履歴に残せなかった（版は保存の後に履歴のスレッドで書くので、Saved の後に来る。R162）
    HistoryFailed(String),
    /// 裏で書いていた保存（とほかの書き込み）が全部終わった（書き終えるのを待っていた操作を続ける。R162 の 3）
    WriteSettled,
    /// エクスプローラーから落とした .md を、タブで開く（app/loose.rs）
    OpenDocs(Vec<PathBuf>),
    /// 書いている間の読み直しを当てずに捨てた。一覧を読み直して、その間のほかのアプリの書き換えを当てる（R162 の 3）
    RereadDisk,
    /// Ctrl+クリックで、リンク・タグを開く
    OpenSpan(SpanKind),
    /// 画面下に出すお知らせ（置換した数など）
    Notice(String),
    /// 画面の状態として覚えるものが変わった（変数付きコピーの値など。アプリが ui-state.json に書く）
    RememberUi,
    /// 閲覧専用のタブで書き換えようとした（閲覧専用にしてから最初の 1 回だけ）
    LockedInput,
    /// 同じメモの中で、`from` から `to` へ飛んだ（脚注など。アプリが戻る・進むの履歴に記録する）
    Jumped {
        from: usize,
        to: usize,
    },
    /// 画像のタブの右クリックで、ファイルの項目を選んだ（アプリが、一覧のファイルの右クリックと同じことをする）
    ImageFileAct(ImageFileAct),
    /// リンクのプレビューの中身がほしい（アプリが求めて `show_preview_content` で返す。返さなければ出さない）。
    /// 中身を編集欄の update の中で、アプリの物を読む呼び返しで求めると、リンク先が自分のメモのとき、update の中の
    /// 自分を読んで落ちた（2.6.0）。知らせは update の後に届くので、アプリはどの編集欄も読める
    WantPreview {
        target: jade_core::links::WikiTarget,
        /// 頼んだ時のマウスの番号（返事が来るまでにマウスが動いていたら出さない）
        seq: u64,
    },
}

/// 画像のタブの右クリックの、ファイルの項目（Electron 版の fileviewer/index.js 122〜131 行。一覧の行の右クリックと同じ並び）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageFileAct {
    OpenExternal,
    Reveal,
    BoxOpen,
    BoxCopy,
    CopyPath,
}

/// [[メモ名# の補完で、メモ名（リンク先の書き方のまま）から見出しの一覧を求めるもの
pub type HeadingSource = Rc<dyn Fn(&str) -> Vec<String>>;

/// リンクのプレビューに出すもの（Electron 版の linkpreview.js の contentOf と同じ）
pub enum PreviewContent {
    /// まだ無いメモ（クリックで作る）
    Missing,
    Memo {
        /// 題（メモ名。見出し付きなら `メモ名 › 見出し`）
        title: String,
        /// メモのフォルダ（題の右に出す）
        folder: String,
        /// 画像を探すときの、メモの実際のファイル
        path: PathBuf,
        /// 出す本文（見出し付きならその節。開いているタブに未保存の編集があれば、その内容）
        text: String,
        /// 見出しが見つかったか（見出しの指定が無ければ true）
        found: bool,
    },
}

/// 出しているリンクのプレビュー
struct LinkPreview {
    /// リンクの位置（小窓はその左端・下端に合わせる）
    pos: Bounds<Pixels>,
    /// 出しているリンク（題のクリックで開く先）
    target: jade_core::links::WikiTarget,
    /// 題・フォルダ・見出しが見つからないときの注記（まだ無いメモなら None）
    head: Option<(String, String, bool)>,
    /// リンクの当たりの枠（小窓を閉じる見張りが「リンクに乗っている」と見る範囲。折り返したリンクは、本文の左の端から右の端まで）。
    /// 置き方に使う `pos` は始まりの字の左・上・下だけを見るので、当たりの枠とは別に持つ
    hit: Bounds<Pixels>,
    /// 中身を本文と同じ見た目で描く、読むだけの編集欄（まだ無いメモなら None）
    body: Option<gpui::Entity<Editor>>,
    /// 中身の一覧の自然な高さ（描いた中身の高さ。上限で止める。中身の欄の上下の余白 14px は含まない）
    body_h: Pixels,
    /// 小窓の、中身の欄を除いた高さ（題・注記・枠線）。描いた小窓の高さから、頼んだ中身の欄の高さを引いて求める（描くたびに更新）。
    /// 題の行の高さは形・文字の大きさで変わるので、式で見積もらず、描いた結果を使う（見積もりは、置き方を 12px ほど狂わせた）
    chrome: Rc<Cell<Option<Pixels>>>,
    /// 中身の高さを求めたか（求めるまでは小窓を見せない）
    measured: bool,
    /// マウスが小窓の上にあるか（その間は閉じない）
    hovered: bool,
    /// 中の編集欄の知らせと、キーの入力の見張り（閉じると外れる）
    _subscriptions: Vec<gpui::Subscription>,
}

/// 画像の行のファイルの場所を求めるもの
type ImageResolver = Rc<dyn Fn(&crate::image::ImageRef) -> Option<PathBuf>>;

/// カーソルの前の字が作る補完の形（assist.rs の completion_query）
struct CompletionQuery<'a> {
    kind: CompletionKind,
    /// 置き換えを始める位置（本文の位置）
    start: usize,
    /// 検索語
    q: &'a str,
    /// 見出しの補完のときの、リンク先のメモ名（ほかの種類では空）
    target: &'a str,
}

/// 補完の種類
#[derive(Clone, Copy, PartialEq, Eq)]
enum CompletionKind {
    /// `[[` のメモ名
    Link,
    /// `#` のタグ
    Tag,
    /// `[[メモ名#` の見出し
    Heading,
    /// `/` の書式の一覧
    Slash,
}

/// 出している補完
struct Completion {
    kind: CompletionKind,
    /// 置き換えを始める位置（`[[` の直後か、`#` の位置）
    start: usize,
    /// 見出しの補完のときの、リンク先のメモの見出し
    headings: Vec<String>,
    /// 候補（link_names・tag_names・headings・slash::COMMANDS の添字。よく合う順）
    items: Vec<usize>,
    cursor: usize,
    /// 一覧のスクロール（キーで選ぶ候補を動かしたら、見える所へ送る）
    scroll: gpui::ScrollHandle,
    /// 窓を行の上に出しているか（初めに描いた時に決め、同じ補完の間は保つ。assist.rs の completion_place）
    above: std::cell::Cell<Option<bool>>,
    /// 一覧の 1 行の高さ（前に描いた一覧の高さ ÷ 候補の数）。打つたびに補完を作り直し、スクロールの枠が空に戻るので、
    /// 作り直した後の初めの描画は、これと候補の数から一覧の高さを出して、向きを決める（assist.rs の render_completion）
    row_h: std::cell::Cell<Option<Pixels>>,
}

/// ヘルプのタブの名前。編集欄の `file` にもこの名前を使う（ファイルではないので、一覧・保存の対象にならない）
pub const HELP_KEY: &str = "ヘルプ";

/// 描いた後の確かめが、描いていないカーソルの行を欄の中へ送った記録（input.rs の reveal_undrawn。R219）
#[derive(Clone, Copy, Debug)]
struct UndrawnReveal {
    /// 送ったときの（本文の版, カーソル）。違えば、ほかの操作が先に来たので使わない
    key: (u64, usize),
    /// 送った回数
    tries: u8,
    /// 行が欄の下にあった（上にあったなら false）
    below: bool,
}

pub struct Editor {
    focus_handle: FocusHandle,
    /// 本文の画像を読み込んで持つ入れ物（編集欄が消えると、画像も捨てる。render.rs の Render）
    decoded_images: gpui::Entity<gpui::RetainAllImageCache>,
    /// 本文の画像を、描く大きさに縮めて読む入れ物（scaled_images.rs。閉じたら捨てる）
    scaled_images: gpui::Entity<scaled_images::ScaledImages>,
    /// 拡大表示・画像のタブの SVG の、粗い絵と細かい絵（svg_tiles.rs。閉じたら捨てる）
    svg_tiles: gpui::Entity<svg_tiles::SvgTiles>,
    /// ほかのアプリで書き換わった画像のファイル（次に描くときに、入れ物から外して解き直す。lightbox.rs の drop_stale_images）
    stale_images: Vec<PathBuf>,
    buffer: Buffer,
    /// 主のカーソル（選択）
    selection: Selection,
    /// 足したカーソル（Ctrl+D・Alt+クリックなど。主のカーソルは含まない）
    extra: Vec<Selection>,
    /// 自動で入れた閉じる記号（飛び越えるのは、これだけ）
    auto_closers: autopair::AutoClosers,
    /// Ctrl+U / Alt+U の選択の履歴（描くたびに今の選択を伝える）
    selection_history: default_keys::SelectionHistory,
    /// 本文からフォーカスが外れたら補完を閉じる購読（最初の描画で付ける。窓が要るため）
    blur_watch: Option<gpui::Subscription>,
    /// Shift+Alt+ドラッグの矩形選択を始めた位置（行, 行頭からの文字数）
    rect_anchor: Option<(usize, usize)>,
    /// 左ボタンを押している間（ドラッグで選んでいる間）、記号を見せ続ける行（押す前にカーソルがあった行）。
    /// 押していなければ None（その行にカーソルがあるかで決める）
    frozen_reveal: Option<std::collections::HashSet<usize>>,
    /// 閲覧専用で、表のセル・罫線の上で押して始めた選択の始め（anchor）。選択の始めがこれと同じ間は、表の見た目のまま
    /// セルの文字を選んでいる（Electron 版はブラウザが選ぶ。table.js 341 行）。表の外で押した選択（CodeMirror が選ぶ）と分ける
    cell_select_from: Option<usize>,
    /// この描画で描いた表の行（本文の行の番号 → 行の枠。上下の余白を含む）。表の上の点を、表の上半分か下半分かで読むのに使う
    /// （render の初めに空にし、表の行が描かれるときに入れる。R167 の追いレビュー）
    table_rows: Rc<RefCell<HashMap<usize, Bounds<Pixels>>>>,
    /// 折り返しの位置にあるカーソルのうち、前の段の終わりに描くもの（End で段の終わりへ動いたとき・段の右の余白の
    /// クリック。CodeMirror の assoc -1）。ふだんは、折り返しの位置を次の段の頭に描く
    wrap_before: Option<WrapBefore>,
    /// 補完の一覧か /表 のマス目の位置を求められず、次のフレームで描き直したときの（本文の版, カーソル）
    popup_retry: Option<(u64, usize)>,
    /// reveal_caret で見せようとした（本文の版, カーソル）。描いた後の配置で、本当に見えているかを次のコマで確かめる（R138。
    /// input.rs の check_caret_shown）。reveal_caret は &self なので Cell
    reveal_check: std::cell::Cell<Option<(u64, usize)>>,
    /// 前の描画で、フォーカスがあったか（無ければ、どの行も記号を隠して描いている）
    drawn_focused: bool,
    /// 畳んでいる行（始まりの行の番号）。本文は書き換えない（タブの中だけの状態）
    folds: Vec<usize>,
    /// 前の描画で隠した行（上下の移動で飛ばす）
    hidden: Rc<Vec<bool>>,
    /// 表示中の表のセルで編集しているもの
    cell_edit: Option<cell_edit::CellEdit>,
    /// 次の描画で、本文にフォーカスを戻す（窓の無い所でセルの編集を確定したとき。入力欄が消えてフォーカスの行き先が無くなるため）
    refocus: bool,
    /// 表のセルの編集中だったために、ほかのアプリの書き換えを当てずに帯にした（ユーザーの未保存の変更は無かった）。
    /// セルを変えずにやめたら、待たせた読み直しを当てる（cell_edit.rs の finish_cell_edit）
    /// 印を付けたときの本文の版。当てる前に、本文がそれから変わっていないかを確かめる（変わっていれば当てずに帯のまま）
    reload_after_cell: Option<u64>,
    /// `/表` の大きさの選択（列, データ行。出しているときだけ）
    table_pick: Option<(usize, usize)>,
    /// 表の右クリックのメニュー（出した位置, 操作するセルの本文の位置）
    table_menu: Option<(Point<Pixels>, usize)>,
    /// 本文の右クリックのメニュー（出しているときだけ）
    context_menu: Option<context_menu::ContextMenu>,
    /// IME で変換中の範囲
    marked: Option<Range<usize>>,
    lines: Rc<Vec<DocLine>>,
    /// 画像に置き換えられるブロック（図。`lines` を作り直すたびに求め直す）
    rich: Rc<Vec<doc::RichBlock>>,
    /// 描いている最中の図を待つ task（描画のたびに作り直す）
    rich_wait: rich_view::WaitSlot,
    /// HTML ブロックの開け閉めの状態と、最後に撮れた画像
    html: rich_view::HtmlSlot,
    list_state: ListState,
    /// 本文を描いた幅と、その紙の余白（幅が変わったら描き直す。render.rs）
    page_pad: Rc<style::PagePad>,
    /// 紙の頭（題とタグの欄）の高さ（px）。0 なら頭は無い（ヘルプ・取り込み・リンクのプレビュー）。page_head.rs
    head_h: Rc<std::cell::Cell<f32>>,
    /// 本文の下の空き（px。一覧の末尾の、空きだけの項目の高さ）。page_head::tail_space
    tail_h: f32,
    /// 見えている行の文字の配置（行の番号 → 配置）。マウス・IME の位置の計算に使う
    layouts: Rc<RefCell<HashMap<usize, LineLayout>>>,
    /// 上下に動くときの、目標の列（文字数）
    goal_col: Option<usize>,
    /// 上下に動くときの、目標の横位置（折り返した行の中で使う）
    goal_x: Option<Pixels>,
    readonly: bool,
    /// 設定によらず、長い行をいつも折り返す（書き留め窓。読むだけの面は readonly で折り返す）。Editor::wraps
    always_wrap: bool,
    /// 折り返さないときの、本文の横のスクロールの量（px。左へずらす量。次に描くときに使う。render/hscroll.rs）。
    /// カーソルを見せる所（reveal_caret）は &self なので Cell
    hscroll: std::cell::Cell<f32>,
    /// 描いたときの本文の横のスクロール（見える所の左の端・幅・ずらした量。行を切る箱が描くたびに書く）
    body_paint: Rc<std::cell::Cell<render::hscroll::Painted>>,
    /// 横に見える所まで送ったかを、描いた後の見張り（check_caret_x）が最後に確かめた（本文の版, 主のカーソル）
    x_checked: std::cell::Cell<Option<(u64, usize)>>,
    /// 折り返さないときの、描いた行の一番広い幅の覚え（横にずらせる量の上限。render/hscroll.rs の Widest）
    widest: std::cell::Cell<render::hscroll::Widest>,
    /// 一番広い幅を測ったときの拡大率（変わったら、測った幅は使えないので忘れる）
    widest_zoom: std::cell::Cell<f32>,
    /// 閲覧専用の切り替えで記号の出る・出ないが変わったので、次に描いた後に、横にずらした量を新しい幅に収める（fit_body_x）
    fit_x: std::cell::Cell<bool>,
    /// 今の行の配置（layouts）を描いた本文の版（違えば、行の番号がずれているかもしれないので、幅を測らない）
    layouts_version: std::cell::Cell<u64>,
    /// 前の描画の後に書き換えた行（今の行の番号の [始め, 終わり)）と、それが 1 回だけの「1 行を 2 行に分けた」書き換え（Enter）か。
    /// 描くたびに忘れる。まだ描いていない新しい行にカーソルが行ったとき、どう見せるかを決める（input.rs の reveal_caret_from。R219）
    edited: std::cell::Cell<Option<(usize, usize, bool)>>,
    /// 描いた後の確かめで、カーソルの行を描いていなかったので、その行を欄の中へ送った記録（R219）。次の確かめで、カーソルを
    /// 送った向きの側の余白の際に合わせ、送った回数の上限を見る
    undrawn: std::cell::Cell<Option<UndrawnReveal>>,
    /// 本文の横のスクロールバーのつまみをドラッグしている間の（押した窓の x, そのときのずらす量）
    body_bar_drag: Option<(f32, f32)>,
    /// 本文の入れ物の左の端の窓の座標（本文の横のスクロールバーを、行を切る箱の下に置くのに使う。描くたびに書く）
    body_root_left: Rc<std::cell::Cell<f32>>,
    /// ドラッグで選ぶ間の自動スクロール（縦と、折り返さないときの横。drag_select.rs の drag_autoscroll）
    drag_scroll: Option<drag_select::DragScroll>,
    /// 自動スクロールを始めた回の番号（止めて始め直したときに、前の回の繰り返しを終わらせる）
    drag_scroll_gen: u64,
    /// ドラッグで選ぶ間に、マウスが押した所から動いたか（押しただけでは自動スクロールを始めない。drag_select.rs の DragMotion）
    drag_motion: Option<drag_select::DragMotion>,
    /// ドラッグで選ぶ間の受け口（render_drag_select）を、最後の描画で描いたか。自動スクロールの 1 回で描き直したときに、描いて
    /// いなければ（タブ・メモを外れて隠れた）ドラッグを終える
    drag_painted: Rc<std::cell::Cell<bool>>,
    /// ↑↓ が見える所の外の隣の行を描くために、その場で描いたとき（vertical）の行の配置。続けて押す ↑↓ が、隣の行を描き直さずに使う
    aside: Option<Rc<input::Aside>>,
    /// コピーを見た目どおりの文字にする（ヘルプ。Electron 版の help.js 30 行）
    copy_shown: bool,
    /// 検索の小窓の位置を決める、紙と本文の欄の上端（find_bar.rs）
    find_anchor: Rc<find_bar::FindAnchor>,
    /// 閲覧専用のタブ（うっかり書き換えないよう、編集を受け付けない）
    locked: bool,
    /// 開いてから、ユーザーの字が届いたか（キーを伴わない音声入力なども）
    got_text: bool,
    /// 閲覧専用のときに打とうとしたことを、もう知らせたか（閲覧専用を切り替えるたびに、また一度知らせる）
    lock_notified: bool,
    /// E2E の口（editing.spoil_next_edit）: 次の置き換えの範囲を本文の外に向け、守り（reject_edit）を本当に働かせる。
    /// ふだんは false のまま（E2E の命令でしか立たない）
    e2e_spoil_next: bool,
    /// [[リンク]] の先があるか（無いリンクは薄く出す）
    link_exists: Rc<dyn Fn(&str) -> bool>,
    /// [[ の補完の候補（すべてのメモ）
    link_names: Rc<Vec<complete::LinkName>>,
    /// # の補完の候補（タグと、付いたメモの数）
    tag_names: Rc<Vec<(String, usize)>>,
    /// [[メモ名# の補完で、メモ名から見出しの一覧を求める
    heading_source: HeadingSource,
    /// 中身をアプリに頼んで、返事を待っているプレビュー（頼んだ時のマウスの番号・リンクの位置・リンクの当たりの枠・リンク）
    preview_wanted: Option<(
        u64,
        Bounds<Pixels>,
        Bounds<Pixels>,
        jade_core::links::WikiTarget,
    )>,
    /// マウスを乗せている [[リンク]]（待ってからプレビューを出す）
    hover_link: Option<jade_core::links::WikiTarget>,
    /// マウスがクリックで開ける所（リンク・タグ・脚注の番号）に乗っている。ポインターを指の形にする
    hover_pointer: input::HoverPointer,
    /// コードブロックのコピーのボタンを押した直後（ボタンの行。1.2 秒だけ ✓ にする）
    copy_done: Option<usize>,
    /// 表のセルのコピーのボタンを押した直後（セルの（行, 列）。1.2 秒だけ ✓ にする。コードブロックと同じ）
    cell_copy_done: Option<(usize, usize)>,
    /// リンクのプレビューの中身として使っている編集欄か。一覧の上下に余白（紙の余白）を付けない
    /// （小窓の中身の欄の余白は、親の小窓が .lp-body の padding として付ける。assist.rs の render_link_preview）
    preview_body: bool,
    /// マウスが乗っているリンクの位置（Ctrl を押したときに、その場でプレビューを出す）と、リンクの当たりの枠（hover_hit）
    hover_pos: Bounds<Pixels>,
    hover_hit: Bounds<Pixels>,
    /// Ctrl を押しているか（押した瞬間だけ、乗っているリンクのプレビューを出す）
    ctrl_down: bool,
    hover_seq: u64,
    /// 文字の吹き出しの作り直しの番号（乗っているリンクが変わった・小窓を出したら増やす。render.rs の行の文字の id）
    tip_gen: u64,
    link_preview: Option<LinkPreview>,
    /// 画像の場所の解決の結果（描くたびにファイルを探さないため。読み直しで捨てる）
    image_cache: Rc<RefCell<HashMap<crate::image::ImageTarget, Option<PathBuf>>>>,
    /// 本文の画像の操作（右クリックのメニュー・幅のつまみ・記号を表示して編集）
    image_ui: image_view::ImageUi,
    /// 画像の拡大表示（開いているときだけ）
    lightbox: Option<lightbox::Lightbox>,
    /// 変数付きコピーの窓（出しているときだけ）
    vars_dialog: Option<vars_dialog::VarsDialog>,
    /// 書式ツールバーの「段落の形式」「挿入」の一覧（出しているときだけ）
    format_menu: Option<format_bar::BarMenu>,
    /// 出している [[ の補完
    completion: Option<Completion>,
    /// 仮想パスと実際のファイル（新しいメモは、保存するまで仮の場所）
    pub file: String,
    path: PathBuf,
    /// 入っているフォルダの仮想パス
    pub folder: String,
    /// まだファイルの無い新しいメモ（最初の保存で、本文の 1 行目からファイル名を決める）
    pub is_new: bool,
    /// テンプレートから作った新しいメモのタイトル（あれば、最初の保存でこの名前にする）
    preset_title: Option<String>,
    /// タイトルの欄（Electron 版の .e-title。保存のときにファイル名になる。新しいメモでは preset_title と同じ文字）
    title_input: gpui::Entity<TextInput>,
    _title_sub: gpui::Subscription,
    /// 題の欄の今の文字と、保存済みの題（違えば未保存。Electron 版の isKeyDirty の e.title !== m.title）
    title_text: String,
    title_saved: String,
    /// frontmatter の元の文字（本文だけを編集し、保存のときにそのまま付ける）
    raw_frontmatter: Option<String>,
    /// 編集を始めた時点（前回の保存の後）のファイルの更新日時
    base_updated_ms: Option<f64>,
    /// 最後に保存した（frontmatter を書いた）時刻。これより前に始めた読み直しの中身は当てない（outdated::read_before_save）
    saved_at: Option<std::time::Instant>,
    /// 未保存の編集中に、ほかのアプリでファイルが更新された（編集欄の上に帯を出す）。ファイルの最新の中身
    outdated: Option<outdated::DiskCopy>,
    /// 帯を「このまま編集」で閉じた更新の日時（同じ更新では帯を出し直さない）
    outdated_dismissed_ms: Option<f64>,
    /// 保存を画面のスレッドの外で書いている間の印（書いている版・保存待ち・終わるのを待つ人。R162 の 3。save_state.rs）
    pub(crate) saving: save_state::SaveState,
    /// 本文の倍率（1.0 が 100%）
    zoom: f32,
    /// メモ内の検索の欄（開いているときだけ）
    find: Option<FindBar>,
    /// 最後の保存の結果（本文の下の帯に出す。アプリが保存のお知らせを受けて書く）
    pub last_save: Option<crate::doc_stats::LastSave>,
    /// 文字数・行数を数えた本文の版（版が変わるまで数え直さない。大きなメモで入力が重くならないため）
    stats_cache: std::cell::Cell<Option<(u64, usize, usize)>>,
    /// このメモのタグ（情報パネル。本文か frontmatter が変わるまで作り直さない。tags_cache.rs）
    tags_cache: tags_cache::TagsCache,
    /// カーソルのある、記号のまま出す表の横のスクロール（R78。render/table_scroll.rs）
    table_scroll: Option<render::table_scroll::TableScroll>,
    /// 作りかけの表を描くための行の覚え（table_ops.rs の lines_to_draw）
    loose_lines: Option<table_ops::LooseLines>,
    /// 表の横のスクロールバーのつまみをドラッグしている間（押した位置の x, そのときのずらす量）
    table_bar_drag: Option<(f32, f32)>,
}

impl EventEmitter<EditorEvent> for Editor {}

impl Focusable for Editor {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

/// 編集欄を開くときに渡すもの
pub struct EditorInit {
    pub file: String,
    /// 実際のファイル（新しいメモは、保存先のフォルダの中の仮の名前。保存のときに決め直す）
    pub path: PathBuf,
    pub folder: String,
    pub is_new: bool,
    pub body: String,
    pub raw_frontmatter: Option<String>,
    pub updated_ms: f64,
    /// UTF-8 として読めない部分がある（閲覧だけにして、保存しない）
    pub readonly: bool,
    pub link_exists: Rc<dyn Fn(&str) -> bool>,
    pub heading_source: HeadingSource,
    /// 本文の倍率（1.0 が 100%）
    pub zoom: f32,
}

impl Editor {
    pub fn new(init: EditorInit, cx: &mut Context<Self>) -> Self {
        let buffer = Buffer::new(init.body);
        let lines = Rc::new(doc::layout_with(buffer.text(), false));
        let rich = Rc::new(doc::rich_blocks(&lines));
        // 「-」を付けたコールアウトは、開いたときに閉じておく
        let folds = fold::initial_folds(&lines);
        // タイトルの欄は、開いたメモのファイル名（拡張子を除く）。新しいメモは空（「無題」）
        let title = if init.is_new {
            String::new()
        } else {
            init.path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default()
        };
        let title_input = cx.new(|cx| {
            // 空のときの字は鍵で持ち、描くときに引く（設定で言語を替えたときも追う）
            let mut i = TextInput::new("", cx);
            i.set_placeholder_key(crate::i18n::n_("無題"));
            i.set_bare();
            // 「無題」は補助の色を .6 に薄くする（style.css 511 行の .e-title::placeholder）
            i.set_placeholder_opacity(0.6);
            i.set_text(title.clone(), cx);
            i
        });
        // 題を打ったら未保存にする（タブの印・閉じるときの確認）。新しいメモは、打った題で最初に保存する（空なら本文の 1 行目から）
        let title_sub = cx.subscribe(&title_input, |this, _, e: &InputEvent, cx| {
            if let InputEvent::Changed(text) = e
                && *text != this.title_text
            {
                this.title_text = text.clone();
                if this.is_new {
                    let t = text.trim();
                    this.preset_title = (!t.is_empty()).then(|| t.to_owned());
                }
                cx.emit(EditorEvent::Changed);
                cx.notify();
            }
        });
        Self {
            focus_handle: cx.focus_handle(),
            decoded_images: gpui::RetainAllImageCache::new(cx),
            scaled_images: scaled_images::ScaledImages::new(cx),
            svg_tiles: svg_tiles::SvgTiles::new(cx),
            stale_images: Vec::new(),
            // 一覧は行の数と、末尾の空きの項目 1 つ（render.rs）
            list_state: ListState::new(lines.len() + 1, ListAlignment::Top, px(800.)),
            page_pad: Rc::default(),
            head_h: Rc::default(),
            tail_h: 0.,
            lines,
            rich,
            rich_wait: Rc::default(),
            html: Rc::default(),
            buffer,
            selection: Selection::default(),
            extra: Vec::new(),
            rect_anchor: None,
            frozen_reveal: None,
            cell_select_from: None,
            table_rows: Rc::default(),
            wrap_before: None,
            popup_retry: None,
            reveal_check: std::cell::Cell::new(None),
            drawn_focused: false,
            folds,
            hidden: Rc::default(),
            cell_edit: None,
            refocus: false,
            reload_after_cell: None,
            table_pick: None,
            table_menu: None,
            context_menu: None,
            marked: None,
            layouts: Rc::default(),
            goal_col: None,
            auto_closers: Default::default(),
            selection_history: Default::default(),
            blur_watch: None,
            goal_x: None,
            readonly: init.readonly,
            always_wrap: false,
            hscroll: Default::default(),
            body_paint: Rc::default(),
            x_checked: Default::default(),
            widest: Default::default(),
            widest_zoom: Default::default(),
            fit_x: Default::default(),
            layouts_version: std::cell::Cell::new(u64::MAX),
            edited: Default::default(),
            undrawn: Default::default(),
            body_bar_drag: None,
            body_root_left: Rc::default(),
            drag_scroll: None,
            drag_scroll_gen: 0,
            drag_motion: None,
            drag_painted: Rc::default(),
            aside: None,
            copy_shown: false,
            find_anchor: Rc::default(),
            locked: false,
            got_text: false,
            lock_notified: false,
            e2e_spoil_next: false,
            link_exists: init.link_exists,
            link_names: Rc::default(),
            tag_names: Rc::default(),
            heading_source: init.heading_source,
            preview_wanted: None,
            hover_link: None,
            hover_pointer: input::HoverPointer::default(),
            copy_done: None,
            cell_copy_done: None,
            preview_body: false,
            hover_pos: Bounds::default(),
            hover_hit: Bounds::default(),
            ctrl_down: false,
            hover_seq: 0,
            tip_gen: 0,
            link_preview: None,
            image_cache: Rc::default(),
            image_ui: image_view::ImageUi::default(),
            lightbox: None,
            vars_dialog: None,
            format_menu: None,
            completion: None,
            file: init.file,
            path: init.path,
            folder: init.folder,
            is_new: init.is_new,
            preset_title: None,
            title_input,
            _title_sub: title_sub,
            title_text: title.clone(),
            title_saved: title,
            raw_frontmatter: init.raw_frontmatter,
            base_updated_ms: (!init.is_new).then_some(init.updated_ms),
            saved_at: None,
            outdated: None,
            saving: save_state::SaveState::default(),
            outdated_dismissed_ms: None,
            zoom: init.zoom,
            find: None,
            last_save: None,
            stats_cache: std::cell::Cell::new(None),
            tags_cache: Default::default(),
            table_scroll: None,
            loose_lines: None,
            table_bar_drag: None,
        }
    }

    /// 本文の文字数・行数と、選んでいる文字数（すべてのカーソルの選択の合計）
    pub fn doc_stats(&self) -> (usize, usize, usize) {
        let version = self.buffer.version();
        let (chars, lines) = match self.stats_cache.get() {
            Some((v, c, l)) if v == version => (c, l),
            _ => {
                let text = self.buffer.text();
                let c = crate::doc_stats::count_chars(text);
                let l = crate::doc_stats::count_lines(text);
                self.stats_cache.set(Some((version, c, l)));
                (c, l)
            }
        };
        let (all, _) = self.cursors().sorted();
        let text = self.buffer.text();
        let selected = all
            .iter()
            .filter(|s| !s.is_empty())
            .map(|s| crate::doc_stats::count_chars(&text[s.range()]))
            .sum();
        (chars, lines, selected)
    }

    /// 開いてから、ユーザーの字が届いたか
    pub fn got_text(&self) -> bool {
        self.got_text
    }

    /// 閲覧専用か
    pub fn is_locked(&self) -> bool {
        self.locked
    }

    /// 設定によらず、長い行をいつも折り返す（書き留め窓）
    pub fn set_always_wrap(&mut self) {
        self.always_wrap = true;
    }

    /// カーソルの無い行でも記号を見せるか（設定の「記号を常に表示する」と、閲覧専用か。preview::always_marks）。
    /// 編集欄の中では、設定（preview::show_marks）を直に見ず、これを使う
    pub(super) fn always_marks(&self) -> bool {
        preview::always_marks(preview::show_marks(), self.readonly || self.locked)
    }

    /// 長い行を枠の中で折り返すか。読むだけの面（ヘルプ・履歴の中身など。readonly）と書き留め窓はいつも折り返し、
    /// ほかは設定（preview::line_wrap）に従う。閲覧専用に切り替えたメモ（locked）は、ふつうのメモなので設定に従う
    pub fn wraps(&self) -> bool {
        self.readonly || self.always_wrap || preview::line_wrap()
    }

    /// 窓の x（前の描画の行の配置の位置）を、本文の横のスクロールによらない本文の座標にする（上下の移動で保つ横の位置）。
    /// 折り返すときは、ずらす量が 0 のままなので、左の端だけを引く（行き来すれば元に戻る）
    fn content_x(&self, window_x: Pixels) -> Pixels {
        let p = self.body_paint.get();
        px(render::hscroll::to_content(
            window_x.into(),
            p.left,
            p.offset,
        ))
    }

    /// 本文の座標を、前の描画の行の配置での窓の x にする（content_x の逆）
    fn window_x(&self, content_x: Pixels) -> Pixels {
        let p = self.body_paint.get();
        px(render::hscroll::to_window(
            content_x.into(),
            p.left,
            p.offset,
        ))
    }

    /// 折り返さないとき、窓の x にあるカーソルが見えるよう、本文の横のスクロールを最小だけ動かす（CodeMirror 6 の
    /// scrollIntoView の x）。動かしたら true。まだ折り返さない形で描いていなければ何もしない
    fn follow_caret_x(&self, caret_window_x: Pixels) -> bool {
        let p = self.body_paint.get();
        if self.wraps() || p.width <= 0. {
            return false;
        }
        let caret = render::hscroll::to_content(caret_window_x.into(), p.left, p.offset);
        let now = self.hscroll.get();
        // 中身の幅（一番広い行の尻 ＋ 2px）より右へは送らない。行末のカーソルは、右の端から 5px ではなく 2px の所に来る
        //   （CodeMirror 6 の scrollIntoView も、ブラウザが scrollLeft を中身の幅で止める）
        self.observe_widest();
        let to = render::hscroll::follow(now, caret, render::hscroll::MARGIN, p.width).min(
            render::hscroll::body_max(self.widest.get().width, caret, p.width),
        );
        // 1px より小さいずれは動かさない（字の幅の端数で、行ったり来たりしない）
        if (to - now).abs() < 1. {
            return false;
        }
        self.hscroll.set(to);
        true
    }

    /// 前の描画で描いた行の尻の x を、一番広い幅の覚えに見せる（CodeMirror 6 の measureVisibleLineHeights の minWidth）。
    /// 描いた後に本文が変わっていれば、行の番号がずれているかもしれないので測らない（次に描いた後に測る）
    fn observe_widest(&self) {
        let p = self.body_paint.get();
        if self.wraps() || p.width <= 0. || self.layouts_version.get() != self.buffer.version() {
            return;
        }
        let mut widest = self.widest.get();
        for (&ix, l) in self.layouts.borrow().iter() {
            let Some(line) = self.lines.get(ix) else {
                continue;
            };
            let end = match &l.pieces {
                // 文の途中の画像・式で分けた行は、一番広い塊を行の頭に置いたときの尻。塊は入りきらなければ下の段の頭に並ぶので、
                //   並んだ後の尻では測らない（横に送っている間は 1 段に並んで、行が長く見える）
                Some((segs, _)) => {
                    let x = |t: &TextLayout, i| Some(t.position_for_index_biased(i, false)?.x);
                    let left = segs.first().and_then(|(t, _)| x(t, 0));
                    let width = segs
                        .iter()
                        .filter_map(|(t, _)| Some(x(t, t.len())? - x(t, 0)?))
                        .reduce(Pixels::max);
                    left.zip(width).map(|(left, width)| left + width)
                }
                None => l.point_for(line.text.len(), false).map(|end| end.x),
            };
            if let Some(end) = end {
                widest.observe(
                    render::hscroll::to_content(end.into(), p.left, p.offset),
                    ix,
                );
            }
        }
        self.widest.set(widest);
    }

    /// 折り返さないときの、本文のずらせる一番大きな量（一番広い行の尻が、右の端から 2px の所に来るまで）
    fn body_max_offset(&self) -> f32 {
        self.observe_widest();
        render::hscroll::body_max(self.widest.get().width, 0., self.body_paint.get().width)
    }

    /// 記号を隠した（出した）後の描画で、行の幅を測り直し、横にずらした量を新しい上限に収める（行が縮んだのにずらした量が残ると、
    /// 本文が左へ外れて空白に見える）
    fn fit_body_x(&self, cx: &mut Context<Self>) {
        if self.wraps() || self.body_paint.get().width <= 0. {
            return;
        }
        // 頼んだ後に本文が変わり、今の配置では測れない。次に描いた後に、もう一度頼む
        if self.layouts_version.get() != self.buffer.version() {
            self.fit_x.set(true);
            return;
        }
        self.widest.set(Default::default());
        let max = self.body_max_offset();
        self.hscroll.set(self.hscroll.get().min(max));
        // ずらした量が同じでも、横のスクロールバーの長さが変わる
        cx.notify();
    }

    /// 折り返さないとき、本文を横に `dx`（正なら右へ）だけ動かす（ホイール・スクロールバー）。行の頭と、一番広い行の尻で
    /// 止まる。カーソルは動かさない。動かしたら true
    pub(super) fn scroll_body_x(&self, dx: f32) -> bool {
        self.set_body_x(self.hscroll.get() + dx)
    }

    /// 折り返さないとき、本文のずらす量を `to` にする（行の頭と、一番広い行の尻の間に収める）。動かしたら true
    pub(super) fn set_body_x(&self, to: f32) -> bool {
        if self.wraps() || self.body_paint.get().width <= 0. {
            return false;
        }
        let now = self.hscroll.get();
        // 一番広い行を編集して覚えを忘れた直後は、今の量が上限より右にあることがある。そのときは左へだけ動かせる
        //   （上限へ飛ばさない）
        let to = to.clamp(0., self.body_max_offset().max(now.min(to)));
        if (to - now).abs() < 0.5 {
            return false;
        }
        self.hscroll.set(to);
        // 人が横に送ったので、それより前に頼んだ描いた後の見張り（check_caret_x）は済んだことにする。でないと、まだ描いていない行
        //   （コードブロックの囲みの行など）にカーソルを置いた直後に送ると、次のコマで見張りがカーソルの所へ送り返す
        //   （CodeMirror 6 は、カーソルを動かした時に横も送り終えているので、後のホイールを打ち消さない）
        self.x_checked
            .set(Some((self.buffer.version(), self.selection.head)));
        true
    }

    /// コピーを、Markdown の記号を除いた見た目どおりの文字にする（ヘルプの編集欄）
    pub fn set_copy_shown(&mut self) {
        self.copy_shown = true;
    }

    /// 本文の側の浮く物（補完・表のメニュー・画像のメニュー・本文の右クリックのメニュー・書式の一覧・リンクのプレビュー・/表 のマス目）を
    /// 閉じる。確認の画面（JadeApp::ask）を出すときに呼ぶ（確認の上に残ってボタンを覆い、押した点を受け取った。R191。
    /// Electron 版は、確認が <dialog> の showModal で一番上の層に出る）
    pub fn close_popups(&mut self, cx: &mut Context<Self>) {
        self.completion = None;
        self.table_menu = None;
        self.image_ui.menu = None;
        self.context_menu = None;
        self.format_menu = None;
        self.link_preview = None;
        self.table_pick = None;
        cx.notify();
    }

    /// 閲覧専用を切り替える
    pub fn set_locked(&mut self, locked: bool, cx: &mut Context<Self>) {
        // 閲覧専用にする前に、編集中のセルを確定する（閲覧専用では本文を書き換えないので、後の確定では打った字が消えた）
        if locked {
            self.commit_cell_edit_now(cx);
        }
        // 「記号を常に表示する」がオンなら、記号の出る・出ないで折り返しと行の高さが変わるので、すべての行を測り直す
        let marks = self.always_marks();
        self.locked = locked;
        if marks != self.always_marks() {
            self.remeasure(cx);
            self.fit_x.set(true);
        }
        self.lock_notified = false;
        self.completion = None;
        cx.notify();
    }

    /// 閲覧専用のタブで書き換えようとした: 切り替えてから最初の 1 回だけ、アプリに知らせる
    /// （Electron 版の lock.js の notifyLocked。アプリが「編集できるようにする」付きのお知らせを出す）
    fn locked_input(&mut self, cx: &mut Context<Self>) {
        if self.locked && !self.readonly && !self.lock_notified {
            self.lock_notified = true;
            cx.emit(EditorEvent::LockedInput);
        }
    }

    /// ファイルの名前を変えた後に、新しい仮想パスと場所を覚える（中身・カーソルはそのまま）
    pub fn renamed(&mut self, file: String, path: PathBuf) {
        self.file = file;
        self.path = path;
    }

    /// 別のフォルダへ移した（画像の場所も探し直す）
    pub fn moved(&mut self, file: String, path: PathBuf, folder: String) {
        self.renamed(file, path);
        self.folder = folder;
        self.image_cache.borrow_mut().clear();
    }

    /// 編集中の本文（frontmatter を除く）
    pub fn body_text(&self) -> &str {
        self.buffer.text()
    }

    /// 編集中のメモのタグ（frontmatter の後に本文の #タグ。Electron 版の tagsOf(m, text)）
    pub fn memo_tags(&self) -> Rc<Vec<String>> {
        let raw = self.raw_frontmatter.as_deref();
        self.tags_cache.get(self.buffer.version(), raw, || {
            jade_core::tags::tags_of_text(raw, self.buffer.text())
        })
    }

    /// 実際のファイルの場所
    pub fn real_path(&self) -> &Path {
        &self.path
    }

    /// 本文を丸ごと置き換える（履歴の版に戻すとき。Ctrl+Z で取り消せ、保存するまでは未保存のまま）
    pub fn replace_body(&mut self, text: &str, cx: &mut Context<Self>) {
        if self.readonly || self.locked {
            return;
        }
        let all = 0..self.buffer.len();
        self.edit_with(all, text, Selection::caret(0), EditKind::Other, cx);
    }

    /// 選んだ行（無ければカーソルのあるコードブロックの中身）を変換する。
    /// 変換した文字を選んだ状態にし、Ctrl+Z 1 回で戻せる。変換できなければ理由を返す
    pub fn transform_text(
        &mut self,
        op: transform::TextOp,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if self.readonly || self.locked {
            return Ok(());
        }
        let text = self.buffer.text();
        let range = transform::target_range(text, self.selection.range())
            .ok_or_else(|| tr(transform::NO_TARGET).to_owned())?;
        let out = transform::apply(op, &text[range.clone()])?;
        if out != text[range.clone()] {
            let after = Selection {
                anchor: range.start,
                head: range.start + out.len(),
            };
            self.edit_with(range, &out, after, EditKind::Other, cx);
        }
        Ok(())
    }

    /// 新しいメモのタイトルを決めておく（最初の保存でこの名前にする。設定の「初期タイトル」）
    pub fn set_preset_title(&mut self, title: String) {
        if self.is_new {
            self.preset_title = Some(title);
        }
    }

    /// 未保存の変更があるか（中身のある新しいメモも未保存とみなす）
    /// テンプレートから作った新しいメモの中身にする（未保存の変更として）。`title` があれば、最初の保存でその名前にする
    pub fn start_from_template(
        &mut self,
        body: &str,
        raw_frontmatter: Option<String>,
        title: Option<String>,
        cx: &mut Context<Self>,
    ) {
        if !self.is_new {
            return;
        }
        self.raw_frontmatter = raw_frontmatter;
        let text = title.clone().unwrap_or_default();
        self.title_input.update(cx, |i, cx| i.set_text(text, cx));
        self.preset_title = title;
        let all = 0..self.buffer.len();
        self.edit_with(all, body, Selection::caret(0), EditKind::Other, cx);
    }

    /// テンプレートから作った新しいメモのタイトル
    pub fn preset_title(&self) -> Option<&str> {
        self.preset_title.as_deref()
    }

    /// タイトルの欄（本文の上に出す。app/render.rs）
    pub fn title_input(&self) -> &gpui::Entity<TextInput> {
        &self.title_input
    }

    /// タイトルの欄の文字を変える（新しいメモの初期タイトル・名前を変えた後）。新しいメモは最初の保存の名前にもなる
    pub fn set_title_text(&mut self, text: &str, cx: &mut Context<Self>) {
        // 手で打った題ではないので、未保存にしない
        self.title_text = text.to_owned();
        self.title_saved = text.to_owned();
        self.title_input
            .update(cx, |i, cx| i.set_text(text.to_owned(), cx));
    }

    /// ファイルの名前が外で変わった: 保存した題を新しい名前にする。打ち替えた題（まだ保存していない）は、そのまま残す
    pub fn follow_title(&mut self, stem: &str, cx: &mut Context<Self>) {
        if self.title_saved == stem {
            return;
        }
        if self.title_dirty() {
            self.title_saved = stem.to_owned();
        } else {
            self.set_title_text(stem, cx);
        }
    }

    /// frontmatter を、ファイルに書く前に替える（保存を書いている間に頼まれたステータス・タグの変更。この後の保存は、これを書く。
    /// ファイルを書くのは、書き終えた後に頼み直す側（app/open.rs の set_status・set_meta_tags）。R162 の 3）
    pub fn set_raw_frontmatter(&mut self, raw: Option<String>, cx: &mut Context<Self>) {
        self.raw_frontmatter = raw;
        cx.notify();
    }

    /// frontmatter の元の文字（下書きに覚える）
    pub fn raw_frontmatter(&self) -> Option<&str> {
        self.raw_frontmatter.as_deref()
    }

    /// 紙の頭（題とタグの欄）を、測った高さ `h`（px）で 1 行目の上に置く。高さが変わったら 1 行目を測り直す
    pub fn set_head_height(&mut self, h: f32, cx: &mut Context<Self>) {
        if (self.head_h.get() - h).abs() < 0.5 {
            return;
        }
        let old = self.head_h.get();
        self.head_h.set(h);
        if !self.lines.is_empty() {
            let top = self.list_state.logical_scroll_top();
            self.list_state.splice(0..1, 1);
            // 1 行目（紙の頭を含む項目）の中まで流していると、splice は上の端を項目の頭へ戻し、画面が 1 コマだけ本文の頭へ
            //   跳んだ。流していた量を、頭の高さの差だけずらして戻す（見ている本文の行を動かさない）。頭の高さは、半分ほど
            //   流した所で測るたびに 1px ほど揺れることがある（2026-12-04。cases/caret-shown.test.mjs の R138 の
            //   「[[」の 2 字目で折り返す所で、カーソルを見せる送りが 5px 増えたときに出た）
            if top.item_ix == 0 && top.offset_in_item > px(0.) {
                self.list_state.scroll_to(ListOffset {
                    item_ix: 0,
                    offset_in_item: (top.offset_in_item + px(h - old)).max(px(0.)),
                });
            }
        }
        cx.notify();
    }

    /// 紙の頭の、一覧の上端からの位置（1 行目が見えていなければ None。page_head.rs）
    pub fn head_top(&self) -> Option<f32> {
        page_head::head_top(self.list_state.logical_scroll_top())
    }

    /// 紙の左右の余白（本文を描いた幅から求めたもの）。タイトルを本文の左端にそろえるのに使う
    pub fn page_pad(&self) -> Pixels {
        self.page_pad.get()
    }

    /// 編集を始めた時点（前回の保存の後）のファイルの更新日時（下書きに覚える）
    pub fn base_updated_ms(&self) -> Option<f64> {
        self.base_updated_ms
    }

    /// 前回の起動で未保存だった下書きを戻す（未保存の変更として。閲覧専用のタブにも戻す）。
    /// `base_updated_ms` は下書きを書いた時点の基準。終了している間にほかのアプリで更新されていれば、保存のときに食い違いとして知らせる
    pub fn restore_draft(
        &mut self,
        body: &str,
        base_updated_ms: Option<f64>,
        cx: &mut Context<Self>,
    ) {
        // UTF-8 として読めないファイルは保存しないので、戻さない
        if self.readonly || self.buffer.text() == body {
            return;
        }
        // 終了している間にほかのアプリで更新されていたら、開いたときに帯で知らせる（Electron 版の drafts.js と同じ）。
        //   戻す前の中身と更新日時が、ファイルの今の中身
        if let Some(disk) = self.base_updated_ms
            && !self.is_new
            && outdated::should_mark(base_updated_ms, None, disk)
        {
            self.outdated = Some(outdated::DiskCopy {
                body: self.buffer.text().to_owned(),
                raw_frontmatter: self.raw_frontmatter.clone(),
                updated_ms: disk,
            });
        }
        let locked = std::mem::replace(&mut self.locked, false);
        let all = 0..self.buffer.len();
        self.edit_with(all, body, Selection::caret(0), EditKind::Other, cx);
        self.locked = locked;
        if !self.is_new && base_updated_ms.is_some() {
            self.base_updated_ms = base_updated_ms;
        }
    }

    /// 未保存の変更があるか（本文か題。中身のある新しいメモも未保存とみなす。Electron 版の isKeyDirty）
    pub fn is_dirty(&self) -> bool {
        self.body_dirty() || self.title_dirty()
    }

    /// 本文に未保存の変更があるか（ファイルに書く必要があるか）
    pub fn body_dirty(&self) -> bool {
        self.buffer.is_dirty() && !(self.is_new && self.buffer.text().trim().is_empty())
    }

    /// 打って変えた、まだ保存していない題（変えていなければ None。下書きに覚える）
    pub fn typed_title(&self) -> Option<&str> {
        self.title_dirty().then_some(self.title_text.as_str())
    }

    /// 下書きの題を、打った題として戻す（保存した題は変えないので、未保存になる）
    pub fn restore_typed_title(&mut self, text: &str, cx: &mut Context<Self>) {
        self.title_text = text.to_owned();
        self.title_input
            .update(cx, |i, cx| i.set_text(text.to_owned(), cx));
    }

    /// 記録に出す、このメモの名前（保存した題。まだ名前の無い新しいメモは「新しいメモ」）。本文は入れない
    pub fn unsaved_label(&self) -> String {
        if self.title_saved.is_empty() {
            "新しいメモ".to_owned()
        } else {
            self.title_saved.clone()
        }
    }

    /// 題を打って変えたか（新しいメモは題があれば）。題は保存のときに名前の変更で反映する（app/rename.rs）
    pub fn title_dirty(&self) -> bool {
        title_changed(self.is_new, &self.title_text, &self.title_saved)
    }

    /// 他のアプリでの更新を確かめずに上書きで保存する（手での保存の食い違いで「上書きする」を選んだとき。Ctrl+Shift+S と同じ）
    pub fn save_overwrite(&mut self, cx: &mut Context<Self>) {
        self.save(true, cx);
    }

    /// 本文に未保存の変更があれば保存を頼む（書くのは裏で。終わりは when_saved・WriteSettled で待つ）。
    /// 題の変更は名前の変更で反映する（app/rename.rs）
    pub fn save_if_dirty(&mut self, cx: &mut Context<Self>) {
        if self.body_dirty() {
            self.save(false, cx);
        }
    }

    /// 自動保存: 本文に未保存の変更があれば、自動保存として保存を頼む（知らせを「自動保存しました」にする）
    pub fn auto_save(&mut self, cx: &mut Context<Self>) {
        if self.body_dirty() {
            self.request_save(
                save_state::Req {
                    force: false,
                    auto: true,
                },
                cx,
            );
        }
    }

    /// 今の本文を、保存のスレッドが書き終えたか（書き終わりの知らせがまだ届いていなくても。アプリを終えるときの下書き）
    pub fn written_now(&self) -> bool {
        // 版ではなく本文で比べる（書いている間に打って元に戻し、書いた本文に戻した場合も、書き終えている。R164 と同じ考え）
        self.saving
            .written()
            .is_some_and(|w| w.text == self.buffer.text())
            && !self.title_dirty()
    }

    /// アプリを終えるとき: 保存のスレッドが書き終えた新しいメモを、書き終わりの知らせを待たずに、書いた名前のファイルとして扱う
    /// （終えるときは画面のスレッドで保存を待つので finish_save が届かない。画面の状態のタブに、書いた名前で残すため）
    pub fn adopt_written_on_exit(&mut self) {
        let Some(w) = self.saving.written() else {
            return;
        };
        if self.is_new && w.text == self.buffer.text() {
            let name = w
                .path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            self.file = format!("{}/{name}", self.folder);
            self.path = w.path;
            self.is_new = false;
        }
    }

    /// E2E の状態に出す保存の印（save_state::SaveState::e2e）
    pub fn e2e_saving(&self) -> (bool, bool, bool, Option<u128>) {
        self.saving.e2e()
    }

    /// 保存（か、このメモのファイルへのほかの書き込み）を裏で書いている途中か
    pub fn is_writing(&self) -> bool {
        self.saving.busy()
    }

    /// 今の・最後に始めた保存が自動保存か（保存の知らせの文を分ける）
    pub fn last_save_auto(&self) -> bool {
        self.saving.auto()
    }

    /// 書いている保存が終わるのを待つ（書いていなければ None。終わったら届く）
    pub fn when_saved(&mut self) -> Option<futures::channel::oneshot::Receiver<()>> {
        self.saving.wait()
    }

    /// ステータス・タグの書き込みが、このメモのファイルを書いている間は、保存を始めない（終わったら release_saves）
    pub fn hold_saves(&mut self) {
        self.saving.hold();
    }

    /// ステータス・タグの書き込みが終わった。止めていた間に頼まれた保存があれば、新しい基準で書く
    pub fn release_saves(&mut self, cx: &mut Context<Self>) {
        let _span = crate::jank::span("止めた保存を放す");
        if let Some(req) = self.saving.release()
            && self.body_dirty()
        {
            self.start_save(req, cx);
        }
        self.settle_saves(cx);
    }

    /// Ctrl+S と同じに保存する（本文の外にフォーカスがあるときの Ctrl+S。Electron 版の app.js）
    pub fn save_now(&mut self, cx: &mut Context<Self>) {
        self.save(false, cx);
    }

    /// Ctrl+F・Ctrl+H と同じに、メモ内の検索（`replace` なら置換）の欄を開く（本文の外にフォーカスがあるとき）
    pub fn open_find(&mut self, replace: bool, window: &mut Window, cx: &mut Context<Self>) {
        if replace {
            self.on_replace(&Replace, window, cx);
        } else {
            self.on_find(&Find, window, cx);
        }
    }

    /// メモ内の検索の欄を閉じる（共有モードを始めるとき。フォーカスは呼んだ側が戻す）
    pub fn close_find(&mut self, cx: &mut Context<Self>) {
        if self.find.take().is_some() {
            cx.notify();
        }
    }

    pub fn set_link_exists(&mut self, f: Rc<dyn Fn(&str) -> bool>) {
        self.link_exists = f;
        // 読み直しのたびに呼ばれるので、画像の場所も探し直す（画像の追加・削除に追いつくため）
        self.image_cache.borrow_mut().clear();
    }

    /// 画像の場所を求めるもの。メモのフォルダと、開いているフォルダ（ルート）は、
    /// 実際のファイルの場所と仮想パスの深さから求める
    fn image_resolver(&self) -> ImageResolver {
        let memo_dir = self.path.parent().map(Path::to_path_buf);
        let depth = self.file.split('/').count().saturating_sub(1);
        let root = (!crate::vpath::is_loose(&self.file))
            .then(|| self.path.ancestors().nth(depth).map(Path::to_path_buf))
            .flatten();
        let cache = self.image_cache.clone();
        Rc::new(move |r: &crate::image::ImageRef| {
            let memo_dir = memo_dir.as_ref()?;
            cache
                .borrow_mut()
                .entry(r.target.clone())
                .or_insert_with(|| crate::image::resolve(&r.target, memo_dir, root.as_deref()))
                .clone()
        })
    }

    /// ファイルが読み直された。未保存の変更が無ければ、ファイルの中身にする。
    /// 未保存の変更があれば編集中の中身を残す（保存のときに食い違いとして知らせる）。
    /// この読み直しで外での更新の帯を新しく出したら true
    pub fn reload_from_disk(
        &mut self,
        body: &str,
        raw_frontmatter: Option<String>,
        updated_ms: f64,
        read_started: std::time::Instant,
        cx: &mut Context<Self>,
    ) -> bool {
        // 最後の保存より前に始めた読み直しの中身は、保存する前のファイルかもしれないので当てない（帯も出さない）。
        // 次の読み直しで今の中身が届く（レビュー 1-data の未確認の疑い 1）
        if outdated::read_before_save(self.saved_at, read_started) {
            return false;
        }
        // 保存を裏で書いている間の読み直しは当てない（自分の書き込みを、ほかのアプリでの更新と取り違えないため。R162 の 3）。
        //   書き終えたら saved_at が新しくなり、それより後に始めた読み直しで今の中身が届く。当てずに捨てたことは覚え、書き終えた後に
        //   もう一度読み直す（その間のほかのアプリの書き換えを取りこぼさない。settle_saves の RereadDisk）
        if self.saving.busy() {
            self.saving.miss_reload();
            return false;
        }
        // 表のセルの編集中は、打った字がまだ本文に入っていない（確定で入る）ので、未保存の変更があるときと同じく、
        //   本文を置き換えずに帯を出す。置き換えると、セルの編集を閉じて打った字が消え、続く Enter が本文の古い位置に入って
        //   メモが壊れた（同期のフォルダの更新などで起きる）。打った字は、帯の「読み直す」を押したときだけ捨てる
        if self.buffer.is_dirty() || self.cell_edit.is_some() {
            // セルの編集中だけが理由（ユーザーの未保存の変更は無い）なら、セルを変えずにやめたときに当てる
            if !self.buffer.is_dirty() && self.reload_after_cell.is_none() {
                self.reload_after_cell = Some(self.buffer.version());
            }
            if outdated::should_mark(self.base_updated_ms, self.outdated_dismissed_ms, updated_ms) {
                // 同じ更新で帯を出し直したときは、新しく出したとは数えない（知らせを繰り返さない）
                let fresh = self
                    .outdated
                    .as_ref()
                    .is_none_or(|d| outdated::differs(d.updated_ms, updated_ms));
                // 未保存かは、ディスクの新しい中身と比べる（Electron 版の vault.js 135 行。R164 の続き）
                self.buffer.set_disk_text(body);
                self.outdated = Some(outdated::DiskCopy {
                    body: body.to_owned(),
                    raw_frontmatter,
                    updated_ms,
                });
                cx.notify();
                return fresh;
            }
            return false;
        }
        self.apply_disk(body, raw_frontmatter, updated_ms, cx);
        false
    }

    /// 名前を変えたメモへの [[リンク]] を、このアプリがファイルに書き換えた（未保存の変更がある編集欄のとき）。
    /// ファイルの新しい更新日時を基準にし（ほかのアプリでの更新とみなさない）、編集中の本文にも同じ書き換えを、
    /// 未保存の変更を残したまま Ctrl+Z 1 回で戻せる形で当てる（Electron 版の wiki.js 121〜124 行）
    pub fn rename_links(
        &mut self,
        old: &str,
        new: &str,
        disk_updated_ms: f64,
        cx: &mut Context<Self>,
    ) {
        self.base_updated_ms = Some(disk_updated_ms);
        let text = self.buffer.text();
        let changes = jade_core::links::wiki_link_changes(text, old);
        let (Some(first), Some(last)) = (changes.first(), changes.last()) else {
            return;
        };
        // 最初の変わる所から最後の変わる所までを 1 つの置き換えにする（Ctrl+Z 1 回で戻す）。カーソル・選択は、
        //   変わる所ごとに写す（CodeMirror の doc.update({ changes }) と同じ。間にある字の所に残る）
        let range = first.start..last.end;
        let mut insert = String::with_capacity(range.len());
        let mut at = range.start;
        for c in &changes {
            insert.push_str(&text[at..c.start]);
            insert.push_str(new);
            at = c.end;
        }
        let map = |o: usize| map_through_changes(&changes, new.len(), o);
        let after = Selection {
            anchor: map(self.selection.anchor),
            head: map(self.selection.head),
        };
        // 閲覧専用のタブでも当てる（ファイルには書いたので、編集中の本文と食い違わないように。CodeMirror の dispatch と同じ）
        let locked = std::mem::replace(&mut self.locked, false);
        self.edit_with(range, &insert, after, EditKind::Other, cx);
        self.locked = locked;
    }

    /// ほかのアプリでの更新（帯を出しているときの、ファイルの最新の中身）
    pub fn outdated(&self) -> Option<&outdated::DiskCopy> {
        self.outdated.as_ref()
    }

    /// 帯の「このまま編集」: 帯を閉じる。保存のときは、これまでどおり上書きしてよいかを知らせる
    pub fn dismiss_outdated(&mut self, cx: &mut Context<Self>) {
        if let Some(d) = self.outdated.take() {
            self.outdated_dismissed_ms = Some(d.updated_ms);
            cx.notify();
        }
    }

    /// 帯の「読み直す」: 編集内容を捨てて、ファイルの最新の中身にする
    pub fn reload_outdated(&mut self, cx: &mut Context<Self>) {
        let Some(d) = self.outdated.take() else {
            return;
        };
        self.apply_disk(&d.body, d.raw_frontmatter, d.updated_ms, cx);
        // 中身が同じだと apply_disk は本文を置き換えないので、ここで保存済みにする
        self.buffer.mark_saved();
        cx.notify();
    }

    /// ファイルの中身を、編集欄の中身にする（未保存の変更は捨てる）
    fn apply_disk(
        &mut self,
        body: &str,
        raw_frontmatter: Option<String>,
        updated_ms: f64,
        cx: &mut Context<Self>,
    ) {
        self.outdated = None;
        self.outdated_dismissed_ms = None;
        self.reload_after_cell = None;
        // 行の番号が変わるので、ドラッグ中の記号の固定は捨てる
        self.frozen_reveal = None;
        self.raw_frontmatter = raw_frontmatter;
        self.base_updated_ms = Some(updated_ms);
        if self.buffer.text() == body {
            return;
        }
        // 変わった行だけを組み直す（全部を組み直すと、スクロールが 0 行目へ戻る。R160）
        let splice = buffer::changed_lines(self.buffer.text(), body);
        self.buffer.reset(body);
        let len = self.buffer.len();
        let clamp = |o: usize| {
            let mut o = o.min(len);
            while !body.is_char_boundary(o) {
                o -= 1;
            }
            o
        };
        self.selection = Selection {
            anchor: clamp(self.selection.anchor),
            head: clamp(self.selection.head),
        };
        // 中身が変わったので、足したカーソル・セルの編集は消す（位置が合わなくなるため）
        self.extra.clear();
        self.cell_edit = None;
        self.table_pick = None;
        self.image_ui = image_view::ImageUi::default();
        self.close_lightbox(cx);
        self.rect_anchor = None;
        self.marked = None;
        self.relayout(splice);
        cx.notify();
    }

    /// 本文の行の並びのスクロールの状態（窓枠の形のスクロールの印が読む。app/panes.rs）
    pub fn list_state(&self) -> ListState {
        self.list_state.clone()
    }

    /// カーソルの位置（本文のバイト）
    pub fn caret(&self) -> usize {
        self.selection.head
    }

    /// 本文の位置（バイト。本文より後ろは末尾）を含む行の番号
    pub fn line_of(&self, offset: usize) -> usize {
        self.buffer.line_of(offset.min(self.buffer.len()))
    }

    /// 本文の位置（バイト）を含む行を、上に見せる
    pub fn scroll_to_offset(&mut self, offset: usize, cx: &mut Context<Self>) {
        let offset = offset.min(self.buffer.len());
        self.extra.clear();
        self.selection = Selection::caret(offset);
        self.list_state.scroll_to(ListOffset {
            item_ix: self.buffer.line_of(offset),
            offset_in_item: px(0.),
        });
        cx.notify();
    }

    /// 本文の倍率（題の大きさも連れて変える。style.css 454 行の .e-title の --zoom）
    pub fn zoom(&self) -> f32 {
        self.zoom
    }

    /// 本文の倍率を変える（行の高さが変わるので、すべての行を測り直す）
    pub fn set_zoom(&mut self, zoom: f32, cx: &mut Context<Self>) {
        if (self.zoom - zoom).abs() < f32::EPSILON {
            return;
        }
        let ratio = zoom / self.zoom;
        self.zoom = zoom;
        self.remeasure_keeping_view(ratio);
        cx.notify();
    }

    /// 文字の設定を変えた: 行の高さが変わるので、すべての行を測り直す
    pub fn remeasure(&mut self, cx: &mut Context<Self>) {
        self.remeasure_keeping_view(1.0);
        cx.notify();
    }

    /// すべての行を測り直す。一覧の全部を splice するとスクロールが 0 行目へ戻るので、一番上に見えていた行と、その行の中の
    /// 位置（字の大きさが変わったなら、その割合で）を覚えて戻す（見ている所が動かない。CodeMirror と同じ。R160）
    fn remeasure_keeping_view(&mut self, ratio: f32) {
        let top = self.list_state.logical_scroll_top();
        let n = self.lines.len();
        self.list_state.splice(0..n, n);
        self.list_state.scroll_to(ListOffset {
            item_ix: top.item_ix.min(n.saturating_sub(1)),
            offset_in_item: top.offset_in_item * ratio,
        });
    }

    /// ステータスの変更などで、ファイルの frontmatter だけが書き換わった。
    /// 本文（未保存の変更を含む）はそのままにし、次の保存で新しい frontmatter を書くようにする
    pub fn apply_frontmatter(&mut self, raw: Option<String>, read_ms: f64, written_ms: f64) {
        self.raw_frontmatter = raw;
        // ファイルを書いた（これより前に始めた読み直しの frontmatter は古い）
        self.saved_at = Some(std::time::Instant::now());
        if !self.is_new {
            self.base_updated_ms = frontmatter_base(self.base_updated_ms, read_ms, written_ms);
        }
    }

    /// 見出しの一覧（深さ, 文字, 本文の位置）。編集中の中身から求める（アウトライン用）
    pub fn headings(&self) -> Vec<(u8, String, usize)> {
        self.lines
            .iter()
            .filter_map(|l| match l.kind {
                doc::LineKind::Heading(level) => Some((level, doc::outline_text(&l.text), l.start)),
                _ => None,
            })
            .collect()
    }

    /// 見出しの行へ移る（見出しの文字か、GitHub の目印の形 `手順-1` で探す）。見つからなければ false
    pub fn scroll_to_heading(&mut self, heading: &str, cx: &mut Context<Self>) -> bool {
        let found = self.lines.iter().find(|l| {
            matches!(l.kind, doc::LineKind::Heading(_))
                && jade_core::links::heading_matches(l.text.trim_start_matches('#'), heading)
        });
        match found.map(|l| l.start) {
            Some(start) => {
                self.scroll_to_offset(start, cx);
                true
            }
            None => false,
        }
    }

    /// 本文の位置の、画面上の位置（IME の候補ウィンドウの位置に使う）
    fn caret_bounds(&self, offset: usize) -> Option<Bounds<Pixels>> {
        let line_ix = self.buffer.line_of(offset);
        let layouts = self.layouts.borrow();
        let l = layouts.get(&line_ix)?;
        let line = &self.lines[line_ix];
        let col = if line.text.is_empty() {
            0
        } else {
            offset.saturating_sub(line.src).min(line.text.len())
        };
        let p = l.point_for(col, !self.drawn_before_wrap(offset))?;
        Some(Bounds::new(p, size(px(2.), l.layout.line_height())))
    }

    /// 今のカーソルのうち `heads` の位置にあるものを、折り返した前の段の終わりに描く（End・段の右の余白のクリックの後）
    fn mark_wrap_before(&mut self, heads: Vec<usize>) {
        self.wrap_before = (!heads.is_empty()).then(|| WrapBefore {
            heads,
            main: self.selection,
            extra: self.extra.clone(),
            version: self.buffer.version(),
        });
    }

    /// 前の段の終わりに描くカーソルの位置。印を付けた後に、カーソル・選択・本文のどれかが変わっていれば無い
    /// （選択を書き換える所がどこでも、印を外し忘れない）
    fn wrap_before_heads(&self) -> &[usize] {
        match &self.wrap_before {
            Some(w)
                if w.main == self.selection
                    && w.extra == self.extra
                    && w.version == self.buffer.version() =>
            {
                &w.heads
            }
            _ => &[],
        }
    }

    /// 本文の位置 `offset` が、描いた行の折り返しの位置（前の段の終わりと次の段の頭が同じ位置）か
    fn is_wrap_point(&self, offset: usize) -> bool {
        let line_ix = self.buffer.line_of(offset);
        let layouts = self.layouts.borrow();
        let (Some(l), Some(line)) = (
            layouts.get(&line_ix).filter(|l| l.pieces.is_none()),
            self.lines.get(line_ix),
        ) else {
            return false;
        };
        let col = offset.saturating_sub(line.src).min(line.text.len());
        l.point_for(col, false) != l.point_for(col, true)
    }

    /// 本文の位置 `offset` のカーソルを、折り返した前の段の終わりに描くか（`wrap_before`）
    fn drawn_before_wrap(&self, offset: usize) -> bool {
        self.wrap_before_heads().contains(&offset)
    }
}

/// 前の段の終わりに描くカーソルの位置と、印を付けたときのカーソル・本文の版（Editor の wrap_before）
struct WrapBefore {
    heads: Vec<usize>,
    main: Selection,
    extra: Vec<Selection>,
    version: u64,
}

/// 見えている 1 行の文字の配置と、記号を隠していればその対応。複製は Rc を数え直すだけ
#[derive(Clone)]
struct LineLayout {
    layout: TextLayout,
    conceal: Option<Rc<preview::Concealed>>,
    /// 文の途中の画像で分けた行の塊。分けていなければ None
    pieces: Option<LinePieces>,
    /// 描いたときの行の種類（書き換えた後、まだ描いていない間に、行の見た目が変わったかを見る。input.rs の split_caret_span）
    kind: doc::LineKind,
}

/// 文の途中の画像で分けた行の、塊ごとの（配置, 表示の始まり）と、塊ごとの本文の始まり
type LinePieces = (Rc<Vec<(TextLayout, usize)>>, Rc<Vec<usize>>);

impl LineLayout {
    /// 行の中の本文の位置にカーソルを描く点（分けた行は、その位置の塊の配置で）。`after_wrap` なら、
    /// 折り返しの位置を次の段の頭に描く（でなければ前の段の終わり）
    fn point_for(&self, col: usize, after_wrap: bool) -> Option<Point<Pixels>> {
        let display = self.display_col(col);
        match &self.pieces {
            Some((segs, src_starts)) => {
                let (layout, start) = segs.get(image_view::piece_of(src_starts, col))?;
                layout.position_for_index_biased(display.saturating_sub(*start), after_wrap)
            }
            None => self.layout.position_for_index_biased(display, after_wrap),
        }
    }

    /// 画面の点 `pos` に近い、行の中の本文の位置（カーソルを置く所。書記素の途中なら、点に近い方の書記素の境目）。
    /// `line_text` は行の文字（記号を隠して描いていれば、隠した後の文字で数える）
    fn caret_col(&self, line_text: &str, pos: Point<Pixels>) -> usize {
        let i = self
            .layout
            .closest_index_for_position(pos)
            .unwrap_or_else(|nearest| nearest);
        let shown = self.conceal.as_ref().map_or(line_text, |c| c.text.as_str());
        let i = crate::grapheme_hit::round_to_grapheme(shown, i, f32::from(pos.x), |b| {
            render::x_on_row(&self.layout, b, pos)
        });
        self.src_col(i)
    }

    /// 行の中の本文の位置を、配置の位置にする
    fn display_col(&self, col: usize) -> usize {
        self.conceal.as_ref().map_or(col, |c| c.to_display(col))
    }
    /// 配置の位置を、行の中の本文の位置にする
    fn src_col(&self, ix: usize) -> usize {
        self.conceal.as_ref().map_or(ix, |c| c.to_src(ix))
    }
}

impl Editor {
    /// 主のカーソル（または変換中の範囲）に、打った・確定した文字を入れる（括弧の自動入力・選択を囲む）
    fn commit_text(
        &mut self,
        range_utf16: Option<Range<usize>>,
        text: &str,
        cx: &mut Context<Self>,
    ) {
        // 変換中の文字の確定は、変換中の書き換えと 1 つの取り消しにまとめる
        let kind = if self.marked.is_some() {
            EditKind::Compose
        } else {
            EditKind::Typing
        };
        let from_selection = range_utf16.is_none() && self.marked.is_none();
        let range = range_utf16
            .map(|r| self.buffer.offset_from_utf16(r.start)..self.buffer.offset_from_utf16(r.end))
            .or(self.marked.clone())
            .unwrap_or_else(|| self.typing_range());
        // 括弧は閉じる記号も入れる（日本語入力で確定した括弧も同じ）。選んでいれば囲む
        let selected = self.marked.is_none() && !self.selection.is_empty();
        // 閉じるかは、選択の位置の前後の字で決める（画像の記法の中にカーソルがあって、画像の後ろに入れるときも。
        // Electron 版の closeBrackets は state.selection で決め、入れるのは画面の位置。R166）
        let at = if from_selection {
            self.selection.range()
        } else {
            range.clone()
        };
        let next = self.buffer.text()[at.end..].chars().next();
        let prev = self.buffer.text()[..at.start].chars().next_back();
        // 文字を選んで ` * _ ~ $ [ を打つと囲む（コードの行の中では、ふつうに入れる）
        let in_code = matches!(
            self.lines
                .get(self.buffer.line_of(range.start))
                .map(|l| &l.kind),
            Some(LineKind::Code)
        );
        let wrap = (selected && !in_code)
            .then(|| autopair::wrap_only(text, &self.buffer.text()[range.clone()]))
            .flatten();
        let action = match wrap {
            Some(close) => autopair::OnType::Pair(close),
            None => autopair::on_type(text, prev, next, selected),
        };
        // 飛び越えるのは、自動で入れた閉じる記号だけ（自分で打った記号の前では、もう 1 つ入れる）
        let action = match action {
            autopair::OnType::Skip if !self.auto_closers.take(range.end, self.buffer.len()) => {
                autopair::OnType::Plain
            }
            a => a,
        };
        match action {
            autopair::OnType::Skip => {
                self.marked = None;
                let to = range.start + text.len();
                // 確定前の文字があれば消してから、閉じる記号を飛び越える
                if range.is_empty() {
                    self.move_to(self.buffer.fit(to), false, cx);
                } else if self.try_edit(range, "", kind, cx) {
                    // 消せたときだけ飛び越える（守りで置き換えが起きなかったら進めない）。本文の中・字の境に収める
                    let to = self.buffer.fit(self.selection.head + text.len());
                    self.move_to(to, false, cx);
                }
            }
            autopair::OnType::Pair(close) => {
                let inner = if selected {
                    self.buffer.text()[range.clone()].to_owned()
                } else {
                    String::new()
                };
                let start = range.start;
                let wrapped = format!("{text}{inner}{close}");
                let after = Selection {
                    anchor: start + text.len(),
                    head: start + text.len() + inner.len(),
                };
                self.edit_with(range, &wrapped, after, kind, cx);
                self.auto_closers.add(after.head, self.buffer.len());
            }
            autopair::OnType::Plain => self.edit(range, text, kind, cx),
        }
    }
}

impl EntityInputHandler for Editor {
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        actual_range: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let start = self.buffer.offset_from_utf16(range_utf16.start);
        let end = self.buffer.offset_from_utf16(range_utf16.end);
        actual_range.replace(self.buffer.utf16_of(start)..self.buffer.utf16_of(end));
        Some(self.buffer.text()[start..end].to_owned())
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let r = self.selection.range();
        Some(UTF16Selection {
            range: self.buffer.utf16_of(r.start)..self.buffer.utf16_of(r.end),
            reversed: self.selection.head < self.selection.anchor,
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked
            .as_ref()
            .map(|r| self.buffer.utf16_of(r.start)..self.buffer.utf16_of(r.end))
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.marked = None;
        self.buffer.end_compose();
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // OS のファイルの窓を出している間は入れない（窓のメッセージの回し手と GPUI の両方が字を作り、2 回ずつ入るため。file_pick.rs）
        if crate::file_pick::is_open() {
            return;
        }
        self.got_text = true;
        // 画像の拡大表示では、打った文字（＋ − 0 1）を倍率の操作にし、本文には入れない
        if self.lightbox_text(text, cx) {
            return;
        }
        // /表 のマス目を出しているときに文字を打ったら、マス目を閉じて、ふつうに入れる（Electron 版と同じ）
        if self.table_pick.take().is_some() {
            cx.notify();
        }
        // 足したカーソルがあるとき: ふつうに打った文字は、すべてのカーソルに入れる
        if self.has_extra() && self.marked.is_none() && range_utf16.is_none() {
            return self.type_each(text, cx);
        }
        // 日本語入力で確定した文字は、主のカーソルで確定してから、ほかのカーソルにも入れる
        let composing = self.marked.is_some();
        if self.has_extra() {
            let saved = std::mem::take(&mut self.extra);
            let old_len = self.buffer.len();
            let old_end = self.marked.clone().unwrap_or(self.selection.range()).end;
            self.commit_text(range_utf16, text, cx);
            self.extra = shift_after(
                saved,
                old_end,
                self.buffer.len() as isize - old_len as isize,
            );
            let n = text.len();
            // ほかのカーソルに入れる分も、確定と同じ取り消しにまとめる
            let kind = if composing {
                EditKind::Compose
            } else {
                EditKind::Typing
            };
            self.edit_each(kind, false, cx, |_, s| {
                Some((s.range(), text.to_owned(), n))
            });
        } else {
            self.commit_text(range_utf16, text, cx);
        }
        self.buffer.end_compose();
    }
    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        text: &str,
        new_selected_range_utf16: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if crate::file_pick::is_open() {
            return;
        }
        self.got_text = true;
        if self.readonly || self.locked || self.lightbox.is_some() {
            self.locked_input(cx);
            return;
        }
        let range = range_utf16
            .map(|r| self.buffer.offset_from_utf16(r.start)..self.buffer.offset_from_utf16(r.end))
            .or(self.marked.clone())
            .unwrap_or_else(|| self.typing_range());
        let start = range.start;
        // 変換中は主のカーソルだけに書く。足したカーソルは残し、変わった分だけずらす（確定したときに入れる）
        let saved = std::mem::take(&mut self.extra);
        let delta = text.len() as isize - range.len() as isize;
        let old_end = range.end;
        // 変換の始まりは、前の変換や打った文字とまとめない
        if self.marked.is_none() {
            self.buffer.end_compose();
        }
        if !self.try_edit(range, text, EditKind::Compose, cx) {
            // 置き換えが起きなかった（守りが断った・閲覧専用）: 変換中の範囲と選択を、本文に無い前提で置き直さない
            self.extra = saved;
            return;
        }
        self.extra = shift_after(saved, old_end, delta);
        self.marked = (!text.is_empty()).then(|| start..start + text.len());
        // 変換を取り消した（変換中の文字が空になった）ら、変換は終わり
        if text.is_empty() {
            self.buffer.end_compose();
        }
        // IME が指定する選択は、変換中の文字の中の位置（UTF-16）
        if let Some(r) = new_selected_range_utf16 {
            let to_utf8 = |u: usize| {
                let mut units = 0;
                for (i, ch) in text.char_indices() {
                    if units >= u {
                        return i;
                    }
                    units += ch.len_utf16();
                }
                text.len()
            };
            self.selection = Selection {
                anchor: start + to_utf8(r.start),
                head: start + to_utf8(r.end),
            };
        }
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        self.caret_bounds(self.buffer.offset_from_utf16(range_utf16.start))
    }

    fn character_index_for_point(
        &mut self,
        _: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        // 変換中の文字をマウスで選ぶ操作には、まだ対応しない
        None
    }
}

/// 札（ステータス・タグ）で frontmatter を書いた後の、編集欄の基準の更新日時。
///   `read_ms` は書く前に読んだファイルの更新日時、`written_ms` は書いた後の更新日時
///   編集欄が書く前のファイルを基準にしていたときだけ進める（Electron 版の statusedit.js 34 行・tagfield.js 69 行）。
///   外での更新の帯が出ている間は基準が古いままなので、次の保存で上書きしてよいかを確かめる
fn frontmatter_base(base: Option<f64>, read_ms: f64, written_ms: f64) -> Option<f64> {
    // 1 ms 以内は同じと見なす（save.rs の食い違いの判定と同じ）
    match base {
        Some(b) if (b - read_ms).abs() <= 1.0 => Some(written_ms),
        other => other,
    }
}

#[cfg(test)]
mod frontmatter_base_tests {
    use super::frontmatter_base;
    use jade_core::save::{SaveError, save_memo_with_history};
    use std::time::Duration;

    fn mtime(path: &std::path::Path) -> f64 {
        let t = std::fs::metadata(path).unwrap().modified().unwrap();
        t.duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs_f64()
            * 1000.0
    }

    /// 外での更新の帯が出ている間に札でステータスを変えても、次の保存は外の更新を確かめて食い違いを知らせる
    /// （Electron 版の statusedit.js 34 行・tagfield.js 69 行は、編集欄が最新だったときだけ基準を進める）
    #[test]
    fn status_change_while_outdated_keeps_conflict_check() {
        let dir = std::env::temp_dir().join(format!("jade-gpui-fm-base-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("メモ.md");
        // 開いた時点（編集欄の基準）
        let t1 = save_memo_with_history(&path, None, "元の本文\n", None, false, None)
            .unwrap()
            .updated_ms;
        std::thread::sleep(Duration::from_millis(50));
        // 同僚が外で書き換える（一覧は読み直して、帯が出る）
        std::fs::write(&path, "元の本文\n同僚の追記\n").unwrap();
        let t2 = mtime(&path);
        std::thread::sleep(Duration::from_millis(50));
        // 札でステータスを変える（write_frontmatter と同じく、ファイルの本文と一覧の更新日時で書く）
        let written = save_memo_with_history(
            &path,
            Some("status: done"),
            "元の本文\n同僚の追記\n",
            Some(t2),
            false,
            None,
        )
        .unwrap()
        .updated_ms;
        let base = frontmatter_base(Some(t1), t2, written);
        // 編集欄の中身で保存すると、同僚の追記を消す前に食い違いを知らせる
        let r = save_memo_with_history(
            &path,
            Some("status: done"),
            "元の本文\n自分の追記\n",
            base,
            false,
            None,
        );
        let kept = std::fs::read_to_string(&path).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(matches!(r, Err(SaveError::Conflict)), "{r:?}");
        assert!(kept.contains("同僚の追記"), "{kept}");
    }

    /// 編集欄が最新のまま札で書いたときは、基準を書いた後の日時に進める（次の保存で食い違いにしない）
    #[test]
    fn status_change_on_latest_advances_base() {
        assert_eq!(frontmatter_base(Some(10.0), 10.0, 20.0), Some(20.0));
    }
}

#[cfg(test)]
mod key_binding_tests {
    use gpui::{KeyContext, Keymap, Keystroke};

    /// 編集欄の中の `contexts`（外から順）で `key` を押したとき、最初に効く動作の名前
    fn action_at(contexts: &[&str], key: &str) -> Option<&'static str> {
        let keymap = Keymap::new(super::key_bindings(&gpui::DummyKeyboardMapper));
        let stack: Vec<KeyContext> = contexts
            .iter()
            .map(|c| KeyContext::parse(c).expect("文脈の書き方"))
            .collect();
        let (bindings, _) =
            keymap.bindings_for_input(&[Keystroke::parse(key).expect("キーの書き方")], &stack);
        bindings.first().map(|b| b.action().name())
    }

    /// R47: CodeMirror の既定のキー（Electron 版の本文で効く。app.js・format.js は別の動きに割り当てていない）
    #[test]
    fn codemirror_default_keys_in_body() {
        let body = ["Editor"];
        for (key, action) in [
            ("ctrl-u", "editor::UndoSelection"),
            ("alt-u", "editor::RedoSelection"),
            ("shift-backspace", "editor::Backspace"),
            ("alt-l", "editor::SelectLine"),
            ("ctrl-[", "editor::IndentLess"),
            ("ctrl-]", "editor::IndentMore"),
            ("ctrl-/", "editor::ToggleComment"),
            ("shift-alt-a", "editor::ToggleBlockComment"),
            ("ctrl-up", "editor::MoveParagraphUp"),
            ("ctrl-down", "editor::MoveParagraphDown"),
        ] {
            assert_eq!(action_at(&body, key), Some(action), "{key}");
        }
        // Ctrl+Shift+\: GPUI（Windows）は Shift と VK_OEM_5 を、Shift 後の文字 `|` で渡す。英語配列の \ キーも、
        // 日本語配列の ¥ キーも VK_OEM_5（Electron 版の CodeMirror も keyCode 220 で受ける）。
        // 日本語配列では ろ キーも \ を出すので、\ をキーボードの写しにかけると ろ（ctrl-_）になって ¥ では効かなかった
        assert_eq!(
            action_at(&body, "ctrl-|"),
            Some("editor::CursorMatchingBracket")
        );
    }
    /// Electron 版（find.js 201〜203 行）: 検索の欄の Shift+Enter は前の一致へ、置換の欄の Shift+Enter は置換。
    /// どちらも、本文の Shift+Enter（表から出る＝改行を入れる）にしない
    #[test]
    fn find_and_replace_fields_shift_enter() {
        let find = ["Editor", "FindBar", "FindInput", "TextInput"];
        assert_eq!(action_at(&find, "shift-enter"), Some("editor::FindPrev"));
        // 置換の欄は、Enter と同じ「確定」（find_bar.rs の Submitted で replace_one）
        let replace = ["Editor", "FindBar", "ReplaceInput", "TextInput"];
        assert_eq!(
            action_at(&replace, "shift-enter"),
            Some("text_input::Submit")
        );
        assert!(include_str!("find_bar.rs").contains(r#"key_context("ReplaceInput")"#));
        // Tab・Shift+Tab は、本文の字下げではなく、もう一方の欄へ
        for stack in [find, replace] {
            for key in ["tab", "shift-tab"] {
                assert_eq!(action_at(&stack, key), Some("find_bar::SwitchField"));
            }
        }
    }

    /// 本文の編集欄の中に置いた入力欄の文脈（外から順）。入力欄を足したら、ここにも足す
    const INPUT_STACKS: [&[&str]; 5] = [
        &["Editor", "FindBar", "FindInput", "TextInput"],
        &["Editor", "FindBar", "ReplaceInput", "TextInput"],
        &["EditorCell", "CellEdit", "TextInput"],
        &["VarsDialog", "TextInput"],
        // まだ無いが、文脈を付けずに本文の中へ置いた入力欄
        &["Editor", "TextInput"],
    ];
    /// 入力欄の中でも効いてよい本文の動作（本文を書き換えない。Electron 版でも、検索の欄で効く）
    const PASS_THROUGH: [&str; 6] = [
        "editor::Save",
        "editor::ForceSave",
        "editor::Find",
        "editor::Replace",
        "editor::FindNext",
        "editor::FindPrev",
    ];

    /// 本文の編集欄の中の入力欄（検索・置換の欄など）で押したキーが、本文の動作に解決されない。
    /// Electron 版の検索の欄は CodeMirror の外の `<input>` なので、Ctrl+Backspace・Tab・Ctrl+B・Ctrl+Z などは
    /// 本文に効かない（find.js 190〜203 行）。編集欄の割り当ての表を総なめにして見るので、`Editor` に
    /// 割り当てを足したら、入力欄で止まっていなければここで落ちる
    #[test]
    fn editor_keys_do_not_reach_the_body_from_inputs() {
        let editor = super::key_bindings(&gpui::DummyKeyboardMapper);
        let keymap = Keymap::new(
            editor
                .iter()
                .cloned()
                .chain(crate::text_input::key_bindings())
                .collect(),
        );
        let parse = |stack: &[&str]| -> Vec<KeyContext> {
            stack
                .iter()
                .map(|c| KeyContext::parse(c).expect("文脈の書き方"))
                .collect()
        };
        let resolve = |stack: &[KeyContext], b: &gpui::KeyBinding| {
            let (found, _) = keymap.bindings_for_input(b.keystrokes(), stack);
            found.first().map(|f| f.action().name())
        };
        // 本文にフォーカスがあるときに効く本文の動作
        let body = parse(&["Editor"]);
        let body_actions: std::collections::HashSet<&str> = editor
            .iter()
            .filter_map(|b| resolve(&body, b))
            .filter(|a| a.starts_with("editor::") && !PASS_THROUGH.contains(a))
            .collect();
        let mut leaks = Vec::new();
        for stack in INPUT_STACKS {
            let contexts = parse(stack);
            for b in &editor {
                if let Some(a) = resolve(&contexts, b)
                    && body_actions.contains(a)
                {
                    let keys: Vec<String> = b.keystrokes().iter().map(|k| k.to_string()).collect();
                    leaks.push(format!("{} で {} → {a}", stack.join(" > "), keys.join(" ")));
                }
            }
        }
        leaks.sort();
        leaks.dedup();
        assert!(
            leaks.is_empty(),
            "入力欄から本文に届くキー {} 件:\n{}",
            leaks.len(),
            leaks.join("\n")
        );
    }

    /// Electron 版（find.js）: 検索・置換の欄で Alt+C は大文字・小文字の区別、Alt+R は正規表現を切り替える
    #[test]
    fn find_bar_alt_c_and_alt_r_toggle_options() {
        let src = include_str!("mod.rs");
        for (key, action) in [("alt-c", "FindToggleCase"), ("alt-r", "FindToggleRegex")] {
            let binding =
                format!("KeyBinding::new(\"{key}\", {action}, Some(\"FindBar > TextInput\"))");
            assert!(src.contains(&binding), "{binding} が無い");
        }
        let render = include_str!("render.rs");
        assert!(render.contains("_: &FindToggleCase, _, cx| e.toggle_find_opt(true, cx)"));
        assert!(render.contains("_: &FindToggleRegex, _, cx| e.toggle_find_opt(false, cx)"));
    }
    /// Shift と数字・記号のキーを `KeyBinding::new` で割り当てると、Windows では実際のキーと一致しない
    /// （`shifted_symbol_key` の説明）。アプリのすべてのソースで、その書き方が無いことを確かめる
    #[test]
    fn shifted_symbol_keys_go_through_the_keyboard_mapper() {
        let pattern = regex::Regex::new(r#"KeyBinding::new\(\s*"[^"]*shift-[^a-z"]"#)
            .expect("固定の正規表現");
        let mut found = Vec::new();
        let mut dirs = vec![std::path::PathBuf::from(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src"
        ))];
        while let Some(dir) = dirs.pop() {
            for entry in std::fs::read_dir(&dir).expect("src を読める") {
                let path = entry.expect("項目を読める").path();
                if path.is_dir() {
                    dirs.push(path);
                } else if path.extension().is_some_and(|e| e == "rs") {
                    let text = std::fs::read_to_string(&path).expect("ソースを読める");
                    found.extend(
                        pattern
                            .find_iter(&text)
                            .map(|m| format!("{}: {}", path.display(), m.as_str())),
                    );
                }
            }
        }
        assert!(
            found.is_empty(),
            "Shift と数字・記号のキーは shifted_symbol_key で割り当てる: {found:#?}"
        );
    }
}

/// 本文の位置 `o` を、`changes`（前から順の、重ならない範囲）をどれも長さ `new_len` の字に置き換えた後の位置にする。
/// 変わる所の前の位置はそのまま、後ろの位置は長さの差の分だけずらし、変わる所の中の位置は置き換えた字の後ろにする
/// （CodeMirror の mapPos と同じ考え方。名前の変更でリンクを書き換えたときに、カーソル・選択を写すのに使う）
fn map_through_changes(changes: &[Range<usize>], new_len: usize, o: usize) -> usize {
    let mut shift: isize = 0;
    for c in changes {
        if o >= c.end {
            shift += new_len as isize - c.len() as isize;
        } else if o > c.start {
            return (c.start as isize + shift) as usize + new_len;
        } else {
            break;
        }
    }
    (o as isize + shift) as usize
}

#[cfg(test)]
mod map_through_changes_tests {
    use super::map_through_changes;

    /// 2 つのリンクの間の位置は、同じ字の所に残る（前は最後のリンクの後ろへ飛んだ。レビュー 14 の 2）
    #[test]
    fn positions_between_changes_stay_on_the_same_text() {
        // "[[C]] 中 [[C]]" の 2 つの C（2..3 と 11..12）を、3 バイトの名前にする
        let changes = [2..3, 11..12];
        assert_eq!(map_through_changes(&changes, 3, 0), 0);
        // 最初のリンクの後ろ・間: 2 バイトずれる
        assert_eq!(map_through_changes(&changes, 3, 3), 5);
        assert_eq!(map_through_changes(&changes, 3, 6), 8);
        // 2 つ目のリンクの頭は、そこまでの分だけずれる
        assert_eq!(map_through_changes(&changes, 3, 11), 13);
        // 最後のリンクの後ろ: 4 バイトずれる
        assert_eq!(map_through_changes(&changes, 3, 14), 18);
        // 変わる所の中は、置き換えた字の後ろ
        assert_eq!(map_through_changes(std::slice::from_ref(&(2..5)), 1, 3), 3);
        // 変わる所が無ければ、そのまま
        assert_eq!(map_through_changes(&[], 3, 7), 7);
    }

    /// 名前を変えたリンクが 2 か所以上あっても、カーソルは同じ文字の前に残る（editing の係の a920e76 のテストを、
    /// この関数に向け直したもの。Electron 版の wiki.js 121〜124 行は、変わる所ごとに写す）
    #[test]
    fn caret_between_links_stays_before_the_same_char() {
        let before = "[[A]] の間 [[A]] 後";
        let after = "[[新しい名前]] の間 [[新しい名前]] 後";
        let changes = jade_core::links::wiki_link_changes(before, "A");
        let map = |o: usize| map_through_changes(&changes, "新しい名前".len(), o);
        // 「間」の前・後ろの「後」の前・先頭・最初のリンクの名前の後ろ
        assert_eq!(map(before.find('間').unwrap()), after.find('間').unwrap());
        assert_eq!(map(before.find('後').unwrap()), after.find('後').unwrap());
        assert_eq!(map(0), 0);
        assert_eq!(map(3), 2 + "新しい名前".len());
    }
}

/// 題が未保存か（Electron 版の isKeyDirty: 新しいメモは題があれば、保存済みのメモは前後の空白を除いて保存済みの題と違えば）
fn title_changed(is_new: bool, text: &str, saved: &str) -> bool {
    if is_new {
        !text.trim().is_empty()
    } else {
        text.trim() != saved.trim()
    }
}

#[cfg(test)]
mod title_dirty_tests {
    use super::title_changed;

    #[test]
    fn title_only_change_is_dirty() {
        assert!(!title_changed(false, "サンプル", "サンプル"));
        assert!(!title_changed(false, " サンプル ", "サンプル"));
        assert!(title_changed(false, "サンプル改", "サンプル"));
        // 新しいメモは、題があれば（初期タイトルでも）未保存
        assert!(title_changed(true, "2026-11-28", ""));
        assert!(!title_changed(true, "  ", ""));
    }
}
