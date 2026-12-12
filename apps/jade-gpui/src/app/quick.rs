//! Ctrl+P とコマンドパレット。Electron 版と同じく、タイトルバーのパンくずがその場で入力欄になり、
//! 下に結果の箱を出す（palette.js・nav.js・style.css の #cmd-input・#cmd-list・shapes.css）。
//! 何を探すかは入力の先頭の 1 文字で決まる（`>` コマンド・`@` このメモの見出し・`#` すべてのメモの見出し）

use super::*;
use crate::i18n::{n_, tf, tr};
use crate::palette::{Pick, Sub};
use crate::quick_open::Mode;
use crate::style::JadeStyled;
use crate::titlebar_gen::{self as tb, Crumb};
use gpui::{HighlightStyle, UnderlineStyle};

/// 何も打たずに開いたとき、先頭に出す最近使ったコマンドの数（Electron 版の RECENT_COMMANDS）
const RECENT_COMMANDS: usize = 5;

/// 窓枠: すき間の塗りと結果の箱を重ねる幅（px）。端数の倍率の丸めの差（1 画素まで）を覆う
const SEAM: f32 = 1.;

/// 何も打っていない Ctrl+P の欄の下に出す案内（palette.js の hint）
const HINT: &str =
    n_("「>」コマンド (Ctrl+Shift+P)　「@」このメモの見出し　「#」すべてのメモの見出し");

impl JadeApp {
    // ---------- Ctrl+P ----------

    pub(super) fn open_quick(
        &mut self,
        _: &OpenQuick,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.vault.is_none() {
            return;
        }
        self.open_quick_box("", window, cx);
    }

    /// Ctrl+Shift+P: コマンドパレット（入力欄に `>` を入れて開く）
    pub(super) fn open_palette(
        &mut self,
        _: &OpenPalette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_quick_box(">", window, cx);
    }

    /// タイトルバーの入力欄を開く。`prefix` は最初から入れておく文字（`>` ならコマンド）
    pub(super) fn open_quick_box(
        &mut self,
        prefix: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let input = cx.new(|cx| {
            let mut input = TextInput::new(tr("メモを検索　「>」コマンド"), cx);
            input.set_bare();
            input.set_text(prefix.to_owned(), cx);
            input
        });
        let changed =
            cx.subscribe_in(
                &input,
                window,
                |this, _, event: &InputEvent, window, cx| match event {
                    InputEvent::Changed(text) => this.update_quick(text, cx),
                    InputEvent::Submitted => this.submit_quick(window, cx),
                },
            );
        // ほかをクリックしてフォーカスが外れたら閉じる（Electron 版の blur）。
        // 開き直したときは前の入力欄が外れるので、今の入力欄のときだけ閉じる。
        // フォーカスの知らせは描画の最中に来て、その間の notify は描き直しにならないので、描画の後に閉じる
        let id = input.entity_id();
        let blur = cx.on_blur(&input.focus_handle(cx), window, move |_, window, cx| {
            cx.defer_in(window, move |this, _, cx| {
                if this
                    .quick
                    .as_ref()
                    .is_some_and(|q| q.input.entity_id() == id)
                {
                    this.quick = None;
                    cx.notify();
                }
            });
        });
        window.focus(&input.focus_handle(cx));
        self.quick = Some(QuickOpen {
            input,
            hits: None,
            items: Vec::new(),
            subs: Vec::new(),
            pinned: 0,
            cursor: 0,
            scroll: gpui::ScrollHandle::new(),
            _subscriptions: [changed, blur],
        });
        self.update_quick(prefix, cx);
    }

    /// 読み直しの前に、Ctrl+P の欄の語と、選んでいるメモ（メモを探しているときだけ）を覚える
    pub(super) fn quick_before_reload(&self, cx: &App) -> Option<(String, Option<String>)> {
        let _span = crate::jank::span("読み直し: パレットの選択を覚える");
        let q = self.quick.as_ref()?;
        let text = q.input.read(cx).text().to_owned();
        let file = (q.hits.is_none() && Mode::parse(&text).0 == Mode::Memo)
            .then(|| q.items.get(q.cursor))
            .flatten()
            .and_then(|&i| self.vault.as_ref()?.memos().get(i))
            .map(|m| m.file.clone());
        Some((text, file))
    }

    /// 読み直しの後: Ctrl+P の候補を新しい Vault で作り直す（候補はメモの番号なので、古いままだと別のメモや範囲の外を指す）。
    /// 選んでいたメモは、作り直した後も選んだままにする
    pub(super) fn quick_after_reload(
        &mut self,
        kept: (String, Option<String>),
        cx: &mut Context<Self>,
    ) {
        let _span = crate::jank::span("読み直し: パレットを戻す");
        let (text, file) = kept;
        self.update_quick(&text, cx);
        let idx = file.and_then(|f| self.vault.as_ref()?.find(&f));
        if let Some(q) = &mut self.quick
            && let Some(pos) = idx.and_then(|i| q.items.iter().position(|&x| x == i))
        {
            q.cursor = pos;
            q.scroll.scroll_to_item(pos);
        }
    }

