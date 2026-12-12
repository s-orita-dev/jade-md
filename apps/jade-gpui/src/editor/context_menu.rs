//! 本文の右クリックのメニュー（Electron 版の format.js の openFormatMenu・menuItems・lockedMenuItems と、
//! tagrename.js の tagMenuItems）。中身は右クリックしたときに決めて、選んだら閉じる。
//! 並び: 本文の #タグ の上ならタグの項目、リンクの上ならリンクの項目、文字を選んでいれば文字の装飾、
//! コードブロックの中なら言語、段落の形式・挿入、切り取り・コピー・貼り付け。閲覧専用ではリンク・コピー・編集できるようにする

use crate::i18n::tr;
use jade_core::markdown::code_blocks;

use super::format_bar::{self, BarAction, BarMenu};
use super::link_menu::{file_of, link_target_text};
use super::table_edit::{self, Align, TableOp};
use super::*;
use crate::icons::{Icon, icon};
use crate::style::JadeStyled;

/// 右クリック・/ コマンドで選べる言語（表示名, ``` の後ろに書く名前）。Electron 版の codeblock.js の CODE_LANGS
const CODE_LANGS: [(&str, &str); 21] = [
    ("SQL", "sql"),
    ("Bash", "bash"),
    ("PowerShell", "powershell"),
    ("JSON", "json"),
    ("JavaScript", "js"),
    ("TypeScript", "ts"),
    ("Python", "python"),
    ("YAML", "yaml"),
    ("HTML", "html"),
    ("CSS", "css"),
    ("XML", "xml"),
    ("Java", "java"),
    ("C#", "csharp"),
    ("Go", "go"),
    ("Rust", "rust"),
    ("C++", "cpp"),
    ("VB", "vb"),
    ("Dockerfile", "dockerfile"),
    ("INI", "ini"),
    ("TOML", "toml"),
    ("Diff", "diff"),
];

