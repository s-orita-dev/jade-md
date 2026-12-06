//! メモのファイルを裏で書いている間（保存・ステータスとタグ。R162 の 3）に頼まれた、同じメモへの操作（名前の変更・移動・削除・
//! タブを閉じる・ステータスとタグ）を、書き終えてから行う。画面のスレッドは塞がない: 書き終えた知らせ（編集欄の WriteSettled・
//! ステータスの書き込みの終わり）を受けて続きを行う。続きを行う時にまだ書いていれば（保存待ちが続けて書いた）、また待つ。
//! 続きは、その時の状態で頼み直す形にする（待つ間に名前が変わった・消えたなどは、頼み直した操作の側で確かめる）

use super::*;

/// 書き終えてから行う続き
pub(super) type AfterWrites = Box<dyn FnOnce(&mut JadeApp, &mut Context<JadeApp>)>;
/// 書き終えてから行う続き（確認の画面を出すなど、窓が要るもの）
pub(super) type AfterWritesIn = Box<dyn FnOnce(&mut JadeApp, &mut Window, &mut Context<JadeApp>)>;

impl JadeApp {
    /// `file`（仮想パス）のメモのファイルを、裏で書いている途中か（編集欄の保存・ステータスとタグの書き込み）
    pub(super) fn file_writing(&self, file: &str, cx: &App) -> bool {
        self.meta_writing.contains(file)
            || self
                .editors
                .get(file)
                .is_some_and(|o| o.editor.read(cx).is_writing())
    }

    /// `file` のメモを書き終えたら届く受け口
    fn idle_signal(&mut self, file: &str) -> futures::channel::oneshot::Receiver<()> {
        let (tx, rx) = futures::channel::oneshot::channel();
        self.idle_waiters
            .entry(file.to_owned())
            .or_default()
            .push(tx);
        rx
    }

    /// `file` のメモを書き終えた（編集欄の WriteSettled・ステータスの書き込みの終わり）。待っている続きに知らせる
    pub(super) fn fire_idle(&mut self, file: &str) {
        for tx in self.idle_waiters.remove(file).unwrap_or_default() {
            let _ = tx.send(());
        }
    }

    /// `file` のメモを書いていなければ、すぐ `again` を行う。書いていれば、書き終えてから行う（画面のスレッドは塞がない）
    pub(super) fn when_file_idle(
        &mut self,
        file: String,
        again: AfterWrites,
        cx: &mut Context<Self>,
    ) {
        if !self.file_writing(&file, cx) {
            again(self, cx);
            return;
        }
        let rx = self.idle_signal(&file);
        cx.spawn(async move |this, cx| {
            if rx.await.is_err() {
                return; // 知らせる側（アプリ）が無くなった
            }
            let _ = this.update(cx, |this, cx| this.when_file_idle(file, again, cx));
        })
        .detach();
    }

    /// after_writes の、窓が要る続きの形
    pub(super) fn when_file_idle_in(
        &mut self,
        file: String,
        again: AfterWritesIn,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.file_writing(&file, cx) {
            again(self, window, cx);
            return;
        }
        let rx = self.idle_signal(&file);
        cx.spawn_in(window, async move |this, cx| {
            if rx.await.is_err() {
                return;
            }
            let _ = this.update_in(cx, |this, window, cx| {
                this.when_file_idle_in(file, again, window, cx)
            });
        })
        .detach();
    }
}
