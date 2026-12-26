//! 1 行の入力欄（検索欄）。
//!
//! spikes/ime-test で日本語入力を確かめた入力欄を、部品にしたもの。
//! 内容が変わると `InputEvent::Changed`、Enter で `Submitted` を出す。Escape で内容を消す。

use std::ops::Range;

use gpui::{
    App, AvailableSpace, Bounds, ClipboardItem, Context, CursorStyle, ElementId,
    ElementInputHandler, Entity, EntityInputHandler, EventEmitter, FocusHandle, Focusable,
    GlobalElementId, KeyBinding, LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, PaintQuad, Pixels, Point, ShapedLine, SharedString, Style, TextAlign, TextRun,
    UTF16Selection, UnderlineStyle, Window, WrappedLine, actions, div, fill, point, prelude::*, px,
    relative, size,
};
use unicode_segmentation::UnicodeSegmentation;

actions!(
    text_input,
    [
        Backspace,
        Delete,
        Left,
        Right,
        SelectLeft,
        SelectRight,
        SelectAll,
        Home,
        End,
        Paste,
        Cut,
        Copy,
        Submit,
        Clear,
        WordLeft,
        WordRight,
        SelectWordLeft,
        SelectWordRight,
        DeleteWordLeft,
        DeleteWordRight,
        // 折り返す欄（set_wrap。表のセル）の、見えている行の間の移動・選択と、値の頭・尻。割り当ては置く側が付ける
        //   （editor/mod.rs の CellEdit。ほかの欄の ↑↓・Shift+Home などは変えない）
        LineUp,
        LineDown,
        SelectLineUp,
        SelectLineDown,
        SelectHome,
        SelectEnd,
        DocHome,
        DocEnd,
        SelectDocHome,
        SelectDocEnd,
    ]
);

/// 入力欄が出すイベント
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InputEvent {
    /// 内容が変わった（変換中の文字の変化は含めない。確定したときに出す）
    Changed(String),
    /// Enter が押された
    Submitted,
}

/// 入力欄のキー割り当て（アプリの起動時に 1 回登録する）
pub fn bind_keys(cx: &mut App) {
    cx.bind_keys(key_bindings());
}

/// 入力欄のキー割り当ての一覧（テストで GPUI の `Keymap` に入れて、どのキーがどこで効くかを確かめる）
pub fn key_bindings() -> Vec<KeyBinding> {
    let ctx = Some("TextInput");
    vec![
        KeyBinding::new("backspace", Backspace, ctx),
        KeyBinding::new("delete", Delete, ctx),
        KeyBinding::new("left", Left, ctx),
        KeyBinding::new("right", Right, ctx),
        KeyBinding::new("shift-left", SelectLeft, ctx),
        KeyBinding::new("shift-right", SelectRight, ctx),
        KeyBinding::new("ctrl-a", SelectAll, ctx),
        KeyBinding::new("ctrl-v", Paste, ctx),
        KeyBinding::new("ctrl-c", Copy, ctx),
        KeyBinding::new("ctrl-x", Cut, ctx),
        KeyBinding::new("home", Home, ctx),
        KeyBinding::new("end", End, ctx),
        KeyBinding::new("enter", Submit, ctx),
        KeyBinding::new("escape", Clear, ctx),
        // 語の単位の移動・選択・削除（Electron 版の <input> と同じ）
        KeyBinding::new("ctrl-left", WordLeft, ctx),
        KeyBinding::new("ctrl-right", WordRight, ctx),
        KeyBinding::new("ctrl-shift-left", SelectWordLeft, ctx),
        KeyBinding::new("ctrl-shift-right", SelectWordRight, ctx),
        KeyBinding::new("ctrl-backspace", DeleteWordLeft, ctx),
        KeyBinding::new("ctrl-delete", DeleteWordRight, ctx),
    ]
}

/// `offset` から左へ、空白を飛ばした次の語の頭（Unicode の語の境目。UAX #29）
fn prev_word_start(text: &str, offset: usize) -> usize {
    text[..offset]
        .split_word_bound_indices()
        .rev()
        .find(|(_, w)| !w.trim().is_empty())
        .map_or(0, |(i, _)| i)
}

/// `offset` から右へ、空白を飛ばした次の語の終わり
fn next_word_end(text: &str, offset: usize) -> usize {
    text[offset..]
        .split_word_bound_indices()
        .find(|(_, w)| !w.trim().is_empty())
        .map_or(text.len(), |(i, w)| offset + i + w.len())
}

pub struct TextInput {
    focus_handle: FocusHandle,
    content: SharedString,
    placeholder: SharedString,
    /// 案内の文字を、描くたびに今の言語で引く鍵（n_ の日本語）。あれば placeholder より先に使う。
    ///   作ったときに引くと、起動の途中で言語が決まる前の欄・設定で言語を替えた後も残る欄が、前の言語のままになる
    placeholder_key: Option<&'static str>,
    selected_range: Range<usize>,
    selection_reversed: bool,
    /// IME の未確定文字の範囲（UTF-8 のバイト位置）
    marked_range: Option<Range<usize>>,
    last_layout: Option<ShapedLine>,
    last_bounds: Option<Bounds<Pixels>>,
    /// 欄より長い文字を、左へ送っている量（カーソルが欄の中に見えるように、描くたびに決め直す）
    scroll_x: Pixels,
    is_selecting: bool,
    /// 伏せ字で表示する（パスワードなど）。コピー・切り取りもしない
    masked: bool,
    /// 枠・地・余白の付け方
    look: Look,
    /// 案内の文字（placeholder）の不透明度（題の欄の「無題」は .6。style.css 511 行）
    placeholder_opacity: f32,
    /// 字があるとき、右端に消すボタン（×）を出す（検索欄。set_clearable）
    clearable: bool,
    /// ふつうの見た目（Look::Plain）の字を、14px ではなく --fs-sm で描く（設定の定義の一覧から作る欄。set_small_text）
    small_text: bool,
    /// 欄の幅で折り返す（set_wrap。表のセルの編集だけが使う）
    wrap: bool,
    /// 折り返す欄で、カーソルが段の境目にあるとき、次の段の頭に描く（false なら前の段の尻。End・段の尻を押したとき）
    after_wrap: bool,
    /// 折り返す欄の字の寄せ（置く側の text_center・text_right。前に描いたとき）
    last_align: TextAlign,
    /// ↑↓ で続けて動く間の、狙う横の位置（ほかの動きで忘れる）
    goal_x: Option<Pixels>,
    /// 折り返す欄の、前に描いた段（位置の計算に使う）
    last_wrapped: Option<WrappedLine>,
    /// 前に描いたときの行の高さ（折り返す欄の段の高さ）
    last_line_height: Pixels,
}

/// 入力欄の枠・地・余白の付け方
#[derive(Clone, Copy, PartialEq)]
enum Look {
    /// 本文の側の入力欄
    Plain,
    /// 枠・地・余白・文字の大きさを付けない（置く側が箱を描く。タイトルバーのパレットの入力欄）
    Bare,
    /// サイドバーの入力欄（style.css 58〜60 行の #sidebar input。ブロックは枠の線を消す。shapes.css 442 行）
    Side,
    /// 一覧の中の名前の欄（新規・名前の変更。style.css 170 行の li.inputrow input）
    SideRow,
}

