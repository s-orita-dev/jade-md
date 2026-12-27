//! 書き出し（Electron 版の export.js の exportCurrent・exportFolder）。
//! - 一覧のメモの右クリック →「このメモを出力（Markdown）…」: 保存したメモをそのまま .md に書き出す
//! - フォルダの右クリック →「このフォルダを出力…」: サブフォルダと画像ごと書き出す（folder_export.rs）。
//!   パスワード等が含まれていそうなメモがあれば、先に確かめる
//! - コマンドパレットの「このメモを出力（HTML・PDF）」「このメモを印刷」（Electron 版の exporthtml.js）: 編集中の中身を
//!   画像・図・式ごと 1 つの HTML にして、ファイルに書く・PDF にする・印刷の画面を出す（`export_doc`）

use std::path::{Path, PathBuf};

use super::*;
use crate::export::{self, Kind};
use crate::folder_export::{self, ExportFile};
use crate::i18n::{n_, tf, tr};
use crate::webview::{self, PdfLayout};

/// 出力の仕事の途中経過を、画面の知らせ（`notice`）に出す
fn say(this: &gpui::WeakEntity<JadeApp>, cx: &mut gpui::AsyncApp, text: String) {
    let _ = this.update(cx, |this, cx| {
        this.notify(text);
        cx.notify();
    });
}

/// 出力する内容（編集中のメモ）
struct Source {
    title: String,
    body: String,
    /// メモのフォルダと、開いているフォルダ（ルート。画像を探す範囲。フォルダの外のメモなら無い）
    dirs: Option<(PathBuf, Option<PathBuf>)>,
    /// 保存先を選ぶ画面の初めの場所
    dir: PathBuf,
}

impl JadeApp {
    /// フォルダ（サブフォルダも含む）のメモを .md に書き出す
    pub(super) fn export_folder(
        &mut self,
        folder: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(vault) = self.vault.clone() else {
            return;
        };
        let memos: Vec<&jade_core::Memo> = vault
            .memos()
            .iter()
            .filter(|m| crate::vpath::is_inside(&m.folder, &folder))
            .collect();
        if memos.is_empty() {
            self.notify(tr("このフォルダにはメモがありません。").into());
            cx.notify();
            return;
        }
        let files: Vec<ExportFile> = memos
            .iter()
            .filter_map(|m| {
                let path = self.real_path(&m.file)?;
                let dirs = if m.folder == folder {
                    Vec::new()
                } else {
                    m.folder[folder.len() + 1..]
                        .split('/')
                        .map(str::to_owned)
                        .collect()
                };
                Some(ExportFile {
                    dirs,
                    name: m.title.clone(),
                    content: jade_core::save::build_file(m.meta.raw.as_deref(), &m.body),
                    body: m.body.clone(),
                    memo_dir: path.parent()?.to_path_buf(),
                })
            })
            .collect();
        let name = folder.rsplit('/').next().unwrap_or(&folder).to_owned();
        // 共有先に渡ってしまわないよう、認証情報らしき内容があれば確かめる（Electron 版と同じ）
        let risky = folder_export::risky_names(&files);
        if risky.is_empty() {
            return self.pick_export_dir(name, files, cx);
        }
        // Electron 版の export.js 35〜36 行と同じ文とボタン
        let answer = self.ask(
            risky_question(&risky),
            &[tr("書き出す"), tr("キャンセル")],
            false,
            window,
            cx,
        );
        cx.spawn(async move |this, cx| {
            if let Ok(0) = answer.await {
                let _ = this.update(cx, |this, cx| this.pick_export_dir(name, files, cx));
            }
        })
        .detach();
    }

    /// 書き出し先のフォルダを選んで、書き出す（書き出しは裏で行う）
    fn pick_export_dir(&mut self, name: String, files: Vec<ExportFile>, cx: &mut Context<Self>) {
        // 窓は file_pick.rs で開く（持ち主は Jade のウィンドウ）
        cx.spawn(async move |this, cx| {
            let opts = crate::file_pick::Open {
                folders: true,
                ok_label: Some(tr("書き出し先のフォルダを選択")),
                ..Default::default()
            };
            let Ok(Some(paths)) = crate::file_pick::pick_open(opts) else {
                return;
            };
            let Some(dest) = paths.into_iter().next() else {
                return;
            };
            let n = files.len();
            // 書き出す間は処理中の箱を出す（export.js 51 行の withBusy）
            let _ = this.update(cx, |this, cx| this.begin_busy(tr("書き出しています…"), cx));
            let r = cx
                .background_executor()
                .spawn(async move { folder_export::export_folder(&dest, &name, &files) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.end_busy(cx);
                this.notify(match r {
                    Ok(dir) => tf!("{n}件を書き出しました: {dir}", n = n, dir = dir.display()),
                    Err(e) => tf!("書き出せませんでした。\n{e}", e = e),
                });
                cx.notify();
            });
        })
        .detach();
    }

