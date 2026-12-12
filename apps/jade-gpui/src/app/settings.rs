//! 設定画面（Electron 版の renderer/prefs.js の設定画面。Ctrl+, ・コマンドパレットの「設定」で開く）。
//! - 左にページの一覧、右にそのページの項目を見出しごとに並べる（項目の一覧は pref_items.rs）
//! - 変えるとすぐ効き、すぐ覚える（ui-state.json の prefs）。「除外するもの」「ツリーに出す拡張子」は、閉じたときに読み直す
//! - 外観のテーマ・書式の色の配色・一覧の隠したフォルダ・情報のページは、項目の一覧とは別に描く

use super::*;
use crate::i18n::{tf, tr};
use crate::pref_items::{self, Item, Kind, Page};
use crate::shapes_gen::{DEFAULT_SHAPE, SHAPES, STANDARD_SHAPES};
use crate::style::JadeStyled;
use crate::themes_gen::{MD_KEYS, PRESET_SCHEMES, THEMES};
use gpui::{Bounds, ElementId, Stateful, relative};
use serde_json::{Map, Value};

/// 窓枠のダイアログ: 線の箱の、箱の縁からの距離（shapes.css 315 行の --dlg-line）
const DLG_LINE: f32 = 8.0;
/// 窓枠のダイアログ: 中身の、箱の縁からの距離（枠 1px と余白 8px。shapes.css 348 行）
const DLG_PAD: f32 = 9.0;
/// 窓枠のダイアログ: 題の左の端の、箱の縁からの距離（線の箱の左の端から 10px。shapes.css 336 行）
const DLG_TITLE_X: f32 = DLG_LINE + 10.0;

impl SettingsBox {
    /// 設定画面のフォーカス（中の入力欄も、この下にある。app/focus.rs）
    pub(super) fn focus(&self) -> &FocusHandle {
        &self.focus
    }

    /// フォーカスのある所が本文の欄の外なら、見える所まで送る（ブラウザがフォーカスした要素を見える所まで送るのと同じ）。
    /// 枠は前の描画のもの（見えていない所も、レイアウトは決まっている）
    fn scroll_focused_into_view(&self, window: &Window) {
        const MARGIN: f32 = 12.;
        let Some(el) = self
            .tabs
            .focused(window)
            .and_then(|n| self.tabs.bounds_of(&n))
        else {
            return;
        };
        let view = self.body_scroll.bounds();
        // 本文の欄の外（ページの箱・閉じるのボタン）は送らない
        if el.left() < view.left() || el.right() > view.right() + px(1.) {
            return;
        }
        let mut offset = self.body_scroll.offset();
        if el.bottom() > view.bottom() {
            offset.y -= el.bottom() - view.bottom() + px(MARGIN);
        } else if el.top() < view.top() {
            offset.y += view.top() - el.top() + px(MARGIN);
        } else {
            return;
        }
        self.body_scroll.set_offset(offset);
    }

    /// フォーカスの印を出しているか（E2E の状態の出口が読む）
    pub(super) fn kb_focus(&self) -> bool {
        self.kb_focus
    }

    /// Tab で移る所（E2E の状態の出口 app/e2e/areas/settings.rs が、フォーカスのある所の名前を読む）
    pub(super) fn tab_stops(&self) -> &TabStops {
        &self.tabs
    }
}

/// 開いている設定画面
pub(super) struct SettingsBox {
    focus: FocusHandle,
    page: Page,
    /// 選択肢を広げている項目
    open_select: Option<&'static str>,
    /// Tab で移る所（名前ごとのフォーカス。ページの箱・テーマの行・欄・ボタン）
    tabs: TabStops,
    /// 本文の欄のスクロール（Tab で移った所を見える所まで送る）
    body_scroll: gpui::ScrollHandle,
    /// キー（Tab・← →）でフォーカスを動かした後か。動かした後だけ、フォーカスの印を出す（Electron 版の :focus-visible）
    kb_focus: bool,
    /// 開いた一覧の、キーで動かす選び（選択肢の位置）
    select_cursor: usize,
    /// 開いた一覧のスクロール（選びを動かしたら、選びが見える所まで送る。Electron 版の <select> と同じ）
    select_scroll: gpui::ScrollHandle,
    /// 選択欄ごとの、前の描画の欄の枠と窓の高さ（開いた一覧を、欄の下か上に浮かせて出すのに使う）
    select_faces: SelectFaces,
    /// 文字の項目の入力欄（Lines は 1 行に 1 つ）
    inputs: Vec<(&'static str, Vec<Entity<TextInput>>)>,
    _subscriptions: Vec<Subscription>,
    /// 読み直しが要る（除外するもの・ツリーに出す拡張子を変えた）。値が決まったとき（rescan_now）か、閉じたときに読み直す
    pub(super) rescan: bool,
    /// 配色の「別名で保存…」の名前の欄（出している間だけ）
    scheme_name: Option<(Entity<TextInput>, Subscription)>,
    /// 配色の欄の下に出す知らせ（同じ名前があるなど）
    scheme_note: Option<String>,
    /// PC に入っているフォントの名前（フォントの選択肢を、入っているものだけにする。installed_fonts）
    fonts: std::sync::Arc<std::collections::HashSet<String>>,
    /// 書式の色の色選びの箱（color_box.rs。出している間だけ）
    color_box: Option<super::color_box::ColorBox>,
    /// 数の項目のスライダー（Kind::Number の slider のもの）
    sliders: Vec<Slider>,
    /// つまみをドラッグしている項目（離したら覚える）
    slider_drag: Option<&'static str>,
    /// つまみにフォーカスの印を出すスライダー（キーで動かしたもの。フォーカスが外れたら消す。
    /// Electron 版の :focus-visible は、押してフォーカスしたときには付かず、キーを使ったときに付く）
    slider_ring: Option<&'static str>,
}

/// スライダー 1 つ（キーを受けるフォーカスと、押した位置を値にするための線の置かれた場所）
struct Slider {
    key: &'static str,
    focus: FocusHandle,
    bounds: std::rc::Rc<std::cell::Cell<gpui::Bounds<Pixels>>>,
}

/// スライダーのつまみの幅（style.css 1089 行の ::-webkit-slider-thumb）
const THUMB: f32 = 16.;

/// 選択肢の値の頭に付けると、選べない見出しの行になる（フォントの系統。Electron 版の optgroup）
const GROUP_HEAD: &str = "\u{1}";

impl JadeApp {
    /// 設定画面を、そのページを出して開く（コマンドパレットの「テンプレートから新規メモ…」でテンプレートが無いとき）
    pub(super) fn open_settings_page(
        &mut self,
        page: Page,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.settings.is_none() {
            self.open_settings(window, cx);
        }
        if let Some(b) = &mut self.settings {
            b.page = page;
        }
    }

    /// 設定画面を開く（開いていれば閉じる）
    pub(super) fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings.is_some() {
            return self.close_settings(&CloseSettings, window, cx);
        }
        let focus = cx.focus_handle();
        window.focus(&focus);
        let mut b = SettingsBox {
            focus,
            page: Page::Look,
            open_select: None,
            tabs: TabStops::default(),
            body_scroll: gpui::ScrollHandle::new(),
            kb_focus: false,
            select_cursor: 0,
            select_scroll: gpui::ScrollHandle::new(),
            select_faces: SelectFaces::default(),
            inputs: Vec::new(),
            _subscriptions: Vec::new(),
            rescan: false,
            scheme_name: None,
            scheme_note: None,
            fonts: installed_fonts(cx),
            color_box: None,
            sliders: Vec::new(),
            slider_drag: None,
            slider_ring: None,
        };
        for it in pref_items::ITEMS {
            if let Kind::Number { slider: true, .. } = it.kind {
                let focus = cx.focus_handle().tab_stop(true);
                let key = it.key;
                b.tabs.adopt(&format!("slider:{key}"), &focus);
                b._subscriptions
                    .push(cx.on_blur(&focus, window, move |this, _, cx| {
                        if let Some(b) = &mut this.settings
                            && b.slider_ring == Some(key)
                        {
                            b.slider_ring = None;
                            cx.notify();
                        }
                    }));
                b.sliders.push(Slider {
                    key,
                    focus,
                    bounds: Default::default(),
                });
            }
            let lines: Vec<String> = match it.kind {
                Kind::Line { .. } => vec![crate::prefs::str_of(it.key).unwrap_or_default()],
                Kind::Lines { def } => crate::prefs::str_of(it.key)
                    .unwrap_or_else(|| def.to_owned())
                    .lines()
                    .map(str::to_owned)
                    .collect(),
                // 数は − ＋ の間の欄に、値を直接打って入れられる（Electron 版の pref-num）
                Kind::Number { def, .. } => {
                    vec![pref_items::number_text(crate::prefs::f64_or(it.key, def))]
                }
                _ => continue,
            };
            let mut inputs = Vec::new();
            for text in lines {
                let (input, subs) = self.settings_input(it, text, window, cx);
                inputs.push(input);
                b._subscriptions.extend(subs);
            }
            b.inputs.push((it.key, inputs));
        }
        // 開いたら「閉じる」にフォーカスを置く（index.html の settings-close の autofocus）。印は、キーで開いたとき
        //   （Ctrl+,・コマンドパレット）だけ出す（Chromium の :focus-visible。歯車をマウスで押したときは出さない）
        b.kb_focus = !self.pointer_last;
        window.focus(&b.tabs.get("set-close", cx));
        self.settings = Some(b);
        cx.notify();
    }

    /// 文字の項目の入力欄を 1 つ作る（中身が変わったら、すぐ設定に入れる）
    fn settings_input(
        &self,
        it: &'static Item,
        text: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Entity<TextInput>, Vec<Subscription>) {
        let placeholder = match it.kind {
            Kind::Line { placeholder } => placeholder,
            _ => "",
        };
        let input = cx.new(|cx| {
            let mut input = TextInput::new(placeholder, cx);
            input.set_text(text, cx);
            input.set_tab_stop();
            // 文字の欄・数の欄の字は --fs-sm（style.css 1050・1055・1056 行）。文字の欄の等幅は、置く側（render_pref_row）で付ける
            input.set_small_text();
            input
        });
        let key = it.key;
        let sub =
            cx.subscribe_in(
                &input,
                window,
                move |this, _, event: &InputEvent, _, cx| match event {
                    InputEvent::Changed(_) => this.commit_text(key, false, cx),
                    InputEvent::Submitted => this.commit_text(key, true, cx),
                },
            );
        // 欄を離れたら、値が決まったとして読み直す（Electron 版の欄の change は、欄を離れたときにも来る）
        let focus = input.focus_handle(cx);
        let blur = cx.on_blur(&focus, window, |this, _, cx| this.rescan_now(cx));
        (input, vec![sub, blur])
    }

    /// 文字の項目の入力欄の中身を、設定に入れる（Lines は空の行を除いて改行でつなぐ）。
    /// 数の欄は commit_number（`submitted` は Enter を押した）
    fn commit_text(&mut self, key: &'static str, submitted: bool, cx: &mut Context<Self>) {
        let Some(it) = pref_items::ITEMS.iter().find(|it| it.key == key) else {
            return;
        };
        if let Kind::Number { min, max, def, .. } = it.kind {
            return self.commit_number(key, (min, max, def), submitted, cx);
        }
        let Some(b) = &mut self.settings else {
            return;
        };
        let Some((_, inputs)) = b.inputs.iter().find(|(k, _)| *k == key) else {
            return;
        };
        let texts: Vec<String> = inputs
            .iter()
            .map(|i| i.read(cx).text().trim().to_owned())
            .filter(|t| !t.is_empty())
            .collect();
        let value = match it.kind {
            Kind::Lines { .. } => texts.join("\n"),
            _ => texts.join(" "),
        };
        crate::prefs::set(key, Some(Value::String(value)));
        if it.rescan {
            // 読み直しは、値が決まったとき（Enter・欄を離れた・候補の札を押した・行を消した）か、画面を閉じたとき。
            //   打っている途中の語（archive-old の archive）では読み直さない。読み直すと、その語に合うフォルダのメモが
            //   一覧から消え、開いていたタブも閉じてしまう（Electron 版も change で読み直す。prefs.js 165 行）
            b.rescan = true;
        }
        self.save_ui(cx);
        if submitted {
            self.rescan_now(cx);
        }
    }

    /// 読み直しの要る値（除外するもの・ツリーに出す拡張子）が決まった: 画面を閉じるのを待たずに読み直す
    /// （Electron 版の prefs.js 165 行・fileviewer/index.js 104 行の changed → rescan）
    fn rescan_now(&mut self, cx: &mut Context<Self>) {
        if let Some(b) = &mut self.settings
            && std::mem::take(&mut b.rescan)
        {
            self.start_loading(cx);
        }
    }

    /// 数の欄の値を設定に入れる。打っている間は、範囲の中の数になったときだけ入れる（「1」と打った途中で 12 に
    /// しない）。Enter では範囲に収めて入れ、欄も収めた値にする。空・数でなければ元の値に戻す（Electron 版の pref-num）
    fn commit_number(
        &mut self,
        key: &'static str,
        (min, max, def): (f64, f64, f64),
        submitted: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(input) = self.number_input(key) else {
            return;
        };
        let parsed = pref_items::parse_number(input.read(cx).text(), min, max, submitted);
        match parsed {
            Some(v) => self.set_pref(key, serde_json::Number::from_f64(v).map(Value::Number), cx),
            None if !submitted => return,
            None => {}
        }
        if submitted {
            let v = crate::prefs::f64_or(key, def);
            self.sync_number_input(key, v, cx);
        }
    }

    /// スライダーで決めた値を設定に入れ、数の欄もその値にする。ドラッグの間（`save` が偽）は覚えずに反映だけして、
    /// 離したときに覚える（動かしている間も本文に効く。Electron 版の input イベント）
    fn set_slider(&mut self, key: &'static str, v: f64, save: bool, cx: &mut Context<Self>) {
        let value = serde_json::Number::from_f64(v).map(Value::Number);
        if save {
            self.set_pref(key, value, cx);
        } else if crate::prefs::get(key) != value {
            crate::prefs::set(key, value);
            self.apply_prefs(cx);
            cx.notify();
        }
        self.sync_number_input(key, v, cx);
    }

    /// スライダーを押した・ドラッグした位置の値にする
    fn drag_slider(&mut self, key: &'static str, pos: gpui::Point<Pixels>, cx: &mut Context<Self>) {
        let Some(b) = &self.settings else {
            return;
        };
        let (Some(s), Some(Kind::Number { min, max, step, .. })) = (
            b.sliders.iter().find(|s| s.key == key),
            pref_items::ITEMS
                .iter()
                .find(|it| it.key == key)
                .map(|it| it.kind),
        ) else {
            return;
        };
        let bounds = s.bounds.get();
        let v = pref_items::slider_value_at(
            f32::from(pos.x - bounds.left()),
            f32::from(bounds.size.width),
            THUMB,
            (min, max, step),
        );
        self.set_slider(key, v, false, cx);
    }

    fn number_input(&self, key: &str) -> Option<Entity<TextInput>> {
        let b = self.settings.as_ref()?;
        b.inputs
            .iter()
            .find(|(k, _)| *k == key)
            .and_then(|(_, i)| i.first().cloned())
    }

    /// 数の欄の文字を、設定の値にそろえる（− ＋ で変えたとき・Enter で範囲に収めたとき）
    fn sync_number_input(&self, key: &str, v: f64, cx: &mut Context<Self>) {
        if let Some(input) = self.number_input(key) {
            let text = pref_items::number_text(v);
            if input.read(cx).text() != text {
                input.update(cx, |i, cx| i.set_text(text, cx));
            }
        }
    }

    /// 「除外するもの」に行を足す
    fn add_settings_line(
        &mut self,
        key: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(it) = pref_items::ITEMS.iter().find(|it| it.key == key) else {
            return;
        };
        let (input, subs) = self.settings_input(it, String::new(), window, cx);
        window.focus(&input.focus_handle(cx));
        if let Some(b) = &mut self.settings {
            b._subscriptions.extend(subs);
            if let Some((_, inputs)) = b.inputs.iter_mut().find(|(k, _)| *k == key) {
                // まだ描いていない欄なので、設定の画面の中の欄として先に覚える（app/focus.rs の見張り）
                b.tabs.adopt(
                    &format!("input:{key}:{}", inputs.len()),
                    &input.focus_handle(cx),
                );
                inputs.push(input);
            }
        }
        cx.notify();
    }