/// 消すボタン（×）を出すか: 消すボタンを持つ欄で、字があるときだけ（Chromium の input type="search" の
/// 取り消しボタン。Electron 版の index.html 46 行の #search・94 行の #find-input）
fn shows_clear(clearable: bool, empty: bool) -> bool {
    clearable && !empty
}

/// 消すボタンの × の字（太く、clear_color の色）。サイドバーの検索欄（set_clearable）と、メモ内の検索の欄
/// （editor/find_bar.rs）で同じものを使う
pub fn clear_mark() -> gpui::Div {
    div()
        .text_color(clear_color(crate::theme::is_dark()))
        // 線のアイコンでは細いので、太い × の字にする（Chromium の取り消しボタンの太さ）
        .text_size(px(CLEAR_SIZE))
        .font_weight(gpui::FontWeight::BOLD)
        .child("✕")
}

/// 消すボタンの色（Chromium の取り消しボタン: 暗いテーマは文字の色、明るいテーマは強調色。V23）
fn clear_color(dark: bool) -> gpui::Rgba {
    if dark {
        crate::theme::text()
    } else {
        crate::theme::accent_text()
    }
}

/// 形ごとの右の余白（消すボタンはこの内側に置く）
fn right_pad(look: Look) -> f32 {
    match look {
        Look::Bare => 0.,
        // px_2
        Look::Plain => 8.,
        Look::Side => side_padding(false).0,
        Look::SideRow => side_padding(true).0,
    }
}

/// 消すボタンの大きさ（px。Chromium の取り消しボタンと同じくらい）と、文字との間
const CLEAR_SIZE: f32 = 12.;
const CLEAR_GAP: f32 = 4.;

/// 検索の欄の虫めがね（15px）と字の間（8px）
const SEARCH_ICON_W: f32 = 23.;

/// サイドバーの入力欄の余白（横, 縦）。ふだんは 10px 5px（style.css 27 行の input）、一覧の中の名前の欄は 8px 1px
/// （170 行。行の高さに収める）
fn side_padding(row: bool) -> (f32, f32) {
    if row { (8., 1.) } else { (10., 5.) }
}

impl EventEmitter<InputEvent> for TextInput {}

impl TextInput {
    pub fn new(placeholder: impl Into<SharedString>, cx: &mut Context<Self>) -> Self {
        Self {
            focus_handle: cx.focus_handle(),
            content: SharedString::default(),
            placeholder: placeholder.into(),
            placeholder_key: None,
            selected_range: 0..0,
            selection_reversed: false,
            marked_range: None,
            last_layout: None,
            last_bounds: None,
            scroll_x: px(0.),
            is_selecting: false,
            masked: false,
            look: Look::Plain,
            placeholder_opacity: 1.,
            clearable: false,
            small_text: false,
            wrap: false,
            after_wrap: true,
            last_align: TextAlign::Left,
            goal_x: None,
            last_wrapped: None,
            last_line_height: px(0.),
        }
    }

    /// 欄の幅で折り返す（高さは段の数だけ伸びる）。Home・End は見えている段の頭と尻にする。
    /// ↑↓・Shift+Home などは、置く側が LineUp・SelectHome などに割り当てる（表のセル。editor/mod.rs）
    pub fn set_wrap(&mut self) {
        self.wrap = true;
    }

    /// 折り返して描くか。伏せ字の欄は、set_wrap を呼んでも折り返さない（1 行の欄のまま）。伏せ字は値のバイトの数だけ
    /// 「*」を描くので、折り返すと段の頭が全角の字の途中のバイトになり、Home の後に打つと落ちた（2026-12-03 のレビュー）。
    /// set_wrap・set_masked を呼ぶ順に関わらず、ここだけで決める
    fn wraps(&self) -> bool {
        self.wrap && !self.masked
    }

    pub fn text(&self) -> &str {
        &self.content
    }

    /// 伏せ字で表示するか（パスワードなど）。文字は 1 バイトごとに `*` で見せる（カーソルの位置がずれないように）
    pub fn set_masked(&mut self, masked: bool) {
        self.masked = masked;
    }

    /// Tab で移る所にする（GPUI の tab stop。設定の画面の入力欄）
    pub fn set_tab_stop(&mut self) {
        self.focus_handle = self.focus_handle.clone().tab_stop(true);
    }

    /// 枠・地・余白・文字の大きさを付けず、置く側の箱と文字の書式に従う
    pub fn set_bare(&mut self) {
        self.look = Look::Bare;
    }

    /// 案内の文字を、描くたびに今の言語で引く（`key` は n_ で印を付けた日本語。長く残る欄に使う）
    pub fn set_placeholder_key(&mut self, key: &'static str) {
        self.placeholder_key = Some(key);
    }

    /// 案内の文字を薄くする（`opacity` を補助の色に掛ける）
    pub fn set_placeholder_opacity(&mut self, opacity: f32) {
        self.placeholder_opacity = opacity;
    }

    /// 字があるとき、右端に消すボタン（×）を出す（Electron 版の input type="search"）。押すと空にし、フォーカスは欄に残す
    pub fn set_clearable(&mut self) {
        self.clearable = true;
    }

    /// 字を --fs-sm で描く（設定の行の文字の欄・数の欄。style.css 1050・1055・1056 行の .pref-num・textarea・.pref-line）。
    /// 字体は置く側の箱に従う（文字の欄は等幅を置く側で付ける）
    pub fn set_small_text(&mut self) {
        self.small_text = true;
    }

    /// サイドバーの色の入力欄にする（地 --side-input・枠 --side-line・薄い文字 --side-sub）
    pub fn set_side(&mut self) {
        self.look = Look::Side;
    }

    /// 一覧の中の名前の欄にする（サイドバーの色で、余白を詰め、枠を強調色にする。style.css 170 行の li.inputrow input）
    pub fn set_side_row(&mut self) {
        self.look = Look::SideRow;
    }

    /// 内容を置き換える（カーソルは末尾）。`Changed` を出す
    pub fn set_text(&mut self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.content = text.into();
        self.selected_range = self.content.len()..self.content.len();
        self.selection_reversed = false;
        self.marked_range = None;
        self.changed(cx);
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        cx.emit(InputEvent::Changed(self.content.to_string()));
        cx.notify();
    }