    /// 今のメモ（編集中の中身）を、HTML・PDF にして保存する・印刷する。保存先は、ファイルの保存のダイアログで選ぶ（既定はメモと同じフォルダ）。
    /// 画像・図・式を埋め込むので、図と式は WebView2 で作る。待っている間も画面は止めない
    pub(super) fn export_doc(
        &mut self,
        kind: Kind,
        mask: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(doc) = &self.doc else {
            // Electron 版は alert なので、閉じるまで残す
            self.notify_error(no_memo_text());
            cx.notify();
            return;
        };
        let e = doc.editor.read(cx);
        let source = self.export_source(e.real_path(), e.body_text().to_owned());
        self.export_with(source, kind, mask, window, cx);
    }

    /// 一覧・タブの右クリックの「このメモを出力」→ HTML・PDF。保存した中身を、開かずに出力する（Electron 版の exportHtml(id)・exportPdf(id)）
    pub(super) fn export_memo(
        &mut self,
        idx: usize,
        kind: Kind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (Some(path), Some(m)) = (
            self.memo_real_path(idx),
            self.vault.as_ref().and_then(|v| v.memos().get(idx)),
        ) else {
            return;
        };
        let source = self.export_source(&path, m.body.clone());
        self.export_with(source, kind, false, window, cx);
    }

    /// 出力するメモ（`path`: 実際のファイル）。画像を探す範囲と、保存先の初めの場所を決める
    fn export_source(&self, path: &Path, body: String) -> Source {
        let title = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| tr("メモ").into());
        Source {
            title,
            body,
            dirs: self.image_dirs_of(path),
            dir: path.parent().map(Path::to_path_buf).unwrap_or_default(),
        }
    }

    /// メモ（`path`: 実際のファイル）の画像を探す範囲: メモのフォルダと、それを含むルートのうちいちばん深いもの
    pub(super) fn image_dirs_of(&self, path: &Path) -> Option<(PathBuf, Option<PathBuf>)> {
        let root = self
            .roots
            .iter()
            .filter(|r| path.starts_with(&r.dir))
            .max_by_key(|r| r.dir.as_os_str().len())
            .map(|r| r.dir.clone());
        Some((path.parent()?.to_path_buf(), root))
    }

    /// パスワード等の値があれば、伏せるかを聞いてから出力する（Electron 版 exporthtml.js 244〜249 行の buildDocument）。
    /// 伏せる指定（`mask`）で来たときは聞かない
    fn export_with(
        &mut self,
        source: Source,
        kind: Kind,
        mask: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if mask || !export::has_secrets(&source.body) {
            return self.export_to(source, kind, mask, window, cx);
        }
        let answer = self.ask(
            mask_question(&source.title),
            &MASK_BUTTONS.map(tr),
            false,
            window,
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            // 0: 伏せて出力 / 1: 伏せずに出力 / それ以外（キャンセル・閉じた）: 出力しない
            let mask = match answer.await {
                Ok(0) => true,
                Ok(1) => false,
                _ => return,
            };
            let _ = this.update_in(cx, |this, window, cx| {
                this.export_to(source, kind, mask, window, cx)
            });
        })
        .detach();
    }

    fn export_to(
        &mut self,
        source: Source,
        kind: Kind,
        mask: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // 保存先は、HTML と PDF だけ選ぶ（印刷は印刷の画面で選ぶ）
        let ext = match kind {
            Kind::Html => "html",
            Kind::Pdf => "pdf",
            Kind::Print => "",
        };
        // 保存先の窓は file_pick.rs で開く（持ち主は Jade のウィンドウ）。拡張子を消していたら付け直し、
        // 付け直した名前が既にあれば上書きを確かめる（confirm_fixed_path）
        cx.spawn_in(window, async move |this, cx| {
            let to = if kind == Kind::Print {
                None
            } else {
                let name = format!("{}.{ext}", source.title);
                // E2E のときは、保存先を選んでいる間を延ばす（e2e_outside.rs。画面のスレッドは止めない）
                if let Some(d) = crate::e2e_outside::slow_pick() {
                    cx.background_executor().timer(d).await;
                }
                match crate::file_pick::pick_save(&source.dir, Some(&name)) {
                    Ok(Some(to)) => match confirm_fixed_path(&this, to, ext, cx).await {
                        Some(to) => Some(to),
                        None => return, // 上書きをやめた
                    },
                    _ => return, // やめた
                }
            };
            // 処理中の箱（文と出す間は busy_of）。HTML・PDF は保存先を選んだ後に出す（先に保存先の画面があるので、
            //   選んでから出す＝ exporthtml.js 271 行の waitProgress と同じ）
            let (busy, span) = busy_of(kind);
            // 箱の番号。閉じるときは、自分の箱だけを閉じる（印刷の画面の間に別の処理の箱が始まっていても、それを閉じない）
            let seq = this
                .update(cx, |this, cx| {
                    if span == BusySpan::Write {
                        // 書き終えるまでアプリを終わらせない（quit.rs）
                        this.begin_writes();
                    }
                    this.begin_busy(busy, cx)
                })
                .unwrap_or(0);
            let result = run_export(kind, mask, source, to.as_deref(), (&this, seq), cx).await;
            let _ = this.update(cx, |this, cx| {
                this.end_busy_of(seq, cx);
                if span == BusySpan::Write {
                    this.after_writes(cx);
                }
            });
            let notice = match result {
                Ok(done) => done,
                Err(why) => {
                    let msg = tf!("書き出せませんでした。\n{e}", e = why);
                    crate::errlog::record("error", &msg);
                    msg
                }
            };
            say(&this, cx, notice);
        })
        .detach();
    }

    /// メモ（保存した中身）を .md に書き出す。保存先は、ファイルの保存のダイアログで選ぶ
    pub(super) fn export_memo_md(
        &mut self,
        idx: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(m) = self
            .vault
            .as_ref()
            .and_then(|v| v.memos().get(idx))
            .cloned()
        else {
            return;
        };
        let content = jade_core::save::build_file(m.meta.raw.as_deref(), &m.body);
        let dir = self.real_path(&m.folder).unwrap_or_default();
        let name = format!("{}.md", folder_export::safe_name(&m.title));
        // 保存先の窓は file_pick.rs で開く（持ち主は Jade のウィンドウ）
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Some(to)) = crate::file_pick::pick_save(&dir, Some(&name)) else {
                return; // やめた
            };
            let Some(to) = confirm_fixed_path(&this, to, "md", cx).await else {
                return; // 上書きをやめた
            };
            let written = std::fs::write(&to, content);
            let _ = this.update(cx, |this, cx| {
                // 書けなかったときは、Electron 版（alert）と同じく閉じるまで残す
                match written {
                    Ok(()) => this.notify(tf!("書き出しました: {path}", path = to.display())),
                    Err(e) => this.notify_error(tf!(
                        "書き出せませんでした。\n{e}（{path}）",
                        e = e,
                        path = to.display()
                    )),
                }
                cx.notify();
            });
        })
        .detach();
    }
}