    /// 「除外するもの」の行を消す
    fn remove_settings_line(&mut self, key: &'static str, i: usize, cx: &mut Context<Self>) {
        if let Some((_, inputs)) = self
            .settings
            .as_mut()
            .and_then(|b| b.inputs.iter_mut().find(|(k, _)| *k == key))
            && i < inputs.len()
        {
            inputs.remove(i);
        }
        // 行を消したら、値が決まったとして読み直す
        self.commit_text(key, true, cx);
        cx.notify();
    }

    /// 設定画面を閉じる（読み直しが要れば読み直す）
    pub(super) fn close_settings(
        &mut self,
        _: &CloseSettings,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // 色の箱が出ていれば、Esc はその箱だけを閉じる
        if self.close_color_box(cx) {
            return;
        }
        let Some(b) = self.settings.take() else {
            return;
        };
        if b.rescan {
            self.start_loading(cx);
        }
        self.focus_doc = true;
        cx.notify();
    }

    /// 項目の値を変えた: 設定に入れて、画面に反映して、覚える
    fn set_pref(&mut self, key: &'static str, value: Option<Value>, cx: &mut Context<Self>) {
        crate::prefs::set(key, value);
        if let Some(b) = &mut self.settings {
            b.open_select = None;
        }
        self.apply_prefs(cx);
        self.save_ui(cx);
        cx.notify();
    }

    /// テーマを変える（設定画面・画面下のボタン・コマンドパレット）: 設定に入れて、色を決め直して、描き直す
    pub(super) fn apply_theme(&mut self, key: &str, cx: &mut Context<Self>) {
        crate::prefs::set("theme", Some(Value::String(key.to_owned())));
        activate_theme();
        self.save_ui(cx);
        self.redraw_editors(cx);
        cx.notify();
    }

    /// （jade-rs）強調の色を変える: 設定に入れて、色を決め直して、描き直す
    pub(super) fn apply_accent(&mut self, key: &str, cx: &mut Context<Self>) {
        crate::prefs::set("accentColor", Some(Value::String(key.to_owned())));
        activate_theme();
        self.save_ui(cx);
        self.redraw_editors(cx);
        cx.notify();
    }

    /// 形を変える（窓枠・ブロック）: 設定に入れて、形を決め直して、描き直す
    pub(super) fn apply_shape(&mut self, key: &str, cx: &mut Context<Self>) {
        crate::prefs::set("shape", Some(Value::String(key.to_owned())));
        activate_theme();
        self.save_ui(cx);
        self.redraw_editors(cx);
        cx.notify();
    }

    /// 書式の色の配色をいまのテーマに当てる（`id` が空なら「テーマの色」に戻す。
    /// Electron 版の useScheme と同じく、標準の配色を先に探す。知らない id は何もしない）
    fn use_scheme(&mut self, id: &str, cx: &mut Context<Self>) {
        let colors = if id.is_empty() {
            Map::new()
        } else if let Some(s) = PRESET_SCHEMES.iter().find(|s| s.id == id) {
            s.colors
                .iter()
                .map(|(k, c)| (k.to_string(), Value::String(format!("#{:06x}", c >> 8))))
                .collect()
        } else if let Some(s) = crate::prefs::saved_schemes()
            .into_iter()
            .find(|s| s.id == id)
        {
            s.colors
        } else {
            return;
        };
        crate::prefs::set_scheme(&crate::prefs::theme_key(), id, colors);
        self.md_colors_changed(cx);
    }

    /// ← → Home End: 隣・端のページへ移る（Electron 版の onNavKey。端から先は反対の端へ回る）。
    /// 入力欄に文字を入れている間は、入力欄のカーソルを動かす（設定画面そのものにフォーカスがあるときだけ）
    fn settings_page_key(
        &mut self,
        ev: &gpui::KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(b) = &mut self.settings else {
            return;
        };
        let m = &ev.keystroke.modifiers;
        if !b.focus.is_focused(window) || m.control || m.alt || m.shift || m.platform {
            return;
        }
        let Some(page) = next_page(b.page, &ev.keystroke.key) else {
            return;
        };
        b.page = page;
        b.open_select = None;
        cx.stop_propagation();
        cx.notify();
    }

    /// Tab・Shift+Tab: 次・前の欄へ（描いた順。Electron 版の DOM の順と同じ）。
    /// 開いた選択欄の一覧は閉じてから移る（Chromium の <select> と同じ）。色の箱を開いている間は、箱の値の欄だけを回る
    /// （Electron 版の色選びは別の窓で、Tab はその中を回る）
    fn settings_tab(&mut self, back: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(b) = &mut self.settings else {
            return;
        };
        b.kb_focus = true;
        b.open_select = None;
        if let Some(c) = &b.color_box {
            c.cycle_focus(back, window, cx);
        } else {
            if back {
                window.focus_prev();
            } else {
                window.focus_next();
            }
            b.scroll_focused_into_view(window);
        }
        cx.stop_propagation();
        cx.notify();
    }

    /// 書式の色を変えた: 色を決め直して、覚えて、描き直す
    fn md_colors_changed(&mut self, cx: &mut Context<Self>) {
        if let Some(b) = &mut self.settings {
            b.open_select = None;
            b.scheme_note = None;
        }
        activate_theme();
        self.save_ui(cx);
        self.redraw_editors(cx);
        cx.notify();
    }

    /// 色の箱（color_box.rs が使う）
    pub(super) fn color_box_mut(&mut self) -> Option<&mut super::color_box::ColorBox> {
        self.settings.as_mut()?.color_box.as_mut()
    }

    pub(super) fn set_color_box(&mut self, b: Option<super::color_box::ColorBox>) {
        if let Some(s) = &mut self.settings {
            s.color_box = b;
        }
    }

    /// 書式の色の 1 項目をテーマの色に戻す
    fn reset_md_color(&mut self, key: &'static str, cx: &mut Context<Self>) {
        crate::prefs::set_md_color(&crate::prefs::theme_key(), key, None);
        self.md_colors_changed(cx);
    }