    fn left(&mut self, _: &Left, _: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            self.move_to(self.previous_boundary(self.cursor_offset()), cx);
        } else {
            self.move_to(self.selected_range.start, cx)
        }
    }

    fn right(&mut self, _: &Right, _: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            self.move_to(self.next_boundary(self.selected_range.end), cx);
        } else {
            self.move_to(self.selected_range.end, cx)
        }
    }

    fn select_left(&mut self, _: &SelectLeft, _: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.previous_boundary(self.cursor_offset()), cx);
    }

    fn select_right(&mut self, _: &SelectRight, _: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.next_boundary(self.cursor_offset()), cx);
    }

    fn select_all(&mut self, _: &SelectAll, _: &mut Window, cx: &mut Context<Self>) {
        self.select_all_text(cx)
    }

    /// `r` の範囲を選ぶ（文字の境目でない位置は使わない）
    pub fn select_range(&mut self, r: std::ops::Range<usize>, cx: &mut Context<Self>) {
        self.move_to(r.start, cx);
        self.select_to(r.end, cx)
    }

    /// 全体を選ぶ（開いたときに、入れてある文字をそのまま打ち直せるように）
    pub fn select_all_text(&mut self, cx: &mut Context<Self>) {
        self.move_to(0, cx);
        self.select_to(self.content.len(), cx)
    }

    fn home(&mut self, _: &Home, _: &mut Window, cx: &mut Context<Self>) {
        let (start, _) = self.row_bounds();
        self.move_to(start, cx);
    }

    fn end(&mut self, _: &End, _: &mut Window, cx: &mut Context<Self>) {
        let (_, end) = self.row_bounds();
        self.move_to(end, cx);
        // 段の尻は次の段の頭と同じ位置なので、この段の尻に描く
        self.after_wrap = false;
    }

    fn select_home(&mut self, _: &SelectHome, _: &mut Window, cx: &mut Context<Self>) {
        let (start, _) = self.row_bounds();
        self.select_to(start, cx);
    }

    fn select_end(&mut self, _: &SelectEnd, _: &mut Window, cx: &mut Context<Self>) {
        let (_, end) = self.row_bounds();
        self.select_to(end, cx);
        self.after_wrap = false;
    }

    fn doc_home(&mut self, _: &DocHome, _: &mut Window, cx: &mut Context<Self>) {
        self.move_to(0, cx);
    }

    fn doc_end(&mut self, _: &DocEnd, _: &mut Window, cx: &mut Context<Self>) {
        self.move_to(self.content.len(), cx);
    }

    fn select_doc_home(&mut self, _: &SelectDocHome, _: &mut Window, cx: &mut Context<Self>) {
        self.select_to(0, cx);
    }

    fn select_doc_end(&mut self, _: &SelectDocEnd, _: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.content.len(), cx);
    }

    fn line_up(&mut self, _: &LineUp, _: &mut Window, cx: &mut Context<Self>) {
        self.vertical(-1, false, cx);
    }

    fn line_down(&mut self, _: &LineDown, _: &mut Window, cx: &mut Context<Self>) {
        self.vertical(1, false, cx);
    }

    fn select_line_up(&mut self, _: &SelectLineUp, _: &mut Window, cx: &mut Context<Self>) {
        self.vertical(-1, true, cx);
    }

    fn select_line_down(&mut self, _: &SelectLineDown, _: &mut Window, cx: &mut Context<Self>) {
        self.vertical(1, true, cx);
    }

    /// 前に描いた段の頭の位置（折り返さない欄・まだ描いていない欄は [0]）
    fn row_starts(&self) -> Vec<usize> {
        match self.last_wrapped.as_ref().filter(|_| self.wraps()) {
            Some(l) => row_starts_of(l),
            None => vec![0],
        }
    }

    /// カーソルのある段の頭と尻（折り返さない欄は値の頭と尻）
    fn row_bounds(&self) -> (usize, usize) {
        let starts = self.row_starts();
        let r = row_of(&starts, self.cursor_offset(), self.after_wrap);
        (
            starts[r],
            starts.get(r + 1).copied().unwrap_or(self.content.len()),
        )
    }

    /// 前に描いた段 `r` の左端の位置（寄せた分。欄の左端から）
    fn row_x(&self, l: &WrappedLine, r: usize) -> Pixels {
        let width = self.last_bounds.map_or(px(0.), |b| b.size.width);
        l.aligned_row_x(r, self.last_align, width)
    }

    /// 見えている段を `dir`（-1 か 1）だけ動く。1 段目の ↑・最後の段の ↓ は動かない（1 行の欄と同じ）。
    /// 狙う横の位置は、続けて動く間は最初の位置のまま（短い段を通っても戻れる）
    fn vertical(&mut self, dir: isize, select: bool, cx: &mut Context<Self>) {
        let Some(l) = self.last_wrapped.clone().filter(|_| self.wraps()) else {
            return;
        };
        let lh = self.last_line_height;
        let Some(p) = l.position_for_index_biased(self.cursor_offset(), lh, self.after_wrap) else {
            return;
        };
        let starts = row_starts_of(&l);
        let from = (p.y / lh).round() as usize;
        let r = from as isize + dir;
        if r < 0 || r as usize >= starts.len() {
            return;
        }
        let r = r as usize;
        let goal = self.goal_x.unwrap_or(p.x + self.row_x(&l, from));
        let x = (goal - self.row_x(&l, r)).max(px(0.));
        let ix = match l.closest_index_for_position(point(x, lh * r as f32 + lh / 2.), lh) {
            Ok(i) | Err(i) => self.char_floor(i),
        };
        if select {
            self.select_to(ix, cx);
        } else {
            self.move_to(ix, cx);
        }
        self.after_wrap = !is_row_end(&starts, r, ix);
        self.goal_x = Some(goal);
    }

    /// `ix` 以下で一番近い字の境目
    fn char_floor(&self, ix: usize) -> usize {
        let mut ix = ix.min(self.content.len());
        while !self.content.is_char_boundary(ix) {
            ix -= 1;
        }
        ix
    }

    fn backspace(&mut self, _: &Backspace, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            self.select_to(self.previous_boundary(self.cursor_offset()), cx)
        }
        self.replace_text_in_range(None, "", window, cx)
    }

    fn delete(&mut self, _: &Delete, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            self.select_to(self.next_boundary(self.cursor_offset()), cx)
        }
        self.replace_text_in_range(None, "", window, cx)
    }

    fn word_left(&mut self, _: &WordLeft, _: &mut Window, cx: &mut Context<Self>) {
        self.move_to(prev_word_start(&self.content, self.cursor_offset()), cx);
    }

    fn word_right(&mut self, _: &WordRight, _: &mut Window, cx: &mut Context<Self>) {
        self.move_to(next_word_end(&self.content, self.cursor_offset()), cx);
    }

    fn select_word_left(&mut self, _: &SelectWordLeft, _: &mut Window, cx: &mut Context<Self>) {
        self.select_to(prev_word_start(&self.content, self.cursor_offset()), cx);
    }

    fn select_word_right(&mut self, _: &SelectWordRight, _: &mut Window, cx: &mut Context<Self>) {
        self.select_to(next_word_end(&self.content, self.cursor_offset()), cx);
    }

    /// 選んでいればそれを、無ければカーソルの左の語を消す
    fn delete_word_left(
        &mut self,
        _: &DeleteWordLeft,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.selected_range.is_empty() {
            self.select_to(prev_word_start(&self.content, self.cursor_offset()), cx)
        }
        self.replace_text_in_range(None, "", window, cx)
    }

    fn delete_word_right(
        &mut self,
        _: &DeleteWordRight,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.selected_range.is_empty() {
            self.select_to(next_word_end(&self.content, self.cursor_offset()), cx)
        }
        self.replace_text_in_range(None, "", window, cx)
    }

    fn paste(&mut self, _: &Paste, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            // 1 行の入力欄なので、改行は空白にする
            self.replace_text_in_range(None, &text.replace(['\r', '\n'], " "), window, cx);
        }
    }

    fn copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        if !self.selected_range.is_empty() && !self.masked {
            cx.write_to_clipboard(ClipboardItem::new_string(
                self.content[self.selected_range.clone()].to_string(),
            ));
        }
    }

    fn cut(&mut self, _: &Cut, window: &mut Window, cx: &mut Context<Self>) {
        if !self.selected_range.is_empty() && !self.masked {
            cx.write_to_clipboard(ClipboardItem::new_string(
                self.content[self.selected_range.clone()].to_string(),
            ));
            self.replace_text_in_range(None, "", window, cx)
        }
    }

    fn submit(&mut self, _: &Submit, _: &mut Window, cx: &mut Context<Self>) {
        if submits(self.marked_range.as_ref()) {
            cx.emit(InputEvent::Submitted);
        }
    }

    fn clear(&mut self, _: &Clear, _: &mut Window, cx: &mut Context<Self>) {
        if !self.content.is_empty() {
            self.set_text("", cx);
        }
    }

    fn on_mouse_down(&mut self, event: &MouseDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let (ix, after) = self.hit(event.position);
        // 折り返す欄のダブルクリックは、語を選ぶ（Electron 版の <input> と同じ）
        if self.wraps() && event.click_count >= 2 {
            self.is_selecting = false;
            let r = word_at(&self.content, ix);
            self.move_to(r.start, cx);
            self.select_to(r.end, cx);
            return;
        }
        self.is_selecting = true;
        if event.modifiers.shift {
            self.select_to(ix, cx);
        } else {
            self.move_to(ix, cx)
        }
        self.after_wrap = after;
    }

    fn on_mouse_up(&mut self, _: &MouseUpEvent, _: &mut Window, _: &mut Context<Self>) {
        self.is_selecting = false;
    }

    fn on_mouse_move(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.is_selecting {
            let (ix, after) = self.hit(event.position);
            self.select_to(ix, cx);
            self.after_wrap = after;
        }
    }

    fn move_to(&mut self, offset: usize, cx: &mut Context<Self>) {
        self.selected_range = offset..offset;
        self.selection_reversed = false;
        self.after_wrap = true;
        self.goal_x = None;
        cx.notify()
    }

    fn cursor_offset(&self) -> usize {
        if self.selection_reversed {
            self.selected_range.start
        } else {
            self.selected_range.end
        }
    }

    /// 画面の位置にいちばん近い字の境目と、そこを次の段の頭として描くか（折り返す欄で、段の尻を押したら false）
    fn hit(&self, position: Point<Pixels>) -> (usize, bool) {
        let (Some(bounds), Some(l)) = (
            self.last_bounds.as_ref(),
            self.last_wrapped.as_ref().filter(|_| self.wraps()),
        ) else {
            return (self.index_for_mouse_position(position), true);
        };
        if self.content.is_empty() {
            return (0, true);
        }
        let local = position - bounds.origin;
        if local.y < px(0.) {
            return (0, true);
        }
        if local.y > bounds.size.height {
            return (self.content.len(), false);
        }
        let lh = self.last_line_height;
        let starts = row_starts_of(l);
        let r = ((local.y / lh).floor() as usize).min(starts.len() - 1);
        let x = (local.x - self.row_x(l, r)).max(px(0.));
        let ix = match l.closest_index_for_position(point(x, lh * r as f32 + lh / 2.), lh) {
            Ok(i) | Err(i) => self.char_floor(i),
        };
        (ix, !is_row_end(&starts, r, ix))
    }

    fn index_for_mouse_position(&self, position: Point<Pixels>) -> usize {
        if self.content.is_empty() {
            return 0;
        }
        let (Some(bounds), Some(line)) = (self.last_bounds.as_ref(), self.last_layout.as_ref())
        else {
            return 0;
        };
        if position.y < bounds.top() {
            return 0;
        }
        if position.y > bounds.bottom() {
            return self.content.len();
        }
        // 伏せ字のときは、表示の位置が文字の途中に当たることがあるので、文字の境目に戻す
        let x = position.x - bounds.left() + self.scroll_x;
        let mut ix = line.closest_index_for_x(x).min(self.content.len());
        while !self.content.is_char_boundary(ix) {
            ix -= 1;
        }
        // 書記素（国旗・結合の濁点など）の途中なら、点に近い方の書記素の境目へ（本文と同じ。grapheme_hit.rs）。
        // 伏せ字のときは表示の字（●）が中身と違うので、表示の字の境目のまま
        if line.text == self.content {
            ix = crate::grapheme_hit::round_to_grapheme(&self.content, ix, f32::from(x), |b| {
                Some(f32::from(line.x_for_index(b)))
            });
        }
        ix
    }

    fn select_to(&mut self, offset: usize, cx: &mut Context<Self>) {
        self.after_wrap = true;
        self.goal_x = None;
        if self.selection_reversed {
            self.selected_range.start = offset
        } else {
            self.selected_range.end = offset
        };
        if self.selected_range.end < self.selected_range.start {
            self.selection_reversed = !self.selection_reversed;
            self.selected_range = self.selected_range.end..self.selected_range.start;
        }
        cx.notify()
    }

    fn previous_boundary(&self, offset: usize) -> usize {
        self.content
            .grapheme_indices(true)
            .rev()
            .find_map(|(idx, _)| (idx < offset).then_some(idx))
            .unwrap_or(0)
    }

    fn next_boundary(&self, offset: usize) -> usize {
        self.content
            .grapheme_indices(true)
            .find_map(|(idx, _)| (idx > offset).then_some(idx))
            .unwrap_or(self.content.len())
    }

    /// IME から渡された範囲（UTF-16）を、置き換える範囲（UTF-8）にする。
    /// 指定がなければ未確定文字、それもなければ選択範囲
    fn target_range(&self, range_utf16: Option<&Range<usize>>) -> Range<usize> {
        range_utf16
            .map(|r| utf16_range_to_utf8(&self.content, r))
            .or(self.marked_range.clone())
            .unwrap_or(self.selected_range.clone())
    }
}