/// 項目を選んだときにすること
#[derive(Debug, Clone, PartialEq)]
enum Act {
    Bar(BarAction),
    /// リンクを開く・#タグ で絞り込む（Ctrl+クリックと同じ）
    OpenSpan(SpanKind),
    /// ファイルのあるフォルダを開く
    Reveal(PathBuf),
    /// リンク先をコピー
    CopyText(String),
    Cut,
    Copy,
    Paste,
    /// コードブロックの言語を変える（空なら消す）
    SetLang(&'static str),
    /// 編集できるようにする（Ctrl+Shift+E と同じ）
    Unlock,
    /// タグの名前を変える…
    RenameTag(String),
    /// 表の操作（カーソルのセルで）
    Table(TableOp),
    /// 選択範囲を表に変換
    ToTable,
}

#[derive(Debug, Clone, PartialEq)]
enum Entry {
    Item {
        icon: Option<Icon>,
        label: String,
        act: Act,
        /// 消す操作（赤字。.ctx-item.danger）
        danger: bool,
    },
    /// 乗せると右に一覧を出す項目（▸）
    Sub {
        icon: Option<Icon>,
        label: String,
        items: Vec<Entry>,
    },
    Sep,
}

fn item(icon: Icon, label: impl Into<String>, act: Act) -> Entry {
    Entry::Item {
        icon: Some(icon),
        label: label.into(),
        act,
        danger: false,
    }
}

/// アイコンの無い項目（言語・表の操作など）
fn plain(label: impl Into<String>, act: Act) -> Entry {
    Entry::Item {
        icon: None,
        label: label.into(),
        act,
        danger: false,
    }
}

fn sub(icon: Option<Icon>, label: impl Into<String>, items: Vec<Entry>) -> Entry {
    Entry::Sub {
        icon,
        label: label.into(),
        items,
    }
}

/// 右クリックした所の様子（メニューの中身を決めるもの）
#[derive(Debug, Default)]
struct Spot {
    /// 鍵を掛けた（閲覧専用の）タブ
    locked: bool,
    /// UTF-8 として読めない部分がある（編集できるようにはできない）
    broken: bool,
    sharing: bool,
    /// 選んでいる文字があるか
    selected: bool,
    /// カーソルの所のリンク
    link: Option<SpanKind>,
    /// 右クリックした所の #タグ（`#` を除いた名前）
    tag: Option<String>,
    /// カーソルが閉じたコードブロックの中なら、その言語（無ければ空）
    code_lang: Option<String>,
    /// カーソルが表の中なら、その列の寄せ方
    table: Option<Align>,
    /// 選んだ行がタブ・カンマ区切りで、表にできる
    grid: bool,
}

/// リンクを開く・（ファイルなら）フォルダを開く・リンク先をコピー、区切り（format.js の linkItems）
fn link_entries(link: &Option<SpanKind>) -> Vec<Entry> {
    let Some((kind, target)) = link.as_ref().and_then(|k| Some((k, link_target_text(k)?))) else {
        return Vec::new();
    };
    let mut out = vec![item(
        Icon::Open,
        tr("リンクを開く"),
        Act::OpenSpan(kind.clone()),
    )];
    if let Some(path) = file_of(kind) {
        out.push(item(
            Icon::FolderOpen,
            tr("ファイルのあるフォルダを開く"),
            Act::Reveal(path),
        ));
    }
    out.push(item(
        Icon::Copy,
        tr("リンク先をコピー"),
        Act::CopyText(target),
    ));
    out.push(Entry::Sep);
    out
}

/// 表の中なら「表 ▸」と区切り、表でなく選んだ行が表にできるなら「選択範囲を表に変換」と区切り（tableedit.js の tableMenuItems）
fn table_entries(s: &Spot) -> Vec<Entry> {
    use TableOp as T;
    let Some(align) = s.table else {
        return if s.grid {
            vec![
                item(
                    Icon::Table,
                    tr("選択範囲を表に変換（タブ・カンマ区切り）"),
                    Act::ToTable,
                ),
                Entry::Sep,
            ]
        } else {
            Vec::new()
        };
    };
    let op = |label: &str, o| plain(label, Act::Table(o));
    let danger = |label: &str, o| Entry::Item {
        icon: None,
        label: label.into(),
        act: Act::Table(o),
        danger: true,
    };
    let align_item = |label: &str, a: Align| {
        let label = if a == align {
            format!("✓ {label}")
        } else {
            label.to_owned()
        };
        plain(label, Act::Table(T::Align(a)))
    };
    let items = vec![
        op(tr("上に行を追加  Shift+Alt+↑"), T::RowAbove),
        op(tr("下に行を追加  Shift+Alt+↓"), T::RowBelow),
        op(tr("左に列を追加  Shift+Alt+←"), T::ColLeft),
        op(tr("右に列を追加  Shift+Alt+→"), T::ColRight),
        Entry::Sep,
        op(tr("列を左へ移動"), T::ColMoveLeft),
        op(tr("列を右へ移動"), T::ColMoveRight),
        sub(
            None,
            tr("この列で並べ替え"),
            vec![
                op(tr("昇順（小さい順・あ→ん）"), T::SortAsc),
                op(tr("降順（大きい順・ん→あ）"), T::SortDesc),
            ],
        ),
        Entry::Sep,
        danger(tr("この行を削除"), T::DeleteRow),
        danger(tr("この列を削除"), T::DeleteCol),
        Entry::Sep,
        sub(
            None,
            tr("列の寄せ方"),
            vec![
                align_item(tr("指定なし"), Align::None),
                align_item(tr("左寄せ"), Align::Left),
                align_item(tr("中央"), Align::Center),
                align_item(tr("右寄せ"), Align::Right),
            ],
        ),
        op(tr("表を整える（列の幅をそろえる）  Shift+Alt+F"), T::Format),
    ];
    vec![sub(Some(Icon::Table), tr("表"), items), Entry::Sep]
}

/// 段落の形式・挿入の一覧（書式ツールバーと同じ中身）
fn bar_entries(menu: BarMenu) -> Vec<Entry> {
    format_bar::menu_items(menu)
        .iter()
        .map(|(ic, label, act)| item(*ic, tr(label), Act::Bar(*act)))
        .collect()
}

fn entries(s: &Spot) -> Vec<Entry> {
    let mut rest = link_entries(&s.link);
    if s.locked || s.broken {
        // 閲覧専用: 書き換える項目は出さない（lockedMenuItems）。共有モード中は鍵を外せないので、外す項目も出さない
        if s.selected {
            rest.push(item(Icon::Copy, tr("コピー"), Act::Copy));
        }
        if !s.broken && !s.sharing {
            if !rest.is_empty() {
                rest.push(Entry::Sep);
            }
            rest.push(item(
                Icon::LockOpen,
                tr("編集できるようにする"),
                Act::Unlock,
            ));
        }
    } else {
        rest.extend(table_entries(s));
        if s.selected {
            rest.extend(format_bar::INLINE.iter().map(|(ic, label, key, act)| {
                item(
                    *ic,
                    format_bar::with_key(tr(label), key, "　", ""),
                    Act::Bar(*act),
                )
            }));
            rest.push(Entry::Sep);
        }
        if let Some(lang) = &s.code_lang {
            let langs = std::iter::once((tr("なし"), ""))
                .chain(CODE_LANGS)
                .map(|(name, l)| {
                    let label = if l == lang {
                        format!("✓ {name}")
                    } else {
                        name.to_owned()
                    };
                    plain(label, Act::SetLang(l))
                })
                .collect();
            let shown = if lang.is_empty() { tr("なし") } else { lang };
            rest.push(sub(
                Some(Icon::Code),
                crate::i18n::tf!("言語（{shown}）", shown = shown),
                langs,
            ));
        }
        rest.push(sub(
            Some(Icon::Heading),
            tr("段落の形式"),
            bar_entries(BarMenu::Block),
        ));
        rest.push(sub(
            Some(Icon::Plus),
            tr("挿入"),
            bar_entries(BarMenu::Insert),
        ));
        rest.push(Entry::Sep);
        if s.selected {
            rest.push(item(Icon::Cut, tr("切り取り"), Act::Cut));
            rest.push(item(Icon::Copy, tr("コピー"), Act::Copy));
        }
        rest.push(item(Icon::Paste, tr("貼り付け"), Act::Paste));
    }
    // 本文の #タグ の上なら、タグの項目を先頭に（サイドバーなどの札の右クリックと同じ）
    let Some(tag) = &s.tag else {
        return rest;
    };
    let mut out = vec![item(
        Icon::Search,
        crate::i18n::tf!("#{tag} で絞り込む", tag = tag),
        Act::OpenSpan(SpanKind::Tag(tag.clone())),
    )];
    if !s.sharing {
        out.push(item(
            Icon::Edit,
            tr("タグの名前を変える…"),
            Act::RenameTag(tag.clone()),
        ));
    }
    if !rest.is_empty() {
        out.push(Entry::Sep);
        out.extend(rest);
    }
    out
}

/// `pos` を含む閉じたコードブロックの、開きの行の範囲と言語
fn code_block_at(text: &str, pos: usize) -> Option<(Range<usize>, String)> {
    let b = code_blocks(text)
        .into_iter()
        .find(|b| b.range.start <= pos && pos <= b.range.end)?;
    // 閉じていないブロック（末尾まで中身）は、言語を変えない（Electron 版の block.close）
    if b.content.end >= b.range.end {
        return None;
    }
    let open_end = text[b.range.start..]
        .find('\n')
        .map_or(text.len(), |i| b.range.start + i);
    Some((b.range.start..open_end, b.lang.unwrap_or_default()))
}

/// 開きの行 `line` の、言語を書く所（囲みの記号の後ろから行末まで）
fn lang_range(line: &str) -> Range<usize> {
    let lead = line.len() - line.trim_start_matches([' ', '\t', '>']).len();
    let rest = &line[lead..];
    let ch = rest.chars().next().unwrap_or('`');
    let marks = rest.len() - rest.trim_start_matches(ch).len();
    lead + marks..line.len()
}

/// 右クリックのメニュー（出しているとき）
pub(super) struct ContextMenu {
    pos: Point<Pixels>,
    entries: Vec<Entry>,
    /// 一覧を出している ▸ の項目（段ごと。open[0] が上の段で開いた項目）
    open: Vec<usize>,
    /// マウスが乗っている右の一覧（段ごとのビット。そこを押しても閉じない）
    hovered: u32,
}

impl ContextMenu {
    /// E2E（editor/e2e.rs）が見る、上の段の項目の名前（区切りは「-」。並びは描いた項目の id `ctx-item-0-番号` と同じ）
    pub(super) fn e2e_labels(&self) -> Vec<String> {
        self.entries
            .iter()
            .map(|e| match e {
                Entry::Item { label, .. } | Entry::Sub { label, .. } => label.clone(),
                Entry::Sep => "-".to_owned(),
            })
            .collect()
    }
}

/// 形ごとのメニューの見た目（style.css 867〜885 行・shapes.css 303・642〜648 行・themes.css 353 行）
#[derive(Clone, Copy)]
enum Look {
    /// 窓枠: 枠の線は --fr-rest
    Frame,
    /// ブロック: 線なし・余白 0・項目 6px 12px・乗せると --blk・区切りは --blk の 2px の帯
    Block,
    /// 帳面: 区切りは --line-soft の 1px の破線
    Ledger,
}

impl Look {
    fn current() -> Self {
        if crate::shape::is_block() {
            Look::Block
        } else if crate::shape::current().key == "ledger" {
            Look::Ledger
        } else {
            Look::Frame
        }
    }
}

impl Editor {
    /// 右クリック: 選択範囲の外ならそこにカーソルを移してから、メニューを出す（openFormatMenu）
    pub(super) fn open_context_menu(
        &mut self,
        offset: usize,
        pos: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let inside = std::iter::once(&self.selection)
            .chain(&self.extra)
            .any(|s| s.range().contains(&offset) || s.range().end == offset);
        if !inside {
            self.move_to(offset, false, cx);
        }
        let head = self.selection.head;
        let line_ix = self.buffer.line_of(head);
        let code_lang = code_block_at(self.buffer.text(), head).map(|(_, l)| l);
        let table = self.lines.get(line_ix).and_then(|l| {
            let t = table_edit::table_at(&self.lines, line_ix, head.saturating_sub(l.start))?;
            Some(t.aligns.get(t.col).copied().unwrap_or_default())
        });
        let spot = Spot {
            locked: self.locked,
            broken: self.readonly,
            sharing: crate::share::is_sharing(),
            selected: self.selected_text().is_some_and(|t| !t.is_empty()),
            link: self.span_at(head).filter(|k| link_target_text(k).is_some()),
            tag: match self.span_at(offset) {
                Some(SpanKind::Tag(t)) => Some(t),
                _ => None,
            },
            grid: table.is_none() && code_lang.is_none() && self.selection_is_grid(),
            code_lang,
            table,
        };
        let entries = entries(&spot);
        if entries.is_empty() {
            return;
        }
        self.hover_seq += 1;
        self.link_preview = None;
        self.table_menu = None;
        self.image_ui.menu = None;
        self.format_menu = None;
        self.context_menu = Some(ContextMenu {
            pos,
            entries,
            open: Vec::new(),
            hovered: 0,
        });
        cx.notify();
    }