    /// 配色の「別名で保存…」: 名前の欄を出す（今の配色の名前を入れておく。Electron 版と同じ）
    fn open_scheme_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let id = crate::prefs::md_scheme_of(&crate::prefs::theme_key());
        let name = crate::prefs::saved_schemes()
            .into_iter()
            .find(|s| s.id == id)
            .map(|s| s.name)
            .or_else(|| {
                PRESET_SCHEMES
                    .iter()
                    .find(|s| s.id == id)
                    .map(|s| tf!("{name}（自分用）", name = tr(s.name)))
            })
            .unwrap_or_default();
        let input = cx.new(|cx| {
            let mut i = TextInput::new(tr("配色の名前（例: 宵月）"), cx);
            i.set_tab_stop();
            // 字は --fs-sm・等幅（mdcolors.js 120 行の class="pref-line"。等幅は置く側の name_row で付ける）
            i.set_small_text();
            i.set_text(name, cx);
            i.select_all_text(cx);
            i
        });
        window.focus(&input.focus_handle(cx));
        // まだ描いていない欄なので、設定の画面の中の欄として先に覚える（app/focus.rs の見張りが、設定の外と見なさないように）
        if let Some(b) = &self.settings {
            b.tabs
                .adopt("input:md-scheme-name", &input.focus_handle(cx));
        }
        let sub = cx.subscribe_in(&input, window, |this, _, e: &InputEvent, window, cx| {
            if let InputEvent::Submitted = e {
                this.save_scheme_named(window, cx);
            }
        });
        if let Some(b) = &mut self.settings {
            b.scheme_name = Some((input, sub));
            b.scheme_note = None;
        }
        cx.notify();
    }

    /// 名前の欄を閉じる（設定画面へフォーカスを戻す）
    fn close_scheme_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(b) = &mut self.settings {
            b.scheme_name = None;
            window.focus(&b.focus);
        }
        cx.notify();
    }

    /// 名前の欄の名前で、配色を保存する（同じ名前があれば知らせて、欄は閉じない）
    fn save_scheme_named(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((input, _)) = self.settings.as_ref().and_then(|b| b.scheme_name.as_ref()) else {
            return;
        };
        let name = input.read(cx).text().to_owned();
        // 重なりは、画面に出ている名前（今の言語）と日本語の名前の両方で見る（英語の画面で「Evening moon」が 2 つ並ばず、
        //   言語を替えても同じ名前が並ばないように。tools/e2e/cases/i18n-en.test.mjs）
        let presets: Vec<&str> = PRESET_SCHEMES
            .iter()
            .flat_map(|s| [s.name, tr(s.name)])
            .collect();
        match crate::prefs::save_scheme(&crate::prefs::theme_key(), &name, &presets) {
            Ok(()) => {
                self.save_ui(cx);
                self.close_scheme_name(window, cx);
            }
            Err(note) => {
                if let Some(b) = &mut self.settings {
                    b.scheme_note = Some(note);
                }
                cx.notify();
            }
        }
    }

    /// 保存した配色を上書き保存する・消す（消す前に確かめる。Electron 版の schemeAction）
    fn scheme_action(&mut self, delete: bool, window: &mut Window, cx: &mut Context<Self>) {
        let theme = crate::prefs::theme_key();
        let id = crate::prefs::md_scheme_of(&theme);
        let Some(cur) = crate::prefs::saved_schemes()
            .into_iter()
            .find(|s| s.id == id)
        else {
            return;
        };
        if !delete {
            crate::prefs::overwrite_scheme(&theme, &id);
            self.save_ui(cx);
            cx.notify();
            return;
        }
        // Electron 版の prefs.js 402・403 行と同じ文とボタン
        let answer = self.ask(
            tf!(
                "配色「{name}」を削除しますか？
今のテーマの色はそのまま残ります",
                name = cur.name
            ),
            &[tr("削除"), tr("キャンセル")],
            true,
            window,
            cx,
        );
        cx.spawn(async move |this, cx| {
            if let Ok(0) = answer.await {
                let _ = this.update(cx, |this, cx| {
                    crate::prefs::delete_scheme(&id);
                    this.save_ui(cx);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    /// 編集欄は別の Entity なので、色が変わったらそれぞれ描き直す
    pub(super) fn redraw_editors(&self, cx: &mut Context<Self>) {
        for e in self.editors.values() {
            e.editor.update(cx, |_, cx| cx.notify());
        }
    }

    /// 設定を画面に反映する（編集欄の表示・自動保存）
    pub(super) fn apply_prefs(&mut self, cx: &mut Context<Self>) {
        // 画面の言語。文は描くたびに引くので、替われば次の描画から全部の画面がその言語になる（再起動は要らない）
        crate::i18n::apply_pref();
        // 記号を常に見せる設定で、記号の色の薄さが変わるので、テーマの色も決め直す
        activate_theme();
        crate::editor::preview::set_show_marks(crate::prefs::always_show_marks());
        crate::editor::preview::set_line_numbers(crate::prefs::line_numbers());
        crate::editor::preview::set_active_line(crate::prefs::active_line());
        crate::editor::preview::set_format_bar(crate::prefs::format_bar());
        crate::editor::preview::set_line_wrap(crate::prefs::line_wrap());
        crate::style::set_text_prefs(crate::prefs::text_prefs());
        self.auto_save = crate::prefs::auto_save();
        // 編集欄は別の Entity なので、それぞれ測り直して描き直す（文字の大きさ・行間で行の高さが変わる）
        let editors: Vec<Entity<Editor>> =
            self.editors.values().map(|e| e.editor.clone()).collect();
        for e in editors {
            e.update(cx, |e, cx| e.remeasure(cx));
        }
        // 呼び出しのキーが変わっていれば登録し直す（変わっていなければ何もしない）
        self.apply_hotkey(cx);
    }

    // ---------- 描画 ----------

    pub(super) fn render_settings(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let b = self.settings.as_ref()?;
        let head = crate::shape::current().head;
        let frame = head == crate::shape::Head::Line;
        let block = head == crate::shape::Head::Cut;
        // ページの切り替え: 同じ幅の箱を横に並べる。現在地は薄い背景と名前の前の丸（style.css 1003〜1008 行）。
        // ブロックは面の箱で、現在地は強調色のベタ塗り（shapes.css 674〜677 行）
        let nav = Page::ALL
            .iter()
            .map(|&p| {
                let on = b.page == p;
                let tab = page_tab(p);
                tabbed(
                    div().id(("set-page", p as usize)),
                    &b.tabs,
                    &b.tabs.get(&tab, cx),
                    &tab,
                    b.kb_focus,
                )
                .flex_1()
                .min_w(px(0.))
                .h(px(30.))
                .px(px(8.))
                .flex()
                .items_center()
                .justify_center()
                .gap(px(6.))
                .overflow_hidden()
                .whitespace_nowrap()
                .rounded(crate::shape::radius())
                .border_1()
                .cursor_pointer()
                .map(|d| match (block, on) {
                    (true, true) => d
                        .bg(crate::shape::accent_fill())
                        .border_color(gpui::transparent_black())
                        .text_color(theme::on_accent())
                        .font_weight(FontWeight::BOLD),
                    (true, false) => d
                        .bg(crate::shape::blk())
                        .border_color(gpui::transparent_black())
                        .text_color(theme::muted())
                        .hover(|s| {
                            s.bg(theme::tint(crate::shape::accent_fill(), 14.0))
                                .text_color(theme::text())
                        }),
                    (false, true) => d
                        .bg(theme::tint(theme::accent(), 16.0))
                        .border_color(theme::mix(theme::accent(), theme::border(), 55.0))
                        .text_color(theme::text()),
                    (false, false) => d
                        .border_color(theme::border())
                        .text_color(theme::muted())
                        .hover(|s| {
                            // 帳面は墨の 5%（themes.css 572 行。現在地の黒地と同じ色合いの薄い版）。ほかは強調色の 7%
                            s.bg(if crate::ledger::on() {
                                theme::tint(theme::text_strong(), 5.0)
                            } else {
                                theme::tint(theme::accent(), 7.0)
                            })
                            .border_color(theme::accent())
                            .text_color(theme::text())
                        }),
                })
                // 帳面: 現在地は黒地に白、ほかはずらした影の箱（themes.css 569〜571 行）
                .map(|d| crate::ledger::pick(d, on))
                .when(!on, crate::ledger::raised)
                .when(on, |d| {
                    // 現在地の丸（どのテーマでも丸）
                    // id は E2E が印の有る箱を見るため（tools/e2e/cases/settings.test.mjs）
                    d.child(
                        div()
                            .id("set-page-mark")
                            .flex_none()
                            .size(px(7.))
                            .rounded_full()
                            .bg(if block {
                                theme::on_accent()
                            } else {
                                theme::here()
                            }),
                    )
                })
                .child(tr(p.label()))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(b) = &mut this.settings {
                        b.page = p;
                        b.open_select = None;
                    }
                    cx.notify();
                }))
                // 箱の上の ← → Home End: 隣のページへ移り、フォーカスもその箱へ（prefs.js の settings-nav の keydown）
                .on_key_down(cx.listener(
                    move |this, ev: &gpui::KeyDownEvent, window, cx| {
                        if ev.keystroke.modifiers.modified() {
                            return;
                        }
                        let Some(b) = &mut this.settings else {
                            return;
                        };
                        let Some(page) = next_page(p, &ev.keystroke.key) else {
                            return;
                        };
                        b.page = page;
                        b.open_select = None;
                        b.kb_focus = true;
                        window.focus(&b.tabs.get(&page_tab(page), cx));
                        cx.stop_propagation();
                        cx.notify();
                    },
                ))
            })
            .collect::<Vec<_>>();
        let mut body = div().flex().flex_col();
        // 項目の一覧の欄（見出しが変わるところで見出しを出す）
        let mut group = "";
        let extra_first = match b.page {
            Page::Look => Some(self.render_theme_rows(b, cx)),
            // 情報の最初は「使い方」（Electron 版の index.html 266・267 行）
            Page::Info => Some(
                div()
                    .flex()
                    .flex_col()
                    .child(section_head(tr("使い方"), true))
                    .child(pref_row(
                        "",
                        tab_btn(button("set-help", tr("ヘルプを開く")), b, "set-help", cx)
                            .gap(px(6.))
                            // 絵はボタンの字の左（index.html 267 行。button は字を先に置くので、並びを逆にする。D30）
                            .flex_row_reverse()
                            .child(icon(Icon::Help, 14.))
                            .on_click(cx.listener(|this, _, window, cx| {
                                // 設定を閉じてからヘルプを開く（ダイアログを重ねない）
                                this.close_settings(&CloseSettings, window, cx);
                                this.open_help(window, cx);
                            }))
                            .into_any_element(),
                        tr("操作方法とショートカットの一覧（F1）"),
                        false,
                    ))
                    .into_any_element(),
            ),
            _ => None,
        };
        let mut first = extra_first.is_none();
        body = body.children(extra_first);
        // ブロックは行を 1 行おきに塗る（shapes.css 685 行）。数えるのはページの中の項目の行
        for (i, it) in pref_items::items_of(b.page).enumerate() {
            if it.group != group {
                group = it.group;
                body = body.child(section_head(tr(group), first));
                first = false;
            }
            body = body.child(self.render_pref_row(it, b, i % 2 == 1, cx));
        }
        body = match b.page {
            // 外観の最後（Electron 版の index.html 224 行）
            Page::Look => body.child(pref_row(
                "",
                tab_btn(button("set-reset", tr("表示を既定に戻す")), b, "set-reset", cx)
                    .on_click(cx.listener(|this, _, _, cx| {
                        crate::prefs::reset_display();
                        // 数の欄の文字も既定の値にする
                        for it in pref_items::ITEMS {
                            if let Kind::Number { def, .. } = it.kind {
                                this.sync_number_input(it.key, crate::prefs::f64_or(it.key, def), cx);
                            }
                        }
                        this.apply_prefs(cx);
                        this.save_ui(cx);
                        this.redraw_editors(cx);
                        cx.notify();
                    }))
                    .into_any_element(),
                tr("外観と本文のページの設定（テーマ・書式の色・フォント・文字サイズ・行間など）を、最初の状態に戻します。保存した配色と、ほかのページの設定はそのままです"),
                false,
            )),
            Page::List => body.child(self.render_hidden_rows(b, cx)),
            Page::Info => body.child(self.render_info_rows(b, cx)),
            _ => body,
        };
        // 本文の見本を出すのは本文のページ（Electron 版の index.html 249 行。pane-editor の最後）
        let preview = b.page == Page::Editor;
        let pad = if frame { px(16.) } else { px(20.) };
        // 区切りの線（ページの切り替えの下・下の帯の上）。ブロックは引かない（shapes.css 662 行）
        let rule = (!block).then(theme::border);
        // 題（設定）。窓枠は、線の箱の上の線に乗せる小さい文字（shapes.css 355〜358 行）。
        // ブロックは斜めに切った札（661 行）。帳面は大きい文字（style.css 890 行）
        let title = match head {
            // 箱（card）の子にして、箱の上の端から置く（中の段から -9px で置くと、段の位置の丸めで箱の上へ 1px はみ出した）
            crate::shape::Head::Line => div()
                .absolute()
                .top_0()
                .left(px(DLG_TITLE_X))
                .h(px(DLG_LINE * 2.))
                .px(px(5.))
                .flex()
                .items_center()
                .bg(theme::panel())
                .text_size(crate::style::fs_xs())
                .child(tr("設定")),
            crate::shape::Head::Cut => div().flex().child(cut_tag(
                tr("設定"),
                theme::mix(theme::text(), theme::panel(), 26.0),
                crate::style::fs_ui() + px(3.),
                1.7,
                crate::style::weight_title(),
            )),
            // 帳面は、上の端の幅いっぱいの黒い帯（ledger.rs）。余白（上 14px・左右 20px）を打ち消して端まで伸ばす
            _ if crate::ledger::on() => crate::ledger::dialog_title(tr("設定"), 14., 20.),
            _ => div()
                .text_size(crate::style::fs_ui() + px(3.))
                .mb(px(2.))
                .font_weight(FontWeight::BOLD)
                .child(tr("設定")),
        };
        // E2E テストのときだけ、題の枠を覚える（tools/e2e/cases/textstyle.test.mjs）。窓枠の題は absolute なので、そのまま子に置く
        let title = match super::e2e::target(|| "set-title".into()) {
            Some(t) if head == crate::shape::Head::Line => title.child(t),
            Some(t) => title.relative().child(t),
            None => title,
        };
        // 窓枠の題は箱の子、ほかは上の段の子
        let (inner_title, card_title) = if frame {
            (None, Some(title))
        } else {
            (Some(title), None)
        };
        let card = div()
            .key_context("SettingsBox")
            .track_focus(&b.focus)
            .on_action(cx.listener(Self::close_settings))
            .on_action(
                cx.listener(|this, _: &SettingsTabNext, w, cx| this.settings_tab(false, w, cx)),
            )
            .on_action(
                cx.listener(|this, _: &SettingsTabPrev, w, cx| this.settings_tab(true, w, cx)),
            )
            // マウスで押したら、フォーカスの印は消す（Electron 版の :focus-visible はキーで動かしたときだけ）
            .capture_any_mouse_down(cx.listener(|this, _, _, cx| {
                if let Some(b) = &mut this.settings
                    && b.kb_focus
                {
                    b.kb_focus = false;
                    cx.notify();
                }
            }))
            .on_key_down(cx.listener(Self::settings_page_key))
            .occlude()
            .relative()
            .w(px(960.))
            .max_w(relative(0.94))
            .h(px(680.))
            .max_h(relative(0.92))
            .flex()
            .flex_col()
            .bg(theme::panel())
            .text_color(theme::text())
            .text_size(crate::style::fs_ui())
            .float_shadow()
            .map(|d| {
                if frame {
                    // 窓枠: 地は縁まで塗り、線の箱は縁から 8px 内に引く（shapes.css 315〜350 行）
                    d.rounded(px(crate::shape::FRAME_BOX_RADIUS))
                        .p(px(DLG_PAD))
                        .child(
                            div()
                                .absolute()
                                .top(px(DLG_LINE))
                                .left(px(DLG_LINE))
                                .right(px(DLG_LINE))
                                .bottom(px(DLG_LINE))
                                .border_1()
                                .border_color(crate::shape::fr_rest())
                                .rounded(px(crate::shape::FRAME_BOX_RADIUS)),
                        )
                } else {
                    // ブロックは枠の線を引かない（shapes.css 642 行）
                    d.rounded(crate::shape::radius_lg())
                        .border_1()
                        .border_color(if block {
                            gpui::transparent_black().into()
                        } else {
                            theme::border()
                        })
                }
            })
            .child(
                div()
                    .relative()
                    .flex_none()
                    .flex()
                    .flex_col()
                    .map(|d| {
                        if frame {
                            // 題（高さ 16px）の下に 8px の余白と 8px のすき間（style.css 1003 行の grid の gap）
                            d.pt(px(DLG_LINE * 2. + 16. - DLG_PAD)).px_4()
                        } else {
                            d.pt(px(14.)).px(px(20.)).bg(theme::bar_bg())
                        }
                    })
                    .gap(px(8.))
                    .pb(px(12.))
                    .when_some(rule, |d, c| d.border_b_1().border_color(c))
                    .children(inner_title)
                    .child(div().flex().gap(px(8.)).children(nav)),
            )
            .children(card_title)
            // 乗せている間だけ細いスクロールバー（scrollbar.rs）
            .child(crate::scrollbar::scroll_handle(
                "set-body-sb",
                div()
                    .id("set-body")
                    .track_scroll(&b.body_scroll)
                    // 開いた選択欄の一覧の外で本文を送ったら、一覧を閉じる（Electron 版の <select> の一覧と同じ。
                    //   一覧は前の描画の欄の枠に出すので、開いたまま送ると欄から離れる）。一覧の上のホイールは一覧が受ける
                    .on_scroll_wheel(cx.listener(|this, _, _, cx| {
                        if let Some(b) = &mut this.settings
                            && b.open_select.is_some()
                        {
                            b.open_select = None;
                            cx.notify();
                        }
                    }))
                    // 本文のページは、見本を中身のすぐ下に置くので、中身の高さまでに縮める（下の preview）
                    .map(|d| {
                        if preview {
                            d.flex_initial()
                        } else {
                            d.flex_1()
                        }
                    })
                    .min_h(px(0.))
                    // 中身の余白（style.css 1009 行、窓枠は shapes.css 353 行）。
                    // 本文のページの下の余白は見本の下に付け、中身と見本の間は 24px（style.css 1129 行の margin）
                    .pt(px(14.))
                    .px(pad)
                    .pb(if preview { px(24.) } else { pad })
                    .overflow_y_scroll()
                    // 左の一覧で切り替えたページは、薄い所から出す（motion.css 55 行の .set-pane）
                    .child(crate::motion::fade_in(
                        body,
                        gpui::ElementId::Name(format!("set-pane-{:?}", b.page).into()),
                        crate::motion::Appear::Fade,
                    )),
                b.body_scroll.clone(),
                crate::scrollbar::Base::Main,
            ))
            // 本文の見本: 中身が短ければ中身のすぐ下、長ければ下端に留まり、中身がその後ろを通る
            // （Electron 版は、スクロールする欄の中の position: sticky; bottom: 0）
            .when(preview, |d| {
                d.child(
                    div()
                        .flex_none()
                        .px(pad)
                        .pb(pad)
                        .child(self.render_doc_preview()),
                )
                .child(div().flex_1())
            })
            // 下の帯（閉じる）。style.css 1016 行
            .child(
                div()
                    .flex_none()
                    .flex()
                    .justify_end()
                    .py(px(10.))
                    .px_4()
                    .when_some(rule, |d, c| d.border_t_1().border_color(c))
                    .child(
                        tab_btn(button("set-close", tr("閉じる")), b, "set-close", cx).on_click(
                            cx.listener(|this, _, window, cx| {
                                this.close_settings(&CloseSettings, window, cx)
                            }),
                        ),
                    ),
            );
        // ダイアログは窓の真ん中に、暗い幕（--backdrop）の上に出す
        let overlay = div()
            .absolute()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(theme::backdrop());
        // 色の箱は、設定の画面（card）の中に置く。箱は窓の中の位置に浮かせて出す（deferred・anchored）ので、置く所で見た目は
        //   変わらない。幕（overlay）に置くと、HEX の欄を押してフォーカスが入っても、設定の画面の外のフォーカスとして
        //   app/focus.rs の modal_focus_frame が設定の画面へ戻し、欄に打てなかった
        let card = card.children(b.color_box.as_ref().map(|c| self.render_color_box(c, cx)));
        // 設定「動き」: 出るときだけ、少し下から浮かび上がり、幕は薄い所から濃くなる（閉じるときはすぐ消す）
        Some(crate::motion::dialog(overlay, card, "set-dialog"))
    }

    /// 項目 1 つの行（左に項目名、右に欄、その下に短い説明）
    fn render_pref_row(
        &self,
        it: &'static Item,
        b: &SettingsBox,
        even: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let key = it.key;
        // 入力欄（Tab で移る所。set_tab_stop 済み）を名前で覚える: 1 つの欄は「input:名前」、行ごとの欄は「input:名前:行」
        if let Some((_, list)) = b.inputs.iter().find(|(k, _)| *k == key) {
            let lines = matches!(it.kind, Kind::Lines { .. });
            for (i, input) in list.iter().enumerate() {
                let name = if lines {
                    format!("input:{key}:{i}")
                } else {
                    format!("input:{key}")
                };
                b.tabs.adopt(&name, &input.focus_handle(cx));
            }
        }
        let field: AnyElement = match it.kind {
            Kind::Toggle { text, def } => {
                let on = crate::prefs::bool_or(key, def);
                tab_btn(div().id(key), b, &format!("toggle:{key}"), cx)
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .cursor_pointer()
                    .text_size(crate::style::fs_sm())
                    .child(checkbox(on))
                    .child(tr(text))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.set_pref(key, Some(Value::Bool(!on)), cx)
                    }))
                    .into_any_element()
            }
            Kind::Select { options, def } => {
                let v = crate::prefs::str_of(key).unwrap_or_else(|| def.to_owned());
                let choices: Vec<(String, String)> = options
                    .iter()
                    .map(|(v, l)| ((*v).to_owned(), tr(l).to_owned()))
                    .collect();
                self.render_select(key, &v, choices, SELECT_MAX_W, set_choice, b, cx)
            }
            Kind::Folder { none } => {
                let v = crate::prefs::str_of(key).unwrap_or_default();
                let mut dirs = self.dirs.clone();
                dirs.sort_by(|a, b| crate::tree::name_cmp(a, b));
                let choices = std::iter::once((String::new(), tr(none).to_owned()))
                    .chain(dirs.into_iter().map(|d| (d.clone(), d)))
                    .collect();
                self.render_select(key, &v, choices, SELECT_MAX_W, set_choice, b, cx)
            }
            Kind::Number {
                min,
                max,
                step,
                unit,
                def,
                slider: true,
            } => {
                let v = crate::prefs::f64_or(key, def);
                // スライダー・値を直接入れる欄・単位（Electron 版の index.html 230 行と prefs.js 565〜580 行。
                // 単位は欄に寄せる。style.css 1051 行の margin-left: -6px）
                div()
                    .flex_1()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .children(self.render_slider(key, v, (min, max, step), b, cx))
                    .child(
                        div()
                            .flex_none()
                            .w(px(72.))
                            .children(self.number_input(key))
                            .relative()
                            .children(b.tabs.marks(&format!("input:{key}"))),
                    )
                    .child(
                        div()
                            .ml(px(-6.))
                            .text_size(crate::style::fs_xs())
                            .text_color(theme::muted())
                            .child(tr(unit)),
                    )
                    .into_any_element()
            }
            Kind::Number {
                min,
                max,
                step,
                unit,
                def,
                slider: false,
            } => {
                let v = crate::prefs::f64_or(key, def);
                // 値を直接入れる欄（style.css 1050〜1055 行）の左右に増減のボタン（Electron 版の数の欄の ↑ ↓ の代わり）
                let stepper = |id: &str, label: &'static str, delta: f64| {
                    button(gpui::ElementId::Name(format!("{key}-{id}").into()), label)
                        .px(px(8.))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let n = pref_items::step_number(v, delta, min, max, step);
                            this.set_pref(
                                key,
                                serde_json::Number::from_f64(n).map(Value::Number),
                                cx,
                            );
                            this.sync_number_input(key, n, cx);
                        }))
                };
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(stepper("set-num-minus", "−", -step))
                    // 値を直接入れる欄（入力欄の枠と地は TextInput が描く）
                    .child(
                        div()
                            .w(px(72.))
                            .children(self.number_input(key))
                            // E2E テストのときだけ、入力欄を「設定の名前:出ている文字」で覚える
                            .when_some(
                                super::e2e::target(|| {
                                    let shown = self
                                        .number_input(key)
                                        .map(|i| i.read(cx).text().to_owned());
                                    format!("input:{key}:{}", shown.unwrap_or_default())
                                }),
                                |d, t| d.relative().child(t),
                            )
                            .relative()
                            .children(b.tabs.marks(&format!("input:{key}"))),
                    )
                    .child(stepper("set-num-plus", "＋", step))
                    .child(
                        div()
                            .text_size(crate::style::fs_xs())
                            .text_color(theme::muted())
                            .child(tr(unit)),
                    )
                    .into_any_element()
            }
            Kind::Font { latin } => {
                // 選んでいたフォントが表に無ければ、選んでいないのと同じ（Electron 版の renderPrefs）
                let v = crate::prefs::str_of(key)
                    .filter(|v| crate::pref_items::font_choice(v).is_some())
                    .unwrap_or_default();
                let none = if latin {
                    tr("日本語と同じフォント")
                } else {
                    tr("テーマに合わせる")
                };
                let mut choices = vec![(String::new(), none.to_owned())];
                for (group, list) in crate::pref_items::FONT_GROUPS {
                    // PC に入っていないフォントは出さない（いま選んでいるものと、基本の 3 つは出す）
                    let usable: Vec<_> = list
                        .iter()
                        .filter(|c| {
                            c.names.is_empty()
                                || c.key == v
                                || c.names.iter().any(|n| b.fonts.contains(*n))
                        })
                        .collect();
                    if usable.is_empty() {
                        continue;
                    }
                    choices.push((format!("{GROUP_HEAD}{group}"), tr(group).to_owned()));
                    choices.extend(
                        usable
                            .iter()
                            .map(|c| (c.key.to_owned(), tr(c.label).to_owned())),
                    );
                }
                self.render_select(key, &v, choices, SELECT_MAX_W, set_choice, b, cx)
            }
            Kind::Line { .. } => {
                let input = b
                    .inputs
                    .iter()
                    .find(|(k, _)| *k == key)
                    .and_then(|(_, i)| i.first().cloned());
                // 入力欄の枠と地は TextInput が描く。字は等幅・--fs-sm（style.css 1056 行の .pref-line）
                div()
                    .flex_1()
                    .max_w(px(380.))
                    // 入力欄を欄の幅いっぱいに伸ばす（flex にしないと、情報のページの「更新の確認先」が幅 20px ほどに潰れた。
                    //   入力欄の中身は親の幅の 100%（text_input.rs の request_layout）で、親の幅が決まらないと 0 になる）
                    .flex()
                    .font_mono()
                    .text_size(crate::style::fs_sm())
                    .children(input)
                    // E2E テストのときだけ、入力欄を設定の名前で覚える
                    .when_some(super::e2e::target(|| format!("input:{key}")), |d, t| {
                        d.relative().child(t)
                    })
                    .relative()
                    .children(b.tabs.marks(&format!("input:{key}")))
                    .into_any_element()
            }
            Kind::Lines { .. } => {
                let inputs = b
                    .inputs
                    .iter()
                    .find(|(k, _)| *k == key)
                    .map(|(_, i)| i.clone())
                    .unwrap_or_default();
                let rows = inputs.into_iter().enumerate().map(|(i, input)| {
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(
                            div()
                                .flex_1()
                                // 字は等幅（style.css 1055 行の .set-row > textarea。大きさは欄の set_small_text）
                                .font_mono()
                                .child(input)
                                // E2E テストのときだけ、行の入力欄を「設定の名前:行の番号」で覚える
                                .when_some(
                                    super::e2e::target(|| format!("input:{key}:{i}")),
                                    |d, t| d.relative().child(t),
                                )
                                .relative()
                                .children(b.tabs.marks(&format!("input:{key}:{i}"))),
                        )
                        .child(
                            tab_btn(
                                div().id(("set-line-del", i)),
                                b,
                                &format!("line-del:{key}:{i}"),
                                cx,
                            )
                            .px_1()
                            .rounded(crate::shape::radius())
                            .cursor_pointer()
                            .text_color(theme::muted())
                            .hover(|s| s.bg(theme::hover_bg()))
                            .child("×")
                            .on_click(cx.listener(
                                move |this, _, _, cx| this.remove_settings_line(key, i, cx),
                            )),
                        )
                });
                div()
                    .flex_1()
                    .max_w(px(380.))
                    .flex()
                    .flex_col()
                    .gap_1()
                    .children(rows)
                    .child(
                        tab_btn(div().id("set-line-add"), b, &format!("line-add:{key}"), cx)
                            .cursor_pointer()
                            .text_xs()
                            .text_color(theme::accent_text())
                            .child(tr("＋ 行を足す"))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.add_settings_line(key, window, cx)
                            })),
                    )
                    .into_any_element()
            }
        };
        let row = pref_row_tip(tr(it.label), tr(it.tip), field, tr(it.hint), even);
        // E2E テストのときだけ、項目の行を設定の名前で覚える（tools/e2e/cases/settings.test.mjs）
        let row = match super::e2e::target(|| format!("item:{key}")) {
            Some(t) => div().relative().child(row).child(t).into_any_element(),
            None => row,
        };
        let line_input = b
            .inputs
            .iter()
            .find(|(k, _)| *k == key)
            .and_then(|(_, i)| i.first().cloned());
        match self.render_ext_chips(key, line_input, cx) {
            Some(chips) => div().child(row).child(chips).into_any_element(),
            None => row,
        }
    }

    /// 数の項目のスライダー（Electron 版の style.css 1083〜1095 行）。細い丸薬形の線の、値までを強調色で塗り、
    /// 強調色の丸いつまみを置く。押した所へつまみを移してそのままドラッグでき、フォーカス中は ← → ↑ ↓ PageUp
    /// PageDown Home End で動かせる。ポインターは OS の既定のまま（pointer.test.js）
    fn render_slider(
        &self,
        key: &'static str,
        v: f64,
        range: (f64, f64, f64),
        b: &SettingsBox,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let s = b.sliders.iter().find(|s| s.key == key)?;
        let ratio = pref_items::slider_ratio(v, range.0, range.1);
        let track = |d: gpui::Div| {
            d.absolute()
                .top(px(7.))
                .h(px(4.))
                .rounded(crate::shape::radius_chip())
        };
        let cell = s.bounds.clone();
        let focus = s.focus.clone();
        // 効かない間の滑り棒は、押せず・Tab で移らず・薄く出す（R183）
        let disabled = slider_disabled(key);
        let el = div()
            .id(gpui::ElementId::Name(format!("{key}-slider").into()))
            .relative()
            .when(!disabled, |d| {
                d.children(b.tabs.marks(&format!("slider:{key}")))
                    .track_focus(&s.focus)
            })
            .when(disabled, |d| d.opacity(DISABLED_OPACITY))
            .flex_1()
            .max_w(px(240.))
            .h(px(18.))
            .child(
                gpui::canvas(move |bounds, _, _| cell.set(bounds), |_, _, _, _| ())
                    .absolute()
                    .size_full(),
            )
            .child(
                track(div())
                    .left_0()
                    .right_0()
                    .bg(theme::tint(theme::muted(), 35.)),
            )
            .child(track(div()).left_0().w(relative(ratio)).bg(theme::accent()))
            // つまみの左端が動けるのは、線の左端から「線の長さ − つまみの幅」まで
            .child(
                div()
                    .absolute()
                    .top(px(1.))
                    .left_0()
                    .right(px(THUMB))
                    .h(px(THUMB))
                    .child(
                        slider_thumb(b.slider_ring == Some(key))
                            .absolute()
                            .top_0()
                            .left(relative(ratio)),
                    ),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, ev: &gpui::MouseDownEvent, window, cx| {
                    if slider_disabled(key) {
                        return;
                    }
                    window.focus(&focus);
                    if let Some(b) = &mut this.settings {
                        b.slider_drag = Some(key);
                        b.slider_ring = None;
                        b.open_select = None;
                    }
                    this.drag_slider(key, ev.position, cx);
                    cx.stop_propagation();
                }),
            )
            .on_key_down(cx.listener(move |this, ev: &gpui::KeyDownEvent, _, cx| {
                let m = &ev.keystroke.modifiers;
                if m.control || m.alt || m.platform || slider_disabled(key) {
                    return;
                }
                let Some(n) = pref_items::slider_key(v, &ev.keystroke.key, range) else {
                    return;
                };
                if let Some(b) = &mut this.settings {
                    b.slider_ring = Some(key);
                }
                this.set_slider(key, n, true, cx);
                // ← → Home End で設定のページを替えない（settings_page_key）
                cx.stop_propagation();
            }));
        // ドラッグは線の外まで追う（窓のマウスの動きを受ける）。離したら覚える。
        // 受け口はドラッグしていないときも置く（押してから次に描くまでに離すと、離したのを受け損ねてドラッグが残る）
        let weak = cx.weak_entity();
        let dragging = move |this: &JadeApp| {
            this.settings
                .as_ref()
                .is_some_and(|b| b.slider_drag == Some(key))
        };
        let tracker = gpui::canvas(
            |_, _, _| (),
            move |_, _, window, _| {
                let w = weak.clone();
                window.on_mouse_event(move |ev: &gpui::MouseMoveEvent, phase, _, cx| {
                    if phase != DispatchPhase::Bubble
                        || ev.pressed_button != Some(MouseButton::Left)
                    {
                        return;
                    }
                    let _ = w.update(cx, |this, cx| {
                        if dragging(this) {
                            this.drag_slider(key, ev.position, cx);
                        }
                    });
                });
                let w = weak.clone();
                window.on_mouse_event(move |_: &gpui::MouseUpEvent, phase, _, cx| {
                    if phase != DispatchPhase::Bubble {
                        return;
                    }
                    let _ = w.update(cx, |this, cx| {
                        if dragging(this) {
                            if let Some(b) = &mut this.settings {
                                b.slider_drag = None;
                            }
                            this.save_ui(cx);
                            cx.notify();
                        }
                    });
                });
            },
        )
        .absolute()
        .size_0();
        Some(el.child(tracker).into_any_element())
    }

    /// 本文の見本（Electron 版の index.html 249〜252 行・style.css 1129〜1133 行の .pref-preview）。
    /// 本文のページの下端に付き、本文の字体・文字サイズ・行間・書式の色をそのまま映す
    fn render_doc_preview(&self) -> AnyElement {
        // 言語で文が替わるので、太字とコードの範囲は、引いた文の長さで決める
        let before = tr("本文の見本です。");
        let bold_text = tr("太字");
        let mid = tr("や ");
        const CODE: &str = "SELECT id FROM users;";
        let after = tr(
            " のようなコードは、こう見えます。The quick brown fox jumps over the lazy dog. 0123456789",
        );
        let text: SharedString = format!("{before}{bold_text}{mid}{CODE}{after}").into();
        let bold = before.len()..before.len() + bold_text.len();
        let code_start = bold.end + mid.len();
        let code = code_start..code_start + CODE.len();
        let size = crate::style::fs_doc();
        // 字体は本文の設定のまま。太字は字の太さと書式の色、コードは書式の色（本文の行と同じく、字体は替えない。
        // style.rs の line_highlights）
        let highlights = [
            (
                bold,
                gpui::HighlightStyle {
                    font_weight: Some(FontWeight::BOLD),
                    color: Some(gpui::rgba(theme::md().strong).into()),
                    ..Default::default()
                },
            ),
            (
                code.clone(),
                gpui::HighlightStyle {
                    color: Some(theme::code_text().into()),
                    ..Default::default()
                },
            ),
        ];
        let styled = gpui::StyledText::new(text).with_highlights(highlights);
        let layout = styled.layout().clone();
        // インラインコードの地（角丸の札。文字の装飾では余白と角丸を付けられないので、文字の後ろに敷く。
        // style.css 1133 行: 地は --code-inline-bg、padding 1px 5px）
        let pill = gpui::canvas(
            |_, _, _| (),
            move |_, _, window, _| {
                let (Some(a), Some(z)) = (
                    layout.position_for_index(code.start),
                    layout.position_for_index(code.end),
                ) else {
                    return;
                };
                let lh = layout.line_height();
                let h = size * 0.88 * 1.3 + px(2.);
                let mut paint = |x0: Pixels, x1: Pixels, y: Pixels| {
                    window.paint_quad(
                        gpui::fill(
                            gpui::Bounds::new(
                                gpui::point(x0 - px(5.), y + (lh - h) / 2.),
                                gpui::size(x1 - x0 + px(10.), h),
                            ),
                            theme::code_bg(),
                        )
                        .corner_radii(crate::shape::radius().min(px(4.))),
                    );
                };
                // 折り返して 2 行にまたがったら、1 行目は行末まで、2 行目は行頭から
                if a.y == z.y {
                    paint(a.x, z.x, a.y);
                } else {
                    let bounds = layout.bounds();
                    paint(a.x, bounds.right(), a.y);
                    paint(bounds.left(), z.x, z.y);
                }
            },
        )
        .absolute()
        .size_full();
        let block = crate::shape::is_block();
        div()
            .pt(px(6.))
            .px(px(14.))
            .pb(px(8.))
            .rounded(crate::shape::radius_lg())
            .map(|d| {
                // ブロックは枠の線を引かず、面の地（shapes.css 700 行）
                if block {
                    d.bg(crate::shape::blk())
                } else {
                    d.border_1().border_color(theme::border()).bg(theme::bg())
                }
            })
            .child(
                div()
                    .mb(px(2.))
                    .font_ui()
                    .text_size(crate::style::fs_xs())
                    .text_color(theme::muted())
                    .child(tr("見本")),
            )
            .child(
                theme::doc_font(div())
                    .relative()
                    .text_size(size)
                    .line_height(relative(crate::style::text_prefs().line_height))
                    .text_color(theme::text())
                    .child(pill)
                    .child(styled),
            )
            .into_any_element()
    }

    /// 選択肢の欄（押すと下に選択肢を広げる。選んだ値は `pick` に渡す。欄の見た目は select_face）。
    /// 見た目は Electron 版のセレクト（入力欄の地と枠、右端に小さい下向きの三角。style.css 1074〜1078 行）。
    /// 幅は欄いっぱいで、`max_w` まで
    #[expect(
        clippy::too_many_arguments,
        reason = "描画の引数（self・cx）を除けば 5 つ"
    )]
    fn render_select(
        &self,
        key: &'static str,
        value: &str,
        choices: Vec<(String, String)>,
        max_w: f32,
        pick: fn(&mut Self, &'static str, String, &mut Context<Self>),
        b: &SettingsBox,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let choices = with_missing_value(choices, value);
        let label = choices
            .iter()
            .find(|(v, _)| v == value)
            .map_or_else(|| value.to_owned(), |(_, l)| l.clone());
        let open = b.open_select == Some(key);
        // キーで選ぶための、選択肢の値・選べるか（見出しの行は選べない）・今の値の位置
        let values: Vec<String> = choices.iter().map(|(v, _)| v.clone()).collect();
        let selectable: Vec<bool> = values.iter().map(|v| !v.starts_with(GROUP_HEAD)).collect();
        let at_value = values.iter().position(|v| v == value).unwrap_or(0);
        let cursor = if open { b.select_cursor } else { at_value };
        let face_tab = format!("select:{key}");
        let face_focus = b.tabs.get(&face_tab, cx);
        let list = open.then(|| {
            crate::scrollbar::scroll_handle(
                "set-select-list-sb",
                div()
                    .id("set-select-list")
                    .max_h(px(SELECT_LIST_MAX_H))
                    .overflow_y_scroll()
                    .track_scroll(&b.select_scroll)
                    .border_1()
                    .border_color(theme::border())
                    .rounded(crate::shape::radius())
                    .children(choices.into_iter().enumerate().map(|(i, (v, l))| {
                        // 見出しの行（フォントの系統など。選べない）
                        if v.starts_with(GROUP_HEAD) {
                            return div()
                                .id(("set-choice", i))
                                .px_2()
                                .pt_1()
                                .text_size(crate::style::fs_xs())
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme::muted())
                                .child(l);
                        }
                        let on = v == value;
                        let at_cursor = i == cursor;
                        // フォントの選択肢は、そのフォント自身で描く（見た目を確かめながら選べるように。Electron 版と同じ）
                        let font = crate::pref_items::font_choice(&v)
                            .map(|_| crate::pref_items::font_stack(&v, ""));
                        div()
                            .id(("set-choice", i))
                            // E2E テストのときだけ、選択肢を「設定の名前:表示の名前」で覚える
                            .when_some(
                                super::e2e::target(|| format!("choice:{key}:{l}")),
                                |d, t| d.relative().child(t),
                            )
                            .px_2()
                            .cursor_pointer()
                            .when_some(font, |d, f| crate::style::with_fonts(d, &f))
                            .when(on, |d| d.bg(theme::selected_bg()))
                            .when(at_cursor && !on, |d| d.bg(theme::hover_bg()))
                            .hover(|s| s.bg(theme::hover_bg()))
                            .child(crate::ellipsis::ellipsis(l))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(b) = &mut this.settings {
                                    b.open_select = None;
                                }
                                pick(this, key, v.clone(), cx)
                            }))
                    })),
                b.select_scroll.clone(),
                crate::scrollbar::Base::Main,
            )
        });
        // 開いた一覧は、本文の欄の中ではなく、上に浮かせて出す（Electron 版の <select> の一覧と同じく、
        //   ほかの欄を押し下げず、本文の欄の下の端で切れない）。欄の下に 200px（一覧の高さの上限）の空きが無ければ、欄の上に出す
        let list = list.map(|list| {
            let (face, window_h) = b.select_faces.get(key);
            let below = face.bottom() + px(SELECT_GAP);
            let up = below + px(SELECT_LIST_MAX_H) > window_h && face.top() > px(SELECT_LIST_MAX_H);
            let (corner, at) = if up {
                (
                    gpui::Corner::BottomLeft,
                    gpui::point(face.left(), face.top() - px(SELECT_GAP)),
                )
            } else {
                (gpui::Corner::TopLeft, gpui::point(face.left(), below))
            };
            deferred(
                anchored().anchor(corner).position(at).child(
                    div()
                        .occlude()
                        .w(face.size.width)
                        .bg(theme::input_bg())
                        .rounded(crate::shape::radius())
                        .child(list),
                ),
            )
            .with_priority(1)
        });
        let faces = b.select_faces.clone();
        div()
            .flex_1()
            .min_w(px(0.))
            .max_w(px(max_w))
            .flex()
            .flex_col()
            .gap_1()
            .child(
                select_face(key, label.clone(), open)
                    // 欄の枠を覚える（開いた一覧を出す所。上の list）
                    .relative()
                    .child(
                        canvas(
                            move |bounds, window, _| {
                                faces.set(key, bounds, window.viewport_size().height, window)
                            },
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .size_full(),
                    )
                    // E2E テストのときだけ、選択欄を「設定の名前:選んでいる名前」で覚える
                    .when_some(
                        super::e2e::target(|| format!("select:{key}:{label}")),
                        |d, t| d.relative().child(t),
                    )
                    .cursor_pointer()
                    // 選択欄ごとにフォーカスを持ち、フォーカスのある間はキーを受ける（Electron 版の <select>。select_keys.rs）
                    .key_context("SettingsSelect")
                    .map(|d| tabbed(d, &b.tabs, &face_focus, &face_tab, b.kb_focus))
                    .focus(|s| s.border_color(theme::accent()))
                    .on_click(cx.listener(move |this, ev: &gpui::ClickEvent, window, cx| {
                        // Enter・Space は、GPUI がキーでのクリックとしても送る。キーは on_key_down が受けるので、ここでは使わない
                        //   （使うと、キーで開いた一覧をクリックがもう一度切り替えて閉じる）
                        if matches!(ev, gpui::ClickEvent::Keyboard(_)) {
                            return;
                        }
                        if let Some(b) = &mut this.settings {
                            b.open_select = (b.open_select != Some(key)).then_some(key);
                            b.select_cursor = at_value;
                            // 開いたら、今の値が見える所まで送る
                            b.select_scroll.scroll_to_item(at_value);
                            window.focus(&b.tabs.get(&format!("select:{key}"), cx));
                        }
                        cx.notify();
                    }))
                    .on_key_down(cx.listener(move |this, ev: &gpui::KeyDownEvent, _, cx| {
                        let m = &ev.keystroke.modifiers;
                        if m.control || m.shift || m.platform {
                            return;
                        }
                        let Some(b) = &mut this.settings else {
                            return;
                        };
                        let act = crate::app::select_keys::select_key(
                            &ev.keystroke.key,
                            m.alt,
                            open,
                            cursor,
                            &selectable,
                        );
                        use crate::app::select_keys::SelectAct;
                        let chosen = match act {
                            SelectAct::Ignore => return,
                            SelectAct::Open => {
                                b.open_select = Some(key);
                                b.select_cursor = at_value;
                                b.select_scroll.scroll_to_item(at_value);
                                None
                            }
                            SelectAct::Close => {
                                b.open_select = None;
                                None
                            }
                            SelectAct::Cursor(i) => {
                                b.select_cursor = i;
                                // 選びが一覧の外へ出たら、一覧が付いてくる
                                b.select_scroll.scroll_to_item(i);
                                None
                            }
                            SelectAct::Set(i) => Some(i),
                            SelectAct::Pick(i) => {
                                b.open_select = None;
                                Some(i)
                            }
                        };
                        cx.stop_propagation();
                        if let Some(v) = chosen.and_then(|i| values.get(i)) {
                            pick(this, key, v.clone(), cx);
                        }
                        cx.notify();
                    }))
                    .on_action(cx.listener(move |this, _: &CloseSelect, window, cx| {
                        // 一覧を開いていれば閉じるだけ（値は変えない）。閉じていれば設定を閉じる（Esc の扱い。app/modal.rs）
                        match &mut this.settings {
                            Some(b) if b.open_select == Some(key) => {
                                b.open_select = None;
                                cx.notify();
                            }
                            _ => this.close_settings(&CloseSettings, window, cx),
                        }
                    })),
            )
            .children(list)
            .into_any_element()
    }

    /// 外観: テーマの表（Electron 版と同じ並び）と形とすりガラスと、書式の色の配色
    /// （項目ごとの色は、まだ選べない）
    fn render_theme_rows(&self, b: &SettingsBox, cx: &mut Context<Self>) -> AnyElement {
        let current = theme::current().key;
        let shape_row = self.render_shape_row(current, b, cx);
        let accent_row = self.render_accent_row(current, b, cx);
        let glass_row = self.render_pref_row(&pref_items::GLASS, b, true, cx);
        let block = crate::shape::current().head == crate::shape::Head::Cut;
        let soft = theme::line_soft();
        // テーマの表の 1 つの欄。列の幅は 番号 88・名前（残り）・明暗 56・見本 96・操作 104（style.css 1037〜1040 行）。
        // 列の間は薄い線。ブロックは線を引かない
        let cell = move |w: Option<f32>, first: bool| {
            div()
                .flex()
                .items_center()
                .px(px(8.))
                .map(|d| match w {
                    Some(w) => d.w(px(w)).flex_none(),
                    None => d.flex_1().min_w(px(0.)),
                })
                .when(!first && !block, |d| d.border_l_1().border_color(soft))
        };
        const COLS: [Option<f32>; 5] = [Some(88.), None, Some(56.), Some(96.), Some(104.)];
        let heads: [&str; 5] = [tr("番号"), tr("名前"), tr("明暗"), tr("見本"), ""];
        let header = div()
            .flex()
            // E2E テストのときだけ、見出しの文字で覚える
            .when_some(
                super::e2e::target(|| format!("theme-head:{}", heads.join("|"))),
                |d, t| d.relative().child(t),
            )
            .text_size(crate::style::fs_xs())
            .font_weight(FontWeight::SEMIBOLD)
            // 見出しの字は --sub（style.css 1028 行）。帳面は墨の --text-strong（themes.css 580 行）
            .text_color(if crate::ledger::on() {
                theme::text_strong()
            } else {
                theme::muted()
            })
            .map(|d| {
                if block {
                    d.bg(crate::shape::blk())
                } else {
                    d.border_b_1().border_color(theme::border())
                }
            })
            .children(
                heads
                    .into_iter()
                    .zip(COLS)
                    .enumerate()
                    .map(|(i, (t, w))| cell(w, i == 0).py(px(4.)).child(t)),
            );
        // 1 テーマ 1 行（prefs.js 436〜459 行）。行のどこを押しても選ぶ。いまのテーマの行は薄い背景と太字
        let rows = THEMES.iter().enumerate().map(|(i, t)| {
            let on = t.key == current;
            let key = t.key;
            // 番号の札（style.css 1042 行）
            let no = div()
                .px(px(6.))
                .border_1()
                .rounded(crate::shape::radius().min(px(4.)))
                .font_mono()
                .text_size(crate::style::fs_xs())
                .line_height(relative(1.5))
                .font_weight(FontWeight::NORMAL)
                .map(|d| match (block, on) {
                    (true, true) => d
                        .border_color(gpui::transparent_black())
                        .bg(theme::tint(theme::on_accent(), 16.0)),
                    (true, false) => d
                        .border_color(gpui::transparent_black())
                        .bg(crate::shape::blk())
                        .text_color(theme::muted()),
                    (false, _) => d.border_color(soft).text_color(theme::muted()),
                })
                // 帳面は点線の枠と薄い黄の札（themes.css 583 行）
                .map(|d| crate::ledger::chip(d, true))
                .child(format!("TH-{:02}", i + 1));
            // 色の見本（サイドバー・本文・強調色の 3 色の箱）。ブロックは枠の代わりに、文字の色を薄く混ぜた輪郭
            let sws = div()
                .flex()
                .border_1()
                .border_color(if block {
                    theme::tint(theme::text(), 30.0)
                } else {
                    theme::border()
                })
                .children(
                    t.swatch
                        .map(|c| div().w(px(18.)).h(px(14.)).bg(gpui::rgba(c))),
                );
            let act = if on {
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .px(px(2.))
                    // 「使用中」も「選ぶ」と同じ --fs-xs（style.css 1042 行の .th-pick。表の --fs-sm を継がない）
                    .text_size(crate::style::fs_xs())
                    .child(div().flex_none().size(px(8.)).rounded_full().bg(if block {
                        theme::on_accent()
                    } else {
                        theme::here()
                    }))
                    .child(tr("使用中"))
            } else {
                // 見た目だけのボタン（押したときは行が選ぶ）
                div().child(
                    button(("set-theme-pick", i), tr("選ぶ"))
                        .h(px(24.))
                        .py_0()
                        .text_size(crate::style::fs_xs()),
                )
            };
            // 操作の列は、どの行も Tab で移れ、Enter・Space で選ぶ（Electron 版の button.th-pick。prefs.js 446 行）。
            //   マウスで押したときは行が選ぶので、ここはキーで押したときだけ
            let act = div().child(
                tab_btn(
                    div().id(("set-theme-act", i)).child(act),
                    b,
                    &format!("theme:{key}"),
                    cx,
                )
                .on_click(cx.listener(
                    move |this, ev: &gpui::ClickEvent, _, cx| {
                        if matches!(ev, gpui::ClickEvent::Keyboard(_)) && !on {
                            this.apply_theme(key, cx)
                        }
                    },
                )),
            );
            let cells: [gpui::Div; 5] = [
                no,
                div().truncate().child(crate::ellipsis::ellipsis(t.name)),
                div().child(if is_light(t.swatch[1]) {
                    tr("明")
                } else {
                    tr("暗")
                }),
                sws,
                act,
            ];
            // E2E テストのときだけ、行の中身（番号|名前|明暗|見本の色の数|操作）で覚える
            let e2e_row = super::e2e::target(|| {
                format!(
                    "theme:{key}:TH-{:02}|{}|{}|{}|{}",
                    i + 1,
                    t.name,
                    if is_light(t.swatch[1]) {
                        tr("明")
                    } else {
                        tr("暗")
                    },
                    t.swatch.len(),
                    if on { tr("使用中") } else { tr("選ぶ") }
                )
            });
            div()
                .id(("set-theme", i))
                .when_some(e2e_row, |d, t| d.relative().child(t))
                .flex()
                .h(px(34.))
                .cursor_pointer()
                .map(|d| match (block, on) {
                    (true, true) => d
                        .bg(crate::shape::accent_fill())
                        .text_color(theme::on_accent())
                        .font_weight(FontWeight::BOLD),
                    (true, false) => d
                        .when(i % 2 == 1, |d| d.bg(theme::tint(theme::text(), 4.0)))
                        .hover(|s| s.bg(theme::tint(crate::shape::accent_fill(), 14.0))),
                    (false, true) => d
                        .bg(theme::tint(theme::accent(), 16.0))
                        .font_weight(FontWeight::SEMIBOLD),
                    (false, false) => d.hover(|s| s.bg(theme::tint(theme::accent(), 7.0))),
                })
                // 帳面の使用中の行は、墨を薄く敷いた灰と太字（themes.css 582 行）
                .when(on && crate::ledger::on(), |d| {
                    d.bg(theme::tint(theme::text(), 5.0))
                        .font_weight(FontWeight::BOLD)
                })
                .when(!block, |d| d.border_b_1().border_color(soft))
                .children(
                    cells
                        .into_iter()
                        .zip(COLS)
                        .enumerate()
                        .map(|(c, (inner, w))| cell(w, c == 0).py(px(2.)).child(inner)),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    if !on {
                        this.apply_theme(key, cx)
                    }
                }))
        });
        let table = div()
            .flex()
            .flex_col()
            .text_size(crate::style::fs_sm())
            .child(header)
            .children(rows)
            // 帳面は灰の枠と左の太い罫、ずらした影（ledger.rs）
            .map(crate::ledger::theme_table);
        // 配色: 「テーマの色」・標準の配色・保存した配色。いまのテーマに当てた配色を選んだ状態にする
        let saved = crate::prefs::saved_schemes();
        let chosen = crate::prefs::md_scheme_of(current);
        let known =
            PRESET_SCHEMES.iter().any(|s| s.id == chosen) || saved.iter().any(|s| s.id == chosen);
        let schemes: Vec<(String, String)> =
            std::iter::once((String::new(), tr("テーマの色").to_owned()))
                .chain(
                    PRESET_SCHEMES
                        .iter()
                        .map(|s| (s.id.to_owned(), tr(s.name).to_owned())),
                )
                .chain(saved.into_iter().map(|s| (s.id, s.name)))
                .collect();
        let scheme = self.render_select(
            "md-scheme",
            if known { &chosen } else { "" },
            schemes,
            // 配色の一覧は幅いっぱいに伸ばし、右端の「削除」を各項目の「戻す」の列にそろえる（style.css 1127 行）
            10_000.,
            |this, _, id, cx| this.use_scheme(&id, cx),
            b,
            cx,
        );
        div()
            .flex()
            .flex_col()
            .child(section_head(tr("テーマ"), true))
            .child(table)
            .child(shape_row)
            .child(accent_row)
            .child(glass_row)
            .child(section_head(tr("書式の色"), false))
            // 書式の色はテーマごとに覚える、という案内（Electron 版の mdcolors.js 132 行。style.css 1015 行）
            .child(
                div()
                    .my(px(8.))
                    .text_size(crate::style::fs_xs())
                    .text_color(theme::muted())
                    .child(tf!(
                        "今のテーマ（{name}）の色です。テーマごとに設定できます",
                        name = theme::current().name
                    )),
            )
            .child(self.render_scheme_rows(scheme, b, cx))
            .children(self.render_md_color_rows(b, cx))
            .into_any_element()
    }

    /// 配色の行（一覧・上書き保存・別名で保存…・削除）と、「別名で保存…」の名前の行と、知らせの文
    /// （Electron 版の mdcolors.js の schemeHtml）
    fn render_scheme_rows(
        &self,
        scheme: AnyElement,
        b: &SettingsBox,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme_key = theme::current().key;
        let colors = crate::prefs::md_colors_of(theme_key);
        let chosen = crate::prefs::md_scheme_of(theme_key);
        let own = crate::prefs::saved_schemes()
            .into_iter()
            .find(|s| s.id == chosen);
        let preset = PRESET_SCHEMES.iter().find(|s| s.id == chosen);
        let preset_colors = preset.map(|s| {
            s.colors
                .iter()
                .map(|(k, c)| (k.to_string(), Value::String(format!("#{:06x}", c >> 8))))
                .collect::<Map<String, Value>>()
        });
        let base = own.as_ref().map(|s| &s.colors).or(preset_colors.as_ref());
        let modified = base.is_some_and(|c| !crate::prefs::same_colors(c, &colors));
        let field = div()
            .flex_1()
            .min_w(px(0.))
            .flex()
            .items_start()
            .gap(px(6.))
            .child(scheme)
            .child(
                act_tab(
                    b,
                    cx,
                    "md-scheme-overwrite",
                    tr("上書き保存"),
                    modified && own.is_some(),
                )
                .px(px(8.))
                .on_click(cx.listener(|this, _, w, cx| this.scheme_action(false, w, cx))),
            )
            .child(
                act_tab(
                    b,
                    cx,
                    "md-scheme-new",
                    tr("別名で保存…"),
                    !colors.is_empty(),
                )
                .px(px(8.))
                .on_click(cx.listener(|this, _, w, cx| this.open_scheme_name(w, cx))),
            )
            .child(
                right_column(act_tab(
                    b,
                    cx,
                    "md-scheme-delete",
                    tr("削除"),
                    own.is_some(),
                ))
                .on_click(cx.listener(|this, _, w, cx| this.scheme_action(true, w, cx))),
            )
            .into_any_element();
        let state = match (&b.scheme_note, modified, &own, preset) {
            (Some(note), ..) => note.clone(),
            (None, true, Some(s), _) => {
                tf!(
                    "「{name}」から色を変えています。「上書き保存」で、配色にも残せます",
                    name = s.name
                )
            }
            (None, true, None, Some(p)) => tf!(
                "標準の配色「{name}」から色を変えています。「別名で保存…」で、自分の配色として残せます",
                name = tr(p.name)
            ),
            _ => String::new(),
        };
        let name_row = b.scheme_name.as_ref().map(|(input, _)| {
            b.tabs
                .adopt("input:md-scheme-name", &input.focus_handle(cx));
            let field = div()
                .flex_1()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(
                    div()
                        .flex_1()
                        .max_w(px(300.))
                        // 字は等幅（mdcolors.js 120 行の .pref-line。大きさは欄の set_small_text）
                        .font_mono()
                        // Esc は名前の行だけを閉じる（設定画面は閉じない。prefs.js 600〜606 行の keydown）
                        .on_action(cx.listener(|this, _: &CloseSettings, w, cx| {
                            cx.stop_propagation();
                            this.close_scheme_name(w, cx);
                        }))
                        .child(input.clone())
                        // E2E テストのときだけ、名前の欄を「input:md-scheme-name:入っている文字」で覚える
                        .when_some(
                            super::e2e::target(|| {
                                format!("input:md-scheme-name:{}", input.read(cx).text())
                            }),
                            |d, t| d.relative().child(t),
                        )
                        .relative()
                        .children(b.tabs.marks("input:md-scheme-name")),
                )
                .child(
                    tab_btn(
                        button("md-scheme-save", tr("保存")),
                        b,
                        "md-scheme-save",
                        cx,
                    )
                    .px(px(8.))
                    .on_click(cx.listener(|this, _, w, cx| this.save_scheme_named(w, cx))),
                )
                .child(
                    right_column(tab_btn(
                        button("md-scheme-cancel", tr("やめる")),
                        b,
                        "md-scheme-cancel",
                        cx,
                    ))
                    .on_click(cx.listener(|this, _, w, cx| this.close_scheme_name(w, cx))),
                )
                .into_any_element();
            pref_row_wide(tr("名前"), field, true)
        });
        let field = div()
            .flex_1()
            .min_w(px(0.))
            .flex()
            .flex_col()
            .gap(px(2.))
            .child(field)
            .when(!state.is_empty(), |d| {
                // E2E テストのときだけ、配色の状態の文で覚える
                let e2e = super::e2e::target(|| format!("md-scheme-state:{state}"));
                d.child(
                    field_note(state, theme::muted()).when_some(e2e, |d, t| d.relative().child(t)),
                )
            })
            .into_any_element();
        div()
            .flex()
            .flex_col()
            .child(pref_row_wide(tr("配色"), field, false))
            .children(name_row)
            .into_any_element()
    }

    /// 書式の色の項目の行（色の四角・本文と同じ色の見本・戻す。地色に近い色なら注意）と、
    /// 「このテーマの色をすべて戻す」（Electron 版の mdcolors.js の renderMdColors）
    fn render_md_color_rows(&self, b: &SettingsBox, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let t = theme::current();
        let chosen = crate::prefs::md_colors_of(t.key);
        let bg = t.swatch[1] >> 8;
        let md = theme::md();
        let mut rows: Vec<AnyElement> = MD_KEYS
            .iter()
            .enumerate()
            .map(|(i, &(key, label))| {
                let mut m = md;
                let shown = theme::md_slot(&mut m, key).map_or(bg, |c| over_bg(*c, bg));
                let picked = chosen.contains_key(key);
                let swatch = tab_btn(div().id(("md-color", i)), b, &format!("md-color-{i}"), cx)
                    .flex_none()
                    .w(px(44.))
                    .h(px(24.))
                    .p(px(3.))
                    .rounded(crate::shape::radius().min(px(4.)))
                    .border_1()
                    .border_color(theme::border())
                    .bg(theme::input_bg())
                    .cursor_pointer()
                    .hover(|s| s.border_color(theme::accent()))
                    .child(div().size_full().bg(gpui::rgb(shown)))
                    .on_click(cx.listener(move |this, ev: &gpui::ClickEvent, w, cx| {
                        // 箱は色の四角の左下に出す（Electron 版の色選びと同じ所）。四角の大きさは決まっているので、押した所から求める
                        let at = ev.position();
                        let pos = gpui::point(at.x - px(22.), at.y + px(14.));
                        this.open_color_box(key, shown, pos, w, cx)
                    }));
                let field = div()
                    .flex_1()
                    .min_w(px(0.))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(swatch)
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .truncate()
                            .child(md_sample(key, gpui::rgb(shown))),
                    )
                    .child(
                        right_column(act_tab(
                            b,
                            cx,
                            &format!("md-color-reset-{i}"),
                            tr("戻す"),
                            picked,
                        ))
                        .on_click(cx.listener(move |this, _, _, cx| this.reset_md_color(key, cx))),
                    )
                    .into_any_element();
                let ratio = contrast(shown, bg);
                let field = div()
                    .flex_1()
                    .min_w(px(0.))
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(field)
                    .when(picked && ratio < MIN_CONTRAST, |d| {
                        let text = tf!(
                            "地色との差が小さく、読みにくい色です（{ratio}:1）",
                            ratio = format!("{ratio:.1}")
                        );
                        // E2E テストのときだけ、注意の文で覚える
                        let e2e = super::e2e::target(|| format!("md-warn:{key}:{text}"));
                        d.child(
                            field_note(text, theme::warn())
                                .when_some(e2e, |d, t| d.relative().child(t)),
                        )
                    })
                    // E2E テストのときだけ、行を「書式の色の名前:いまの色」で覚える
                    .when_some(
                        super::e2e::target(|| format!("md-row:{key}:#{shown:06x}")),
                        |d, t| d.relative().child(t),
                    )
                    .into_any_element();
                // 説明の列は作らない（style.css の .md-color-row）。「戻す」を配色の「削除」と同じ右端の列にそろえる
                pref_row_wide(tr(label), field, i % 2 == 1)
            })
            .collect();
        rows.push(pref_row(
            "",
            act_tab(
                b,
                cx,
                "md-reset-all",
                tr("このテーマの色をすべて戻す"),
                !chosen.is_empty(),
            )
            .on_click(cx.listener(|this, _, _, cx| this.use_scheme("", cx)))
            .into_any_element(),
            "",
            false,
        ));
        rows
    }

    /// 形の行（Electron 版の prefs.js 466〜476 行）。標準テーマは窓枠・ブロックから選ぶ。
    /// 形を決めているテーマ（Ledger）の間は選べず、選んでいた形は覚えたまま（ほかのテーマに戻すとその形）
    fn render_shape_row(
        &self,
        theme_key: &str,
        b: &SettingsBox,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let chosen = crate::prefs::shape_key();
        let def_of = |k: &str| SHAPES.iter().find(|s| s.key == k);
        let theme_name = THEMES
            .iter()
            .find(|t| t.key == theme_key)
            .map_or(theme_key, |t| t.name);
        let (field, hint) = match crate::shape::fixed_by(theme_key) {
            // 選択肢が 1 つで押せない選択欄（prefs.js 470〜472 行の sel.disabled。style.css 23 行の opacity .45）
            Some(fixed) => (
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .max_w(px(300.))
                    .child({
                        let label = tf!(
                            "{shape}（{theme_name} で固定）",
                            shape = tr(fixed.name),
                            theme_name = theme_name
                        );
                        select_face("shape", label.clone(), false)
                            .opacity(DISABLED_OPACITY)
                            // E2E テストのときだけ、押せない選択欄を「設定の名前:出ている名前」で覚える
                            .when_some(
                                super::e2e::target(|| format!("select:shape:{label}")),
                                |d, t| d.relative().child(t),
                            )
                    })
                    .into_any_element(),
                tf!(
                    "{theme_name} を選んでいる間は、{shape}の形で固定です。ほかのテーマに戻すと、選んでいた形（{chosen}）に戻ります",
                    theme_name = theme_name,
                    shape = tr(fixed.name),
                    chosen = tr(def_of(chosen).map_or(chosen, |s| s.name))
                ),
            ),
            None => {
                let choices = STANDARD_SHAPES
                    .iter()
                    .map(|&k| {
                        let name = tr(def_of(k).map_or(k, |s| s.name));
                        let label = if k == DEFAULT_SHAPE {
                            tf!("{name}（既定）", name = name)
                        } else {
                            name.to_owned()
                        };
                        (k.to_owned(), label)
                    })
                    .collect();
                (
                    // 形の選択欄は幅 300px まで（style.css 1048 行）
                    self.render_select(
                        "shape",
                        chosen,
                        choices,
                        300.,
                        |this, _, v, cx| this.apply_shape(&v, cx),
                        b,
                        cx,
                    ),
                    tr(def_of(chosen).map_or("", |s| s.desc)).to_owned(),
                )
            }
        };
        pref_row(tr("形"), field, &hint, false)
    }

    /// （jade-rs）強調の色の行（Electron 版に無い。2026-12-01 のユーザーの決め）。Light・Dark は、翡翠（既定）と
    /// accents.css の候補から選ぶ。ほかのテーマの間は選べず（形の行の「固定」と同じ見せ方）、選んでいた色は覚えたまま
    fn render_accent_row(
        &self,
        theme_key: &str,
        b: &SettingsBox,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        // 候補に無い値（手で書いた・前の版の値）は、既定の翡翠として出す（色も theme::set_accent が翡翠にする）
        let chosen = Some(crate::prefs::accent_color())
            .filter(|c| crate::themes_gen::ACCENTS.iter().any(|(k, _)| k == c))
            .unwrap_or_else(|| crate::theme::DEFAULT_ACCENT.to_owned());
        let label_of = |k: &str| {
            crate::themes_gen::ACCENTS
                .iter()
                .find(|(key, _)| *key == k)
                .map_or_else(
                    || tr("翡翠（既定）").to_owned(),
                    |(_, name)| (*name).to_owned(),
                )
        };
        let theme_name = THEMES
            .iter()
            .find(|t| t.key == theme_key)
            .map_or(theme_key, |t| t.name);
        let (field, hint) = if crate::theme::accent_selectable(theme_key) {
            let choices = std::iter::once(crate::theme::DEFAULT_ACCENT)
                .chain(crate::themes_gen::ACCENTS.iter().map(|(k, _)| *k))
                .map(|k| (k.to_owned(), label_of(k)))
                .collect();
            (
                self.render_select(
                    "accent",
                    &chosen,
                    choices,
                    300.,
                    |this, _, v, cx| this.apply_accent(&v, cx),
                    b,
                    cx,
                ),
                tr("リンク・タグ・選んだ行とタブの塗り・ボタンなどの色です。Light・Dark で選べます")
                    .to_owned(),
            )
        } else {
            // 選択肢が 1 つで押せない選択欄（形の行の固定と同じ。prefs.js 470〜472 行の sel.disabled）
            let label = tf!("{theme_name} の色（固定）", theme_name = theme_name);
            (
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .max_w(px(300.))
                    .child(
                        select_face("accent", label.clone(), false)
                            .opacity(DISABLED_OPACITY)
                            .when_some(
                                super::e2e::target(|| format!("select:accent:{label}")),
                                |d, t| d.relative().child(t),
                            ),
                    )
                    .into_any_element(),
                tf!(
                    "{theme_name} は色が決まっているので、強調の色は選べません。Light・Dark に戻すと、選んでいた色（{color}）に戻ります",
                    theme_name = theme_name,
                    color = label_of(&chosen)
                ),
            )
        };
        pref_row(tr("強調の色"), field, &hint, false)
    }

    /// 一覧: 隠したフォルダ（再表示できる。Electron 版の設定画面と同じ）
    fn render_hidden_rows(&self, b: &SettingsBox, cx: &mut Context<Self>) -> AnyElement {
        let rows = self.hidden_folders.iter().enumerate().map(|(i, h)| {
            let path = h.clone();
            // #hidden-folders li: 上下 3px・すき間 8px、長いパスは折り返す
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .py(px(3.))
                .child(div().flex_1().min_w(px(0.)).child(h.clone()))
                .child(
                    tab_btn(
                        button(("set-unhide", i), tr("再表示")),
                        b,
                        &format!("set-unhide-{i}"),
                        cx,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| this.unhide_folder(&path, cx))),
                )
        });
        let empty = self.hidden_folders.is_empty().then(|| {
            div()
                .text_size(crate::style::fs_xs())
                .text_color(theme::muted())
                // Electron 版の prefs.js 484 行と同じ文
                .child(tr(
                    "ありません（一覧のフォルダを右クリック →「このフォルダを隠す」）",
                ))
        });
        div()
            .flex()
            .flex_col()
            .child(section_head(tr("隠したフォルダ"), false))
            // 見出しの下の説明（index.html 259 行の p.hint。D28）
            .child(
                div()
                    .mt(px(8.))
                    .text_size(crate::style::fs_xs())
                    .text_color(theme::muted())
                    .child(tr("一覧のフォルダを右クリック →「このフォルダを隠す」で隠したフォルダです。親フォルダの右クリックからも再表示できます")),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .text_size(crate::style::fs_sm())
                    .children(rows)
                    .children(empty),
            )
            .into_any_element()
    }

    /// 情報: 版・データの保存先
    fn render_info_rows(&self, b: &SettingsBox, cx: &mut Context<Self>) -> AnyElement {
        let data = self
            .ui_path
            .as_ref()
            .and_then(|p| p.parent())
            .map(Path::to_path_buf);
        let open = data.clone().map(|dir| {
            tab_btn(button("set-open-data", tr("開く")), b, "set-open-data", cx)
                .on_click(cx.listener(move |_, _, _, cx| cx.open_with_system(&dir)))
        });
        // 更新の状態と、確かめ直し・入れ替えのボタン（Electron 版の index.html 271〜276 行。項目の「更新の確認先」のすぐ下）
        let manual = self
            .update_manual
            .as_ref()
            .map(|(c, l)| (c.as_str(), l.as_str()));
        let ready = self.update_ready.as_ref().map(|u| u.version.as_str());
        let status = super::update::update_status_text(ready, manual);
        let install = self.update_ready.is_some().then(|| {
            tab_btn(
                primary_button(
                    "settings-update-install",
                    tr("今すぐ再起動して新しい版にする"),
                    false,
                ),
                b,
                "settings-update-install",
                cx,
            )
            .on_click(cx.listener(|this, _, window, cx| {
                // 設定を閉じてから確かめる（ダイアログを重ねない。updates.js 76 行）
                this.close_settings(&CloseSettings, window, cx);
                this.install_update(window, cx);
            }))
        });
        let update_buttons = div()
            .flex()
            .items_center()
            .gap_2()
            .child(
                tab_btn(
                    button("settings-update-check", tr("更新を確認")),
                    b,
                    "settings-update-check",
                    cx,
                )
                .gap(px(6.))
                // 絵はボタンの字の左（index.html 272 行。D30）
                .flex_row_reverse()
                .child(icon(Icon::Download, 14.))
                .on_click(cx.listener(|this, _, _, cx| this.check_update_now(cx))),
            )
            .children(install);
        div()
            .flex()
            .flex_col()
            .child(
                div()
                    .text_size(crate::style::fs_xs())
                    .text_color(theme::muted())
                    .child(status),
            )
            .child(pref_row("", update_buttons.into_any_element(), "", false))
            .child(section_head(tr("このアプリについて"), false))
            .child(pref_row(
                tr("版"),
                div()
                    .child(format!("Jade {}", env!("CARGO_PKG_VERSION")))
                    .into_any_element(),
                "",
                false,
            ))
            .child(section_head(tr("アプリのデータの保存先"), false))
            // 説明は見出しの下の文、その下にパス（index.html 278・279 行の p.hint と .set-info。D30）
            .child(
                div()
                    .mt(px(8.))
                    .text_size(crate::style::fs_xs())
                    .text_color(theme::muted())
                    .child(tr("画面の状態・未保存の下書きなど。メモ本体は、サイドバーに開いたフォルダに保存されます")),
            )
            .child(pref_row(
                tr("保存先"),
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    // .set-info code: 等幅・本文の色・どこでも折り返す。
                    //   ふつうの文字の折り返しでは、空白の無い長いパスが列の幅で折り返らず、右の説明とボタンに重なった
                    //   （中身の幅を聞かれたとき、GPUI は前に測った 1 行の大きさを返す）。決まった幅で折り返す ellipsis で描く
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .font_mono()
                            .text_color(theme::text())
                            .child(
                                crate::ellipsis::ellipsis(
                                    data.map_or_else(|| tr("（分かりません）").into(), |d| d.display().to_string()),
                                )
                                .lines(3),
                            ),
                    )
                    .children(open)
                    .into_any_element(),
                "",
                true,
            ))
            .into_any_element()
    }
}

