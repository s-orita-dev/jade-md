//! 文字の編集・カーソルの移動・キーの操作・保存

use super::*;
use crate::i18n::tr;

/// ↑↓ が見える所の外の隣の行を描くために、その場で描いたとき（vertical）の行の配置。見える所の上の端の行の上の余白
/// （表の行・コードの行・見出し）が 5px の余白より広いと、隣の行は見える所の外で描かれない。押すたびにその場で描くと、
/// 表・コードの混じるメモで ↑ を押し続けたときの 8 割がその場の描きになった（1 回 1.5ms → 3.0ms。レビュー。2026-12-06）。
/// その場の描きは見える所の高さの半分ほど先まで描くので、続けて押す ↑↓ はこの配置で隣の行を引く
pub(super) struct Aside {
    /// 取っておいた時の、配置を変えるものの印。今と違えば使わない
    key: AsideKey,
    /// 描いた行の番号と配置（位置は取っておいた時の画面の座標）
    lines: HashMap<usize, LineLayout>,
}

/// 行の配置を変えるもの（本文の版・倍率・欄の幅・畳んだ行・テーマの字）
#[derive(PartialEq)]
struct AsideKey {
    version: u64,
    zoom: f32,
    width: Pixels,
    hidden: u64,
    theme: &'static str,
}

/// 保存のスレッドが書いたもの（書き終えたときに、今の本文・題と比べる。R162 の 3）
struct Wrote {
    /// 書いた本文の版
    version: u64,
    /// 書いた本文（保存済みの印を、この本文で落とす。R164 の saved_text）
    text: String,
    /// 書き始めた時の題（書いている間に題を打ったかを見分ける）
    title_then: String,
}

/// PageUp / PageDown で、画面の外のカーソルを見える所まで送り直す回数の上限
const PAGE_REVEAL_TRIES: u8 = 4;

impl Editor {
    /// `range` を `text` にして、カーソルを入れた文字の後ろに置く
    pub(super) fn edit(
        &mut self,
        range: Range<usize>,
        text: &str,
        kind: EditKind,
        cx: &mut Context<Self>,
    ) {
        self.try_edit(range, text, kind, cx);
    }

    /// edit と同じ。置き換えが起きたら true（閲覧専用・守りが範囲を断ったら false）。続きの処理（変換中の範囲・
    /// カーソルの置き直し）を、置き換えが起きたときだけ行う呼び手が使う
    pub(super) fn try_edit(
        &mut self,
        range: Range<usize>,
        text: &str,
        kind: EditKind,
        cx: &mut Context<Self>,
    ) -> bool {
        let after = Selection::caret(range.start + text.len());
        self.try_edit_with(range, text, after, kind, cx)
    }

    /// `range` を `text` にして、選択を `after` にする
    pub(super) fn edit_with(
        &mut self,
        range: Range<usize>,
        text: &str,
        after: Selection,
        kind: EditKind,
        cx: &mut Context<Self>,
    ) {
        self.try_edit_with(range, text, after, kind, cx);
    }

    /// edit_with と同じ。置き換えが起きたら true（閲覧専用・守りが範囲を断ったら false。そのときは何も進めない）
    pub(super) fn try_edit_with(
        &mut self,
        range: Range<usize>,
        text: &str,
        after: Selection,
        kind: EditKind,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.readonly || self.locked {
            self.locked_input(cx);
            return false;
        }
        // 1 か所の編集では、足したカーソルは消す（主のカーソルだけが残る）
        let before = self.cursors();
        let range = self.e2e_spoil(range);
        let splice = match self.buffer.replace(range, text, before, after, kind) {
            Ok(s) => s,
            Err(bad) => {
                self.reject_edit("edit_with", bad, cx);
                return false;
            }
        };
        self.selection = after;
        self.extra.clear();
        self.after_edit(splice, cx);
        true
    }

    /// まとめての置き換え（足したカーソルの編集・行の移動など）を本文に入れ、カーソルを `after` にする。置き換えが起きたら true。
    /// 守りが範囲を断ったら false（reject_edit。本文・元に戻すの履歴・未保存の印・選択と足したカーソルはそのまま）
    pub(super) fn try_replace_many(
        &mut self,
        mut edits: Vec<(Range<usize>, String)>,
        before: Cursors,
        after: Cursors,
        kind: EditKind,
        cx: &mut Context<Self>,
    ) -> bool {
        if let Some(last) = edits.last_mut() {
            last.0 = self.e2e_spoil(last.0.clone());
        }
        let splice = match self
            .buffer
            .replace_many(&edits, before, after.clone(), kind)
        {
            Ok(s) => s,
            Err(bad) => {
                self.reject_edit("replace_many", bad, cx);
                return false;
            }
        };
        self.selection = after.main;
        self.extra = after.extra;
        self.after_edit(splice, cx);
        true
    }

    /// 置き換えが起きなかった（Buffer::replace・replace_many が、成り立たない範囲を受け付けなかった）。本文・元に戻すの履歴・
    /// 版の番号・未保存の印は変わっていないので、カーソルの置き直し・補完などは進めない。
    /// E2E の口が開いているとき・debug のビルドでは panic のままにする（関門の E2E・無作為の操作・単体テストで拾う）。
    /// それ以外（配った版）は、エラーのログに書き（本文・ファイルの名前は書かない。同じ文は errlog がまとめる）、カーソル・選択を
    /// 本文の中・字の境目に寄せ、補完と変換中の範囲を閉じて戻る（続けて打った字が、ふつうに入るように）。
    /// 打った字・置換などが黙って消えないよう、画面下に「入力を反映できませんでした」と知らせる（同じ起動で 1 回だけ。
    /// 打鍵ごとに断られ続けても、知らせで画面を埋めない。記録には毎回残す）
    pub(super) fn reject_edit(
        &mut self,
        op: &'static str,
        bad: buffer::BadRange,
        cx: &mut Context<Self>,
    ) {
        let msg = format!(
            "編集欄の {op}: {bad}（カーソル {} 個）",
            1 + self.extra.len()
        );
        // E2E の口が開いているときは panic（関門・無作為の操作で拾う）。JADE_E2E_SOFT_GUARD があれば、配った版と同じ道にする
        //   （E2E の口が開いているときだけ効く。tools/e2e/cases/buffer-guard で、守りが働いた後を確かめるため）。
        //   debug のビルドでは、JADE_E2E_SOFT_GUARD があっても panic する（E2E は release 版で回す）
        let soft_e2e = gpui::e2e_enabled() && std::env::var_os("JADE_E2E_SOFT_GUARD").is_some();
        if cfg!(debug_assertions) || (gpui::e2e_enabled() && !soft_e2e) {
            panic!("{msg}");
        }
        crate::errlog::record("error", &msg);
        static NOTIFIED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if !NOTIFIED.swap(true, std::sync::atomic::Ordering::Relaxed) {
            // 文言は jade-rs だけのもの（Electron 版には守りが無い。docs/PARITY.md の「エラーの記録」）
            cx.emit(EditorEvent::Notice(
                tr("入力を反映できませんでした（記録に残しました）").into(),
            ));
        }
        self.fit_cursors();
        self.completion = None;
        self.marked = None;
        cx.notify();
    }

    /// 編集の後の共通の処理（画面の行の作り直し・補完・知らせ）
    pub(super) fn after_edit(&mut self, splice: LineSplice, cx: &mut Context<Self>) {
        // 書き換えた後の選択は、操作ごとに計算で決める。本文の外・字の途中を指していれば、ここで収める
        // （行の数え直し・補完が切り出して落ちないように。R105・R109）
        self.fit_cursors();
        self.marked = None;
        self.goal_col = None;
        self.goal_x = None;
        // 文字を打ったら、リンクのプレビューは閉じる（Electron 版と同じ）
        self.link_preview = None;
        self.relayout(splice);
        // 補完はコードの行かを行の組み立てで見るので、組み直した後に決める
        // （前に決めると、貼り付けなどで行が増えたとき、編集の前の行の種類で見てしまう）
        self.update_completion();
        self.reveal_caret();
        cx.emit(EditorEvent::Changed);
        cx.notify();
    }

    /// 今のカーソル（主と、足したもの）
    pub(super) fn cursors(&self) -> Cursors {
        Cursors {
            main: self.selection,
            extra: self.extra.clone(),
        }
    }

    /// カーソルを置き換える（重なったものはまとめる）
    pub(super) fn set_cursors(&mut self, c: Cursors) {
        // 打つ以外でカーソルを置き直したら、補完を閉じる（move_to と同じ。元に戻す・やり直すもここを通る。
        //   閉じないと、補完の始めの位置がカーソルより後ろに残り、Enter で落ちた。2.5.0 から）
        self.completion = None;
        let c = c.normalize();
        self.selection = c.main;
        self.extra = c.extra;
        // 元に戻す・やり直すは、書き換えたときに控えた選択を置くので、同じく収める
        self.fit_cursors();
    }

    /// カーソル（主と、足したもの）を、本文の中の字の境に収める（Buffer::fit）
    fn fit_cursors(&mut self) {
        let fit = |s: Selection, b: &buffer::Buffer| Selection {
            anchor: b.fit(s.anchor),
            head: b.fit(s.head),
        };
        self.selection = fit(self.selection, &self.buffer);
        for s in &mut self.extra {
            *s = fit(*s, &self.buffer);
        }
    }

    /// 足したカーソルがあるか
    pub(super) fn has_extra(&self) -> bool {
        !self.extra.is_empty()
    }

    /// すべてのカーソルで編集する（足したカーソルが無ければ主のカーソルだけ）。
    /// `f` は各選択から（置き換える範囲, 入れる文字, 入れた文字の中のカーソルの位置）を返す（None なら何もしない）。
    /// `include_main` が false なら、主のカーソルは編集しない（IME で確定した文字を、ほかのカーソルにも入れるとき）
    pub(super) fn edit_each(
        &mut self,
        kind: EditKind,
        include_main: bool,
        cx: &mut Context<Self>,
        mut f: impl FnMut(&Buffer, Selection) -> Option<(Range<usize>, String, usize)>,
    ) {
        if self.readonly || self.locked {
            self.locked_input(cx);
            return;
        }
        let before = self.cursors();
        let (all, main_ix) = before.sorted();
        let wanted: Vec<_> = all
            .iter()
            .enumerate()
            .map(|(i, s)| {
                (include_main || i != main_ix)
                    .then(|| f(&self.buffer, *s))
                    .flatten()
            })
            .collect();
        let (edits, moved) = buffer::plan_edits(&all, wanted);
        if edits.is_empty() {
            return;
        }
        let mut moved = moved;
        let main = moved.remove(main_ix);
        let after = Cursors { main, extra: moved }.normalize();
        self.try_replace_many(edits, before, after, kind, cx);
    }

    /// 書式・行の操作を、主のカーソルと足したカーソルのすべてに効かせる（Electron 版と同じ）。
    /// `plan` は 1 つの選択から（置き換える範囲, 入れる文字, 編集した後のその選択）を作る（その選択だけを編集したときの位置で）。
    /// まとめて 1 回で元に戻せる。同じ行の範囲に重なる選択（同じ行に 2 つのカーソル）は、1 回だけ編集する
    pub(super) fn edit_all(
        &mut self,
        kind: EditKind,
        cx: &mut Context<Self>,
        mut plan: impl FnMut(&Self, Selection) -> Option<(Range<usize>, String, Selection)>,
    ) {
        if self.readonly || self.locked {
            self.locked_input(cx);
            return;
        }
        if !self.has_extra() {
            if let Some((r, text, after)) = plan(self, self.selection) {
                self.edit_with(r, &text, after, kind, cx);
            }
            return;
        }
        let before = self.cursors();
        let (all, main_ix) = before.sorted();
        let wanted: Vec<_> = all
            .iter()
            .map(|s| {
                plan(self, *s).map(|(r, text, a)| {
                    let rel = |p: usize| p as isize - r.start as isize;
                    let offs = (rel(a.anchor), rel(a.head));
                    (r, text, offs)
                })
            })
            .collect();
        let (edits, mut moved) = buffer::plan_edits_sel(&all, wanted);
        if edits.is_empty() {
            return;
        }
        let main = moved.remove(main_ix);
        let after = Cursors { main, extra: moved }.normalize();
        self.try_replace_many(edits, before, after, kind, cx);
    }