    pub(super) fn update_quick(&mut self, text: &str, cx: &mut Context<Self>) {
        let (mode, query) = Mode::parse(text);
        let empty = query.trim().is_empty();
        // 見出しへの移動: `@` はこのメモ（編集中の中身から）、`#` はすべてのメモ（読み込んだ中身から。語を打つまで出さない）
        let hits = match mode {
            Mode::Outline => Some(Rc::new(self.current_heading_hits(cx))),
            Mode::AllHeadings if empty => Some(Rc::new(Vec::new())),
            Mode::AllHeadings => Some(self.all_heading_hits()),
            Mode::Memo | Mode::Command => None,
        };
        let (items, pinned) = match mode {
            Mode::Outline => (
                hits.as_deref()
                    .map(|h| quick_open::filter_outline(query, h))
                    .unwrap_or_default(),
                0,
            ),
            Mode::AllHeadings => (
                hits.as_deref()
                    .map(|h| quick_open::filter_all_headings(query, h))
                    .unwrap_or_default(),
                0,
            ),
            Mode::Command => {
                let subs = self.palette_subs();
                let mut items = crate::palette::matches(query, &self.palette_ctx(cx), &subs);
                if let Some(q) = &mut self.quick {
                    q.subs = subs;
                }
                // 何も打っていなければ、最近使ったコマンド（5 件まで）を先頭に（Electron 版と同じ）
                let mut pinned = 0;
                if empty {
                    // 名前が入れ替わるコマンドは、今出している方の名前で出す（Electron 版の id）
                    let commands = crate::palette::COMMANDS;
                    let recent: Vec<usize> = self
                        .recent_commands
                        .iter()
                        .take(RECENT_COMMANDS)
                        .filter_map(|k| {
                            items.iter().copied().find(|&i| {
                                commands
                                    .get(i)
                                    .is_some_and(|c| c.recent_key() == k.as_str())
                            })
                        })
                        .collect();
                    pinned = recent.len();
                    quick_open::favorites_first(&mut items, &recent);
                }
                (items, pinned)
            }
            Mode::Memo => {
                let Some(vault) = &self.vault else {
                    return;
                };
                let recent: Vec<usize> = self.recent.iter().filter_map(|f| vault.find(f)).collect();
                let mut items = quick_open::rank(
                    query,
                    vault
                        .memos()
                        .iter()
                        .enumerate()
                        // 共有モード中は、共有している範囲のメモだけ
                        .filter(|(_, m)| crate::share::allows(&m.folder))
                        .map(|(i, m)| (i, m.title.as_str(), m.folder.as_str(), m.updated_ms)),
                    &recent,
                );
                // 何も打っていなければ、お気に入りを先頭に（星のアイコンで出す）
                let mut pinned = 0;
                if empty {
                    let favs: Vec<usize> = self
                        .favorites
                        .iter()
                        .filter_map(|f| vault.find(f))
                        .filter(|i| items.contains(i))
                        .collect();
                    pinned = favs.len();
                    quick_open::favorites_first(&mut items, &favs);
                }
                (items, pinned)
            }
        };
        let Some(quick) = &mut self.quick else {
            return;
        };
        quick.hits = hits;
        quick.items = items;
        quick.pinned = pinned;
        quick.cursor = 0;
        quick.scroll.scroll_to_item(0);
        cx.notify();
    }

    /// コマンドパレットの、設定の切り替え（Markdown の記号・カーソルの行の強調）。設定画面と同じく、すぐ効かせて覚える
    fn set_pref_from_palette(&mut self, key: &str, on: bool, cx: &mut Context<Self>) {
        crate::prefs::set(key, Some(serde_json::Value::Bool(on)));
        self.apply_prefs(cx);
        self.save_ui(cx);
        cx.notify();
    }

    /// コマンドパレットを開いたときの状態（コマンドを出すかを決める）
    fn palette_ctx(&self, cx: &App) -> crate::palette::Ctx {
        let doc = self.doc.as_ref();
        let file = doc.and_then(|d| self.memo_of(d)).map(|m| m.file.clone());
        crate::palette::Ctx {
            has_memo: file.is_some(),
            editing: doc.is_some(),
            in_table: doc.is_some_and(|d| d.editor.read(cx).in_table()),
            in_box: self
                .current_memo_path()
                .is_some_and(|p| crate::box_link::is_in_box(&p)),
            sharing: crate::share::is_sharing(),
            locked: doc.is_some_and(|d| d.editor.read(cx).is_locked()),
            split: self.other.is_some(),
            favorite: file.is_some_and(|f| self.favorites.contains(&f)),
            has_roots: !self.roots.is_empty(),
            marks_always: crate::prefs::always_show_marks(),
            active_line: crate::prefs::active_line(),
            status_bar: crate::prefs::status_bar(),
            status: doc
                .and_then(|d| self.memo_idx(d))
                .and_then(|i| self.vault.as_ref()?.status_of(i)),
        }
    }

    /// コマンドパレットの、メモ・設定で中身が変わる候補（テンプレートごと・テーマごと・形・タグごと）。
    /// 出すかどうか（語を打ったときだけ・共有モード中）は palette::matches が決める
    fn palette_subs(&self) -> Vec<Sub> {
        let theme = crate::prefs::theme_key();
        let themes = crate::themes_gen::THEMES
            .iter()
            .filter(|t| t.key != theme)
            .map(|t| Sub::Theme {
                key: t.key,
                name: t.name,
            });
        // 形を決めているテーマ（帳面）の間は、形を選べない（Electron 版と同じ）
        let shape = crate::prefs::shape_key();
        let shapes = crate::shapes_gen::SHAPES
            .iter()
            .filter(|s| crate::shapes_gen::STANDARD_SHAPES.contains(&s.key) && s.key != shape)
            .filter(|_| crate::shape::fixed_by(&theme).is_none())
            .map(|s| Sub::Shape {
                key: s.key,
                name: s.name,
            });
        let titles = self.vault.as_ref().map(|v| v.memos());
        let templates = self.template_memos().into_iter().filter_map(|memo| {
            Some(Sub::Template {
                memo,
                title: titles?.get(memo)?.title.clone(),
            })
        });
        let tags = self.tag_names.iter().map(|(tag, memos)| Sub::RenameTag {
            tag: tag.clone(),
            memos: *memos,
        });
        let update = self.update_ready.iter().map(|u| Sub::InstallUpdate {
            version: u.version.clone(),
        });
        templates
            .chain(themes)
            .chain(shapes)
            .chain(tags)
            .chain(update)
            .collect()
    }