fn utf16_to_utf8(text: &str, utf16_offset: usize) -> usize {
    let mut utf8 = 0;
    let mut utf16 = 0;
    for ch in text.chars() {
        if utf16 >= utf16_offset {
            break;
        }
        utf16 += ch.len_utf16();
        utf8 += ch.len_utf8();
    }
    utf8
}

fn utf8_to_utf16(text: &str, utf8_offset: usize) -> usize {
    text[..utf8_offset.min(text.len())].encode_utf16().count()
}

fn utf16_range_to_utf8(text: &str, r: &Range<usize>) -> Range<usize> {
    utf16_to_utf8(text, r.start)..utf16_to_utf8(text, r.end)
}

fn utf8_range_to_utf16(text: &str, r: &Range<usize>) -> Range<usize> {
    utf8_to_utf16(text, r.start)..utf8_to_utf16(text, r.end)
}

impl EntityInputHandler for TextInput {
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        actual_range: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let range = utf16_range_to_utf8(&self.content, &range_utf16);
        actual_range.replace(utf8_range_to_utf16(&self.content, &range));
        Some(self.content[range].to_string())
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: utf8_range_to_utf16(&self.content, &self.selected_range),
            reversed: self.selection_reversed,
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked_range
            .as_ref()
            .map(|range| utf8_range_to_utf16(&self.content, range))
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.marked_range = None;
        cx.notify();
    }

    /// 確定した文字の挿入（キー入力と IME の確定）
    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // OS のファイルの窓を出している間は入れない（字が 2 回ずつ入るため。file_pick.rs）
        if crate::file_pick::is_open() {
            return;
        }
        let range = self.target_range(range_utf16.as_ref());
        self.content =
            (self.content[0..range.start].to_owned() + new_text + &self.content[range.end..])
                .into();
        self.selected_range = range.start + new_text.len()..range.start + new_text.len();
        self.marked_range = None;
        self.changed(cx);
    }

    /// IME の未確定文字の更新。検索は確定してから行うので、ここでは Changed を出さない
    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        new_selected_range_utf16: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if crate::file_pick::is_open() {
            return;
        }
        let range = self.target_range(range_utf16.as_ref());
        self.content =
            (self.content[0..range.start].to_owned() + new_text + &self.content[range.end..])
                .into();
        self.marked_range =
            (!new_text.is_empty()).then(|| range.start..range.start + new_text.len());
        // IME の選択範囲は未確定文字の中の位置（UTF-16）。gpui のサンプルにあった終端のずれは直してある（spikes/ime-test）
        self.selected_range = new_selected_range_utf16
            .as_ref()
            .map(|r| utf16_range_to_utf8(new_text, r))
            .map(|r| range.start + r.start..range.start + r.end)
            .unwrap_or_else(|| range.start + new_text.len()..range.start + new_text.len());
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let range = utf16_range_to_utf8(&self.content, &range_utf16);
        // 折り返す欄: 範囲の頭の段に置く（候補の窓は、変換中の字の頭の下に出る）。同じ段に収まれば尻まで
        if let Some(l) = self.last_wrapped.as_ref().filter(|_| self.wraps()) {
            let lh = self.last_line_height;
            let a = l.position_for_index_biased(range.start, lh, true)?;
            let b = l
                .position_for_index_biased(range.end, lh, false)
                .filter(|b| b.y == a.y)
                .unwrap_or(a);
            let dx = self.row_x(l, (a.y / lh).round() as usize);
            return Some(Bounds::from_corners(
                bounds.origin + point(a.x + dx, a.y),
                bounds.origin + point(b.x + dx, b.y + lh),
            ));
        }
        let last_layout = self.last_layout.as_ref()?;
        Some(Bounds::from_corners(
            point(
                bounds.left() + last_layout.x_for_index(range.start) - self.scroll_x,
                bounds.top(),
            ),
            point(
                bounds.left() + last_layout.x_for_index(range.end) - self.scroll_x,
                bounds.bottom(),
            ),
        ))
    }

    fn character_index_for_point(
        &mut self,
        point: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        if self.wraps() {
            let (ix, _) = self.hit(point);
            return Some(utf8_to_utf16(&self.content, ix));
        }
        let bounds = self.last_bounds?;
        let last_layout = self.last_layout.as_ref()?;
        if last_layout.text != self.content {
            return None;
        }
        let utf8_index = last_layout.index_for_x(point.x - bounds.left() + self.scroll_x)?;
        Some(utf8_to_utf16(&self.content, utf8_index))
    }
}