    /// 選んだ行がタブ・カンマ区切りで、表にできるか（tableedit.js の selectionIsGrid）
    fn selection_is_grid(&self) -> bool {
        let r = self.selection.range();
        if r.is_empty() {
            return false;
        }
        let from = self.buffer.line_range(self.buffer.line_of(r.start)).start;
        let to = self.buffer.line_range(self.buffer.line_of(r.end)).end;
        let text = &self.buffer.text()[from..to];
        let sep = if text.contains('\t') { '\t' } else { ',' };
        table_edit::is_grid(&table_edit::parse_delimited(text, sep))
    }

    /// 浮いているメニュー（右クリック・書式ツールバーの一覧・表・画像のメニュー）をすべて閉じる。
    /// ほかのアプリへ移ったときに呼ぶ（Electron 版の ctxmenu.js 41 行の window の blur）
    pub fn close_menus(&mut self, cx: &mut Context<Self>) {
        let open = self.context_menu.take().is_some()
            | self.format_menu.take().is_some()
            | self.table_menu.take().is_some()
            | self.image_ui.menu.take().is_some();
        if open {
            cx.notify();
        }
    }

    /// メニューを出していれば閉じて true
    pub(super) fn close_context_menu(&mut self, cx: &mut Context<Self>) -> bool {
        let open = self.context_menu.take().is_some();
        if open {
            cx.notify();
        }
        open
    }

