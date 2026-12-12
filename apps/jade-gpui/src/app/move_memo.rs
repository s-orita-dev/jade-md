//! メモを別のフォルダへ移す（Electron 版の editor.js の moveMemo と list.js の moveTargets・「ファイルを移動」）。
//! - 一覧のメモの右クリック →「ファイルを移動」で、移動先のフォルダ（今いるフォルダ・隠したフォルダは除く）を選ぶ
//! - 移動先に同じ名前のメモがあれば移さない
//! - 本文が参照する画像（`images/…`）は、移動先の images にコピーする（元の画像は残す）。履歴も新しい場所へ移す
//! - 保存していない変更があるメモは、保存してから移す（Electron 版は保存と同時に移す）

use super::*;
use crate::i18n::{tf, tr};

impl JadeApp {
    /// 移動先のフォルダ（仮想パス, 深さ）。今いるフォルダ・隠したフォルダは除く。ルートを先に、ツリーと同じ順に並べる
    pub(super) fn move_targets(&self, idx: usize) -> Vec<(String, usize)> {
        let Some(m) = self.vault.as_ref().and_then(|v| v.memos().get(idx)) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for root in &self.roots {
            let mut dirs: Vec<&String> = self
                .dirs
                .iter()
                .filter(|d| d.starts_with(&format!("{}/", root.name)))
                .collect();
            // 親のフォルダの直後に子のフォルダが来るよう、階層ごとに読み順で比べる
            dirs.sort_by(|a, b| {
                let (pa, pb): (Vec<&str>, Vec<&str>) =
                    (a.split('/').collect(), b.split('/').collect());
                for (x, y) in pa.iter().zip(&pb) {
                    let c = tree::name_cmp(x, y);
                    if c != std::cmp::Ordering::Equal {
                        return c;
                    }
                }
                pa.len().cmp(&pb.len())
            });
            for f in std::iter::once(&root.name).chain(dirs) {
                if *f != m.folder && !tree::is_hidden(f, &self.hidden_folders) {
                    out.push((f.clone(), f.split('/').count() - 1));
                }
            }
        }
        out
    }

    /// メモを `folder`（仮想パス）へ移す
    pub(super) fn move_memo(&mut self, idx: usize, folder: &str, cx: &mut Context<Self>) {
        // 保存を裏で書いている途中なら、書き終えてから移す（画面のスレッドは塞がない。R162 の 3）。待つ間に一覧が読み直されて
        //   番号が変わるので、書き終えた時にファイルで探し直す
        if let Some(file) = self
            .vault
            .as_ref()
            .and_then(|v| v.memos().get(idx))
            .map(|m| m.file.clone())
            && self.file_writing(&file, cx)
        {
            let folder = folder.to_owned();
            self.when_file_idle(
                file.clone(),
                Box::new(move |this, cx| {
                    if let Some(idx) = this.vault.as_ref().and_then(|v| v.find(&file)) {
                        this.move_memo(idx, &folder, cx);
                    }
                }),
                cx,
            );
            return;
        }
        // 移し終えた知らせは、列で移し終えてから出す（try_move_memo）。ここで出すのは、頼めなかった理由だけ
        if let Err(e) = self.try_move_memo(idx, folder, cx) {
            self.notify(e);
        }
        cx.notify();
    }

