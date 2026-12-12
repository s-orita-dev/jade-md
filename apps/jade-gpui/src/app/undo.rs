//! 画面下の「元に戻す」（Electron 版の toast の「元に戻す」）。
//! 直前の操作のお知らせが出ている間だけ出す。戻せるのは次の 3 つ（Electron 版と同じ）
//! - メモの削除: 削除する前の中身で作り直す
//! - タグの名前の変更: 書き換える前の中身に戻す（書き換えた後に変更されたメモは戻さずに知らせる）
//! - ステータスの変更: frontmatter を書いた形ごと戻す（その後にさらに変えられていたら戻さない）

use super::*;
use crate::i18n::{tf, tr};

/// 戻す操作
pub(super) enum Undo {
    /// 削除したメモをファイルに戻し、開く（2 つ目はメモの仮想パス。Electron 版の editor.js の restoreMemo → openMemo。R95）
    Delete(crate::delete::Deleted, String),
    /// 書き換えたメモを、書き換える前の中身に戻す（`done`: 戻したときのお知らせ）
    Rewrite { done: String, items: Vec<Rewritten> },
    /// frontmatter を前の形に戻す（`what`: 失敗のお知らせに使う項目の名前）
    Frontmatter {
        file: String,
        before: Option<String>,
        after: Option<String>,
        what: &'static str,
    },
}

/// 書き換えたメモ 1 件（書き換える前と後）
pub(super) struct Rewritten {
    pub file: String,
    pub path: PathBuf,
    pub raw_before: Option<String>,
    pub body_before: String,
    pub raw_after: Option<String>,
    pub body_after: String,
}

pub(super) struct UndoBox {
    /// 操作のときに出したお知らせ（お知らせが変わったら「元に戻す」を隠す）
    notice: String,
    action: Undo,
}

impl UndoBox {
    /// 操作のときに出したお知らせの文
    pub(super) fn notice(&self) -> &str {
        &self.notice
    }
}

impl JadeApp {
    /// お知らせを出し、「元に戻す」を用意する
    pub(super) fn set_undo(&mut self, notice: String, action: Undo) {
        self.notify(notice.clone());
        // お知らせは重ねて出すので、前の操作の「元に戻す」も、そのお知らせが残っている間は押せる（dialogs.js 99〜134 行）
        self.undo.retain(|u| u.notice != notice);
        self.undo.push(UndoBox { notice, action });
    }

    /// 文が `notice` のお知らせに「元に戻す」を出すか（その操作のお知らせが出ている間だけ）
    pub(super) fn undo_visible_for(&self, notice: &str) -> bool {
        self.undo.iter().any(|u| u.notice == notice)
    }

    /// 文が `notice` のお知らせの「元に戻す」を押した。押したお知らせは閉じる（dialogs.js 113〜116 行）
    pub(super) fn run_undo_for(&mut self, notice: &str, cx: &mut Context<Self>) {
        let Some(i) = self.undo.iter().position(|u| u.notice == notice) else {
            return;
        };
        let u = self.undo.remove(i);
        self.dismiss_notice(notice);
        match u.action {
            Undo::Delete(d, file) => {
                // 文は Electron 版の editor.js 276〜286 行と同じ
                let title = d
                    .path
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default();
                // 戻すのも保存の列で（R162 の 3）。ごみ箱へ移した後に、頼んだ順に作り直す（消した直後に戻す・同じ名前で作る、の順を
                //   守る）。戻す道は消した時の道のまま（消したことは列の移動の記録に残るので、付け替えない）
                let (path, bytes) = (d.path.clone(), d.bytes.clone());
                let restored = crate::save_queue::write(move || {
                    crate::delete::restore(&path, &bytes)
                        .map_err(|e| (e.kind() == std::io::ErrorKind::AlreadyExists, e.to_string()))
                });
                cx.spawn(async move |this, cx| {
                    let restored = restored
                        .await
                        .unwrap_or_else(|_| Err((false, crate::save_queue::GONE_TEXT.to_owned())));
                    let _ = this.update(cx, |this, cx| {
                        if restored.is_ok() {
                            // 戻したメモを開く。一覧にはまだ無いので、読み直しが終わったら開く（loading.rs の pending_open）
                            this.pending_open = Some(file);
                            this.start_loading(cx);
                        }
                        this.notify(match restored {
                            Ok(()) => tf!("「{title}」を元に戻しました", title = title),
                            Err((true, _)) => {
                                tf!(
                                    "同じ名前のメモ「{title}」があるため、元に戻せませんでした。",
                                    title = title
                                )
                            }
                            Err((false, e)) => tf!("元に戻せませんでした。\n{e}", e = e),
                        });
                        cx.notify();
                    });
                })
                .detach();
            }
            Undo::Rewrite { done, items } => self.undo_rewrite(done, items, cx),
            Undo::Frontmatter {
                file,
                before,
                after,
                what,
            } => self.undo_frontmatter(file, before, after, what, cx),
        }
        cx.notify();
    }