/// 出力の本体。HTML を組み立て、図と式を WebView2 に頼み、種類に応じて書く・PDF にする・印刷する。
/// 戻り値は、できたことの知らせ。重い仕事（組み立て・無害化・ファイルの読み書き）は裏のスレッドで行い、
/// UI のスレッドは `await` で待つだけにする
async fn run_export(
    kind: Kind,
    mask: bool,
    source: Source,
    to: Option<&Path>,
    (this, seq): (&gpui::WeakEntity<JadeApp>, u64),
    cx: &mut gpui::AsyncApp,
) -> Result<String, String> {
    let for_paper = kind != Kind::Html;
    let plan = cx
        .background_executor()
        .spawn(async move {
            let dirs = source
                .dirs
                .as_ref()
                .map(|(a, b)| (a.as_path(), b.as_deref()));
            export::prepare(
                &source.body,
                &export::Options {
                    title: &source.title,
                    mask_secrets: mask,
                    for_paper,
                    image_dirs: dirs,
                },
            )
        })
        .await;
    // 図と式。WebView2 が使えなければ、全部「描けなかった」にして続ける（HTML は図の代わりに理由を出す）
    let pieces = plan.pieces().to_vec();
    let count = pieces.len();
    let reply = cx
        .update(|app| webview::render_pieces(pieces, app))
        .map_err(|e| e.to_string())?;
    let results = match reply.await {
        Ok(Ok(results)) => results,
        Ok(Err(why)) => vec![Err(why); count],
        Err(_) => vec![Err(tr("描画の仕事が途中で終わりました").to_owned()); count],
    };
    // 描けなかった図・式があっても出力は止めず、できたものだけで作る（数だけ知らせる）
    let failed = results.iter().filter(|r| r.is_err()).count();
    let html = cx
        .background_executor()
        .spawn(async move { plan.finish(&results) })
        .await;
    let tail = if failed > 0 {
        tf!("（図・式 {failed} 件は描けませんでした）", failed = failed)
    } else {
        String::new()
    };
    match (kind, to) {
        (Kind::Html, Some(to)) => {
            let path = to.to_path_buf();
            let shown = to.display().to_string();
            cx.background_executor()
                .spawn(async move { std::fs::write(&path, html) })
                .await
                .map_err(|e| tf!("{e}（{path}）", e = e, path = shown))?;
            Ok(tf!(
                "HTML を書き出しました: {shown}{tail}",
                shown = shown,
                tail = tail
            ))
        }
        (Kind::Pdf, Some(to)) => {
            let shown = to.display().to_string();
            let reply = cx
                .update(|app| webview::print_pdf(html, to.to_path_buf(), PdfLayout::A4, app))
                .map_err(|e| e.to_string())?;
            reply
                .await
                .map_err(|_| tr("PDF の仕事が途中で終わりました").to_owned())??;
            Ok(tf!(
                "PDF を書き出しました: {shown}{tail}",
                shown = shown,
                tail = tail
            ))
        }
        (Kind::Print, _) => {
            // 文書ができたら、印刷の画面を出す前に箱を閉じる（BusySpan::Build。exporthtml.js 266〜267 行）
            let _ = this.update(cx, |this, cx| this.end_busy_of(seq, cx));
            let reply = cx
                .update(|app| webview::print(html, app))
                .map_err(|e| e.to_string())?;
            reply
                .await
                .map_err(|_| tr("印刷の仕事が途中で終わりました").to_owned())??;
            Ok(tf!("印刷の画面を出しました{tail}", tail = tail))
        }
        _ => Err(tr("保存先がありません").into()),
    }
}