/// 設定のテーマと書式の色を、使う色にする（起動時と、設定を変えたとき）
pub(super) fn activate_theme() {
    let key = crate::prefs::theme_key();
    crate::theme::set_accent(&crate::prefs::accent_color());
    crate::theme::activate(
        &key,
        crate::prefs::window_glass(),
        &crate::prefs::md_overrides(&key),
        crate::prefs::always_show_marks(),
    );
    // 形はテーマで決まることがある（Ledger は帳面）ので、テーマと一緒に決める
    crate::shape::activate(&key, crate::prefs::shape_key());
}

/// ダイアログのボタン（style.css 14〜18 行の button。ブロックは枠を消して面の地。shapes.css 433〜435 行）。
/// 押したときの処理は呼び出し側で付ける
pub(super) fn button(
    id: impl Into<ElementId>,
    label: impl Into<gpui::SharedString>,
) -> Stateful<gpui::Div> {
    button_look(id, label, None)
}

/// 主のボタン（Electron 版の button.primary）。塗りと字は shape::primary_colors（ブロックは --accent-fill。shapes.css 436・439 行）、
/// `danger` は元に戻せない操作の赤いボタン。乗せると少し明るくする（style.css 20 行の button.primary:hover の brightness(1.08)）。
/// GPUI の hover は 1 つの要素に 1 回しか付けられない（2 回目は debug 版で止まる。div.rs 670〜675 行）ので、
/// 乗せたときの見た目は button と同じ所で 1 回だけ決める
pub(super) fn primary_button(
    id: impl Into<ElementId>,
    label: impl Into<gpui::SharedString>,
    danger: bool,
) -> Stateful<gpui::Div> {
    button_look(id, label, Some(crate::shape::primary_colors(danger)))
}