    /// ステータスの変更を戻す。書くのは保存の列で、書く時のディスクの frontmatter が書いた後のままのときだけ戻す
    /// （その後に変えられていたら、その後の変更を消さないよう戻さない。比べるのは一覧ではなくディスク: 書いた後の一覧の読み直しは
    /// 裏で動くので、終わる前に押すと一覧はまだ書く前の形。Electron 版は書いたときに画面の側のメモも書き換える。statusedit.js 24・35 行）
    fn undo_frontmatter(
        &mut self,
        file: String,
        before: Option<String>,
        after: Option<String>,
        what: &'static str,
        cx: &mut Context<Self>,
    ) {
        let Some(idx) = self.vault.as_ref().and_then(|v| v.find(&file)) else {
            self.notify(tf!(
                "その後に{what}が変えられているため、元に戻しませんでした",
                what = what
            ));
            return;
        };
        let change: super::open::FmChange = std::sync::Arc::new(move |now| {
            if now == after.as_deref() {
                Ok(before.clone())
            } else {
                Err(tf!(
                    "その後に{what}が変えられているため、元に戻しませんでした",
                    what = what
                ))
            }
        });
        self.write_frontmatter(
            idx,
            change,
            tr("元に戻しました").into(),
            what,
            false,
            false,
            cx,
        );
    }

    /// 書き換えたメモを戻す。書き換えた後に変わったメモ（編集・保存した・未保存の変更がある）は戻さずに知らせる
    fn undo_rewrite(&mut self, done: String, items: Vec<Rewritten>, cx: &mut Context<Self>) {
        let Some(vault) = self.vault.clone() else {
            return;
        };
        // 書く前に、戻せないもの（見つからない・書き換えた後に変わった）を外す。戻すものは裏で 1 件ずつ書き、
        // その間は処理中の箱「元に戻しています…」を出す（Electron 版の tagrename.js の undoRename）
        let mut order: Vec<Result<usize, String>> = Vec::new();
        let mut jobs = Vec::new();
        for it in items {
            let label = super::rename::memo_label(&it.file);
            let Some(m) = vault.find(&it.file).map(|i| &vault.memos()[i]) else {
                order.push(Err(tf!("{label}（見つかりません）", label = label)));
                continue;
            };
            let dirty = self
                .editors
                .get(&it.file)
                .is_some_and(|e| e.editor.read(cx).is_dirty());
            if dirty {
                order.push(Err(tf!(
                    "{label}（書き換えた後に変更されています）",
                    label = label
                )));
                continue;
            }
            order.push(Ok(jobs.len()));
            // 書き換えた後に変わっていないかは、書く直前にディスクの中身で見る（一覧は読み直しが追いついていないことがある。R86）
            jobs.push(super::write_jobs::WriteJob {
                file: it.file,
                path: it.path,
                raw: it.raw_before,
                body: it.body_before,
                base_ms: m.updated_ms,
                expect: Some((it.raw_after, it.body_after)),
            });
        }
        let finish = move |this: &mut Self,
                           _: &[super::write_jobs::WriteJob],
                           r: super::write_jobs::WriteResult,
                           cx: &mut Context<Self>| {
            // 戻さなかったもの（書き換えた後に変わった）を先に、書けなかったものを後に並べる（tagrename.js 150〜158 行）
            let undone = r.done.len();
            let mut skipped: Vec<String> = order.into_iter().filter_map(Result::err).collect();
            skipped.extend(r.failed.iter().map(|(_, msg)| msg.clone()));
            // 戻したことはお知らせで、戻さなかったものはエラーのお知らせで知らせる（tagrename.js の undoRename・reportFailed）
            // 戻したメモがあるときだけ知らせる（tagrename.js 157 行）
            if undone > 0 {
                this.notify(tf!(
                    "{done}（{undone} 件のメモ）",
                    done = done,
                    undone = undone
                ));
            }
            this.report_failed(&skipped);
            this.start_loading(cx);
        };
        self.write_in_background(
            tr("元に戻しています…"),
            jobs,
            tr("（書き換えた後に変更されています）"),
            finish,
            cx,
        );
    }
}