    /// 字を入れる範囲（選んだ範囲か、カーソルの位置）。カーソルが画像の隠した記法の中にあれば、画像の後ろ（R166）。
    /// Electron 版は画像を 1 字として扱い（livepreview.js の atomicRanges）、選択が中にあっても、打った字は画像の後ろに入る。
    /// 検索の当たり・元に戻すの選択で、カーソルが記法の中に入ることがある
    pub(super) fn typing_range(&self) -> Range<usize> {
        let s = self.selection;
        if !s.is_empty() {
            return s.range();
        }
        let at = self
            .image_range(s.head)
            .map_or(s.head, |r| crate::image::snap_out(&r, s.head, true));
        at..at
    }

    /// 選んだ範囲（無ければカーソルの位置）に文字を入れる。足したカーソルがあれば、そのすべてに入れる
    pub(super) fn insert(&mut self, text: &str, kind: EditKind, cx: &mut Context<Self>) {
        if self.has_extra() && self.marked.is_none() {
            let n = text.len();
            return self.edit_each(kind, true, cx, |_, s| Some((s.range(), text.to_owned(), n)));
        }
        // 貼り付けなどは、選択の位置にそのまま入れる（Electron 版の貼り付けも、画面ではなく選択の位置に入れる。R166 の
        // typing_range は、打った字と変換の確定だけ）
        let range = self.marked.clone().unwrap_or(self.selection.range());
        self.edit(range, text, kind, cx);
    }

    pub(super) fn reveal_caret(&self) {
        self.reveal_caret_from(px(0.));
    }

    /// reveal_caret と同じ。ただし今の配置は、送る前より `shift` だけ下へずらして描いたもの（vertical が、見える所の外の
    /// 隣の行を描くために一時に送った）。送る前の位置に戻してから、そこで見せる
    fn reveal_caret_from(&self, shift: Pixels) {
        let head = self.selection.head;
        // カーソルの所だけを、上下に 5px の余白を取って見せる（CodeMirror 6 と同じ。visual::reveal）。
        //   行をまだ描いていなければ（遠い行へ飛んだ。R135）、行全体を見せる
        match self.caret_bounds(head) {
            Some(caret) => {
                let vp = self.list_state.viewport_bounds();
                let caret = (caret.top() - shift, caret.bottom() - shift);
                let d = shift + visual::reveal((vp.top(), vp.bottom()), caret);
                if d != px(0.) {
                    self.list_state.scroll_by(d);
                }
            }
            None => {
                if shift != px(0.) {
                    self.list_state.scroll_by(shift);
                }
                // 続けて押した ↑↓ で、その場で描いたときの配置（aside）から行き先を決めたなら、その配置でカーソルの所だけを
                //   見せる。行全体を見せると、上の外の折り返した段落の最後の段へ入ったときに、段落の頭まで送ってしまう。
                //   Enter で分けた後の行（前の描画に無い）は、上の行の尻のすぐ下の段とみなして見せる（R219）
                let caret = self
                    .aside_caret_bounds(head)
                    .map(|c| (c.top(), c.bottom()))
                    .or_else(|| self.split_caret_span(head));
                match caret {
                    Some(caret) => {
                        let vp = self.list_state.viewport_bounds();
                        let d = visual::reveal((vp.top(), vp.bottom()), caret);
                        if d != px(0.) {
                            self.list_state.scroll_by(d);
                        }
                    }
                    // 行は描いてあるが、前の描画の配置にカーソルの所が無い（行の尻に字を打った直後。配置に打った字が無い）なら、
                    //   ここでは送らず、描いた後の確かめ（check_caret_shown）に、今の配置でカーソルの所だけを見せてもらう。
                    //   行の全部を見せると、一番上の、上の端が欄の上に切れた行の尻で打つたびに、行の頭まで戻った（R218）。
                    //   見えている所の近くで書き換えた、まだ描いていない新しい行（行を動かした・何行も貼った・見積もれない
                    //   Enter）も同じ。描いた後の確かめが、描いた行の配置から新しい行の所を求めて見せる（R219）
                    None if self
                        .layouts
                        .borrow()
                        .contains_key(&self.buffer.line_of(head))
                        || self.edited_near_drawn(self.buffer.line_of(head)) => {}
                    None => self
                        .list_state
                        .scroll_to_reveal_item(self.buffer.line_of(head)),
                }
            }
        }
        self.follow_head_x();
        // ここで使った配置は、前の描画のもの（打った字はまだ入っていない）。打った字で行が折り返すと、折り返した後の段が欄の下に
        //   隠れた（R138）。描いた後に、今の配置でもう一度確かめる（render が次のコマに頼み、check_caret_shown が見る）
        self.reveal_check
            .set(Some((self.buffer.version(), self.selection.head)));
    }

    /// reveal_caret の後、描き直した配置で、カーソルが欄の中に見えているかを確かめ、見えていなければ足りない分だけ送る（R138）。
    /// `key` は reveal_caret の時の（本文の版, カーソル）。その後に本文かカーソルが変わっていれば、新しい方の確かめに任せる
    pub(super) fn check_caret_shown(&mut self, key: (u64, usize), cx: &mut Context<Self>) {
        let head = self.selection.head;
        if key != (self.buffer.version(), head) {
            return;
        }
        // 行を描いていない: 書き換えた新しい行が欄の外に出た（R219）なら、その行を欄の中へ送り、次のコマでもう一度確かめる。
        //   遠くの行へ飛んだ（R135）なら、reveal_caret の行全体を見せる頼みで、もう描いてある
        let Some(caret) = self.caret_bounds(head) else {
            self.reveal_undrawn(key, cx);
            return;
        };
        let vp = self.list_state.viewport_bounds();
        let caret = (caret.top(), caret.bottom());
        let d = match self.undrawn.take().filter(|u| u.key == key) {
            // 描いていなかった行を送った後: カーソルは、送る前は欄のその向きの外にいたので、その側の余白の際に合わせる
            //   （CodeMirror 6 の scrollIntoView と同じ所。少なく送った分を足し、行全体を見せて行きすぎた分を戻す）。
            //   端数も送る（行の間の余白の 1px 足らずを残すと、余白の内に入らない）
            Some(u) => {
                let m = px(visual::CARET_MARGIN);
                let d = if u.below {
                    caret.1 - (vp.bottom() - m)
                } else {
                    caret.0 - (vp.top() + m)
                };
                if d.abs() >= px(0.25) { d } else { px(0.) }
            }
            // reveal_caret と同じく、カーソルの所だけを見る（行の全部を見せると、reveal_caret が残した行の切れを送ってしまう）。
            //   1px より小さいずれは送らない（行の枠の端数で、行ったり来たりしない）
            None => {
                let d = visual::reveal((vp.top(), vp.bottom()), caret);
                if d.abs() >= px(1.) { d } else { px(0.) }
            }
        };
        if d != px(0.) {
            self.list_state.scroll_by(d);
            cx.notify();
        }
        // 横は、描くたびの見張り（check_caret_x）が確かめる
    }

    /// 折り返さないとき、主のカーソルが横に見えるよう、本文の横のスクロールを最小だけ動かす（前の描画の配置で。
    /// その行をまだ描いていない・打った字がまだ配置に無いときは、描いた後の見張り check_caret_x が足す）。
    /// カーソルを見せる入口（reveal_caret・検索の当たり）は、縦を送った後にこれを呼ぶ
    pub(super) fn follow_head_x(&self) {
        if let Some(caret) = self.caret_bounds(self.selection.head) {
            self.follow_caret_x(caret.left());
        }
    }

    /// 描いた後の見張り: 折り返さないとき、主のカーソルが前に見た時から動いていれば（本文の版, カーソル）、今の配置で横に
    /// 見える所まで送る。カーソルを動かす入口のどれかが横を送り忘れても、ここで止まる（1f7f9b7d のレビューで、検索の当たりへ
    /// 移ったときに横を送っていなかった）。render が、主のカーソルが動いたコマの次のコマに頼む
    pub(super) fn check_caret_x(&mut self, key: (u64, usize), cx: &mut Context<Self>) {
        // 頼んだ後に済んだもの（人がホイール・スクロールバーで横に送った。set_body_x）は、カーソルの所へ送り返さない
        if key != (self.buffer.version(), self.selection.head)
            || self.wraps()
            || self.x_checked.get() == Some(key)
        {
            return;
        }
        // 行を描いていなければ（縦に送る途中）、見たことにしない。次に描いたコマで、もう一度頼まれる
        let Some(caret) = self.caret_bounds(self.selection.head) else {
            return;
        };
        self.x_checked.set(Some(key));
        if self.follow_caret_x(caret.left()) {
            cx.notify();
        }
    }

    /// 主のカーソルを動かす（足したカーソルは消す）
    pub(super) fn move_to(&mut self, offset: usize, extend: bool, cx: &mut Context<Self>) {
        self.place_caret(offset, extend);
        self.reveal_caret();
        cx.notify();
    }

    /// 主のカーソルを置く（足したカーソルは消す）。見せ直しはしない
    fn place_caret(&mut self, offset: usize, extend: bool) {
        self.completion = None;
        self.extra.clear();
        self.selection = if extend {
            Selection {
                anchor: self.selection.anchor,
                head: offset,
            }
        } else {
            Selection::caret(offset)
        };
    }

    /// すべてのカーソルを動かす。`f` は各選択の行き先
    pub(super) fn move_each(
        &mut self,
        extend: bool,
        cx: &mut Context<Self>,
        f: impl Fn(&Self, Selection) -> usize,
    ) {
        self.completion = None;
        let c = self.cursors();
        let step = |s: Selection| {
            let to = f(self, s);
            if extend {
                Selection {
                    anchor: s.anchor,
                    head: to,
                }
            } else {
                Selection::caret(to)
            }
        };
        let moved = Cursors {
            main: step(c.main),
            extra: c.extra.iter().map(|s| step(*s)).collect(),
        };
        self.set_cursors(moved);
        self.reveal_caret();
        cx.notify();
    }

    /// 左右の矢印での行き先
    fn horizontal_target(&self, sel: Selection, forward: bool, word: bool, extend: bool) -> usize {
        // 選択があるときに矢印だけ（Ctrl つきも）を押したら、選択の端へ（@codemirror/commands dist/index.js 593 行
        // cursorByChar・637 行 cursorByGroup の rangeEnd。R150）
        if !extend && !sel.is_empty() {
            let r = sel.range();
            return if forward { r.end } else { r.start };
        }
        if word {
            return self.buffer.move_by_group(sel.head, forward);
        }
        if forward {
            self.buffer.next_boundary(sel.head)
        } else {
            self.buffer.prev_boundary(sel.head)
        }
    }

    pub(super) fn horizontal(
        &mut self,
        forward: bool,
        word: bool,
        extend: bool,
        cx: &mut Context<Self>,
    ) {
        self.goal_col = None;
        self.goal_x = None;
        // 畳んだ所は飛び越える
        self.move_each(extend, cx, |e, s| {
            let to = e.skip_image(e.horizontal_target(s, forward, word, extend), forward);
            e.skip_hidden(to, forward)
        });
        // → で折り返しの位置へ着いたカーソルは、前の段の終わりに描く（@codemirror/view の moveVisually は、左から右の
        // 文の前向きの動きに assoc -1 を返す。dist/index.js 1334 行）。← で着いたときは、ふだんどおり次の段の頭
        if forward {
            let heads: Vec<usize> = std::iter::once(&self.selection)
                .chain(self.extra.iter())
                .map(|s| s.head)
                .filter(|&h| self.is_wrap_point(h))
                .collect();
            self.mark_wrap_before(heads);
        }
    }