/// 欄より長い文字を左へ送る量を決める。カーソル（`caret`。文字の左端からの位置）が欄の中に入るように、
/// 今の量（`scroll`）から必要な分だけ動かす。文字が欄に収まるときは 0。右に空きを作らない
fn scroll_for(caret: f32, scroll: f32, width: f32, text_width: f32) -> f32 {
    if width <= 0. || text_width <= width {
        return 0.;
    }
    let mut s = scroll;
    if caret - s > width {
        s = caret - width;
    }
    if caret - s < 0. {
        s = caret;
    }
    s.clamp(0., text_width - width)
}

/// 左へ送る量を、字の切れ目にそろえる（左端の字を半分で切らない。V24）。`boundaries` は字の切れ目の位置（左から順）。
/// 送る量以上で一番近い切れ目にする（送る量が増えるだけなので、カーソルは欄の内に残る）
fn snap_scroll(scroll: f32, boundaries: impl IntoIterator<Item = f32>) -> f32 {
    if scroll <= 0. {
        return 0.;
    }
    boundaries
        .into_iter()
        .find(|&x| x >= scroll)
        .unwrap_or(scroll)
}

/// 入力欄の 1 行を描き、IME の入力先を登録する要素
struct TextElement {
    input: Entity<TextInput>,
}

struct PrepaintState {
    /// 文字を左へ送る量
    scroll_x: Pixels,
    line: Option<ShapedLine>,
    /// 折り返す欄の段（set_wrap）。こちらがあれば line は無い
    wrapped: Option<WrappedLine>,
    cursor: Option<PaintQuad>,
    /// 選んでいる所（折り返す欄では段ごとに 1 つ）
    selections: Vec<PaintQuad>,
}