/// 処理中の箱を出す間
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BusySpan {
    /// 文書を作る間だけ（印刷。印刷の画面は箱を閉じてから出す）
    Build,
    /// 保存先を選んだ後、書き終えるまで（HTML・PDF）
    Write,
}

/// 処理中の箱の文と、出す間（Electron 版の exporthtml.js 266〜271 行の withBusy）
fn busy_of(kind: Kind) -> (&'static str, BusySpan) {
    match kind {
        Kind::Print => (tr("印刷の準備をしています…"), BusySpan::Build),
        Kind::Html | Kind::Pdf => (tr("書き出しています…"), BusySpan::Write),
    }
}

/// 伏せるかを聞く確認のボタン（Electron 版と同じ）
const MASK_BUTTONS: [&str; 3] = [n_("伏せて出力"), n_("伏せずに出力"), n_("キャンセル")];

/// フォルダの書き出しの前に、認証情報らしき内容のあるメモを並べて確かめる文（5 件まで並べ、残りは件数）
fn risky_question(names: &[&str]) -> String {
    let mut list: Vec<String> = names.iter().take(5).map(|n| tf!("・{n}", n = n)).collect();
    if names.len() > 5 {
        list.push(tf!("…他{n}件", n = names.len() - 5));
    }
    tf!(
        "パスワード等の認証情報が含まれている可能性があるメモが{n}件あります。\n{list}\n\n共有する場合は内容を確認してください。書き出しますか？",
        n = names.len(),
        list = list.join("\n")
    )
}

/// メモを開いていないのに出力しようとしたときの知らせ（exporthtml.js 241 行）
fn no_memo_text() -> &'static str {
    tr("メモを開いてから実行してください。")
}

/// 伏せるかを聞く確認の文（Electron 版 exporthtml.js 247 行と同じ）
fn mask_question(title: &str) -> String {
    tf!(
        "「{title}」にはパスワード等の値が含まれています。\n出力するファイルでは、値を ●●●● に伏せますか？",
        title = title
    )
}

/// 保存の画面で選んだパスに拡張子が無ければ、`ext` を付ける。GPUI の保存の画面は種類を「All files」だけにして、
/// 既定の拡張子を付けない（Electron 版は filters: [{ extensions: [ext] }]。main/files.js 159〜162 行）
fn with_default_ext(mut path: PathBuf, ext: &str) -> PathBuf {
    if path.extension().is_none() && !ext.is_empty() {
        path.set_extension(ext);
    }
    path
}

/// 拡張子を付け直した結果（`fixed`）が選んだパス（`chosen`）と違い、そのファイルが既にあるなら、上書きを確かめる
fn needs_overwrite_check(chosen: &Path, fixed: &Path, exists: bool) -> bool {
    chosen != fixed && exists
}

