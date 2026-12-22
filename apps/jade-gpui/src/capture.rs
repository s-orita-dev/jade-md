//! 書き留め窓（X1。Electron 版に無い機能）: ほかのアプリの上に出したままにできる小さな窓で、
//! 書いた文字を Vault のメモとして保存する。決まったことは docs/x0-candidates.md にある。
//!
//! - 入力欄は本体と同じ Editor を、新しいメモとして使う（IME・Markdown の編集・1 行目からの名前の決め方・保存が本体と同じになる）
//! - Ctrl+Enter（Ctrl+S も）で保存し、空の新しいメモに替える。書くたびに新しいメモになる。Esc と × は隠すだけで、書きかけは残す
//! - 書きかけは入力が止まって 0.3 秒後と終わる前に capture-draft.md へ書き、Jade を終えても次に開いたときに戻す
//! - 保存先は保存するときの Vault の一番上のフォルダ（`TargetSource` で本体から読む。窓を開いた後にフォルダを変えても追う）
//! - 窓の持ち主は main.rs の常駐の知らせを受けるループ（`Slot`）。開くのは最初に呼ばれたときだけで、後は隠す・出すを繰り返す
//! - 最前面にするのとタスクバーに出さないのは resident::pin_on_top（Win32）

use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, AppContext as _, Bounds, Context, Entity, FocusHandle, Focusable, InteractiveElement,
    IntoElement, KeyBinding, ParentElement, Pixels, Render, Styled, Subscription, TitlebarOptions,
    Window, WindowBounds, WindowHandle, WindowOptions, actions, div, point, px, size,
};

use crate::editor::{Editor, EditorEvent, EditorInit};
use crate::i18n::{n_, tf, tr};
use crate::resident;

actions!(capture, [Save, Hide]);

/// 窓の題（タスクバーにも Alt+Tab にも出ないが、確認の道具が窓を見分けるのに使う）
pub const TITLE: &str = "Jade 書き留め";

/// 窓の下に出す操作の案内
const HINT: &str = n_("Ctrl+Enter で保存 ・ Esc で隠す");

/// 保存先（Vault の一番上のフォルダ）。仮想パスの先頭の名前と、実際のフォルダ
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub folder: String,
    pub dir: PathBuf,
}

/// 今の保存先を本体から読むもの（フォルダを 1 つも開いていなければ None）
pub type TargetSource = Rc<dyn Fn(&App) -> Option<Target>>;

/// 書き留め窓のキー（編集欄のキーより後に登録する。Ctrl+Enter は編集欄ではチェックボックスの切り替えなので、
/// 同じ深さの「Capture > Editor」で後から登録したものを先に使わせる。Esc は編集欄が使わなかったとき（補完などが無いとき）だけ届く）
pub fn bind_keys(cx: &mut App) {
    let editor = Some("Capture > Editor");
    cx.bind_keys([
        KeyBinding::new("ctrl-enter", Save, editor),
        KeyBinding::new("ctrl-s", Save, editor),
        // 編集欄の上書き保存（Ctrl+Shift+S）も、書き留め窓では同じ保存にする
        KeyBinding::new("ctrl-shift-s", Save, editor),
        KeyBinding::new("escape", Hide, Some("Capture")),
    ]);
}

/// 保存できるか。できなければ、窓の下に出す理由
fn check(body: &str, target: Option<&Target>) -> Result<(), &'static str> {
    if body.trim().is_empty() {
        Err(tr("空のメモは保存しません"))
    } else if target.is_none() {
        Err(tr(
            "フォルダを開いていないため保存できません（本体でフォルダを開いてください）",
        ))
    } else {
        Ok(())
    }
}

/// 保存したことの知らせ（ファイルの名前を出す）
fn saved_message(path: &Path) -> String {
    let name = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    tf!("「{name}」を保存しました", name = name)
}

