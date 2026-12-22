//! フォルダの操作と、一覧の中の名前の欄。出典は Electron 版の renderer/list.js（名前の欄 288〜370 行・
//! フォルダの削除 792〜805 行・右クリック 838〜925 行）、renderer/folders.js（nameError・renameFolder・deleteFolder）、
//! main/vault.js（makeDir・renameDir・trash）。
//! - フォルダの右クリック・一覧の何も無い所の右クリックの項目は `folder_entries`・`blank_entries` が組み、
//!   tools/menus/electron-menus.json（Electron 版から取り出したもの）とテストで比べる
//! - 新しいメモ・新しいフォルダ・フォルダの名前の変更は、一覧の中に名前の欄を出して受ける（Electron 版の startInput）

use super::ctx_menu::Entry;
use super::menus::template_entry;
use super::*;
use crate::i18n::{tf, tr};
use crate::icons::Icon;
use crate::text_input::InputEvent;

/// 右クリックの項目を押したときの動き（対象のフォルダの仮想パスを持つ）
#[derive(Clone)]
pub(super) enum FolderAct {
    NewMemo(String),
    Template(usize, String),
    TemplateSettings,
    NewFolder(String),
    Import(String),
    Export(String),
    Reload(String),
    Reveal(String),
    BoxOpen(String),
    BoxCopy(String),
    CopyPath(String),
    Unhide(String),
    AiGuide(String),
    RemoveRoot(String),
    Rename(String),
    Hide(String),
    Delete(String),
    /// 何も無い所の「フォルダを開く…」
    OpenRoot,
}

/// フォルダの右クリックのための、フォルダの様子
pub(super) struct FolderMenuInfo {
    pub path: String,
    pub is_root: bool,
    /// Box Drive の中のフォルダか
    pub boxed: bool,
    /// テンプレート（メモの番号と名前。テンプレートフォルダを選んでいなければ None）
    pub templates: Option<Vec<(usize, String)>>,
    /// このフォルダの中で隠したフォルダ（仮想パス）
    pub hidden_inside: Vec<String>,
}

/// フォルダの右クリックの項目（list.js 852〜880 行と同じ並び）
pub(super) fn folder_entries(info: &FolderMenuInfo) -> Vec<Entry<FolderAct>> {
    let p = &info.path;
    let mut out = vec![
        Entry::item(
            tr("新規メモを追加"),
            Icon::FilePlus,
            FolderAct::NewMemo(p.clone()),
        ),
        template_entry(
            &info.templates,
            |t| FolderAct::Template(t, p.clone()),
            FolderAct::TemplateSettings,
        ),
        Entry::item(
            tr("ここに新しいフォルダ"),
            Icon::FolderPlus,
            FolderAct::NewFolder(p.clone()),
        ),
        Entry::Sep,
        Entry::item(
            tr("ここにファイルを取込"),
            Icon::Upload,
            FolderAct::Import(p.clone()),
        ),
        Entry::item(
            tr("このフォルダを出力"),
            Icon::Download,
            FolderAct::Export(p.clone()),
        ),
        Entry::Sep,
        Entry::item(
            tr("再読み込み"),
            Icon::RefreshCw,
            FolderAct::Reload(p.clone()),
        ),
        Entry::item(
            tr("エクスプローラーで開く"),
            Icon::Open,
            FolderAct::Reveal(p.clone()),
        ),
    ];
    // Box は「エクスプローラーで開く」の後（拡張機能の extRevealItems。メモの右クリックと同じ 2 つ）
    if info.boxed {
        out.push(Entry::item(
            tr("Box.com で表示"),
            Icon::Globe,
            FolderAct::BoxOpen(p.clone()),
        ));
        out.push(Entry::item(
            tr("Box のリンクをコピー"),
            Icon::Link,
            FolderAct::BoxCopy(p.clone()),
        ));
    }
    out.push(Entry::item(
        tr("パスのコピー"),
        Icon::Copy,
        FolderAct::CopyPath(p.clone()),
    ));
    // このフォルダの中で隠したフォルダを再表示する（list.js の unhideItems。下の段に、フォルダからの相対パス）
    if !info.hidden_inside.is_empty() {
        out.push(Entry::sub(
            tf!(
                "隠したフォルダを再表示（{n}）",
                n = info.hidden_inside.len()
            ),
            Icon::Eye,
            info.hidden_inside
                .iter()
                .map(|h| {
                    let shown = h.strip_prefix(&format!("{p}/")).unwrap_or(h);
                    Entry::item(shown, Icon::Folder, FolderAct::Unhide(h.clone()))
                })
                .collect(),
        ));
    }
    // ルート（開いたフォルダ）は、名前の変更・削除の代わりに、サイドバーから外せる
    if info.is_root {
        out.push(Entry::item(
            tr("AI 向けの書式ガイドを置く（AGENTS.md）"),
            Icon::FilePlus,
            FolderAct::AiGuide(p.clone()),
        ));
        out.push(Entry::item(
            tr("サイドバーから外す"),
            Icon::X,
            FolderAct::RemoveRoot(p.clone()),
        ));
    } else {
        out.push(Entry::item(
            tr("名前を変更"),
            Icon::Edit,
            FolderAct::Rename(p.clone()),
        ));
        out.push(Entry::item(
            tr("このフォルダを隠す"),
            Icon::EyeOff,
            FolderAct::Hide(p.clone()),
        ));
        out.push(Entry::danger(
            tr("フォルダを削除"),
            Icon::Trash,
            FolderAct::Delete(p.clone()),
        ));
    }
    out
}