    /// 開いているメモの見出し（編集中の中身から）
    pub(super) fn current_heading_hits(&self, cx: &App) -> Vec<quick_open::HeadingHit> {
        let Some(doc) = &self.doc else {
            return Vec::new();
        };
        let Some(memo) = self.memo_idx(doc) else {
            return Vec::new();
        };
        let (memo_title, updated_ms) = self
            .vault
            .as_ref()
            .and_then(|v| v.memos().get(memo))
            .map(|m| (m.title.clone(), m.updated_ms))
            .unwrap_or_default();
        doc.editor
            .read(cx)
            .headings()
            .into_iter()
            .map(|(level, text, offset)| quick_open::HeadingHit {
                memo,
                memo_title: memo_title.clone(),
                updated_ms,
                level,
                text,
                offset,
            })
            .collect()
    }

    /// すべてのメモの見出し（読み込んだ中身から。メモの並び・本文の順）。
    /// 読み込んだ中身は読み直すまで変わらないので、Vault と共有モードの範囲ごとに 1 回だけ作る
    /// （打つたびに全部のメモを行に分け直さない。Electron 版 palette.js 169〜177 行の headCache）
    pub(super) fn all_heading_hits(&mut self) -> Rc<Vec<quick_open::HeadingHit>> {
        let Some(vault) = self.vault.clone() else {
            return Rc::new(Vec::new());
        };
        let scope = crate::share::scope();
        if let Some((v, s, hits)) = &self.heading_cache
            && Rc::ptr_eq(v, &vault)
            && *s == scope
        {
            return hits.clone();
        }
        let hits = Rc::new(heading_hits_of(&vault));
        self.heading_cache = Some((vault, scope, hits.clone()));
        hits
    }
}

/// 見出しを作る（共有モード中は、範囲のメモだけ）
fn heading_hits_of(vault: &Vault) -> Vec<quick_open::HeadingHit> {
    let mut out = Vec::new();
    let memos = vault.memos().iter().enumerate();
    for (memo, m) in memos.filter(|(_, m)| crate::share::allows(&m.folder)) {
        // 見出しの無いメモは、行に分けずに済ませる
        if !(m.body.starts_with('#') || m.body.contains("\n#")) {
            continue;
        }
        for l in crate::doc::layout_with(&m.body, false) {
            if let crate::doc::LineKind::Heading(level) = l.kind {
                out.push(quick_open::HeadingHit {
                    memo,
                    memo_title: m.title.clone(),
                    updated_ms: m.updated_ms,
                    level,
                    // 文字は、このメモの見出し・アウトラインと同じ（Electron 版の palette.js 173 行も headingsOf）
                    text: crate::doc::outline_text(&l.text),
                    offset: l.start,
                });
            }
        }
    }
    out
}

impl JadeApp {
    /// メモの実際のパス（`D:\Vault\dev\memo.md` など）をコピーする
    pub(super) fn copy_path(&mut self, memo: Option<usize>, cx: &mut Context<Self>) {
        let Some(path) = memo
            .and_then(|i| self.vault.as_ref()?.memos().get(i).map(|m| m.file.clone()))
            .and_then(|f| self.real_path(&f))
        else {
            return;
        };
        self.copy_real_path(&path, cx);
    }

