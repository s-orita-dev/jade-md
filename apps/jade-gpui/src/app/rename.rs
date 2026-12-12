//! 名前の変更（メモ・タグ）と削除

use super::*;
use crate::i18n::{n_, tf, tr};
use crate::tag_rename;

/// タグの名前を変える確認の画面（Electron 版の tagrename.js の #tagrename-dialog）。入力のたびに数え直す
pub(super) struct TagRename {
    from: String,
    /// 子のタグ（#タグ/…）も変えるか（子のタグがあるときだけ Some。既定は変える）
    children: Option<bool>,
    /// 書き換えるメモ（数えるだけ。書き換えるときに、入れた名前で作り直す）
    plan: tag_rename::Plan,
    /// 入れた名前を使えるか
    check: tag_rename::Check,
    /// 開いたときの、一覧の読み直しが追いついていないメモのディスクの中身（fresh_memos）。数え直すたびには読まない
    /// （打つたびに画面のスレッドでファイルを読まないため。書き換えるときは読み直す）
    fresh: HashMap<String, jade_core::save::OnDisk>,
}

impl JadeApp {
    // ---------- 名前の変更 ----------

    pub(super) fn open_rename(&mut self, idx: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(m) = self.vault.as_ref().and_then(|v| v.memos().get(idx)) else {
            return;
        };
        let (file, title) = (m.file.clone(), m.title.clone());
        let input = cx.new(|cx| {
            let mut input = TextInput::new(tr("新しい名前（Enter で決定・Esc でやめる）"), cx);
            input.set_text(title, cx);
            input
        });
        let subscription =
            cx.subscribe_in(&input, window, |this, _, event: &InputEvent, window, cx| {
                if let InputEvent::Submitted = event {
                    this.submit_rename(window, cx);
                }
            });
        window.focus(&input.focus_handle(cx));
        self.rename = Some(RenameBox {
            input,
            tag: None,
            file,
            error: None,
            _subscription: subscription,
        });
        cx.notify();
    }