    fn run_context(&mut self, act: Act, window: &mut Window, cx: &mut Context<Self>) {
        self.context_menu = None;
        window.focus(&self.focus_handle);
        match act {
            Act::Bar(a) => self.run_bar(a, window, cx),
            Act::OpenSpan(kind) => cx.emit(EditorEvent::OpenSpan(kind)),
            Act::Reveal(path) => {
                if path.exists() {
                    cx.reveal_path(&path);
                } else {
                    cx.emit(EditorEvent::Notice(crate::i18n::tf!(
                        "見つかりません: {path}",
                        path = path.display()
                    )));
                }
            }
            Act::CopyText(t) => cx.write_to_clipboard(ClipboardItem::new_string(t)),
            Act::Cut => self.on_cut(&Cut, window, cx),
            Act::Copy => self.on_copy(&Copy, window, cx),
            Act::Paste => self.on_paste(&Paste, window, cx),
            Act::SetLang(lang) => self.set_code_lang(lang, cx),
            Act::Unlock => window.dispatch_action(Box::new(crate::app::ToggleLock), cx),
            Act::RenameTag(tag) => window.dispatch_action(Box::new(RenameTag { tag }), cx),
            // カーソルは右クリックしたセルにある（open_context_menu で移した）
            Act::Table(op) => {
                self.table_op(op, cx);
            }
            Act::ToTable => {
                if let Err(e) = self.selection_to_table(cx) {
                    cx.emit(EditorEvent::Notice(e));
                }
            }
        }
        cx.notify();
    }