pub struct CaptureView {
    editor: Entity<Editor>,
    _editor_events: Subscription,
    target: TargetSource,
    /// 窓の下に出す知らせ（保存した・保存できない）。無ければ操作の案内を出す
    status: Option<String>,
    /// 書きかけを書く時計の番号（続けて入力している間は、前の時計を捨てる）
    draft_seq: u64,
    /// 終わる前に書きかけを書く（トレイの「終了」・今すぐ再起動・本体の × のどれで終わっても通る）
    _on_quit: Subscription,
}

impl CaptureView {
    fn new(target: TargetSource, cx: &mut Context<Self>) -> Self {
        let (editor, sub) = new_editor(target(cx), cx);
        // 前回、保存せずに終わった書きかけを戻す（未保存のままにする。保存すると確定する）
        let restored = draft_path().and_then(|p| read_draft(&p));
        if let Some(body) = &restored {
            editor.update(cx, |e, cx| e.start_from_template(body, None, None, cx));
            // 戻した書き換えの知らせ（Changed）は後で届いて案内に戻すので、その後に出す
            let this = cx.weak_entity();
            cx.defer(move |cx| {
                let _ = this.update(cx, |this, cx| {
                    this.status = Some(tr("前回の書きかけを戻しました").into());
                    cx.notify();
                });
            });
        }
        let on_quit = cx.on_app_quit(|this: &mut Self, cx| {
            this.write_draft_now(cx);
            async {}
        });
        Self {
            editor,
            _editor_events: sub,
            target,
            status: None,
            draft_seq: 0,
            _on_quit: on_quit,
        }
    }

    /// 今の本文を書きかけとして書く（空なら消す）。書けなければ記録に残す
    fn write_draft_now(&self, cx: &App) {
        let Some(path) = draft_path() else {
            return;
        };
        if let Err(e) = write_draft(&path, self.editor.read(cx).body_text()) {
            crate::errlog::record("error", &format!("書き留め窓の書きかけを残せません: {e}"));
        }
    }

    /// 入力が止まって 0.3 秒後に書きかけを書く（本体の下書きと同じ間。落ちたとき・サインアウトでも残すため）
    fn schedule_draft(&mut self, cx: &mut Context<Self>) {
        self.draft_seq += 1;
        let seq = self.draft_seq;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(300))
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.draft_seq == seq {
                    this.write_draft_now(cx);
                }
            });
        })
        .detach();
    }

    /// まだ保存していない編集欄を、今の一番上のフォルダへ向け直す（名前は保存のときに本文の 1 行目から決まる）。
    /// 書き留め窓の Save を通らない保存（表のセルの Ctrl+S など）も、この場所に書く
    fn retarget(&mut self, cx: &mut Context<Self>) {
        let Some(t) = (self.target)(cx) else {
            return;
        };
        self.editor.update(cx, |e, _| {
            if e.is_new {
                e.moved(String::new(), t.dir.join("無題.md"), t.folder);
            }
        });
    }

    fn save(&mut self, _: &Save, window: &mut Window, cx: &mut Context<Self>) {
        let target = (self.target)(cx);
        if let Err(e) = check(self.editor.read(cx).body_text(), target.as_ref()) {
            self.status = Some(e.into());
            cx.notify();
            return;
        }
        self.retarget(cx);
        // 保存できなかったとき（他のアプリとの食い違いなど）は、SaveFailed の知らせで理由が出る。書いた文字は残す
        self.editor.update(cx, |e, cx| e.save_if_dirty(cx));
        // 保存は裏で書く。書き終えてから（書けたら）、空の編集欄に替える（画面のスレッドは塞がない。R162 の 3）
        match self.editor.update(cx, |e, _| e.when_saved()) {
            None => self.after_save(window, cx),
            Some(saved) => cx
                .spawn_in(window, async move |this, cx| {
                    let _ = saved.await;
                    let _ = this.update_in(cx, |this, window, cx| this.after_save(window, cx));
                })
                .detach(),
        }
    }

    /// 保存を書き終えた。書けて、その後に打っていなければ、保存した場所を出し、空の編集欄に替える
    fn after_save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let e = self.editor.read(cx);
        if e.body_dirty() || e.is_new {
            return;
        }
        self.status = Some(saved_message(self.editor.read(cx).real_path()));
        cx.notify();
        // 空の編集欄に替えるのは、保存が出した知らせ（「保存しましたが、履歴に残せませんでした」など）を受け取った後にする
        cx.defer_in(window, |this, window, cx| {
            let (editor, sub) = new_editor((this.target)(cx), cx);
            this.editor = editor;
            this._editor_events = sub;
            // 保存した書きかけは残さない（次の起動で同じ文を戻さない）
            this.write_draft_now(cx);
            cx.focus_self(window);
            cx.notify();
        });
    }

    fn hide(&mut self, _: &Hide, window: &mut Window, _: &mut Context<Self>) {
        hide(window);
    }
}