    /// Ctrl+↑↓（R156）: 前・次の行の頭へ。最初の行では本文の頭、最後の行では本文の尻へ。
    /// Electron 版は CodeMirror に割り当てが無く、Chromium の既定の動き（段落 = CodeMirror の 1 行）。
    /// 突き合わせの道具（tools/cm-parity）で、どの本文でもこの決まりになることを確かめた
    pub(super) fn paragraph(&mut self, down: bool, extend: bool, cx: &mut Context<Self>) {
        self.goal_col = None;
        self.goal_x = None;
        self.move_each(extend, cx, |e, s| {
            let line = e.buffer.line_of(s.head);
            let to = match (down, e.visible_neighbor(line, down)) {
                (true, Some(l)) | (false, Some(l)) => e.buffer.line_range(l).start,
                (true, None) => e.buffer.len(),
                (false, None) => 0,
            };
            e.skip_hidden(e.skip_image(to, down), true)
        });
    }

    /// 上下の行の同じ列（論理行）。足したカーソルを上下に動かすときに使う
    fn logical_vertical(&self, head: usize, down: bool) -> usize {
        let line = self.buffer.line_of(head);
        let col = self.buffer.column_of(head);
        // 畳んで隠した行は飛ばす
        match self.visible_neighbor(line, down) {
            Some(l) => self.buffer.offset_in_line(l, col),
            None if down => self.buffer.len(),
            None => 0,
        }
    }

    pub(super) fn vertical(
        &mut self,
        down: bool,
        extend: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // 足したカーソルがあれば、どれも論理行の同じ列へ動く
        if self.has_extra() {
            self.goal_col = None;
            self.goal_x = None;
            return self.move_each(extend, cx, |e, s| {
                if !extend && !s.is_empty() {
                    return if down { s.range().end } else { s.range().start };
                }
                e.skip_image(e.logical_vertical(s.head, down), down)
            });
        }
        // 範囲を選んでいれば、Shift なしでは選択の端へ畳むだけで、行は動かない（@codemirror/commands dist/index.js
        // 779 行 cursorByLine の rangeEnd。R151）
        if !extend && !self.selection.is_empty() {
            self.goal_col = None;
            self.goal_x = None;
            let r = self.selection.range();
            return self.move_to(if down { r.end } else { r.start }, false, cx);
        }
        let head = self.selection.head;
        let line = self.buffer.line_of(head);
        // 表・図・式・HTML ブロックの外から隣の行がブロックなら、その行の行頭へ入る（Electron 版の blocknav.js）。
        // 範囲の選択・Shift・閲覧専用・畳んだ行は、ふつうの上下移動のまま。入ったあとの上下は、行頭の位置から数え直す
        if !extend
            && !self.readonly
            && self.selection.is_empty()
            && let Some(next) = block_nav::entry_line(&self.lines, &self.rich, line, down)
            && !self.hidden.get(next).copied().unwrap_or(false)
        {
            self.goal_col = None;
            self.goal_x = None;
            let to = self.buffer.line_range(next).start;
            return self.move_to(to, false, cx);
        }
        let col = *self
            .goal_col
            .get_or_insert_with(|| self.buffer.column_of(head));
        // 画面に配置がある行は、見た目の行（折り返し）単位で動く。
        // 隣の行に配置が無い（見える所の外）ときは、その場で描いてから動く。それもできなければ論理行の同じ列へ動く
        let to = match self.visual_vertical(head, down) {
            Some(to) => to,
            None => {
                // 今の行は描いてあり、隣の行だけが見える所の外で描いていないなら、今の行の端を見える所の真ん中へ一時に送り、
                //   その場で描いてから、見た目の段で動く。論理行の同じ列へ動くと、上の外の折り返した段落へ ↑ で入ったとき、
                //   最後の段ではなく頭の段へ飛び、全角・半角の混じる行では横の位置もずれた（E2E updown-offscreen）。
                //   CodeMirror 6 の moveVertically も、隣の行を測ってから、見た目の段で動く
                if let Some((top, shift)) = self.offscreen_shift(line, down) {
                    self.list_state.scroll_by(shift);
                    cx.notify();
                    return self.draw_now(window, cx, move |this, _, cx| {
                        // 一時に送って今の行が動いた量。カーソルを置いた後に、この分を戻してから見せる
                        let moved = this.moved_since(line, top).unwrap_or(px(0.));
                        // この描きでは、見える所の外だった行（真ん中まで送った分）も描いた。続けて押す ↑↓ が使えるよう取っておく
                        this.keep_aside();
                        let to = match this.visual_vertical(head, down) {
                            Some(to) => to,
                            None => this.logical_neighbor(line, col, down),
                        };
                        let to = this.skip_image(to, down);
                        let goal = (this.goal_col, this.goal_x);
                        this.place_caret(to, extend);
                        this.reveal_caret_from(moved);
                        cx.notify();
                        (this.goal_col, this.goal_x) = goal;
                    });
                }
                self.logical_neighbor(line, col, down)
            }
        };
        let to = self.skip_image(to, down);
        let goal = (self.goal_col, self.goal_x);
        self.move_to(to, extend, cx);
        (self.goal_col, self.goal_x) = goal;
    }

    /// 今描いてある行の配置を、続けて押す ↑↓ のために取っておく（折り返すときだけ。折り返さないと、横に送った量で x が変わる）
    fn keep_aside(&mut self) {
        self.aside = self.wraps().then(|| {
            Rc::new(Aside {
                key: self.aside_key(),
                lines: self.layouts.borrow().clone(),
            })
        });
    }

    /// 取っておいた配置が、今も使えるときだけ返す
    fn usable_aside(&self) -> Option<Rc<Aside>> {
        self.aside
            .clone()
            .filter(|a| self.wraps() && a.key == self.aside_key())
    }

    fn aside_key(&self) -> AsideKey {
        AsideKey {
            version: self.buffer.version(),
            zoom: self.zoom,
            width: self.list_state.viewport_bounds().size.width,
            // 畳んだ行の並びは描くたびに作り直すので、中身で見る（1 万行でも数 µs）
            hidden: {
                use std::hash::{Hash, Hasher};
                let mut h = std::collections::hash_map::DefaultHasher::new();
                self.hidden.hash(&mut h);
                h.finish()
            },
            theme: theme::current().key,
        }
    }

    /// 取っておいた配置での、本文の位置の今の画面の上の四角（その行を今は描いていないとき）。すぐ隣の行（畳んだ行は飛ばす）
    /// を、取っておいた時と今の両方で描いていれば、そのずれを足す（下の隣なら上の端、上の隣なら下の端でそろえる。隣の行の
    /// 高さが、カーソルが入って記号を見せたことで変わっても、2 つの行の間は変わらない）。間に離れた行で測ると、間の行
    /// （コードブロックの囲いの行など。カーソルが入ると出る）の高さの変わりが入り、カーソルを見える所の外に置いた
    fn aside_caret_bounds(&self, offset: usize) -> Option<Bounds<Pixels>> {
        let aside = self.usable_aside()?;
        let line_ix = self.buffer.line_of(offset);
        let l = aside.lines.get(&line_ix)?;
        let line = self.lines.get(line_ix)?;
        let col = if line.text.is_empty() {
            0
        } else {
            offset.saturating_sub(line.src).min(line.text.len())
        };
        let p = l.point_for(col, !self.drawn_before_wrap(offset))?;
        let delta = {
            let fresh = self.layouts.borrow();
            let below = self.visible_neighbor(line_ix, true);
            let above = self.visible_neighbor(line_ix, false);
            let pair = |ix: Option<usize>| Some((fresh.get(&ix?)?, aside.lines.get(&ix?)?));
            if let Some((now, then)) = pair(below) {
                now.layout.bounds().top() - then.layout.bounds().top()
            } else {
                let (now, then) = pair(above)?;
                now.layout.bounds().bottom() - then.layout.bounds().bottom()
            }
        };
        Some(Bounds::new(
            point(p.x, p.y + delta),
            size(px(2.), l.layout.line_height()),
        ))
    }

    /// Enter で 1 行を 2 行に分けた後の、下の行（前の描画に配置が無い）にあるカーソルの、上と下の見積もり（R219）。上の行を
    /// 前の描画で描いていれば、その行の今の尻（前の配置の中の、今の行の長さの所）の段の、すぐ下の段とみなす。行の間の余白は
    /// 数えないので、本当より上に見積もる。足りない分は、描いた後に check_caret_shown が送り、余計には送らない。
    /// 書き換えた後、まだ描いていない間で、描いた後の書き換えが 1 回の Enter だけのときに使う。行を動かした（Alt+↓）・何行も
    /// 貼ったときは、上の行の前の配置が今の上の行のものでないので使わない（2 段の段落の下へ動いた短い行を、段落の 1 段目の
    /// すぐ下とみなし、欄の外に出たきりにした）
    fn split_caret_span(&self, offset: usize) -> Option<(Pixels, Pixels)> {
        if self.layouts_version.get() == self.buffer.version() {
            return None;
        }
        let line_ix = self.buffer.line_of(offset);
        if self.edited.get() != Some((line_ix.checked_sub(1)?, line_ix + 1, true)) {
            return None;
        }
        let layouts = self.layouts.borrow();
        if layouts.contains_key(&line_ix) {
            return None;
        }
        let prev = line_ix.checked_sub(1)?;
        let l = layouts.get(&prev)?;
        // 上の行の種類が変わった（リストの記号の後ろで Enter を押して、上の行がリストでなくなった）なら、前の配置は今の行の
        //   見た目と違う（リストの行は字が 1.6px 下がる）。見積もらず、描いた後の確かめに任せる（reveal_caret_from）
        if l.kind != self.lines.get(prev)?.kind {
            return None;
        }
        // 上の行の記号（見出しの ##・太字の **・リンクの記号など）を、カーソルが離れると隠す。前の配置は記号を見せて描いたもので、
        //   隠すと折り返しが変わる（2 段目の頭の字が 1 段目に入る）。1 段ぶん下に見積もり、余計に送った。見積もらず、描いた後の
        //   確かめに任せる
        if !self.always_marks() && !super::preview::hidden_ranges(self.lines.get(prev)?).is_empty()
        {
            return None;
        }
        let end = l.point_for(self.lines.get(prev)?.text.len(), false)?;
        let top = end.y + l.layout.line_height();
        // 新しい行の高さはまだ分からないので、前の描画の同じ種類の行の高さとみなす（無ければ、一番低い行の高さ）。上の行の
        //   高さで見積もると、見出しの途中で Enter を押したとき（新しい行はふつうの行）、見出しとの差だけ余計に送った
        let kind = &self.lines.get(line_ix)?.kind;
        let lowest = |same: bool| {
            layouts
                .values()
                .filter(|x| !same || &x.kind == kind)
                .map(|x| x.layout.line_height())
                .reduce(Pixels::min)
        };
        let h = lowest(true).or_else(|| lowest(false))?;
        Some((top, top + h))
    }

    /// 行 `line` が、前の描画の後に書き換えた行（まだ描いていない）で、書き換えた所の近くを前の描画で描いていたか。
    /// そうなら、次に描くときに書き換えた所を描くので、カーソルの行を描いていなくても、描いた後の確かめ（check_caret_shown）が
    /// 描いた行の配置からその行の所を求められる。遠くの書き換え（元に戻すで飛んだ先など）は、行全体を見せる道（R135）に任せる
    fn edited_near_drawn(&self, line: usize) -> bool {
        if self.layouts_version.get() == self.buffer.version() {
            return false;
        }
        let Some((start, end, _)) = self.edited.get() else {
            return false;
        };
        (start..end).contains(&line)
            && self
                .layouts
                .borrow()
                .keys()
                .any(|&k| k + 1 >= start && k <= end)
    }

