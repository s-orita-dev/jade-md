//! 画面の状態の記憶・テーマ・本文の拡大縮小

use super::*;

/// ui-state.json に書くタブの並び
#[derive(Debug, PartialEq)]
struct SavedTabs {
    left: Vec<String>,
    right: Vec<String>,
    active_right: bool,
    pinned: Vec<String>,
}

/// 書くタブの並び。前回のタブを開き直す前（最初の読み込みの前・読めなかった間）は、今のタブは空なので、前回の記憶を書く
/// （Electron 版 nav.js 313 行の tabsRestored。下書きの pending_drafts と同じ考え方）
fn tabs_to_save(restored: bool, now: SavedTabs, before: SavedTabs) -> SavedTabs {
    if restored { now } else { before }
}

/// タブのうち `keep` に合うもののファイル（仮想パス。保存前の新しいメモは除く）
fn tab_files(
    tabs: &crate::tabs::Tabs<Entity<Editor>>,
    cx: &App,
    keep: impl Fn(&crate::tabs::Tab<Entity<Editor>>) -> bool,
) -> Vec<String> {
    tabs.items()
        .iter()
        .filter(|t| keep(t))
        .map(|t| t.id.read(cx).file.clone())
        .filter(|f| !f.is_empty())
        .collect()
}

impl JadeApp {
    /// 窓の今の位置と大きさ（最大化していれば、元に戻したときの位置も）。最小化中は None（覚えない）
    pub fn window_now(window: &gpui::Window) -> Option<crate::ui_state::WindowRect> {
        if crate::resident::is_minimized(window) {
            return None;
        }
        let (b, maximized) = match window.window_bounds() {
            gpui::WindowBounds::Windowed(b) => (b, false),
            gpui::WindowBounds::Maximized(b) | gpui::WindowBounds::Fullscreen(b) => (b, true),
        };
        Some(crate::ui_state::WindowRect {
            x: f32::from(b.origin.x),
            y: f32::from(b.origin.y),
            w: f32::from(b.size.width),
            h: f32::from(b.size.height),
            maximized,
        })
    }

    /// ウィンドウを閉じるときの位置と大きさを記憶する（`now` は window_now。最小化中は前に覚えた値のまま）
    pub fn remember_window(&mut self, now: Option<crate::ui_state::WindowRect>, cx: &App) {
        if let Some(r) = crate::ui_state::window_to_write(self.window_rect, now) {
            self.window_rect = Some(r);
        }
        self.save_ui(cx);
    }