/// 空の新しいメモの編集欄と、その知らせの受け取り。場所は保存先の仮の名前（保存のときに 1 行目から決め直す）
fn new_editor(
    target: Option<Target>,
    cx: &mut Context<CaptureView>,
) -> (Entity<Editor>, Subscription) {
    let (folder, dir) = target.map_or_else(Default::default, |t| (t.folder, t.dir));
    let init = EditorInit {
        file: String::new(),
        path: dir.join("無題.md"),
        folder,
        is_new: true,
        body: String::new(),
        raw_frontmatter: None,
        updated_ms: 0.0,
        readonly: false,
        link_exists: Rc::new(|_: &str| false),
        heading_source: Rc::new(|_: &str| Vec::new()),
        zoom: 1.0,
    };
    let editor = cx.new(|cx| {
        let mut e = Editor::new(init, cx);
        // 書き留め窓は小さいので、設定によらず長い行を折り返す（2026-12-03 のユーザーの決め）
        e.set_always_wrap();
        e
    });
    let sub = cx.subscribe(&editor, |this, _, event: &EditorEvent, cx| match event {
        EditorEvent::SaveFailed(e) | EditorEvent::HistoryFailed(e) | EditorEvent::Notice(e) => {
            this.status = Some(e.clone());
            cx.notify();
        }
        EditorEvent::Changed => {
            this.schedule_draft(cx);
            // 書き始めたら、前の保存の知らせを消して案内に戻す
            if this.status.take().is_some() {
                cx.notify();
            }
        }
        _ => {}
    });
    (editor, sub)
}

impl Focusable for CaptureView {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.editor.focus_handle(cx)
    }
}

impl Render for CaptureView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let status = self.status.clone().unwrap_or_else(|| tr(HINT).into());
        div()
            .key_context("Capture")
            .on_action(cx.listener(Self::save))
            .on_action(cx.listener(Self::hide))
            .size_full()
            .flex()
            .flex_col()
            .bg(crate::theme::bg())
            // 窓の根なので、字体・大きさ・色を本体の窓と同じに決める（決めないと GPUI の既定の字体になる）
            .map(crate::style::root_text)
            .child(div().flex_1().min_h_0().child(self.editor.clone()))
            .child(
                div()
                    .px_3()
                    .py_1()
                    .border_t_1()
                    .border_color(crate::theme::border())
                    .bg(crate::theme::bar_bg())
                    .text_xs()
                    .text_color(crate::theme::muted())
                    .child(status),
            )
    }
}

/// 書き留め窓（まだ開いていなければ None）
pub type Slot = Option<WindowHandle<CaptureView>>;

/// 書き留め窓を出す・隠す。前に出ていれば隠し、そうでなければ前に出して入力欄へカーソルを置く（本体の toggleWindow と同じ）
pub fn toggle(slot: &mut Slot, target: &TargetSource, cx: &mut App) {
    if let Some(handle) = slot {
        let shown = handle.update(cx, |view, window, cx| {
            if resident::is_foreground(window) {
                hide(window);
            } else {
                show(view, window, cx);
            }
        });
        if shown.is_ok() {
            return;
        }
        // 窓が無くなっていた（閉じられた）ので開き直す
        *slot = None;
    }
    *slot = open(target, cx);
}