/// PC に入っている字体の名前（利用者の言語と英語の名前。vendor/gpui の direct_write.rs の all_font_names）
static INSTALLED_FONTS: std::sync::OnceLock<std::sync::Arc<std::collections::HashSet<String>>> =
    std::sync::OnceLock::new();

/// PC に入っている字体の名前を、裏のスレッドで 1 回だけ集めておく（起動のときに呼ぶ）。集めるのに 16ms ほどかかり
/// （この PC で、名前 283 個。2026-12-02）、前は設定の画面を開くたびに、画面のスレッドで集めていた
pub(crate) fn warm_installed_fonts(cx: &App) {
    let text_system = cx.text_system().clone();
    cx.background_executor()
        .spawn(async move {
            let set = text_system.all_font_names().into_iter().collect();
            let _ = INSTALLED_FONTS.set(std::sync::Arc::new(set));
        })
        .detach();
}

/// PC に入っている字体の名前。裏で集め終わっていなければ、ここで集める（起動の直後に設定を開いたときだけ）。
/// 起動の後に入れた字体は、起動し直すまで一覧に出ない
fn installed_fonts(cx: &App) -> std::sync::Arc<std::collections::HashSet<String>> {
    INSTALLED_FONTS
        .get_or_init(|| {
            std::sync::Arc::new(cx.text_system().all_font_names().into_iter().collect())
        })
        .clone()
}