    /// 描いた後の確かめで、カーソルの行を描いていなかった（書き換えた新しい行が欄の外に出た）とき、その行を欄の中へ送る（R219）。
    ///   決まり: 確かめが落ち着いたとき、カーソルは必ず欄の余白の内にある。そのため、見積もりは使わず、一覧が知っている本当の
    ///   高さだけで送る。行と、欄の一番上の行までの間を一覧が測ってあれば（欄の下 800px の測る範囲の中）、行の端が欄の内に入る
    ///   だけ送る（行の端から 1 段の高さぶんだけ。カーソルの段がもっと奥でも、少なく送るだけで、行きすぎない）。測っていなければ、
    ///   一覧に行全体を見せてもらう（scroll_to_reveal_item。次に組むときに、その行まで測って下の端を合わせる。R135）。
    ///   どちらでも次のコマにはその行を描くので、次の確かめが、送った向きの側の余白の際にカーソルを合わせる（check_caret_shown）。
    ///   前の形は、描いた行の配置から間の行を 1 段と数えて見積もり、何段もの段落を何行も貼ると、見積もりが欄の内に収まって
    ///   送らず、カーソルが欄の外に出たきりになった。高さ 0 の行（図の囲み）を 1 段と数えて、送りすぎもした
    fn reveal_undrawn(&mut self, key: (u64, usize), cx: &mut Context<Self>) {
        let line = self.buffer.line_of(self.selection.head);
        let prev = self.undrawn.get().filter(|u| u.key == key);
        let tries = prev.map_or(0, |u| u.tries) + 1;
        // 行全体を見せてもらえば次のコマに描くので、ここへ何度も来ることは無い。来たら（行を描かない形が見つかった）、送り続けない
        if tries > 4 {
            self.undrawn.set(None);
            return;
        }
        let top = self.list_state.logical_scroll_top();
        let below = prev.map_or(line >= top.item_ix, |u| u.below);
        let vp = self.list_state.viewport_bounds();
        // 1 回目で、行の本当の所が分かれば、行の欄に近い端の 1 段だけを見せる（少なく送る）
        let step = (tries == 1)
            .then(|| self.measured_line_bounds(line))
            .flatten()
            .and_then(|(t, b)| {
                let h = self.lowest_row_height(line)?;
                let span = if below { (t, t + h) } else { (b - h, b) };
                let d = visual::reveal((vp.top(), vp.bottom()), span);
                (d.abs() >= px(1.)).then_some(d)
            });
        match step {
            Some(d) => self.list_state.scroll_by(d),
            None => self.list_state.scroll_to_reveal_item(line),
        }
        self.undrawn.set(Some(UndrawnReveal { key, tries, below }));
        self.reveal_check.set(Some(key));
        cx.notify();
    }

    /// 行 `line` の、窓の座標の上と下（一覧が測った高さで。描いていなくてもよい）。行と、欄の一番上の行の間に、まだ測っていない
    /// 行があれば None（測っていない行は高さ 0 と数えるので、所がずれる）
    fn measured_line_bounds(&self, line: usize) -> Option<(Pixels, Pixels)> {
        let top = self.list_state.logical_scroll_top();
        let (lo, hi) = (line.min(top.item_ix), line.max(top.item_ix));
        let (_, u_lo, _) = self.list_state.measured_before(lo);
        let (_, u_hi, _) = self.list_state.measured_before(hi + 1);
        if u_hi != u_lo {
            return None;
        }
        let (y_line, _, _) = self.list_state.measured_before(line);
        let (y_next, _, _) = self.list_state.measured_before(line + 1);
        let (y_top, _, _) = self.list_state.measured_before(top.item_ix);
        let vp = self.list_state.viewport_bounds();
        let t = vp.top() + (y_line - y_top) - top.offset_in_item;
        Some((t, t + (y_next - y_line)))
    }

    /// 行 `line` の 1 段の高さとみなす高さ（前の描画の同じ種類の行の、一番低い段。無ければ、一番低い段）。少なめに取る
    fn lowest_row_height(&self, line: usize) -> Option<Pixels> {
        let layouts = self.layouts.borrow();
        let kind = &self.lines.get(line)?.kind;
        let lowest = |same: bool| {
            layouts
                .values()
                .filter(|x| !same || &x.kind == kind)
                .map(|x| x.layout.line_height())
                .reduce(Pixels::min)
        };
        lowest(true).or_else(|| lowest(false))
    }

    /// 論理行の隣の行（畳んで隠した行は飛ばす）の、同じ列。隣が無ければ本文の頭か尻
    fn logical_neighbor(&self, line: usize, col: usize, down: bool) -> usize {
        match self.visible_neighbor(line, down) {
            Some(l) => self.buffer.offset_in_line(l, col),
            None if down => self.buffer.len(),
            None => 0,
        }
    }

    /// ↑↓ の隣の行が見える所の外で描いていないとき、今の行の端（↑ は上の端、↓ は下の端）を見える所の真ん中へ送る量と、
    /// 送る前の今の行の上の端。今の行を描いていない（または画像で分けた行）・隣の行を描いてある・隣の行が無いときは None
    fn offscreen_shift(&self, line: usize, down: bool) -> Option<(Pixels, Pixels)> {
        let next = self.visible_neighbor(line, down)?;
        {
            let layouts = self.layouts.borrow();
            if layouts.get(&line)?.pieces.is_some() || layouts.contains_key(&next) {
                return None;
            }
        }
        let item = self.list_state.bounds_for_item(line)?;
        let edge = if down { item.bottom() } else { item.top() };
        Some((
            item.top(),
            edge - self.list_state.viewport_bounds().center().y,
        ))
    }

    /// 折り返しを考えた上下移動の行き先。配置が分からなければ None
    pub(super) fn visual_vertical(&mut self, head: usize, down: bool) -> Option<usize> {
        let line_ix = self.buffer.line_of(head);
        let layouts = self.layouts.clone();
        let layouts = layouts.borrow();
        let cur = layouts.get(&line_ix)?;
        // 文の途中の画像で分けた行は、折り返しの位置を 1 つの配置で求められないので、論理行の同じ列へ動く
        if cur.pieces.is_some() {
            return None;
        }
        let layout = &cur.layout;
        // 隣の行を今は描いていなければ（見える所の外）、続けて押した ↑↓ のために取っておいた配置を使う（keep_aside）。
        //   隣の行の配置の中だけで行き先を決めるので、取っておいた時と今とで本文の位置がずれていても変わらない
        //   今の行も取っておいた時に描いていたときだけ（見せる位置を、今の行のずれから求める。aside_caret_bounds）
        let aside = self
            .usable_aside()
            .filter(|a| a.lines.contains_key(&line_ix));
        let line = self.lines.get(line_ix)?;
        let caret = if line.text.is_empty() {
            layout.bounds().origin
        } else {
            let col = head.saturating_sub(line.src).min(line.text.len());
            layout.position_for_index_biased(cur.display_col(col), !self.drawn_before_wrap(head))?
        };
        // 目標の横位置は本文の座標で覚える（折り返さないときに横に送っても、同じ列の x を保つ。CodeMirror 6 の goalColumn）
        let here = self.content_x(caret.x);
        let goal = *self.goal_x.get_or_insert(here);
        let x = self.window_x(goal);
        let lh = layout.line_height();
        let bounds = layout.bounds();
        // 行き先の行の番号と配置、狙う高さ
        let (target_ix, target, y) =
            match visual::step(caret.y, lh, bounds.top(), bounds.bottom(), down) {
                visual::Step::Within(y) => (line_ix, cur, y),
                // 隣の行（畳んで隠した行は飛ばす）
                visual::Step::PrevLine => {
                    let Some(prev) = self.visible_neighbor(line_ix, false) else {
                        return Some(0);
                    };
                    let t = layouts
                        .get(&prev)
                        .or_else(|| aside.as_ref()?.lines.get(&prev))
                        .filter(|t| t.pieces.is_none())?;
                    let b = t.layout.bounds().bottom() - t.layout.line_height() / 2.;
                    (prev, t, b)
                }
                visual::Step::NextLine => {
                    let Some(next) = self.visible_neighbor(line_ix, true) else {
                        return Some(self.buffer.len());
                    };
                    let t = layouts
                        .get(&next)
                        .or_else(|| aside.as_ref()?.lines.get(&next))
                        .filter(|t| t.pieces.is_none())?;
                    let b = t.layout.bounds().top() + t.layout.line_height() / 2.;
                    (next, t, b)
                }
            };
        let tl = self.lines.get(target_ix)?;
        if tl.text.is_empty() {
            return Some(tl.src);
        }
        let col = target.caret_col(&tl.text, point(x, y));
        Some(self.buffer.grapheme_floor(tl.src + col.min(tl.text.len())))
    }

    /// PageUp / PageDown（Electron 版の CodeMirror の cursorPageUp/Down・selectPageUp/Down）。
    /// 見えている高さ（から 5px）だけ本文を送り、カーソルも画面の同じ高さのまま、同じだけ動かす。
    /// 送った先の行は描くまで配置が無いので、その場で描き直してから置く（draw_now。次の入力より先に済む）。
    /// CodeMirror 6 も命令の中でカーソルを動かし切る。前は何コマか後で置いたので、その間に打った字が、動く前の位置に入った
    /// （種 20261330。2026-12-03）
    pub(super) fn page(
        &mut self,
        down: bool,
        extend: bool,
        reveal_tries: u8,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // 範囲を選んでいれば、Shift なしでは選択の端へ寄せるだけ（CodeMirror の rangeEnd）
        if !extend && !self.selection.is_empty() && !self.has_extra() {
            let r = self.selection.range();
            return self.move_to(if down { r.end } else { r.start }, false, cx);
        }
        let viewport = self.list_state.viewport_bounds();
        // 画像・図・式など字を並べない行は、カーソルの枠が無いので、行の枠の頭を使う（R155）。
        // 字を並べる行には使わない（まだ描いていない行も、一覧は前に測った高さで枠を返すので、画面の中に見えてしまう）
        let head_line = self.buffer.line_of(self.selection.head);
        let block_line = self.image_range(self.selection.head).is_some()
            || self.rich.iter().any(|b| b.lines.contains(&head_line));
        let caret = self
            .caret_bounds(self.selection.head)
            .or_else(|| {
                let b = block_line
                    .then(|| self.list_state.bounds_for_item(head_line))
                    .flatten()?;
                Some(Bounds::new(
                    b.origin,
                    size(px(2.), b.size.height.min(px(30.))),
                ))
            })
            .filter(|b| b.top() >= viewport.top() && b.bottom() <= viewport.bottom());
        let Some(caret) = caret else {
            // カーソルが画面の外なら、まず見える所まで送り、配置ができてから 1 画面動かす。
            // まだ測っていない行は高さ 0 と数えられ、1 回の送りでは届かないことがあるので、数回まで繰り返す
            if reveal_tries > 0 {
                self.reveal_caret();
                cx.notify();
                self.draw_now(window, cx, move |this, window, cx| {
                    this.page(down, extend, reveal_tries - 1, window, cx)
                });
            }
            return;
        };
        let page = visual::page_height(viewport.size.height, caret.size.height);
        let page = if down { page } else { -page };
        // 目標の横位置は本文の座標で覚える（visual_vertical と同じ）
        let here = self.content_x(caret.origin.x);
        let goal = *self.goal_x.get_or_insert(here);
        let x = self.window_x(goal);
        // 狙う高さは、カーソルの下端（PageUp は上端）から 1 画面先（@codemirror/view の moveVertically の startY）
        let y = if down { caret.bottom() } else { caret.top() } + page;
        let caret_top = caret.top();
        // 送る前の一番上の項目と、その窓の高さ（送った量を、この項目の描いた後の位置から求める。moved_since）
        let top = self.list_state.logical_scroll_top();
        let top_y = viewport.top() - top.offset_in_item;
        let scroll_before = self.list_state.scroll_px_offset_for_scrollbar().y;
        self.list_state.scroll_by(page);
        cx.notify();
        self.draw_now(window, cx, move |this, _, cx| {
            // 本文の端で送りきれなかった分は、カーソルが画面の上で動く。PageUp は、送る前の一番上の項目が下へ動いた量で数える。
            //   一覧の高さの和の差は、送った先の上の、まだ測っていなかった行を描いて測った分を含むので、Ctrl+End・遠い所へ置いた
            //   直後は、その分だけ上の字にカーソルを置き、1 回で 2 画面動いた（2026-12-03 の控え。E2E page-unmeasured）。
            //   PageDown は、その項目が上の外へ出るので、高さの和の差で数える（送った先より上の行は、送る前に測ってある）
            let scrolled = match this.moved_since(top.item_ix, top_y) {
                Some(d) => -d,
                None => scroll_before - this.list_state.scroll_px_offset_for_scrollbar().y,
            };
            let to = this.offset_at_height(x, y - scrolled);
            let to = this.skip_image(to, down);
            let goal = this.goal_x;
            this.move_to(to, extend, cx);
            this.goal_x = goal;
            // 動いたカーソルが、押す前と同じ画面の高さに来るよう送り直す（@codemirror/commands 823〜829 行の
            // scrollIntoView の y: "start"・yMargin。1 画面の高さだけ送ると、カーソルは行にそろえて動くので、
            // 押すたびに少しずつずれていく）
            if let Some(now) = this.caret_bounds(to) {
                this.list_state.scroll_by(now.top() - caret_top);
            }
        });
    }