    /// 実際のパスをコピーする（メモ以外のファイルの右クリックからも使う）
    pub(super) fn copy_real_path(&mut self, path: &Path, cx: &mut Context<Self>) {
        let text = path.display().to_string();
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(text.clone()));
        self.notify(tf!("パスをコピーしました: {text}", text = text));
        cx.notify();
    }

    /// エクスプローラーで、そのファイルを選んだ状態でフォルダを開く
    pub(super) fn reveal(&mut self, memo: Option<usize>, cx: &mut Context<Self>) {
        let Some(path) = memo
            .and_then(|i| self.vault.as_ref()?.memos().get(i).map(|m| m.file.clone()))
            .and_then(|f| self.real_path(&f))
        else {
            return;
        };
        self.reveal_real(&path, cx);
    }

    /// エクスプローラーで、実際のパスのファイルを選んだ状態でフォルダを開く（メモ以外のファイルの右クリックからも使う）
    pub(super) fn reveal_real(&mut self, path: &Path, cx: &mut Context<Self>) {
        if let Err(e) = crate::reveal::show_in_folder(path) {
            // Electron 版の vault.js 192 行（revealFile）と同じく、閉じるまで残す知らせ
            self.notify_error(tf!("エクスプローラーで表示できませんでした。\n{e}", e = e));
            cx.notify();
        }
    }

    /// エラーの記録を、既定のアプリで開く（無ければその旨を出す）
    pub(super) fn open_error_log(&mut self, cx: &mut Context<Self>) {
        let path = crate::errlog::log_path().filter(|p| p.is_file());
        self.notify(match path {
            // E2E のときは開かずに記録する（e2e_outside.rs）
            Some(p) if crate::e2e_outside::opened("open", &p.display().to_string()) => {
                tf!("エラーの記録を開きました: {path}", path = p.display())
            }
            Some(p) => match std::process::Command::new("explorer").arg(&p).spawn() {
                Ok(_) => tf!("エラーの記録を開きました: {path}", path = p.display()),
                Err(e) => tf!(
                    "エラーの記録を開けませんでした: {e}（{path}）",
                    e = e,
                    path = p.display()
                ),
            },
            None => tr("エラーの記録はありません").into(),
        });
        cx.notify();
    }

    /// コマンドパレットで選んだコマンドを実行する
    pub(super) fn run_command(
        &mut self,
        cmd: crate::palette::Command,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use crate::palette::Command as C;
        let memo = self.doc_memo();
        let editor = self.doc.as_ref().map(|d| d.editor.clone());
        // 編集欄のコマンド（保存・検索）は、編集欄にフォーカスを移してから送る
        let to_editor =
            |action: Box<dyn gpui::Action>, window: &mut Window, cx: &mut Context<Self>| {
                if let Some(e) = &editor {
                    window.focus(&e.focus_handle(cx));
                    window.dispatch_action(action, cx);
                }
            };
        match cmd {
            C::NewMemo => window.dispatch_action(Box::new(NewMemo), cx),
            C::ToggleShare => window.dispatch_action(Box::new(ToggleShare), cx),
            C::Replace => to_editor(Box::new(crate::editor::Replace), window, cx),
            C::SelectNextOccurrence => {
                to_editor(Box::new(crate::editor::SelectNextOccurrence), window, cx)
            }
            C::SearchAll => window.dispatch_action(Box::new(FocusSearch), cx),
            C::ExportMd => {
                if let Some(idx) = memo {
                    self.export_memo_md(idx, window, cx);
                }
            }
            C::ToggleFavorite => {
                if let Some(idx) = memo {
                    self.toggle_favorite(idx, cx);
                }
            }
            C::OpenFolder => self.pick_root(window, cx),
            C::SplitRight => window.dispatch_action(Box::new(SplitRight), cx),
            C::MoveTabToOther => {
                if let Some(e) = editor {
                    self.drop_tab(e, !self.active_left, None, cx);
                }
            }
            C::OtherPane => self.focus_pane(!self.active_left, cx),
            C::CloseSplit => self.close_split(cx),
            C::SetMarks(on) => self.set_pref_from_palette("alwaysShowMarks", on, cx),
            C::SetActiveLine(on) => self.set_pref_from_palette("activeLine", on, cx),
            C::SetStatusBar(on) => self.set_pref_from_palette("statusBar", on, cx),
            C::GotoHeading(all) => self.open_quick_box(if all { "#" } else { "@" }, window, cx),
            C::CheckUpdate => self.check_update_now(cx),
            C::Save => to_editor(Box::new(crate::editor::Save), window, cx),
            C::Find => to_editor(Box::new(crate::editor::Find), window, cx),
            C::CloseTab => window.dispatch_action(Box::new(CloseTab), cx),
            C::ToggleLock => window.dispatch_action(Box::new(ToggleLock), cx),
            C::NavBack => self.navigate(true, cx),
            C::NavForward => self.navigate(false, cx),
            C::ToggleSidebar => window.dispatch_action(Box::new(ToggleSidebar), cx),
            C::TogglePanel => window.dispatch_action(Box::new(TogglePanel), cx),
            C::ZoomIn => self.set_zoom(crate::style::step_zoom(self.cur_zoom(), 1), cx),
            C::ZoomOut => self.set_zoom(crate::style::step_zoom(self.cur_zoom(), -1), cx),
            C::ZoomReset => self.set_zoom(1.0, cx),
            C::ToggleTheme => self.toggle_theme(cx),
            C::OpenErrorLog => self.open_error_log(cx),
            C::History => self.open_history(window, cx),
            C::Export(kind, mask) => self.export_doc(kind, mask, window, cx),
            C::Import => self.pick_import(None, cx),
            C::NewNamedMemo => self.start_new_named(false, window, cx),
            C::NewFolder => self.start_new_named(true, window, cx),
            C::PlaceAiGuide => self.place_ai_guide_here(window, cx),
            C::Settings => self.open_settings(window, cx),
            // テンプレートが無ければ、テンプレートフォルダを選ぶ設定のページを開く（Electron 版と同じ）
            C::PickTemplate if self.template_memos().is_empty() => {
                self.open_settings_page(crate::pref_items::Page::Memo, window, cx)
            }
            C::PickTemplate | C::PickTheme | C::PickTagToRename => {
                let text = crate::palette::pick_text(cmd).unwrap_or_default();
                self.open_quick_box(text, window, cx)
            }
            C::Help => self.open_help(window, cx),
            C::OpenInBox => {
                if let Some(p) = self.current_memo_path() {
                    self.open_in_box(p, cx);
                }
            }
            C::CopyBoxUrl => {
                if let Some(p) = self.current_memo_path() {
                    self.copy_box_url(p, cx);
                }
            }
            C::CopyPath => self.copy_path(memo, cx),
            C::Reveal => self.reveal(memo, cx),
            C::RenameMemo => {
                if let Some(idx) = memo {
                    self.open_rename(idx, window, cx);
                }
            }
            C::DeleteMemo => {
                if let Some(idx) = memo {
                    self.request_delete(idx, window, cx);
                }
            }
            C::SetStatus(s) => {
                if let Some(idx) = memo {
                    self.set_status(idx, s, cx);
                }
            }
            C::Table(op) => {
                if let Some(e) = &editor {
                    window.focus(&e.focus_handle(cx));
                    e.update(cx, |e, cx| e.table_op(op, cx));
                }
            }
            C::SelectionToTable => {
                if let Some(e) = &editor {
                    window.focus(&e.focus_handle(cx));
                    if let Err(msg) = e.update(cx, |e, cx| e.selection_to_table(cx)) {
                        self.notify(msg);
                        cx.notify();
                    }
                }
            }
            C::Transform(op) => {
                if let Some(e) = &editor {
                    window.focus(&e.focus_handle(cx));
                    if let Err(msg) = e.update(cx, |e, cx| e.transform_text(op, cx)) {
                        self.notify(msg);
                        cx.notify();
                    }
                }
            }
        }
    }

    /// Ctrl+P の欄が開いていれば、候補の選択を動かして true（端から先は反対の端へ回る。Electron 版と同じ）
    pub(super) fn move_quick(&mut self, delta: isize, cx: &mut Context<Self>) -> bool {
        let Some(quick) = &mut self.quick else {
            return false;
        };
        let n = quick.items.len();
        if n > 0 {
            quick.cursor = (quick.cursor as isize + delta).rem_euclid(n as isize) as usize;
            quick.scroll.scroll_to_item(quick.cursor);
            cx.notify();
        }
        true
    }

    pub(super) fn submit_quick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((idx, mode, subs)) = self.quick.as_ref().and_then(|q| {
            let mode = Mode::parse(q.input.read(cx).text()).0;
            q.items.get(q.cursor).map(|&i| (i, mode, q.subs.clone()))
        }) else {
            return;
        };
        // 見出しを選んだら、そのメモのその行へ移る
        let hit = self
            .quick
            .as_ref()
            .and_then(|q| q.hits.as_ref()?.get(idx).cloned());
        self.quick = None;
        if let Some(h) = hit {
            self.open_memo_as(h.memo, Jump::Offset(h.offset), false, cx);
            self.focus_doc = true;
            return;
        }
        if mode == Mode::Command {
            // 先に本文へフォーカスを戻してから実行する（欄を閉じたので、入力欄は無くなっている）
            if let Some(d) = &self.doc {
                window.focus(&d.editor.focus_handle(cx));
            }
            match crate::palette::pick(idx, &subs) {
                Some(Pick::Command(c)) => {
                    quick_open::touch(&mut self.recent_commands, c.recent_key());
                    self.recent_commands.truncate(20);
                    self.save_ui(cx);
                    self.run_command(c.command, window, cx);
                }
                // 語を打ったときだけ出す候補は、最近使ったコマンドに覚えない（空で開いても出ないので。Electron 版と同じ）
                Some(Pick::Sub(Sub::Template { memo, .. })) => {
                    if let Some(folder) = self.new_memo_folder(window, cx) {
                        self.new_from_template(*memo, folder, window, cx);
                    }
                }
                Some(Pick::Sub(Sub::RenameTag { tag, .. })) => {
                    self.open_tag_rename(tag.clone(), window, cx)
                }
                Some(Pick::Sub(Sub::Theme { key, .. })) => self.apply_theme(key, cx),
                Some(Pick::Sub(Sub::Shape { key, .. })) => self.apply_shape(key, cx),
                Some(Pick::Sub(Sub::InstallUpdate { .. })) => self.install_update(window, cx),
                None => {}
            }
            cx.notify();
            return;
        }
        // Ctrl+P で開いたメモは仮開きにしない（Electron 版で仮開きになるのは、一覧のクリックだけ）
        self.open_memo_as(idx, Jump::Keep, false, cx);
        self.focus_doc = true;
    }

    pub(super) fn close_quick(
        &mut self,
        _: &CloseQuick,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.rename = None;
        self.quick = None;
        // 一覧の名前の欄（app/folder_ops.rs）も Esc でやめる
        self.cancel_tree_input(cx);
        // 共有モード中は検索欄を隠しているので、本文に戻す（隠れた欄に戻すと、F5 などのキーが届かなくなる）
        if crate::share::is_sharing() {
            self.focus_doc = true;
        } else {
            self.focus_search_input(window, cx);
        }
        cx.notify();
    }

    /// タイトルバーの中央の欄を、入力欄と、その下の結果の箱にしたもの（開いている間だけ。`crumb` はパンくずの面）
    pub(super) fn render_palette(
        &self,
        crumb: Crumb,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let quick = self.quick.as_ref()?;
        let text = quick.input.read(cx).text().to_owned();
        let (mode, query) = Mode::parse(&text);
        let frame = crumb == Crumb::Outline;
        let block = crumb == Crumb::Block;
        let input = div()
            // id は E2E が入力欄の枠を測るため（tools/e2e。Electron 版の #cmd-input）
            .id("quick-input")
            .key_context("QuickOpen")
            .relative()
            .h(px(tb::CRUMB_H))
            .pl(px(tb::CMD_INPUT_PAD_X))
            .pr(if block {
                // 右端の探し方の札（いちばん長い名前）に、打った字が重ならない幅
                px(tb::BLOCK_CMD_INPUT_FS * f32::from(style::fs_xs())
                    + shape::CUT
                    + tb::BLOCK_CMD_INPUT_EXTRA)
            } else {
                px(tb::CMD_INPUT_PAD_X)
            })
            .flex()
            .items_center()
            .rounded(shape::radius_lg())
            .text_size(style::fs_sm())
            // 入力欄の行の高さ（枠の内側いっぱい。指定しないと字の上が欠ける）
            .line_height(px(tb::CRUMB_H - 2.))
            .map(|d| {
                if block {
                    // 線は無く、面の地と、左の強調色の帯
                    d.bg(shape::blk()).child(
                        div()
                            .absolute()
                            .left_0()
                            .top_0()
                            .bottom_0()
                            .w(px(tb::BLOCK_CMD_BAR))
                            .bg(theme::accent()),
                    )
                } else {
                    // 帳面は枠の外に 1px の輪を足して 2px に見せる（themes.css 226 行の --focus-ring）
                    d.bg(theme::input_bg())
                        .border_1()
                        .border_color(theme::accent())
                        .children(crate::ledger::focus_ring().map(crate::ledger::focus_ring_layer))
                }
            })
            .child(div().flex_1().min_w(px(0.)).child(quick.input.clone()))
            .when(block, |d| d.child(kind_label(mode)));
        let max_h = (f32::from(window.viewport_size().height) * tb::CMD_LIST_MAX_VH)
            .min(tb::CMD_LIST_MAX_H);
        let list = div()
            .id("quick-list")
            .track_scroll(&quick.scroll)
            .max_h(px(max_h))
            .overflow_y_scroll()
            .bg(theme::panel())
            .rounded(shape::radius_lg())
            .float_shadow()
            .when(!block, |d| {
                d.p(px(tb::CMD_LIST_PAD)).border_1().border_color(if frame {
                    shape::fr_rest()
                } else {
                    theme::border()
                })
            })
            .when(frame, |d| d.pt(px(tb::FRAME_CMD_LIST_PAD_TOP)))
            .children(self.palette_rows(quick, mode, query, block, cx))
            .when(quick.items.is_empty(), |d| {
                d.child(note_row(
                    tr(mode.empty(self.doc.is_some(), query)),
                    block,
                    false,
                ))
            })
            .when(mode == Mode::Memo, |d| {
                d.child(note_row(tr(HINT), block, true))
            });
        let gap = if frame {
            tb::FRAME_CMD_LIST_GAP
        } else if block {
            0.
        } else {
            tb::CMD_LIST_GAP
        };
        // 結果の箱は後ろの画面（タブ・本文）の上に重ねるので、最後に描く。押しても入力欄のフォーカスを外さない
        let results = deferred(
            div()
                .absolute()
                .left_0()
                .right_0()
                .top(px(tb::CRUMB_H))
                .flex()
                .flex_col()
                // 窓枠: 入力欄と結果の箱のすき間を、タイトルバーの色で塗る（後ろのタブの上の端がのぞかないように）。
                //   塗りは結果の箱の下へ 1px 伸ばし、箱を 1px 上げて重ねる。125% などの端数の倍率では、塗りの高さと箱の位置が
                //   別々に丸められ、間に 1 画素の継ぎ目が空いて、後ろのタブの字が線のように透けた（E2E overlay-edge）。
                //   Electron 版は箱自身の影で塗るので継ぎ目が無い（shapes.css 141 行の box-shadow: 0 -14px 0 var(--bar-bg)）
                .child(
                    div()
                        .h(px(gap + if frame { SEAM } else { 0. }))
                        .when(frame, |d| {
                            d.bg(theme::bar_bg()).rounded_t(shape::radius_lg())
                        }),
                )
                .child(
                    div()
                        .id("quick-results")
                        .relative()
                        .when(frame, |d| d.mt(px(-SEAM)))
                        .occlude()
                        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                        // 設定「動き」: 上から少し下りてくる（motion.css の #cmd-list の mo-pop-down）
                        .child(crate::motion::appear(
                            // 乗せている間だけ細いスクロールバー（scrollbar.rs）
                            crate::scrollbar::scroll_handle(
                                "quick-list-sb",
                                list,
                                quick.scroll.clone(),
                                crate::scrollbar::Base::Main,
                            ),
                            "cmd-list",
                            crate::motion::Appear::PopDown,
                        ))
                        .when(frame, |d| {
                            d.child(line_label(
                                tf!("結果 · {count} 件", count = quick.items.len()),
                                theme::muted(),
                                theme::panel(),
                            ))
                        }),
                ),
        );
        Some(
            div()
                .relative()
                .occlude()
                .when(frame, |d| d.top(px(tb::FRAME_CMD_DROP)))
                // 設定「動き」: 入力欄は薄い所から出す（motion.css 45 行の #cmd-input）
                .child(crate::motion::fade_in(
                    input,
                    "cmd-input",
                    crate::motion::Appear::FadeFast,
                ))
                // 窓枠: 入力の箱の名前を上の線に乗せる。箱の線は中身の後に描かれるので、名前は箱の外（隣）に置く
                .when(frame, |d| {
                    d.child(
                        line_label(
                            tr(mode.title()).to_owned(),
                            theme::accent_text(),
                            theme::input_bg(),
                        )
                        // id は E2E が名前の位置を測るため（tools/e2e。Electron 版の #cmd::before）
                        .id("cmd-title"),
                    )
                })
                .child(results)
                .into_any_element(),
        )
    }

    /// 候補の行（palette.js の memoItems・commandItems・outlineItems・allHeadItems の html）
    fn palette_rows(
        &self,
        quick: &QuickOpen,
        mode: Mode,
        query: &str,
        block: bool,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let mut rows = Vec::new();
        for (i, &idx) in quick.items.iter().enumerate() {
            let on = i == quick.cursor;
            let pinned = i < quick.pinned;
            // ブロックの選択中は、アイコン・薄い文字も強調色の上の文字の色（shapes.css 538 行）
            let sub = if on && block {
                theme::on_accent()
            } else if on && crate::ledger::on() {
                // 帳面の黒地の選択も、アイコン・キー・説明は白（themes.css 595〜598 行）
                crate::shape::band_text()
            } else {
                theme::muted()
            };
            let mark = |text: String| marked(text, query, on && block);
            let detail = |text: String| {
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .truncate()
                    .text_size(style::fs_xs())
                    .text_color(sub)
                    .child(crate::ellipsis::ellipsis(text))
            };
            let level = |h: &quick_open::HeadingHit| {
                div()
                    .flex_none()
                    .w(px(tb::CMD_LV_W))
                    .text_size(style::fs_xs())
                    .text_color(sub)
                    .child(format!("H{}", h.level))
            };
            let row =
                palette_row(i, on, block).on_click(cx.listener(move |this, _, window, cx| {
                    if let Some(q) = &mut this.quick {
                        q.cursor = i;
                    }
                    this.submit_quick(window, cx);
                }));
            let row = match mode {
                Mode::Memo => {
                    let Some(m) = self.vault.as_ref().and_then(|v| v.memos().get(idx)) else {
                        continue;
                    };
                    let title = if m.title.is_empty() {
                        tr("(無題)").to_owned()
                    } else {
                        m.title.clone()
                    };
                    let glyph = if pinned { Icon::Star } else { Icon::File };
                    row.child(icon(glyph, tb::CMD_ICON).flex_none().text_color(sub))
                        .child(mark(title))
                        .child(detail(m.folder.clone()))
                }
                Mode::Command => {
                    let (glyph, label, key) = match crate::palette::pick(idx, &quick.subs) {
                        Some(Pick::Command(c)) => {
                            (c.command.icon(), crate::i18n::tr(c.label).to_owned(), c.key)
                        }
                        Some(Pick::Sub(s)) => (s.icon(), s.label(), ""),
                        None => continue,
                    };
                    row.child(icon(glyph, tb::CMD_ICON).flex_none().text_color(sub))
                        .child(mark(label))
                        // キーは右端へ寄せる（kbd の margin-left: auto。GPUI の auto の余白は左の絵を縮めたので、伸びる空きで寄せる）
                        .child(if pinned {
                            detail(tr("最近使った").into())
                        } else {
                            div().flex_1()
                        })
                        .when(!key.is_empty(), |d| {
                            d.child(
                                div()
                                    .flex_none()
                                    .when(pinned, |k| k.ml(px(tb::CMD_KBD_GAP)))
                                    .font_family(tb::CMD_KBD_FONT)
                                    .text_size(style::fs_xs())
                                    .text_color(sub)
                                    .child(key),
                            )
                        })
                }
                Mode::Outline => {
                    let Some(h) = quick.hits.as_ref().and_then(|h| h.get(idx)) else {
                        continue;
                    };
                    let indent = f32::from(h.level.saturating_sub(1)) * tb::CMD_HEAD_INDENT;
                    row.child(level(h)).child(
                        div()
                            .min_w(px(0.))
                            .pl(px(indent))
                            .child(mark(h.text.clone())),
                    )
                }
                Mode::AllHeadings => {
                    let Some(h) = quick.hits.as_ref().and_then(|h| h.get(idx)) else {
                        continue;
                    };
                    row.child(level(h))
                        .child(mark(h.text.clone()))
                        .child(detail(h.memo_title.clone()))
                }
            };
            rows.push(row.into_any_element());
        }
        rows
    }
}

