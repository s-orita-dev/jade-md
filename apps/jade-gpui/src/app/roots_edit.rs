//! 開くフォルダ（ルート）の追加・削除（Electron 版の list.js と main/vault.js の openRoot・closeRoot）。
//! - 「フォルダを開く…」（一覧の何も無い所の右クリック・コマンドパレット）: フォルダを選んでサイドバーに足す。ドライブ直下は、中の「Jade」フォルダ（無ければ作る）を使うか確かめる
//! - ルートの行の右クリック →「サイドバーから外す」: フォルダ・ファイルはそのまま残る
//! - 選んだフォルダは jade-gpui の ui-state.json に覚える（Electron 版の roots.json には書かない）。
//!   引数でフォルダを渡して起動したときは、変えても覚えない（その回だけ）

use std::path::PathBuf;

use super::*;
use crate::i18n::{n_, tf, tr};
use crate::roots::{self, Root};

impl JadeApp {
    /// 「フォルダを開く…」: フォルダを選ぶ画面を出す
    pub(super) fn pick_root(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // 窓は file_pick.rs で開く（持ち主は Jade のウィンドウ）
        cx.spawn_in(window, async move |this, cx| {
            let opts = crate::file_pick::Open {
                folders: true,
                ok_label: Some(tr("サイドバーに開くフォルダを選択")),
                ..Default::default()
            };
            let Ok(Some(paths)) = crate::file_pick::pick_open(opts) else {
                return; // やめた・選べなかった
            };
            let Some(dir) = paths.into_iter().next() else {
                return;
            };
            let _ = this.update_in(cx, |this, window, cx| this.add_root_dir(dir, window, cx));
        })
        .detach();
    }