    fn try_move_memo(
        &mut self,
        idx: usize,
        folder: &str,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let vault = self.vault.clone().ok_or(tr("まだ読み込み中です"))?;
        let m = vault.memos().get(idx).ok_or(tr("メモが見つかりません"))?;
        if self
            .editors
            .get(&m.file)
            .is_some_and(|e| e.editor.read(cx).is_dirty())
        {
            return Err(tr("保存していない変更があります。保存してから移してください").into());
        }
        if self.meta_locked_reason(idx, cx).is_some() {
            return Err(tr("閲覧専用のタブのメモは移せません（Ctrl+Shift+E で解除）").into());
        }
        let old_path = self
            .real_path(&m.file)
            .ok_or(tr("ファイルの場所が分かりません"))?;
        let dir = self.real_path(folder).ok_or_else(|| {
            tf!(
                "移動先のフォルダの場所が分かりません: {folder}",
                folder = folder
            )
        })?;
        let name = old_path
            .file_name()
            .ok_or(tr("ファイルの名前が分かりません"))?
            .to_owned();
        let new_path = dir.join(&name);
        // 移動先に同じ名前があるかは、列の中で移す直前に確かめる（画面のスレッドでディスクを見ると、列がディスクを使っている間に待つ）
        let taken = tf!(
            "移動先のフォルダに「{title}」があるため、移動できません。",
            title = m.title
        );
        // 移すのは保存の列で（R162 の 3）。先に頼んだ保存を古い道に書いてから移し、後に頼んだ書き込みは新しい道に書く
        //   （save_queue::resolve）。書く時に、移す元と移動先のフォルダにも、頼んだ後に済んだ移動を当てる。移動先のフォルダが
        //   無くなっていたら作り直さずに失敗にする（作るのは新しいメモの最初の保存だけ）
        let since = crate::save_queue::applied();
        let (body, job_old, job_new, job_dir) = (
            m.body.clone(),
            old_path.clone(),
            new_path.clone(),
            dir.clone(),
        );
        let moved = crate::save_queue::write(move || {
            // 失敗の文は Electron 版の editor.js 293〜297 行と同じ
            let fail = |e: String| tf!("移動できませんでした。\n{e}", e = e);
            let (Some(old), Some(new), Some(dir)) = (
                crate::save_queue::resolve(&job_old, since),
                crate::save_queue::resolve(&job_new, since),
                crate::save_queue::resolve(&job_dir, since),
            ) else {
                return Err(fail(jade_core::save::MISSING_TEXT.to_owned()));
            };
            if !dir.is_dir() {
                return Err(fail(jade_core::save::MISSING_TEXT.to_owned()));
            }
            if new.exists() {
                return Err(taken);
            }
            let (seq, ()) = crate::save_queue::moving(&old, Some(&new), || {
                crate::image_store::move_file(&old, &new)
            })
            .map_err(|e| fail(e.to_string()))?;
            // 本文が参照する画像を、移動先の images にコピーする（元のフォルダの画像は残す）
            let image_note = old
                .parent()
                .and_then(|src| crate::image_store::copy_images(&body, src, &dir).err());
            Ok((seq, image_note))
        });
        let (file, folder) = (m.file.clone(), folder.to_owned());
        let new_file = format!("{folder}/{}", name.to_string_lossy());
        cx.spawn(async move |this, cx| {
            let moved = moved
                .await
                .unwrap_or_else(|_| Err(crate::save_queue::GONE_TEXT.to_owned()));
            let _ = this.update(cx, |this, cx| {
                match moved {
                    Ok((seq, image_note)) => {
                        this.relocate_file(
                            &file,
                            &new_file,
                            &old_path,
                            &new_path,
                            Some(folder),
                            cx,
                        );
                        crate::save_queue::note_applied(seq);
                        this.start_loading(cx);
                        this.notify(match image_note {
                            Some(e) => {
                                tf!("移しました: {new_file}（{e}）", new_file = new_file, e = e)
                            }
                            None => tf!("移しました: {new_file}", new_file = new_file),
                        });
                    }
                    Err(e) => this.notify(e),
                }
                cx.notify();
            });
        })
        .detach();
        Ok(())
    }

    /// 一覧のメモの右クリック →「ファイルを移動」: 移動先のフォルダの一覧
    pub(super) fn render_move_menu(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let (pos, memo) = self.move_menu.as_ref()?;
        // 読み直しでファイルが無くなっていれば出さない
        let idx = memo.resolve(self.vault.as_deref()?)?;
        let (pos, memo) = (*pos, memo.clone());
        let targets = self.move_targets(idx);
        let mut list = div()
            .id("move-menu")
            .min_w(px(220.))
            .max_h(px(420.))
            .overflow_y_scroll()
            .occlude()
            .p_1()
            .rounded_md()
            .border_1()
            .border_color(theme::border())
            .bg(theme::bg())
            .shadow_md()
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.move_menu = None;
                cx.notify();
            }))
            .child(
                div()
                    .px_3()
                    .pt_1()
                    .text_xs()
                    .text_color(theme::muted())
                    .child(tr("移動先のフォルダ")),
            );
        if targets.is_empty() {
            list = list.child(
                div()
                    .px_3()
                    .py_1()
                    .text_color(theme::muted())
                    .child(tr("（移動先がありません）")),
            );
        }
        for (i, (path, depth)) in targets.into_iter().enumerate() {
            let name = path.rsplit('/').next().unwrap_or(&path).to_owned();
            let memo = memo.clone();
            list = list.child(
                div()
                    .id(("move-target", i))
                    .pl(px(12. + 14. * depth as f32))
                    .pr_3()
                    .py_1()
                    .rounded_sm()
                    .cursor_pointer()
                    .hover(|s| s.bg(theme::hover_bg()))
                    .when(depth == 0, |d| d.font_weight(FontWeight::BOLD))
                    .child(name)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.move_menu = None;
                        if let Some(idx) = this.ref_idx(&memo) {
                            this.move_memo(idx, &path, cx);
                        }
                    })),
            );
        }
        Some(
            deferred(anchored().position(pos).child(
                // 乗せている間だけ細いスクロールバー（scrollbar.rs）
                crate::scrollbar::scroll_y("move-menu-sb", list, crate::scrollbar::Base::Main),
            ))
            .into_any_element(),
        )
    }
}