    /// カーソルのあるコードブロックの言語を変える（codeblock.js の setCodeLang）
    fn set_code_lang(&mut self, lang: &str, cx: &mut Context<Self>) {
        let Some((open, _)) = code_block_at(self.buffer.text(), self.selection.head) else {
            return;
        };
        let r = lang_range(&self.buffer.text()[open.clone()]);
        let r = open.start + r.start..open.start + r.end;
        let after = self.selection;
        let shift = |p: usize| {
            if p >= r.end {
                p - r.len() + lang.len()
            } else {
                p
            }
        };
        let after = Selection {
            anchor: shift(after.anchor),
            head: shift(after.head),
        };
        self.edit_with(r, lang, after, EditKind::Other, cx);
    }

    pub(super) fn render_context_menu(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<gpui::AnyElement> {
        let menu = self.context_menu.as_ref()?;
        // 右の一覧は画面の高さの 6 割で止めてスクロールする（.ctx-sub の max-height: 60vh）
        let max_h = window.viewport_size().height * 0.6;
        let list = self
            .menu_list(&menu.entries, 0, &menu.open, Look::current(), max_h, cx)
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                if this.context_menu.as_ref().is_some_and(|m| m.hovered == 0) {
                    this.context_menu = None;
                    cx.notify();
                }
            }));
        // 設定「動き」: 上から少し下りてくる（motion.css の mo-drop）
        let list = crate::motion::appear(list, "ed-ctx-menu", crate::motion::Appear::Drop);
        Some(deferred(anchored().position(menu.pos).child(list)).into_any_element())
    }

    /// メニューの箱（#ctxmenu・.ctx-sub）。`depth` は 0 が上の段、`open` は段ごとの開いた ▸ の項目
    fn menu_list(
        &self,
        entries: &[Entry],
        depth: usize,
        open: &[usize],
        look: Look,
        max_h: Pixels,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let block = matches!(look, Look::Block);
        let line = match look {
            Look::Frame => crate::shape::fr_rest(),
            Look::Block => gpui::transparent_black().into(),
            Look::Ledger => theme::border(),
        };
        let mut list = div()
            .id(gpui::SharedString::from(format!("ctx-list-{depth}")))
            .min_w(px(if depth > 0 { 180. } else { 200. }))
            .occlude()
            .when(!block, |d| d.p(px(4.)))
            .rounded(crate::shape::radius_lg())
            .border_1()
            .border_color(line)
            .bg(theme::panel())
            .float_shadow()
            .text_size(crate::style::fs_sm())
            // 本文の行間（設定の 1.8 など）を受け継がず、画面の行間 1.6（style.css の body）にする
            .line_height(gpui::relative(1.6))
            .text_color(theme::text());
        // 右の一覧の中に ▸ があれば、スクロールの枠を付けない（枠を付けると、その右の一覧が枠で切れて見えない。
        // Electron 版の表の「この列で並べ替え」はこれで切れている）。長い一覧（言語）は ▸ を持たない
        let nested = entries.iter().any(|e| matches!(e, Entry::Sub { .. }));
        if depth > 0 && !nested {
            list = list.max_h(max_h).overflow_y_scroll();
        }
        if depth > 0 {
            let bit = 1u32 << depth;
            list = list.on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                if let Some(m) = &mut this.context_menu {
                    if *hovered {
                        m.hovered |= bit;
                    } else {
                        m.hovered &= !bit;
                    }
                    cx.notify();
                }
            }));
        }
        for (i, entry) in entries.iter().enumerate() {
            let id = gpui::SharedString::from(format!("ctx-item-{depth}-{i}"));
            // .ctx-item: 5px 10px の余白（ブロックは 6px 12px）・8px の間・角は --radius
            let row = |ic: Option<Icon>, label: String, danger: bool| {
                div()
                    .id(id.clone())
                    .relative()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .px(px(if block { 12. } else { 10. }))
                    .py(px(if block { 6. } else { 5. }))
                    .rounded(crate::shape::radius())
                    .cursor_pointer()
                    .whitespace_nowrap()
                    .when(danger, |d| d.text_color(theme::error()))
                    .hover(move |s| {
                        s.bg(if block {
                            crate::shape::blk()
                        } else {
                            theme::hover_bg()
                        })
                    })
                    .children(ic.map(|ic| {
                        let c = if danger {
                            theme::error()
                        } else {
                            theme::muted()
                        };
                        icon(ic, 16.).flex_none().text_color(c)
                    }))
                    .child(label)
            };
            list = match entry {
                Entry::Sep => list.child(sep(look)),
                Entry::Item {
                    icon,
                    label,
                    act,
                    danger,
                } => {
                    let act = act.clone();
                    list.child(
                        row(*icon, label.clone(), *danger)
                            .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                                this.hover_item(*hovered, depth, None, cx)
                            }))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.run_context(act.clone(), window, cx)
                            })),
                    )
                }
                Entry::Sub {
                    icon: ic,
                    label,
                    items,
                } => {
                    let is_open = open.get(depth) == Some(&i);
                    list.child(
                        row(*ic, label.clone(), false)
                            // ▸ は右端（.ctx-arrow の margin-left: auto）
                            .child(div().flex_1().min_w(px(8.)))
                            .child(
                                div()
                                    .text_color(theme::muted())
                                    .child(icon(Icon::ChevronRight, 14.)),
                            )
                            .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                                this.hover_item(*hovered, depth, Some(i), cx)
                            }))
                            // 右に一覧を出す（left: 100%・top: -4px）
                            .when(is_open, |d| {
                                // 画面の下にはみ出すなら、上へずらして画面に収める
                                // （deferred は入れ子にできない。GPUI が「cannot call defer_draw during deferred drawing」で止まる）
                                let list = self.menu_list(items, depth + 1, open, look, max_h, cx);
                                d.child(
                                    div()
                                        .absolute()
                                        .left_full()
                                        .top(px(-4.))
                                        // 長い一覧（言語など）は、乗せている間だけ細いスクロールバー（scrollbar.rs）
                                        .child(anchored().snap_to_window().child(
                                            crate::scrollbar::scroll_y(
                                                ("menu-sub-sb", depth),
                                                list,
                                                crate::scrollbar::Base::Main,
                                            ),
                                        )),
                                )
                            }),
                    )
                }
            };
        }
        list
    }

    /// 段 `depth` の項目に乗せた: それより深い一覧は閉じ、▸ の項目（`sub`）ならその一覧を開く
    fn hover_item(
        &mut self,
        hovered: bool,
        depth: usize,
        sub: Option<usize>,
        cx: &mut Context<Self>,
    ) {
        if !hovered {
            return;
        }
        if let Some(m) = &mut self.context_menu {
            m.open.truncate(depth);
            m.open.extend(sub);
            // 閉じた一覧の上にあった印も消す（閉じた要素からは、外れたという知らせが来ない）
            m.hovered &= (2u32 << depth) - 1;
            cx.notify();
        }
    }
}