/// ボタンの形。`primary` は主のボタンの塗りと字の色
fn button_look(
    id: impl Into<ElementId>,
    label: impl Into<gpui::SharedString>,
    primary: Option<(gpui::Rgba, gpui::Rgba)>,
) -> Stateful<gpui::Div> {
    button_look_in(id, label, primary, crate::ledger::on())
}

/// `button_look` を、帳面かどうか（`ledger`）を渡して作る
fn button_look_in(
    id: impl Into<ElementId>,
    label: impl Into<gpui::SharedString>,
    primary: Option<(gpui::Rgba, gpui::Rgba)>,
    ledger: bool,
) -> Stateful<gpui::Div> {
    let block = crate::shape::current().head == crate::shape::Head::Cut;
    let id: ElementId = id.into();
    let key = id.to_string();
    div()
        .id(id)
        .flex_none()
        .flex()
        .items_center()
        .py(px(4.))
        .px(px(12.))
        .rounded(crate::shape::radius())
        .border_1()
        .cursor_pointer()
        // 帳面はずらした影（ledger.rs）。影を隠す地（ふつうのボタンの地）は、下の色の指定より先に塗る
        //   （後に塗ると、主のボタンの塗りを上書きして、白地に白い字になった。themes.css 367 行は影を足すだけ）
        .map(|d| crate::ledger::raised_when(d, ledger))
        .map(|d| {
            if let Some((fill, text)) = primary {
                let bright = theme::brighten(fill, 1.08);
                crate::motion::hover_fade(
                    d.border_color(fill).text_color(text),
                    key,
                    crate::motion::Fade::BgFrom {
                        rest: fill,
                        hover: bright,
                    },
                    move |s| s.border_color(bright),
                )
            } else if block {
                // 乗せたときの色は 0.09 秒かけて移す（設定「動き」。motion.css の button）
                let rest = crate::shape::blk();
                let hover = theme::mix(theme::accent(), rest, 18.0);
                crate::motion::hover_fade(
                    d.border_color(gpui::transparent_black()),
                    key,
                    crate::motion::Fade::BgFrom { rest, hover },
                    |s| s,
                )
            } else {
                crate::motion::hover_fade(
                    d.bg(theme::btn_bg()),
                    key,
                    crate::motion::Fade::Border {
                        rest: theme::border(),
                        hover: theme::accent(),
                    },
                    |s| s,
                )
            }
        })
        .child(label.into())
}

