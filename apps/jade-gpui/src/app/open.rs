//! メモを開く・編集欄の用意・保存・リンクをたどる

use super::*;
use crate::doc_stats::{LastSave, SaveKind};
use crate::i18n::{tf, tr};
use crate::nav::Loc;

/// 自動保存の予約の番号。編集欄ごとに持ち、入力のたびに増やす。予約した時の番号が最新のときだけ保存する
///   （Electron 版の editor.js 309〜315 行は、タブのキーごとにタイマーを持つ。別のタブで打っても前のタブの予約は残る）
pub(super) struct AutoSaveSeqs<K> {
    seq: u64,
    latest: HashMap<K, u64>,
}

impl<K> Default for AutoSaveSeqs<K> {
    fn default() -> Self {
        Self {
            seq: 0,
            latest: HashMap::new(),
        }
    }
}

impl<K: std::hash::Hash + Eq> AutoSaveSeqs<K> {
    /// `key` の編集欄で入力があった。予約の番号を返す
    pub(super) fn bump(&mut self, key: K) -> u64 {
        self.seq += 1;
        self.latest.insert(key, self.seq);
        self.seq
    }

    /// `key` の予約 `seq` の後に、同じ編集欄で入力が無かったか
    pub(super) fn is_latest(&self, key: K, seq: u64) -> bool {
        self.latest.get(&key) == Some(&seq)
    }
}

/// `pos` 以下で、文字の区切りの位置（履歴の位置が、その後の編集で文字の途中になったとき）
fn char_floor(text: &str, pos: usize) -> usize {
    let mut p = pos.min(text.len());
    while !text.is_char_boundary(p) {
        p -= 1;
    }
    p
}

/// frontmatter の変え方（書く時のディスクの frontmatter → 書く frontmatter。Err は書かずに断る文）
pub(super) type FmChange =
    std::sync::Arc<dyn Fn(Option<&str>) -> Result<Option<String>, String> + Send + Sync>;

/// frontmatter を書けたとき
pub(super) struct FmWritten {
    saved: jade_core::save::Saved,
    kept: Option<crate::history_move::Done>,
    /// 書く前のディスクの frontmatter（元に戻すため）
    before: Option<String>,
    /// 書いた frontmatter
    after: Option<String>,
    /// 書く前に読んだファイルの更新日時
    read_ms: f64,
}

/// frontmatter を書けなかったとき
pub(super) enum FmError {
    /// 書かずに断った（元に戻すの「その後に変えられている」）
    Refused(String),
    Save(jade_core::save::SaveError),
}

impl JadeApp {
    /// 戻る（`back`）・進む。行き先のメモが無くなっていれば、さらにその先へ（Electron 版の navhist.js と同じ）
    pub(super) fn navigate(&mut self, back: bool, cx: &mut Context<Self>) {
        let Some(vault) = self.vault.clone() else {
            return;
        };
        let here = self.here(cx);
        let Some(loc) = self.nav.step(back, here.clone(), |l| {
            // フォルダの外のメモは、タブを開いている間だけ戻れる
            vault.find(&l.file).is_some()
                || (crate::vpath::is_loose(&l.file) && self.editors.contains_key(&l.file))
        }) else {
            return;
        };
        let idx = vault.find(&loc.file);
        match (&self.doc, here) {
            // 同じメモの中: その位置へ移る
            (Some(doc), Some(h)) if h.file == loc.file => {
                doc.editor.update(cx, |e, cx| {
                    let p = char_floor(e.body_text(), loc.pos);
                    e.scroll_to_offset(p, cx);
                });
            }
            _ => match idx {
                Some(idx) => {
                    self.navigating = true;
                    self.open_memo(idx, Jump::Restore(loc.pos), cx);
                    self.navigating = false;
                }
                None => {
                    let Some(editor) = self.editors.get(&loc.file).map(|o| o.editor.clone()) else {
                        return;
                    };
                    self.activate_tab(editor.clone(), cx);
                    editor.update(cx, |e, cx| {
                        let p = char_floor(e.body_text(), loc.pos);
                        e.scroll_to_offset(p, cx);
                    });
                }
            },
        }
        // 移った先の本文へフォーカスを移す（続けて Alt+← / → を押せるように。Electron 版の scrollToPos と同じ）
        self.focus_doc = true;
    }

    /// 今見ている場所（メモとカーソルの位置）。メモを開いていなければ None
    fn here(&self, cx: &App) -> Option<Loc> {
        let e = self.doc.as_ref()?.editor.read(cx);
        (!e.file.is_empty()).then(|| Loc {
            file: e.file.clone(),
            pos: e.caret(),
        })
    }

    /// 別のメモ（`to`）へ移る直前に、今の場所を戻る先として覚える
    pub(super) fn note_jump_from_here(&mut self, to: &str, cx: &mut Context<Self>) {
        if !self.navigating
            && let Some(from) = self.here(cx)
            && from.file != to
        {
            self.record_jump(from, None, cx);
        }
    }

    /// 移る直前に、今の場所を戻る先として覚える（`to` が同じメモの近い所なら覚えない）
    pub(super) fn record_jump(&mut self, from: Loc, to: Option<&Loc>, cx: &mut Context<Self>) {
        let editor = self.doc.as_ref().map(|d| d.editor.read(cx));
        self.nav.record(from, to, |l| {
            editor
                .filter(|e| e.file == l.file)
                .map(|e| e.line_of(l.pos))
        });
    }

    /// 開いているメモの中の `pos` へ移る（アウトラインから）。離れた所なら、戻る（Alt+←）で戻れるように覚える
    pub(super) fn jump_in_doc(&mut self, pos: usize, cx: &mut Context<Self>) {
        let Some(from) = self.here(cx) else {
            return;
        };
        let to = Loc {
            file: from.file.clone(),
            pos,
        };
        self.record_jump(from, Some(&to), cx);
        if let Some(doc) = &self.doc {
            doc.editor.update(cx, |e, cx| e.scroll_to_offset(pos, cx));
        }
    }

    /// 開いているメモの、今の Vault での番号（新しいメモ・画像・ヘルプ・ファイルが無くなったメモは None）
    pub(super) fn memo_idx(&self, doc: &OpenDoc) -> Option<usize> {
        self.ref_idx(doc.memo.as_ref()?)
    }

    pub(super) fn memo_of(&self, doc: &OpenDoc) -> Option<&jade_core::Memo> {
        self.vault.as_deref()?.memos().get(self.memo_idx(doc)?)
    }

    /// 今のペインで開いているメモの番号
    pub(super) fn doc_memo(&self) -> Option<usize> {
        self.memo_idx(self.doc.as_ref()?)
    }

    /// 今の Vault の番号から、読み直しを越えて持つ指し先を作る
    pub(super) fn memo_ref(&self, idx: usize) -> Option<MemoRef> {
        MemoRef::of(self.vault.as_deref()?, idx)
    }

    /// 覚えておいたメモの、今の Vault での番号（ファイルが無くなっていれば None）
    pub(super) fn ref_idx(&self, memo: &MemoRef) -> Option<usize> {
        memo.resolve(self.vault.as_deref()?)
    }

    /// 覚えておいたメモを開く（読み直しでファイルが無くなっていれば、何もしない）
    pub(super) fn open_ref(&mut self, memo: &MemoRef, jump: Jump, cx: &mut Context<Self>) {
        if let Some(idx) = self.ref_idx(memo) {
            self.open_memo(idx, jump, cx);
        }
    }

    /// 仮開きのタブで開く
    pub(super) fn open_memo(&mut self, idx: usize, jump: Jump, cx: &mut Context<Self>) {
        let _span = crate::jank::span("メモを開く");
        self.open_memo_as(idx, jump, true, cx);
    }