    /// その場で描き直して行の配置を作り、その後で `f` を呼ぶ。この入力の処理の終わり（window.defer）に回すので、
    /// 次のキー・打つ字より先に済む。GPUI も、キーを配る前に、変わった窓をその場で描く（window.rs の dispatch_key_event）。
    /// 前は次のコマを 2 つ待った（on_next_frame の 2 段）ので、その間の打鍵が動く前の選択に入った（種 20261330）。
    /// 待つ間に本文か選択が変わっていたら（この入力の処理の中の、ほかの後回しが変えた）、`f` を呼ばない
    pub(super) fn draw_now(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let weak = cx.entity().downgrade();
        let asked = (self.buffer.version(), self.selection);
        window.defer(cx, move |window, cx| {
            window.draw(cx).clear();
            let _ = weak.update(cx, |this, cx| {
                if (this.buffer.version(), this.selection) == asked {
                    f(this, window, cx)
                }
            });
        });
    }

    /// 送る前に窓の高さ `before_y` にあった項目 `ix`（一覧の項目＝本文の行）が、描いた後に窓の上で下へ動いた量（上へなら負）。
    /// 一覧の高さの和（scroll_px_offset_for_scrollbar）の差と違い、送った後に新しく測った上の行の高さを含まない。
    /// 項目が一番上に見えている項目より上へ出たら None
    pub(super) fn moved_since(&self, ix: usize, before_y: Pixels) -> Option<Pixels> {
        Some(self.list_state.bounds_for_item(ix)?.top() - before_y)
    }

    /// 本文の左右の余白を押したなら、その高さの行の頭・終わりにカーソルを入れて true。`pad` は紙の左右の余白。
    /// 本文のすぐ左は、折りたたみの矢印などを置く所なので受けない
    pub(super) fn press_side_margin(
        &mut self,
        ev: &gpui::MouseDownEvent,
        pad: Pixels,
        cx: &mut Context<Self>,
    ) -> bool {
        const GUTTER: Pixels = px(28.);
        let page = self.list_state.viewport_bounds();
        let x = ev.position.x;
        if x >= page.left() + pad - GUTTER && x <= page.right() - pad {
            return false;
        }
        let offset = self.offset_at_height(x, ev.position.y);
        self.mouse_down(offset, ev.modifiers.shift, ev.click_count, cx);
        true
    }

    /// 画面の高さ `y`（と横の位置 `x`）にある本文の位置。描いた行の外なら、本文の端か、描いた端の行
    pub(super) fn offset_at_height(&self, x: Pixels, y: Pixels) -> usize {
        let layouts = self.layouts.borrow();
        let mut rows: Vec<(usize, Pixels, Pixels)> = layouts
            .iter()
            .map(|(&ix, l)| {
                let b = l.layout.bounds();
                (ix, b.top(), b.bottom())
            })
            .collect();
        rows.sort_by_key(|r| r.0);
        let at = |ix: usize, y: Pixels| -> usize {
            let (Some(l), Some(line)) = (layouts.get(&ix), self.lines.get(ix)) else {
                return self.buffer.line_range(ix).start;
            };
            // 文の途中の画像で分けた行・空の行は、行頭へ
            if l.pieces.is_some() || line.text.is_empty() {
                return line.src;
            }
            let col = l.caret_col(&line.text, point(x, y));
            self.buffer
                .grapheme_floor(line.src + col.min(line.text.len()))
        };
        // 本文の最初の行より上・最後の行より下を狙ったら、本文の頭・尻へ（@codemirror/view の moveVertically は、文書の外の
        // 高さを文書の端の位置にする）。画像・表の行は字の配置が無いので、行の枠で見る（R155）
        let n = self.lines.len();
        // 最初の行は、一覧が最初の行より下まで流れていなければ描いているので、一覧の枠を使ってよい（表の行も）。
        // ほかの行は、前に測った高さの枠が返り、画面に無いのに有るように見えることがあるので、字を並べないブロックの行だけ
        let item = |ix: usize| {
            layouts.get(&ix).map(|l| l.layout.bounds()).or_else(|| {
                let start = self.buffer.line_range(ix).start;
                let block = ix == 0
                    || self.image_range(start).is_some()
                    || self.rich.iter().any(|b| b.lines.contains(&ix));
                block.then(|| self.list_state.bounds_for_item(ix)).flatten()
            })
        };
        if let Some(first) = item(0)
            && y < first.top()
        {
            return 0;
        }
        if n > 0
            && let Some(last) = item(n - 1)
            && y >= last.bottom()
        {
            return self.buffer.len();
        }
        match visual::page_hit(&rows, y) {
            None => self.selection.head,
            Some(visual::PageHit::Row(ix, y)) => at(ix, y),
            // 本文の先頭・末尾より先なら、本文の端へ（上下の矢印と同じ）
            Some(visual::PageHit::Above(ix)) => match self.visible_neighbor(ix, false) {
                None => 0,
                Some(_) => at(ix, rows[0].1),
            },
            Some(visual::PageHit::Below(ix)) => match self.visible_neighbor(ix, true) {
                None => self.buffer.len(),
                Some(_) => at(ix, rows[rows.len() - 1].2 - px(1.)),
            },
        }
    }

    /// Home / End の行き先
    fn line_edge_target(&self, head: usize, end: bool) -> usize {
        let r = self.buffer.line_range(self.buffer.line_of(head));
        let text = &self.buffer.text()[r.clone()];
        let indent = text.len() - text.trim_start().len();
        // 描いていない行・画像で分けた行は、論理行をそのまま見た目の行とみなす
        let row = self.visual_row(head).unwrap_or(r.clone());
        visual::line_boundary(head, r, row, indent, end)
    }

    /// カーソルのある見た目の行（折り返した段）の、本文の位置の（頭, 終わり）。描いた行の配置から、段の左端・右端に
    /// ある位置を求める（CodeMirror の moveToLineBoundary の posAtCoords と同じ）。折り返した段の終わりは、
    /// 次の段の頭と同じ位置（折り返しの位置）。どちらの段のカーソルかは、wrap_before で描き分ける
    fn visual_row(&self, head: usize) -> Option<Range<usize>> {
        // 折り返さないときは、論理行がそのまま見た目の行（行の箱は、見える所の幅 ＋ 横にずらした量で組むので、箱の右の端の字を
        //   「段の終わり」と読むと、End が見える所の右の端で止まった。1f7f9b7d のレビュー）
        if !self.wraps() {
            return None;
        }
        let line_ix = self.buffer.line_of(head);
        let layouts = self.layouts.borrow();
        let l = layouts.get(&line_ix).filter(|l| l.pieces.is_none())?;
        let line = self.lines.get(line_ix).filter(|l| !l.text.is_empty())?;
        let col = head.saturating_sub(line.src).min(line.text.len());
        let caret = l.point_for(col, !self.drawn_before_wrap(head))?;
        let bounds = l.layout.bounds();
        let y = caret.y + l.layout.line_height() / 2.;
        let at = |x: Pixels| {
            let i = l
                .layout
                .closest_index_for_position(point(x, y))
                .unwrap_or_else(|nearest| nearest);
            line.src + l.src_col(i).min(line.text.len())
        };
        // 段の終わりは、段の最後の字の後ろ（折り返しの位置。CodeMirror の moveToLineBoundary）
        let start = at(bounds.left());
        let end = at(bounds.right() - px(1.)).max(start);
        Some(start..end)
    }

    pub(super) fn line_edge(&mut self, end: bool, extend: bool, cx: &mut Context<Self>) {
        self.goal_col = None;
        self.goal_x = None;
        self.move_each(extend, cx, |e, s| e.line_edge_target(s.head, end));
        // End で段の終わり（折り返しの位置）へ動いたら、カーソルはその段の右端に描く（CodeMirror の
        // moveToLineBoundary は assoc -1 のカーソルを返す）。論理行の末尾なら、折り返しの位置ではない
        // （カーソルが複数なら、それぞれ）
        if end {
            let heads: Vec<usize> = std::iter::once(&self.selection)
                .chain(self.extra.iter())
                .map(|s| s.head)
                .filter(|&h| h < self.buffer.line_range(self.buffer.line_of(h)).end)
                .collect();
            self.mark_wrap_before(heads);
        }
    }

    /// Backspace / Delete で消す範囲。画像の中まで消すなら、画像ごと消す
    fn delete_range(&self, sel: Selection, forward: bool, word: bool) -> Range<usize> {
        if !sel.is_empty() {
            return sel.range();
        }
        if !forward
            && !word
            && let Some(pair) = autopair::empty_pair_at(self.buffer.text(), sel.head)
        {
            return pair;
        }
        let to = match (forward, word) {
            (true, false) => self.buffer.next_boundary(sel.head),
            (false, false) => self.buffer.prev_boundary(sel.head),
            (true, true) => self.buffer.next_word(sel.head),
            (false, true) => self.buffer.prev_word(sel.head),
        };
        let to = match self.image_range(to) {
            Some(r) => crate::image::snap_out(&r, to, forward),
            None => to,
        };
        sel.head.min(to)..sel.head.max(to)
    }

    /// 画像だけの行で描いている画像の、本文の範囲（`offset` の行の画像）。
    /// 「記号を表示して編集」で記号を出している行は、文字として扱うので None
    fn image_range(&self, offset: usize) -> Option<Range<usize>> {
        let line_ix = self.buffer.line_of(offset);
        if self
            .image_ui
            .source
            .is_some_and(|p| self.buffer.line_of(p.min(self.buffer.len())) == line_ix)
        {
            return None;
        }
        let line = self.lines.get(line_ix)?;
        if line.table.is_some() || matches!(line.kind, LineKind::Code | LineKind::Fence) {
            return None;
        }
        let col = offset.saturating_sub(line.src);
        // 画像だけの行は、記号を見せる設定でも画像で描く。文の途中の画像は、記号を見せる設定では文字のまま
        let image = match crate::image::image_line_range(&line.text) {
            Some(r) => r,
            None if self.always_marks() => return None,
            None => image_view::inline_image_spans(line)
                .into_iter()
                .map(|(r, _)| r)
                .find(|r| r.start < col && col < r.end)?,
        };
        Some(line.src + image.start..line.src + image.end)
    }

    /// 画像の中へ動いたら、進む向きの端へ押し出す（画像は 1 文字として扱う。Electron 版の atomicRanges）
    fn skip_image(&self, to: usize, forward: bool) -> usize {
        match self.image_range(to) {
            Some(r) => crate::image::snap_out(&r, to, forward),
            None => to,
        }
    }

    pub(super) fn delete_dir(&mut self, forward: bool, word: bool, cx: &mut Context<Self>) {
        if self.has_extra() {
            // 足したカーソルがあれば、どのカーソルでも消す
            let ranges: Vec<Range<usize>> = {
                let (all, _) = self.cursors().sorted();
                all.iter()
                    .map(|s| self.delete_range(*s, forward, word))
                    .collect()
            };
            let mut it = ranges.into_iter();
            return self.edit_each(EditKind::Deleting, true, cx, |_, _| {
                it.next()
                    .filter(|r| !r.is_empty())
                    .map(|r| (r, String::new(), 0))
            });
        }
        let range = self.delete_range(self.selection, forward, word);
        if !range.is_empty() {
            self.edit(range, "", EditKind::Deleting, cx);
        }
    }