impl IntoElement for TextElement {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

/// 欄に描く字（空なら案内の字、伏せ字なら `*`）と、字の書式の並び（変換中の字には下線）と、字の大きさ
fn display_runs(input: &TextInput, window: &Window) -> (SharedString, Vec<TextRun>, Pixels) {
    let style = window.text_style();
    let content = input.content.clone();
    let (display_text, text_color) = if content.is_empty() {
        let muted = if matches!(input.look, Look::Side | Look::SideRow) {
            crate::theme::side_muted()
        } else {
            crate::theme::muted()
        };
        {
            let mut muted: gpui::Hsla = muted.into();
            muted.a *= input.placeholder_opacity;
            // 鍵から引いた文は 'static なので、SharedString にしても割り当てない
            let text = match input.placeholder_key {
                Some(key) => SharedString::new_static(crate::i18n::tr(key)),
                None => input.placeholder.clone(),
            };
            (text, muted)
        }
    } else if input.masked {
        (SharedString::from("*".repeat(content.len())), style.color)
    } else {
        (content, style.color)
    };
    let run = TextRun {
        len: display_text.len(),
        font: style.font(),
        color: text_color,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    // 変換中の文字には下線を引く
    let runs = if let Some(marked) = input.marked_range.as_ref() {
        vec![
            TextRun {
                len: marked.start,
                ..run.clone()
            },
            TextRun {
                len: marked.end - marked.start,
                underline: Some(UnderlineStyle {
                    color: Some(run.color),
                    thickness: px(1.0),
                    wavy: false,
                }),
                ..run.clone()
            },
            TextRun {
                len: display_text.len() - marked.end,
                ..run
            },
        ]
        .into_iter()
        .filter(|run| run.len > 0)
        .collect()
    } else {
        vec![run]
    };
    let font_size = style.font_size.to_pixels(window.rem_size());
    (display_text, runs, font_size)
}

/// 折り返す欄の段の高さ。表示中のセルの字（StyledText）と同じく丸めない（window.line_height は丸めるので、段が増えるほど
/// 表示のときの段とずれた。2026-12-03）
fn wrap_line_height(window: &Window) -> Pixels {
    let style = window.text_style();
    let font_size = style.font_size.to_pixels(window.rem_size());
    style
        .line_height
        .to_pixels(font_size.into(), window.rem_size())
}

/// 折り返した段 `l` の、段ごとの頭の位置（1 段目は 0）
fn row_starts_of(l: &WrappedLine) -> Vec<usize> {
    std::iter::once(0)
        .chain(
            l.wrap_boundaries()
                .iter()
                .map(|b| l.unwrapped_layout.runs[b.run_ix].glyphs[b.glyph_ix].index),
        )
        .collect()
}

/// 位置 `ix` のある段。段の境目は、`after_wrap` なら次の段の頭、でなければ前の段の尻
fn row_of(starts: &[usize], ix: usize, after_wrap: bool) -> usize {
    let r = starts.partition_point(|&s| s <= ix).saturating_sub(1);
    if !after_wrap && r > 0 && starts[r] == ix {
        r - 1
    } else {
        r
    }
}

/// `ix` が `r` 段目の尻（次の段の頭と同じ位置）か。最後の段の尻は、次の段が無いので違う
fn is_row_end(starts: &[usize], r: usize, ix: usize) -> bool {
    starts.get(r + 1) == Some(&ix)
}

/// `ix` の所の語（Unicode の語の境目。UAX #29）。値の尻なら最後の語
fn word_at(text: &str, ix: usize) -> Range<usize> {
    let mut last = 0..0;
    for (i, w) in text.split_word_bound_indices() {
        last = i..i + w.len();
        if ix < last.end {
            break;
        }
    }
    last
}

impl Element for TextElement {
    type RequestLayoutState = ();
    type PrepaintState = PrepaintState;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        // 親の幅の 100% が決まらない並べ方（親の幅が中身の幅で決まる所）でも、欄の幅いっぱいに伸ばす。
        //   伸ばさないと幅 0 になり、打った字が「欄より長い」として左へ送られ、見えなくなった（帳面の設定の「更新の確認先」）
        style.flex_grow = 1.;
        style.min_size.width = px(0.).into();
        let input = self.input.read(cx);
        if !input.wraps() {
            style.size.height = window.line_height().into();
            return (window.request_layout(style, [], cx), ());
        }
        // 折り返す欄: 決まった幅で折り返した段の数だけの高さ（表示中のセルの字と同じ shape_text の折り返し）。
        //   測るのは、この欄の字だけ（表の列の幅は変えない。table_view.rs）
        let (text, runs, font_size) = display_runs(input, window);
        let line_height = wrap_line_height(window);
        let id = window.request_measured_layout(style, move |known, available, window, _| {
            let width = known.width.or(match available.width {
                AvailableSpace::Definite(w) => Some(w),
                _ => None,
            });
            let line = window
                .text_system()
                .shape_text(text.clone(), font_size, &runs, width, None)
                .ok()
                .and_then(|lines| lines.into_iter().next());
            let rows = line.as_ref().map_or(1, |l| l.wrap_boundaries().len() + 1);
            let width = width.unwrap_or_else(|| line.map_or(px(0.), |l| l.width()));
            size(width, line_height * rows as f32)
        });
        (id, ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let input = self.input.read(cx);
        let selected_range = input.selected_range.clone();
        let cursor = input.cursor_offset();
        let prev_scroll = input.scroll_x;
        let is_empty = input.content.is_empty();
        let (display_text, runs, font_size) = display_runs(input, window);
        if input.wraps() {
            return prepaint_wrapped(input, display_text, &runs, font_size, bounds, window);
        }
        let line = window
            .text_system()
            .shape_line(display_text.clone(), font_size, &runs, None);
        // 欄より長い文字は、カーソルが見える所まで左へ送る（HTML の input と同じ）。空の欄の薄い字は送らない
        let scroll_x = if is_empty {
            px(0.)
        } else {
            let s = scroll_for(
                f32::from(line.x_for_index(cursor)),
                f32::from(prev_scroll),
                f32::from(bounds.size.width),
                f32::from(line.width),
            );
            // 左端の字を半分で切らない（V24）
            px(snap_scroll(
                s,
                display_text
                    .char_indices()
                    .map(|(i, _)| f32::from(line.x_for_index(i))),
            ))
        };
        let left = bounds.left() - scroll_x;

        let (selection, cursor) = if selected_range.is_empty() {
            (
                None,
                Some(fill(
                    Bounds::new(
                        point(left + line.x_for_index(cursor), bounds.top()),
                        size(px(1.5), bounds.bottom() - bounds.top()),
                    ),
                    crate::theme::text(),
                )),
            )
        } else {
            (
                Some(fill(
                    Bounds::from_corners(
                        point(left + line.x_for_index(selected_range.start), bounds.top()),
                        point(left + line.x_for_index(selected_range.end), bounds.bottom()),
                    ),
                    crate::theme::selection(),
                )),
                None,
            )
        };
        PrepaintState {
            scroll_x,
            line: Some(line),
            wrapped: None,
            cursor,
            selections: selection.into_iter().collect(),
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let focus_handle = self.input.read(cx).focus_handle.clone();
        window.handle_input(
            &focus_handle,
            ElementInputHandler::new(bounds, self.input.clone()),
            cx,
        );
        let line = prepaint.line.take();
        let wrapped = prepaint.wrapped.take();
        if line.is_none() && wrapped.is_none() {
            return;
        }
        let align = window.text_style().text_align;
        let scroll_x = prepaint.scroll_x;
        let selections = std::mem::take(&mut prepaint.selections);
        let cursor = prepaint
            .cursor
            .take()
            .filter(|_| focus_handle.is_focused(window));
        let line_height = if wrapped.is_some() {
            wrap_line_height(window)
        } else {
            window.line_height()
        };
        // 欄の外にはみ出す分は描かない（長い語を入れても、枠を突き抜けない）。カーソルの太さの分だけ右を広げる
        let mut clip = bounds;
        clip.size.width += px(2.);
        window.with_content_mask(Some(gpui::ContentMask { bounds: clip }), |window| {
            for selection in selections {
                window.paint_quad(selection)
            }
            let origin = point(bounds.left() - scroll_x, bounds.top());
            let painted = match (&line, &wrapped) {
                (Some(line), _) => line.paint(origin, line_height, window, cx),
                (_, Some(w)) => {
                    w.paint(bounds.origin, line_height, align, Some(bounds), window, cx)
                }
                _ => Ok(()),
            };
            if let Err(err) = painted {
                eprintln!("入力欄の描画に失敗しました: {err:?}");
            }
            if let Some(cursor) = cursor {
                window.paint_quad(cursor);
            }
        });
        self.input.update(cx, |input, _| {
            input.last_layout = line;
            input.last_wrapped = wrapped;
            input.last_bounds = Some(bounds);
            input.last_align = align;
            input.last_line_height = line_height;
            input.scroll_x = scroll_x;
        });
    }
}

/// 折り返す欄の、段・カーソル・選んでいる所（段ごと）を決める
fn prepaint_wrapped(
    input: &TextInput,
    display_text: SharedString,
    runs: &[TextRun],
    font_size: Pixels,
    bounds: Bounds<Pixels>,
    window: &mut Window,
) -> PrepaintState {
    let lh = wrap_line_height(window);
    let wrapped = window
        .text_system()
        .shape_text(display_text, font_size, runs, Some(bounds.size.width), None)
        .ok()
        .and_then(|lines| lines.into_iter().next());
    let Some(l) = wrapped else {
        return PrepaintState {
            scroll_x: px(0.),
            line: None,
            wrapped: None,
            cursor: None,
            selections: Vec::new(),
        };
    };
    let o = bounds.origin;
    let align = window.text_style().text_align;
    let row_x = |k: usize| l.aligned_row_x(k, align, bounds.size.width);
    let r = input.selected_range.clone();
    let (cursor, selections) = if r.is_empty() {
        let p = l
            .position_for_index_biased(input.cursor_offset(), lh, input.after_wrap)
            .unwrap_or_default();
        let at = o + point(p.x + row_x((p.y / lh).round() as usize), p.y);
        let quad = fill(Bounds::new(at, size(px(1.5), lh)), crate::theme::text());
        (Some(quad), Vec::new())
    } else {
        let starts = row_starts_of(&l);
        let len = l.len();
        // 段 k の尻の横の位置（段の字の幅）
        let row_end_x = |k: usize| {
            let end = starts.get(k + 1).copied().unwrap_or(len);
            l.position_for_index_biased(end, lh, false)
                .map_or(px(0.), |p| p.x)
        };
        let a = l
            .position_for_index_biased(r.start, lh, true)
            .unwrap_or_default();
        let b = l
            .position_for_index_biased(r.end, lh, false)
            .unwrap_or_default();
        let (ra, rb) = ((a.y / lh).round() as usize, (b.y / lh).round() as usize);
        let quad = |k: usize, x0: Pixels, x1: Pixels| {
            fill(
                Bounds::from_corners(
                    o + point(x0 + row_x(k), lh * k as f32),
                    o + point(x1 + row_x(k), lh * (k + 1) as f32),
                ),
                crate::theme::selection(),
            )
        };
        let quads = if ra == rb {
            vec![quad(ra, a.x, b.x)]
        } else {
            std::iter::once(quad(ra, a.x, row_end_x(ra)))
                .chain((ra + 1..rb).map(|k| quad(k, px(0.), row_end_x(k))))
                .chain(std::iter::once(quad(rb, px(0.), b.x)))
                .collect()
        };
        (None, quads)
    };
    PrepaintState {
        scroll_x: px(0.),
        line: None,
        wrapped: Some(l),
        cursor,
        selections,
    }
}

impl Render for TextInput {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let focused = self.focus_handle.is_focused(window);
        let clear = shows_clear(self.clearable, self.content.is_empty());
        div()
            .key_context("TextInput")
            .track_focus(&self.focus_handle(cx))
            .cursor(CursorStyle::IBeam)
            .on_action(cx.listener(Self::backspace))
            .on_action(cx.listener(Self::delete))
            .on_action(cx.listener(Self::left))
            .on_action(cx.listener(Self::right))
            .on_action(cx.listener(Self::select_left))
            .on_action(cx.listener(Self::select_right))
            .on_action(cx.listener(Self::select_all))
            .on_action(cx.listener(Self::home))
            .on_action(cx.listener(Self::end))
            .on_action(cx.listener(Self::paste))
            .on_action(cx.listener(Self::cut))
            .on_action(cx.listener(Self::copy))
            .on_action(cx.listener(Self::submit))
            .on_action(cx.listener(Self::clear))
            .on_action(cx.listener(Self::word_left))
            .on_action(cx.listener(Self::word_right))
            .on_action(cx.listener(Self::select_word_left))
            .on_action(cx.listener(Self::select_word_right))
            .on_action(cx.listener(Self::delete_word_left))
            .on_action(cx.listener(Self::delete_word_right))
            .on_action(cx.listener(Self::select_home))
            .on_action(cx.listener(Self::select_end))
            .on_action(cx.listener(Self::doc_home))
            .on_action(cx.listener(Self::doc_end))
            .on_action(cx.listener(Self::select_doc_home))
            .on_action(cx.listener(Self::select_doc_end))
            .on_action(cx.listener(Self::line_up))
            .on_action(cx.listener(Self::line_down))
            .on_action(cx.listener(Self::select_line_up))
            .on_action(cx.listener(Self::select_line_down))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .w_full()
            // 中の 1 行（TextElement）を、残りの幅いっぱいに伸ばす（下の request_layout の flex_grow）
            .flex()
            // フォーカスの印は形ごと（shape::input_frame。style.css 29 行）
            .map(|d| match self.look {
                Look::Bare => d,
                Look::Plain => crate::shape::input_frame(
                    d.px_2().py_1().rounded(crate::shape::radius()).border_1(),
                    focused,
                    crate::theme::border(),
                )
                .bg(crate::theme::bg())
                .line_height(px(22.))
                .text_size(if self.small_text {
                    crate::style::fs_sm()
                } else {
                    px(14.)
                }),
                // input の padding 5px 10px・行の高さ 1.6（style.css 9・27 行）
                Look::Side | Look::SideRow => {
                    let row = self.look == Look::SideRow;
                    let (x, y) = side_padding(row);
                    crate::shape::input_frame(
                        d.px(px(x))
                            // サイドバーの検索の欄は、左に虫めがねの場所を空ける
                            .when(!row, |d| d.pl(px(x + SEARCH_ICON_W)))
                            .py(px(y))
                            .rounded(crate::shape::radius())
                            .border_1(),
                        focused,
                        if row {
                            crate::theme::accent()
                        } else {
                            // ふだんは枠を出さず、地だけで示す（フォーカスの間だけ枠が出る）
                            gpui::rgba(0)
                        },
                    )
                    .bg(crate::theme::side_input())
                    .text_color(crate::theme::side_text())
                    .text_size(crate::style::fs_ui())
                    .line_height(crate::style::fs_ui() * 1.6)
                }
            })
            // 消すボタン（×）: 右の余白の内側に、強調色で（Chromium の取り消しボタン）。押すと空にし、フォーカスは欄に残す
            .when(clear, |d| {
                let pad = right_pad(self.look);
                d.relative().pr(px(pad + CLEAR_SIZE + CLEAR_GAP)).child(
                    div()
                        .id("input-clear")
                        .absolute()
                        .right(px(pad))
                        .top_0()
                        .bottom_0()
                        .flex()
                        .items_center()
                        .cursor(CursorStyle::PointingHand)
                        .child(clear_mark())
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, window, cx| {
                                // 欄の押下（カーソルを置く）にはしない
                                cx.stop_propagation();
                                this.set_text("", cx);
                                window.focus(&this.focus_handle);
                            }),
                        ),
                )
            })
            .child(TextElement { input: cx.entity() })
    }
}