/// 出ていれば隠す（共有中に呼び出しのキーを押したとき）
pub fn hide_shown(slot: &Slot, cx: &mut App) {
    if let Some(handle) = slot {
        let _ = handle.update(cx, |_, window, _| {
            if resident::is_foreground(window) {
                hide(window);
            }
        });
    }
}

fn show(view: &mut CaptureView, window: &mut Window, cx: &mut Context<CaptureView>) {
    view.retarget(cx);
    // 出す前に付ける（タスクバーに出さない）。隠している間にほかのアプリが最前面を取ることもあるので、出すたびに付け直す
    resident::pin_on_top(window);
    resident::show_window(window);
    cx.focus_self(window);
}

/// 位置と大きさを覚えてから隠す。HWND が取れなければ false（× では閉じる）
fn hide(window: &mut Window) -> bool {
    remember(window);
    resident::hide_window(window)
}

/// 書き留め窓の位置と大きさ（論理ピクセル）。次に開いたときに同じ所に出す
#[derive(Debug, Clone, Copy, PartialEq)]
struct SavedRect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

impl SavedRect {
    fn from_json(text: &str) -> Option<Self> {
        let v = crate::ui_state::parse_json(text).ok()?;
        let n = |k: &str| v[k].as_f64().map(|f| f as f32);
        let r = Self {
            x: n("x")?,
            y: n("y")?,
            w: n("w")?,
            h: n("h")?,
        };
        // 窓の最小の大きさより小さい・壊れた値は使わない（既定の大きさで開く）
        (r.w >= MIN_W && r.h >= MIN_H && r.x.is_finite() && r.y.is_finite()).then_some(r)
    }

    fn to_json(self) -> String {
        serde_json::json!({ "x": self.x, "y": self.y, "w": self.w, "h": self.h }).to_string()
    }
}

const MIN_W: f32 = 240.;
const MIN_H: f32 = 120.;

/// 覚えておくファイル（本体の ui-state.json と同じフォルダ。窓 1 つ分の値なので分けて持つ）
fn rect_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|d| Path::new(&d).join("jade-gpui").join("capture-window.json"))
}

fn remember(window: &Window) {
    let WindowBounds::Windowed(b) = window.window_bounds() else {
        return;
    };
    let Some(path) = rect_path() else {
        return;
    };
    let rect = SavedRect {
        x: f32::from(b.origin.x),
        y: f32::from(b.origin.y),
        w: f32::from(b.size.width),
        h: f32::from(b.size.height),
    };
    // 書けなくても窓は使える。次は既定の位置に出るだけなので、記録だけ残す
    if let Err(e) = std::fs::write(&path, rect.to_json()) {
        crate::errlog::record("error", &format!("書き留め窓の位置を覚えられません: {e}"));
    }
}

/// 終わる前に、書き留め窓の位置と大きさを覚える（隠した窓も、最後の位置と大きさを持っている）
pub fn remember_on_quit(slot: &Slot, cx: &mut App) {
    if let Some(handle) = slot {
        let _ = handle.update(cx, |_, window, _| remember(window));
    }
}

/// 書きかけを置くファイル（本体の下書きは ui-state.json にあるが、書き留め窓は本体のタブと別に持つので分ける）
fn draft_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|d| Path::new(&d).join("jade-gpui").join("capture-draft.md"))
}