    /// `preview` が false なら普通のタブで開く（仮開きのタブと入れ替えない）
    pub(super) fn open_memo_as(
        &mut self,
        idx: usize,
        jump: Jump,
        preview: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(vault) = self.vault.clone() else {
            return;
        };
        // 番号は今の Vault のもの。範囲の外（古い番号）なら開かない
        let Some(memo) = vault.memos().get(idx) else {
            return;
        };
        // ごみ箱へ移している途中のメモ（とフォルダの中のメモ）は開かない。外しておいた編集欄（rename.rs の Detached）は、
        //   移せなかったら同じ所へ戻すので、その間に別の編集欄を作ると、同じメモの編集欄が 2 つになる（R116）
        if self
            .deleting
            .iter()
            .any(|d| crate::vpath::is_inside(&memo.file, d))
        {
            return;
        }
        // 設定「仮開き」がオフなら、一覧のクリックでも普通のタブで開く（Electron 版の list.js の previewTabs）
        let preview = preview && crate::prefs::preview_tabs();
        // 共有モード中は、範囲の外のメモを開かない。タブ・戻る・[[リンク]]・Ctrl+P など、メモを開く経路はすべてここを通る
        if self.refuse_out_of_share(&memo.folder) {
            cx.notify();
            return;
        }
        // もう開いている編集欄（名前の大文字・小文字だけが一覧と違うこともある。case_rename.rs）
        let open = self.editor_of(&vault, idx, cx);
        let same_doc = open.is_some() && open.as_ref() == self.doc.as_ref().map(|d| &d.editor);
        // 戻る履歴に今の場所を足す: 別のメモへ移るときと、同じメモの中で離れた所へ飛ぶとき（検索の結果など）。
        // 戻る・進むの最中は足さない（Electron 版の nav.js の openMemo・gotoPos と同じ）
        if !self.navigating
            && let Some(from) = self.here(cx)
            && !((same_doc || from.file == memo.file) && matches!(jump, Jump::Keep))
        {
            let to_pos = match &jump {
                Jump::Offset(p) | Jump::Restore(p) => Some(*p),
                Jump::Top => Some(0),
                Jump::Keep | Jump::Heading(_) => None,
            };
            let to = to_pos.map(|pos| Loc {
                file: memo.file.clone(),
                pos,
            });
            self.record_jump(from, to.as_ref(), cx);
        }
        // もう一方のペインで開いていれば、そちらへ移る（同じメモを左右の両方には開かない。Electron 版と同じ）
        let name = open.map_or_else(|| memo.file.clone(), |e| e.read(cx).file.clone());
        if self.pane_of_file(&name, cx) == Some(true) {
            self.switch_pane(cx);
        }
        self.marks.opened(&memo.file);
        // 新規作成の場所を、開いたメモのフォルダにする（Electron 版 nav.js 115 行）
        self.focus_folder.select(&memo.folder);
        let editor = self.editor_for(&vault, idx, cx);
        editor.update(cx, |e, cx| match jump {
            Jump::Keep => {}
            Jump::Top => e.scroll_to_offset(0, cx),
            // 位置は保存した本文から求めた物なので、未保存の編集があると字の途中に当たる（丸めないと落ちる）
            Jump::Offset(offset) => {
                let offset = char_floor(e.body_text(), offset);
                e.scroll_to_offset(offset, cx)
            }
            Jump::Restore(pos) => {
                let pos = char_floor(e.body_text(), pos);
                if e.caret() != pos {
                    e.scroll_to_offset(pos, cx);
                }
            }
            Jump::Heading(h) => {
                if !e.scroll_to_heading(&h, cx) {
                    self.notify(tf!("見出し「{h}」が見つかりませんでした", h = h));
                }
            }
        });

        let backlinks = backlink_rows(&vault, idx, &self.hidden_folders);

        let mut links = Vec::new();
        let mut seen = HashSet::new();
        for l in vault.links_of(idx) {
            // 画像などの埋め込み（![[…]]）は、リンクの一覧には出さない
            if l.embed || !seen.insert(l.parsed.target.to_lowercase()) {
                continue;
            }
            links.push(LinkRow {
                label: l.parsed.target.clone(),
                target: vault
                    .resolve_wiki(&l.parsed.target, &memo.folder)
                    .and_then(|i| MemoRef::of(&vault, i)),
            });
        }

        self.tabs.open(editor.clone(), preview);
        // 仮開きの画像のタブと入れ替わったら、その編集欄（解いた画像）を捨てる
        self.forget_closed_image_tabs(cx);
        self.save_ui(cx);
        self.doc = Some(OpenDoc {
            memo: MemoRef::of(&vault, idx),
            editor,
            backlinks,
            links,
        });
        if let Some(pos) = self.results.iter().position(|&i| i == idx) {
            self.cursor = pos;
        }
        cx.notify();
    }

    /// 仮想パス（`ルート名/…`）の実際のファイル。フォルダの外のメモなら、その場所
    pub(super) fn real_path(&self, file: &str) -> Option<PathBuf> {
        crate::vpath::loose_path(file).or_else(|| real_path_in(&self.roots, file))
    }

    /// [[リンク]] の先があるか（編集欄が、無いリンクを薄く出すのに使う）
    pub(super) fn link_checker(vault: &Rc<Vault>, folder: &str) -> Rc<dyn Fn(&str) -> bool> {
        let (vault, folder) = (vault.clone(), folder.to_owned());
        Rc::new(move |target: &str| vault.resolve_wiki(target, &folder).is_some())
    }

    /// リンクのプレビューに出すもの（Electron 版の linkpreview.js の contentOf と同じ）: リンク先のメモの題・フォルダと、
    /// 本文（見出し付きならその節）。開いているタブに未保存の編集があれば、その内容を出す。
    /// 共有モード中は、範囲の外のメモ・まだ無いメモは出さない（名前や中身を画面共有に映さないため）。
    /// 編集欄の WantPreview の知らせ（編集欄の update の後に届く）で呼ぶので、頼んだ編集欄も、リンク先の編集欄も読める
    pub(super) fn preview_content(
        &self,
        asker: &Entity<Editor>,
        target: &WikiTarget,
        cx: &App,
    ) -> Option<crate::editor::PreviewContent> {
        use crate::editor::PreviewContent;
        let vault = self.vault.as_ref()?;
        let asker = asker.read(cx);
        // ヘルプのタブと画像のタブは、Vault のメモではないので出さない（前の呼び返しも付けていなかった）
        if super::help::is_help(&asker.file) || asker.is_image_tab() {
            return None;
        }
        let folder = &asker.folder;
        let Some(idx) = vault.resolve_wiki(&target.target, folder) else {
            return (!crate::share::is_sharing()).then_some(PreviewContent::Missing);
        };
        let m = &vault.memos()[idx];
        if !crate::share::allows(&m.folder) {
            return None;
        }
        let unsaved = self
            .editor_of(vault, idx, cx)
            .map(|e| e.read(cx))
            .filter(|e| e.is_dirty())
            .map(|e| e.body_text().to_owned());
        let (text, found) =
            crate::link_preview::section_of(unsaved.as_deref().unwrap_or(&m.body), &target.heading);
        let title = if target.heading.is_empty() {
            target.target.clone()
        } else {
            format!("{} › {}", target.target, target.heading)
        };
        Some(PreviewContent::Memo {
            title,
            folder: m.folder.clone(),
            path: self.real_path(&m.file).unwrap_or_default(),
            text,
            found,
        })
    }

    /// [[メモ名# の補完: リンク先のメモの見出し（本文の順）。見つからないか、見せてよいメモでなければ空
    /// （隠したフォルダ `hidden` のメモと、共有の範囲の外のメモ。wikilink.js 150 行）。
    /// フォルダを隠す・再表示するときは、choices.rs の rebuild_shown が作り直す
    pub(super) fn heading_lister(
        vault: &Rc<Vault>,
        folder: &str,
        hidden: &[String],
    ) -> crate::editor::HeadingSource {
        let (vault, folder, hidden) = (vault.clone(), folder.to_owned(), hidden.to_vec());
        Rc::new(move |target: &str| {
            // 共有の範囲は呼ばれたときに見る
            let Some(idx) = vault
                .resolve_wiki(target.trim(), &folder)
                .filter(|&i| crate::share::visible(&vault.memos()[i].folder, &hidden))
            else {
                return Vec::new();
            };
            crate::doc::layout_with(&vault.memos()[idx].body, false)
                .into_iter()
                .filter(|l| matches!(l.kind, crate::doc::LineKind::Heading(_)))
                .filter_map(|l| crate::editor::complete::heading_choice(&l.text).map(str::to_owned))
                .collect()
        })
    }