    pub(super) fn render_rename(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let rename = self.rename.as_ref()?;
        if let Some(t) = &rename.tag {
            return Some(self.render_tag_rename(rename, t, cx));
        }
        Some(
            div()
                .absolute()
                .size_full()
                .flex()
                .justify_center()
                // 箱の高さは中身の分（伸ばすと、窓の下端まで空の箱が伸びた。変数を入れてコピーの窓と同じ）
                .items_start()
                .pt(px(60.))
                .child(
                    div()
                        .id("rename-backdrop")
                        .absolute()
                        .size_full()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.rename = None;
                            cx.notify();
                        })),
                )
                .child(
                    div()
                        // Esc で閉じる割り当て（QuickOpen > TextInput）を使う
                        .key_context("QuickOpen")
                        .w(px(480.))
                        .occlude()
                        .p_2()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .bg(theme::bg())
                        .border_1()
                        .border_color(theme::border())
                        .rounded_md()
                        .shadow_lg()
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme::muted())
                                .child(tf!("名前を変更: {file}", file = rename.file)),
                        )
                        .child(rename.input.clone())
                        .when_some(rename.error.clone(), |d, e| {
                            d.child(div().text_xs().text_color(theme::error()).child(e))
                        }),
                )
                .into_any_element(),
        )
    }

    /// タグの名前を変える確認の画面を開く（タグ欄の右クリック・コマンドパレットの「タグの名前: #…」。Electron 版の openTagRename）
    pub(super) fn open_tag_rename(
        &mut self,
        tag: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // 共有モード中は開かない（確認の画面に、共有範囲の外のメモ名が並び、範囲の外のメモも書き換えるため）
        if crate::share::is_sharing() {
            self.notify(tr("共有モード中は、タグの名前を変えられません").into());
            cx.notify();
            return;
        }
        let input = cx.new(|cx| {
            let mut input = TextInput::new("", cx);
            input.set_text(tag.clone(), cx);
            input.select_all_text(cx);
            input
        });
        let subscription = cx.subscribe_in(
            &input,
            window,
            |this, _, event: &InputEvent, window, cx| match event {
                InputEvent::Changed(_) => this.refresh_tag_rename(cx),
                InputEvent::Submitted => this.submit_rename(window, cx),
            },
        );
        // 子のタグ（#タグ/…）があれば、一緒に変えるかを選べるようにする（既定は変える。Electron 版と同じ）
        let prefix = format!("{}/", tag.to_lowercase());
        let children = self
            .vault
            .as_ref()
            .is_some_and(|v| {
                (0..v.len()).any(|i| v.tags_of(i).any(|t| t.to_lowercase().starts_with(&prefix)))
            })
            .then_some(true);
        window.focus(&input.focus_handle(cx));
        self.rename = Some(RenameBox {
            input,
            tag: Some(TagRename {
                from: tag,
                children,
                plan: tag_rename::Plan::default(),
                check: tag_rename::Check::Same,
                fresh: self.fresh_memos(cx),
            }),
            file: String::new(),
            error: None,
            _subscription: subscription,
        });
        self.refresh_tag_rename(cx);
    }

    /// 確認の画面を、今の入力に合わせて数え直す（Electron 版の render）
    fn refresh_tag_rename(&mut self, cx: &mut Context<Self>) {
        let Some(r) = &self.rename else {
            return;
        };
        let Some(t) = &r.tag else {
            return;
        };
        let to = r.input.read(cx).text().to_owned();
        let check = tag_rename::check(&t.from, &to, self.tag_names.iter().map(|(n, _)| n.as_str()));
        // 数えるだけ（名前は変えない）
        let plan = self.tag_plan(&t.from, &t.from, t.children.unwrap_or(false), &t.fresh, cx);
        if let Some(t) = self.rename.as_mut().and_then(|r| r.tag.as_mut()) {
            t.check = check;
            t.plan = plan;
        }
        cx.notify();
    }

    /// すべてのメモの #from を #to に変える計画（文字コードが読めないファイルは対象にしない。未保存の編集があるメモは分けておく）
    /// `fresh` は、一覧の読み直しが追いついていないメモのディスクの中身（fresh_memos）。そのメモは一覧の代わりにこれから作る（R86）
    fn tag_plan(
        &self,
        from: &str,
        to: &str,
        children: bool,
        fresh: &HashMap<String, jade_core::save::OnDisk>,
        cx: &App,
    ) -> tag_rename::Plan {
        let Some(vault) = &self.vault else {
            return tag_rename::Plan::default();
        };
        let sources = vault.memos().iter().filter(|m| !m.broken).map(|m| {
            let d = fresh.get(&m.file);
            tag_rename::Source {
                file: &m.file,
                label: format!("{}/{}", m.folder, m.title),
                body: d.map_or(&m.body, |d| &d.body),
                raw_frontmatter: d.map_or(m.meta.raw.as_deref(), |d| d.raw.as_deref()),
                dirty: self
                    .editors
                    .get(&m.file)
                    .is_some_and(|e| e.editor.read(cx).is_dirty()),
            }
        });
        tag_rename::plan(sources, from, to, children)
    }

    /// 確認の画面の「名前を変える」: 本文の `#タグ` と frontmatter の tags を書き換える（子のタグも選んでいれば一緒に。
    /// コードの中は変えない）。変えた後は画面下の「元に戻す」で戻せる（Electron 版の apply）
    fn apply_tag_rename(&mut self, cx: &mut Context<Self>) {
        let Some(r) = &self.rename else {
            return;
        };
        let Some(t) = &r.tag else {
            return;
        };
        if !t.check.can_apply() || t.plan.targets.is_empty() {
            return;
        }
        let from = t.from.clone();
        let to = r
            .input
            .read(cx)
            .text()
            .trim()
            .trim_start_matches('#')
            .to_owned();
        let fresh = self.fresh_memos(cx);
        let plan = self.tag_plan(&from, &to, t.children.unwrap_or(false), &fresh, cx);
        self.rename = None;
        self.focus_doc = true;
        let Some(vault) = self.vault.clone() else {
            return;
        };
        let counts: HashMap<String, usize> = plan
            .targets
            .iter()
            .map(|t| (t.file.clone(), t.count))
            .collect();
        let targets = plan
            .targets
            .into_iter()
            .filter_map(|t| {
                let m = &vault.memos()[vault.find(&t.file)?];
                // 一覧が追いついていないメモは、計画と同じく、ディスクの中身の frontmatter と更新日時を基準にする（R86）
                let d = fresh.get(&t.file);
                let before = d.map_or((m.meta.raw.clone(), m.body.clone()), |d| {
                    (d.raw.clone(), d.body.clone())
                });
                Some(LinkRewrite {
                    path: self.real_path(&t.file)?,
                    raw_frontmatter: t.raw_frontmatter.or_else(|| before.0.clone()),
                    updated_ms: d.map_or(m.updated_ms, |d| d.updated_ms),
                    before,
                    file: t.file,
                    body: t.body,
                    count: t.count,
                })
            })
            .collect();
        let skipped = plan
            .dirty
            .into_iter()
            .map(|l| tf!("{l}（未保存の編集があります）", l = l))
            .collect();
        let undo = tf!("#{from} に戻しました", from = from);
        let what = move |done: &[String]| {
            let places: usize = done.iter().filter_map(|f| counts.get(f)).sum();
            tf!(
                "#{from} を #{to} に変えました（{memos} 件のメモ・{places} か所）",
                from = from,
                to = to,
                memos = done.len(),
                places = places
            )
        };
        self.rewrite_memos(targets, skipped, what, Some(undo), None, cx);
    }

    pub(super) fn submit_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(rename) = &self.rename else {
            return;
        };
        let file = rename.file.clone();
        let name = rename.input.read(cx).text().trim().to_owned();
        // タグの名前の変更（Enter は「名前を変える」と同じ）
        if rename.tag.is_some() {
            self.apply_tag_rename(cx);
            cx.notify();
            return;
        }
        // 保存を裏で書いている途中なら、書き終えてから名前を変える（画面のスレッドは塞がない。R162 の 3）。
        //   名前の欄は閉じる（待つ間に、同じ名前の変更をもう一度頼ませない）。変えられなければ知らせる
        if self.file_writing(&file, cx) {
            self.rename = None;
            self.focus_doc = true;
            self.when_file_idle_in(
                file.clone(),
                Box::new(move |this, window, cx| {
                    if let Err(e) = this.rename_memo(&file, &name, window, cx) {
                        this.notify_error(e);
                    }
                    cx.notify();
                }),
                window,
                cx,
            );
            cx.notify();
            return;
        }
        match self.rename_memo(&file, &name, window, cx) {
            Ok(()) => {
                self.rename = None;
                self.focus_doc = true;
            }
            Err(e) => {
                if let Some(r) = &mut self.rename {
                    r.error = Some(e);
                }
            }
        }
        cx.notify();
    }

    /// ファイルの名前を変えるのを頼む（保存の列で変える）。ほかのメモに [[旧い名前]] があれば、変え終えた後に書き換えるかを聞く。
    /// Err は頼めなかった理由（名前が使えない・未保存の変更がある など）
    pub(super) fn rename_memo(
        &mut self,
        file: &str,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let vault = self.vault.clone().ok_or(tr("まだ読み込み中です"))?;
        let idx = vault.find(file).ok_or(tr("メモが見つかりません"))?;
        let memo = &vault.memos()[idx];
        if name == memo.title {
            return Ok(());
        }
        if let Some(e) = jade_core::save::memo_name_error(name) {
            return Err(e.into());
        }
        if self
            .editors
            .get(file)
            .is_some_and(|e| e.editor.read(cx).body_dirty())
        {
            return Err(
                tr("保存していない変更があります。保存してから名前を変えてください").into(),
            );
        }
        let old_path = self
            .real_path(file)
            .ok_or(tr("ファイルの場所が分かりません"))?;
        let new_path = old_path.with_file_name(format!("{name}.md"));
        // 大文字・小文字だけの変更は、同じファイルなので重なりとみなさない（Windows）。同じ名前のメモがあるかは、列の中で
        //   変える直前に確かめる（画面のスレッドでディスクを見ると、列がディスクを使っている間に待つ。R162 の 3）
        let case_only = name.to_lowercase() == memo.title.to_lowercase();
        // 一覧の読み直しが追いついていないメモ（直前にステータスを変えた・保存した）は、一覧の代わりにディスクの中身から
        //   リンクを書き換える（R86）。編集欄を新しい名前に付け替える前に読む
        let fresh = self.fresh_memos(cx);
        let targets: Vec<LinkRewrite> = vault
            .memos()
            .iter()
            .enumerate()
            .filter(|(i, m)| *i != idx && !m.broken)
            .filter_map(|(_, m)| {
                let d = fresh.get(&m.file);
                let (body, count) = jade_core::links::rewrite_wiki_links(
                    d.map_or(&m.body, |d| &d.body),
                    &memo.title,
                    name,
                )?;
                let before = d.map_or((m.meta.raw.clone(), m.body.clone()), |d| {
                    (d.raw.clone(), d.body.clone())
                });
                Some(LinkRewrite {
                    file: m.file.clone(),
                    path: self.real_path(&m.file)?,
                    raw_frontmatter: before.0.clone(),
                    body,
                    updated_ms: d.map_or(m.updated_ms, |d| d.updated_ms),
                    before,
                    count,
                })
            })
            .collect();
        // 名前の変更は保存の列で（R162 の 3）。先に頼んだ保存・ステータスを古い名前のファイルに書いてから変え、後に頼んだ書き込みは
        //   新しい名前のファイルに書く（save_queue::resolve）。列の外で変えると、待っている書き込みが古い名前のファイルを作り直していた
        //   （レビューの重要 2）。一覧・編集欄の付け替えと、リンクの書き換えの確認は、変え終えた知らせで行う
        let (job_old, job_new) = (old_path.clone(), new_path.clone());
        let renamed = crate::save_queue::write(move || {
            if !case_only && job_new.exists() {
                return Err(tr("同じ名前のメモがあります").to_owned());
            }
            crate::save_queue::moving(&job_old, Some(&job_new), || {
                std::fs::rename(&job_old, &job_new)
            })
            .map(|(seq, ())| seq)
            .map_err(|e| tf!("名前を変えられませんでした: {e}", e = e))
        });
        let (file, old_title, name) = (file.to_owned(), memo.title.clone(), name.to_owned());
        let new_file = format!("{}/{name}.md", memo.folder);
        cx.spawn_in(window, async move |this, cx| {
            let renamed = renamed
                .await
                .unwrap_or_else(|_| Err(crate::save_queue::GONE_TEXT.to_owned()));
            let _ = this.update_in(cx, |this, window, cx| {
                match renamed {
                    Ok(seq) => {
                        this.relocate_file(&file, &new_file, &old_path, &new_path, None, cx);
                        crate::save_queue::note_applied(seq);
                        this.notify(tf!("名前を変えました: {new_file}", new_file = new_file));
                        this.start_loading(cx);
                        if !targets.is_empty() {
                            this.confirm_link_rewrite(old_title, name, targets, window, cx);
                        }
                    }
                    Err(e) => this.notify_error(e),
                }
                cx.notify();
            });
        })
        .detach();
        Ok(())
    }

    /// メモのファイルの名前・場所が変わった後: 開いている編集欄・最近開いたメモ・閲覧専用・お気に入りを新しい仮想パスに付け替え、
    /// 履歴も新しい場所へ移す（Electron 版と同じく、名前を変えても・移してもお気に入りのまま・履歴も見える）。
    /// `folder` は移したときの新しいフォルダ
    pub(super) fn relocate_file(
        &mut self,
        file: &str,
        new_file: &str,
        old_path: &Path,
        new_path: &Path,
        folder: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let _span = crate::jank::span("メモの道を付け替える");
        // 開いている編集欄を新しい名前に付け替える（読み直しの後も、そのまま開いておくため）
        if let Some(open) = self.editors.remove(file) {
            let (f, p) = (new_file.to_owned(), new_path.to_path_buf());
            open.editor.update(cx, |e, cx| match folder {
                Some(folder) => e.moved(f, p, folder),
                None => {
                    // 右クリックの「名前を変更…」で変えたときも、タイトルの欄を新しい名前にする
                    let stem = p
                        .file_stem()
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    e.renamed(f, p);
                    e.set_title_text(&stem, cx);
                }
            });
            self.editors.insert(new_file.to_owned(), open);
        }
        for r in &mut self.recent {
            if r == file {
                *r = new_file.to_owned();
            }
        }
        if self.locked_files.remove(file) {
            self.locked_files.insert(new_file.to_owned());
        }
        if let Some(f) = self.favorites.iter_mut().find(|f| f.as_str() == file) {
            *f = new_file.to_owned();
            self.favorites_chosen = true;
        }
        // 履歴（版）の移し替えは、画面のスレッドの外で、頼んだ順に行う（フォルダ・ファイルの操作で 25〜275ms かかり、
        //   移動・名前の変更のたびに画面が止まった。R117・R122）。メモのファイルそのものは、上で移し終えている。
        //   アプリを終えるときは、移し終えるまで待つ（history_move::wait_idle。窓の × を断る quit_gate には入れない:
        //   移している間の × が黙って断られ、閉じられなかった）
        if let Some(root) = jade_core::history::default_root() {
            let done =
                crate::history_move::queue(root, old_path.to_path_buf(), new_path.to_path_buf());
            cx.spawn(async move |_, _| {
                if let Ok(Err(e)) = done.await {
                    eprintln!("履歴を移せませんでした: {e}");
                }
            })
            .detach();
        }
    }

    /// 名前を変えた後: ほかのメモの [[旧い名前]] を、確かめてから新しい名前に書き換える（Electron 版と同じ）
    pub(super) fn confirm_link_rewrite(
        &mut self,
        old: String,
        new: String,
        targets: Vec<LinkRewrite>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Electron 版の wiki.js 111 行と同じ文とボタン
        let total: usize = targets.iter().map(|t| t.count).sum();
        let answer = self.ask(
            tf!(
                "他の{memos}件のメモに「{old}」へのリンクが{total}か所あります。
新しい名前「{new}」に書き換えますか？",
                memos = targets.len(),
                old = old,
                total = total,
                new = new
            ),
            &[tr("リンクを書き換える"), tr("そのままにする")],
            false,
            window,
            cx,
        );
        cx.spawn(async move |this, cx| {
            if let Ok(0) = answer.await {
                let _ = this.update(cx, |this, cx| this.rewrite_links(&old, &new, targets, cx));
            }
        })
        .detach();
    }

    pub(super) fn rewrite_links(
        &mut self,
        old: &str,
        new: &str,
        targets: Vec<LinkRewrite>,
        cx: &mut Context<Self>,
    ) {
        // Electron 版の wiki.js 127 行と同じ文
        let what = |done: &[String]| tf!("リンクを書き換えました（{n}件のメモ）", n = done.len());
        let renamed = Some((old.to_owned(), new.to_owned()));
        self.rewrite_memos(targets, Vec::new(), what, None, renamed, cx);
    }

    /// 名前の変更のあとに、ほかのメモを書き換える（リンク・タグ）。前の版は履歴に残す。
    /// タグは、未保存の変更がある編集欄のメモは変えない（tagrename.js 31 行）。リンク（`renamed` が（旧い名前, 新しい名前））は、
    /// 未保存の変更があるメモも、ファイルに書いたうえで編集中の本文にも当てる（未保存の変更は残す。wiki.js 115〜125 行）。
    /// `skipped` は先に外したメモ（未保存の変更がある など）の知らせ。`what` は書き換えたメモ（仮想パス）からお知らせの文を作る。
    /// `undo` があれば、画面下の「元に戻す」で書き換える前の中身に戻せるようにする（戻したときのお知らせ）
    ///
    /// 「元に戻す」のあるもの（タグの名前の変更）は、裏で 1 件ずつ書き、その間は処理中の箱「タグの名前を変えています…」を出す
    /// （Electron 版の tagrename.js の writeAll）。リンクの書き換えは Electron 版にも箱が無いので、今までどおりその場で書く
    pub(super) fn rewrite_memos(
        &mut self,
        targets: Vec<LinkRewrite>,
        skipped: Vec<String>,
        what: impl FnOnce(&[String]) -> String + 'static,
        undo: Option<String>,
        renamed: Option<(String, String)>,
        cx: &mut Context<Self>,
    ) {
        // 「元に戻す」のあるもの（タグの名前の変更）は、裏で 1 件ずつ書いて箱を出す（rewrite_tags_in_background）
        if undo.is_some() {
            return self.rewrite_tags_in_background(targets, skipped, what, undo, cx);
        }
        // ここに来るのはリンクの書き換え（「元に戻す」が無い）。未保存の変更があるメモも、ファイルに書いたうえで編集中の本文に
        //   当てる（未保存の変更は残す。wiki.js 115〜125 行）。書くのは保存の列で、まとめて 1 つの仕事にする（R162 の 3）。
        //   書く時に、頼んだ後に済んだ移動を当てて今の道を引く。無ければ作らずに、書き換えられなかったメモとして知らせる
        let plan: Vec<(LinkRewrite, Option<Entity<Editor>>)> = targets
            .into_iter()
            .map(|t| {
                let dirty = self
                    .editors
                    .get(&t.file)
                    .filter(|e| e.editor.read(cx).is_dirty())
                    .map(|e| e.editor.clone());
                (t, dirty)
            })
            .collect();
        let since = crate::save_queue::applied();
        let jobs: Vec<(std::path::PathBuf, Option<String>, String, f64)> = plan
            .iter()
            .map(|(t, _)| {
                (
                    t.path.clone(),
                    t.raw_frontmatter.clone(),
                    t.body.clone(),
                    t.updated_ms,
                )
            })
            .collect();
        let written = crate::save_queue::write(move || {
            jobs.into_iter()
                .map(|(path, raw, body, base)| {
                    let path = crate::save_queue::resolve(&path, since).ok_or_else(|| {
                        jade_core::save::SaveError::Io(jade_core::save::MISSING_TEXT.to_owned())
                    })?;
                    // 前の版は、履歴のスレッドで残す。残せなかったら history_move が errors.log に残す
                    crate::history_move::save_memo(
                        &path,
                        raw.as_deref(),
                        &body,
                        Some(base),
                        false,
                        false,
                    )
                    .map(|(saved, _kept)| saved.updated_ms)
                })
                .collect::<Vec<_>>()
        });
        cx.spawn(async move |this, cx| {
            let results = written.await.unwrap_or_default();
            let _ = this.update(cx, |this, cx| {
                let mut done = Vec::new();
                let mut failed = skipped;
                // 書き換えられなかったメモは「題（理由）」（wiki.js 119 行）
                let label = |file: &str| {
                    let l = memo_label(file);
                    l.rsplit('/').next().unwrap_or(&l).to_owned()
                };
                for (i, (t, dirty)) in plan.into_iter().enumerate() {
                    match results.get(i) {
                        Some(Ok(updated_ms)) => {
                            if let (Some(editor), Some((old, new))) = (&dirty, &renamed) {
                                editor
                                    .update(cx, |e, cx| e.rename_links(old, new, *updated_ms, cx));
                            }
                            done.push(t.file.clone());
                            // 一覧の読み直しの前に続けて変えるとき、書いた中身を元にする（fresh_memos。R86）
                            this.note_written(t.file.clone(), *updated_ms);
                        }
                        Some(Err(e)) => {
                            failed.push(tf!("{label}（{e}）", label = label(&t.file), e = e))
                        }
                        None => failed.push(tf!(
                            "{label}（{e}）",
                            label = label(&t.file),
                            e = crate::save_queue::GONE_TEXT
                        )),
                    }
                }
                this.notify(what(&done));
                // 書き換えられなかったメモは、書き換えたお知らせの後に、閉じるまで残る知らせで別に出す
                //   （Electron 版の wiki.js 127・128 行。toast の後の alert）
                if !failed.is_empty() {
                    this.notify_error(tf!(
                        "書き換えられなかったメモがあります。\n{list}",
                        list = failed.join("\n")
                    ));
                }
                this.start_loading(cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// タグの名前の変更: 裏で 1 件ずつ書き、その間は処理中の箱「タグの名前を変えています…」を出す
    /// （Electron 版の tagrename.js の writeAll）。書く前に、未保存の変更があるメモを外し、書き換える前の中身（元に戻すため）を
    /// Vault から写しておく。書いている間は箱が操作を止め、読み直しで Vault が替わっても、ここで写した中身と仮想パスを使う
    fn rewrite_tags_in_background(
        &mut self,
        targets: Vec<LinkRewrite>,
        skipped: Vec<String>,
        what: impl FnOnce(&[String]) -> String + 'static,
        undo: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let mut order: Vec<Result<usize, String>> = Vec::new();
        let mut jobs = Vec::new();
        let mut befores = Vec::new();
        for t in targets {
            // 未保存の変更がある編集欄のメモは、上書きしないよう変えない（最後に知らせる。書く直前にも確かめ直す）
            if self
                .editors
                .get(&t.file)
                .is_some_and(|e| e.editor.read(cx).is_dirty())
            {
                order.push(Err(tf!(
                    "{l}（未保存の編集があります）",
                    l = memo_label(&t.file)
                )));
                continue;
            }
            // 書き換える前の中身（元に戻すため。計画を作った元と同じもの。一覧が追いついていなければディスクの中身。R86）
            befores.push(t.before);
            order.push(Ok(jobs.len()));
            jobs.push(super::write_jobs::WriteJob {
                file: t.file,
                path: t.path,
                raw: t.raw_frontmatter,
                body: t.body,
                base_ms: t.updated_ms,
                expect: None,
            });
        }
        let finish = move |this: &mut Self,
                           jobs: &[super::write_jobs::WriteJob],
                           r: super::write_jobs::WriteResult,
                           cx: &mut Context<Self>| {
            // 知らせの並びは、今までどおり書く順（未保存で外したものと、書けなかったものが混ざる）
            let (done_idx, more) = super::write_jobs::merge_order(order, &r);
            let mut failed = skipped;
            failed.extend(more);
            let mut done = Vec::new();
            let mut rewritten = Vec::new();
            for i in done_idx {
                let j = &jobs[i];
                done.push(j.file.clone());
                // befores は jobs と同じ並び（書き換える前の中身。元に戻すため）
                let (raw_before, body_before) = befores[i].clone();
                rewritten.push(super::undo::Rewritten {
                    file: j.file.clone(),
                    path: j.path.clone(),
                    raw_before,
                    body_before,
                    raw_after: j.raw.clone(),
                    body_after: j.body.clone(),
                });
            }
            let notice = what(&done);
            match undo {
                Some(back) if !rewritten.is_empty() => this.set_undo(
                    notice,
                    super::undo::Undo::Rewrite {
                        done: back,
                        items: rewritten,
                    },
                ),
                _ => this.notify(notice),
            }
            // 書けなかったものは、変えたことのお知らせの後に、エラーのお知らせで知らせる
            //   （tagrename.js 140〜143 行の toast の後の reportFailed。文は rewrite_failed_text）
            this.report_failed(&failed);
            this.start_loading(cx);
            cx.notify();
        };
        self.write_in_background(
            tr("タグの名前を変えています…"),
            jobs,
            tr("（未保存の編集があります）"),
            finish,
            cx,
        );
    }

    /// タグの名前を変える確認の画面（Electron 版の #tagrename-dialog。style.css 888〜892・959〜977 行、shapes.css 315〜342 行）。
    /// 題・「#元の名前 → #新しい名前」・子のタグも変えるか・知らせ・書き換えるメモの数と一覧・下の帯
    fn render_tag_rename(
        &self,
        r: &RenameBox,
        t: &TagRename,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        use super::settings::{button, checkbox};
        const TITLE: &str = n_("タグの名前を変える");
        let block = crate::shape::current().head == crate::shape::Head::Cut;
        let to = r
            .input
            .read(cx)
            .text()
            .trim()
            .trim_start_matches('#')
            .to_owned();
        let (msg, is_error) = t.check.message(&to);
        let can_apply = t.check.can_apply() && !t.plan.targets.is_empty();
        let sm = crate::style::fs_sm();
        let title = super::dialog_box::title(tr(TITLE), "tr-title", 14.);
        // 書き換えるメモの一覧（多ければ「他 N 件」）と、未保存の編集があるため変えないメモ
        let row = |name: String, note: String| {
            div()
                .flex()
                .gap(px(8.))
                .py(px(2.))
                .px(px(10.))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .truncate()
                        .child(crate::ellipsis::ellipsis(name)),
                )
                .child(div().flex_none().text_color(theme::muted()).child(note))
        };
        let mut rows: Vec<AnyElement> = t
            .plan
            .targets
            .iter()
            .take(tag_rename::LIST_MAX)
            .map(|x| row(x.label.clone(), tf!("{n} か所", n = x.count)).into_any_element())
            .collect();
        if t.plan.targets.len() > tag_rename::LIST_MAX {
            rows.push(
                div()
                    .py(px(2.))
                    .px(px(10.))
                    .text_color(theme::muted())
                    .child(tf!(
                        "他 {n} 件",
                        n = t.plan.targets.len() - tag_rename::LIST_MAX
                    ))
                    .into_any_element(),
            );
        }
        for l in &t.plan.dirty {
            rows.push(
                row(l.clone(), tr("未保存の編集があるため変えません").into())
                    .text_color(theme::muted())
                    .into_any_element(),
            );
        }
        let list = (!rows.is_empty()).then(|| {
            div()
                .id("tr-list")
                .mt(px(6.))
                .py(px(4.))
                .max_h(px(300.))
                .overflow_y_scroll()
                .rounded(crate::shape::radius())
                .border_1()
                .map(|d| {
                    if block {
                        d.border_color(gpui::transparent_black())
                            .bg(theme::tint(theme::text(), 4.0))
                    } else {
                        d.border_color(theme::border())
                    }
                })
                .text_size(sm)
                .children(rows)
        });
        let from = t.from.clone();
        let body = div()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex_none()
                            .child(chip(ChipKind::Tag, format!("#{from}"))),
                    )
                    .child(div().text_color(theme::muted()).child("→"))
                    .child(div().mr(px(-6.)).text_color(theme::muted()).child("#"))
                    .child(div().flex_1().min_w(px(0.)).child(r.input.clone())),
            )
            .when_some(t.children, |d, on| {
                d.child(
                    div()
                        .id("tr-children")
                        .mt(px(10.))
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .text_size(sm)
                        .cursor_pointer()
                        .child(checkbox(on))
                        .child(tf!("子のタグ（#{from}/…）も変える", from = from))
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(t) = this.rename.as_mut().and_then(|r| r.tag.as_mut()) {
                                t.children = t.children.map(|c| !c);
                            }
                            this.refresh_tag_rename(cx);
                        })),
                )
            })
            .child(
                div()
                    .mt(px(8.))
                    .min_h(sm * 1.4)
                    .text_size(sm)
                    .text_color(if is_error {
                        theme::error()
                    } else {
                        theme::muted()
                    })
                    .child(msg),
            )
            .child(
                div()
                    .mt(px(4.))
                    .text_size(sm)
                    .child(tag_rename::summary(&t.plan)),
            )
            .children(
                list.map(|l| {
                    crate::scrollbar::scroll_y("tr-list-sb", l, crate::scrollbar::Base::Main)
                }),
            )
            .child(
                div()
                    .mt(px(12.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex_1()
                            .text_size(crate::style::fs_xs())
                            .text_color(theme::muted())
                            .child(tr("変える前の内容は、メモごとの履歴にも残ります")),
                    )
                    .child(button("tr-cancel", tr("キャンセル")).on_click(cx.listener(
                        |this, _, _, cx| {
                            this.rename = None;
                            this.focus_doc = true;
                            cx.notify();
                        },
                    )))
                    .child(
                        // 押せない間は、乗せても明るくしない（主のボタンの形にしない）
                        if can_apply {
                            super::settings::primary_button("tr-apply", tr("名前を変える"), false)
                        } else {
                            // 色は主のボタンと同じ（index.html 313 行の class="primary"。shape::primary_colors）
                            let (fill, fg) = crate::shape::primary_colors(false);
                            button("tr-apply", tr("名前を変える"))
                                .bg(fill)
                                .border_color(fill)
                                .text_color(fg)
                                .opacity(0.45)
                                .cursor_default()
                        }
                        .on_click(cx.listener(|this, _, _, cx| this.apply_tag_rename(cx))),
                    ),
            );
        let card = div()
            // Esc で閉じる割り当て（QuickOpen > TextInput）を使う
            .key_context("QuickOpen")
            .occlude()
            .w(px(600.))
            .max_w(gpui::relative(0.92))
            .map(|d| super::dialog_box::card(d, 24.))
            .child(title)
            .child(body);
        // 窓の真ん中に、暗い幕（--backdrop）の上に出す。幕を押しても閉じない（Electron 版の dialog と同じ）。
        // 設定「動き」: 箱は少し下から浮かび上がり、幕は薄い所から濃くなる（motion.css 51・52 行）
        crate::motion::dialog(
            div()
                .absolute()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(theme::backdrop()),
            card,
            "tag-rename-dialog",
        )
    }

    /// メモを削除する。未保存の変更があるときだけ、先に確かめる（Electron 版と同じ）
    pub(super) fn request_delete(
        &mut self,
        idx: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(m) = self.vault.as_ref().and_then(|v| v.memos().get(idx)) else {
            return;
        };
        let (file, title) = (m.file.clone(), m.title.clone());
        let dirty = self
            .editors
            .get(&file)
            .is_some_and(|e| e.editor.read(cx).is_dirty());
        if !dirty {
            self.delete_memo(&file, cx);
            return;
        }
        // Electron 版の editor.js 256 行と同じ文とボタン
        let answer = self.ask(
            tf!(
                "「{title}」には、保存していない変更があります。
削除すると、その変更は失われます（保存済みの内容は「元に戻す」で戻せます）。",
                title = title
            ),
            &[tr("削除する"), tr("キャンセル")],
            true,
            window,
            cx,
        );
        cx.spawn(async move |this, cx| {
            if let Ok(0) = answer.await {
                let _ = this.update(cx, |this, cx| this.delete_memo(&file, cx));
            }
        })
        .detach();
    }

    /// メモをごみ箱へ移し、終わったら「元に戻す」を出す（Electron 版の editor.js 252〜273 行の deleteMemoById）。
    /// ごみ箱へ移す OS の呼び出しは、そのプロセスで初めての 1 回が 100〜200ms、後も 20ms ほどかかり、共有フォルダでは
    /// もっと長いので、画面のスレッドでは待たない（R116。Electron 版も await window.api.trash で待つ間、画面は止まらない）
    pub(super) fn delete_memo(&mut self, file: &str, cx: &mut Context<Self>) {
        let Some(path) = self.real_path(file) else {
            self.notify(tf!("ファイルの場所が分かりません: {file}", file = file));
            cx.notify();
            return;
        };
        // 移している途中に、同じメモをもう一度消そうとした（一覧から消える前に、もう一度メニューから消した）: 重ねない
        if !self.deleting.insert(file.to_owned()) {
            return;
        }
        // タブは、移し始める前に外す。移している間に開いたままだと、編集・保存（手で・自動で）ができ、保存した中身が
        //   ごみ箱へ行き、「元に戻す」は移す前に読んだ古い中身を書き戻す（R116 のレビュー）。保存の道ごとに断るより、
        //   保存できる編集欄を画面に残さない。外した編集欄は捨てずに持ち、移せなければ同じ所へ戻す（未保存の本文・
        //   元に戻すの履歴もそのまま。Electron 版は、移せなければ編集欄がそのまま残る）
        let detached = self.detach_tab(file, cx);
        // 移している途中に終わらない（窓の × は閉じず、トレイの「終了」などは移し終えてから終わる。quit.rs）
        self.begin_writes();
        let file = file.to_owned();
        cx.spawn(async move |this, cx| {
            // ごみ箱へ移すのは保存の列で（R162 の 3）。先に頼んだ保存を書いてから移し、後に頼んだ書き込みは、消したので書かない
            //   （save_queue::resolve）。列のスレッドは COM をまだ初期化していない専用のスレッドなので、trash が STA で初期化できる
            let moved = crate::save_queue::write({
                let path = path.clone();
                move || {
                    crate::save_queue::moving(&path, None, || crate::delete::move_to_trash(&path))
                }
            })
            .await
            .unwrap_or_else(|_| Err(crate::save_queue::GONE_TEXT.to_owned()));
            let _ = this.update(cx, |this, cx| {
                this.deleting.remove(&file);
                let seq = moved.as_ref().ok().map(|(seq, _)| *seq);
                this.finish_delete_memo(&file, path, moved.map(|(_, bytes)| bytes), detached, cx);
                if let Some(seq) = seq {
                    crate::save_queue::note_applied(seq);
                }
                this.after_writes(cx);
            });
        })
        .detach();
    }

    /// 消すメモのタブを外す（もう一方のペインなら、そちらのタブとして）。今のタブだったら、隣のタブへ移る。
    /// 外した編集欄と、戻す所（ペイン・後ろのタブ・ピン留め・出していたか）を返す。開いていなければ None
    pub(super) fn detach_tab(&mut self, file: &str, cx: &mut Context<Self>) -> Option<Detached> {
        let active_left = self.active_left;
        let in_other = self.pane_of_file(file, cx) == Some(true);
        if in_other {
            self.switch_pane(cx);
        }
        let open = self.editors.remove(file)?;
        // 自動保存の予約は捨てる（外した編集欄が、消すファイルを作り直さないように。戻したら予約し直す）
        self.autosave_seq.bump(open.editor.entity_id());
        let items = self.tabs.items();
        let pos = items.iter().position(|t| t.id == open.editor);
        let pinned = pos.is_some_and(|i| items[i].pinned);
        let before = pos.and_then(|i| items.get(i + 1)).map(|t| t.id.clone());
        let shown = self.doc.as_ref().is_some_and(|d| d.editor == open.editor);
        let next = self.tabs.close(&open.editor);
        if shown {
            self.doc = None;
            if let Some(next) = next {
                self.activate_tab(next, cx);
            }
        }
        // 空になったペインは、まだ閉じない（移せなかったら、このペインへ戻すため。消し終えたら close_emptied_pane で閉じる）
        Some(Detached {
            file: file.to_owned(),
            open,
            left: active_left != in_other,
            active_left,
            before,
            pinned,
            shown,
        })
    }

    /// 消し終えた後: 外したタブで空になったペインを閉じる（操作していない側のペインでも）
    pub(super) fn close_emptied_pane(&mut self, cx: &mut Context<Self>) {
        if self.tabs.items().is_empty() {
            self.close_empty_pane(cx);
        } else if self
            .other
            .as_ref()
            .is_some_and(|p| p.tabs.items().is_empty())
        {
            self.switch_pane(cx);
            self.close_empty_pane(cx);
        }
    }

    /// 移せなかったので、外した編集欄を同じ所へ戻す（未保存の本文・元に戻すの履歴も、外す前のまま）。
    /// 外している間に、ユーザーがそのペインを閉じていたら、今のペインに戻す
    pub(super) fn restore_tab(&mut self, d: Detached, cx: &mut Context<Self>) {
        let editor = d.open.editor.clone();
        if self.active_left != d.left && self.other.is_some() {
            self.switch_pane(cx);
        }
        let before = d
            .before
            .filter(|b| self.tabs.items().iter().any(|t| &t.id == b));
        self.editors.insert(d.file, d.open);
        let prev = self.tabs.active().cloned();
        // insert_before は入れたタブを今のタブにする
        self.tabs
            .insert_before(editor.clone(), d.pinned, before.as_ref());
        if d.shown || self.doc.is_none() {
            self.activate_tab(editor.clone(), cx);
        } else if let Some(prev) = prev {
            // 出していなかったタブなら、今のタブを前のタブに戻す（あるタブへの open は、仮開きの印を変えずに選ぶだけ）
            self.tabs.open(prev, true);
        }
        if self.active_left != d.active_left && self.other.is_some() {
            self.switch_pane(cx);
        }
        if editor.read(cx).body_dirty() {
            self.schedule_auto_save(editor, cx);
        }
        cx.notify();
    }

    /// ごみ箱へ移し終えた（か、移せなかった）後の片付け
    fn finish_delete_memo(
        &mut self,
        file: &str,
        path: std::path::PathBuf,
        moved: Result<Vec<u8>, String>,
        detached: Option<Detached>,
        cx: &mut Context<Self>,
    ) {
        let _span = crate::jank::span("メモの削除を書き終えた");
        match moved {
            Ok(bytes) => {
                self.close_emptied_pane(cx);
                self.set_undo(
                    // Electron 版の editor.js 271 行と同じ文
                    tf!(
                        "「{title}」を削除しました（ごみ箱へ移しました）",
                        title = path
                            .file_stem()
                            .map(|s| s.to_string_lossy())
                            .unwrap_or_default()
                    ),
                    super::undo::Undo::Delete(
                        crate::delete::Deleted { path, bytes },
                        file.to_owned(),
                    ),
                );
            }
            // Electron 版は alert なので、閉じるまで残す
            Err(e) => {
                if let Some(d) = detached {
                    self.restore_tab(d, cx);
                }
                self.notify_error(delete_failed_text(&e));
            }
        }
        // 一覧はファイルの監視で読み直す
        cx.notify();
    }
}