    /// 窓を動かす・大きさを変えるたびに呼ぶ: 0.5 秒おいて位置と大きさを覚える（続けて動かしている間は待つ）。
    /// 閉じるときだけでなく覚えるのは、トレイに置いたまま OS を終わらせたとき（GPUI は WM_ENDSESSION を扱わない。quit.rs）に、
    /// 変えた位置と大きさを失わないため（Electron 版 main/window.js の scheduleSaveBounds）。
    /// 最小化中と、前に覚えた値と同じときは書かない（無駄に ui-state.json を書き直さないため）
    pub fn schedule_remember_window(
        &mut self,
        now: Option<crate::ui_state::WindowRect>,
        cx: &mut Context<Self>,
    ) {
        self.window_save_seq += 1;
        let seq = self.window_save_seq;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(500))
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.window_save_seq != seq {
                    return;
                }
                if let Some(r) = crate::ui_state::window_to_write(this.window_rect, now) {
                    this.window_rect = Some(r);
                    this.save_ui(cx);
                }
            });
        })
        .detach();
    }

    /// 画面の状態を記憶する（書けなくても、画面の操作は続ける）
    pub(super) fn save_ui(&self, cx: &App) {
        let _span = crate::jank::span("画面の状態を書く（ui-state.json）");
        let Some(path) = &self.ui_path else {
            return;
        };
        let mut collapsed: Vec<String> = self.collapsed.iter().cloned().collect();
        collapsed.sort();
        let mut tags_closed: Vec<String> = self.tags_closed.iter().cloned().collect();
        tags_closed.sort();
        // 分割していれば左右のペインのタブを分けて覚える（操作中のペインが左とは限らない）
        let other = self.other.as_ref().map(|o| &o.tabs);
        let (left, right) = match other {
            Some(o) if !self.active_left => (o, Some(&self.tabs)),
            _ => (&self.tabs, other),
        };
        let mut tabs = tabs_to_save(
            // フォルダを 1 つも開いていない間は、前回のタブを戻す番が来ない。フォルダの外のメモを開いていれば、今のタブを書く
            self.tabs_restored || (self.roots.is_empty() && !self.editors.is_empty()),
            SavedTabs {
                left: tab_files(left, cx, |_| true),
                right: right.map_or_else(Vec::new, |r| tab_files(r, cx, |_| true)),
                active_right: right.is_some() && !self.active_left,
                pinned: tab_files(&self.tabs, cx, |t| t.pinned)
                    .into_iter()
                    .chain(
                        self.other
                            .iter()
                            .flat_map(|o| tab_files(&o.tabs, cx, |t| t.pinned)),
                    )
                    .collect(),
            },
            SavedTabs {
                left: self.restore_tabs.clone(),
                right: self.restore_right_tabs.clone(),
                active_right: self.restore_active_right,
                pinned: self.restore_pinned.clone(),
            },
        );
        // まだ読めていないフォルダの外のメモのタブも、忘れない（loose.rs）
        tabs.active_right |= tabs.right.is_empty()
            && self.restore_active_right
            && self.loose_tabs.iter().any(|t| t.right);
        tabs.left = self.with_loose_tabs(tabs.left, false);
        tabs.right = self.with_loose_tabs(tabs.right, true);
        let pinned = self.loose_tabs.iter().filter(|t| t.pinned);
        tabs.pinned.extend(pinned.map(|t| t.file.clone()));
        let state = crate::ui_state::UiState {
            zoom: self.zoom,
            share_zoom: self.share_zoom,
            show_sidebar: self.show_sidebar,
            sidebar_yielded: self.side_yield,
            sidebar_forced: self.side_force,
            show_panel: self.show_panel,
            collapsed,
            tags_closed,
            recent: self.marks.recent().to_vec(),
            // 前の版の印。テーマは設定の theme に持つので、もう書かない（古いファイルの値は次の保存で消える）
            dark: None,
            window: self.window_rect,
            favorites: self.marks.favorites_to_save(),
            tabs: tabs.left,
            right_tabs: tabs.right,
            active_right: tabs.active_right,
            pane_ratio: self.pane_ratio,
            sidebar_width: self.side_w,
            side_status_open: self.side_status_open,
            side_tags_open: self.side_tags_open,
            favorites_open: self.favorites_open,
            old_panes: self.old_panes.clone(),
            locked: self.marks.locked_to_save(),
            recent_commands: self.recent_commands.clone(),
            var_values: crate::vars::remembered_all(),
            drafts: self.drafts_to_save(cx),
            roots: self.ui_roots.clone(),
            sort_key: self.sort_key.key().to_owned(),
            hidden_folders: self.hidden_folders.clone(),
            prefs: Some(crate::prefs::snapshot()),
            pinned: tabs.pinned,
        };
        // 書くのは画面のスレッドの外で（ディスクが混むと止まるため。R162）。書けなければ、そちらで記録する
        state.save_later(path);
    }

    /// 暗いテーマならライト、明るいテーマならダークに決める（画面下のボタン・コマンドパレット）
    pub(super) fn toggle_theme(&mut self, cx: &mut Context<Self>) {
        self.apply_appearance(if theme::is_dark() { "light" } else { "dark" }, cx);
    }

    // ---------- 本文の拡大・縮小 ----------

    /// 今の本文の倍率。共有モード中は、ふだんとは別の倍率（既定 150%）を使う（zoom.js 15〜18 行）
    pub(super) fn cur_zoom(&self) -> f32 {
        if crate::share::is_sharing() {
            self.share_zoom.unwrap_or(crate::style::SHARE_ZOOM)
        } else {
            self.zoom
        }
    }

    /// 倍率の既定（Ctrl+0・右下の倍率を押したときに戻す値。共有モード中は 150%。zoom.js 18・40 行）
    pub(super) fn default_zoom(&self) -> f32 {
        if crate::share::is_sharing() {
            crate::style::SHARE_ZOOM
        } else {
            1.0
        }
    }

    pub(super) fn set_zoom(&mut self, zoom: f32, cx: &mut Context<Self>) {
        if crate::share::is_sharing() {
            // 既定と同じなら覚えない（zoom.js 33 行）
            self.share_zoom = (zoom != crate::style::SHARE_ZOOM).then_some(zoom);
        } else {
            self.zoom = zoom;
        }
        self.save_ui(cx);
        self.apply_zoom(cx);
    }

    /// 開いている編集欄に、今の倍率を掛ける（共有モードを始めた・終えたときにも呼ぶ。zoom.js の applyZoom）
    pub(super) fn apply_zoom(&mut self, cx: &mut Context<Self>) {
        let zoom = self.cur_zoom();
        let editors: Vec<Entity<Editor>> =
            self.editors.values().map(|e| e.editor.clone()).collect();
        for e in editors {
            e.update(cx, |e, cx| e.set_zoom(zoom, cx));
        }
        cx.notify();
    }

    pub(super) fn zoom_in(&mut self, _: &ZoomIn, _: &mut Window, cx: &mut Context<Self>) {
        self.set_zoom(crate::style::step_zoom(self.cur_zoom(), 1), cx);
    }

    pub(super) fn zoom_out(&mut self, _: &ZoomOut, _: &mut Window, cx: &mut Context<Self>) {
        self.set_zoom(crate::style::step_zoom(self.cur_zoom(), -1), cx);
    }

    /// Ctrl+ホイールで本文を拡大・縮小する。
    /// 本文の一覧はホイールを泡立ち（Bubble）の段で受けてスクロールするため、
    /// 先に走る捕獲（Capture）の段で受けて、Ctrl のときはスクロールさせない
    pub(super) fn ctrl_wheel_zoom(&self, cx: &Context<Self>) -> impl IntoElement {
        let weak = cx.weak_entity();
        canvas(
            |_, _, _| (),
            move |_, _, window, _| {
                window.on_mouse_event(move |ev: &ScrollWheelEvent, phase, window, cx| {
                    // 画像の拡大表示を開いている間は、本文ではなく画像を拡大する（拡大表示の側で受ける）
                    if phase != DispatchPhase::Capture
                        || !ev.modifiers.control
                        || crate::editor::lightbox_open()
                        || this_is_image_tab(&weak, cx)
                    {
                        return;
                    }
                    cx.stop_propagation();
                    let dy = f32::from(ev.delta.to_pixels(window.viewport_size()).y);
                    let _ = weak.update(cx, |this, cx| {
                        let steps = crate::style::wheel_zoom_steps(&mut this.wheel_acc, dy);
                        if steps != 0 {
                            this.set_zoom(crate::style::step_zoom(this.cur_zoom(), steps), cx);
                        }
                    });
                });
            },
        )
        .absolute()
        .size_0()
    }

    pub(super) fn zoom_reset(&mut self, _: &ZoomReset, _: &mut Window, cx: &mut Context<Self>) {
        self.set_zoom(self.default_zoom(), cx);
    }
}

