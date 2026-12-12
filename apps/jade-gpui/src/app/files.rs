//! メモ以外のファイル（Electron 版の extensions/fileviewer）。
//! - 設定の「ツリーに出す拡張子」のファイルを、メモと一緒にツリーに出す（中身は読まない）
//! - 画像（svg・png・jpg など）はタブに開く（拡大・移動・コピー。編集欄の画像の形 = lightbox.rs の in_tab）
//! - それ以外は既定のアプリで開く。プログラム（exe・bat・ps1 など）は実行せず、入っているフォルダを開く

use super::*;
use crate::i18n::{tf, tr};

/// 既定のアプリで開いている間の印を、長くても出しておく時間（アプリが裏で開いて前に出ないこともあるので切り上げる。
/// Electron 版の fileviewer/index.js 23 行の OPEN_WAIT）
const OPEN_WAIT: Duration = Duration::from_secs(5);

impl JadeApp {
    /// ツリーのファイルの行を押した（画像はタブに開く。それ以外は既定のアプリで開く）。
    /// `preview` なら、メモと同じく仮開きのタブで開く（設定「仮開き」がオンのとき。Electron 版の fileviewer/index.js 75 行）
    pub(super) fn open_file(
        &mut self,
        idx: usize,
        preview: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(f) = self.files.get(idx).cloned() else {
            return;
        };
        if !crate::image_store::is_image_path(Path::new(&f.name)) {
            return self.open_external(idx, cx);
        }
        let Some(editor) = self.image_editor_for(&f, cx) else {
            return;
        };
        self.tabs
            .open(editor.clone(), preview && crate::prefs::preview_tabs());
        self.forget_closed_image_tabs(cx);
        self.doc = Some(OpenDoc {
            memo: None,
            editor: editor.clone(),
            backlinks: Vec::new(),
            links: Vec::new(),
        });
        window.focus(&editor.focus_handle(cx));
        self.save_ui(cx);
        cx.notify();
    }

    /// どのペインのタブにも無くなった画像のタブの編集欄を捨てる（仮開きのタブが次のメモ・画像と入れ替わったとき）。
    /// 画像のタブの編集欄は、解いた画像（大きい SVG は 1 枚で数百 MB）を持つので、残すとメモリが増え続ける。
    /// メモの編集欄は、今までどおり残す（カーソルの位置などを覚えておく）
    pub(super) fn forget_closed_image_tabs(&mut self, cx: &mut Context<Self>) {
        let open: Vec<Entity<Editor>> = self
            .tabs
            .items()
            .iter()
            .chain(self.other.iter().flat_map(|p| p.tabs.items()))
            .map(|t| t.id.clone())
            .collect();
        self.editors
            .retain(|_, o| !o.editor.read(cx).is_image_tab() || open.contains(&o.editor));
    }

    /// 画像のファイルのタブの編集欄（開いたことがあれば、それを使う）
    pub(super) fn image_editor_for(
        &mut self,
        f: &jade_core::FileEntry,
        cx: &mut Context<Self>,
    ) -> Option<Entity<Editor>> {
        if let Some(open) = self.editors.get(&f.file) {
            return Some(open.editor.clone());
        }
        let Some(path) = self.real_path(&f.file) else {
            self.notify(tf!("ファイルの場所が分かりません: {path}", path = f.file));
            return None;
        };
        let init = EditorInit {
            file: f.file.clone(),
            path: path.clone(),
            folder: f.folder.clone(),
            is_new: false,
            body: String::new(),
            raw_frontmatter: None,
            updated_ms: f.updated_ms,
            readonly: true,
            link_exists: Rc::new(|_: &str| false),
            heading_source: Rc::new(|_: &str| Vec::new()),
            zoom: self.cur_zoom(),
        };
        let editor = cx.new(|cx| {
            let mut e = Editor::new(init, cx);
            e.open_image_tab(path);
            e
        });
        let subscription = cx.subscribe(&editor, |this, editor, event: &EditorEvent, cx| {
            this.on_editor_event(editor, event, cx)
        });
        self.editors.insert(
            f.file.clone(),
            OpenEditor {
                editor: editor.clone(),
                _subscription: subscription,
            },
        );
        Some(editor)
    }