    /// 選んでいる範囲の全部（空のカーソルは除き、本文の順）
    pub fn selected_ranges(&self) -> Vec<Range<usize>> {
        let (all, _) = self.cursors().sorted();
        all.iter()
            .filter(|s| !s.is_empty())
            .map(|s| s.range())
            .collect()
    }

    /// 選んでいる文字（足したカーソルの選択も、位置の順に改行でつなぐ）
    pub(super) fn selected_text(&self) -> Option<String> {
        let (all, _) = self.cursors().sorted();
        let parts: Vec<&str> = all
            .iter()
            .filter(|s| !s.is_empty())
            .map(|s| &self.buffer.text()[s.range()])
            .collect();
        (!parts.is_empty()).then(|| parts.join("\n"))
    }

    pub(super) fn save(&mut self, force: bool, cx: &mut Context<Self>) {
        self.request_save(save_state::Req { force, auto: false }, cx);
    }

    /// 保存を頼む。書いている間・ほかの書き込みが同じファイルを書いている間なら、保存待ちにまとめ、終わった後に最新の本文で書く
    /// （R162 の 3。save_state.rs）
    pub(super) fn request_save(&mut self, req: save_state::Req, cx: &mut Context<Self>) {
        match self.saving.request(req) {
            save_state::Start::Now(req) => self.start_save(req, cx),
            save_state::Start::Queued => {}
        }
    }