impl Focusable for TextInput {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

/// Enter で確定（Submitted）を出すか。`marked` は IME で変換中の範囲
fn submits(marked: Option<&Range<usize>>) -> bool {
    marked.is_none()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// IME で変換中の Enter は変換の確定なので、欄の確定にしない（Electron 版 palette.js 310 行の !e.isComposing）。
    /// 1 行の入力欄（検索・Ctrl+P・パレット・名前・タグ・設定の欄）はすべてこの TextInput を使う
    #[test]
    fn enter_while_composing_does_not_submit() {
        assert!(!submits(Some(&(0..3))));
        assert!(submits(None));
    }

    #[test]
    fn scroll_starts_at_a_character_boundary() {
        // 字の切れ目が 0・7.5・15・22.5 のとき、10 送るなら 15 から見せる（7.5〜15 の字を半分で切らない）
        assert_eq!(snap_scroll(10., [0., 7.5, 15., 22.5]), 15.);
        // ちょうど切れ目なら、そのまま
        assert_eq!(snap_scroll(7.5, [0., 7.5, 15.]), 7.5);
        // 送らないときは 0
        assert_eq!(snap_scroll(0., [0., 7.5]), 0.);
    }

    #[test]
    fn clear_button_color_follows_brightness() {
        assert_eq!(clear_color(true), crate::theme::text());
        assert_eq!(clear_color(false), crate::theme::accent_text());
    }

    #[test]
    fn clear_button_only_with_text() {
        assert!(shows_clear(true, false));
        assert!(!shows_clear(true, true));
        assert!(!shows_clear(false, false));
    }

    #[test]
    fn name_row_padding_is_tighter() {
        assert_eq!(side_padding(false), (10., 5.));
        assert_eq!(side_padding(true), (8., 1.));
    }

    /// Ctrl+←→・Ctrl+Backspace・Ctrl+Delete の語の境目（空白は飛ばす。Electron 版の <input> と同じ）
    #[test]
    fn word_boundaries() {
        let t = "foo bar.baz  qux";
        assert_eq!(prev_word_start(t, t.len()), 13); // qux の頭
        // 空白を飛ばして bar.baz の頭（UAX #29 では、英字に挟まれた . は語を切らない。Chromium の ICU も同じ）
        assert_eq!(prev_word_start(t, 13), 4);
        assert_eq!(prev_word_start(t, 4), 0);
        assert_eq!(prev_word_start(t, 0), 0);
        assert_eq!(next_word_end(t, 0), 3);
        assert_eq!(next_word_end(t, 3), 11); // 空白を飛ばして bar.baz の終わり
        assert_eq!(next_word_end(t, 11), t.len());
        assert_eq!(next_word_end(t, t.len()), t.len());
        // 日本語も文字の境目で止まる（途中のバイトにしない）
        let j = "りんご みかん";
        let a = prev_word_start(j, j.len());
        assert!(j.is_char_boundary(a) && a > 0 && a < j.len());
    }

    /// 入力欄の割り当てに、語の単位の移動・選択・削除がある
    #[test]
    fn word_keys_are_bound() {
        let keymap = gpui::Keymap::new(key_bindings());
        let ctx = [gpui::KeyContext::parse("TextInput").expect("文脈")];
        for (key, action) in [
            ("ctrl-left", "text_input::WordLeft"),
            ("ctrl-right", "text_input::WordRight"),
            ("ctrl-shift-left", "text_input::SelectWordLeft"),
            ("ctrl-shift-right", "text_input::SelectWordRight"),
            ("ctrl-backspace", "text_input::DeleteWordLeft"),
            ("ctrl-delete", "text_input::DeleteWordRight"),
        ] {
            let (found, _) =
                keymap.bindings_for_input(&[gpui::Keystroke::parse(key).expect("キー")], &ctx);
            assert_eq!(
                found.first().map(|b| b.action().name()),
                Some(action),
                "{key}"
            );
        }
    }

    /// 欄より長い語を入れても、カーソルが欄の中に見える所まで文字を送る（枠を突き抜けて描かない）
    #[test]
    fn long_text_scrolls_to_keep_the_caret_in_view() {
        // 欄に収まる文字は送らない
        assert_eq!(scroll_for(80., 0., 100., 80.), 0.);
        assert_eq!(scroll_for(80., 30., 100., 80.), 0.);
        // 末尾に打ち足すと、カーソルが欄の右端に来る所まで送る
        assert_eq!(scroll_for(250., 0., 100., 250.), 150.);
        // 欄の中でカーソルを動かす間は、送る量を変えない
        assert_eq!(scroll_for(200., 150., 100., 250.), 150.);
        // 左へ出たら、カーソルが左端に来る所まで戻す。Home なら先頭
        assert_eq!(scroll_for(120., 150., 100., 250.), 120.);
        assert_eq!(scroll_for(0., 150., 100., 250.), 0.);
        // 文字を消して短くなったら、右に空きを作らない
        assert_eq!(scroll_for(160., 150., 100., 160.), 60.);
        // どの場合も、カーソルは欄の中にある
        for caret in [0., 10., 99., 100., 101., 180., 250.] {
            for scroll in [0., 50., 150.] {
                let s = scroll_for(caret, scroll, 100., 250.);
                assert!(
                    (0. ..=100.).contains(&(caret - s)),
                    "caret {caret} scroll {scroll}"
                );
            }
        }
    }

    /// 折り返す欄の段: 境目の位置は、after_wrap なら次の段の頭、でなければ前の段の尻（End・段の尻を押したとき）
    #[test]
    fn wrapped_rows_split_at_the_boundary_by_affinity() {
        let starts = [0, 10, 20];
        assert_eq!(row_of(&starts, 0, true), 0);
        assert_eq!(row_of(&starts, 5, false), 0);
        assert_eq!(row_of(&starts, 10, true), 1);
        assert_eq!(row_of(&starts, 10, false), 0);
        // 1 段目の頭は、前の段が無いので 1 段目
        assert_eq!(row_of(&starts, 0, false), 0);
        assert_eq!(row_of(&starts, 25, true), 2);
        // 段の尻は次の段の頭と同じ位置。最後の段の尻（値の尻）は、次の段が無いので段の尻として扱わない
        assert!(is_row_end(&starts, 0, 10));
        assert!(!is_row_end(&starts, 1, 10));
        assert!(!is_row_end(&starts, 2, 30));
    }

    /// 折り返す欄のダブルクリックで選ぶ語（UAX #29。値の尻なら最後の語）
    #[test]
    fn double_click_selects_the_word_under_the_point() {
        let t = "word01 word02";
        assert_eq!(word_at(t, 0), 0..6);
        assert_eq!(word_at(t, 3), 0..6);
        assert_eq!(word_at(t, 6), 6..7);
        assert_eq!(word_at(t, 9), 7..13);
        assert_eq!(word_at(t, t.len()), 7..13);
        assert_eq!(word_at("", 0), 0..0);
    }

    #[test]
    fn offsets_round_trip() {
        let s = "a𠮷あ";
        assert_eq!(utf8_to_utf16(s, 5), 3);
        assert_eq!(utf16_to_utf8(s, 3), 5);
        assert_eq!(utf16_range_to_utf8(s, &(1..4)), 1..8);
        assert_eq!(utf8_range_to_utf16(s, &(1..8)), 1..4);
    }
}
