//! E2E（tools/e2e）のための口。Electron 版の test/e2e/lib.js の setDoc・select にあたる。
//! 位置は UTF-16 の数（CodeMirror と同じ。Electron 版のケースの数をそのまま使えるように）。
//! アプリの E2E の命令（app/e2e/areas/core.rs）からだけ呼ぶ。

use super::*;

impl Editor {
    /// 本文を丸ごと置き換え、カーソルを `pos`（UTF-16。無ければ末尾）に置く。
    /// 閲覧専用でも置き換える（CodeMirror の dispatch は readOnly を見ない）。Ctrl+Z で戻せ、未保存になる
    pub fn e2e_set_doc(&mut self, text: &str, pos: Option<usize>, cx: &mut Context<Self>) {
        let before = self.cursors();
        let all = 0..self.buffer.len();
        let splice =
            match self
                .buffer
                .replace(all, text, before, Selection::caret(0), EditKind::Other)
            {
                Ok(s) => s,
                Err(bad) => return self.reject_edit("e2e_load", bad, cx),
            };
        let at = pos.map_or(self.buffer.len(), |p| self.buffer.offset_from_utf16(p));
        self.selection = Selection::caret(at);
        self.extra.clear();
        self.after_edit(splice, cx);
    }

    /// 本文を、ほかのアプリが書き換えたファイルを読み直したのと同じ道（apply_disk）で入れ替え、カーソルを先頭に置く。
    /// 元に戻すの履歴は空になり、保存済みになる。無作為の操作のテスト（tools/e2e/cases/random-editor）が、
    /// 並びごとに最初の本文から始め、Ctrl+Z を押し切ったときにその本文で止まるようにするために使う。
    /// 編集欄の状態は、タブを開き直したのと同じにする（Electron 版の突き合わせの側は setState で作り直す。
    /// tools/cm-parity/host.mjs の load）。前と同じ本文でも、行を全部組み直して測った高さとスクロールを捨て、畳みを開いたときの形に
    /// 戻し、上下の移動の横の位置と選択の履歴を忘れる。前は同じ本文なら何も作り直さず、前のケースの「すべて畳む」の後で
    /// PageUp の行き先が変わり、突き合わせの短い表の件数が回すたびに入れ替わった（2026-12-13。E2E load-doc-fresh）
    pub fn e2e_load_doc(&mut self, text: &str, cx: &mut Context<Self>) {
        let raw = self.raw_frontmatter.clone();
        let updated = self.base_updated_ms.unwrap_or(0.0);
        self.apply_disk(text, raw, updated, cx);
        // 今と同じ中身のときは apply_disk が置き換えないので、ここで履歴を消し、行を全部組み直す
        self.buffer.reset(text);
        self.relayout(buffer::LineSplice {
            old: 0..self.lines.len(),
            new_count: self.buffer.line_count(),
        });
        self.list_state.reset(self.lines.len() + 1);
        self.folds = fold::initial_folds(&self.lines);
        self.selection = Selection::caret(0);
        self.extra.clear();
        self.goal_x = None;
        self.goal_col = None;
        self.selection_history = Default::default();
        self.auto_closers = Default::default();
        self.hscroll.set(0.);
        self.widest.set(Default::default());
        self.reveal_caret();
        cx.notify();
    }

    /// `from`〜`to`（UTF-16）を選ぶ（`to` がカーソルの側）
    pub fn e2e_select(&mut self, from: usize, to: usize, cx: &mut Context<Self>) {
        // クリックでカーソルを置いたのと同じく、補完を閉じる（move_to と同じ）
        self.completion = None;
        self.selection = Selection {
            anchor: self.buffer.offset_from_utf16(from),
            head: self.buffer.offset_from_utf16(to),
        };
        self.extra.clear();
        self.reveal_caret();
        cx.notify();
    }

    /// 本文のバイトの位置 `from..to` を `text` に置き換える口（edit_with）へ、範囲をそのまま流す（成り立たない範囲も確かめずに渡す。
    /// tools/e2e/cases/buffer-guard が、守り（reject_edit）の後を確かめるのに使う）
    pub fn e2e_bad_edit(&mut self, from: usize, to: usize, text: &str, cx: &mut Context<Self>) {
        let after = self.selection;
        self.edit_with(from..to, text, after, EditKind::Other, cx);
    }

    /// 次の置き換え（1 か所でも、まとめてでも）の範囲を、本文の外に向ける。守り（Buffer::replace・replace_many の Err と
    /// reject_edit）を、置換・補完・足したカーソル・行の移動のふつうの操作の道で働かせて、断られた後を確かめるための口
    /// （tools/e2e/cases/buffer-guard）
    pub fn e2e_spoil_next_edit(&mut self) {
        self.e2e_spoil_next = true;
    }