    /// メモの編集欄（開いたことがあれば、それを使う）
    pub(super) fn editor_for(
        &mut self,
        vault: &Rc<Vault>,
        idx: usize,
        cx: &mut Context<Self>,
    ) -> Entity<Editor> {
        let memo = &vault.memos()[idx];
        if let Some(open) = self.editor_of(vault, idx, cx) {
            return open;
        }
        let init = EditorInit {
            file: memo.file.clone(),
            path: self.real_path(&memo.file).unwrap_or_default(),
            folder: memo.folder.clone(),
            is_new: false,
            body: memo.body.clone(),
            raw_frontmatter: memo.meta.raw.clone(),
            updated_ms: memo.updated_ms,
            readonly: memo.broken,
            link_exists: Self::link_checker(vault, &memo.folder),
            heading_source: Self::heading_lister(vault, &memo.folder, &self.hidden_folders),
            zoom: self.cur_zoom(),
        };
        let editor = cx.new(|cx| Editor::new(init, cx));
        self.register_editor(memo.file.clone(), &editor, cx);
        editor
    }

    /// 作ったばかりのメモの編集欄に、入力の候補・閲覧専用・知らせの受け口を付けて、`file` の名前で覚える
    pub(super) fn register_editor(
        &mut self,
        file: String,
        editor: &Entity<Editor>,
        cx: &mut Context<Self>,
    ) {
        self.watch_scroll(editor, cx);
        let names = self.link_names.clone();
        let tags = self.tag_choices.clone();
        let locked = self.marks.is_locked(&file);
        editor.update(cx, |e, cx| {
            if locked {
                e.set_locked(true, cx);
            }
            e.set_link_names(names);
            e.set_tag_names(tags);
        });
        // 共有モード中に開いたメモも、閲覧専用にする
        self.lock_for_share(editor, cx);
        let subscription = cx.subscribe(editor, |this, editor, event: &EditorEvent, cx| {
            this.on_editor_event(editor, event, cx)
        });
        self.editors.insert(
            file,
            OpenEditor {
                editor: editor.clone(),
                _subscription: subscription,
            },
        );
    }

    /// 読み直した後: 開いたことのある編集欄に、ファイルの新しい中身とリンクの先を知らせる。
    /// 外での更新の帯を新しく出したメモ（仮想パス）を返す
    pub(super) fn refresh_editors(
        &mut self,
        vault: &Rc<Vault>,
        read_started: Instant,
        cx: &mut Context<Self>,
    ) -> Vec<String> {
        let _span = crate::jank::span("読み直し: 開いている編集欄に当てる");
        let mut outdated = Vec::new();
        for (file, open) in &self.editors {
            let names = self.link_names.clone();
            let tags = self.tag_choices.clone();
            open.editor.update(cx, |e, _| {
                e.set_link_names(names);
                e.set_tag_names(tags);
            });
            let Some(idx) = vault.find(file) else {
                // フォルダの外のメモは、リンクの先があるかだけを新しい一覧で見直す（中身は loose.rs の on_loose_read）
                if crate::vpath::is_loose(file) {
                    let checker = self.loose_link_checker(&open.editor.read(cx).folder);
                    open.editor.update(cx, |e, _| e.set_link_exists(checker));
                }
                continue;
            };
            let memo = &vault.memos()[idx];
            let checker = Self::link_checker(vault, &memo.folder);
            let headings = Self::heading_lister(vault, &memo.folder, &self.hidden_folders);
            let fresh = open.editor.update(cx, |e, cx| {
                e.set_link_exists(checker);
                e.set_heading_source(headings);
                e.reload_from_disk(
                    &memo.body,
                    memo.meta.raw.clone(),
                    memo.updated_ms,
                    read_started,
                    cx,
                )
            });
            if fresh {
                outdated.push(file.clone());
            }
        }
        outdated
    }