/// 一覧の何も無い所の右クリックの項目（list.js 909〜921 行）。`root` は作る先（最初に開いたフォルダ。無ければ None）
pub(super) fn blank_entries(
    root: Option<&str>,
    templates: &Option<Vec<(usize, String)>>,
) -> Vec<Entry<FolderAct>> {
    let mut out = vec![Entry::item(
        tr("フォルダを開く…"),
        Icon::FolderOpen,
        FolderAct::OpenRoot,
    )];
    if let Some(root) = root {
        let r = root.to_owned();
        out.extend([
            Entry::Sep,
            Entry::item(
                tr("新規メモを追加"),
                Icon::FilePlus,
                FolderAct::NewMemo(r.clone()),
            ),
            template_entry(
                templates,
                |t| FolderAct::Template(t, r.clone()),
                FolderAct::TemplateSettings,
            ),
            Entry::item(
                tf!("新しいフォルダ（{root}）", root = root),
                Icon::FolderPlus,
                FolderAct::NewFolder(r.clone()),
            ),
            Entry::Sep,
            Entry::item(tr("ファイルを取込"), Icon::Upload, FolderAct::Import(r)),
        ]);
    }
    out
}

/// フォルダの名前として使えなければ理由を返す（folders.js の nameError）。
/// `taken` は、同じ場所に同じ名前（大文字・小文字は区別しない）のフォルダかファイルがあるか
pub(super) fn folder_name_error(name: &str, taken: bool) -> Option<String> {
    if let Some(e) = jade_core::save::memo_name_error(name) {
        return Some(e.to_owned());
    }
    taken.then(|| tr("同じ名前のフォルダがあります").to_owned())
}

/// 仮想パス `p` が `dir` の中（`dir` 自身を含む）にあるか（folders.js の isInside）
/// フォルダを削除する前に聞く文（list.js 794 行）。`dirty` は中のメモの、保存していない変更のあるものの題
///   保存していない変更は、削除するとタブとともに失われる（ごみ箱には保存済みの中身だけが入る）ので、件数と題を書く。
///   Electron 版は書かない（前からある不具合）が、1 件のメモの削除（editor.js 256 行）と同じく知らせる
fn delete_folder_question(base: &str, memos: usize, dirty: &[String]) -> String {
    let what = if memos > 0 {
        tf!(
            "フォルダ「{base}」と、中のメモ{memos}件を削除しますか？",
            base = base,
            memos = memos
        )
    } else {
        tf!("フォルダ「{base}」を削除しますか？", base = base)
    };
    if dirty.is_empty() {
        return tf!("{what}\n（ごみ箱へ移します）", what = what);
    }
    tf!(
        "{what}\n保存していない変更のあるメモ {n} 件（{titles}）の変更は失われます。\n（ごみ箱へ移します。保存済みの内容はごみ箱から戻せます）",
        what = what,
        n = dirty.len(),
        titles = dirty.join(crate::i18n::list_sep())
    )
}

/// 保存前の新しいメモの置き場所（フォルダの仮想パス）を、フォルダの名前の変更・削除に合わせて付け替える先。
///   `to` が None なら削除で、消したフォルダの親へ移す（親が無い一番上のフォルダは付け替えない）。付け替えないなら None
fn rehomed_folder(folder: &str, from: &str, to: Option<&str>) -> Option<String> {
    if !is_inside(folder, from) {
        return None;
    }
    match to {
        Some(to) => Some(moved(folder, from, to)),
        None => from.rsplit_once('/').map(|(parent, _)| parent.to_owned()),
    }
}

fn is_inside(p: &str, dir: &str) -> bool {
    p == dir || p.starts_with(&format!("{dir}/"))
}

/// `dir` の中のパスを `to` の中へ付け替える（`dir` の外はそのまま。renameFolder の move）
fn moved(p: &str, dir: &str, to: &str) -> String {
    if is_inside(p, dir) {
        format!("{to}{}", &p[dir.len()..])
    } else {
        p.to_owned()
    }
}

/// 一覧の中の名前の欄
pub(super) struct TreeInput {
    /// 作る先のフォルダ（名前の変更では、変えるフォルダの親）
    pub parent: String,
    /// 名前を変えるフォルダ（新しいメモ・フォルダなら None）
    pub rename: Option<String>,
    /// フォルダの欄か（新しいメモの欄なら false）
    pub folder: bool,
    pub input: Entity<TextInput>,
    _subscriptions: [Subscription; 2],
}

