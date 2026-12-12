//! 行の単位の編集（チェック・行の移動・書式・ブロックの挿入）

use super::*;
use crate::i18n::tr;

impl Editor {
    // ---------- 編集 ----------

    pub(super) fn relayout(&mut self, splice: LineSplice) {
        // 変わった行だけを組み直す（大きいメモで、打つたびに全体を組み直すと 1 打に数十 ms かかった）
        crate::doc_splice::splice_layout(
            Rc::make_mut(&mut self.lines),
            self.buffer.text(),
            splice.old.clone(),
            splice.new_count,
        );
        self.rich = Rc::new(doc::rich_blocks(&self.lines));
        // 畳んだ行の番号を、増えた・減った行の分だけずらす（変わった範囲の中で無くなった行は外す。
        // 残ったものも畳めなくなっていれば、描くときに外す）
        let old = splice.old.clone();
        let diff = splice.new_count as isize - old.len() as isize;
        self.folds.retain_mut(|f| {
            if *f >= old.end {
                *f = (*f as isize + diff) as usize;
                true
            } else {
                *f < old.start || *f < old.start + splice.new_count
            }
        });
        // 折り返さないときの一番広い行の覚えも、行の番号を写す（その行が変われば忘れる。render/hscroll.rs）
        let mut widest = self.widest.get();
        widest.map_lines(splice.old.clone(), splice.new_count);
        self.widest.set(widest);
        // 前の描画の行の配置も、行の番号を写す（R219）。配置は描くたびに作り直すので、書き換えてから次に描くまでは前の描画の
        //   番号のまま残り、Enter で増えた行を引くと、前の描画で同じ番号だった下の行（段落の下の空の行）の配置が返った。
        //   カーソルを実際より下に見積もり、見えているのに本文を送った（段落の途中で Enter）
        map_line_keys(
            &mut self.layouts.borrow_mut(),
            splice.old.clone(),
            splice.new_count,
        );
        // 次に描くまでに書き換えた行も覚える（まだ描いていない新しい行のカーソルの見せ方。input.rs の reveal_caret_from）
        self.edited.set(Some(merge_edited(
            self.edited.get(),
            splice.old.clone(),
            splice.new_count,
        )));
        self.list_state.splice(splice.old, splice.new_count);
        // 中身が変わったら、メモ内の検索の一致も求め直す
        if let Some(f) = &mut self.find {
            f.refind(self.buffer.text());
            f.current = None;
        }
        // 開いたときの本文の位置を覚えているメニュー（表のメニュー・画像のメニュー）は閉じる。本文が変わると位置が古くなり、
        //   項目を押すと字の途中の位置で表を書き換えて落ちた（2.5.0 から。表のメニュー → Ctrl+Z → 項目）。
        //   本文の変わる道はすべてここを通る（補完は update_completion・completion_live が受け持つ）
        self.table_menu = None;
        self.image_ui.menu = None;
        // コピーを押した直後の ✓ も、行の番号で覚えているので消す（押してから 1.2 秒の間に行が増えると、別のセル・別のブロックに出た）
        self.cell_copy_done = None;
        self.copy_done = None;
    }

    // ---------- 折りたたみ ----------

    /// 行の ▾ / ▸ のクリック: 畳む / 開く（本文は書き換えないので、閲覧専用のタブでもできる）
    pub(super) fn toggle_fold(&mut self, line_ix: usize, cx: &mut Context<Self>) {
        if let Some(i) = self.folds.iter().position(|f| *f == line_ix) {
            self.folds.remove(i);
        } else if fold::fold_range(&self.lines, line_ix).is_some() {
            self.folds.push(line_ix);
            // カーソルが隠れる所にあれば、畳んだ行へ出す（そのままだと、描くときにまた開いてしまう）
            self.caret_out_of_fold(line_ix);
        }
        cx.notify();
    }

    /// 畳んだ範囲の中にあるカーソルを、畳んだ行の末尾へ出す
    fn caret_out_of_fold(&mut self, line_ix: usize) {
        let Some(r) = fold::fold_range(&self.lines, line_ix) else {
            return;
        };
        let end = self.buffer.line_range(line_ix).end;
        let inside = |s: &Selection| r.contains(&self.buffer.line_of(s.head));
        if inside(&self.selection) || self.extra.iter().any(inside) {
            self.extra
                .retain(|s| !r.contains(&self.buffer.line_of(s.head)));
            self.selection = Selection::caret(end);
        }
    }

    /// Ctrl+Shift+[: カーソルの行から畳む
    pub(super) fn fold_here(&mut self, cx: &mut Context<Self>) {
        let line = self.buffer.line_of(self.selection.head);
        if !self.folds.contains(&line) && fold::fold_range(&self.lines, line).is_some() {
            self.folds.push(line);
            cx.notify();
        }
    }

    /// Ctrl+Shift+]: カーソルの行の折りたたみを開く
    pub(super) fn unfold_here(&mut self, cx: &mut Context<Self>) {
        let line = self.buffer.line_of(self.selection.head);
        self.folds.retain(|f| *f != line);
        cx.notify();
    }

    /// Ctrl+Alt+[ / ]: すべて畳む / すべて開く
    pub(super) fn fold_all(&mut self, fold: bool, cx: &mut Context<Self>) {
        self.folds = if fold {
            fold::fold_all(&self.lines)
        } else {
            Vec::new()
        };
        if fold {
            for f in self.folds.clone() {
                self.caret_out_of_fold(f);
            }
        }
        cx.notify();
    }

    /// 上下の移動で、隠した行を飛ばした隣の行（無ければ None）
    pub(super) fn visible_neighbor(&self, line: usize, down: bool) -> Option<usize> {
        let hidden = |l: usize| self.hidden.get(l).copied().unwrap_or(false);
        if down {
            (line + 1..self.buffer.line_count()).find(|l| !hidden(*l))
        } else {
            (0..line).rev().find(|l| !hidden(*l))
        }
    }

    /// 位置が隠した行の中なら、隠した範囲の外（進む向きの先）へ出す（左右の矢印で畳んだ所を飛び越える）
    pub(super) fn skip_hidden(&self, pos: usize, forward: bool) -> usize {
        let line = self.buffer.line_of(pos);
        if !self.hidden.get(line).copied().unwrap_or(false) {
            return pos;
        }
        match self.visible_neighbor(line, forward) {
            Some(l) if forward => self.buffer.line_range(l).start,
            Some(l) => self.buffer.line_range(l).end,
            None if forward => self.buffer.len(),
            None => 0,
        }
    }