/// 書きかけを書く。空なら消す（保存した後・消した後に、前の書きかけを戻さないため）
fn write_draft(path: &Path, body: &str) -> std::io::Result<()> {
    if body.trim().is_empty() {
        return match std::fs::remove_file(path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    }
    std::fs::write(path, body)
}

/// 前回の書きかけ（無い・空なら None）
fn read_draft(path: &Path) -> Option<String> {
    std::fs::read_to_string(path)
        .ok()
        .filter(|b| !b.trim().is_empty())
}

/// 覚えた位置と大きさ。その位置がどの画面にも入らなければ（画面を外したなど）None（本体の窓と同じ）
fn saved_bounds(cx: &App) -> Option<Bounds<Pixels>> {
    let r = SavedRect::from_json(&std::fs::read_to_string(rect_path()?).ok()?)?;
    let probe = point(px(r.x + 40.), px(r.y + 20.));
    cx.displays()
        .iter()
        .any(|d| d.bounds().contains(&probe))
        .then(|| Bounds::new(point(px(r.x), px(r.y)), size(px(r.w), px(r.h))))
}

fn open(target: &TargetSource, cx: &mut App) -> Slot {
    let target = target.clone();
    let bounds =
        saved_bounds(cx).unwrap_or_else(|| Bounds::centered(None, size(px(480.), px(320.)), cx));
    let handle = cx
        .open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some(TITLE.into()),
                    ..Default::default()
                }),
                // 最前面とタスクバーの扱いを付けてから出す
                show: false,
                is_minimizable: false,
                window_min_size: Some(size(px(MIN_W), px(MIN_H))),
                ..Default::default()
            },
            |_, cx| cx.new(|cx| CaptureView::new(target, cx)),
        )
        .map_err(|e| crate::errlog::record("error", &format!("書き留め窓を開けません: {e}")))
        .ok()?;
    let _ = handle.update(cx, |view, window, cx| {
        // × は隠すだけにする（書きかけを捨てない。次に呼ぶと同じ所から続けられる）
        window.on_window_should_close(cx, |window, _| !hide(window));
        show(view, window, cx);
    });
    Some(handle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_rect_with_bom() {
        let r = SavedRect::from_json("\u{FEFF}{\"x\":1,\"y\":2,\"w\":300,\"h\":200}");
        assert!(r.is_some());
    }

    #[test]
    fn saves_only_text_with_a_folder() {
        let target = Target {
            folder: "Vault".into(),
            dir: PathBuf::from(r"C:\Vault"),
        };
        assert_eq!(check("メモ", Some(&target)), Ok(()));
        assert_eq!(check(" \n\t", Some(&target)), Err("空のメモは保存しません"));
        assert!(
            check("メモ", None)
                .unwrap_err()
                .contains("フォルダを開いていない")
        );
    }

    #[test]
    fn rect_round_trips_and_rejects_broken_values() {
        let r = SavedRect {
            x: -1200.5,
            y: 80.0,
            w: 480.0,
            h: 320.0,
        };
        assert_eq!(SavedRect::from_json(&r.to_json()), Some(r));
        // 最小より小さい・欠けた・壊れた値は使わない
        assert_eq!(
            SavedRect::from_json(r#"{"x":0,"y":0,"w":100,"h":320}"#),
            None
        );
        assert_eq!(SavedRect::from_json(r#"{"x":0,"y":0,"w":480}"#), None);
        assert_eq!(SavedRect::from_json("壊れた"), None);
    }

    #[test]
    fn 書きかけは終わっても次の起動で戻り_空にすると消える() {
        let dir =
            std::env::temp_dir().join(format!("jade-gpui-capture-draft-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("capture-draft.md");
        write_draft(&path, "# 会議\r\n書きかけ").unwrap();
        assert_eq!(read_draft(&path).as_deref(), Some("# 会議\r\n書きかけ"));
        // 保存して空の編集欄に替えたら、前の書きかけは残さない
        write_draft(&path, "  \n").unwrap();
        assert_eq!(read_draft(&path), None);
        assert!(!path.exists());
        // 無いファイルを消すのは失敗にしない
        write_draft(&path, "").unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn message_names_the_file() {
        assert_eq!(
            saved_message(Path::new(r"C:\Vault\会議の要点 (2).md")),
            "「会議の要点 (2)」を保存しました"
        );
    }
}