/// 区切り（.ctx-sep）。ブロックは --blk の 2px の帯、帳面は --line-soft の破線
fn sep(look: Look) -> gpui::Div {
    match look {
        Look::Frame => div().h(px(1.)).mx(px(6.)).my(px(4.)).bg(theme::border()),
        Look::Block => div().h(px(2.)).my(px(4.)).bg(crate::shape::blk()),
        // 高さ 0 の要素には線が描かれないので、1px の高さに上の線だけを引く
        Look::Ledger => div()
            .h(px(1.))
            .mx(px(6.))
            .my(px(4.))
            .border_t_1()
            .border_dashed()
            .border_color(theme::line_soft()),
    }
}

/// 本文の #タグ の右クリックの「タグの名前を変える…」。名前を変える画面はアプリが出す
#[derive(Clone, PartialEq, gpui::Action)]
#[action(namespace = jade, no_json)]
pub struct RenameTag {
    pub tag: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use jade_core::links::parse_wiki;

    fn labels(entries: &[Entry]) -> Vec<String> {
        entries
            .iter()
            .map(|e| match e {
                Entry::Item { label, .. } | Entry::Sub { label, .. } => label.clone(),
                Entry::Sep => "-".into(),
            })
            .collect()
    }

    #[test]
    fn 何も選ばずに右クリック() {
        assert_eq!(
            labels(&entries(&Spot::default())),
            ["段落の形式", "挿入", "-", "貼り付け"]
        );
    }