impl JadeApp {
    /// 新しいメモ・フォルダを作る先（選択中のフォルダ。無ければ最初のフォルダ。list.js の state.focusFolder || defaultRoot()）
    fn focus_folder(&self) -> Option<String> {
        self.focus_folder
            .get()
            .map(str::to_owned)
            .or_else(|| self.roots.first().map(|r| r.name.clone()))
    }

    /// コマンドパレットの「新規メモ（名前を決めて作成）」「新規フォルダ」（palette.js 49・53 行）
    pub(super) fn start_new_named(
        &mut self,
        folder: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match self.focus_folder() {
            Some(parent) => self.start_tree_input(parent, None, folder, window, cx),
            None => self.ask_open_root(window, cx),
        }
    }

    /// フォルダを 1 つも開いていなければ、開くか聞く（list.js の askOpenRoot）
    pub(super) fn ask_open_root(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let answer = self.ask(
            tr("メモを置くフォルダがまだありません。\nフォルダを選んで、サイドバーに開きますか？"),
            &[tr("フォルダを開く"), tr("キャンセル")],
            false,
            window,
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(0) = answer.await {
                let _ = this.update_in(cx, |this, window, cx| this.pick_root(window, cx));
            }
        })
        .detach();
    }

    /// 一覧に名前の欄を出す（list.js の startInput）。サイドバーを開き、作る先のフォルダまでを開いて、欄を選ぶ
    fn start_tree_input(
        &mut self,
        parent: String,
        rename: Option<String>,
        folder: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // 前の欄が残っていれば、先に確定する（list.js の onContextMenu）
        self.commit_tree_input(window, cx);
        if self.tree_input.is_some() {
            return;
        }
        self.reveal_sidebar();
        let mut cur = parent.as_str();
        loop {
            self.collapsed.remove(cur);
            match cur.rsplit_once('/') {
                Some((up, _)) => cur = up,
                None => break,
            }
        }
        // 検索中はツリーが出ていないので、検索を消す
        if !self.search.read(cx).text().is_empty() {
            self.search.update(cx, |s, cx| s.set_text("", cx));
        }
        let placeholder = if folder {
            tr("フォルダ名")
        } else {
            tr("ファイル名")
        };
        let first = rename
            .as_deref()
            .and_then(|p| p.rsplit('/').next())
            .unwrap_or_default()
            .to_owned();
        let input = cx.new(|cx| {
            let mut input = TextInput::new(placeholder, cx);
            // 一覧の中の名前の欄（style.css 170 行の li.inputrow input）
            input.set_side_row();
            input.set_text(first, cx);
            input.select_all_text(cx);
            input
        });
        let submit = cx.subscribe_in(&input, window, |this, _, ev: &InputEvent, window, cx| {
            if let InputEvent::Submitted = ev {
                this.commit_tree_input(window, cx);
            }
        });
        // ほかを押して欄から離れたら確定する（list.js の focusout）
        let blur = cx.on_blur(&input.focus_handle(cx), window, |this, window, cx| {
            this.commit_tree_input(window, cx)
        });
        window.focus(&input.focus_handle(cx));
        self.tree_input = Some(TreeInput {
            parent,
            rename,
            folder,
            input,
            _subscriptions: [submit, blur],
        });
        self.save_ui(cx);
        if let Some(vault) = self.vault.clone() {
            self.rebuild_tree(&vault);
        }
        if let Some(pos) = self
            .tree_rows
            .iter()
            .position(|r| matches!(r, TreeRow::Input { .. }))
        {
            self.list_scroll.scroll_to_item(pos, ScrollStrategy::Center);
        }
        cx.notify();
    }

    /// 名前の欄をやめる（Esc）
    pub(super) fn cancel_tree_input(&mut self, cx: &mut Context<Self>) {
        if self.tree_input.take().is_some()
            && let Some(vault) = self.vault.clone()
        {
            self.rebuild_tree(&vault);
            cx.notify();
        }
    }

    /// 名前の欄を確定する（list.js の commitInput）。名前が使えなければ、欄のままにして理由を出す
    fn commit_tree_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(t) = &self.tree_input else {
            return;
        };
        let had_focus = t.input.focus_handle(cx).is_focused(window);
        self.apply_tree_input(window, cx);
        // Enter で欄を閉じたときは、本文（メモを開いていなければアプリ全体）へフォーカスを戻す。
        // 欄の行が消えると、どこにもフォーカスが無くなり、Ctrl+Shift+P などのキーが効かなくなるため。
        // ほかを押して離れたときは、押した所のフォーカスのままにする
        if had_focus && self.tree_input.is_none() {
            self.focus_doc = true;
            cx.notify();
        }
    }

    fn apply_tree_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(t) = &self.tree_input else {
            return;
        };
        let name = t.input.read(cx).text().trim().to_owned();
        let (parent, rename, folder) = (t.parent.clone(), t.rename.clone(), t.folder);
        let base = rename
            .as_deref()
            .and_then(|p| p.rsplit('/').next())
            .unwrap_or_default();
        if name.is_empty() || name == base {
            self.cancel_tree_input(cx);
            return;
        }
        let Some(dir) = self.real_path(&parent) else {
            self.notify(tf!("フォルダの場所が分かりません: {path}", path = parent));
            self.cancel_tree_input(cx);
            return;
        };
        let result = if folder {
            // 大文字・小文字だけの変更は、同じフォルダなので重なりとみなさない（Windows）
            let case_only = name.to_lowercase() == base.to_lowercase();
            match folder_name_error(&name, dir.join(&name).exists() && !case_only) {
                Some(e) => Err(e),
                None => match &rename {
                    Some(from) => self.rename_folder(from, &format!("{parent}/{name}"), cx),
                    None => {
                        // 作るのも保存の列で（R162 の 3。親のフォルダの名前の変更などの後に、頼んだ順に作る）
                        let (since, new_dir) = (crate::save_queue::applied(), dir.join(&name));
                        let made = crate::save_queue::write(move || {
                            let fail =
                                |e: String| tf!("フォルダを作成できませんでした。\n{e}", e = e);
                            let dir = crate::save_queue::resolve(&new_dir, since)
                                .ok_or_else(|| fail(jade_core::save::missing_text().to_owned()))?;
                            std::fs::create_dir_all(dir).map_err(|e| fail(e.to_string()))
                        });
                        cx.spawn(async move |this, cx| {
                            let made = made
                                .await
                                .unwrap_or_else(|_| Err(crate::save_queue::gone_text().to_owned()));
                            let _ = this.update(cx, |this, cx| {
                                match made {
                                    Ok(()) => this.start_loading(cx),
                                    Err(e) => this.notify(e),
                                }
                                cx.notify();
                            });
                        })
                        .detach();
                        Ok(())
                    }
                },
            }
        } else {
            // 打った名前の末尾の .md は外す（list.js の titleOf）
            let title = name
                .strip_suffix(".md")
                .or_else(|| name.strip_suffix(".MD"))
                .unwrap_or(&name)
                .trim()
                .to_owned();
            match super::rename::title_error(&title, |t| dir.join(format!("{t}.md")).exists()) {
                Some(e) => Err(e),
                None => {
                    // 空のメモを作り、読み直した後に開く（作れなければその旨を出す。読み直しもここで始める）
                    self.tree_input = None;
                    self.create_linked_memo(&parent, &title, cx);
                    if let Some(vault) = self.vault.clone() {
                        self.rebuild_tree(&vault);
                    }
                    return;
                }
            }
        };
        match result {
            Ok(()) => {
                // 作った・名前を変えたフォルダを選ぶ（Electron 版 list.js 361 行）
                self.focus_folder.select(&format!("{parent}/{name}"));
                self.tree_input = None;
                self.start_loading(cx);
                if let Some(vault) = self.vault.clone() {
                    self.rebuild_tree(&vault);
                }
            }
            Err(e) => {
                self.notify(e);
                if let Some(t) = &self.tree_input {
                    window.focus(&t.input.focus_handle(cx));
                }
            }
        }
        cx.notify();
    }

    /// フォルダの名前を変える（folders.js の renameFolder・main/vault.js の renameDir）。
    /// 中のメモの開いているタブ・お気に入り・最近開いたメモ・閲覧専用・履歴は新しい場所へ付け替え、開閉・隠したフォルダも付け替える
    fn rename_folder(
        &mut self,
        from: &str,
        to: &str,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let src = self
            .real_path(from)
            .ok_or_else(|| tf!("フォルダの場所が分かりません: {path}", path = from))?;
        let dest = self
            .real_path(to)
            .ok_or_else(|| tf!("フォルダの場所が分かりません: {path}", path = to))?;
        // 名前の変更は保存の列で（R162 の 3）。先に頼んだ保存を古い道に書いてから動かし、後に頼んだ書き込みは新しい道に書く
        //   （save_queue::resolve）。列の外で動かすと、待っている保存が古い場所に作り直していた（レビューの重要 1）。
        //   一覧・編集欄の付け替えは、動かし終えた知らせで行う（finish_rename_folder）
        let (job_src, job_dest) = (src.clone(), dest.clone());
        let renamed = crate::save_queue::write(move || {
            crate::save_queue::moving(&job_src, Some(&job_dest), || {
                std::fs::rename(&job_src, &job_dest)
            })
            .map(|(seq, ())| seq)
            .map_err(|e| tf!("フォルダを名前変更できませんでした。\n{e}", e = e))
        });
        let (from, to) = (from.to_owned(), to.to_owned());
        cx.spawn(async move |this, cx| {
            let renamed = renamed
                .await
                .unwrap_or_else(|_| Err(crate::save_queue::gone_text().to_owned()));
            let _ = this.update(cx, |this, cx| {
                match renamed {
                    Ok(seq) => {
                        this.finish_rename_folder(&from, &to, &src, &dest, cx);
                        crate::save_queue::note_applied(seq);
                        this.start_loading(cx);
                    }
                    Err(e) => this.notify(e),
                }
                cx.notify();
            });
        })
        .detach();
        Ok(())
    }

    /// フォルダの名前を変え終えた: 中のメモの開いているタブ・お気に入り・最近開いたメモ・閲覧専用・履歴を新しい場所へ付け替え、
    /// 開閉・隠したフォルダも付け替える
    fn finish_rename_folder(
        &mut self,
        from: &str,
        to: &str,
        src: &std::path::Path,
        dest: &std::path::Path,
        cx: &mut Context<Self>,
    ) {
        let _span = crate::jank::span("フォルダの名前の変更を書き終えた");
        let inside: Vec<String> = self
            .vault
            .as_ref()
            .map(|v| {
                v.memos()
                    .iter()
                    .filter(|m| is_inside(&m.folder, from))
                    .map(|m| m.file.clone())
                    .collect()
            })
            .unwrap_or_default();
        for file in inside {
            let new_file = moved(&file, from, to);
            let old_path = src.join(file[from.len() + 1..].replace('/', "\\"));
            let new_path = dest.join(new_file[to.len() + 1..].replace('/', "\\"));
            let folder = new_file
                .rsplit_once('/')
                .map(|(f, _)| f.to_owned())
                .unwrap_or_default();
            self.relocate_file(&file, &new_file, &old_path, &new_path, Some(folder), cx);
        }
        self.rehome_new_memos(from, Some(to), cx);
        self.focus_folder.renamed(from, to);
        self.collapsed = self.collapsed.iter().map(|p| moved(p, from, to)).collect();
        self.hidden_folders = self
            .hidden_folders
            .iter()
            .map(|p| moved(p, from, to))
            .collect();
        self.dirs = self.dirs.iter().map(|p| moved(p, from, to)).collect();
        self.save_ui(cx);
    }

    /// 保存前の新しいメモを、名前を変えた・消したフォルダから付け替える（rehomed_folder）。
    ///   保存先は、保存のときに本文の 1 行目から決め直すので、仮の名前のまま新しいフォルダの中にする
    fn rehome_new_memos(&mut self, from: &str, to: Option<&str>, cx: &mut Context<Self>) {
        let moves: Vec<_> = self
            .editors
            .values()
            .filter_map(|o| {
                let e = o.editor.read(cx);
                if !e.is_new {
                    return None;
                }
                let folder = rehomed_folder(&e.folder, from, to)?;
                let dir = self.real_path(&folder)?;
                Some((
                    o.editor.clone(),
                    e.file.clone(),
                    dir.join("無題.md"),
                    folder,
                ))
            })
            .collect();
        for (editor, file, path, folder) in moves {
            editor.update(cx, |e, _| e.moved(file, path, folder));
        }
    }

    /// フォルダを削除する前に確かめる（list.js の confirmDeleteFolder）
    fn confirm_delete_folder(&mut self, path: String, window: &mut Window, cx: &mut Context<Self>) {
        let n = self.vault.as_ref().map_or(0, |v| {
            v.memos()
                .iter()
                .filter(|m| is_inside(&m.folder, &path))
                .count()
        });
        let base = path.rsplit('/').next().unwrap_or(&path);
        // 中のメモの、保存していない変更のあるタブ（削除するとタブを閉じ、変更は下書きからも消える）
        let mut dirty: Vec<String> = self
            .editors
            .iter()
            .filter(|(f, o)| is_inside(f, &path) && o.editor.read(cx).is_dirty())
            .map(|(f, _)| {
                let name = f.rsplit('/').next().unwrap_or(f);
                name.strip_suffix(".md").unwrap_or(name).to_owned()
            })
            .collect();
        dirty.sort();
        // 元に戻せない操作なので、主のボタンを赤にする（list.js 794 行の danger）
        let answer = self.ask(
            delete_folder_question(base, n, &dirty),
            &[tr("削除する"), tr("キャンセル")],
            true,
            window,
            cx,
        );
        cx.spawn(async move |this, cx| {
            if let Ok(0) = answer.await {
                let _ = this.update(cx, |this, cx| this.delete_folder(&path, cx));
            }
        })
        .detach();
    }

    /// フォルダを中のメモ・下のフォルダごとごみ箱へ移し、中のメモのタブを閉じる（folders.js の deleteFolder）。
    /// ごみ箱へ移す OS の呼び出しは遅いので、画面のスレッドでは待たない（R116。rename.rs の delete_memo と同じ）
    fn delete_folder(&mut self, path: &str, cx: &mut Context<Self>) {
        let Some(dir) = self.real_path(path) else {
            self.notify(tf!("フォルダの場所が分かりません: {path}", path = path));
            cx.notify();
            return;
        };
        // 移している途中に、同じフォルダをもう一度消そうとした: 重ねない（rename.rs の delete_memo と同じ）
        if !self.deleting.insert(path.to_owned()) {
            return;
        }
        // 中のメモのタブ（保存前の新しいメモも）は、移し始める前に外す（移している間に保存した中身が、ごみ箱へ行かないように。
        //   delete_memo と同じ）。外した編集欄は持っておき、移せなければ同じ所へ戻す（後に外した物から戻すと、元の並びになる）
        let inside: Vec<String> = self
            .editors
            .keys()
            .filter(|f| is_inside(f, path))
            .cloned()
            .collect();
        let detached: Vec<_> = inside
            .iter()
            .filter_map(|f| self.detach_tab(f, cx))
            .collect();
        // 移している途中に終わらない（quit.rs）
        self.begin_writes();
        let path = path.to_owned();
        cx.spawn(async move |this, cx| {
            // ごみ箱へ移すのは保存の列で（R162 の 3。メモの削除と同じ）。先に頼んだ保存を書いてから、フォルダごと移す
            let moved = crate::save_queue::write(move || {
                crate::save_queue::moving(&dir, None, || crate::delete::to_trash(&dir))
                    .map(|(seq, ())| seq)
            })
            .await
            .unwrap_or_else(|_| Err(crate::save_queue::gone_text().to_owned()));
            let _ = this.update(cx, |this, cx| {
                this.deleting.remove(&path);
                match moved {
                    Ok(seq) => {
                        this.finish_delete_folder(&path, cx);
                        crate::save_queue::note_applied(seq);
                    }
                    Err(e) => {
                        // 移せなかった: 外したタブを同じ所へ戻す（ファイルはそのまま残っている）
                        for t in detached.into_iter().rev() {
                            this.restore_tab(t, cx);
                        }
                        this.notify(tf!("フォルダを削除できませんでした。\n{e}", e = e));
                        cx.notify();
                    }
                }
                this.after_writes(cx);
            });
        })
        .detach();
    }

    /// フォルダをごみ箱へ移し終えた後の片付け
    fn finish_delete_folder(&mut self, path: &str, cx: &mut Context<Self>) {
        let _span = crate::jank::span("フォルダの削除を書き終えた");
        let inside: Vec<String> = self
            .editors
            .keys()
            .filter(|f| is_inside(f, path))
            .cloned()
            .collect();
        for file in inside {
            self.detach_tab(&file, cx);
        }
        self.close_emptied_pane(cx);
        self.rehome_new_memos(path, None, cx);
        self.focus_folder.removed(path);
        self.collapsed.retain(|p| !is_inside(p, path));
        self.hidden_folders.retain(|p| !is_inside(p, path));
        self.dirs.retain(|p| !is_inside(p, path));
        self.notify(tf!("ごみ箱へ移しました: {path}", path = path));
        self.save_ui(cx);
        self.start_loading(cx);
        cx.notify();
    }

    /// フォルダの場所（実際のパス）をコピーする
    fn copy_folder_path(&mut self, path: &str, cx: &mut Context<Self>) {
        let Some(dir) = self.real_path(path) else {
            return;
        };
        let text = dir.display().to_string();
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(text.clone()));
        self.notify(tf!("パスをコピーしました: {text}", text = text));
    }

    /// 読み直す（全ルート。更新日時と大きさが同じファイルは読まない）。押した後に始まる読み直しが終わったら知らせる
    ///   （loading.rs の notify_reloaded。続けて押したら、最後のフォルダの名前で 1 回）
    fn reload_folder(&mut self, path: &str, cx: &mut Context<Self>) {
        let name = path.rsplit('/').next().unwrap_or(path).to_owned();
        let (before, was) = (self.load_seq, self.reloading);
        self.start_loading(cx);
        let wait = super::busy::reload_to_wait(before, was, self.load_seq);
        self.reload_notice = Some((wait, name));
    }

    /// フォルダをエクスプローラーで開く
    fn reveal_folder(&mut self, path: &str) {
        let Some(dir) = self.real_path(path) else {
            return;
        };
        // E2E のときは開かずに記録する（e2e_outside.rs）
        if crate::e2e_outside::opened("reveal", &dir.display().to_string()) {
            return;
        }
        if let Err(e) = std::process::Command::new("explorer").arg(&dir).spawn() {
            self.notify(tf!("フォルダを開けませんでした。\n{e}", e = e));
        }
    }

    fn run_folder_act(&mut self, act: FolderAct, window: &mut Window, cx: &mut Context<Self>) {
        match act {
            FolderAct::NewMemo(p) => self.new_memo_at(p, window, cx),
            FolderAct::Template(t, p) => self.new_from_template(t, p, window, cx),
            FolderAct::TemplateSettings => {
                self.open_settings_page(crate::pref_items::Page::Memo, window, cx)
            }
            FolderAct::NewFolder(p) => self.start_tree_input(p, None, true, window, cx),
            FolderAct::Rename(p) => {
                let parent = p
                    .rsplit_once('/')
                    .map(|(up, _)| up.to_owned())
                    .unwrap_or_default();
                self.start_tree_input(parent, Some(p), true, window, cx)
            }
            FolderAct::Import(p) => self.pick_import(Some(p), cx),
            FolderAct::Export(p) => self.export_folder(p, window, cx),
            FolderAct::Reload(p) => self.reload_folder(&p, cx),
            FolderAct::Reveal(p) => self.reveal_folder(&p),
            FolderAct::BoxOpen(p) => {
                if let Some(dir) = self.real_path(&p) {
                    self.open_in_box(dir, cx);
                }
            }
            FolderAct::BoxCopy(p) => {
                if let Some(dir) = self.real_path(&p) {
                    self.copy_box_url(dir, cx);
                }
            }
            FolderAct::CopyPath(p) => self.copy_folder_path(&p, cx),
            FolderAct::Unhide(p) => self.unhide_folder(&p, cx),
            FolderAct::AiGuide(p) => self.place_ai_guide(p, window, cx),
            FolderAct::RemoveRoot(p) => self.confirm_remove_root(p, window, cx),
            FolderAct::Hide(p) => self.hide_folder(&p, cx),
            FolderAct::Delete(p) => self.confirm_delete_folder(p, window, cx),
            FolderAct::OpenRoot => self.pick_root(window, cx),
        }
        cx.notify();
    }

    /// フォルダの行の右クリックのメニュー
    pub(super) fn render_folder_menu(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let (pos, path, is_root) = self.folder_menu.clone()?;
        let info = FolderMenuInfo {
            boxed: self
                .real_path(&path)
                .is_some_and(|p| crate::box_link::is_in_box(&p)),
            templates: self.template_list(),
            hidden_inside: crate::tree::hidden_inside(&self.hidden_folders, &path)
                .into_iter()
                .cloned()
                .collect(),
            path,
            is_root,
        };
        Some(self.render_ctx_menu(
            pos,
            folder_entries(&info),
            Self::run_folder_act,
            |this| this.folder_menu = None,
            cx,
        ))
    }

    /// 一覧の何も無い所を右クリックした（行の右クリックでメニューを決めていれば、そちらを出す）
    pub(super) fn open_blank_menu(&mut self, pos: Point<Pixels>, cx: &mut Context<Self>) {
        if self.folder_menu.is_some() || self.memo_menu.is_some() || self.file_menu.is_some() {
            return;
        }
        // 何も無い所の右クリックは、フォルダの選択を外す（Electron 版 list.js 908 行）
        self.focus_folder.clear();
        self.blank_menu = Some(pos);
        cx.notify();
    }

    /// 一覧の何も無い所の右クリックのメニュー
    pub(super) fn render_blank_menu(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let pos = self.blank_menu?;
        let root = self.roots.first().map(|r| r.name.as_str());
        Some(self.render_ctx_menu(
            pos,
            blank_entries(root, &self.template_list()),
            Self::run_folder_act,
            |this| this.blank_menu = None,
            cx,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::super::ctx_menu::labels;
    use super::*;
    use serde_json::Value;

    /// フォルダの名前を変えたら、そのフォルダ（と下のフォルダ）の保存前の新しいメモも新しい名前の中へ移す。
    /// 削除したら、消したフォルダの親へ移す（どちらも、保存したときに古い・消したフォルダを作り直さないため。folders.js 87〜94 行）
    #[test]
    fn new_memos_follow_renamed_or_deleted_folder() {
        let r = |f: &str| rehomed_folder(f, "Vault/案件A", Some("Vault/案件B"));
        assert_eq!(r("Vault/案件A").as_deref(), Some("Vault/案件B"));
        assert_eq!(r("Vault/案件A/議事").as_deref(), Some("Vault/案件B/議事"));
        assert_eq!(r("Vault/案件AB"), None);
        assert_eq!(r("Vault"), None);
        let d = |f: &str| rehomed_folder(f, "Vault/案件A", None);
        assert_eq!(d("Vault/案件A").as_deref(), Some("Vault"));
        assert_eq!(d("Vault/案件A/議事").as_deref(), Some("Vault"));
        assert_eq!(d("Vault/案件AB"), None);
    }

    /// 中に保存していない変更のあるメモがあれば、削除の確認の文でその件数と題を知らせる
    /// （削除するとタブを閉じ、変更は下書きからも消える。1 件のメモの削除は rename.rs で同じく確かめる）
    #[test]
    fn delete_folder_question_names_unsaved_memos() {
        assert_eq!(
            delete_folder_question("案件A", 3, &[]),
            "フォルダ「案件A」と、中のメモ3件を削除しますか？\n（ごみ箱へ移します）"
        );
        let q = delete_folder_question("案件A", 3, &["見積".to_owned(), "議事録".to_owned()]);
        assert!(
            q.contains("保存していない変更のあるメモ 2 件（見積、議事録）の変更は失われます"),
            "{q}"
        );
    }

    /// Electron 版の右クリックのメニュー（node tools/menus/electron-menus.js で取り出した物）
    fn electron(name: &str) -> Value {
        let all: Value =
            serde_json::from_str(include_str!("../../../../tools/menus/electron-menus.json"))
                .unwrap();
        all[name].clone()
    }

    /// 取り出したときの Electron 版のフォルダ（テンプレートフォルダは選んでいない・隠したフォルダなし・Box の外）
    fn info(path: &str, is_root: bool) -> FolderMenuInfo {
        FolderMenuInfo {
            path: path.into(),
            is_root,
            boxed: false,
            templates: None,
            hidden_inside: Vec::new(),
        }
    }

    /// Electron 版の並びに、「エクスプローラーで開く」の直前へ「再読み込み」を 1 つ足したもの
    /// （Electron 版より足した所。Box Drive が後から足したファイルを、窓を切り替えずに拾うため）
    fn with_reload(electron_menu: Value) -> Value {
        let mut items = electron_menu.as_array().unwrap().clone();
        let at = items
            .iter()
            .position(|l| l == "エクスプローラーで開く")
            .unwrap();
        items.insert(at, Value::from("再読み込み"));
        Value::Array(items)
    }

    #[test]
    fn フォルダの右クリックは_electron_版に再読み込みを足したもの() {
        assert_eq!(
            labels(&folder_entries(&info("V/sub", false))),
            with_reload(electron("folder_row"))
        );
        assert_eq!(
            labels(&folder_entries(&info("V", true))),
            with_reload(electron("root_row"))
        );
    }

    /// 「再読み込み」は、Box の中のフォルダでも「エクスプローラーで開く」のすぐ上（Box の 2 項目は「エクスプローラーで開く」の後）
    #[test]
    fn 再読み込みはエクスプローラーで開くのすぐ上にある() {
        for (path, is_root, boxed) in [
            ("V/sub", false, false),
            ("V", true, false),
            ("V/Box", false, true),
        ] {
            let mut i = info(path, is_root);
            i.boxed = boxed;
            let l = labels(&folder_entries(&i));
            let l = l.as_array().unwrap();
            let at = l
                .iter()
                .position(|x| x == "エクスプローラーで開く")
                .unwrap();
            assert_eq!(l[at - 1], "再読み込み", "{path}: {l:?}");
            assert_eq!(l[at - 2], "-", "{path}: 区切りの組の先頭にする");
        }
    }

    #[test]
    fn 何も無い所の右クリックは_electron_版と同じ() {
        // Electron 版の取り出しの Vault の名前は vault
        assert_eq!(
            labels(&blank_entries(Some("vault"), &None)),
            electron("blank")
        );
        // フォルダを開いていなければ「フォルダを開く…」だけ
        assert_eq!(
            labels(&blank_entries(None, &None)),
            serde_json::json!(["フォルダを開く…"])
        );
    }

    #[test]
    fn 隠したフォルダがあれば再表示の下の段を出す() {
        let mut i = info("V/a", false);
        i.hidden_inside = vec!["V/a/b".into(), "V/a/c/d".into()];
        let l = labels(&folder_entries(&i));
        assert!(l.as_array().unwrap().contains(
            &serde_json::json!({"label": "隠したフォルダを再表示（2）", "sub": ["b", "c/d"]})
        ));
    }

    #[test]
    fn フォルダの名前の確かめ() {
        assert_eq!(folder_name_error("新しい", false), None);
        assert_eq!(
            folder_name_error("a/b", false).as_deref(),
            // Electron 版の folders.js 55 行も state.js 104 行の NAME_CHARS_MSG を使う
            Some("\\ / : * ? \" < > | は使えません（末尾の「.」も不可）")
        );
        assert_eq!(
            folder_name_error("ある", true).as_deref(),
            Some("同じ名前のフォルダがあります")
        );
        assert_eq!(
            folder_name_error("  ", false).as_deref(),
            Some("名前を入力してください")
        );
    }

    #[test]
    fn 名前を変えたフォルダの中だけを付け替える() {
        assert_eq!(moved("V/a/b.md", "V/a", "V/x"), "V/x/b.md");
        assert_eq!(moved("V/a", "V/a", "V/x"), "V/x");
        assert_eq!(moved("V/ab/c.md", "V/a", "V/x"), "V/ab/c.md");
        assert!(is_inside("V/a/b", "V/a"));
        assert!(!is_inside("V/ab", "V/a"));
    }
}