/// 候補の行の余白（上下, 左右。#cmd-list li の padding。ブロックは shapes.css 536 行）
fn row_pad(block: bool) -> (f32, f32) {
    if block {
        (tb::BLOCK_CMD_ROW_PAD_Y, tb::BLOCK_CMD_ROW_PAD_X)
    } else {
        (tb::CMD_ROW_PAD_Y, tb::CMD_ROW_PAD_X)
    }
}

/// 候補が無いときの案内・Ctrl+P の案内の行の余白（li.none・li.hint も #cmd-list li の padding を受ける）
fn note_pad(block: bool) -> (f32, f32) {
    row_pad(block)
}

/// 候補の行の枠（#cmd-list li。選択中は強調色を薄く敷く。ブロックは強調色のベタ塗りに太字）
fn palette_row(i: usize, on: bool, block: bool) -> gpui::Stateful<gpui::Div> {
    let (pad_y, pad_x) = row_pad(block);
    div()
        .id(("quick", i))
        .flex()
        .items_center()
        .gap(px(tb::CMD_ROW_GAP))
        .py(px(pad_y))
        .px(px(pad_x))
        .rounded(shape::radius())
        .cursor_pointer()
        .text_size(style::fs_sm())
        .whitespace_nowrap()
        .when(on && !block, |d| {
            d.bg(theme::tint(theme::accent(), tb::CMD_ON_TINT))
        })
        .when(on && block, |d| {
            d.bg(shape::accent_fill())
                .text_color(theme::on_accent())
                .font_weight(FontWeight::BOLD)
        })
        // 帳面の選択中は黒地に白（themes.css 588 行）
        .map(|d| crate::ledger::pick(d, on))
}