    /// 自動保存の予約。入力が止まってから設定の間隔が過ぎたら保存する。
    /// Electron 版と同じく、新しいメモ・閲覧専用・他のアプリで更新されたメモ（食い違い）は自動では保存しない
    pub(super) fn schedule_auto_save(&mut self, editor: Entity<Editor>, cx: &mut Context<Self>) {
        let Some(delay) = self.auto_save else {
            return;
        };
        let id = editor.entity_id();
        let seq = self.autosave_seq.bump(id);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(delay).await;
            let _ = this.update(cx, |this, cx| {
                if !this.autosave_seq.is_latest(id, seq) {
                    return; // その後にも入力があった
                }
                let e = editor.read(cx);
                // 題を変えている間は自動保存しない（題は手での保存で名前に反映する。Electron 版の autoSave）
                // 外での更新の帯が出ているメモも自動では保存しない（Electron 版の editor.js 321 行）
                if e.is_new
                    || e.is_locked()
                    || !e.body_dirty()
                    || e.title_dirty()
                    || e.outdated().is_some()
                {
                    return;
                }
                // 自動保存として頼む（保存の結果のお知らせで、自動保存だと分かるようにする。頼みに持たせるので、手での保存と重なっても取り違えない）
                editor.update(cx, |e, cx| e.auto_save(cx));
            });
        })
        .detach();
    }

    pub(super) fn on_editor_event(
        &mut self,
        editor: Entity<Editor>,
        event: &EditorEvent,
        cx: &mut Context<Self>,
    ) {
        let file = editor.read(cx).file.clone();
        match event {
            // 編集したら、仮開きのタブを普通のタブにする
            EditorEvent::Changed => {
                self.tabs.pin(&editor);
                // 戻した下書きは、自動では保存しない（保存すると確定する。Electron 版と同じ）
                if !self.restoring_drafts {
                    self.schedule_auto_save(editor.clone(), cx);
                }
                self.schedule_draft_save(cx);
            }
            EditorEvent::Saved => {
                self.rekey_saved_editor(&editor, cx);
                // 本文の保存も、次の読み直しで必ず読む（同じ目盛り・同じ大きさの保存で一覧が古いまま残らないよう。mark_reread）
                let saved = editor.read(cx).file.clone();
                if !saved.is_empty() {
                    self.mark_reread(&saved);
                }
                // 保存したので、下書きから外す
                self.schedule_draft_save(cx);
                let now = chrono_like_now();
                let auto = editor.read(cx).last_save_auto();
                // 保存できたことは紙の右下に出る。お知らせの帯は出さない（本文に重なるので、失敗したときだけにする。2026-12-22）
                set_last_save(&editor, saved_kind(auto), now, cx);
            }
            EditorEvent::Conflict => {
                let auto = editor.read(cx).last_save_auto();
                let msg = tr(
                    "他のアプリで更新されているため保存しませんでした。上書きするときは Ctrl+Shift+S",
                );
                // Electron 版は、手での保存なら確認の窓で止める。自動保存なら帯で知らせるだけ（右下に理由が残る）
                if auto {
                    self.notify(msg.into());
                } else {
                    self.confirm_overwrite(editor.clone(), cx);
                }
                // 右下の「保存できませんでした」の吹き出しに出す理由。自動保存なら Electron 版の editor.js 336 行と同じ文
                let reason = if auto {
                    tr("他のアプリで更新されたため、自動保存していません")
                } else {
                    msg
                };
                set_last_save(
                    &editor,
                    SaveKind::Failed(reason.into()),
                    chrono_like_now(),
                    cx,
                );
            }
            EditorEvent::SaveFailed(e) => {
                let auto = editor.read(cx).last_save_auto();
                // Electron 版は、手での保存の失敗は閉じるまで残す（alert）。自動保存の失敗は数秒で消える
                if auto {
                    self.notify(e.clone());
                } else {
                    self.notify_error(e.clone());
                }
                // 「保存しましたが、前の版を履歴に残せませんでした」のように、本文は保存できたときもこのお知らせが来る。
                //   本文が保存済みになっていれば、帯には保存できたと出す（理由はお知らせに出している）
                let kind = if editor.read(cx).is_dirty() || editor.read(cx).is_new {
                    SaveKind::Failed(e.clone())
                } else {
                    saved_kind(auto)
                };
                set_last_save(&editor, kind, chrono_like_now(), cx);
            }
            // 保存の帯は「保存しました」のまま（本文は保存できている）。前の版を残せなかったことは、閉じるまで残す
            EditorEvent::HistoryFailed(e) => self.notify_error(e.clone()),
            // 裏で書いていた保存が終わった。書き終えるのを待っていた操作（タブを閉じる・名前の変更など）を続ける（write_wait.rs）
            EditorEvent::WriteSettled => self.fire_idle(&file),
            // 書いている間に捨てた読み直しを、もう一度（ほかのアプリの書き換えを取りこぼさない）
            EditorEvent::RereadDisk => self.start_loading(cx),
            EditorEvent::OpenSpan(kind) => self.on_span_click(kind.clone(), cx),
            EditorEvent::WantPreview { target, seq } => {
                let content = self.preview_content(&editor, target, cx);
                editor.update(cx, |e, cx| {
                    e.show_preview_content(*seq, target, content, cx)
                });
            }
            EditorEvent::Notice(n) => self.notify(n.clone()),
            EditorEvent::Jumped { from, to } => {
                let at = |pos: usize| Loc {
                    file: file.clone(),
                    pos,
                };
                self.record_jump(at(*from), Some(&at(*to)), cx);
            }
            EditorEvent::RememberUi => self.save_ui(cx),
            EditorEvent::LockedInput => self.on_locked_input(&editor),
            EditorEvent::OpenDocs(paths) => self.open_docs(paths.clone(), String::new(), cx),
            EditorEvent::ImageFileAct(act) => self.run_image_file_act(&file, *act, cx),
        }
        cx.notify();
    }

    /// Ctrl+N: 新しいメモを開く。保存先は設定の「保存先」のフォルダ（未設定・消えていれば、選択中のフォルダ。
    /// それも無ければ最初のルート）。ファイルは最初の保存で作り、名前は設定の「初期タイトル」か、本文の 1 行目から決める
    /// 新しいメモを置くフォルダ（設定の保存先・選択中のフォルダ・最初のフォルダの順。focus_folder.rs）。
    /// フォルダを 1 つも開いていなければ、開くかを聞いて None（editor.js 130 行の askOpenRoot）
    pub(super) fn new_memo_folder(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<String> {
        let setting = crate::prefs::new_memo_folder();
        let exists = setting
            .as_deref()
            .is_some_and(|f| self.real_path(f).is_some_and(|p| p.is_dir()));
        let folder = crate::focus_folder::new_memo_folder(
            setting.as_deref(),
            exists,
            &self.focus_folder,
            self.roots.first().map(|r| r.name.as_str()),
        );
        if folder.is_none() {
            self.ask_open_root(window, cx);
        }
        folder
    }

    pub(super) fn new_memo(&mut self, _: &NewMemo, window: &mut Window, cx: &mut Context<Self>) {
        let Some(folder) = self.new_memo_folder(window, cx) else {
            return;
        };
        self.new_memo_at(folder, window, cx);
    }

    /// 本文のスクロールで、アプリを描き直す。紙の頭（題とタグの欄）は本文と一緒に流れるので、1 行目が見えている間と
    /// 見えなくなった時に（editor/page_head.rs）。状態の帯の本文の位置（先頭・末尾・%）も、ブロックの形で帯のときは描き直す
    fn watch_scroll(&self, editor: &Entity<Editor>, cx: &mut Context<Self>) {
        let app = cx.weak_entity();
        let was_top = std::cell::Cell::new(true);
        editor
            .read(cx)
            .list_state()
            .set_scroll_handler(move |ev, _, cx| {
                let top = ev.visible_range.start == 0;
                let was = was_top.replace(top);
                if top || was {
                    let _ = app.update(cx, |_, cx| cx.notify());
                }
            });
    }

    /// `folder`（仮想パス）に新しいメモを開く（名前は保存のときに決める）。
    /// Ctrl+N と、フォルダ・サイドバーの空き所の右クリックの「新規メモを追加」
    pub(super) fn new_memo_at(
        &mut self,
        folder: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(editor) = self.create_new_editor(folder, cx) else {
            cx.notify();
            return;
        };
        // 設定の「初期タイトル」（日付・日時）。同じ名前があれば、保存のときに「名前 (2)」にする
        let title =
            crate::clock::now().and_then(|t| t.memo_title(&crate::prefs::new_memo_title_kind()));
        if let Some(title) = title {
            editor.update(cx, |e, cx| {
                e.set_title_text(&title, cx);
                e.set_preset_title(title);
            });
        }
        window.focus(&editor.focus_handle(cx));
        self.tabs.open(editor.clone(), false);
        self.doc = Some(OpenDoc {
            memo: None,
            editor,
            backlinks: Vec::new(),
            links: Vec::new(),
        });
        cx.notify();
    }

    /// 新しいメモの編集欄を作る（ファイルは最初の保存で作る）。フォルダの場所が分からなければ None（お知らせを出す）
    pub(super) fn create_new_editor(
        &mut self,
        folder: String,
        cx: &mut Context<Self>,
    ) -> Option<Entity<Editor>> {
        let Some(dir) = self.real_path(&folder) else {
            self.notify(tf!("フォルダの場所が分かりません: {path}", path = folder));
            return None;
        };
        self.new_count += 1;
        let key = format!("（新規 {}）", self.new_count);
        let heading_source: crate::editor::HeadingSource = match &self.vault {
            Some(v) => Self::heading_lister(v, &folder, &self.hidden_folders),
            None => Rc::new(|_: &str| Vec::new()),
        };
        let link_exists = match &self.vault {
            Some(v) => Self::link_checker(v, &folder),
            None => Rc::new(|_: &str| false),
        };
        let init = EditorInit {
            file: String::new(),
            // 仮の名前（保存のときに、本文の 1 行目から決め直す）
            path: dir.join("無題.md"),
            folder,
            is_new: true,
            body: String::new(),
            raw_frontmatter: None,
            updated_ms: 0.0,
            readonly: false,
            link_exists,
            heading_source,
            zoom: self.cur_zoom(),
        };
        let editor = cx.new(|cx| Editor::new(init, cx));
        self.watch_scroll(&editor, cx);
        let names = self.link_names.clone();
        let tags = self.tag_choices.clone();
        editor.update(cx, |e, _| {
            e.set_link_names(names);
            e.set_tag_names(tags);
        });
        let subscription = cx.subscribe(&editor, |this, editor, event: &EditorEvent, cx| {
            this.on_editor_event(editor, event, cx)
        });
        self.editors.insert(
            key,
            OpenEditor {
                editor: editor.clone(),
                _subscription: subscription,
            },
        );
        Some(editor)
    }

    /// 新しいメモを保存したら、編集欄を新しいファイル名で覚え直す（次の読み直しで一覧に出て、開き直せるように）
    pub(super) fn rekey_saved_editor(&mut self, editor: &Entity<Editor>, cx: &App) {
        let _span = crate::jank::span("保存した編集欄の名前を付け替える");
        let file = editor.read(cx).file.clone();
        if file.is_empty() {
            return;
        }
        if self.editors.get(&file).is_some_and(|o| &o.editor == editor) {
            return;
        }
        // 同じ名前（大文字・小文字は区別しない）で覚えているのは、外で消されたメモの、未保存の変更があるタブ（新しいメモを
        // 保存できたのは、その名前のファイルが無かったから）。そちらを別の名前に付け替え、新しいメモを一覧から開けるようにする。
        // 前は新しいメモが「（新規 n）」の名前のまま残り、一覧から開くと消された方が出た（Electron 版はメモごとの id で持つ）
        let lower = file.to_lowercase();
        let gone: Vec<String> = self
            .editors
            .iter()
            .filter(|(k, o)| &o.editor != editor && k.to_lowercase() == lower)
            .map(|(k, _)| k.clone())
            .collect();
        for key in gone {
            self.set_editor_aside(&key);
        }
        let old_key = self
            .editors
            .iter()
            .find(|(_, e)| &e.editor == editor)
            .map(|(k, _)| k.clone());
        if let Some(open) = old_key.and_then(|k| self.editors.remove(&k)) {
            self.editors.insert(file, open);
        }
    }

    /// メモのステータスを変える。ファイルの frontmatter の status の行だけを書き換える
    /// （Electron 版と同じく、本文の未保存の変更には触れない。ファイルの本文はそのまま書く）。書くのは保存の列で、書く時の
    /// ディスクの frontmatter に当てる（write_frontmatter）
    pub(super) fn set_status(
        &mut self,
        idx: usize,
        status: Option<Status>,
        cx: &mut Context<Self>,
    ) {
        let Some(memo) = self.vault.as_ref().and_then(|v| v.memos().get(idx)) else {
            return;
        };
        let done = match status {
            Some(s) => tf!(
                "「{title}」のステータスを「{status}」にしました",
                title = memo.title,
                status = s.display()
            ),
            None => tf!("「{title}」のステータスを外しました", title = memo.title),
        };
        let key = status.map(Status::key);
        let change: FmChange =
            std::sync::Arc::new(move |now| Ok(jade_core::frontmatter::with_status(now, key)));
        self.write_frontmatter(idx, change, done, tr("ステータス"), true, true, cx);
    }

    /// メモの frontmatter の tags に書いてあるタグ（`tags`・`tag`。本文の #タグ は含めない）
    pub(super) fn meta_tags_of(&self, idx: usize) -> Vec<String> {
        let Some(m) = self.vault.as_ref().and_then(|v| v.memos().get(idx)) else {
            return Vec::new();
        };
        m.meta
            .get("tags")
            .or(m.meta.get("tag"))
            .map(jade_core::tags::meta_tags)
            .unwrap_or_default()
    }

    /// タイトルの下のタグ欄: frontmatter の tags を `tags` にして、ファイルへ書く（Electron 版の saveTags と同じ）
    pub(super) fn set_meta_tags(&mut self, idx: usize, tags: Vec<String>, cx: &mut Context<Self>) {
        let change: FmChange =
            std::sync::Arc::new(move |now| Ok(jade_core::frontmatter::with_tags(now, &tags)));
        self.write_frontmatter(
            idx,
            change,
            tr("タグを保存しました").into(),
            tr("タグ"),
            false,
            true,
            cx,
        );
    }

    /// 一覧の読み直しが追いついていない（このアプリが書いた・保存した）メモの、ディスクの今の中身（仮想パス → 中身）。
    /// タグの名前の変更・リンクの書き換えの計画は、これを一覧の中身の代わりに使う（R86。meta_fresh と同じ考え方）。
    /// 読むのは、このアプリが frontmatter を書いたメモと、編集欄のあるメモだけ
    pub(super) fn fresh_memos(&self, cx: &App) -> HashMap<String, jade_core::save::OnDisk> {
        let Some(vault) = &self.vault else {
            return HashMap::new();
        };
        let files: HashSet<&String> = self
            .meta_written
            .keys()
            .chain(self.editors.keys())
            .collect();
        files
            .into_iter()
            .filter_map(|f| {
                let memo = &vault.memos()[vault.find(f)?];
                Some((memo.file.clone(), self.fresh_on_disk(memo, cx)?))
            })
            .collect()
    }

    /// `memo` が、一覧の読み直しが追いついていないメモなら、ディスクの今の中身（meta_fresh・fresh_memos の中身）
    fn fresh_on_disk(&self, memo: &jade_core::Memo, cx: &App) -> Option<jade_core::save::OnDisk> {
        let written = self.meta_written.get(&memo.file).map(|w| w.0);
        let editor_base = self
            .editors
            .get(&memo.file)
            .and_then(|o| o.editor.read(cx).base_updated_ms());
        // このアプリが書いたことも、編集欄も無いメモは、ディスクを読まない（画面のスレッドで読むので）
        if written.is_none() && editor_base.is_none() {
            return None;
        }
        let path = self.real_path(&memo.file)?;
        // 先に更新日時だけを見る。このアプリの書いた時とも編集欄の基準とも違えば、中身は使わないので読まない
        let ms = jade_core::save::disk_updated_ms(&path).ok()?;
        let same = |x: f64| (x - ms).abs() <= 1.0;
        if !written.is_some_and(same) && !editor_base.is_some_and(same) {
            return None;
        }
        let d = jade_core::save::read_on_disk(&path).ok()?;
        disk_is_fresher(
            (memo.updated_ms, memo.meta.raw.as_deref(), &memo.body),
            (d.updated_ms, d.raw.as_deref(), &d.body),
            written,
            editor_base,
        )
        .then_some(d)
    }

    /// このアプリが `file` を書いた（ステータス・タグ・タグの名前の変更・リンクの書き換え・元に戻す）。書いた後の更新日時を
    /// 覚え、一覧の読み直しが追いつくまで、次の変更はディスクの中身から作る（meta_fresh・fresh_memos。R86）。
    /// 書いた後に始めた読み直しが終われば捨てる（busy.rs の reload_done）
    pub(super) fn note_written(&mut self, file: String, updated_ms: f64) {
        self.mark_reread(&file);
        self.meta_written.insert(file, (updated_ms, self.load_seq));
    }

    /// このアプリが `file` を書いた: 次の読み直しで必ず読む（目盛りの粗いドライブで、同じ目盛りの中で同じ大きさに書くと、
    /// 更新日時も大きさも前と同じで、読み直しがキャッシュの古いメモを使い、一覧が古いまま残るため。loading.rs の mark_written_stale）。
    /// 今の覚えにも印を付け、終わるときに控えを書き出す（読み直しの前に終わっても、次の起動の 2 段目で読み直す。scan_cache.rs）
    pub(super) fn mark_reread(&mut self, file: &str) {
        for cache in &mut self.caches {
            cache.mark_stale(file);
        }
        self.reread_files.insert(file.to_owned());
    }

    /// メモがタイトルの下の札（ステータス・タグ）で書き換えられないなら、その理由
    pub(super) fn meta_locked_reason(&self, idx: usize, cx: &App) -> Option<&'static str> {
        let memo = self.vault.as_ref()?.memos().get(idx)?;
        if memo.broken {
            return Some(tr("UTF-8 として読めない部分があるため変えられません"));
        }
        // 共有モード中は、本文を編集できる設定でもタイトル・タグは変えさせない（Electron 版 lock.js の isMetaLocked）
        if crate::share::is_sharing() {
            return Some(tr(
                "共有モード中は変えられません（F5 で共有モードを終了します）",
            ));
        }
        // 閲覧専用のタブのメモは変えない（Electron 版と同じ）
        let locked = self.marks.is_locked(&memo.file)
            || self
                .editors
                .get(&memo.file)
                .is_some_and(|e| e.editor.read(cx).is_locked());
        locked.then_some(tr(
            "閲覧専用のタブのメモは変えられません（Ctrl+Shift+E で解除）",
        ))
    }

    /// frontmatter を `change` で変えて、ファイルへ書くのを頼む。本文はファイルの本文のまま書く（Electron 版と同じく、本文の未保存の
    /// 変更には触れない）。書くのは保存の列で、書く時にディスクの今の中身を読み、その frontmatter に `change` を当てる
    /// （頼んだ時の一覧の値を元にすると、並んで待つ間の保存・名前の変更の後に、古い本文・古い道で書いていた。レビューの重要 2）。
    /// `what` は知らせに使う項目の名前。`preview` なら、開いている編集欄の frontmatter にもすぐ当てる（後に頼んだ保存が、変える前の
    /// frontmatter で書かないように）。書けたら `done` を知らせ、`undoable` なら「元に戻す」を出す
    #[allow(clippy::too_many_arguments)]
    pub(super) fn write_frontmatter(
        &mut self,
        idx: usize,
        change: FmChange,
        done: String,
        what: &'static str,
        undoable: bool,
        preview: bool,
        cx: &mut Context<Self>,
    ) {
        if let Some(reason) = self.meta_locked_reason(idx, cx) {
            self.notify(reason.into());
            cx.notify();
            return;
        }
        let Some(file) = self
            .vault
            .as_ref()
            .and_then(|v| v.memos().get(idx))
            .map(|m| m.file.clone())
        else {
            return;
        };
        let Some(path) = self.real_path(&file) else {
            return;
        };
        // 書き終えるまで、同じメモの保存を始めない（この書き込みで基準の更新日時が変わる。終わってから新しい基準で書く）
        let editor = self.editors.get(&file).map(|o| o.editor.clone());
        let mut shown_before = None;
        if let Some(editor) = &editor {
            let now = editor.read(cx).raw_frontmatter().map(str::to_owned);
            if preview && let Ok(raw) = change(now.as_deref()) {
                editor.update(cx, |e, cx| e.set_raw_frontmatter(raw, cx));
                shown_before = Some(now);
            }
            editor.update(cx, |e, _| e.hold_saves());
        }
        self.meta_writing.insert(file.clone());
        // 頼んだ時に画面が当て終えていた移動の番号（書く時に、それより後に済んだ移動を当てて今の道を引く）
        let since = crate::save_queue::applied();
        // 止めた編集欄そのもの（書き終えたときに、名前で引き直さない。待つ間に名前の変更・移動で付け替わっても、止めた編集欄を放す）
        let held = editor.clone();
        let job_change = change.clone();
        let written = crate::save_queue::write(move || -> Result<FmWritten, FmError> {
            let path = crate::save_queue::resolve(&path, since).ok_or_else(|| {
                FmError::Save(jade_core::save::SaveError::Io(
                    jade_core::save::missing_text().to_owned(),
                ))
            })?;
            let disk = jade_core::save::read_on_disk(&path).map_err(FmError::Save)?;
            let after = job_change(disk.raw.as_deref()).map_err(FmError::Refused)?;
            let (saved, kept) = crate::history_move::save_memo(
                &path,
                after.as_deref(),
                &disk.body,
                Some(disk.updated_ms),
                false,
                false,
            )
            .map_err(FmError::Save)?;
            Ok(FmWritten {
                saved,
                kept,
                before: disk.raw,
                after,
                read_ms: disk.updated_ms,
            })
        });
        cx.spawn(async move |this, cx| {
            let r = written.await.unwrap_or_else(|_| {
                Err(FmError::Save(jade_core::save::SaveError::Io(
                    crate::save_queue::gone_text().to_owned(),
                )))
            });
            let _ = this.update(cx, |this, cx| {
                this.finish_frontmatter(file, held, r, shown_before, done, what, undoable, cx)
            });
        })
        .detach();
    }

    /// ステータス・タグを書き終えた（画面のスレッドで）。一覧・編集欄に当て、止めていた保存と、待っていた操作を続ける
    #[allow(clippy::too_many_arguments)]
    fn finish_frontmatter(
        &mut self,
        file: String,
        held: Option<Entity<Editor>>,
        written: Result<FmWritten, FmError>,
        shown_before: Option<Option<String>>,
        done: String,
        what: &'static str,
        undoable: bool,
        cx: &mut Context<Self>,
    ) {
        let _span = crate::jank::span("ステータス・タグを書き終えた");
        self.meta_writing.remove(&file);
        // 書く前に止めた編集欄（名前で引き直さない）
        let editor = held;
        match written {
            Ok(w) => {
                // 前の版を残せなかったら知らせる（errors.log には history_move が残す）
                if let Some(kept) = w.kept {
                    cx.spawn(async move |this, cx| {
                        if let Ok(Err(e)) = kept.await {
                            let _ = this.update(cx, |this, cx| {
                                this.notify_error(tf!(
                                    "{what}を保存しましたが、前の版を履歴に残せませんでした: {e}",
                                    what = what,
                                    e = e
                                ));
                                cx.notify();
                            });
                        }
                    })
                    .detach();
                }
                // 一覧の読み直しの前に続けて変えたとき、これを元にする（meta_fresh）
                self.note_written(file.clone(), w.saved.updated_ms);
                if let Some(editor) = &editor {
                    editor.update(cx, |e, _| {
                        e.apply_frontmatter(w.after.clone(), w.read_ms, w.saved.updated_ms)
                    });
                }
                // 画面下の「元に戻す」で、書いた前と後の frontmatter ごと戻せるようにする（Electron 版と同じ）
                if undoable {
                    let undo = super::undo::Undo::Frontmatter {
                        file: file.clone(),
                        before: w.before,
                        after: w.after,
                        what,
                    };
                    self.set_undo(done, undo);
                } else {
                    self.notify(done);
                }
                // すぐに一覧・欄に反映する（監視による読み直しを待たない）
                self.start_loading(cx);
            }
            Err(e) => {
                // 書けなかった: 編集欄に先に当てた frontmatter を戻す（書いていない値を、後の保存で書かないように）
                if let (Some(editor), Some(before)) = (&editor, shown_before) {
                    editor.update(cx, |e, cx| e.set_raw_frontmatter(before, cx));
                }
                match e {
                    // 元に戻すの「その後に変えられている」など、書かずに断った
                    FmError::Refused(msg) => self.notify(msg),
                    // Electron 版はここで alert を出す（閉じるまで残す）。文は statusedit.js 38 行・tagfield.js 74 行と同じ
                    FmError::Save(jade_core::save::SaveError::Conflict) => self.notify_error(tf!(
                        "このメモのファイルは、他のアプリで更新されています。読み直してから、{what}を変えてください。",
                        what = what
                    )),
                    // statusedit.js 40 行・tagfield.js 76 行と同じ
                    FmError::Save(e) => self.notify_error(tf!("{what}を保存できませんでした。\n{e}", what = what, e = e)),
                }
            }
        }
        // 止めていた保存を、新しい基準で続ける（apply_frontmatter の後に）。待っていた操作も続ける
        if let Some(editor) = editor {
            editor.update(cx, |e, cx| e.release_saves(cx));
        }
        self.fire_idle(&file);
        cx.notify();
    }

    /// 本文の [[リンク]]・#タグ がクリックされた
    pub(super) fn on_span_click(&mut self, kind: SpanKind, cx: &mut Context<Self>) {
        match kind {
            SpanKind::Wiki(target) => self.follow_wiki(&target, cx),
            SpanKind::Tag(tag) => self.search_tag(&tag, cx),
            SpanKind::Url(url) => self.open_url(&url, cx),
        }
    }

    /// `[[名前]]` の先のメモが無いとき: `folder` に空のメモを作り、読み直した後に開く
    pub(super) fn create_linked_memo(&mut self, folder: &str, name: &str, cx: &mut Context<Self>) {
        // 共有モード中は作らない（閲覧専用の設定でもファイルができてしまうため。Electron 版 wiki.js 33 行）
        if let Some(why) = crate::share::link_create_blocked() {
            self.notify(why.into());
            cx.notify();
            return;
        }
        // フォルダの外には、ファイルを勝手に作らない（一覧に出ず、作ったことに気づけない）
        if crate::vpath::is_loose(folder) {
            self.notify(tf!(
                "メモ「{name}」が見つかりません（フォルダの外のメモからは、新しいメモを作りません）",
                name = name
            ));
            cx.notify();
            return;
        }
        if let Some(e) = jade_core::save::memo_name_error(name) {
            self.notify(tf!(
                "この名前ではメモを作れません: {name}（{e}）",
                name = name,
                e = e
            ));
            cx.notify();
            return;
        }
        let Some(dir) = self.real_path(folder) else {
            self.notify(tf!("フォルダの場所が分かりません: {path}", path = folder));
            cx.notify();
            return;
        };
        let path = dir.join(format!("{name}.md"));
        // 既にある名前（大文字・小文字だけ違うなど）は上書きしない
        let created = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path);
        match created {
            Ok(_) => {
                self.pending_open = Some(format!("{folder}/{name}.md"));
                self.start_loading(cx);
                self.notify(created_text(name));
            }
            // Electron 版は alert なので、閉じるまで残す
            Err(e) => self.notify_error(create_failed_text(&e.to_string())),
        }
        cx.notify();
    }

    pub(super) fn follow_wiki(&mut self, target: &WikiTarget, cx: &mut Context<Self>) {
        let Some(doc) = &self.doc else {
            return;
        };
        let folder = doc.editor.read(cx).folder.clone();
        let found = self
            .vault
            .as_ref()
            .and_then(|v| v.resolve_wiki(&target.target, &folder));
        match found {
            Some(idx) => {
                let jump = if target.heading.is_empty() {
                    Jump::Top
                } else {
                    Jump::Heading(target.heading.clone())
                };
                self.open_memo(idx, jump, cx);
                self.reveal_opened(idx, cx);
                // リンク先の本文へフォーカスを移す（Electron 版の gotoMemo と同じ）
                self.focus_doc = true;
            }
            None => {
                // 無いメモは、開いているメモと同じフォルダに作って開く（Electron 版と同じ）
                let name = target.target.rsplit('/').next().unwrap_or("");
                let name = jade_core::links::title_of(name).to_owned();
                self.create_linked_memo(&folder, &name, cx);
            }
        }
    }

    /// リンクを開く（Electron 版の openHref と同じ）。
    /// - http・https・mailto は既定のブラウザ・メールで開く
    /// - ほかのメモへのリンク（`other.md#見出し`）は、そのメモを開く
    /// - ファイルは既定のアプリで開く。プログラム（.exe・.bat など）は、共有フォルダのメモに仕込まれたリンクから
    ///   実行されないよう、開かずに入っているフォルダを開くだけにする
    pub(super) fn open_url(&mut self, url: &str, cx: &mut Context<Self>) {
        use crate::href::Href;
        let text = match crate::href::classify(url) {
            Href::Web(u) => {
                // E2E のときは開かずに記録する（e2e_outside.rs）
                if !crate::e2e_outside::opened("url", &u) {
                    cx.open_url(&u);
                }
                None
            }
            Href::Memo { path, heading } => return self.open_memo_href(&path, heading, cx),
            Href::File(p) if !p.exists() => Some(tf!("見つかりません: {path}", path = p.display())),
            Href::File(p) if p.is_file() && crate::href::is_runnable(&p) => {
                cx.reveal_path(&p);
                Some(tr("プログラムのファイルは開かず、入っているフォルダを開きました").into())
            }
            Href::File(p) => {
                self.open_in_default_app(p, cx);
                None
            }
            Href::Unknown => Some(tf!("開けないリンクです: {url}", url = url)),
        };
        // 開けたときも、出ていたお知らせは閉じない（Electron 版の links.js の openHref と同じ）
        if let Some(t) = text {
            self.notify(t);
        }
        cx.notify();
    }

    /// ほかのメモへのリンク（開いているメモのフォルダからの相対パス）の先を開く
    fn open_memo_href(&mut self, rel: &str, heading: String, cx: &mut Context<Self>) {
        let Some(doc) = &self.doc else {
            return;
        };
        let folder = doc.editor.read(cx).folder.clone();
        // フォルダの外のメモからは、隣の .md を同じように外のまま開く
        if let Some(path) = crate::vpath::loose_path(&folder) {
            match loose::beside(&path, rel) {
                Some(path) => self.open_docs(vec![path], heading, cx),
                None => {
                    self.notify(tf!("開けないリンクです: {url}", url = rel));
                    cx.notify();
                }
            }
            return;
        }
        let Some(vault) = &self.vault else {
            return;
        };
        let idx = crate::href::join_virtual(&folder, rel).and_then(|file| vault.find(&file));
        match idx {
            Some(idx) => {
                let jump = if heading.is_empty() {
                    Jump::Top
                } else {
                    Jump::Heading(heading)
                };
                self.open_memo(idx, jump, cx);
                self.reveal_opened(idx, cx);
                self.focus_doc = true;
            }
            None => {
                self.notify(tf!("リンク先のメモが見つかりません: {rel}", rel = rel));
                cx.notify();
            }
        }
    }

    /// サイドバーを閉じていれば開き、開いたことを覚える
    fn open_sidebar(&mut self, cx: &mut Context<Self>) {
        if !self.show_sidebar {
            self.show_sidebar = true;
            self.save_ui(cx);
        }
        // 狭い窓の分割で畳んでいる間も、見せる
        self.reveal_sidebar();
    }

    pub(super) fn search_tag(&mut self, tag: &str, cx: &mut Context<Self>) {
        let q = if tag.contains(char::is_whitespace) {
            format!("tag:\"{tag}\"")
        } else {
            format!("tag:{tag}")
        };
        // サイドバーを閉じていれば開く（Electron 版の searchByTag）
        self.open_sidebar(cx);
        self.filter_by_row(super::side_list::FilterRow::Tag(tag.to_owned()), q, cx);
    }

    pub(super) fn focus_search(
        &mut self,
        _: &FocusSearch,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // サイドバーを閉じていれば開き、検索欄の文字を選ぶ（Electron 版の focusSearch）
        self.open_sidebar(cx);
        self.search
            .update(cx, |input, cx| input.select_all_text(cx));
        self.focus_search_input(window, cx);
        cx.notify();
    }

    pub(super) fn select_next(&mut self, _: &SelectNext, _: &mut Window, cx: &mut Context<Self>) {
        if !self.move_quick(1, cx) {
            self.move_cursor(1, cx);
        }
    }

    pub(super) fn select_prev(&mut self, _: &SelectPrev, _: &mut Window, cx: &mut Context<Self>) {
        if !self.move_quick(-1, cx) {
            self.move_cursor(-1, cx);
        }
    }
}