    #[test]
    fn 文字を選んでリンクの上で右クリック() {
        let s = Spot {
            selected: true,
            link: Some(SpanKind::Url("file:///D:/a.xlsx".into())),
            ..Default::default()
        };
        assert_eq!(
            labels(&entries(&s)),
            [
                "リンクを開く",
                "ファイルのあるフォルダを開く",
                "リンク先をコピー",
                "-",
                "太字　Ctrl+B",
                "斜体　Ctrl+I",
                "太字＋斜体",
                "取り消し線　Ctrl+Shift+X",
                "インラインコード　Ctrl+E",
                "リンク　Ctrl+K",
                "装飾を解除",
                "-",
                "段落の形式",
                "挿入",
                "-",
                "切り取り",
                "コピー",
                "貼り付け"
            ]
        );
    }

    #[test]
    fn コードブロックの中では言語を選べる() {
        let s = Spot {
            code_lang: Some("sql".into()),
            ..Default::default()
        };
        let e = entries(&s);
        assert_eq!(labels(&e)[0], "言語（sql）");
        let Entry::Sub { items, .. } = &e[0] else {
            panic!("言語は ▸ の項目");
        };
        let langs = labels(items);
        assert_eq!(langs.len(), 22);
        assert_eq!(&langs[..3], ["なし", "✓ SQL", "Bash"]);
    }

    #[test]
    fn 閲覧専用ではコピーと編集できるようにするだけ() {
        let s = Spot {
            locked: true,
            selected: true,
            link: Some(SpanKind::Wiki(parse_wiki("a"))),
            ..Default::default()
        };
        assert_eq!(
            labels(&entries(&s)),
            [
                "リンクを開く",
                "リンク先をコピー",
                "-",
                "コピー",
                "-",
                "編集できるようにする"
            ]
        );
        // 読めない文字のファイルは編集できるようにできない
        let broken = Spot {
            broken: true,
            ..Default::default()
        };
        assert!(entries(&broken).is_empty());
    }