/// 保存の画面で選んだパスに拡張子を付け直し、付け直した名前のファイルが既にあれば上書きを確かめる。
/// 書いてよければそのパス、やめるなら None（保存の画面が確かめたのは、付け直す前の名前なので）
async fn confirm_fixed_path(
    this: &gpui::WeakEntity<JadeApp>,
    chosen: PathBuf,
    ext: &str,
    cx: &mut gpui::AsyncWindowContext,
) -> Option<PathBuf> {
    let fixed = with_default_ext(chosen.clone(), ext);
    if !needs_overwrite_check(&chosen, &fixed, fixed.exists()) {
        return Some(fixed);
    }
    let name = fixed
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    // 上書きは元に戻せないので、Enter ではキャンセルを押す（danger）
    let answer = this
        .update_in(cx, |this, window, cx| {
            this.ask(
                tf!("{name} は既にあります。上書きしますか？", name = name),
                &[tr("上書きする"), tr("キャンセル")],
                true,
                window,
                cx,
            )
        })
        .ok()?;
    matches!(answer.await, Ok(0)).then_some(fixed)
}

#[cfg(test)]
mod mask_tests {
    use super::*;

    #[test]
    fn 書き出しの前の認証情報の一覧は_electron_版と同じ() {
        // export.js 35〜36 行
        let names = ["a", "b", "c", "d", "e", "f", "g"];
        assert_eq!(
            risky_question(&names),
            "パスワード等の認証情報が含まれている可能性があるメモが7件あります。\n・a\n・b\n・c\n・d\n・e\n…他2件\n\n共有する場合は内容を確認してください。書き出しますか？"
        );
        assert_eq!(
            risky_question(&["鍵"]),
            "パスワード等の認証情報が含まれている可能性があるメモが1件あります。\n・鍵\n\n共有する場合は内容を確認してください。書き出しますか？"
        );
    }

    #[test]
    fn メモを開いていないときの文は_electron_版と同じ() {
        // exporthtml.js 241 行
        assert_eq!(no_memo_text(), "メモを開いてから実行してください。");
    }

    #[test]
    fn 伏せるかを聞く文とボタンは_electron_版と同じ() {
        assert_eq!(
            mask_question("手順"),
            "「手順」にはパスワード等の値が含まれています。\n出力するファイルでは、値を ●●●● に伏せますか？"
        );
        assert_eq!(MASK_BUTTONS, ["伏せて出力", "伏せずに出力", "キャンセル"]);
    }
}

#[cfg(test)]
mod busy_tests {
    use super::*;

    #[test]
    fn 印刷の準備の間も処理中の箱を出し_印刷の画面の前に閉じる() {
        // exporthtml.js 266 行: 印刷は「印刷の準備をしています…」の箱を、文書を作る間だけ出す（印刷の画面は箱の後）。
        //   HTML・PDF は保存先を選んだ後、書き終えるまで「書き出しています…」（271 行）
        assert_eq!(
            busy_of(Kind::Print),
            ("印刷の準備をしています…", BusySpan::Build)
        );
        assert_eq!(busy_of(Kind::Html), ("書き出しています…", BusySpan::Write));
        assert_eq!(busy_of(Kind::Pdf), ("書き出しています…", BusySpan::Write));
    }
}

#[cfg(test)]
mod ext_tests {
    use super::*;

    /// 拡張子を付け直した名前のファイルが既にあれば、上書きを確かめる（保存の画面が確かめたのは、付け直す前の名前）
    #[test]
    fn overwrite_check_only_for_renamed_existing_file() {
        let p = |s: &str| PathBuf::from(s);
        assert!(needs_overwrite_check(&p("報告"), &p("報告.html"), true));
        assert!(!needs_overwrite_check(&p("報告"), &p("報告.html"), false));
        // 選んだ名前のままなら、保存の画面が確かめている
        assert!(!needs_overwrite_check(
            &p("報告.html"),
            &p("報告.html"),
            true
        ));
    }

    /// 保存の画面で名前から拡張子を消しても、拡張子の無いファイルにしない（レビュー 8 の未確認の疑い 5）
    #[test]
    fn missing_extension_is_added() {
        let p = |s: &str| PathBuf::from(s);
        assert_eq!(
            with_default_ext(p(r"C:\出力\会議"), "html"),
            p(r"C:\出力\会議.html")
        );
        assert_eq!(
            with_default_ext(p(r"C:\出力\会議.pdf"), "pdf"),
            p(r"C:\出力\会議.pdf")
        );
        // 自分で付けた別の拡張子は、そのまま
        assert_eq!(
            with_default_ext(p(r"C:\出力\会議.htm"), "html"),
            p(r"C:\出力\会議.htm")
        );
    }
}