/// 選択の欄の値を、そのまま設定に入れる（render_select の `pick`）
fn set_choice(this: &mut JadeApp, key: &'static str, v: String, cx: &mut Context<JadeApp>) {
    this.set_pref(key, Some(Value::String(v)), cx)
}

/// 入力欄の形の箱（選択の欄・数の欄。style.css 26 行の input・select）。
/// ブロックは枠を消して面の地（shapes.css 441・445 行。ダイアログの選択の欄はボタンと同じ --blk）
fn field_box() -> gpui::Div {
    let block = crate::shape::current().head == crate::shape::Head::Cut;
    div()
        .flex()
        .items_center()
        .rounded(crate::shape::radius())
        .border_1()
        .map(|d| {
            if block {
                d.border_color(gpui::transparent_black())
                    .bg(crate::shape::blk())
            } else {
                d.border_color(theme::border()).bg(theme::input_bg())
            }
        })
}

/// チェックボックス（16px の角丸の枠。オンは強調色で塗り、強調色の上の文字の色でチェックの印。style.css 1093〜1101 行）
/// スライダーのつまみ（style.css 1089〜1095 行）: 強調色の丸に、地の色の 3px の縁と、その外に強調色の 1px の線。
/// `ring` はフォーカスの印（標準は強調色の 24% の 2px の帯、窓枠はすき間を空けた強調色の線。shapes.css 368 行）。
/// 帳面・ブロックは角のつまみ（--radius-dot が 0。shapes.css 699 行）で、印は 1px の線のまま（帳面の --focus-ring は
/// その線と重なり、ブロックの内側の帯はつまみの強調色に隠れる）。GPUI はぼかし 0 の影を描かないので、輪は重ねた箱で描く
fn slider_thumb(ring: bool) -> gpui::Div {
    let round = !(crate::shape::is_block() || crate::ledger::on());
    let layer = |out: f32, color: gpui::Rgba| {
        div()
            .absolute()
            .top(px(-out))
            .left(px(-out))
            .size(px(THUMB + 2. * out))
            .when(round, |d| d.rounded_full())
            .bg(color)
    };
    let rings: Vec<(f32, gpui::Rgba)> = match (ring, crate::shape::is_frame()) {
        (true, true) => vec![
            (4., theme::accent()),
            (3., theme::panel()),
            (1., theme::accent()),
        ],
        (true, false) if round => vec![
            (3., theme::tint(theme::accent(), 24.)),
            (1., theme::accent()),
        ],
        _ => vec![(1., theme::accent())],
    };
    div()
        .size(px(THUMB))
        .children(rings.into_iter().map(|(out, color)| layer(out, color)))
        .child(
            layer(0., theme::accent())
                .border(px(3.))
                .border_color(theme::panel()),
        )
}