/// 一致した語に印（mark）を付けた名前。ブロックの選択中は、地を塗らずに下線（shapes.css 539 行）
fn marked(text: String, query: &str, underline: bool) -> AnyElement {
    let style = if underline {
        HighlightStyle {
            underline: Some(UnderlineStyle {
                thickness: px(1.),
                ..Default::default()
            }),
            ..Default::default()
        }
    } else {
        HighlightStyle {
            background_color: Some(theme::found().into()),
            color: Some(theme::mark_text().into()),
            ..Default::default()
        }
    };
    let marks = quick_open::marks(&text, query);
    div()
        .min_w(px(0.))
        .truncate()
        .child(
            crate::ellipsis::ellipsis(text).with_highlights(marks.into_iter().map(|r| (r, style))),
        )
        .into_any_element()
}

/// 候補が無いときの案内・Ctrl+P の案内の行（#cmd-list li.none・li.hint）
fn note_row(text: &'static str, block: bool, hint: bool) -> impl IntoElement {
    let (pad_y, pad_x) = note_pad(block);
    div()
        .py(px(pad_y))
        .px(px(pad_x))
        .text_size(style::fs_xs())
        .text_color(theme::muted())
        .when(hint && !block, |d| {
            d.mt(px(tb::CMD_HINT_TOP))
                .border_t_1()
                .border_color(theme::border())
        })
        .when(hint && block, |d| d.bg(shape::blk()))
        .child(text)
}