    /// Ctrl+Enter: 選んだ行（無ければカーソルの行）のチェックリストのチェックを付ける・外す。
    /// 1 つでも外れていれば全部に付け、全部付いていれば全部外す（まとめて 1 回で元に戻せる）。
    /// 複数カーソルなら、それぞれの選択の行で切り替える
    pub(super) fn on_toggle_check(
        &mut self,
        _: &ToggleCheck,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // チェックの行が 1 つも無ければ、下に空行を入れる（Electron 版の format.js 254 行の toggleTasks が false を返し、
        // CodeMirror の defaultKeymap の Mod-Enter = insertBlankLine に落ちる。R153）
        let any_box = std::iter::once(self.selection)
            .chain(self.extra.iter().copied())
            .any(|s| self.plan_toggle_check(s).is_some());
        if !any_box {
            return self.edit_all(EditKind::Other, cx, |e, sel| Some(e.plan_blank_line(sel)));
        }
        self.edit_all(EditKind::Other, cx, |e, sel| e.plan_toggle_check(sel));
    }

    /// Ctrl+Enter（チェックの行でないとき）: 選択の終わりの行の尻に、改行とその行の字下げを入れて移る
    /// （@codemirror/commands dist/index.js 1537 行 insertBlankLine = newlineAndIndent(true)。字下げは、その行の頭の
    /// 空白を列で数えて空白にする。Markdown には字下げの決まりが無いので、CodeMirror もそうする）
    fn plan_blank_line(&self, sel: Selection) -> (Range<usize>, String, Selection) {
        let end = self
            .buffer
            .line_range(self.buffer.line_of(sel.range().end))
            .end;
        let line = &self.buffer.text()[self.buffer.line_range(self.buffer.line_of(end))];
        let indent: usize = line
            .chars()
            .take_while(|c| *c == ' ' || *c == '\t')
            .map(|c| if c == '\t' { 4 } else { 1 })
            .sum();
        let text = format!("\n{}", " ".repeat(indent));
        let caret = end + text.len();
        (end..end, text, Selection::caret(caret))
    }

    fn plan_toggle_check(&self, sel: Selection) -> Option<(Range<usize>, String, Selection)> {
        let (first, last, _) = self.lines_of(sel);
        let boxes: Vec<(usize, bool)> = (first..=last)
            .filter_map(|l| {
                let range = self.buffer.line_range(l);
                lists::checkbox(&self.buffer.text()[range.clone()])
                    .map(|(at, on)| (range.start + at, on))
            })
            .collect();
        if boxes.is_empty() {
            return None;
        }
        let check = boxes.iter().any(|(_, on)| !on);
        let mark = if check { "x" } else { " " };
        // 1 文字ずつ置き換える（文字数が変わらないので、位置も選択もずれない）
        let start = boxes[0].0;
        let end = boxes[boxes.len() - 1].0 + 1;
        let mut text = self.buffer.text()[start..end].to_owned();
        for (at, _) in &boxes {
            text.replace_range(at - start..at - start + 1, mark);
        }
        Some((start..end, text, sel))
    }

    /// ライブプレビューの ☐ / ☑ をクリックしたとき: その行のチェックを切り替える（カーソルは動かさない）
    pub(super) fn toggle_check_line(&mut self, line_ix: usize, cx: &mut Context<Self>) {
        let range = self.buffer.line_range(line_ix);
        let Some((at, on)) = lists::checkbox(&self.buffer.text()[range.clone()]) else {
            return;
        };
        let at = range.start + at;
        let sel = self.selection;
        self.edit_with(
            at..at + 1,
            if on { " " } else { "x" },
            sel,
            EditKind::Other,
            cx,
        );
    }

    /// 選んだ行（無ければカーソルの行）の、最初の行・最後の行と、最初の行の先頭から最後の行の末尾（改行を含まない）
    pub(super) fn lines_of(&self, sel: Selection) -> (usize, usize, Range<usize>) {
        let r = sel.range();
        let (first, last) = self.buffer.selected_lines(r);
        let span = self.buffer.line_range(first).start..self.buffer.line_range(last).end;
        (first, last, span)
    }

    fn shifted(sel: Selection, delta: isize) -> Selection {
        Selection {
            anchor: sel.anchor.saturating_add_signed(delta),
            head: sel.head.saturating_add_signed(delta),
        }
    }

    /// Alt+↑↓: 選んだ行を、上か下の行と入れ替える（複数カーソルなら、それぞれの行を）
    pub(super) fn move_lines(&mut self, down: bool, cx: &mut Context<Self>) {
        // 表の中では、表の行を入れ替える
        if self.table_move_row(down, cx) {
            return;
        }
        if self.readonly || self.locked {
            return;
        }
        let before = self.cursors();
        let (all, main_ix) = before.sorted();
        let Some((edits, mut moved)) = plan_line_moves(&self.buffer, &all, down) else {
            return;
        };
        let main = moved.remove(main_ix);
        let after = Cursors { main, extra: moved }.normalize();
        self.try_replace_many(edits, before, after, EditKind::Other, cx);
    }

    /// Shift+Alt+↑↓: 選んだ行を複製する（下に複製するとカーソルは下の方へ。複数カーソルなら、それぞれの行を）
    pub(super) fn duplicate_lines(&mut self, down: bool, cx: &mut Context<Self>) {
        // 表の中では、下 / 上に行を足す
        let op = if down {
            table_edit::TableOp::RowBelow
        } else {
            table_edit::TableOp::RowAbove
        };
        if self.table_op(op, cx) {
            return;
        }
        self.edit_all(EditKind::Other, cx, |e, sel| {
            let (_, _, span) = e.lines_of(sel);
            let block = &e.buffer.text()[span.clone()];
            let after = if down {
                Self::shifted(sel, block.len() as isize + 1)
            } else {
                sel
            };
            Some((span, format!("{block}\n{block}"), after))
        });
    }

    /// Ctrl+Shift+K: 選んだ行を削除する（複数カーソルなら、それぞれの行を）
    pub(super) fn delete_lines(&mut self, cx: &mut Context<Self>) {
        self.edit_all(EditKind::Other, cx, |e, sel| {
            let (_, last, span) = e.lines_of(sel);
            let not_last = last + 1 < e.buffer.line_count();
            // 後ろの改行も一緒に消す。最後の行なら前の改行を消す
            let range = if not_last {
                span.start..span.end + 1
            } else {
                span.start.saturating_sub(1)..span.end
            };
            // カーソルは、消す前に 1 行下の同じ列へ動かしてから、消した分をずらした所（@codemirror/commands dist/index.js
            // deleteLine の moveVertically(range, true)）。最後の行なら、下が無いので本文の尻 = 前の行の尻（R158）
            let caret = if not_last {
                let col = e.buffer.column_of(sel.head);
                let below = e.buffer.offset_in_line(last + 1, col);
                below - (range.end - range.start)
            } else {
                range.start
            };
            Some((range, String::new(), Selection::caret(caret)))
        });
    }

    /// 選んだ行（無ければカーソルの行）の頭の書式（見出し・リスト）を変える。まとめて 1 回で元に戻せる
    pub(super) fn line_format(&mut self, format: lists::LineFormat, cx: &mut Context<Self>) {
        self.edit_all(EditKind::Other, cx, |e, sel| {
            let (_, _, span) = e.lines_of(sel);
            plan_line_format(e.buffer.text(), span, sel, format)
        });
    }