    #[test]
    fn タグの上ではタグの項目が先頭() {
        let s = Spot {
            tag: Some("仕事".into()),
            ..Default::default()
        };
        assert_eq!(
            labels(&entries(&s))[..3],
            ["#仕事 で絞り込む", "タグの名前を変える…", "-"]
        );
        let sharing = Spot {
            tag: Some("仕事".into()),
            sharing: true,
            locked: true,
            ..Default::default()
        };
        assert_eq!(labels(&entries(&sharing)), ["#仕事 で絞り込む"]);
    }

    #[test]
    fn 閉じたコードブロックの言語を書き換える所() {
        let text = "前\n```sql\nselect 1\n```\n後";
        let (open, lang) = code_block_at(text, 12).unwrap();
        assert_eq!((&text[open.clone()], lang.as_str()), ("```sql", "sql"));
        assert_eq!(&text[open][lang_range("```sql")], "sql");
        assert_eq!(lang_range("> ~~~"), 5..5);
        // 閉じていないブロックは対象外
        assert_eq!(code_block_at("```\nx", 4), None);
        // ブロックの外
        assert_eq!(code_block_at(text, 0), None);
    }

    #[test]
    fn 言語の一覧はスラッシュコマンドと同じ() {
        let slash: Vec<&str> = super::super::slash::COMMANDS
            .iter()
            .filter_map(|c| match c.action {
                super::super::slash::SlashAction::CodeBlock(l) if !l.is_empty() => Some(l),
                _ => None,
            })
            .collect();
        let ours: Vec<&str> = CODE_LANGS.iter().map(|(_, l)| *l).collect();
        assert_eq!(slash, ours);
    }

    #[test]
    fn 表の中ではリンクの後ろに表の項目() {
        let s = Spot {
            table: Some(Align::Center),
            link: Some(SpanKind::Url("https://a.jp".into())),
            ..Default::default()
        };
        let e = entries(&s);
        assert_eq!(
            labels(&e),
            [
                "リンクを開く",
                "リンク先をコピー",
                "-",
                "表",
                "-",
                "段落の形式",
                "挿入",
                "-",
                "貼り付け"
            ]
        );
        let Entry::Sub { items, .. } = &e[3] else {
            panic!("表は ▸ の項目");
        };
        assert_eq!(
            labels(items),
            [
                "上に行を追加  Shift+Alt+↑",
                "下に行を追加  Shift+Alt+↓",
                "左に列を追加  Shift+Alt+←",
                "右に列を追加  Shift+Alt+→",
                "-",
                "列を左へ移動",
                "列を右へ移動",
                "この列で並べ替え",
                "-",
                "この行を削除",
                "この列を削除",
                "-",
                "列の寄せ方",
                "表を整える（列の幅をそろえる）  Shift+Alt+F"
            ]
        );
        // 削除は赤字、今の列の寄せ方に ✓
        assert!(matches!(&items[9], Entry::Item { danger: true, .. }));
        let Entry::Sub { items: aligns, .. } = &items[12] else {
            panic!("列の寄せ方は ▸ の項目");
        };
        assert_eq!(labels(aligns), ["指定なし", "左寄せ", "✓ 中央", "右寄せ"]);
    }

    #[test]
    fn 表にできる行を選んでいれば変換を出す() {
        let s = Spot {
            selected: true,
            grid: true,
            ..Default::default()
        };
        assert_eq!(
            labels(&entries(&s))[..2],
            ["選択範囲を表に変換（タブ・カンマ区切り）", "-"]
        );
        // 閲覧専用では出さない
        let locked = Spot {
            locked: true,
            grid: true,
            table: Some(Align::None),
            ..Default::default()
        };
        assert_eq!(labels(&entries(&locked)), ["編集できるようにする"]);
    }
}