/// ごみ箱へ移している間、外しておいたタブ（rename.rs の detach_tab。移せなければ restore_tab で同じ所へ戻す）
pub(super) struct Detached {
    file: String,
    open: OpenEditor,
    /// 左のペインのタブだったか
    left: bool,
    /// 外す前に、操作していたのが左のペインか
    active_left: bool,
    /// 外す前に、同じペインで後ろにあったタブ
    before: Option<Entity<Editor>>,
    pinned: bool,
    /// そのペインで出していたタブか
    shown: bool,
}

/// メモをごみ箱へ移せなかったときの知らせ（editor.js 264 行。2 行目にエラーの文）
fn delete_failed_text(e: &str) -> String {
    tf!("削除できませんでした。\n{e}", e = e)
}

/// 同じフォルダに同じタイトルがあるときの知らせ（Electron 版の state.js の TITLE_TAKEN_MSG）
const TITLE_TAKEN: &str = n_("同じフォルダに同じタイトルのメモがあります");

/// タイトルとして使えなければ理由を返す（Electron 版の titleError）。`taken` は、同じフォルダに同じタイトルがあるか
/// （大文字・小文字と前後の空白は区別しない）
pub(super) fn title_error(title: &str, taken: impl Fn(&str) -> bool) -> Option<String> {
    if let Some(e) = jade_core::save::memo_name_error(title) {
        return Some(e.to_owned());
    }
    taken(title).then(|| tr(TITLE_TAKEN).to_owned())
}