    /// 選んだ文字を記号で囲む（太字 `**` など）。すでに囲まれていれば外す。
    /// 選んでいなければ、記号を 2 つ入れてカーソルをその間に置く（複数カーソルなら、それぞれの選択で）
    pub(super) fn toggle_wrap(&mut self, mark: &str, cx: &mut Context<Self>) {
        self.edit_all(EditKind::Other, cx, |e, sel| Some(e.plan_wrap(sel, mark)));
    }

    fn plan_wrap(&self, sel: Selection, mark: &str) -> (Range<usize>, String, Selection) {
        let (range, text, after) = plan_inline(self.buffer.text(), sel.range(), mark);
        let after = Selection {
            anchor: after.start,
            head: after.end,
        };
        (range, text, after)
    }

    /// Ctrl+K: 選んだ文字を `[文字](url)` にする（URL を選んでいれば `[](URL)`。複数カーソルなら、それぞれの選択で）
    pub(super) fn insert_link(&mut self, cx: &mut Context<Self>) {
        self.edit_all(EditKind::Other, cx, |e, s| {
            let r = s.range();
            let (text, sel) = link::insert_link(&e.buffer.text()[r.clone()]);
            let after = Selection {
                anchor: r.start + sel.start,
                head: r.start + sel.end,
            };
            Some((r, text, after))
        });
    }

    /// 文字を選んで URL を貼ったら、`[選んだ文字](URL)` にする（Obsidian・Notion・GitHub と同じ）。
    /// すべての選択が 1 行の中にあり、コードの中でないときだけ。リンクにしたら true
    pub(super) fn paste_link(&mut self, pasted: &str, cx: &mut Context<Self>) -> bool {
        if self.readonly || self.locked {
            return false;
        }
        let (all, _) = self.cursors().sorted();
        let mut links = Vec::with_capacity(all.len());
        for s in &all {
            let r = s.range();
            if self.in_code_at(r.start) {
                return false;
            }
            match link::paste_url_over(&self.buffer.text()[r], pasted) {
                Some(t) => links.push(t),
                None => return false,
            }
        }
        let mut it = links.into_iter();
        self.edit_each(EditKind::Other, true, cx, |_, s| {
            let t = it.next()?;
            let n = t.len();
            Some((s.range(), t, n))
        });
        true
    }

    /// コードブロックの右上のコピーボタン: 中身（`first` は中身の 1 行目）をコピーする
    /// `{{変数}}` があれば、値を聞いてからコピーする
    pub(super) fn copy_code_block(
        &mut self,
        first: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let text = crate::doc::code_block_text(&self.lines, first);
        // 値を聞かずにコピーしたら、ボタンを 1.2 秒だけ強調色の ✓ にする（Electron 版の util.js の copyWithFeedback）
        if !crate::vars::has_vars(&text) {
            self.copy_done = Some(first);
            cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(1200))
                    .await;
                let _ = this.update(cx, |this, cx| {
                    if this.copy_done == Some(first) {
                        this.copy_done = None;
                        cx.notify();
                    }
                });
            })
            .detach();
        }
        self.copy_with_vars(text, window, cx);
    }

    /// 表のセルの値をコピーする（`line`・`col` はセルの行と列）。値を聞かずにコピーしたら、ボタンを 1.2 秒だけ
    /// 強調色の ✓ にする（コードブロックのコピーと同じ。Electron 版の util.js の copyWithFeedback）
    pub(super) fn copy_cell(
        &mut self,
        line: usize,
        col: usize,
        value: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !crate::vars::has_vars(&value) {
            self.cell_copy_done = Some((line, col));
            cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(1200))
                    .await;
                let _ = this.update(cx, |this, cx| {
                    if this.cell_copy_done == Some((line, col)) {
                        this.cell_copy_done = None;
                        cx.notify();
                    }
                });
            })
            .detach();
        }
        self.copy_with_vars(value, window, cx);
    }

    /// 本文の位置にある脚注の参照 `[^名前]` の名前（記号の上も含む）
    pub(super) fn footnote_at(&self, offset: usize) -> Option<String> {
        let line = self.lines.get(self.buffer.line_of(offset))?;
        let col = offset.saturating_sub(line.src);
        line.inline.iter().find_map(|(r, k)| match k {
            // 名前の前の [^ と後ろの ] の上も、同じ脚注とみなす
            crate::inline::Inline::Footnote(label)
                if r.start.saturating_sub(2) <= col && col <= r.end + 1 =>
            {
                Some(label.clone())
            }
            _ => None,
        })
    }

    /// 脚注の説明の行（行頭の `[^名前]:`）へカーソルを移す。無ければ知らせる（Electron 版と同じ）
    pub(super) fn jump_to_footnote(&mut self, label: &str, cx: &mut Context<Self>) {
        match crate::inline::find_footnote_def(self.buffer.text(), label) {
            Some(r) => {
                // 戻る（Alt+←）で番号の所へ戻れるように（Electron 版の footnote.js の recordJump）
                cx.emit(EditorEvent::Jumped {
                    from: self.selection.head,
                    to: r.end,
                });
                self.move_to(r.end, false, cx);
                self.scroll_to_offset(r.end, cx);
            }
            None => cx.emit(EditorEvent::Notice(crate::i18n::tf!(
                "脚注「{label}」の説明（行頭の [^{label}]: ）がありません",
                label = label
            ))),
        }
    }

    /// 本文の位置がコードの中か（コードブロック・インラインコード）
    fn in_code_at(&self, offset: usize) -> bool {
        let Some(line) = self.lines.get(self.buffer.line_of(offset)) else {
            return false;
        };
        let col = offset.saturating_sub(line.src);
        matches!(line.kind, LineKind::Code | LineKind::Fence)
            || line
                .inline
                .iter()
                .any(|(r, k)| *k == crate::inline::Inline::Code && r.start <= col && col < r.end)
    }

    /// `/` コマンドで選んだ書式を入れる
    pub(super) fn run_slash(&mut self, action: slash::SlashAction, cx: &mut Context<Self>) {
        use slash::SlashAction as A;
        match action {
            A::Wrap(mark) => self.toggle_wrap(mark, cx),
            A::Link => self.insert_link(cx),
            A::Line(format) => self.line_format(format, cx),
            A::Quote => self.toggle_quote(cx),
            A::CodeBlock(lang) => {
                // 開きの ``` の次の行（中身の行）にカーソルを置く
                let fence = format!("```{lang}\n");
                let at = fence.len();
                self.insert_block(&format!("{fence}\n```"), at..at, cx)
            }
            A::WikiLink => self.insert("[[", EditKind::Other, cx),
            // 最初のセルの中にカーソルを置く
            // 大きさ（列 × 行）を選ぶマス目を出す（Electron 版と同じ）
            A::Table => self.open_table_pick(cx),
            A::Rule => self.insert_block("---\n", 4..4, cx),
            A::FileLinks => self.pick_files(false, cx),
            A::Image => self.pick_files(true, cx),
            A::Date => {
                let date = crate::clock::now().map(|t| t.date()).unwrap_or_default();
                self.insert(&date, EditKind::Other, cx);
            }
            A::Var => {
                // {{名前}} を入れて「名前」を選ぶ（続けて打てば置き換わる）
                let r = self.selection.range();
                let name = Some(&self.buffer.text()[r.clone()])
                    .filter(|s| !s.is_empty() && !s.contains('\n'))
                    .unwrap_or(tr("名前"))
                    .to_owned();
                let after = Selection {
                    anchor: r.start + 2,
                    head: r.start + 2 + name.len(),
                };
                self.edit_with(r, &format!("{{{{{name}}}}}"), after, EditKind::Other, cx);
            }
        }
    }

    /// 行頭の `> ` を付ける・外す（カーソルのある行）
    pub(super) fn toggle_quote(&mut self, cx: &mut Context<Self>) {
        // 複数カーソルなら、それぞれのカーソルの行で
        self.edit_all(EditKind::Other, cx, |e, sel| {
            let head = sel.head;
            let start = e.buffer.line_range(e.buffer.line_of(head)).start;
            if e.buffer.text()[start..].starts_with("> ") {
                let after = Selection::caret(head.saturating_sub(2).max(start));
                Some((start..start + 2, String::new(), after))
            } else {
                Some((start..start, "> ".to_owned(), Selection::caret(head + 2)))
            }
        });
    }

    /// 段落の塊（表・区切り線・コードブロック）を入れる。今の行が空ならその行に、
    /// 文字があれば次に空行を挟んで入れ、`sel`（入れた文字の中の位置）を選ぶ（Electron 版の insertBlock と同じ）
    pub(super) fn insert_block(&mut self, text: &str, sel: Range<usize>, cx: &mut Context<Self>) {
        let line_ix = self.buffer.line_of(self.selection.head);
        let line = self.buffer.line_range(line_ix);
        let empty = self.buffer.text()[line.clone()].trim().is_empty();
        let prev_has_text = line_ix > 0
            && !self.buffer.text()[self.buffer.line_range(line_ix - 1)]
                .trim()
                .is_empty();
        let before = match (empty, prev_has_text) {
            (false, _) => "\n\n",
            (true, true) => "\n",
            (true, false) => "",
        };
        let from = if empty { line.start } else { line.end };
        let start = from + before.len();
        let after = Selection {
            anchor: start + sel.start,
            head: start + sel.end,
        };
        self.edit_with(
            from..line.end,
            &format!("{before}{text}"),
            after,
            EditKind::Other,
            cx,
        );
    }
}