fn saved_kind(auto: bool) -> SaveKind {
    if auto {
        SaveKind::Auto
    } else {
        SaveKind::Saved
    }
}

/// 編集欄に、最後の保存の結果を書く（本文の下の帯に出す）
fn set_last_save(editor: &Entity<Editor>, kind: SaveKind, at: String, cx: &mut Context<JadeApp>) {
    editor.update(cx, |e, cx| {
        e.last_save = Some(LastSave { kind, at });
        cx.notify();
    });
}

/// 情報パネルのバックリンクの行（リンク元が見せてよいメモのものだけ。choices::visible_backlinks）
pub(super) fn backlink_rows(vault: &Vault, idx: usize, hidden: &[String]) -> Vec<BacklinkRow> {
    let mut rows = Vec::new();
    for b in choices::visible_backlinks(vault, idx, hidden) {
        let src = &vault.memos()[b.source];
        for &line_start in &b.line_starts {
            rows.push(BacklinkRow {
                source: MemoRef::of(vault, b.source).expect("バックリンクは今の Vault の番号"),
                title: src.title.clone(),
                snippet: snippet(&src.body, line_start),
                line_start,
            });
        }
    }
    rows
}

/// 次の変更を、一覧（`vault`: 更新日時, frontmatter）ではなくディスク（`disk`）の中身から作るか（meta_fresh）。
/// `written` はこのアプリが frontmatter を書いたときの更新日時、`editor_base` は開いている編集欄の基準
fn disk_is_fresher(
    vault: (f64, Option<&str>, &str),
    disk: (f64, Option<&str>, &str),
    written: Option<f64>,
    editor_base: Option<f64>,
) -> bool {
    // 1 ms 以内は同じと見なす（save.rs の食い違いの判定と同じ）
    let same = |ms: f64| (ms - disk.0).abs() <= 1.0;
    // ディスクの今の中身が、このアプリが書いた（保存した）ものか。ほかのアプリが書き換えたなら、一覧の基準で書き、食い違いとして断る
    let ours = written.is_some_and(same) || editor_base.is_some_and(same);
    // 更新日時だけで「一覧が追いついた」と決めない。目盛りの粗いドライブ（FAT・exFAT は 2 秒）では、一覧が読んだ時と
    //   書いた時の更新日時が同じになることがある。frontmatter まで同じときだけ、一覧のままでよい
    //   本文も見る（タグの名前の変更・リンクの書き換えは本文を書き換えるので、同じ目盛りの中で保存した本文を消さないため。R86）
    ours && !(same(vault.0) && vault.1 == disk.1 && vault.2 == disk.2)
}