/// 窓枠: 箱の上の線に乗せる名前。線より上の半分はタイトルバーの色、下の半分は箱の地（`below`）で、線を切る
fn line_label(text: String, color: gpui::Rgba, below: gpui::Rgba) -> gpui::Div {
    let h = tb::FRAME_CMD_LABEL_H;
    let half = |top: bool, bg: gpui::Rgba| {
        div()
            .absolute()
            .left_0()
            .right_0()
            .map(|d| if top { d.top_0() } else { d.bottom_0() })
            .h(px(h / 2.))
            .bg(bg)
    };
    div()
        .absolute()
        .left(px(tb::FRAME_CMD_LABEL_LEFT))
        .top(px(-h / 2.))
        .h(px(h))
        .px(px(tb::FRAME_CMD_LABEL_PAD_X))
        .child(half(true, theme::bar_bg()))
        .child(half(false, below))
        .child(
            div()
                .relative()
                .line_height(px(h))
                .text_size(style::fs_xs())
                .text_color(color)
                .whitespace_nowrap()
                .child(text),
        )
}

/// ブロック: 探し方の札の文字の色（探し方の種類ごと。--kind-memo・--kind-cmd・--kind-head。作り方は theme::palette_kind_of）
pub(super) fn kind_color(mode: Mode) -> gpui::Rgba {
    let kind = match mode {
        Mode::Memo => theme::PaletteKind::Memo,
        Mode::Command => theme::PaletteKind::Command,
        Mode::Outline | Mode::AllHeadings => theme::PaletteKind::Heading,
    };
    theme::palette_kind_of(theme::current(), kind)
}