/// Alt+↑↓ の編集を作る。`all` は位置の順に並べた選択で、返す選択も同じ順。
// ---------- CodeMirror の既定のキー（R47。決め方は default_keys.rs） ----------
impl Editor {
    /// Ctrl+U / Alt+U: 選択の取り消し・やり直し。本文を書き換えてから選択を動かしていなければ、
    /// 本文の取り消し・やり直しになる（CodeMirror の undoSelection・redoSelection と同じ）
    pub(super) fn undo_selection(
        &mut self,
        redo: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let now = self.cursors();
        let back = if redo {
            self.selection_history.redo(&now)
        } else {
            self.selection_history.undo(&now)
        };
        match back {
            Some(c) => {
                self.completion = None;
                self.set_cursors(c);
                self.reveal_caret();
                cx.notify();
            }
            None if redo => self.on_redo(&Redo, window, cx),
            None => self.on_undo(&Undo, window, cx),
        }
    }

    /// Alt+L: 選んだ行を、次の行の頭まで選ぶ（どのカーソルでも）
    pub(super) fn select_line(&mut self, cx: &mut Context<Self>) {
        let (all, main_ix) = self.cursors().sorted();
        let mut lines: Vec<Selection> = all
            .iter()
            .map(|s| {
                let r = default_keys::line_block(&self.buffer, s.range());
                Selection {
                    anchor: r.start,
                    head: r.end,
                }
            })
            .collect();
        let main = lines.remove(main_ix);
        self.completion = None;
        self.set_cursors(Cursors { main, extra: lines });
        self.reveal_caret();
        cx.notify();
    }

    /// Ctrl+] / Ctrl+[: 選んだ行の字下げを 1 単位（空白 2 つ）増やす・減らす
    pub(super) fn reindent_lines(&mut self, more: bool, cx: &mut Context<Self>) {
        self.edit_all(EditKind::Other, cx, |e, sel| {
            let edits = default_keys::reindent(&e.buffer, sel.range(), more);
            let (range, text) = default_keys::merge(e.buffer.text(), &edits)?;
            let after = Selection {
                anchor: default_keys::map_pos(&edits, sel.anchor, true),
                head: default_keys::map_pos(&edits, sel.head, true),
            };
            Some((range, text, after))
        });
    }

    /// Ctrl+Shift+\: 隣の括弧の、対の括弧へ動く
    pub(super) fn cursor_matching_bracket(&mut self, cx: &mut Context<Self>) {
        // どのカーソルにも対の括弧が無ければ、何もしない（選択を保つ。@codemirror/commands の toMatchingBracket は
        // 見つからなければ false を返す。R159）
        let found = std::iter::once(self.selection)
            .chain(self.extra.iter().copied())
            .any(|s| default_keys::matching_bracket(self.buffer.text(), s.head).is_some());
        if !found {
            return;
        }
        self.move_each(false, cx, |e, s| {
            default_keys::matching_bracket(e.buffer.text(), s.head).unwrap_or(s.head)
        });
    }

    /// Ctrl+/（行ごと）・Shift+Alt+A（選んだ範囲）: `<!-- -->` で囲む・外す
    pub(super) fn toggle_comment(&mut self, by_line: bool, cx: &mut Context<Self>) {
        if self.readonly || self.locked {
            self.locked_input(cx);
            return;
        }
        let before = self.cursors();
        let (all, main_ix) = before.sorted();
        let ranges: Vec<Range<usize>> = if by_line {
            let sels: Vec<Range<usize>> = all.iter().map(|s| s.range()).collect();
            default_keys::comment_line_ranges(&self.buffer, &sels)
        } else {
            all.iter().map(|s| s.range()).collect()
        };
        let edits = default_keys::toggle_block_comment(self.buffer.text(), &ranges);
        if edits.is_empty() {
            return;
        }
        // 選択は、空なら記号の前に、範囲なら囲んだ中身を選ぶ（CodeMirror の SelectionRange.map）
        let map = |s: &Selection| {
            if s.is_empty() {
                return Selection::caret(default_keys::map_pos(&edits, s.head, false));
            }
            let r = s.range();
            let (from, to) = (
                default_keys::map_pos(&edits, r.start, true),
                default_keys::map_pos(&edits, r.end, false),
            );
            if s.head >= s.anchor {
                Selection {
                    anchor: from,
                    head: to,
                }
            } else {
                Selection {
                    anchor: to,
                    head: from,
                }
            }
        };
        let mut moved: Vec<Selection> = all.iter().map(map).collect();
        let main = moved.remove(main_ix);
        let after = Cursors { main, extra: moved }.normalize();
        self.try_replace_many(edits, before, after, EditKind::Other, cx);
    }
}

