//! Box 連携（Electron 版の拡張機能「Box 連携」= renderer/extensions/box）。
//! Box Drive のフォルダの中のメモ・フォルダを、Box.com の画面で開く（既定のブラウザ）・リンクをコピーする。
//! - 右クリック（メモ・フォルダ。Box Drive の中のものだけ）と、コマンドパレット（いま開いているメモ）から使う
//! - Box 上の場所（URL）は Box Drive の情報から引く（box_link.rs）。sync.db のコピーがあるので裏で行う
//! - Box へのログインは、ふだんのブラウザのものをそのまま使う

use super::*;
use crate::box_link;
use crate::i18n::{tf, tr};

impl JadeApp {
    /// 一覧の n 番目のメモの実際のパス
    pub(super) fn memo_real_path(&self, idx: usize) -> Option<PathBuf> {
        let file = self.vault.as_ref()?.memos().get(idx)?.file.clone();
        self.real_path(&file)
    }

    /// いま開いている（保存済みの）メモの実際のパス
    pub(super) fn current_memo_path(&self) -> Option<PathBuf> {
        self.memo_real_path(self.doc_memo()?)
    }

    /// Box.com の画面を既定のブラウザで開く。ブラウザが出るまで少しかかるので、押せたことを先に知らせる。
    /// 開けたときは、ほかに知らせない（開けなかったときだけエラーを出す。Electron 版の extensions/box/index.js 15〜20 行）
    pub(super) fn open_in_box(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.notify(tr("Box.com を開いています…").into());
        cx.notify();
        self.with_box_url(
            path,
            tr("Box.com で表示できませんでした。"),
            cx,
            |_, url, cx| {
                // E2E のときは開かずに記録する（e2e_outside.rs）
                if !crate::e2e_outside::opened("url", &url) {
                    cx.open_url(&url);
                }
            },
        );
    }

    /// Box.com の URL をコピーする（チャットに貼るときなど）
    pub(super) fn copy_box_url(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.with_box_url(
            path,
            tr("Box のリンクをコピーできませんでした。"),
            cx,
            |this, url, cx| {
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(url.clone()));
                this.notify(tf!("Box のリンクをコピーしました: {url}", url = url));
            },
        );
    }

    /// 裏で URL を引いてから `then` を呼ぶ。引けなければ、`failed`（Electron 版の box/index.js 19・30 行の文）と理由を知らせる
    fn with_box_url(
        &mut self,
        path: PathBuf,
        failed: &'static str,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, String, &mut Context<Self>) + 'static,
    ) {
        cx.spawn(async move |this, cx| {
            let r = cx
                .background_executor()
                .spawn(async move { box_link::box_url(&path) })
                .await;
            let _ = this.update(cx, |this, cx| {
                match r {
                    Ok(url) => then(this, url, cx),
                    // Electron 版は alert なので、閉じるまで残す
                    Err(e) => this.notify_error(format!("{failed}\n{e}")),
                }
                cx.notify();
            });
        })
        .detach();
    }
}