    /// 口が立っていれば、置き換えの終わりを本文の外にして（守りが断る範囲）、口を下ろす
    pub(super) fn e2e_spoil(&mut self, range: Range<usize>) -> Range<usize> {
        if std::mem::take(&mut self.e2e_spoil_next) {
            range.start..self.buffer.len() + 1
        } else {
            range
        }
    }

    /// 今の選択（UTF-16 の [anchor, head]）
    pub fn e2e_selection(&self) -> [usize; 2] {
        [
            self.buffer.utf16_of(self.selection.anchor),
            self.buffer.utf16_of(self.selection.head),
        ]
    }

    /// 画像の幅のつまみを運んでいる途中か
    pub fn e2e_image_drag(&self) -> bool {
        self.image_ui.drag.is_some()
    }
}

// ---- 共有モード・閲覧専用・よその書き方のケース（tools/e2e/cases の share・lock・foreign）が使う口 ----

impl Editor {
    /// 前の描画で文字として描いた行の、行の番号と描いた文字（Electron 版の .cm-line の textContent。
    /// 隠した記号は含まず、伏せ字は伏せた字のまま）。表の見た目の行・画像だけの行は含まない
    pub fn e2e_drawn_lines(&self) -> Vec<(usize, String)> {
        let layouts = self.layouts.borrow();
        let mut out: Vec<(usize, String)> = layouts
            .iter()
            .map(|(&ix, l)| {
                let text = match &l.pieces {
                    Some((segs, _)) => segs.iter().map(|(t, _)| t.text()).collect(),
                    None => l.layout.text(),
                };
                (ix, text)
            })
            .collect();
        out.sort_by_key(|(ix, _)| *ix);
        out
    }

    /// 本文の from〜to（UTF-16。同じ行の中）の、前の描画での枠 [x, y, w, h]（窓の論理ピクセル）。
    /// 行が文字として描かれていなければ None
    pub fn e2e_range_bounds(&self, from: usize, to: usize) -> Option<[f32; 4]> {
        let a = self.caret_bounds(self.buffer.offset_from_utf16(from))?;
        let b = self.caret_bounds(self.buffer.offset_from_utf16(to))?;
        let (x, y) = (f32::from(a.origin.x), f32::from(a.origin.y));
        Some([x, y, f32::from(b.origin.x) - x, f32::from(a.size.height)])
    }