/// 選んだ行（`span`。最初の行の頭から最後の行の末尾まで）の頭の書式を変える置き換えと、変えた後の選択。
/// 選択は、行ごとの書き換えに沿って写す（Electron 版の format.js の toggleLinePrefix は `state.selection.map(changes, 1)`。
/// 選んだ範囲は保ち、行の頭のカーソルは付けた記号の後ろへ）。前は「塊の末尾からの距離」で決めていて、カーソルが最後の行に
/// 無いと、前の行に足した記号の分だけずれて字の途中を指し、落ちた（R109）。変わらなければ None
fn plan_line_format(
    text: &str,
    span: Range<usize>,
    sel: Selection,
    format: lists::LineFormat,
) -> Option<(Range<usize>, String, Selection)> {
    let mut edits: Vec<(Range<usize>, String)> = Vec::new();
    let mut at = span.start;
    for old in text[span.clone()].split('\n') {
        let new = lists::apply_line_format(old, format);
        if new != old {
            // 頭と末尾のそろう所を除いた所だけを置き換える（字の境で。行の中の位置を保つため）
            let (head, tail) = common_affixes(old, &new);
            edits.push((
                at + head..at + old.len() - tail,
                new[head..new.len() - tail].to_owned(),
            ));
        }
        at += old.len() + 1;
    }
    let (range, replaced) = default_keys::merge(text, &edits)?;
    let after = Selection {
        anchor: default_keys::map_pos(&edits, sel.anchor, true),
        head: default_keys::map_pos(&edits, sel.head, true),
    };
    Some((range, replaced, after))
}

/// `a` と `b` の、頭のそろう長さと末尾のそろう長さ（字の境で数え、重ならない）
fn common_affixes(a: &str, b: &str) -> (usize, usize) {
    let head: usize = a
        .chars()
        .zip(b.chars())
        .take_while(|(x, y)| x == y)
        .map(|(x, _)| x.len_utf8())
        .sum();
    let room = a.len().min(b.len()) - head;
    let tail: usize = a[head..]
        .chars()
        .rev()
        .zip(b[head..].chars().rev())
        .take_while(|(x, y)| x == y)
        .map(|(x, _)| x.len_utf8())
        .scan(0, |n, l| {
            *n += l;
            (*n <= room).then_some(l)
        })
        .sum();
    (head, tail)
}

/// 隣り合う行・同じ行の選択は 1 つの塊にまとめ、塊ごとに上（`down` なら下）の行と入れ替える
/// （CodeMirror の selectedLineBlocks と同じ。1 行ずつ動かすと編集の範囲が重なり、片方しか動かない）。
/// 文書の端にある塊は動かさない。どれも動かなければ None
#[allow(clippy::type_complexity)]
fn plan_line_moves(
    buf: &Buffer,
    all: &[Selection],
    down: bool,
) -> Option<(Vec<(Range<usize>, String)>, Vec<Selection>)> {
    // 塊: (最初の行, 最後の行, 含む選択の番号の範囲)
    let mut blocks: Vec<(usize, usize, Range<usize>)> = Vec::new();
    for (i, s) in all.iter().enumerate() {
        let r = s.range();
        let (first, last) = buf.selected_lines(r);
        match blocks.last_mut() {
            Some(b) if first <= b.1 + 1 => {
                b.1 = b.1.max(last);
                b.2.end = i + 1;
            }
            _ => blocks.push((first, last, i..i + 1)),
        }
    }
    let text = buf.text();
    let mut edits = Vec::new();
    let mut moved = all.to_vec();
    for (first, last, sels) in blocks {
        let span = buf.line_range(first).start..buf.line_range(last).end;
        let block = &text[span.clone()];
        // 入れ替える隣の行。置き換えの前後で長さは変わらないので、ほかの塊の位置はずれない
        let (range, replaced, shift) = if down {
            if last + 1 >= buf.line_count() {
                continue;
            }
            let next = buf.line_range(last + 1);
            let next_text = &text[next.clone()];
            let shift = next_text.len() as isize + 1;
            (span.start..next.end, format!("{next_text}\n{block}"), shift)
        } else {
            if first == 0 {
                continue;
            }
            let prev = buf.line_range(first - 1);
            let prev_text = &text[prev.clone()];
            let shift = -(prev_text.len() as isize + 1);
            (prev.start..span.end, format!("{block}\n{prev_text}"), shift)
        };
        edits.push((range, replaced));
        // 選択の終わりが、塊に含めない次の行の頭（最後の空の行なら本文の末尾）にあると、ずらした先が本文の外になる。
        //   本文の長さは変わらないので、その長さで抑える（@codemirror/commands の moveLine も Math.min(doc.length, …)。
        //   dist/index.js 1415 行。抑えないと、行の数え直しが範囲の外を切り出して落ちた。R105）
        let len = buf.len();
        for s in &mut moved[sels] {
            let t = Editor::shifted(*s, shift);
            *s = Selection {
                anchor: t.anchor.min(len),
                head: t.head.min(len),
            };
        }
    }
    (!edits.is_empty()).then_some((edits, moved))
}

/// 選んだ範囲 `r` を記号 `mark`（`**` `*` `` ` `` `~~`）で囲む・外すときの、置き換える範囲・入れる文字・後で選ぶ範囲。
/// Electron 版の format.js 37〜60 行の toggleInlineRange と同じ
fn plan_inline(text: &str, r: Range<usize>, mark: &str) -> (Range<usize>, String, Range<usize>) {
    let n = mark.len();
    let ch = mark.as_bytes()[0];
    // 選んだ範囲の外側に記号がある（**太字** の「太字」だけを選んだとき）。空の選択でも見る（**|** で Ctrl+B を押すと消える）
    let outside = run_len(text, r.start, ch, false).min(run_len(text, r.end, ch, true));
    if outside >= n && has_inline_mark(mark, outside) {
        return (
            r.start - n..r.end + n,
            text[r.clone()].to_owned(),
            r.start - n..r.end - n,
        );
    }
    // 選んだ範囲の内側（両端）に記号がある（**太字** 全体を選んだとき）
    let inside = run_len(text, r.start, ch, true).min(run_len(text, r.end, ch, false));
    if r.len() >= 2 * n && inside >= n && has_inline_mark(mark, inside) {
        return (
            r.clone(),
            text[r.start + n..r.end - n].to_owned(),
            r.start..r.end - 2 * n,
        );
    }
    // 付ける: 行ごとに、行頭の記号と前後の空白を除いた所を囲む
    let segs = wrap_segments(text, r.clone());
    let (Some(first), Some(last)) = (segs.first(), segs.last()) else {
        return (
            r.clone(),
            format!("{mark}{}{mark}", &text[r.clone()]),
            r.start + n..r.end + n,
        );
    };
    let span = first.start..last.end;
    let mut out = String::with_capacity(span.len() + 2 * n * segs.len());
    let mut at = span.start;
    for s in &segs {
        out.push_str(&text[at..s.start]);
        out.push_str(mark);
        out.push_str(&text[s.clone()]);
        out.push_str(mark);
        at = s.end;
    }
    // 選ぶのは、囲んだ文字の最初から最後まで（変わった後の位置。それより前に足した記号の分だけずれる）
    let after = first.start + n..last.end + n * (segs.len() * 2 - 1);
    (span, out, after)
}