    /// 保存を始める。本文・frontmatter・基準の更新日時・版を写して、保存のスレッド（save_queue.rs）に書くのを頼み、画面のスレッドは
    /// 待たない。書き終えたら finish_save
    pub(super) fn start_save(&mut self, req: save_state::Req, cx: &mut Context<Self>) {
        let _span = crate::jank::span("保存");
        self.saving.note_kind(req);
        // 画像のファイルのタブは保存しない
        if self.is_image_tab() {
            return;
        }
        if self.readonly {
            // Electron 版の editor.js 191 行と同じ文
            cx.emit(EditorEvent::SaveFailed(
                tr("このファイルは UTF-8 として読めないため、保存できません。\nUTF-8 で保存し直してから編集してください。").into(),
            ));
            return;
        }
        // 新しいメモ: 本文の 1 行目からファイル名を決める（重なれば「名前 (2)」）。決めるのは保存のスレッドで、書く直前に
        //   （並んで書く 2 つの新しいメモが、同じ名前を選んで、後のものが前のものを上書きしないように）
        let new_in = if self.is_new {
            let Some(dir) = self.path.parent().map(|p| p.to_owned()) else {
                cx.emit(EditorEvent::SaveFailed(
                    tr("保存先のフォルダが分かりません").into(),
                ));
                return;
            };
            // テンプレートから作ったメモは、テンプレートで決めた名前にする（使えない文字は除く）
            let stem = match &self.preset_title {
                Some(t) => jade_core::save::file_stem_from_body(t),
                None => jade_core::save::file_stem_from_body(self.buffer.text()),
            };
            Some((dir, stem))
        } else {
            None
        };
        // 貼った画像の一時置き場（貼った画像は、保存のスレッドで、書く前にメモのフォルダの images へ移す）
        let staging = crate::image_store::staging_dir();
        let version = self.buffer.version();
        // 書き始めた時の題（書いている間に題を打ったかを、書き終えたときに見分ける）
        let title_then = self.title_text.clone();
        self.saving.begin(version, req);
        let path = self.path.clone();
        let raw = self.raw_frontmatter.clone();
        let text = self.buffer.text().to_owned();
        let base = if self.is_new {
            None
        } else {
            self.base_updated_ms
        };
        // 前の版は Electron 版と同じ履歴（%APPDATA%\Jade\history）に残す（履歴のスレッドで。history_move::save_memo）。
        //   食い違いの確かめと、版にする前の中身の読み込みは、書く直前に、保存のスレッドで行う
        let written = self.saving.written_flag();
        // 頼んだ時に画面が当て終えていた移動の番号。書く時に、それより後に列で済んだ移動（名前の変更・移動・削除）を当てて、
        //   今の道を引く（save_queue::resolve。古い場所に書いて作り直さない）
        let since = crate::save_queue::applied();
        let done = crate::save_queue::write(move || {
            // E2E のときだけ、わざと panic する（JADE_E2E_PANIC_SAVE。保存のスレッドの仕事の panic を確かめる）
            crate::e2e_outside::panic_once("JADE_E2E_PANIC_SAVE");
            // ファイルを作ってよいのは、新しいメモの最初の保存だけ
            let create = new_in.is_some();
            let now = match new_in {
                Some((dir, stem)) => crate::save_queue::resolve(&dir, since)
                    .map(|dir| jade_core::save::unique_memo_path(&dir, &stem)),
                None => crate::save_queue::resolve(&path, since),
            };
            let Some(path) = now else {
                let missing = SaveError::Io(jade_core::save::missing_text().to_owned());
                return (path, text, Err(missing), None);
            };
            // 本文が参照する貼った画像を、メモのフォルダの images へ移す（移せなくても本文は保存する）。本文が画像を参照する
            //   たびに、メモのフォルダにあるかをディスクで見るので、画面のスレッドではしない（save-prep-stall.test.mjs）
            let image_error = staging
                .as_deref()
                .zip(path.parent())
                .and_then(|(staging, dir)| {
                    crate::image_store::sync_images(&text, staging, dir).err()
                });
            let r = crate::history_move::save_memo(
                &path,
                raw.as_deref(),
                &text,
                base,
                req.force,
                create,
            );
            if r.is_ok() {
                *written
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) =
                    Some(save_state::Written {
                        path: path.clone(),
                        text: text.clone(),
                    });
            }
            (path, text, r, image_error)
        });
        cx.spawn(async move |this, cx| {
            let Ok((path, text, r, image_error)) = done.await else {
                // 保存の仕事が結果を返さずに終わった（panic など）: 書けなかったとして知らせ、書いている印を下ろす
                //   （黙って戻ると、未保存のまま知らせず、以後の保存も積まれるだけで、タブも閉じず、終われなかった）
                let _ = this.update(cx, |e, cx| e.finish_save_gone(cx));
                return;
            };
            let _ = this.update(cx, |e, cx| {
                let wrote = Wrote {
                    version,
                    text,
                    title_then,
                };
                e.finish_save(wrote, path, r, image_error, cx)
            });
        })
        .detach();
    }

    /// 保存を書き終えた（画面のスレッドで）。`wrote` は書いた版・書いた本文・書き始めた時の題。書いた版と今の版が同じときだけ保存済みにする。続けて保存待ちがあれば、最新の本文で書く
    fn finish_save(
        &mut self,
        wrote: Wrote,
        path: std::path::PathBuf,
        saved: Result<(jade_core::save::Saved, Option<crate::history_move::Done>), SaveError>,
        image_error: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let _span = crate::jank::span("保存を書き終えた");
        let Wrote {
            version,
            text,
            title_then,
        } = wrote;
        let (_, again) = self.saving.finish();
        // 貼った画像をメモのフォルダへ移したかもしれないので、表示のための画像の場所を探し直す
        self.image_cache.borrow_mut().clear();
        match saved {
            Ok((saved, kept)) => {
                // 版を残せなかったら、保存できたまま知らせる（errors.log には history_move が残す）
                if let Some(kept) = kept {
                    cx.spawn(async move |this, cx| {
                        if let Ok(Err(e)) = kept.await {
                            let _ = this.update(cx, |_, cx| {
                                cx.emit(EditorEvent::HistoryFailed(crate::i18n::tf!(
                                    "保存しましたが、前の版を履歴に残せませんでした: {e}",
                                    e = e
                                )))
                            });
                        }
                    })
                    .detach();
                }
                // 新しいメモは、保存のスレッドで決めた名前のファイルになった
                if self.is_new {
                    let name = path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    self.file = format!("{}/{name}", self.folder);
                    self.path = path;
                }
                self.base_updated_ms = Some(saved.updated_ms);
                self.saved_at = Some(std::time::Instant::now());
                self.outdated = None;
                self.outdated_dismissed_ms = None;
                // 書いた版と書いた本文で印を落とす（今の本文で落とさない）。書いている間に打っていれば未保存のまま、元に戻して
                //   書いた本文と同じになっていれば保存済み（R164）
                self.buffer.mark_saved_as(version, text);
                // 新しいメモは、決まった名前（本文の 1 行目・重なれば「(2)」）を題の欄に出し、保存済みの題にする（Electron 版の saveMemo）
                if self.is_new {
                    let stem = self
                        .path
                        .file_stem()
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    if self.title_text == title_then {
                        self.set_title_text(&stem, cx);
                    } else {
                        // 書いている間に題を打った: 打った題は残し、保存済みの題（ファイルの名前）だけを覚える。題は未保存のまま、
                        //   保存（名前の変更）で反映する。打った題を、本文の 1 行目から決めた名前で上書きしない
                        self.title_saved = stem;
                    }
                }
                self.is_new = false;
                self.preset_title = None;
                match image_error {
                    Some(e) => cx.emit(EditorEvent::SaveFailed(crate::i18n::tf!(
                        "保存しましたが、{e}",
                        e = e
                    ))),
                    None => cx.emit(EditorEvent::Saved),
                }
            }
            Err(SaveError::Conflict) => cx.emit(EditorEvent::Conflict),
            // Electron 版の editor.js 221 行と同じく、「保存できませんでした。」の後に理由を出す
            Err(e) => cx.emit(EditorEvent::SaveFailed(crate::i18n::tf!(
                "保存できませんでした。\n{e}",
                e = e
            ))),
        }
        // 書いている間に頼まれた保存は、まだ未保存なら、最新の本文で書く
        if let Some(req) = again
            && self.body_dirty()
        {
            self.start_save(req, cx);
        }
        self.settle_saves(cx);
        cx.notify();
    }

    /// 保存の仕事が結果を返さずに終わった（panic など）。未保存のまま「保存できませんでした」と知らせ、書いている印を下ろし、
    /// 保存待ちがあれば続けて書き、待っている人に知らせる
    fn finish_save_gone(&mut self, cx: &mut Context<Self>) {
        let (_, again) = self.saving.finish();
        cx.emit(EditorEvent::SaveFailed(crate::i18n::tf!(
            "保存できませんでした。\n{e}",
            e = crate::save_queue::gone_text()
        )));
        if let Some(req) = again
            && self.body_dirty()
        {
            self.start_save(req, cx);
        }
        self.settle_saves(cx);
        cx.notify();
    }

    /// 書くのも止めるのも無くなったら、待っている人（タブを閉じる・名前の変更など）に知らせる
    pub(super) fn settle_saves(&mut self, cx: &mut Context<Self>) {
        if self.saving.settle() {
            cx.emit(EditorEvent::WriteSettled);
            if self.saving.take_missed_reload() {
                cx.emit(EditorEvent::RereadDisk);
            }
        }
    }

    // ---------- マウス ----------

    pub(super) fn mouse_down(
        &mut self,
        offset: usize,
        shift: bool,
        click_count: usize,
        cx: &mut Context<Self>,
    ) {
        // 押した所が書記素の途中（旗の絵文字の 2 つの字の間など）なら、その頭へ
        let offset = self.buffer.grapheme_floor(offset);
        self.goal_col = None;
        self.goal_x = None;
        // クリックしたら、リンクのプレビュー・/表 のマス目・表のメニューは閉じる
        self.hover_seq += 1;
        self.link_preview = None;
        self.table_pick = None;
        self.table_menu = None;
        self.image_ui.menu = None;
        self.format_menu = None;
        // ドラッグで選ぶ間は、押す前にカーソルがあった行だけ記号を見せ続ける（カーソルが動いても文字が動かないように）
        self.freeze_reveal();
        // 表のセルの上で押した印は、押し直すたびに外す（セルの上で押したときは、呼んだ側が付け直す）
        self.cell_select_from = None;
        if click_count >= 3 {
            // 3 回クリックで行を選ぶ（改行まで）
            let r = self.buffer.line_selection(offset);
            self.extra.clear();
            self.selection = Selection {
                anchor: r.start,
                head: r.end,
            };
            cx.notify();
            return;
        }
        if click_count >= 2 {
            // ダブルクリックで、押した字と同じ種類の続きを選ぶ（CodeMirror の groupAt。空の行では選ばない。R154）
            let r = self.buffer.group_at(offset);
            self.extra.clear();
            self.selection = Selection {
                anchor: r.start,
                head: r.end,
            };
            cx.notify();
            return;
        }
        self.rect_anchor = None;
        // 押しただけでは縦に送らない。押した所は、ふつう画面の中にある（本文の下の空きを押して尻に当てたときは、尻の行が
        //   画面の端に切れていることもあるが、それでも送らない）。行の全部を見せ直すと、行の一部（見出しの上の余白など）が
        //   画面の端に切れていたとき、その分だけ本文が送られた（2026-12-04 のユーザーの報告。cases/click-no-scroll.test.mjs）。
        //   ダブルクリック・3 回クリック・ドラッグも見せ直さない。横（折り返さないとき）は、これまでどおり追う
        self.place_caret(offset, shift);
        self.follow_head_x();
        cx.notify();
    }

    pub(super) fn mouse_drag(&mut self, offset: usize, cx: &mut Context<Self>) {
        let offset = self.buffer.grapheme_floor(offset);
        // Shift+Alt+ドラッグで始めた矩形選択
        if self.rect_anchor.is_some() {
            return self.rect_drag(offset, cx);
        }
        // 本文の欄で押して始めたドラッグだけ、選択を伸ばす（押したときに freeze_reveal で印を付け、離すと外す）。
        // 表のセル・罫線の上で押した後に引いても、前のカーソルの所から選び始めない（Electron 版も選ばない。R167 のレビュー）
        if self.frozen_reveal.is_none() {
            return;
        }
        if self.selection.head != offset {
            self.selection.head = offset;
            // 折り返さないときも、マウスで選ぶ間はカーソルを追って横に送らない（CodeMirror 6 の select.pointer は scrollIntoView
            //   しない）。横は、端にマウスを置いた間の自動スクロール（drag_select.rs の drag_autoscroll）だけで送る
            self.x_checked.set(Some((self.buffer.version(), offset)));
            cx.notify();
        }
    }

    /// 本文の位置にある、秘密の値（`パスワード: 値` の値）
    pub(super) fn secret_at(&self, offset: usize) -> Option<String> {
        let line = self.lines.get(self.buffer.line_of(offset))?;
        if matches!(line.kind, LineKind::Code | LineKind::Fence) {
            return None;
        }
        let r = crate::secrets::secret_value(&line.text)?;
        let col = offset.checked_sub(line.src)?;
        (r.start <= col && col <= r.end).then(|| line.text[r].to_owned())
    }

    /// 本文の位置にある、リンク・タグ
    pub(super) fn span_at(&self, offset: usize) -> Option<SpanKind> {
        let line = &self.lines[self.buffer.line_of(offset)];
        let col = offset - line.src;
        line.spans
            .iter()
            .find(|s| s.range.start <= col && col < s.range.end)
            .map(|s| s.kind.clone())
    }

    /// 本文の位置にある、Ctrl を押さずにクリックだけで開けるリンク・タグ。記号を隠して描いた行のリンク・タグと、
    /// カーソルの行（`revealed`）でない行の、本文に書いた URL（Electron 版は data-href を付ける。livepreview.js 345 行・
    /// wikilink.js 66 行。記号を常に見せる設定でも付ける）。記号を隠す物が無い行は「記号を隠した行」にならないので、
    /// URL だけは行で決めない（R130）
    pub(super) fn click_span_at(
        &self,
        offset: usize,
        concealed: bool,
        revealed: bool,
    ) -> Option<SpanKind> {
        let line = &self.lines[self.buffer.line_of(offset)];
        let col = offset - line.src;
        let span = line
            .spans
            .iter()
            .find(|s| s.range.start <= col && col < s.range.end)?;
        // 本文に書いた URL: 見えている字がそのまま URL（[文字](URL) のリンクは、字が URL でない）
        let bare_url = matches!(&span.kind, SpanKind::Url(u) if line.text.get(span.range.clone()) == Some(u.as_str()));
        (concealed || (bare_url && !revealed)).then(|| span.kind.clone())
    }

    /// マウスの位置が、クリックで開ける所（リンク・タグ・脚注の番号・伏せ字の値）に乗ったかを覚え、ポインターを指の形にする
    /// （style.css 598 行の [data-href]・[data-wiki]、633 行の .cm-fn-ref、815 行の .cm-secret.cm-masked）。
    /// `concealed` は記号を隠して描いた行か、`revealed` はカーソルの行か、`ctrl` は Ctrl を押しているか
    /// （マウスを押したときと同じ条件。click_span_at）
    pub(super) fn hover_pointer(
        &mut self,
        offset: usize,
        concealed: bool,
        revealed: bool,
        ctrl: bool,
        cx: &mut Context<Self>,
    ) {
        let by_click = self.click_span_at(offset, concealed, revealed).is_some()
            || (concealed
                && (self.footnote_at(offset).is_some() || self.secret_at(offset).is_some()));
        let by_ctrl = ctrl
            && (self.span_at(offset).is_some()
                || self.footnote_at(offset).is_some()
                || self.secret_at(offset).is_some());
        let before = self.hover_pointer.on();
        self.hover_pointer.on_line(by_click || by_ctrl, !by_click);
        if self.hover_pointer.on() != before {
            cx.notify();
        }
    }

    /// 編集欄の上で 1 回動き終えた（行の上でなければ指の形を外す）
    pub(super) fn hover_pointer_end(&mut self, cx: &mut Context<Self>) {
        if self.hover_pointer.after_move() {
            cx.notify();
        }
    }

    /// 修飾キーが変わった（Ctrl を離したら、Ctrl だから開けた所の指の形を外す）
    pub(super) fn hover_pointer_modifiers(&mut self, ctrl: bool, cx: &mut Context<Self>) {
        if !ctrl && self.hover_pointer.ctrl_released() {
            cx.notify();
        }
    }

    // ---------- アクション ----------

    pub(super) fn on_move_left(&mut self, _: &MoveLeft, _: &mut Window, cx: &mut Context<Self>) {
        self.horizontal(false, false, false, cx);
    }
    pub(super) fn on_move_right(&mut self, _: &MoveRight, _: &mut Window, cx: &mut Context<Self>) {
        self.horizontal(true, false, false, cx);
    }
    pub(super) fn on_move_up(&mut self, _: &MoveUp, window: &mut Window, cx: &mut Context<Self>) {
        if self.step_completion(-1, cx) {
            return;
        }
        self.vertical(false, false, window, cx);
    }
    pub(super) fn on_move_down(
        &mut self,
        _: &MoveDown,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.step_completion(1, cx) {
            return;
        }
        self.vertical(true, false, window, cx);
    }
    pub(super) fn on_move_home(&mut self, _: &MoveHome, _: &mut Window, cx: &mut Context<Self>) {
        self.line_edge(false, false, cx);
    }
    pub(super) fn on_move_end(&mut self, _: &MoveEnd, _: &mut Window, cx: &mut Context<Self>) {
        self.line_edge(true, false, cx);
    }
    pub(super) fn on_move_word_left(
        &mut self,
        _: &MoveWordLeft,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.horizontal(false, true, false, cx);
    }
    pub(super) fn on_move_word_right(
        &mut self,
        _: &MoveWordRight,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.horizontal(true, true, false, cx);
    }
    pub(super) fn on_move_doc_start(
        &mut self,
        _: &MoveDocStart,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.move_each(false, cx, |_, _| 0);
    }
    pub(super) fn on_move_doc_end(
        &mut self,
        _: &MoveDocEnd,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let end = self.buffer.len();
        self.move_each(false, cx, |_, _| end);
    }
    pub(super) fn on_select_left(
        &mut self,
        _: &SelectLeft,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.horizontal(false, false, true, cx);
    }
    pub(super) fn on_select_right(
        &mut self,
        _: &SelectRight,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.horizontal(true, false, true, cx);
    }
    pub(super) fn on_select_up(
        &mut self,
        _: &SelectUp,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.vertical(false, true, window, cx);
    }
    pub(super) fn on_select_down(
        &mut self,
        _: &SelectDown,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.vertical(true, true, window, cx);
    }
    pub(super) fn on_move_page_up(
        &mut self,
        _: &MovePageUp,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.page(false, false, PAGE_REVEAL_TRIES, window, cx);
    }
    pub(super) fn on_move_page_down(
        &mut self,
        _: &MovePageDown,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.page(true, false, PAGE_REVEAL_TRIES, window, cx);
    }
    pub(super) fn on_select_page_up(
        &mut self,
        _: &SelectPageUp,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.page(false, true, PAGE_REVEAL_TRIES, window, cx);
    }
    pub(super) fn on_select_page_down(
        &mut self,
        _: &SelectPageDown,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.page(true, true, PAGE_REVEAL_TRIES, window, cx);
    }
    pub(super) fn on_select_home(
        &mut self,
        _: &SelectHome,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.line_edge(false, true, cx);
    }
    pub(super) fn on_select_end(&mut self, _: &SelectEnd, _: &mut Window, cx: &mut Context<Self>) {
        self.line_edge(true, true, cx);
    }
    pub(super) fn on_select_word_left(
        &mut self,
        _: &SelectWordLeft,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.horizontal(false, true, true, cx);
    }
    pub(super) fn on_select_word_right(
        &mut self,
        _: &SelectWordRight,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.horizontal(true, true, true, cx);
    }
    pub(super) fn on_select_doc_start(
        &mut self,
        _: &SelectDocStart,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.move_each(true, cx, |_, _| 0);
    }
    pub(super) fn on_select_doc_end(
        &mut self,
        _: &SelectDocEnd,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let end = self.buffer.len();
        self.move_each(true, cx, |_, _| end);
    }
    pub(super) fn on_select_all(&mut self, _: &SelectAll, _: &mut Window, cx: &mut Context<Self>) {
        self.extra.clear();
        self.selection = Selection {
            anchor: 0,
            head: self.buffer.len(),
        };
        // 折り返さないときも、選択の頭（本文の尻）へ横に送らない（CodeMirror 6 の selectAll は scrollIntoView しない）。
        //   描いた後の見張り（check_caret_x）に、もう見たことにする
        self.x_checked
            .set(Some((self.buffer.version(), self.selection.head)));
        cx.notify();
    }
    pub(super) fn on_backspace(&mut self, _: &Backspace, _: &mut Window, cx: &mut Context<Self>) {
        self.delete_dir(false, false, cx);
    }
    pub(super) fn on_delete(&mut self, _: &Delete, _: &mut Window, cx: &mut Context<Self>) {
        self.delete_dir(true, false, cx);
    }
    pub(super) fn on_delete_word_left(
        &mut self,
        _: &DeleteWordLeft,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.delete_dir(false, true, cx);
    }
    pub(super) fn on_delete_word_right(
        &mut self,
        _: &DeleteWordRight,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.delete_dir(true, true, cx);
    }
    pub(super) fn on_newline(&mut self, _: &Newline, _: &mut Window, cx: &mut Context<Self>) {
        if self.accept_completion(cx) {
            return;
        }
        // 表の中では下の行へ。「| 項目 | 値 |」だけの行の末尾なら表にする
        if self.table_enter(cx) {
            return;
        }
        if self.has_extra() {
            // 足したカーソルがあれば、どのカーソルでも改行する（リスト・引用の行なら記号も続ける）
            let code: Vec<bool> = (0..self.lines.len())
                .map(|l| self.is_code_line(l))
                .collect();
            return self.edit_each(EditKind::Other, true, cx, |b, s| {
                let in_code = code.get(b.line_of(s.head)).copied().unwrap_or(false);
                // 番号の振り直しは、ほかのカーソルの編集と重なりうるので、足したカーソルがあるときはしない
                let markup = (s.is_empty() && !in_code)
                    .then(|| lists::on_enter(b.text(), s.head, false))
                    .flatten();
                Some(markup.unwrap_or((s.range(), "\n".to_owned(), 1)))
            });
        }
        // リスト・引用の行なら、次の行にも記号を入れる（記号だけの行なら記号を消して抜ける）
        if self.selection.is_empty() && self.marked.is_none() {
            let head = self.selection.head;
            let range = self.buffer.line_range(self.buffer.line_of(head));
            let start = range.start;
            // 見出しの記号（## ）の直後なら、見出しの上に空の行を足し、見出しはそのまま下へ送る
            // （記号は隠れていて、見出しの左端をクリックするとここに来る。割ると見出しが壊れる）
            if lists::heading_marker_len(&self.buffer.text()[range]) == Some(head - start) {
                return self.edit_with(
                    start..start,
                    "\n",
                    Selection::caret(head + 1),
                    EditKind::Other,
                    cx,
                );
            }
            if !self.is_code_line(self.buffer.line_of(head)) {
                // 行の頭（記号より前）では、記号を続けない（@lezer/markdown の insertNewlineContinueMarkup は、カーソルが
                // 記号より前なら何もせず、ふつうの改行に落ちる。R165）
                let before = &self.buffer.text()[start..head];
                // 箇条書きの記号（チェックの「[ ] 」まで）の途中も、記号より前と同じ
                let in_marker = lists::mark(
                    &self.buffer.text()[self.buffer.line_range(self.buffer.line_of(head))],
                )
                .is_some_and(|(_, end)| head - start < end);
                if before.trim().is_empty() || in_marker {
                    return self.newline_and_indent(cx);
                }
                if let Some((range, text, at)) = lists::on_enter(self.buffer.text(), head, true) {
                    let caret = Selection::caret(range.start + at);
                    return self.edit_with(range, &text, caret, EditKind::Other, cx);
                }
                return self.newline_and_indent(cx);
            }
            // コードの中も、その行の字下げを写す（R165 の残り。言語ごとに 1 段深くする決まりは、まだ持たない）
            return self.newline_and_indent(cx);
        }
        self.insert("\n", EditKind::Typing, cx);
    }

    /// ふつうの改行（Enter で記号を続けないとき・表の外の Shift+Enter。R165）: カーソルの後ろの空白を消し、その行の字下げを
    /// 写す（@codemirror/commands の insertNewlineAndIndent。default_keys::newline_and_indent）。足したカーソル・選択が
    /// あるときは、前と同じく改行だけを入れる。コードの中も字下げを写す（Electron 版は、言語の決まりで `{` の後などは
    /// 1 段深くする。jade-rs はまだ持たず、その行の字下げを写すだけ）
    pub(super) fn newline_and_indent(&mut self, cx: &mut Context<Self>) {
        let head = self.selection.head;
        if self.has_extra() || !self.selection.is_empty() || self.marked.is_some() {
            return self.insert("\n", EditKind::Typing, cx);
        }
        let (range, text, caret) = default_keys::newline_and_indent(&self.buffer, head);
        self.edit_with(range, &text, Selection::caret(caret), EditKind::Typing, cx);
    }

    /// コードブロックの中（囲みの行を含む）の行か。コードの中では、リスト・引用の記号を続けない
    /// （Electron 版の insertNewlineContinueMarkup も FencedCode の中では何もしない）
    fn is_code_line(&self, line: usize) -> bool {
        self.lines
            .get(line)
            .is_some_and(|l| matches!(l.kind, LineKind::Code | LineKind::Fence))
    }
    /// Tab: リストの行なら、行頭に記号の幅だけ字下げして入れ子にする。それ以外は空白 2 つを入れる
    pub(super) fn on_indent(&mut self, _: &Indent, _: &mut Window, cx: &mut Context<Self>) {
        if self.accept_completion(cx) {
            return;
        }
        // 表の中では次のセルへ
        if self.table_tab(true, cx) {
            return;
        }
        self.shift_lines(true, cx);
    }

    /// Shift+Tab: 字下げを戻す（リストの項目は親の項目の記号の位置へ。表の中では前のセルへ、表の下の空の行では
    /// 表の最後のセルへ）。1 行目で、戻す物が無ければ題の欄へ移る（title_focus.rs）
    pub(super) fn on_outdent(&mut self, _: &Outdent, window: &mut Window, cx: &mut Context<Self>) {
        if self.outdent_leaves_top() && self.focus_title(window, cx) {
            return;
        }
        if self.table_tab(false, cx) || self.table_back(window, cx) {
            return;
        }
        self.shift_lines(false, cx);
    }

    /// 選んだ行（無ければカーソルの行）を字下げする / 戻す（indent.rs）
    fn shift_lines(&mut self, indent: bool, cx: &mut Context<Self>) {
        // 複数カーソルなら、それぞれの選択の行で
        self.edit_all(EditKind::Other, cx, |e, sel| {
            let s = indent::shift(e.buffer.text(), sel.anchor, sel.head, indent)?;
            let after = Selection {
                anchor: s.anchor,
                head: s.head,
            };
            Some((s.range, s.text, after))
        });
    }

    pub(super) fn on_undo(&mut self, _: &Undo, _: &mut Window, cx: &mut Context<Self>) {
        if self.readonly || self.locked {
            return;
        }
        if let Some((sel, splice)) = self.buffer.undo() {
            self.set_cursors(sel);
            self.marked = None;
            self.relayout(splice);
            self.reveal_caret();
            cx.emit(EditorEvent::Changed);
            cx.notify();
        }
    }
    pub(super) fn on_redo(&mut self, _: &Redo, _: &mut Window, cx: &mut Context<Self>) {
        if self.readonly || self.locked {
            return;
        }
        if let Some((sel, splice)) = self.buffer.redo() {
            self.set_cursors(sel);
            self.marked = None;
            self.relayout(splice);
            self.reveal_caret();
            cx.emit(EditorEvent::Changed);
            cx.notify();
        }
    }
    /// 閲覧専用で、表のセル・罫線の上で押して始めた選択（表の見た目のままセルの文字を選んでいる）か。
    /// 表の外で押した選択は、Electron 版では CodeMirror が選び、Ctrl+C は原文になるので分ける（R167 の追いレビュー）
    pub(super) fn selecting_cells(&self) -> bool {
        self.cell_select_from == Some(self.selection.anchor)
    }

    pub(super) fn on_copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        // 閲覧専用では表を表の見た目のまま選ぶので、表の中の選択は見た目の文字（セルはタブ区切り）でコピーする
        let in_table =
            (self.readonly || self.locked) && !self.has_extra() && self.selecting_cells();
        let table = in_table
            .then(|| {
                super::shown_text::table_selection_text(
                    &self.lines,
                    self.buffer.text(),
                    self.selection.range(),
                )
            })
            .flatten();
        let t = if let Some(t) = table {
            Some(t)
        } else if self.copy_shown {
            self.shown_selection()
        } else {
            self.selected_text()
        };
        if let Some(t) = t {
            cx.write_to_clipboard(ClipboardItem::new_string(t));
        }
    }
    pub(super) fn on_cut(&mut self, _: &Cut, _: &mut Window, cx: &mut Context<Self>) {
        if self.readonly || self.locked {
            return;
        }
        if let Some(t) = self.selected_text() {
            cx.write_to_clipboard(ClipboardItem::new_string(t));
            if self.has_extra() {
                return self.edit_each(EditKind::Other, true, cx, |_, s| {
                    (!s.is_empty()).then(|| (s.range(), String::new(), 0))
                });
            }
            let r = self.selection.range();
            self.edit(r, "", EditKind::Other, cx);
        }
    }
    pub(super) fn on_paste(&mut self, _: &Paste, _: &mut Window, cx: &mut Context<Self>) {
        let item = cx.read_from_clipboard();
        let Some(text) = item.as_ref().and_then(|i| i.text()) else {
            // 文字が無ければ画像として貼る
            return self.paste_image(item.as_ref(), cx);
        };
        // 改行は LF にそろえる（保存のときに、元のファイルの改行コードに戻す）
        let text = jade_core::textfile::normalize_newlines(&text);
        // 文字を選んで URL を貼ったら、リンクにする
        if self.paste_link(&text, cx) {
            return;
        }
        // Excel・スプレッドシートのセル（タブ区切り）は表にして入れる
        if self.paste_table(&text, cx) {
            return;
        }
        // カーソルと同じ数の行を貼ったときは、1 行ずつ各カーソルへ（CodeMirror と同じ）
        let lines: Vec<&str> = text.split('\n').collect();
        if self.has_extra() && lines.len() == self.extra.len() + 1 {
            let mut it = lines.into_iter();
            return self.edit_each(EditKind::Other, true, cx, |_, s| {
                let t = it.next()?.to_owned();
                let n = t.len();
                Some((s.range(), t, n))
            });
        }
        self.insert(&text, EditKind::Other, cx);
    }
    pub(super) fn on_save(&mut self, _: &Save, _: &mut Window, cx: &mut Context<Self>) {
        self.save(false, cx);
    }
    pub(super) fn on_force_save(&mut self, _: &ForceSave, _: &mut Window, cx: &mut Context<Self>) {
        self.save(true, cx);
    }
}

