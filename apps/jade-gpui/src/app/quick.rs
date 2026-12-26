//! Ctrl+P とコマンドパレット。窓の真ん中に浮かせた 1 つの箱に、入力欄と結果を並べる（中身と動きは Electron 版の palette.js・nav.js）。
//! メモは、名前で当たった物を先に、続けて本文に語がある物を出す（Electron 版は名前だけ。サイドバーの検索と 2 つに分かれて
//! いて、名前の合うメモがフォルダの並びに埋もれたので、1 つにした。2026-12-22）。
//! 何を探すかは入力の先頭の 1 文字で決まる（`>` コマンド・`@` このメモの見出し・`#` すべてのメモの見出し）

use super::*;
use crate::i18n::{n_, tf, tr};
use crate::palette::{Pick, Sub};
use crate::quick_open::Mode;
use crate::titlebar_dims as tb;
use gpui::HighlightStyle;

/// 何も打たずに開いたとき、先頭に出す最近使ったコマンドの数（Electron 版の RECENT_COMMANDS）
const RECENT_COMMANDS: usize = 5;
/// 本文で当たったメモを出す数
const BODY_HITS: usize = 30;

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
        // 本文の側のメニューは浮く物として描くので、残すとパレットの上に重なる
        self.close_editor_menus(cx);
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
            body: Vec::new(),
            create: None,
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
                let recent: Vec<usize> = self
                    .marks
                    .recent()
                    .iter()
                    .filter_map(|f| vault.find(f))
                    .collect();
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
                        .marks
                        .favorites()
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
        let mut items = items;
        let (body, create) = if mode == Mode::Memo && !empty {
            let body = self.body_hits(query, &items);
            items.extend(body.iter().map(|b| b.memo));
            (body, self.quick_new_name(query))
        } else {
            (Vec::new(), None)
        };
        let Some(quick) = &mut self.quick else {
            return;
        };
        quick.body = body;
        quick.create = create;
        quick.hits = hits;
        quick.items = items;
        quick.pinned = pinned;
        quick.cursor = 0;
        quick.scroll.scroll_to_item(0);
        cx.notify();
    }

    /// 本文に語があるメモ（`named` は名前で当たったメモで、重ねて出さない）。最近開いた順、その後ろは更新の新しい順
    fn body_hits(&self, query: &str, named: &[usize]) -> Vec<quick_open::BodyHit> {
        let Some(vault) = &self.vault else {
            return Vec::new();
        };
        let q = Query::parse(query);
        if q.is_empty() {
            return Vec::new();
        }
        let named: HashSet<usize> = named.iter().copied().collect();
        let recent: HashMap<usize, usize> = self
            .marks
            .recent()
            .iter()
            .filter_map(|f| vault.find(f))
            .enumerate()
            .map(|(r, i)| (i, r))
            .collect();
        let memos = vault.memos();
        let mut found: Vec<usize> = vault
            .search(&q)
            .into_iter()
            .filter(|i| !named.contains(i) && crate::share::allows(&memos[*i].folder))
            .collect();
        let rank = |i: &usize| recent.get(i).copied().unwrap_or(usize::MAX);
        found.sort_by(|a, b| {
            rank(a)
                .cmp(&rank(b))
                .then_with(|| memos[*b].updated_ms.total_cmp(&memos[*a].updated_ms))
        });
        found
            .into_iter()
            // 当たった行のあるメモだけ（語がタグだけにあるメモなどは、見せる行が無いので出さない）
            .filter_map(|memo| {
                let offset = *vault.hit_lines(memo, &q, 1).starts.first()?;
                let line = memos[memo].body[offset..].split('\n').next()?;
                Some(quick_open::BodyHit {
                    memo,
                    text: quick_open::around_hit(line, query),
                    offset,
                })
            })
            .take(BODY_HITS)
            .collect()
    }

    /// 打った語をそのまま名前にして、新しいメモを作れるか（使えない字・同じフォルダに同じ名前・共有モード中は None）
    fn quick_new_name(&self, query: &str) -> Option<String> {
        let name = query.trim();
        if crate::share::is_sharing() || jade_core::save::memo_name_error(name).is_some() {
            return None;
        }
        let folder = self.focus_folder()?;
        let taken = self.vault.as_ref()?.find(&format!("{folder}/{name}.md"));
        taken.is_none().then(|| name.to_owned())
    }

    /// Ctrl+Enter・一番下の行: 打った語を名前にして、選択中のフォルダに新しいメモを作って開く
    pub(super) fn create_from_quick(&mut self, cx: &mut Context<Self>) {
        let Some(name) = self.quick.as_ref().and_then(|q| q.create.clone()) else {
            return;
        };
        let Some(folder) = self.focus_folder() else {
            return;
        };
        self.quick = None;
        self.focus_doc = true;
        self.create_linked_memo(&folder, &name, cx);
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
            favorite: file.is_some_and(|f| self.marks.is_favorite(&f)),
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
        // 明暗の選び方（今の選び方のほか）
        let now = crate::prefs::appearance();
        let themes = crate::prefs::Appearance::ALL
            .into_iter()
            .filter(|a| *a != now)
            .map(|a| Sub::Theme {
                key: a.key(),
                name: a.label(),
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
        templates.chain(themes).chain(tags).chain(update).collect()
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
            C::CopyRich => window.dispatch_action(Box::new(CopyRich), cx),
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
        // 本文で当たったメモなら、その行へ移る
        let line = self.quick.as_ref().and_then(|q| {
            let at = q.cursor.checked_sub(q.items.len() - q.body.len())?;
            q.body.get(at).map(|b| b.offset)
        });
        let query = self
            .quick
            .as_ref()
            .map(|q| q.input.read(cx).text().to_owned())
            .unwrap_or_default();
        self.quick = None;
        if let Some(saved) = line {
            // 未保存の編集があれば、保存した本文での位置はずれているので、いまの本文で探し直す
            let file = self
                .vault
                .as_ref()
                .and_then(|v| v.memos().get(idx))
                .map(|m| m.file.clone())
                .unwrap_or_default();
            let offset = self
                .editors
                .get(&file)
                .map(|o| o.editor.read(cx))
                .filter(|e| e.is_dirty())
                .and_then(|e| quick_open::first_line_with(e.body_text(), &query))
                .unwrap_or(saved);
            self.open_memo_as(idx, Jump::Offset(offset), false, cx);
            self.reveal_opened(idx, cx);
            self.focus_doc = true;
            return;
        }
        if let Some(h) = hit {
            self.open_memo_as(h.memo, Jump::Offset(h.offset), false, cx);
            self.reveal_opened(h.memo, cx);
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
                Some(Pick::Sub(Sub::Theme { key, .. })) => self.apply_appearance(key, cx),
                Some(Pick::Sub(Sub::InstallUpdate { .. })) => self.install_update(window, cx),
                None => {}
            }
            cx.notify();
            return;
        }
        // Ctrl+P で開いたメモは仮開きにしない（Electron 版で仮開きになるのは、一覧のクリックだけ）
        self.open_memo_as(idx, Jump::Keep, false, cx);
        self.reveal_opened(idx, cx);
        self.focus_doc = true;
    }

    pub(super) fn close_quick(&mut self, _: &CloseQuick, _: &mut Window, cx: &mut Context<Self>) {
        self.rename = None;
        self.quick = None;
        // 一覧の名前の欄（app/folder_ops.rs）も Esc でやめる
        self.cancel_tree_input(cx);
        // 本文（メモを開いていなければアプリ全体）へ戻す
        self.focus_doc = true;
        cx.notify();
    }

    /// 窓の真ん中に浮かせた、入力欄と結果の箱（開いている間だけ）。後ろは薄い幕で沈め、幕を押すと閉じる
    pub(super) fn render_palette(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let quick = self.quick.as_ref()?;
        let text = quick.input.read(cx).text().to_owned();
        let (mode, query) = Mode::parse(&text);
        let input = div()
            // id は E2E が入力欄の枠を測るため（tools/e2e。Electron 版の #cmd-input）
            .id("quick-input")
            .key_context("QuickOpen")
            .relative()
            .h(px(tb::CMD_INPUT_H))
            .px(px(tb::CMD_INPUT_PAD_X))
            .gap(px(12.))
            .flex()
            .items_center()
            .text_size(style::fs_ui() + px(2.))
            .line_height(px(28.))
            .child(
                icon(Icon::Search, 18.)
                    .flex_none()
                    .text_color(theme::muted()),
            )
            .child(div().flex_1().min_w(px(0.)).child(quick.input.clone()));
        let view = window.viewport_size();
        let top = (f32::from(view.height) * 0.14).min(tb::CMD_TOP_MAX);
        let max_h =
            (f32::from(view.height) - top - tb::CMD_INPUT_H - 40.).clamp(80., tb::CMD_LIST_MAX_H);
        let list = div()
            .id("quick-list")
            .track_scroll(&quick.scroll)
            .max_h(px(max_h))
            .overflow_y_scroll()
            .px(px(tb::CMD_LIST_PAD))
            .pb(px(tb::CMD_LIST_PAD))
            .children(self.palette_rows(quick, mode, query, cx))
            .when(quick.items.is_empty(), |d| {
                d.child(note_row(tr(mode.empty(self.doc.is_some(), query)), false))
            })
            .when_some(quick.create.clone(), |d, name| {
                d.child(section_head(tr("操作"))).child(
                    create_row(name)
                        .on_click(cx.listener(|this, _, _, cx| this.create_from_quick(cx))),
                )
            })
            .when(mode == Mode::Memo && query.trim().is_empty(), |d| {
                d.child(note_row(tr(HINT), true))
            });
        let card = div()
            .id("quick-results")
            .occlude()
            .w(px(tb::CMD_W.min(f32::from(view.width) - 32.)))
            .flex()
            .flex_col()
            .bg(theme::panel())
            .rounded(px(16.))
            .border_1()
            .border_color(theme::border())
            .shadow(palette_shadow())
            // 箱の中を押しても、入力欄のフォーカスを外さない
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .child(input)
            // 乗せている間だけ細いスクロールバー（scrollbar.rs）
            .child(crate::scrollbar::scroll_handle(
                "quick-list-sb",
                list,
                quick.scroll.clone(),
                crate::scrollbar::Base::Main,
            ));
        Some(
            div()
                .absolute()
                .inset_0()
                .child(
                    div()
                        .id("quick-veil")
                        .absolute()
                        .inset_0()
                        .occlude()
                        .bg(gpui::rgba(if theme::is_dark() {
                            0x00000059
                        } else {
                            0x0000001a
                        }))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, window, cx| {
                                window.prevent_default();
                                this.quick = None;
                                this.focus_doc = true;
                                cx.notify();
                            }),
                        ),
                )
                .child(
                    div()
                        .absolute()
                        .top(px(top))
                        .left_0()
                        .right_0()
                        .flex()
                        .justify_center()
                        // 設定「動き」: 上から少し下りてくる（motion.css の #cmd-list の mo-pop-down）
                        .child(crate::motion::appear(
                            card,
                            "cmd-list",
                            crate::motion::Appear::PopDown,
                        )),
                )
                .into_any_element(),
        )
    }

    /// 候補の行（palette.js の memoItems・commandItems・outlineItems・allHeadItems の html）
    fn palette_rows(
        &self,
        quick: &QuickOpen,
        mode: Mode,
        query: &str,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let mut rows = Vec::new();
        // 名前で当たったメモの数（この後ろは本文で当たったメモ）
        let names = quick.items.len() - quick.body.len();
        let sections = mode == Mode::Memo && !query.trim().is_empty();
        for (i, &idx) in quick.items.iter().enumerate() {
            let on = i == quick.cursor;
            let pinned = i < quick.pinned;
            let sub = theme::muted();
            let mark = |text: String| marked(text, query);
            // 補足（場所など）は右の端に寄せる
            let detail = |text: String| {
                div()
                    .flex_none()
                    .max_w(gpui::relative(0.5))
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
            let row = palette_row(i, on).on_click(cx.listener(move |this, _, window, cx| {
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
                    let body = i.checked_sub(names).and_then(|at| quick.body.get(at));
                    row.child(icon(glyph, tb::CMD_ICON).flex_none().text_color(sub))
                        .child(mark(title))
                        .child(div().flex_1())
                        .child(match body {
                            Some(b) => div()
                                .flex_none()
                                .max_w(gpui::relative(0.6))
                                .text_size(style::fs_xs())
                                .text_color(sub)
                                .child(mark(b.text.clone())),
                            None => detail(self.place_label(&m.folder)),
                        })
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
                        .child(div().flex_1())
                        .when(pinned, |d| d.child(detail(tr("最近使った").into())))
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
                        .child(div().flex_1())
                        .child(detail(h.memo_title.clone()))
                }
            };
            // 見出しは、組の初めの行と同じ箱に入れる（箱の番号が候補の番号のままになり、scroll_to_item でずれない）
            let head = match (sections, i) {
                (true, 0) if names > 0 => Some(section_head(tr("メモ"))),
                (true, i) if i == names => Some(section_head(tr("本文に含むメモ"))),
                _ => None,
            };
            rows.push(div().children(head).child(row).into_any_element());
        }
        rows
    }
}

/// 候補の行の枠（#cmd-list li。選択中は選択の地）
fn palette_row(i: usize, on: bool) -> gpui::Stateful<gpui::Div> {
    let (pad_y, pad_x) = (tb::CMD_ROW_PAD_Y, tb::CMD_ROW_PAD_X);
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
        .when(on, |d| d.bg(theme::hover_bg()))
}

/// 結果の組の見出し
fn section_head(text: &'static str) -> gpui::Div {
    div()
        .px(px(tb::CMD_ROW_PAD_X))
        .pt(px(10.))
        .pb(px(5.))
        .text_size(style::fs_xs())
        .text_color(theme::muted())
        .child(text)
}

/// 一致した語を太くした名前
fn marked(text: String, query: &str) -> AnyElement {
    let style = HighlightStyle {
        font_weight: Some(FontWeight::BOLD),
        color: Some(theme::text_strong().into()),
        ..Default::default()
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
fn note_row(text: &'static str, hint: bool) -> impl IntoElement {
    div()
        .py(px(tb::CMD_ROW_PAD_Y))
        .px(px(tb::CMD_ROW_PAD_X))
        .text_size(style::fs_xs())
        .text_color(theme::muted())
        .when(hint, |d| {
            d.mt(px(tb::CMD_HINT_TOP))
                .border_t_1()
                .border_color(theme::border())
        })
        .child(text)
}

/// 「「名前」という名前で新規メモ」の行
fn create_row(name: String) -> gpui::Stateful<gpui::Div> {
    palette_row(usize::MAX, false)
        .hover(|s| s.bg(theme::hover_bg()))
        .child(
            icon(Icon::Plus, tb::CMD_ICON)
                .flex_none()
                .text_color(theme::muted()),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .truncate()
                .child(crate::ellipsis::ellipsis(tf!(
                    "「{name}」という名前で新規メモ",
                    name = name
                ))),
        )
        .child(
            div()
                .flex_none()
                .px(px(6.))
                .py(px(1.))
                .rounded(shape::radius_chip())
                .bg(theme::chip())
                .text_size(style::fs_xs())
                .text_color(theme::muted())
                .child("Ctrl+Enter"),
        )
}

/// 窓の真ん中に浮く箱の影（メニューの影より広く、後ろの紙からはっきり離す）
fn palette_shadow() -> Vec<gpui::BoxShadow> {
    vec![gpui::BoxShadow {
        color: gpui::rgba(if theme::is_dark() {
            0x00000052
        } else {
            0x0000001f
        })
        .into(),
        offset: gpui::point(px(0.), px(20.)),
        blur_radius: px(48.),
        spread_radius: px(0.),
    }]
}