    /// 既定のアプリで開く（プログラムは実行せず、入っているフォルダを開く。Electron 版の openLinkTarget と同じ）
    pub(super) fn open_external(&mut self, idx: usize, cx: &mut Context<Self>) {
        let Some(f) = self.files.get(idx).cloned() else {
            return;
        };
        let Some(path) = self.real_path(&f.file) else {
            return;
        };
        if path.exists() && crate::href::is_runnable(&path) {
            cx.reveal_path(&path);
            self.notify(tr("プログラムは実行しません。入っているフォルダを開きました").into());
            cx.notify();
            return;
        }
        // 開いている途中に、もう一度押された（Electron 版の fileviewer/index.js 27 行）
        if self.opening.contains_key(&f.file) {
            return;
        }
        self.opening.insert(f.file.clone(), false);
        cx.notify();
        // 開いている間は、行にくるくる回る印を出す（画面全体は待たせない）。アプリが立ち上がり終わった時点は分からないので、
        //   ほかのアプリが前に出てこの窓が裏に回る（loading.rs の rescan_on_activate）か、OPEN_WAIT たつまで出す。
        //   開けなければ、知らせてすぐ消す（fileviewer/index.js 19〜38 行）
        let file = f.file.clone();
        cx.spawn(async move |this, cx| {
            if let Some(d) = crate::e2e_outside::slow_open() {
                cx.background_executor().timer(d).await;
            }
            let r = cx
                .background_executor()
                .spawn(async move {
                    // 理由の文は Electron 版の links.js 41 行と同じ
                    if path.exists() {
                        shell_open(&path)
                    } else {
                        Err(tf!("見つかりません: {path}", path = path.display()))
                    }
                })
                .await;
            // 開けて、窓が前にあれば、裏に回るまで（長くても OPEN_WAIT）印を出す。前に無ければ、すぐ消す
            //   （Electron 版の fileviewer/index.js 33 行の if (document.hasFocus()) await waitForBlur(OPEN_WAIT)）
            let wait = this
                .update(cx, |this, cx| {
                    cx.notify();
                    match r {
                        Ok(()) => {
                            this.notify(tf!("既定のアプリで開きました: {name}", name = f.name));
                            // ここからは、窓が裏に回ったら印を消す（開く前に裏に回っても消さない。fileviewer/index.js 31 行）
                            let front = this.window_active;
                            if let Some(launched) = this.opening.get_mut(&file) {
                                *launched = true;
                            }
                            front
                        }
                        // Electron 版は alert なので、閉じるまで残す
                        Err(e) => {
                            this.notify_error(open_failed_text(&e));
                            false
                        }
                    }
                })
                .unwrap_or(false);
            if wait {
                cx.background_executor().timer(OPEN_WAIT).await;
            }
            let _ = this.update(cx, |this, cx| {
                if this.opening.remove(&file).is_some() {
                    cx.notify();
                }
            });
        })
        .detach();
    }
}

impl JadeApp {
    /// 既定のアプリで開く。開けなければ理由を出す（GPUI の open_with_system は失敗を記録に書くだけで、使う人には何も出ないため）
    pub(super) fn open_in_default_app(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let r = cx
                .background_executor()
                .spawn(async move { shell_open(&path) })
                .await;
            if let Err(e) = r {
                let _ = this.update(cx, |this, cx| {
                    // Electron 版は alert なので、閉じるまで残す
                    this.notify_error(open_failed_text(&e));
                    cx.notify();
                });
            }
        })
        .detach();
    }
}

/// ファイルを既定のアプリで開けなかったときの知らせ（fileviewer/index.js 31 行・links.js 50 行）
fn open_failed_text(e: &str) -> String {
    tf!("ファイルを開けませんでした。\n{e}", e = e)
}

/// 既定のアプリで開く（ShellExecuteW の open。GPUI の open_with_system と同じ呼び方で、失敗を返す）
#[cfg(windows)]
fn shell_open(path: &Path) -> Result<(), String> {
    // E2E のときは開かずに記録する。無いファイルは、OS と同じく開けない（e2e_outside.rs）
    if crate::e2e_outside::opened("open", &path.display().to_string()) {
        return if path.exists() {
            Ok(())
        } else {
            Err(tr("指定されたファイルが見つかりません。").into())
        };
    }
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWDEFAULT;
    use windows::core::{HSTRING, w};
    let ret = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            &HSTRING::from(path.as_os_str()),
            None,
            None,
            SW_SHOWDEFAULT,
        )
    };
    // 32 以下は失敗（ShellExecuteW の決まり）
    if ret.0 as isize <= 32 {
        Err(std::io::Error::last_os_error().to_string())
    } else {
        Ok(())
    }
}

#[cfg(not(windows))]
fn shell_open(_: &Path) -> Result<(), String> {
    Err(tr("この OS では開けません").into())
}

#[cfg(test)]
mod tests {
    #[test]
    fn ファイルを開けなかった文は_electron_版と同じ() {
        // fileviewer/index.js 31 行・links.js 50 行（2 行目にエラーの文）
        assert_eq!(
            super::open_failed_text("指定されたファイルに関連付けられたアプリがありません"),
            "ファイルを開けませんでした。\n指定されたファイルに関連付けられたアプリがありません"
        );
    }
}