/// ポインターを指の形にするか（クリックで開ける所に乗っているか）。
/// マウスが動くたびに、行の on_mouse_move が `on_line` を、そのあと編集欄のルートの on_mouse_move が `after_move` を呼ぶ
/// （GPUI は泡の段で、上に描いた子から親へ順に呼ぶ。window.rs の dispatch_mouse_event）。
/// 行の上でない所（最終行の下の空き・図の画像・表の行）へ出たら、`after_move` で外す
#[derive(Debug, Default, Clone, Copy)]
pub(super) struct HoverPointer {
    opens: bool,
    /// Ctrl を押しているから開ける所（記号を見せた行）。Ctrl を離したら外す
    by_ctrl: bool,
    /// この動きで、行の上を通った
    seen: bool,
}

impl HoverPointer {
    pub(super) fn on(&self) -> bool {
        self.opens
    }

    /// 行の上で動いた。`opens` は開ける所か、`by_ctrl` は Ctrl を押しているから開けるのか
    pub(super) fn on_line(&mut self, opens: bool, by_ctrl: bool) {
        self.opens = opens;
        self.by_ctrl = opens && by_ctrl;
        self.seen = true;
    }

    /// 1 回の動きの終わり。行の上を通っていなければ外す。指の形が変わったら true
    pub(super) fn after_move(&mut self) -> bool {
        let left = !std::mem::take(&mut self.seen) && self.opens;
        if left {
            self.opens = false;
        }
        left
    }

    /// Ctrl を離した。Ctrl だから開けた所なら外す。指の形が変わったら true
    pub(super) fn ctrl_released(&mut self) -> bool {
        let left = self.by_ctrl;
        if left {
            self.opens = false;
            self.by_ctrl = false;
        }
        left
    }
}

#[cfg(test)]
mod hover_pointer_tests {
    use super::HoverPointer;

    /// リンクから行でない所へ出たとき・Ctrl を離したときは、指の形を外す
    #[test]
    fn pointer_leaves_with_mouse_and_ctrl() {
        let mut p = HoverPointer::default();
        p.on_line(true, false);
        assert!(!p.after_move());
        assert!(p.on());
        // 行の上を通らずに動いた（最終行の下の空きなど）
        assert!(p.after_move());
        assert!(!p.on());
        // 記号を見せた行で Ctrl を押して乗せ、Ctrl を離した
        p.on_line(true, true);
        p.after_move();
        assert!(p.ctrl_released());
        assert!(!p.on());
        // 記号を隠した行は、Ctrl を離しても開ける
        p.on_line(true, false);
        p.after_move();
        assert!(!p.ctrl_released());
        assert!(p.on());
    }
}