/// メモのファイルを作れなかったときの知らせ（editor.js 162 行）
fn create_failed_text(e: &str) -> String {
    tf!("メモを作成できませんでした。\n{e}", e = e)
}

/// リンク先のメモを作ったときの知らせ（wiki.js 37 行）
fn created_text(name: &str) -> String {
    tf!("「{name}」を作成しました", name = name)
}

/// 手での保存が食い違った（開いた後に他のアプリで更新されていた）ときの確認の文とボタン。最後のボタンが取り消し
/// 手での保存が食い違った（開いた後に他のアプリで更新されていた）ときの確認の文とボタン（editor.js 172〜176・216 行）。
/// 最後のボタンが取り消しで、危ない側（上書き）を既定にしないため `ask` には danger で渡す
fn conflict_question() -> (&'static str, [&'static str; 2]) {
    (
        tr(
            "このメモのファイルは、開いた後に、他のアプリで更新されています。\n上書き保存すると、他のアプリでの変更は失われます。\n\n上書きしますか？（キャンセルすると保存をやめます。編集内容はそのまま残ります）",
        ),
        [tr("上書きする"), tr("キャンセル")],
    )
}

impl JadeApp {
    /// 手での保存の食い違いを確かめ、「上書きする」なら上書きして保存する（Electron 版の saveMemo の isConflict の枝）。
    /// 知らせ（on_editor_event）は窓を持たないので、終わってから本体の窓で確認を出す
    fn confirm_overwrite(&mut self, editor: Entity<Editor>, cx: &mut Context<Self>) {
        let Some(handle) = cx
            .windows()
            .into_iter()
            .find_map(|w| w.downcast::<JadeApp>())
        else {
            return;
        };
        cx.defer(move |cx| {
            let _ = handle.update(cx, |this, window, cx| {
                let (msg, buttons) = conflict_question();
                let answer = this.ask(msg, &buttons, true, window, cx);
                cx.spawn(async move |_, cx| {
                    if let Ok(0) = answer.await {
                        let _ = editor.update(cx, |e, cx| e.save_overwrite(cx));
                    }
                })
                .detach();
            });
        });
    }
}