/// 重ならないタイトルにする（「タイトル (2)」「タイトル (3)」…。Electron 版の uniqueTitle）
fn unique_title(title: &str, taken: impl Fn(&str) -> bool) -> String {
    let mut t = title.to_owned();
    let mut n = 2;
    while taken(&t) {
        t = format!("{title} ({n})");
        n += 1;
    }
    t
}

impl JadeApp {
    /// Ctrl+S（どこで押しても、編集欄より先に受ける）: タイトルの欄を確かめてから保存する（Electron 版の saveMemo）。
    /// ・使えない文字・同じフォルダに同じタイトル → 保存せずに知らせて、タイトルの欄へ
    /// ・保存済みのメモでタイトルを変えた → 本文を保存してから名前を変え、[[旧い名前]] の書き換えを確かめる
    /// ・タイトルを空にした → 本文の 1 行目から重ならない名前を付ける
    /// それ以外は、そのまま編集欄の保存に任せる
    pub(super) fn capture_save(
        &mut self,
        _: &crate::editor::Save,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.check_title_before_save(window, cx);
    }

    /// 全体の Ctrl+S（SaveMemo。文脈を付けない割り当ては、本文・題の欄の Save より先に選ばれる）でも、同じく題を確かめる
    pub(super) fn capture_save_memo(
        &mut self,
        _: &SaveMemo,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.check_title_before_save(window, cx);
    }