/// 開いているタブが画像のファイルのタブか（Ctrl+ホイールを、本文の拡大ではなく画像の拡大にする）
fn this_is_image_tab(weak: &gpui::WeakEntity<JadeApp>, cx: &App) -> bool {
    weak.upgrade().is_some_and(|app| {
        app.read(cx)
            .doc
            .as_ref()
            .is_some_and(|d| d.editor.read(cx).is_image_tab())
    })
}

#[cfg(test)]
mod tabs_tests {
    use super::*;

    fn tabs(left: &[&str]) -> SavedTabs {
        SavedTabs {
            left: left.iter().map(|s| s.to_string()).collect(),
            right: vec!["V/右.md".into()],
            active_right: true,
            pinned: vec!["V/a.md".into()],
        }
    }

    #[test]
    fn 前回のタブを開き直す前は前回の記憶を書く() {
        // 「読み込み中…」・読めなかった画面で閉じると、空のタブを書いて前回のタブが消えていた（レビュー 6 の 9）
        let before = tabs(&["V/a.md", "V/b.md"]);
        let now = SavedTabs {
            left: Vec::new(),
            right: Vec::new(),
            active_right: false,
            pinned: Vec::new(),
        };
        assert_eq!(
            tabs_to_save(false, now, tabs(&["V/a.md", "V/b.md"])),
            before
        );
        // 開き直した後は、今のタブを書く
        assert_eq!(
            tabs_to_save(true, tabs(&["V/c.md"]), before),
            tabs(&["V/c.md"])
        );
    }
}