/// 仮想パス（`ルート名/…`）の実際のファイル（`roots` は開いているルート）
fn real_path_in(roots: &[crate::roots::Root], file: &str) -> Option<PathBuf> {
    let mut parts = file.split('/');
    // ルートの名前は 1 回だけ取り出してから比べる（find の中で取り出すと、ルートを 1 つ比べるたびに区切りを使い、
    // 2 つ目以降のルートのメモが見つからなかった）
    let name = parts.next()?;
    let root = roots.iter().find(|r| r.name == name)?;
    let mut path = root.dir.clone();
    for p in parts {
        // 仮想パスは走査で作ったものだが、念のためルートの外を指すものは受け付けない
        if p.is_empty() || p == "." || p == ".." {
            return None;
        }
        path.push(p);
    }
    Some(path)
}

#[cfg(test)]
mod tests {
    use super::AutoSaveSeqs;
    use super::real_path_in;

    /// 一覧が追いついていない（直前にこのアプリが書いた）ときだけ、次の変更をディスクから作る
    #[test]
    fn disk_is_fresher_after_own_write() {
        use super::disk_is_fresher;
        let (old, new) = (Some("status: active"), Some("status: done"));
        // NTFS: 書いた後は更新日時が進むので、一覧より新しい
        assert!(disk_is_fresher(
            (1000., old, "本文"),
            (5000., new, "本文"),
            Some(5000.),
            None
        ));
        // 開いている編集欄で保存した（編集欄の基準がディスクと同じ）
        assert!(disk_is_fresher(
            (1000., old, "本文"),
            (5000., new, "本文"),
            None,
            Some(5000.)
        ));
        // ほかのアプリが書き換えた（このアプリの書いた時とも、編集欄の基準とも違う）: 一覧の基準で書き、食い違いとして断る
        assert!(!disk_is_fresher(
            (1000., old, "本文"),
            (5000., new, "本文"),
            Some(3000.),
            Some(1000.)
        ));
        // 一覧が追いついていて、frontmatter も同じ
        assert!(!disk_is_fresher(
            (5000., new, "本文"),
            (5000., new, "本文"),
            Some(5000.),
            None
        ));
        // 更新日時の細かさが粗いドライブ（FAT・exFAT は 2 秒）: 一覧が読んだ時と、このアプリが書いた時が同じ目盛りに入り、
        //   更新日時が同じになる。一覧の frontmatter は古いので、ディスクを元にする（一覧から作ると直前の変更を消す）
        assert!(disk_is_fresher(
            (4000., old, "本文"),
            (4000., new, "本文"),
            Some(4000.),
            None
        ));
        assert!(disk_is_fresher(
            (4000., old, "本文"),
            (4000., new, "本文"),
            None,
            Some(4000.)
        ));
        // 同じ目盛りの中で本文を保存した（frontmatter は同じで、本文だけ一覧より新しい）: タグの名前の変更・リンクの
        //   書き換えは本文を書き換えるので、一覧の本文から作ると保存した本文を消す（R86）
        assert!(disk_is_fresher(
            (4000., new, "本文"),
            (4000., new, "保存した本文"),
            None,
            Some(4000.)
        ));
    }