    fn check_title_before_save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(doc) = &self.doc else {
            return;
        };
        let editor = doc.editor.clone();
        let (is_new, file, folder, body, input) = {
            let e = editor.read(cx);
            if e.is_image_tab() || help::is_help(&e.file) {
                return;
            }
            (
                e.is_new,
                e.file.clone(),
                e.folder.clone(),
                e.body_text().to_owned(),
                e.title_input().clone(),
            )
        };
        let typed = input.read(cx).text().trim().to_owned();
        let Some(vault) = self.vault.clone() else {
            return;
        };
        let taken = |t: &str| {
            let t = t.trim().to_lowercase();
            vault
                .memos()
                .iter()
                .any(|m| m.folder == folder && m.file != file && m.title.trim().to_lowercase() == t)
        };
        let fail = |this: &mut Self, err: String, window: &mut Window, cx: &mut Context<Self>| {
            this.notify_error(tf!(
                "{err}。\nタイトルを変えてから保存してください。",
                err = err
            ));
            window.focus(&input.focus_handle(cx));
            cx.stop_propagation();
            cx.notify();
        };
        if is_new {
            // 新しいメモ: 空なら編集欄が本文の 1 行目から決める
            if !typed.is_empty()
                && let Some(err) = title_error(&typed, taken)
            {
                fail(self, err, window, cx);
                return;
            }
            // 最初の保存を裏で書いている途中に題を変えた: 書き終えて一覧に入ってから、題の名前に変える（R162 の 3）。
            //   書き終えたときの名前（本文の 1 行目）で、打った題を上書きしない（editor/input.rs の finish_save）
            if !typed.is_empty()
                && let Some(saved) = editor.update(cx, |e, _| e.when_saved())
            {
                self.rename_after_first_save(editor, saved, window, cx);
            }
            return;
        }
        let Some(memo) = vault.find(&file).map(|i| &vault.memos()[i]) else {
            return;
        };
        let title = if typed.is_empty() {
            unique_title(&jade_core::save::file_stem_from_body(&body), taken)
        } else {
            typed
        };
        if title == memo.title {
            return;
        }
        if let Some(err) = title_error(&title, taken) {
            fail(self, err, window, cx);
            return;
        }
        cx.stop_propagation();
        editor.update(cx, |e, cx| e.save_if_dirty(cx));
        // 本文の保存を書き終えてから名前を変える（保存は裏で書く。画面のスレッドは塞がない。R162 の 3）
        match editor.update(cx, |e, _| e.when_saved()) {
            None => self.rename_after_save(&editor, &file, title, window, cx),
            Some(saved) => cx
                .spawn_in(window, async move |this, cx| {
                    let _ = saved.await;
                    let _ = this.update_in(cx, |this, window, cx| {
                        this.rename_after_save(&editor, &file, title, window, cx)
                    });
                })
                .detach(),
        }
    }

    /// 新しいメモの最初の保存を書き終え、一覧に入ってから、題の確かめ（名前の変更）をし直す。一覧に入るのを待つのは 5 秒まで
    ///   （画面のスレッドは塞がない。待つ間にほかのタブへ移ったら、し直さない）
    fn rename_after_first_save(
        &mut self,
        editor: Entity<Editor>,
        saved: futures::channel::oneshot::Receiver<()>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.spawn_in(window, async move |this, cx| {
            let _ = saved.await;
            for _ in 0..100 {
                let ready = this.update(cx, |this, cx| {
                    let e = editor.read(cx);
                    !e.is_new
                        && this
                            .vault
                            .as_ref()
                            .is_some_and(|v| v.find(&e.file).is_some())
                });
                match ready {
                    Ok(true) => break,
                    Ok(false) => {
                        cx.background_executor()
                            .timer(std::time::Duration::from_millis(50))
                            .await
                    }
                    Err(_) => return,
                }
            }
            let _ = this.update_in(cx, |this, window, cx| {
                if this.doc.as_ref().is_some_and(|d| d.editor == editor) && !editor.read(cx).is_new
                {
                    this.check_title_before_save(window, cx);
                }
            });
        })
        .detach();
    }

    /// 題の変更を、本文を保存した後に、ファイルの名前に反映する
    fn rename_after_save(
        &mut self,
        editor: &Entity<Editor>,
        file: &str,
        title: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // 本文を保存できなければ（外部で更新されたなど）、名前は変えない。理由は保存の知らせに出ている
        if editor.read(cx).body_dirty() {
            return;
        }
        if let Err(e) = self.rename_memo(file, &title, window, cx) {
            self.notify_error(e);
        }
        cx.notify();
    }
}