    /// 本文のうち、前の描画で畳まずに出した行（Electron 版の contentDOM.textContent にあたる。行は改行でつなぐ）
    pub fn e2e_shown_text(&self) -> String {
        (0..self.buffer.line_count())
            .filter(|&l| !self.hidden.get(l).copied().unwrap_or(false))
            .map(|l| &self.buffer.text()[self.buffer.line_range(l)])
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// 入力補完の一覧の候補の名前（出ていなければ None。Electron 版の .cm-tooltip-autocomplete の候補）
    pub fn e2e_completion(&self) -> Option<Vec<String>> {
        let c = self
            .completion
            .as_ref()
            .filter(|_| self.completion_live())?;
        Some(
            c.items
                .iter()
                .filter_map(|&idx| match c.kind {
                    CompletionKind::Link => self.link_names.get(idx).map(|n| n.title.clone()),
                    CompletionKind::Heading => c.headings.get(idx).cloned(),
                    CompletionKind::Tag => self.tag_names.get(idx).map(|(t, _)| format!("#{t}")),
                    CompletionKind::Slash => slash::COMMANDS
                        .get(idx)
                        .map(|s| crate::i18n::tr(s.label).to_owned()),
                })
                .collect(),
        )
    }

    /// メモ内の検索の欄の文字（開いていなければ None。Electron 版の #find-input の value）
    pub fn e2e_find_text(&self, cx: &App) -> Option<String> {
        Some(self.find.as_ref()?.input.read(cx).text().to_owned())
    }

    /// 本文に [[ ]] リンクとして描く所の数（Electron 版の .cm-wikilink の数）。画像だけの行（![[名前]] も）は
    /// 画像として描く（render.rs の render_line）ので数えない
    pub fn e2e_wiki_links(&self) -> usize {
        self.lines
            .iter()
            .filter(|l| crate::image::image_line(&l.text).is_none())
            .flat_map(|l| &l.spans)
            .filter(|s| matches!(s.kind, crate::doc::SpanKind::Wiki(_)))
            .count()
    }
}

// ---------- ここから editing・shortcuts・selection の書き起こし（tools/e2e/cases/editing.test.mjs ほか）が足したもの ----------

thread_local! {
    /// 前の描画で描いた、表示中の表のセルの枠（(本文の行の番号, 列) → 枠）。E2E のときだけ覚える
    static CELLS: RefCell<HashMap<(usize, usize), Bounds<Pixels>>> = RefCell::default();
}

/// 編集欄を描き直す前に、前の描画のセルの枠を忘れる（記号の表示に戻した表のセルを残さない）
pub(super) fn e2e_frame_start() {
    if crate::app::e2e::enabled() {
        CELLS.with(|c| c.borrow_mut().clear());
    }
}

/// E2E のときだけ、表示中の表のセル（本文の `line` 行目の `col` 列）の枠を覚える部品（親は relative にする）
pub(super) fn e2e_cell_probe(line: usize, col: usize) -> Option<gpui::AnyElement> {
    if !crate::app::e2e::enabled() {
        return None;
    }
    Some(
        gpui::canvas(
            move |b, _, _| CELLS.with(|c| c.borrow_mut().insert((line, col), b)),
            |_, _, _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .into_any_element(),
    )
}

fn e2e_rect(b: Bounds<Pixels>) -> [f32; 4] {
    [b.origin.x, b.origin.y, b.size.width, b.size.height].map(f32::from)
}

impl Editor {
    /// E2E が見る、編集欄の中の状態（app/e2e/areas/editing.rs が状態の `editing` に出す）。
    ///   `lines`: 前の描画で文字を並べた行 [{ ix: 行の番号, text: 画面に出した文字（隠した記号を除く）, rect }]（行の番号の順）
    ///   `kinds`: 行の種類（doc::LineKind の名前）。`hidden`: 畳んで隠した行の番号。`folds`: 畳んだ見出しの行の番号
    ///   `completion`: 出している補完の候補の名前（出していなければ null）と選んでいる候補
    ///   `selections`: すべての選択（UTF-16 の [anchor, head]。先頭が主の選択）。`zoom`: 本文の倍率
    ///   `cell`: 表示中の表で編集しているセル { line: 見出しの行, row: 見出しを 0 とした行, col, focused }
    ///   `cells`: 表示中の表のセルの枠 { "行:列": rect }。`find`: 文書内検索の欄 { query, count, current, replace }
    pub fn e2e_view(&self, window: &Window, cx: &App) -> serde_json::Value {
        use serde_json::json;
        let mut drawn: Vec<(usize, serde_json::Value)> = self
            .layouts
            .borrow()
            .iter()
            .filter(|(ix, _)| **ix < self.lines.len())
            .map(|(ix, l)| {
                let text = match &l.pieces {
                    Some((segs, _)) => segs.iter().map(|(t, _)| t.text()).collect::<String>(),
                    None => l.layout.text(),
                };
                (
                    *ix,
                    json!({ "ix": ix, "text": text, "rect": e2e_rect(l.layout.bounds()) }),
                )
            })
            .collect();
        drawn.sort_by_key(|(ix, _)| *ix);
        let kinds: Vec<String> = self
            .lines
            .iter()
            .map(|l| {
                let k = format!("{:?}", l.kind);
                k.split(['(', ' ', '{']).next().unwrap_or("").to_owned()
            })
            .collect();
        let hidden: Vec<usize> = self
            .hidden
            .iter()
            .enumerate()
            .filter_map(|(i, h)| h.then_some(i))
            .collect();
        // 成り立たなくなった補完は、描かずに閉じるので、出していないことにする（assist.rs の completion_live）
        let completion = self.completion.as_ref().filter(|_| self.completion_live()).map(
            |c| json!({ "items": self.e2e_completion().unwrap_or_default(), "cursor": c.cursor }),
        );
        let selections: Vec<[usize; 2]> = std::iter::once(&self.selection)
            .chain(&self.extra)
            .map(|s| [self.buffer.utf16_of(s.anchor), self.buffer.utf16_of(s.head)])
            .collect();
        let cell = self.cell_edit.as_ref().map(|c| {
            json!({
                "line": c.start,
                "row": c.row,
                "col": c.col,
                "focused": c.input.focus_handle(cx).is_focused(window),
            })
        });
        let cells: serde_json::Map<String, serde_json::Value> = CELLS.with(|c| {
            c.borrow()
                .iter()
                .map(|((l, col), b)| (format!("{l}:{col}"), json!(e2e_rect(*b))))
                .collect()
        });
        let find = self.find.as_ref().map(|f| {
            json!({
                "query": f.query,
                "count": f.matches.len(),
                "current": f.current,
                "replace": f.replace.is_some(),
                "focused": f.input.focus_handle(cx).is_focused(window),
                "replace_focused": f.replace.as_ref().is_some_and(|(r, _)| r.focus_handle(cx).is_focused(window)),
            })
        });
        let scroll_top = self.list_state.logical_scroll_top();
        let vp = self.list_state.viewport_bounds();
        let viewport_y = [f32::from(vp.top()), f32::from(vp.bottom())];
        json!({
            "lines": drawn.into_iter().map(|(_, v)| v).collect::<Vec<_>>(),
            "kinds": kinds,
            "hidden": hidden,
            "folds": self.folds,
            "completion": completion,
            "selections": selections,
            "zoom": self.zoom,
            // 長い行を折り返すか（設定と、読むだけの面・書き留め窓。Editor::wraps）
            "wrap": self.wraps(),
            // 折り返さないときの本文の横のスクロール（ずらす量と、描いたときの見える所の左の端・幅。論理ピクセル）
            "hscroll": {
                "px": self.hscroll.get(),
                "left": self.body_paint.get().left,
                "width": self.body_paint.get().width,
                // 覚えている一番広い行の尻の x（本文の座標）と、その行の番号（render/hscroll.rs の Widest）
                "widest": [self.widest.get().width, self.widest.get().line],
            },
            "cell": cell,
            "cells": cells,
            "find": find,
            // 本文の右クリックのメニューの上の段の項目（出していなければ null。押すのは #ctx-item-0-番号）
            "menu": self.e2e_context_menu(),
            // スクロールの位置: 一番上に見えている行の番号と、その行の上端から見えている所までの量（論理ピクセル）
            "scroll": [scroll_top.item_ix, f32::from(scroll_top.offset_in_item)],
            // スクロールの位置を、本文の頭からの論理ピクセルで（測った行の高さの和。ドラッグの自動スクロールの量を確かめる）
            "scroll_px": -f32::from(self.list_state.scroll_px_offset_for_scrollbar().y),
            // 本文の一覧の見える所の上端・下端（窓の中の論理ピクセル。カーソルを見せる送り方を確かめる）
            "viewport_y": viewport_y,
        })
    }

    /// 本文の位置（UTF-16）にカーソルを描く所（ウィンドウの中の論理ピクセル [x, 上, 高さ]）。その行を描いていなければ None
    pub fn e2e_point(&self, pos: usize) -> Option<[f32; 3]> {
        let b = self.caret_bounds(self.buffer.offset_from_utf16(pos))?;
        Some([b.origin.x, b.origin.y, b.size.height].map(f32::from))
    }

    /// いくつもの範囲を選ぶ（UTF-16 の [anchor, head]。先頭が主の選択。Electron 版の EditorSelection.create）
    pub fn e2e_select_ranges(&mut self, ranges: &[[usize; 2]], cx: &mut Context<Self>) {
        let mut sels = ranges.iter().map(|[a, h]| Selection {
            anchor: self.buffer.offset_from_utf16(*a),
            head: self.buffer.offset_from_utf16(*h),
        });
        let Some(main) = sels.next() else { return };
        self.selection = main;
        self.extra = sels.collect();
        self.reveal_caret();
        cx.notify();
    }

    /// 書式の一覧（右クリック・書式ツールバー・/ コマンドと同じもの）の項目を、名前で実行する（Electron 版の format.js の COMMANDS の run）。
    /// 名前は書式ツールバーの名前（「区切り線」「装飾を解除」など。キーの添え書きの前まで）。見つからなければ false
    pub fn e2e_run_format(
        &mut self,
        label: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        // 名前とキーの間は、日本語は全角の空白、英語は半角の空白 2 つ。英語の画面の E2E は英語の名前で指す
        let name = |s: &str| {
            let s = s.split('\u{3000}').next().unwrap_or("");
            s.split("  ").next().unwrap_or("").to_owned()
        };
        let found = format_bar::INLINE
            .iter()
            .map(|(_, l, _, a)| (*l, *a))
            .chain(
                [format_bar::BarMenu::Block, format_bar::BarMenu::Insert]
                    .into_iter()
                    .flat_map(format_bar::menu_items)
                    .map(|(_, l, a)| (*l, *a)),
            )
            .find(|(l, _)| name(l) == label || name(crate::i18n::tr(l)) == label);
        match found {
            Some((_, action)) => {
                self.run_bar(action, window, cx);
                true
            }
            None => false,
        }
    }

    /// 表示中の表の右クリックのメニュー（table_ops.rs）が出ていれば、項目の名前（区切りは「-」。i 番目の項目の id は `table-menu-{i}`）
    pub fn e2e_table_menu(&self) -> Option<Vec<String>> {
        self.table_menu?;
        Some(
            table_ops::table_menu_items()
                .iter()
                .map(|i| {
                    i.map_or("-".to_owned(), |(label, _)| {
                        crate::i18n::tr(label).to_owned()
                    })
                })
                .collect(),
        )
    }
}

// ---------- tagrename のケースが使う口（app/e2e/areas/tagrename.rs） ----------

impl Editor {
    /// 出ている右クリックのメニュー（Electron 版の #ctxmenu）の、上の段の項目の名前（出ていなければ None）
    pub fn e2e_context_menu(&self) -> Option<Vec<String>> {
        Some(self.context_menu.as_ref()?.e2e_labels())
    }
}