    /// 2 つ目以降のルートのメモも、実際のファイルの場所が分かる（分からないと、題が空になり、保存できない）
    #[test]
    fn real_path_finds_memos_in_every_root() {
        use crate::roots::Root;
        use std::path::PathBuf;
        let roots = [
            Root {
                name: "R1".into(),
                dir: PathBuf::from(r"C:\v1"),
            },
            Root {
                name: "R2".into(),
                dir: PathBuf::from(r"C:\v2"),
            },
            Root {
                name: "R3".into(),
                dir: PathBuf::from(r"D:\v3"),
            },
        ];
        assert_eq!(
            real_path_in(&roots, "R1/a.md"),
            Some(PathBuf::from(r"C:\v1\a.md"))
        );
        assert_eq!(
            real_path_in(&roots, "R2/b.md"),
            Some(PathBuf::from(r"C:\v2\b.md"))
        );
        assert_eq!(
            real_path_in(&roots, "R3/下/c.md"),
            Some(PathBuf::from(r"D:\v3\下\c.md"))
        );
        // ルートの名前と同じ名前のフォルダが、別のルートの中にあっても、先頭の名前のルートで引く
        assert_eq!(
            real_path_in(&roots, "R1/R2/x.md"),
            Some(PathBuf::from(r"C:\v1\R2\x.md"))
        );
        // 無いルート・ルートの外を指すものは None
        assert_eq!(real_path_in(&roots, "R4/x.md"), None);
        assert_eq!(real_path_in(&roots, "R2/../x.md"), None);
    }
    #[test]
    fn 手での保存の食い違いの確認は_electron_版と同じ() {
        // editor.js 172〜176 行の CONFLICT_MSG と、216 行の ask（ok: '上書きする', danger: true）
        let (msg, buttons) = super::conflict_question();
        assert_eq!(
            msg,
            "このメモのファイルは、開いた後に、他のアプリで更新されています。\n上書き保存すると、他のアプリでの変更は失われます。\n\n上書きしますか？（キャンセルすると保存をやめます。編集内容はそのまま残ります）"
        );
        assert_eq!(buttons, ["上書きする", "キャンセル"]);
    }

    #[test]
    fn メモを作れないときの文は_electron_版と同じ() {
        // editor.js 162 行（2 行目にエラーの文）
        assert_eq!(
            super::create_failed_text("アクセスが拒否されました"),
            "メモを作成できませんでした。
アクセスが拒否されました"
        );
    }

    #[test]
    fn リンク先のメモを作った文は_electron_版と同じ() {
        // wiki.js 37 行
        assert_eq!(super::created_text("会議"), "「会議」を作成しました");
    }

    /// タブ A で打ってから間隔の内にタブ B で打っても、A の自動保存は取り消されない
    /// （Electron 版の editor.js 309〜315 行は、タブのキーごとにタイマーを持つ）
    #[test]
    fn autosave_is_reserved_per_tab() {
        let mut seqs = AutoSaveSeqs::<&str>::default();
        let a = seqs.bump("A");
        let b = seqs.bump("B");
        assert!(seqs.is_latest("A", a), "B で打つと A の予約が捨てられた");
        assert!(seqs.is_latest("B", b));
        // 同じタブで続けて打てば、前の予約は捨てる
        let a2 = seqs.bump("A");
        assert!(!seqs.is_latest("A", a));
        assert!(seqs.is_latest("A", a2));
    }
}