    /// 選んだフォルダを足す。ドライブ直下なら、中の「Jade」フォルダを使うか確かめる（Electron 版と同じ）
    fn add_root_dir(&mut self, dir: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if !roots::is_drive_root(&dir) {
            return self.push_root(dir, cx);
        }
        let sub = dir.join(roots::DRIVE_SUBDIR);
        // Electron 版の main/vault.js 38〜45 行と同じ文とボタン（Electron 版は OS の窓だが、ここでは使わない。app/ask.rs）
        let use_label = tf!("{path} を使う", path = sub.display());
        let answer = self.ask(
            tf!(
                "ドライブ直下は開けません。\nドライブ全体を読み込むと、メモ以外の .md まで一覧に出てしまうためです。\n代わりに「{path}」フォルダ（無ければ作成）を使いますか？",
                path = sub.display()
            ),
            &[use_label.as_str(), tr("キャンセル")],
            false,
            window,
            cx,
        );
        cx.spawn(async move |this, cx| {
            if let Ok(0) = answer.await {
                let _ = this.update(cx, |this, cx| match std::fs::create_dir_all(&sub) {
                    Ok(()) => this.push_root(sub, cx),
                    Err(e) => {
                        this.notify(tf!("フォルダを作れませんでした: {e}", e = e));
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }

    fn push_root(&mut self, dir: PathBuf, cx: &mut Context<Self>) {
        match roots::new_root(&self.roots, &dir) {
            Ok(root) => {
                // 知らせは読み終えてから、中のメモの数を添えて出す（Electron 版の vault.js 174・175 行。loading.rs）
                self.opened_root = Some(root.name.clone());
                // 開いたフォルダを選ぶ（Electron 版 vault.js 172 行）
                self.focus_folder.select(&root.name);
                let mut list = self.roots.clone();
                list.push(root);
                self.set_roots(list, cx);
            }
            Err(e) => {
                self.notify(e);
                cx.notify();
            }
        }
    }

    /// 「サイドバーから外す」の前に確かめる（Electron 版の vault.js 219〜221 行と同じ文とボタン）。
    /// 中のメモに未保存の編集があれば、その件数を添えて危ない操作として確かめ、外すと破棄する（Electron 版と同じ）
    pub(super) fn confirm_remove_root(
        &mut self,
        name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let prefix = format!("{name}/");
        let dirty = self
            .editors
            .iter()
            .filter(|(file, o)| file.starts_with(&prefix) && o.editor.read(cx).is_dirty())
            .count();
        let answer = self.ask(
            remove_root_message(&name, dirty),
            &[tr("サイドバーから外す"), tr("キャンセル")],
            dirty > 0,
            window,
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(0) = answer.await {
                let _ = this.update(cx, |this, cx| this.remove_root(&name, cx));
            }
        })
        .detach();
    }

    /// ルートをサイドバーから外す（確かめた後。中のメモのタブは、未保存の編集ごと閉じる）
    pub(super) fn remove_root(&mut self, name: &str, cx: &mut Context<Self>) {
        self.focus_folder.root_closed(name);
        let prefix = format!("{name}/");
        // そのフォルダのメモのタブを閉じる
        let open: Vec<String> = self
            .editors
            .keys()
            .filter(|f| f.starts_with(&prefix))
            .cloned()
            .collect();
        for file in open {
            if let Some(o) = self.editors.remove(&file) {
                self.tabs.close(&o.editor);
                if self.doc.as_ref().is_some_and(|d| d.editor == o.editor) {
                    self.doc = None;
                }
            }
        }
        // 読み込みのキャッシュも消す（開き直したら全件を読む。Electron 版と同じ）
        if let Some(root) = self.roots.iter().find(|r| r.name == name) {
            crate::scan_cache::remove(root);
        }
        let list: Vec<Root> = self
            .roots
            .iter()
            .filter(|r| r.name != name)
            .cloned()
            .collect();
        self.notify(tf!(
            "サイドバーから外しました: {name}（フォルダとファイルはそのまま残ります）",
            name = name
        ));
        self.set_roots(list, cx);
    }

    /// 開くフォルダを変えて、読み直す
    fn set_roots(&mut self, list: Vec<Root>, cx: &mut Context<Self>) {
        self.roots = list;
        if !self.roots_from_args {
            self.ui_roots = Some(
                self.roots
                    .iter()
                    .map(|r| (r.name.clone(), r.dir.clone()))
                    .collect(),
            );
        }
        self.caches.clear();
        if self.roots.is_empty() {
            // 監視をやめる（古い監視の始め直しも、監視が替わったのを見て止まる。loading.rs の retry_watching）
            self.watcher = None;
            self.vault = None;
            self.load = Load::Failed(tr(NO_ROOTS).into());
        } else {
            if self.vault.is_none() {
                self.load = Load::Loading;
            }
            // フォルダの監視も、新しいフォルダの並びで始め直す
            self.start_watching(cx);
            self.start_loading(cx);
        }
        self.save_ui(cx);
        cx.notify();
    }

    /// 一覧の並び順を切り替える（名前順 ⇔ 更新日時の新しい順）
    pub(super) fn toggle_sort(&mut self, cx: &mut Context<Self>) {
        self.sort_key = self.sort_key.next();
        self.notify(tf!("並び順: {key}", key = self.sort_key.label()));
        self.refresh_list(cx);
    }

    /// フォルダを一覧から隠す（確認なし。ディスクのフォルダはそのまま。Electron 版と同じ）
    pub(super) fn hide_folder(&mut self, path: &str, cx: &mut Context<Self>) {
        self.hidden_folders = crate::tree::hide_folder(&self.hidden_folders, path);
        self.focus_folder.removed(path);
        self.rebuild_shown(cx);
        self.notify(tf!(
            "一覧から隠しました: {path}（親のフォルダの右クリックで再表示できます）",
            path = path
        ));
        self.refresh_list(cx);
    }

    pub(super) fn unhide_folder(&mut self, path: &str, cx: &mut Context<Self>) {
        self.hidden_folders.retain(|h| h != path);
        self.rebuild_shown(cx);
        self.notify(tf!("再表示しました: {path}", path = path));
        self.refresh_list(cx);
    }

    /// 並び順・隠したフォルダを変えた後: 一覧を作り直して、覚える
    pub(super) fn refresh_list(&mut self, cx: &mut Context<Self>) {
        let text = self.search.read(cx).text().to_owned();
        self.update_results(&text, cx);
        self.save_ui(cx);
        cx.notify();
    }
}
/// 開くフォルダが無いときのお知らせ
pub(super) const NO_ROOTS: &str = n_(
    "開くフォルダがありません。一覧の右クリック「フォルダを開く…」で、メモを置くフォルダを開いてください",
);

/// 「サイドバーから外す」の確認の文（vault.js 219・220 行）。`dirty` は中の未保存のメモの数
fn remove_root_message(name: &str, dirty: usize) -> String {
    let msg = tf!(
        "「{name}」をサイドバーから外しますか？\n（フォルダとファイルは削除しません。「フォルダを開く」で、いつでも開き直せます）",
        name = name
    );
    if dirty > 0 {
        tf!(
            "{msg}\n\n未保存の編集が{dirty}件あります。外すと破棄されます。",
            msg = msg,
            dirty = dirty
        )
    } else {
        msg
    }
}

#[cfg(test)]
mod remove_root_tests {
    use super::remove_root_message;

    #[test]
    fn message_counts_unsaved_memos() {
        assert!(!remove_root_message("仕事", 0).contains("未保存"));
        assert!(
            remove_root_message("仕事", 2)
                .ends_with("\n\n未保存の編集が2件あります。外すと破棄されます。")
        );
    }
}