/// タグの名前の変更で書き換えられなかったメモの知らせ。`lines` は「フォルダ/題（理由）」
///   Electron 版の tagrename.js 121〜126 行（reportFailed）と同じく、件数と、1 行に 1 つ先頭の 10 件、残りの数
pub(super) fn rewrite_failed_text(lines: &[String]) -> String {
    let mut text = tf!("書き換えられなかったメモが{n}件あります。", n = lines.len());
    for l in lines.iter().take(10) {
        text.push('\n');
        text.push_str(l);
    }
    if lines.len() > 10 {
        text.push_str(&tf!("\n…他{n}件", n = lines.len() - 10));
    }
    text
}

/// メモの仮想パスを、知らせに出す「フォルダ/題」にする
///   Electron 版の `${m.folder}/${m.title}`（題は拡張子を除いたファイル名）
pub(super) fn memo_label(file: &str) -> String {
    file.strip_suffix(".md").unwrap_or(file).to_owned()
}

#[cfg(test)]
mod title_tests {
    use super::*;

    /// Electron 版の tagrename.js 121〜126 行（reportFailed）と同じく、件数と、1 行に 1 つ先頭の 10 件、残りの数
    #[test]
    fn rewrite_failed_text_follows_electron() {
        let lines: Vec<String> = (1..=12).map(|i| format!("Vault/m{i}（理由）")).collect();
        let want = format!(
            "書き換えられなかったメモが12件あります。\n{}\n…他2件",
            lines[..10].join("\n")
        );
        assert_eq!(rewrite_failed_text(&lines), want);
        assert_eq!(
            rewrite_failed_text(&lines[..1]),
            "書き換えられなかったメモが1件あります。\nVault/m1（理由）"
        );
        // 「フォルダ/題」（拡張子を除く。Electron 版の `${m.folder}/${m.title}`）
        assert_eq!(memo_label("Vault/案件/手順.md"), "Vault/案件/手順");
    }