/// `pos` から同じ字 `ch` が並ぶ数（3 まで。`forward` なら後ろへ、でなければ前へ数える。format.js 30 行の runLength）
fn run_len(text: &str, pos: usize, ch: u8, forward: bool) -> usize {
    let b = text.as_bytes();
    (0..3)
        .take_while(|&i| {
            let at = if forward {
                Some(pos + i)
            } else {
                pos.checked_sub(i + 1)
            };
            at.and_then(|at| b.get(at)) == Some(&ch)
        })
        .count()
}

/// 記号の字の並び `run` 個で囲まれているとき、その中に `mark` の装飾が含まれるか（format.js 24 行の hasInlineMark）。
/// `*` と `_` は 1 個 = 斜体、2 個 = 太字、3 個 = 太字＋斜体なので、斜体は奇数個のときだけ含む
/// （**太字** の中の文字を選んで Ctrl+I を押したとき、太字の * を斜体と見なして外さないように）
fn has_inline_mark(mark: &str, run: usize) -> bool {
    match mark {
        "*" | "_" => run % 2 == 1,
        _ => run >= mark.len(),
    }
}

/// 装飾の記号で囲む所（選んだ範囲を行ごとに分けたもの。format.js 70〜87 行の wrapSegments）。
/// 前後の空白は囲まない（閉じの記号の前が空白だと装飾にならない）。行頭の記号（字下げ・箇条書き・見出し・引用）は
/// 囲まない（記号ごと囲むと箇条書きが崩れる）。装飾は行をまたげないので、複数行なら行ごとに囲み、空の行は飛ばす
fn wrap_segments(text: &str, r: Range<usize>) -> Vec<Range<usize>> {
    // format.js 204 行の LINE_PREFIX
    static PREFIX: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"^(\s*)(#{1,6}\s+|[-*+]\s+\[[ xX]\]\s+|[-*+]\s+|\d+[.)]\s+|>\s?)?")
            .expect("正しい正規表現")
    });
    if r.is_empty() {
        return Vec::new();
    }
    let mut segs = Vec::new();
    let mut line_start = text[..r.start].rfind('\n').map_or(0, |i| i + 1);
    while line_start <= r.end {
        let line_end = text[line_start..]
            .find('\n')
            .map_or(text.len(), |i| line_start + i);
        let line = &text[line_start..line_end];
        let prefix = PREFIX.find(line).map_or(0, |m| m.end());
        let from = r.start.max(line_start + prefix);
        let to = r.end.min(line_end);
        if from < to {
            let inner = &text[from..to];
            let trimmed = inner.trim_start();
            let from = from + inner.len() - trimmed.len();
            let to = from + trimmed.trim_end().len();
            if from < to {
                segs.push(from..to);
            }
        }
        line_start = line_end + 1;
    }
    segs
}

/// 次に描くまでに書き換えた行の範囲（今の行の番号の [始め, 終わり)）に、`old` の行を `new_count` 行にした書き換えを足す。
/// 3 つ目は、描いた後の 1 回だけの書き換えが、1 行を 2 行に分けたものか
fn merge_edited(
    prev: Option<(usize, usize, bool)>,
    old: Range<usize>,
    new_count: usize,
) -> (usize, usize, bool) {
    let (start, end) = (old.start, old.start + new_count);
    let Some((s, e, _)) = prev else {
        // 1 行を 2 行に分けた（Enter）だけなら、上の行の前の描画の配置から、新しい行の所を見積もれる
        return (start, end, old.len() == 1 && new_count == 2);
    };
    // 前に覚えた範囲を、今の書き換えの後の行の番号に写し、合わせる（2 回目からは、分けた書き換えとはみなさない）
    let diff = new_count as isize - old.len() as isize;
    let shift = |x: usize| (x as isize + diff) as usize;
    let s = if s >= old.end { shift(s) } else { s.min(start) };
    let e = if e >= old.end {
        shift(e)
    } else if e <= start {
        e
    } else {
        end
    };
    (s.min(start), e.max(end), false)
}