pub(super) fn checkbox(on: bool) -> gpui::Div {
    div()
        .flex_none()
        .size(px(16.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(crate::shape::radius().min(px(4.)))
        .border(px(1.5))
        .map(|d| {
            if on {
                d.bg(theme::accent())
                    .border_color(theme::accent())
                    .text_color(theme::on_accent())
                    .child(icon(Icon::Check, 12.))
            } else {
                d.bg(theme::input_bg()).border_color(theme::muted())
            }
        })
}

/// ページの中の見出し（表の見出しの行）。上を大きく空け、下に外枠の線（style.css 1013 行）。
/// ブロックは、端を斜めに切った札（shapes.css 681 行）。`first` はページの最初の見出し（上を空けない）
fn section_head(text: &str, first: bool) -> gpui::Div {
    let size = crate::style::fs_sm() + px(0.5);
    let d = div()
        .mt(px(if first { 2. } else { 28. }))
        // E2E テストのときだけ、見出しの名前で枠を覚える（tools/e2e/cases/settings.test.mjs）
        .when_some(super::e2e::target(|| format!("head:{text}")), |d, t| {
            d.relative().child(t)
        });
    if crate::shape::current().head == crate::shape::Head::Cut {
        return d.flex().child(cut_tag(
            text,
            crate::shape::tag(),
            size,
            1.8,
            FontWeight::SEMIBOLD,
        ));
    }
    // 帳面は線の代わりに点の帯（themes.css 574〜578 行）
    if crate::ledger::on() {
        return crate::ledger::band_under(
            d.text_size(size)
                .font_weight(FontWeight::SEMIBOLD)
                .child(text.to_owned()),
            12.,
            0.,
        );
    }
    d.pb(px(5.))
        .border_b_1()
        .border_color(theme::border())
        .text_size(size)
        .font_weight(FontWeight::SEMIBOLD)
        .child(text.to_owned())
}

/// 端を斜めに切った札（ブロックの見出し・ダイアログの題）。`size` は文字の大きさ、`lh` は行の高さの倍率。
/// `weight` は札の元の字の太さ（shapes.css 661・681 行は太さを変えない。ダイアログの題は style.css 890 行の
/// --weight-title、設定の節の見出しは 1003 行の 600）
pub(super) fn cut_tag(
    text: &str,
    fill: gpui::Rgba,
    size: Pixels,
    lh: f32,
    weight: FontWeight,
) -> gpui::Div {
    div()
        .flex()
        .text_size(size)
        .line_height(relative(lh))
        // 高さを決めておく（斜めの切り口 shape::cut_end は親の高さいっぱいに描くので、高さが決まっていないと 0 になり、
        //   右端が四角に見えていた。shapes.css 451 行の題の札は、右端を斜めに切る）
        .h(size * lh)
        .child(
            div()
                .pl(px(10.))
                .pr(px(6.))
                .bg(fill)
                .text_color(theme::text_strong())
                .font_weight(weight)
                .child(text.to_owned()),
        )
        // 切り口は本体に 1px 重ねる（札の幅が画素の途中で終わると、本体の右の縁と切り口の左の縁がそれぞれぼけ、
        //   継ぎ目に地の色の縦線が透けた）
        .child(
            div()
                .ml(px(-1.))
                .h_full()
                .child(crate::shape::cut_end(fill)),
        )
}

/// 項目の行（表の 1 行。左から 名前の列・操作の列・説明の列。style.css 1017〜1024 行）。
/// 行と列は薄い線（--line-soft）で区切る。説明の無い行も、空の説明の列を描いて線をそろえる。
/// ブロックは線を引かず、`even` の行を薄く塗る（shapes.css 682〜685 行）
fn pref_row(label: &str, field: AnyElement, hint: &str, even: bool) -> AnyElement {
    pref_row_tip(label, "", field, hint, even)
}

/// 項目の行に、項目名の横の ⓘ（マウスを乗せると `tip` を出す。Electron 版の .pref-tip。style.css 1066 行）を付けたもの
fn pref_row_tip(label: &str, tip: &str, field: AnyElement, hint: &str, even: bool) -> AnyElement {
    pref_row_in(label, tip, field, Some(hint), even)
}

/// 右の説明の列を空けない項目の行（配色の行。Electron 版 style.css 1012〜1015 行の .md-scheme-row は説明の列を作らない）
fn pref_row_wide(label: &str, field: AnyElement, even: bool) -> AnyElement {
    pref_row_in(label, "", field, None, even)
}

/// 項目の行。`hint` が None なら、右の説明の列を作らず、欄を右端まで伸ばす
fn pref_row_in(
    label: &str,
    tip: &str,
    field: AnyElement,
    hint: Option<&str>,
    even: bool,
) -> AnyElement {
    let block = crate::shape::current().head == crate::shape::Head::Cut;
    let soft = theme::line_soft();
    div()
        .flex()
        .gap(px(12.))
        .min_h(px(40.))
        .py(px(5.))
        .map(|d| {
            if block {
                d.when(even, |d| d.bg(theme::tint(theme::text(), 4.0)))
            } else {
                d.border_b_1().border_color(soft)
            }
        })
        .child(
            div()
                .w(px(150.))
                .flex_none()
                .flex()
                .items_center()
                .pr(px(8.))
                .when(!block, |d| d.border_r_1().border_color(soft))
                .text_size(crate::style::fs_sm())
                // E2E テストのときだけ、項目名の欄を「label:項目名」で覚える（空の項目名も label: で覚える）
                .when_some(super::e2e::target(|| format!("label:{label}")), |d, t| {
                    d.relative().child(t)
                })
                // 項目名は欄の幅（150px）で折り返す。ⓘ の付く行は横に並べるので、名前の側を縮められるようにしないと、
                //   長い名前（英語の「When closing the window」など）が ⓘ を右の欄へ押し出した（tools/e2e/cases/i18n-en.test.mjs）
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .child(div().min_w(px(0.)).child(label.to_owned()))
                        .when(!tip.is_empty(), |d| {
                            let tip = tip.to_owned();
                            d.flex().items_center().child(
                                div()
                                    .id(gpui::ElementId::Name(format!("tip-{label}").into()))
                                    .flex_none()
                                    .ml(px(5.))
                                    .flex()
                                    .text_color(theme::muted())
                                    .opacity(0.7)
                                    .hover(|s| s.opacity(1.).text_color(theme::accent_text()))
                                    .tooltip(crate::tooltip::tip(tip))
                                    .child(icon(Icon::Info, 13.)),
                            )
                        }),
                ),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .flex()
                .items_center()
                .child(field),
        )
        .when_some(hint, |d, hint| {
            d.child(
                div()
                    .w(relative(0.32))
                    .flex_none()
                    .flex()
                    .items_center()
                    .py(px(2.))
                    .pl(px(12.))
                    .when(!block, |d| d.border_l_1().border_color(soft))
                    .text_size(crate::style::fs_xs())
                    .line_height(relative(1.5))
                    .text_color(theme::muted())
                    // 文は列の幅で折り返す（flex の子のままだと 1 行のまま列からはみ出す）
                    .child(div().flex_1().min_w(px(0.)).child(hint.to_owned()))
                    // E2E テストのときだけ、説明の列を「hint:説明」で覚える（説明のある行だけ）
                    .when_some(
                        super::e2e::target(|| format!("hint:{hint}")).filter(|_| !hint.is_empty()),
                        |d, t| d.relative().child(t),
                    ),
            )
        })
        .into_any_element()
}

/// 色（0xRRGGBBAA）が明るいか（Electron 版の prefs.js の isLightColor。テーマの表の「明暗」は本文の地の色で決める）
fn is_light(c: u32) -> bool {
    let [r, g, b, _] = c.to_be_bytes().map(f32::from);
    0.2126 * r + 0.7152 * g + 0.0722 * b > 128.0
}

/// ページの箱の上のキーで移る先（← → は隣、端から先は反対の端。Home End は端。ほかのキーは None）
fn next_page(page: Page, key: &str) -> Option<Page> {
    let all = Page::ALL;
    let at = all.iter().position(|p| *p == page)?;
    let n = all.len();
    let to = match key {
        "left" => (at + n - 1) % n,
        "right" => (at + 1) % n,
        "home" => 0,
        "end" => n - 1,
        _ => return None,
    };
    Some(all[to])
}

/// 右端の列のボタン（戻す・削除・やめる）: 同じ幅 4.5em で中央寄せにし、縦にそろえる（style.css 1123 行）
fn right_column(b: Stateful<gpui::Div>) -> Stateful<gpui::Div> {
    b.w(crate::style::fs_ui() * 4.5).px_0().justify_center()
}

/// 欄の下に添える 1 行（配色を変えたときの文・読みにくい色の注意。style.css 1124・1128 行）
fn field_note(text: impl Into<gpui::SharedString>, color: gpui::Rgba) -> gpui::Div {
    div()
        .text_size(crate::style::fs_xs())
        .text_color(color)
        .child(text.into())
}

/// 押せるときだけ押せるボタン（押せないときは薄くし、押しても何もしない）
fn act_button(
    id: impl Into<ElementId>,
    label: impl Into<gpui::SharedString>,
    enabled: bool,
) -> Stateful<gpui::Div> {
    let b = button(id, label);
    if enabled {
        b
    } else {
        // 呼び出し側が on_click を付けても届かないよう、押した場所で止める
        b.opacity(0.45).cursor_default().occlude()
    }
}

/// 選択欄の幅の上限（style.css 1046 行の .set-row > select の max-width）
const SELECT_MAX_W: f32 = 300.;

/// 書式の色の見本の文字の大きさ（style.css 1117・1119 行。見出しだけ 15px）。None なら設定画面の文字のまま
fn md_sample_size(key: &str) -> Option<f32> {
    Some(if key == "heading" { 15. } else { 14. })
}

/// 書式の色の見本（本文と同じ書き方の短い文を、その色で。Electron 版の MD_COLORS の sample）
fn md_sample(key: &str, color: gpui::Rgba) -> gpui::Div {
    let d = theme::doc_font(div())
        .text_color(color)
        .when_some(md_sample_size(key), |d, size| d.text_size(px(size)));
    match key {
        // 記号（## と **）だけを選んだ色にし、ほかは本文の色（mdcolors.js 10 行の sample の .tok-mark・style.css 1117 行の
        //   .md-color-sample の color: var(--text)）
        "mark" => {
            let text = tr("## 見出し・**太字**");
            let mark = gpui::HighlightStyle {
                color: Some(color.into()),
                ..Default::default()
            };
            let mut marks: Vec<_> = ["## ", "**"]
                .into_iter()
                .flat_map(|m| text.match_indices(m))
                .map(|(i, m)| (i..i + m.len(), mark))
                .collect();
            // 飾りは前から順に渡す（StyledText の決まり）
            marks.sort_by_key(|(r, _)| r.start);
            d.text_color(theme::text())
                .child(gpui::StyledText::new(text).with_highlights(marks))
        }
        "heading" => d.font_weight(FontWeight::BOLD).child(tr("見出しの文字")),
        "strong" => d.font_weight(FontWeight::BOLD).child(tr("太字の文字")),
        "em" => d.italic().child(tr("斜体の文字")),
        "strike" => d.line_through().child(tr("取り消した文字")),
        // 本文のインラインコードと同じ地・等幅・.88em（style.css 595 行の .cm-inline-code。地は半透明の --code-inline-veil で、ブロックの縞の行の上でも見える。D26）
        "code" => d.flex().child(
            div()
                .font_mono()
                .text_size(px(14. * 0.88))
                .px(px(4.))
                .py(px(1.))
                .rounded(crate::shape::radius())
                .bg(theme::code_veil())
                .child("SELECT id"),
        ),
        "link" => d.underline().child(tr("リンクの文字・メモへのリンク")),
        "quote" => theme::doc_font(div())
            .text_size(px(14.))
            .pl(px(8.))
            .border_l(px(3.))
            .border_color(color)
            .child(tr("引用の文")),
        // 色を付けるのは箇条書きの記号とタグの札だけで、項目の字は本文の色（mdcolors.js 18 行の sample。
        //   記号は style.css 659 行の .cm-list-bullet、札は 316 行の .cm-tag の地と角丸。D26）
        _ => d
            .flex()
            .items_center()
            .text_color(theme::text())
            .child(div().text_color(color).child("•"))
            .child(tr("リストの項目 "))
            .child(
                div()
                    .px(px(14. * 0.45))
                    .rounded(crate::shape::radius_chip())
                    .bg(theme::tint(theme::accent(), 12.))
                    .text_color(color)
                    .child(tr("#タグ")),
            ),
    }
}

/// これより小さいと、地色の上で読みにくい（Electron 版の mdcolors.js の MIN_CONTRAST）
const MIN_CONTRAST: f32 = 3.0;

/// 色（0xRRGGBBAA）を地色（0xRRGGBB）に重ねた色（0xRRGGBB）
fn over_bg(c: u32, bg: u32) -> u32 {
    let [r, g, b, a] = c.to_be_bytes().map(f32::from);
    let [_, br, bgc, bb] = bg.to_be_bytes().map(f32::from);
    let a = a / 255.0;
    let mix = |v: f32, w: f32| (v * a + w * (1.0 - a)).round() as u32;
    (mix(r, br) << 16) | (mix(g, bgc) << 8) | mix(b, bb)
}

/// 2 色（0xRRGGBB）の明るさの比（WCAG のコントラスト比。1〜21。Electron 版の contrast）
fn contrast(a: u32, b: u32) -> f32 {
    let lum = |c: u32| {
        let [_, r, g, b] = c.to_be_bytes();
        let ch = |v: u8| {
            let v = f32::from(v) / 255.0;
            if v <= 0.03928 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * ch(r) + 0.7152 * ch(g) + 0.0722 * ch(b)
    };
    let (x, y) = (lum(a), lum(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// 押せない欄の薄さ（style.css 23 行の :disabled { opacity: .45 }）
const DISABLED_OPACITY: f32 = 0.45;

/// 滑り棒が効かない間か。「編集欄の幅いっぱいに使う」がオンの間は、本文の幅は使わないので、本文の幅の滑り棒を
/// 押せなくする（prefs.js 426 行の pref-page-width.disabled。数の欄は Electron 版と同じく打てるまま。R183）
fn slider_disabled(key: &str) -> bool {
    key == "pageWidth" && crate::prefs::bool_or("pageFit", true)
}

/// 選択欄の右端の下向きの矢印の大きさ（Electron 版は OS の select の矢印で、幅 約 10px）
const SELECT_ARROW: f32 = 12.;

/// 選択欄の右端の三角（style.css 1080〜1081 行: 5px 四方の斜めの塗りを 2 つ並べた、幅 10px・高さ 5px の下向きの塗りの三角）。
/// `b` の真ん中に置く頂点 3 つ（左上・右上・下）
fn arrow_points(b: gpui::Bounds<Pixels>) -> Vec<gpui::Point<Pixels>> {
    let c = b.center();
    vec![
        gpui::point(c.x - px(5.), c.y - px(2.5)),
        gpui::point(c.x + px(5.), c.y - px(2.5)),
        gpui::point(c.x, c.y + px(2.5)),
    ]
}

/// 選択欄の右端の三角（補助の文字の色）
fn select_arrow() -> impl IntoElement {
    let color = theme::muted();
    canvas(
        |_, _, _| (),
        move |bounds, _, window: &mut Window, _| {
            let mut b = gpui::PathBuilder::fill();
            b.add_polygon(&arrow_points(bounds), true);
            if let Ok(path) = b.build() {
                window.paint_path(path, color);
            }
        },
    )
    .size(px(SELECT_ARROW))
    .flex_none()
}

/// 選択欄の見た目（style.css 26・1074〜1078 行）: 入力欄の地と枠、選んでいる名前、右端に下向きの矢印。
/// `open` なら枠を強調色にする（選択肢を広げている間）。押す動きは呼ぶ側で付ける
/// 設定の画面の、Tab で移る所（名前 → フォーカス）。同じ名前には、描くたびに同じフォーカスを返す。
/// Tab の順は GPUI の tab stop の順（描いた順。Electron 版の DOM の順と同じ並びに描いている）
#[derive(Clone, Default)]
pub(super) struct TabStops(std::rc::Rc<TabStopsIn>);

#[derive(Default)]
pub(super) struct TabStopsIn {
    focus: std::cell::RefCell<HashMap<String, FocusHandle>>,
    /// 前の描画の枠（Tab で移った所を、本文の欄の見える所まで送るのに使う）
    bounds: std::cell::RefCell<HashMap<String, Bounds<Pixels>>>,
}

impl TabStops {
    /// 名前のフォーカス（無ければ、Tab で移る所として作る）
    fn get(&self, name: &str, cx: &App) -> FocusHandle {
        self.0
            .focus
            .borrow_mut()
            .entry(name.to_owned())
            .or_insert_with(|| cx.focus_handle().tab_stop(true))
            .clone()
    }

    /// ほかで作ったフォーカス（入力欄・スライダー）を、名前で覚える
    fn adopt(&self, name: &str, focus: &FocusHandle) {
        self.0
            .focus
            .borrow_mut()
            .insert(name.to_owned(), focus.clone());
    }

    /// フォーカスのある所の名前（E2E の状態の出口が読む）
    pub(super) fn focused(&self, window: &Window) -> Option<String> {
        self.0
            .focus
            .borrow()
            .iter()
            .find(|(_, f)| f.is_focused(window))
            .map(|(n, _)| n.clone())
    }

    /// 名前の所の、前の描画の枠
    fn bounds_of(&self, name: &str) -> Option<Bounds<Pixels>> {
        self.0.bounds.borrow().get(name).copied()
    }

    /// 置いた要素（relative にする）の枠を、名前で覚える部品。E2E テストのときは「tab:名前」でも覚える
    fn marks(&self, name: &str) -> Vec<AnyElement> {
        let inner = self.0.clone();
        let key = name.to_owned();
        let mark = canvas(
            move |b, _, _| {
                inner.bounds.borrow_mut().insert(key.clone(), b);
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full()
        .into_any_element();
        std::iter::once(mark)
            .chain(super::e2e::target(|| format!("tab:{name}")))
            .collect()
    }
}

/// ボタン（など押せる要素）を、名前の Tab で移る所にする
fn tab_btn(el: Stateful<gpui::Div>, b: &SettingsBox, name: &str, cx: &App) -> Stateful<gpui::Div> {
    let focus = b.tabs.get(name, cx);
    tabbed(el, &b.tabs, &focus, name, b.kb_focus)
}

/// 押せないことのあるボタン（act_button）。押せる間だけ Tab で移る所にする（Electron 版の disabled のボタンはフォーカスを受けない）
fn act_tab(
    b: &SettingsBox,
    cx: &App,
    name: &str,
    label: impl Into<gpui::SharedString>,
    enabled: bool,
) -> Stateful<gpui::Div> {
    let el = act_button(ElementId::Name(name.to_owned().into()), label, enabled);
    if enabled {
        tab_btn(el, b, name, cx)
    } else {
        el
    }
}

/// ページの箱の Tab の名前
fn page_tab(p: Page) -> String {
    format!("page:{}", p as usize)
}

/// 要素を Tab で移る所にする。キーで動かした後（kb）だけ、フォーカスの印（Electron 版の :focus-visible の
/// outline: 2px solid var(--accent)。style.css 1173 行）を、ぼかさない影で外側に描く。
/// E2E テストのときだけ、枠を「tab:名前」で覚える
fn tabbed(
    el: Stateful<gpui::Div>,
    tabs: &TabStops,
    focus: &FocusHandle,
    name: &str,
    kb: bool,
) -> Stateful<gpui::Div> {
    el.track_focus(focus)
        .relative()
        .children(tabs.marks(name))
        .when(kb, |d| {
            d.focus(|s| {
                s.shadow(vec![gpui::BoxShadow {
                    color: theme::accent().into(),
                    offset: gpui::point(px(0.), px(0.)),
                    blur_radius: px(0.),
                    spread_radius: px(2.),
                }])
            })
        })
}

/// 開いた一覧の高さの上限と、欄との間（style.css の select の一覧に合わせた高さ。間は gap_1 と同じ）
const SELECT_LIST_MAX_H: f32 = 200.;
const SELECT_GAP: f32 = 4.;

/// 選択欄ごとの、前の描画の欄の枠と窓の高さ（描くときに canvas が書き、次の描画で一覧の位置を決める）
/// 欄の枠と、そのときの窓の高さ
type FaceAt = (Bounds<Pixels>, Pixels);

#[derive(Clone, Default)]
struct SelectFaces(std::rc::Rc<std::cell::RefCell<HashMap<&'static str, FaceAt>>>);

impl SelectFaces {
    fn get(&self, key: &'static str) -> (Bounds<Pixels>, Pixels) {
        self.0.borrow().get(key).copied().unwrap_or_default()
    }

    /// 覚える。開いている一覧の欄が動いたら（スクロールなど）、描き直して一覧も付いていく
    fn set(
        &self,
        key: &'static str,
        bounds: Bounds<Pixels>,
        window_h: Pixels,
        window: &mut Window,
    ) {
        let old = self.0.borrow_mut().insert(key, (bounds, window_h));
        if old != Some((bounds, window_h)) {
            window.refresh();
        }
    }
}

fn select_face(
    id: &'static str,
    label: impl Into<SharedString>,
    open: bool,
) -> gpui::Stateful<gpui::Div> {
    field_box()
        .id(id)
        .when(open, |d| d.border_color(theme::accent()))
        .py(px(5.))
        .pl(px(10.))
        .pr(px(10.))
        .gap(px(8.))
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .truncate()
                .child(crate::ellipsis::ellipsis(label.into())),
        )
        .child(select_arrow())
}

impl SettingsBox {
    /// E2E テストの状態の書き出し（app/e2e）に渡す、開いている頁の名前
    pub(super) fn e2e_page(&self) -> &'static str {
        self.page.label()
    }

    /// E2E テストの命令（app/e2e/areas/viewer.rs）が文字を入れる、項目 `key` の入力欄
    pub(super) fn e2e_input(&self, key: &str) -> Option<Entity<TextInput>> {
        self.inputs
            .iter()
            .find(|(k, _)| *k == key)
            .and_then(|(_, i)| i.first().cloned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 選択欄の矢印は、線の「⌄」ではなく、Electron 版と同じ幅 10px・高さ 5px の塗りの三角
    /// 帳面でも、主のボタンは主の塗りのまま（ずらした影を付けるときに、ふつうのボタンの地で塗りつぶさない。
    /// 塗りつぶすと、白地に白い字で「この版に戻す」が見えなかった。themes.css 367 行は影を足すだけ）
    #[test]
    fn ledger_primary_button_keeps_its_fill() {
        let fill = gpui::rgba(0x00794cff);
        let mut b = button_look_in(
            "t",
            "この版に戻す",
            Some((fill, gpui::rgba(0xffffffff))),
            true,
        );
        assert_eq!(b.style().background, Some(gpui::Fill::from(fill)));
    }

    #[test]
    fn select_arrow_is_a_10_by_5_triangle() {
        let b = gpui::Bounds::new(gpui::point(px(100.), px(50.)), gpui::size(px(12.), px(12.)));
        assert_eq!(
            arrow_points(b),
            vec![
                gpui::point(px(101.), px(53.5)),
                gpui::point(px(111.), px(53.5)),
                gpui::point(px(106.), px(58.5)),
            ]
        );
    }

    /// Electron 版の設定: 選択欄は 300px まで、書式の色の見本は本文の字体で 14px（見出しは 15px）
    #[test]
    fn select_width_and_md_sample_size_follow_electron() {
        assert_eq!(SELECT_MAX_W, 300.);
        assert_eq!(md_sample_size("strong"), Some(14.));
        assert_eq!(md_sample_size("heading"), Some(15.));
    }

    #[test]
    fn page_keys_wrap_like_electron() {
        assert_eq!(next_page(Page::Look, "right"), Some(Page::Editor));
        assert_eq!(next_page(Page::Look, "left"), Some(Page::Info));
        assert_eq!(next_page(Page::Info, "right"), Some(Page::Look));
        assert_eq!(next_page(Page::Memo, "home"), Some(Page::Look));
        assert_eq!(next_page(Page::Memo, "end"), Some(Page::Info));
        assert_eq!(next_page(Page::Memo, "up"), None);
    }

    #[test]
    fn contrast_and_blend() {
        assert!((contrast(0x000000, 0xffffff) - 21.0).abs() < 0.01);
        assert!((contrast(0x777777, 0x777777) - 1.0).abs() < 0.01);
        // 白の地に、半分だけ透けた黒
        assert_eq!(over_bg(0x0000_0080, 0xffffff), 0x7f7f7f);
        assert_eq!(over_bg(0x1234_56ff, 0xffffff), 0x123456);
    }

    /// テーマの表の「明暗」は Electron 版と同じく本文の地の色で決まる
    #[test]
    fn theme_tone_follows_main_color() {
        let tone = |key: &str| {
            let t = THEMES.iter().find(|t| t.key == key).expect("テーマがある");
            is_light(t.swatch[1])
        };
        assert!(tone("light"));
        assert!(tone("ledger"));
        assert!(!tone("dark"));
        assert!(!tone("solarized-osaka"));
    }
}

/// 選んでいた値が選択肢に無い（フォルダを消したなど）ときも、そのまま見せる（Electron 版 prefs.js 224〜225 行と同じ）
fn with_missing_value(mut choices: Vec<(String, String)>, value: &str) -> Vec<(String, String)> {
    if !choices.iter().any(|(v, _)| v == value) {
        choices.push((
            value.to_owned(),
            tf!("{value}（見つかりません）", value = value),
        ));
    }
    choices
}

#[cfg(test)]
mod select_tests {
    use super::*;

    /// 一覧の末尾にも足す（開いた一覧の中で、今の値に印が付く）
    #[test]
    fn missing_value_is_listed_last() {
        let choices = vec![("A".to_owned(), "A".to_owned())];
        assert_eq!(
            with_missing_value(choices.clone(), "消したフォルダ"),
            vec![
                ("A".to_owned(), "A".to_owned()),
                (
                    "消したフォルダ".to_owned(),
                    "消したフォルダ（見つかりません）".to_owned()
                ),
            ]
        );
        assert_eq!(with_missing_value(choices.clone(), "A"), choices);
    }
}