    #[test]
    fn title_error_follows_electron() {
        let taken = |t: &str| t.eq_ignore_ascii_case("ある");
        assert_eq!(title_error("新しい名前", taken), None);
        assert_eq!(title_error("ある", taken).as_deref(), Some(TITLE_TAKEN));
        assert!(title_error("a/b", taken).is_some());
        assert!(title_error("末尾.", taken).is_some());
    }

    #[test]
    fn 削除できなかった文は_electron_版と同じ() {
        // editor.js 264 行（2 行目にエラーの文）
        assert_eq!(
            delete_failed_text("ごみ箱へ移せませんでした: 使用中です"),
            "削除できませんでした。\nごみ箱へ移せませんでした: 使用中です"
        );
    }

    #[test]
    fn unique_title_adds_number() {
        let names = ["メモ", "メモ (2)"];
        let taken = |t: &str| names.contains(&t);
        assert_eq!(unique_title("メモ", taken), "メモ (3)");
        assert_eq!(unique_title("別", taken), "別");
    }
}

/// E2E（app/e2e/areas/tagrename.rs）が読む、タグの名前を変える確認の画面の中身。描くもの（render_tag_rename）と同じ値を返す
pub(super) struct TagRenameView {
    pub(super) from: String,
    pub(super) children: Option<bool>,
    pub(super) summary: String,
    pub(super) msg: String,
    pub(super) skip: Vec<String>,
    pub(super) can_apply: bool,
}

impl TagRename {
    pub(super) fn e2e_view(&self, to: &str) -> TagRenameView {
        let to = to.trim().trim_start_matches('#');
        TagRenameView {
            from: self.from.clone(),
            children: self.children,
            summary: tag_rename::summary(&self.plan),
            msg: self.check.message(to).0,
            skip: self.plan.dirty.clone(),
            can_apply: self.check.can_apply() && !self.plan.targets.is_empty(),
        }
    }
}

#[cfg(test)]
mod save_gate_tests {
    /// 文脈を付けない割り当て（None）は、GPUI ではどの文脈の割り当てよりも先に選ばれる（keymap.rs の binding_enabled）。
    /// Ctrl+S を全体の SaveMemo に割り当てているなら、題の確かめも SaveMemo で受けていないと、題を変えた保存で名前が変わらない
    #[test]
    fn global_ctrl_s_goes_through_title_check() {
        let src = include_str!("mod.rs");
        if src.contains(r#"KeyBinding::new("ctrl-s", SaveMemo, None)"#) {
            assert!(src.contains("Self::capture_save_memo"));
        }
    }
}