/// 行の番号を鍵にした覚え（前の描画の行の配置）を、`old` の行を `new_count` 行に組み直した後の番号に写す。後ろの行は
/// 増えた・減った分だけずらし、範囲の中の行は忘れる。範囲の頭の行だけは残す（書き換えた所より前の字は、同じ所にある。
/// その行で打った字の後ろは配置に無いので、カーソルを見せる処理は、描いた後の確かめに任せる。R218）
fn map_line_keys<V>(map: &mut HashMap<usize, V>, old: Range<usize>, new_count: usize) {
    *map = std::mem::take(map)
        .into_iter()
        .filter_map(|(ix, v)| {
            if ix < old.start || (ix == old.start && ix < old.end && new_count > 0) {
                Some((ix, v))
            } else if ix >= old.end {
                Some((ix - old.len() + new_count, v))
            } else {
                None
            }
        })
        .collect();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `text` の中で `sels`（anchor, head）を選び、Alt+↑（`down` なら ↓）を押した後の本文と選択
    fn moved(text: &str, sels: &[(usize, usize)], down: bool) -> (String, Vec<(usize, usize)>) {
        let mut buf = Buffer::new(text);
        let all: Vec<Selection> = sels
            .iter()
            .map(|&(anchor, head)| Selection { anchor, head })
            .collect();
        let Some((edits, after)) = plan_line_moves(&buf, &all, down) else {
            return (text.to_owned(), sels.to_vec());
        };
        let before = Cursors {
            main: all[0],
            extra: all[1..].to_vec(),
        };
        let cursors = Cursors {
            main: after[0],
            extra: after[1..].to_vec(),
        };
        buf.replace_many(&edits, before, cursors, EditKind::Other)
            .expect("行の移動の範囲は成り立つ");
        let after = after.iter().map(|s| (s.anchor, s.head)).collect();
        (buf.text().to_owned(), after)
    }

    // Electron 版（CodeMirror の moveLineUp）: 隣り合う行の選択は、まとめて 1 つの塊として動かす
    #[test]
    fn 隣り合う行の選択はまとめて動かす() {
        let text = "前\nxyz 一\nxyz 二\n";
        let a = text.find("xyz 一").unwrap();
        let b = text.find("xyz 二").unwrap();
        let (out, sels) = moved(text, &[(a, a + 3), (b, b + 3)], false);
        assert_eq!(out, "xyz 一\nxyz 二\n前\n");
        assert_eq!(sels, vec![(0, 3), (b - a, b - a + 3)]);
        let (out, _) = moved("xyz 一\nxyz 二\n後\n", &[(0, 3), (b - a, b - a + 3)], true);
        assert_eq!(out, "後\nxyz 一\nxyz 二\n");
    }

    /// 移した後の選択は、どの形でも本文の中（R105。本文の末尾から後ろ向きに選んで ↓ で、本文の外を指して落ちた）。
    /// 後ろ向き・本文の先頭や末尾にかかる・末尾に改行が無い・空の本文・空の行・複数カーソル
    #[test]
    fn 移した後の選択はいつも本文の中() {
        let docs = [
            "",
            "a",
            "a\n",
            "a\nb",
            "a\nb\n",
            "一\n\n二\n",
            "\n\n",
            "x\ny\n\n",
        ];
        for doc in docs {
            // 字の境目だけ（全角の字の途中は選べない）
            let points: Vec<usize> = (0..=doc.len())
                .filter(|&i| doc.is_char_boundary(i))
                .collect();
            for &a in &points {
                for &b in &points {
                    for down in [false, true] {
                        let mut sets = vec![vec![(a, b)]];
                        if a != b {
                            sets.push(vec![(a, a), (b, b)]);
                        }
                        for sels in sets {
                            let (out, after) = moved(doc, &sels, down);
                            assert_eq!(out.len(), doc.len(), "{doc:?} {sels:?} {down}");
                            for (x, y) in after {
                                assert!(
                                    x <= out.len() && y <= out.len(),
                                    "本文の外: {doc:?} {sels:?} down={down} → ({x}, {y})"
                                );
                            }
                        }
                    }
                }
            }
        }
        // 見つけた形: 末尾（最後の改行の後）から前の行へ、後ろ向き
        let doc = "見出し\n\n本文 と #タグ\n";
        let from = doc.find(" と #").unwrap();
        let (out, sels) = moved(doc, &[(doc.len(), from)], true);
        assert_eq!(out, "見出し\n\n\n本文 と #タグ");
        assert_eq!(sels, vec![(doc.len(), from + 1)]);
    }

    /// 行の頭の書式（箇条書き・番号付き・チェック・見出し・引用・本文に戻す）を、日本語の行で、後ろ向き・前向き・
    /// 行の途中・本文の端の選択で変えても、変えた後の選択は本文の中の字の境（R109。後ろ向きに複数行を選んで箇条書きで落ちた）
    #[test]
    fn 行の頭の書式を変えた後の選択はいつも字の境() {
        use lists::LineFormat as F;
        let formats = [
            F::Bullet,
            F::Numbered,
            F::Check,
            F::Heading(1),
            F::Heading(3),
            F::Heading(0),
        ];
        let docs = [
            ">|[|見出し\n---\n\n本文 $x$ と ~~消し~~ と *斜体*\n\n---\n",
            "本文 と 漢字\n二行目 かな\n三行目",
            "- 項目 一\n- 項目 二\n",
            "# 見出し\n本文\n",
        ];
        for doc in docs {
            let buf = Buffer::new(doc);
            let points: Vec<usize> = (0..=doc.len())
                .filter(|&i| doc.is_char_boundary(i))
                .collect();
            for &a in &points {
                for &b in &points {
                    let sel = Selection { anchor: a, head: b };
                    let (first, last) = buf.selected_lines(sel.range());
                    let span = buf.line_range(first).start..buf.line_range(last).end;
                    for f in formats {
                        let Some((r, text, after)) = plan_line_format(doc, span.clone(), sel, f)
                        else {
                            continue;
                        };
                        let mut out = doc.to_owned();
                        out.replace_range(r, &text);
                        for p in [after.anchor, after.head] {
                            assert!(
                                p <= out.len() && out.is_char_boundary(p),
                                "字の境でない: {doc:?} ({a}, {b}) {f:?} → {p} / {out:?}"
                            );
                        }
                    }
                }
            }
        }
        // 見つけた形: 後ろ向きに 2 行を選んで箇条書き。選んだ範囲は保ち、行の頭のカーソルは付けた記号の後ろ（Electron 版の map(changes, 1)）
        let doc = "一行目 かな\n二行目 漢字";
        let sel = Selection {
            anchor: doc.len(),
            head: "一行".len(),
        };
        let (r, text, after) = plan_line_format(doc, 0..doc.len(), sel, F::Bullet).unwrap();
        let mut out = doc.to_owned();
        out.replace_range(r, &text);
        assert_eq!(out, "- 一行目 かな\n- 二行目 漢字");
        assert_eq!((after.anchor, after.head), (out.len(), "- 一行".len()));
    }

    #[test]
    fn 位置を本文の中の字の境に収める() {
        let buf = Buffer::new("aか");
        assert_eq!(buf.fit(2), 1, "か の途中は か の頭");
        assert_eq!(buf.fit(99), buf.len(), "末尾を越えれば末尾");
        assert_eq!(buf.fit(1), 1);
    }

    #[test]
    fn 離れた行はそれぞれ動かし端の塊は動かさない() {
        // 0 a / 1 b / 2 c / 3 d: a と c で ↑ → a は先頭なので動かず、c は b と入れ替わる
        let (out, sels) = moved("a\nb\nc\nd", &[(0, 0), (4, 4)], false);
        assert_eq!(out, "a\nc\nb\nd");
        assert_eq!(sels, vec![(0, 0), (2, 2)]);
    }

    /// `doc` の from〜to を選んで `mark` の付け外しをした後の本文と、選んだ文字（Electron 版 tests.js 1150 行の toggled）
    fn toggled(doc: &str, from: usize, to: usize, mark: &str) -> (String, String) {
        let (range, text, sel) = plan_inline(doc, from..to, mark);
        let mut out = doc.to_owned();
        out.replace_range(range, &text);
        let picked = out[sel].to_owned();
        (out, picked)
    }

    // Electron 版 tests.js 1155〜1172 行
    #[test]
    fn 太字の中の文字に_ctrl_i_を押すと太字と斜体にする() {
        assert_eq!(toggled("**foo**", 2, 5, "*").0, "***foo***");
        assert_eq!(
            toggled("***foo***", 3, 6, "*").0,
            "**foo**",
            "太字＋斜体から斜体だけを外す"
        );
        assert_eq!(
            toggled("***foo***", 3, 6, "**").0,
            "*foo*",
            "太字＋斜体から太字だけを外す"
        );
        assert_eq!(
            toggled("*foo*", 1, 4, "**").0,
            "***foo***",
            "斜体に太字を足す"
        );
    }

    #[test]
    fn 外側か内側に記号があれば外す() {
        assert_eq!(toggled("foo", 0, 3, "**"), ("**foo**".into(), "foo".into()));
        assert_eq!(toggled("**foo**", 2, 5, "**"), ("foo".into(), "foo".into()));
        assert_eq!(
            toggled("**foo**", 0, 7, "**").0,
            "foo",
            "記号ごと選んだとき"
        );
        assert_eq!(toggled("*foo*", 1, 4, "*").0, "foo");
        assert_eq!(toggled("*foo*", 0, 5, "*").0, "foo");
        assert_eq!(
            toggled("**foo**", 0, 7, "*").0,
            "***foo***",
            "太字を記号ごと選んで Ctrl+I"
        );
        assert_eq!(toggled("~~foo~~", 2, 5, "~~").0, "foo");
        assert_eq!(toggled("`foo`", 1, 4, "`").0, "foo");
        assert_eq!(
            toggled("****", 2, 2, "**").0,
            "",
            "空の太字の中で Ctrl+B を押すと消える"
        );
        // 選んでいなければ、記号を 2 つ入れてカーソルをその間に置く
        assert_eq!(toggled("ab", 1, 1, "**"), ("a****b".into(), String::new()));
    }

    // Electron 版 format.js 70〜87 行の wrapSegments
    #[test]
    fn 前後の空白と行頭の記号は囲まず複数行は行ごとに囲む() {
        assert_eq!(
            toggled("abc def ghi", 4, 8, "**"),
            ("abc **def** ghi".into(), "def".into())
        );
        assert_eq!(toggled("- a\n- b", 0, 7, "**").0, "- **a**\n- **b**");
        assert_eq!(
            toggled("## 見出し\n\n本文", 0, "## 見出し\n\n本文".len(), "**"),
            (
                "## **見出し**\n\n**本文**".into(),
                "見出し**\n\n**本文".into()
            )
        );
        let doc = "> 引用\n1. 番号\n- [ ] 課題";
        assert_eq!(
            toggled(doc, 0, doc.len(), "*").0,
            "> *引用*\n1. *番号*\n- [ ] *課題*"
        );
        // 空白だけを選んだら、そのまま囲む
        assert_eq!(toggled("a  b", 1, 3, "**").0, "a**  **b");
    }

    /// 一番上に見えている行を差し替えても（その行で Enter・打った字）、その行の中のずれを保つ（2026-12-09 のユーザーの報告
    /// 「エンターを押すと、勝手にスクロールされて画面が動くことがあります」。前は 0 に戻し、行の上の端が欄の上に切れていた量だけ
    /// 本文が下へ動いた。tools/e2e/cases/enter-keeps-scroll.test.mjs）
    #[test]
    fn 一番上の行を差し替えても行の中のずれを保つ() {
        let top = |l: &gpui::ListState| {
            let t = l.logical_scroll_top();
            (t.item_ix, t.offset_in_item)
        };
        let l = gpui::ListState::new(10, gpui::ListAlignment::Top, px(0.));
        l.scroll_to(gpui::ListOffset {
            item_ix: 4,
            offset_in_item: px(54.),
        });
        // 行 4 で Enter（行 4 を 2 行に）・字を打つ（1 行のまま）
        l.splice(4..5, 2);
        assert_eq!(top(&l), (4, px(54.)));
        l.splice(4..5, 1);
        assert_eq!(top(&l), (4, px(54.)));
        // 上の行の差し替えは、番号だけずらす
        l.splice(1..2, 3);
        assert_eq!(top(&l), (6, px(54.)));
    }

    /// 差し替えた直後の、まだ測っていない一番上の行の中で送っても、その行に留まる（測っていない行は高さ 0 と数えるので、
    /// 位置から行を引き直すと次の行へずれ、一番上の空のリストの項目で Enter を押すと、カーソルの行が欄の上に消えた。R218）
    #[test]
    fn 測っていない一番上の行の中で送ってもその行に留まる() {
        let top = |l: &gpui::ListState| {
            let t = l.logical_scroll_top();
            (t.item_ix, t.offset_in_item)
        };
        let l = gpui::ListState::new(10, gpui::ListAlignment::Top, px(0.));
        l.scroll_to(gpui::ListOffset {
            item_ix: 4,
            offset_in_item: px(5.),
        });
        l.splice(4..5, 1);
        l.scroll_by(px(-0.5));
        assert_eq!(top(&l), (4, px(4.5)));
        l.scroll_by(px(20.));
        assert_eq!(top(&l), (4, px(24.5)));
    }

    /// 書き換えた後、前の描画の行の配置を、今の行の番号で引ける（R219。段落の途中で Enter を押すと、増えた行の番号で、前の
    /// 描画の下の行の配置を引き、見えているのに本文を送った）
    #[test]
    fn 書き換えた後の行の配置を今の行の番号で引ける() {
        let mapped = |old: Range<usize>, n: usize| {
            let mut m: HashMap<usize, usize> = (3..9).map(|ix| (ix, ix)).collect();
            map_line_keys(&mut m, old, n);
            let mut v: Vec<_> = m.into_iter().collect();
            v.sort();
            v
        };
        // 行 5 で Enter（行 5 を 2 行に）: 行 5 は残し、増えた行 6 は無く、元の行 6〜8 は 7〜9
        assert_eq!(
            mapped(5..6, 2),
            [(3, 3), (4, 4), (5, 5), (7, 6), (8, 7), (9, 8)]
        );
        // 行 5 の尻で Delete（行 5・6 を 1 行に）: 元の行 6 は忘れ、7・8 は 6・7
        assert_eq!(mapped(5..7, 1), [(3, 3), (4, 4), (5, 5), (6, 7), (7, 8)]);
        // 行 5・6 を消す（0 行に）: 範囲の頭も忘れる
        assert_eq!(mapped(5..7, 0), [(3, 3), (4, 4), (5, 7), (6, 8)]);
        // 行 5 の前に 2 行を入れる（空の範囲）: 元の行 5 から後ろをずらす
        assert_eq!(
            mapped(5..5, 2),
            [(3, 3), (4, 4), (7, 5), (8, 6), (9, 7), (10, 8)]
        );
    }

    #[test]
    fn 描くまでに書き換えた行を覚え_分けた書き換えだけを見分ける() {
        // 行 5 で Enter（1 行を 2 行に）だけが、分けた書き換え
        assert_eq!(merge_edited(None, 5..6, 2), (5, 7, true));
        // Alt+↓（行 5・6 を入れ替える）・3 行を貼る（1 行を 4 行に）・字を打つは、分けた書き換えではない
        assert_eq!(merge_edited(None, 5..7, 2), (5, 7, false));
        assert_eq!(merge_edited(None, 5..6, 4), (5, 9, false));
        assert_eq!(merge_edited(None, 5..6, 1), (5, 6, false));
        // 描く前に 2 回書き換えると、範囲を合わせ、分けた書き換えとはみなさない
        assert_eq!(merge_edited(Some((5, 7, true)), 6..7, 2), (5, 8, false));
        // 前の範囲より上で行が増えると、前の範囲をずらして合わせる
        assert_eq!(merge_edited(Some((5, 7, true)), 2..3, 2), (2, 8, false));
        // 前の範囲より下の書き換えは、前の範囲をそのままにして合わせる
        assert_eq!(merge_edited(Some((5, 7, false)), 9..10, 1), (5, 10, false));
    }

    #[test]
    fn 次の行の頭までの選択は選んだ行だけ動かす() {
        // a の行頭から Shift+↓ で選んだ（終わりは b の行頭）まま Alt+↓: a と b を入れ替える
        let (out, _) = moved("a\nb\nc", &[(0, 2)], true);
        assert_eq!(out, "b\na\nc");
    }
}
