//! 書式付きでコピー（Ctrl+Alt+C・本文の右クリック・コマンドパレット）。Electron 版には無い。
//! 選んだ所（無ければメモ全体）を、文字（Ctrl+C と同じ Markdown）と HTML の両方でクリップボードに入れる。
//! Teams・Outlook・Word は HTML を、メモ帳や Jade は文字を貼る。HTML にする決まりは rich_copy.rs

use super::*;
use crate::export;
use crate::i18n::{tf, tr};
use crate::{rich_copy, webview, win_clip};

/// コピーするもの
struct Picked {
    /// 文字として入れるもの（選んだままの Markdown）
    text: String,
    /// HTML にするもの（表の見出しの行などを補った Markdown）
    markdown: String,
    /// 選択が無く、メモ全体にした
    whole: bool,
    /// メモのフォルダと、開いているフォルダ（画像を探す範囲）
    dirs: Option<(PathBuf, Option<PathBuf>)>,
}

impl JadeApp {
    pub(super) fn copy_rich(&mut self, _: &CopyRich, _: &mut Window, cx: &mut Context<Self>) {
        let Some(doc) = &self.doc else {
            self.notify(tr("メモを開いてから実行してください。").into());
            cx.notify();
            return;
        };
        let e = doc.editor.read(cx);
        let ranges = e.selected_ranges();
        let body = e.body_text();
        let whole = ranges.is_empty();
        let (text, markdown) = if whole {
            (body.to_owned(), body.to_owned())
        } else {
            let parts: Vec<&str> = ranges.iter().map(|r| &body[r.clone()]).collect();
            (
                parts.join("\n"),
                rich_copy::selection_markdown(body, &ranges),
            )
        };
        if text.trim().is_empty() {
            self.notify(tr("コピーする内容がありません").into());
            cx.notify();
            return;
        }
        // パスワードなどの値も、Ctrl+C と同じく、聞かずにそのまま入れる（手順や接続の情報を渡すのに使うため）
        let picked = Picked {
            text,
            markdown,
            whole,
            dirs: self.image_dirs_of(e.real_path()),
        };
        self.copy_rich_with(picked, cx);
    }

    /// 変換して、クリップボードに入れる。画像の読み込みと図は時間がかかるので、裏で作る
    fn copy_rich_with(&mut self, picked: Picked, cx: &mut Context<Self>) {
        let started = win_clip::sequence();
        let busy = self.begin_busy(tr("コピーしています…"), cx);
        cx.spawn(async move |this, cx| {
            let whole = picked.whole;
            let made = make_clip(picked, cx).await;
            let notice = match made {
                // ほかのアプリがクリップボードを開いている間は待つので、裏で書く
                Ok((text, html, failed)) => {
                    cx.background_executor()
                        .spawn(async move {
                            // 図を描いている間に、ほかのアプリでコピーした物を消さない
                            if win_clip::sequence() != started {
                                return tr(
                                    "ほかのコピーがあったので、書式付きのコピーをやめました",
                                )
                                .to_owned();
                            }
                            match win_clip::write_rich(&text, &html) {
                                Ok(()) => done_text(whole, failed),
                                Err(why) => why,
                            }
                        })
                        .await
                }
                Err(why) => why,
            };
            let _ = this.update(cx, |this, cx| {
                this.end_busy_of(busy, cx);
                this.notify(notice);
                cx.notify();
            });
        })
        .detach();
    }
}

fn done_text(whole: bool, failed: usize) -> String {
    let done = if whole {
        tr("メモ全体を書式付きでコピーしました")
    } else {
        tr("書式付きでコピーしました")
    };
    if failed == 0 {
        return done.to_owned();
    }
    tf!(
        "{done}（図 {failed} 件は描けず、文字で入れました）",
        done = done,
        failed = failed
    )
}

/// クリップボードに入れる文字と HTML、描けなかった図の数
async fn make_clip(
    picked: Picked,
    cx: &mut gpui::AsyncApp,
) -> Result<(String, String, usize), String> {
    let Picked {
        text,
        markdown,
        dirs,
        ..
    } = picked;
    let plan = cx
        .background_executor()
        .spawn(async move {
            export::prepare(
                &markdown,
                &export::Options {
                    title: "",
                    mask_secrets: false,
                    for_paper: false,
                    image_dirs: dirs.as_ref().map(|(a, b)| (a.as_path(), b.as_deref())),
                },
            )
        })
        .await;
    let (at, pieces): (Vec<usize>, Vec<_>) = rich_copy::wanted(&plan).into_iter().unzip();
    let count = pieces.len();
    let reply = cx
        .update(|app| webview::render_pieces(pieces, app))
        .map_err(|e| e.to_string())?;
    // WebView2 が使えない・描けない図は、書いた文字のまま入れる（コピーは止めない）
    let results = match reply.await {
        Ok(Ok(results)) => results,
        Ok(Err(why)) => {
            crate::errlog::record("error", &why);
            Vec::new()
        }
        Err(_) => Vec::new(),
    };
    let svgs: Vec<(usize, String)> = at
        .into_iter()
        .zip(results)
        .filter_map(|(i, r)| Some((i, r.ok()?)))
        .collect();
    let failed = count - svgs.len();
    let html = cx
        .background_executor()
        .spawn(async move { rich_copy::finish(plan, &svgs) })
        .await;
    Ok((text, html, failed))
}