/// ブロック: 入力欄の右端の、探し方の札（左の端を斜めに切る。文字の色は探し方ごと）
fn kind_label(mode: Mode) -> impl IntoElement {
    let color = kind_color(mode);
    let bg = theme::bar_bg();
    div()
        // id は E2E が札の位置と字の色を測るため（tools/e2e。Electron 版の #cmd::before）
        .id("cmd-kind")
        .absolute()
        .top_0()
        .bottom_0()
        .right_0()
        .pl(px(shape::CUT + tb::BLOCK_CMD_KIND_PAD_CUT))
        .pr(px(tb::BLOCK_CMD_KIND_PAD_R))
        .flex()
        .items_center()
        .child(
            // clip-path: polygon(cut 0, 100% 0, 100% 100%, 0 100%)
            canvas(
                |_, _, _| (),
                move |bounds: gpui::Bounds<Pixels>, _, window: &mut Window, _: &mut App| {
                    let o = bounds.origin;
                    let (w, h) = (bounds.size.width, bounds.size.height);
                    let mut b = gpui::PathBuilder::fill();
                    b.add_polygon(
                        &[
                            gpui::point(o.x + px(shape::CUT), o.y),
                            gpui::point(o.x + w, o.y),
                            gpui::point(o.x + w, o.y + h),
                            gpui::point(o.x, o.y + h),
                        ],
                        true,
                    );
                    if let Ok(path) = b.build() {
                        window.paint_path(path, bg);
                    }
                },
            )
            .absolute()
            .top_0()
            .bottom_0()
            .left_0()
            .right_0(),
        )
        .child(
            div()
                .relative()
                .font_family(tb::BLOCK_TITLE_FONT)
                .font_weight(FontWeight(tb::BLOCK_TITLE_WEIGHT))
                .text_size(style::fs_xs())
                .text_color(color)
                .child(tr(mode.title())),
        )
}

#[cfg(test)]
mod note_tests {
    use super::*;

    #[test]
    fn 案内の行は候補の行と同じ余白にする() {
        // li.none・li.hint も #cmd-list li の padding を受ける。ブロックの形では 5px 12px（shapes.css 536 行）。
        // ふつうの形の余白のままで、「一致するものがありません」の行が低かった（レビュー 9 の V19）
        assert_eq!(note_pad(true), row_pad(true));
        assert_eq!(note_pad(false), row_pad(false));
    }
}
