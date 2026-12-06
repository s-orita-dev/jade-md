//! エディタの文字の入れ物（GPUI に依存しない部分）。
//!
//! 文字は String のまま持ち、行の先頭の位置を覚えておく。メモは 5MB までなので、
//! 1 回の編集で全体を詰め直しても十分に速い（rope などの複雑な構造は、必要になってから）。
//! 位置はすべて UTF-8 のバイト位置で、文字の境目にある。

use std::cell::Cell;
use std::ops::Range;
use std::time::{Duration, Instant};

use unicode_segmentation::UnicodeSegmentation;

/// 選択（anchor から head まで。同じならカーソルだけ）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Selection {
    pub anchor: usize,
    pub head: usize,
}

impl Selection {
    pub fn caret(at: usize) -> Self {
        Self {
            anchor: at,
            head: at,
        }
    }

    pub fn range(&self) -> Range<usize> {
        self.anchor.min(self.head)..self.anchor.max(self.head)
    }

    pub fn is_empty(&self) -> bool {
        self.anchor == self.head
    }
}

/// すべてのカーソル（主のカーソルと、Ctrl+D などで足したカーソル）
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Cursors {
    pub main: Selection,
    /// 足したカーソル（主のカーソルは含まない）
    pub extra: Vec<Selection>,
}

impl From<Selection> for Cursors {
    fn from(main: Selection) -> Self {
        Self {
            main,
            extra: Vec::new(),
        }
    }
}

impl Cursors {
    /// 位置の順に並べた選択と、その中の主のカーソルの添字
    pub fn sorted(&self) -> (Vec<Selection>, usize) {
        let mut all: Vec<(Selection, bool)> = std::iter::once((self.main, true))
            .chain(self.extra.iter().map(|s| (*s, false)))
            .collect();
        all.sort_by_key(|(s, _)| (s.range().start, s.range().end));
        let main = all.iter().position(|(_, m)| *m).unwrap_or(0);
        (all.into_iter().map(|(s, _)| s).collect(), main)
    }

    /// 重なった・同じ位置の選択を 1 つにまとめる（主のカーソルを含むものを主にする）
    pub fn normalize(self) -> Self {
        let (all, main_ix) = self.sorted();
        let mut merged: Vec<(Selection, bool)> = Vec::new();
        for (i, s) in all.into_iter().enumerate() {
            let is_main = i == main_ix;
            match merged.last_mut() {
                Some((last, m))
                    if s.range().start < last.range().end
                        || (s.range().start == last.range().end
                            && (s.is_empty() || last.is_empty())) =>
                {
                    let r = last.range().start..s.range().end.max(last.range().end);
                    // 向き（anchor と head）は、前の選択に合わせる
                    *last = if last.anchor <= last.head {
                        Selection {
                            anchor: r.start,
                            head: r.end,
                        }
                    } else {
                        Selection {
                            anchor: r.end,
                            head: r.start,
                        }
                    };
                    *m |= is_main;
                }
                _ => merged.push((s, is_main)),
            }
        }
        let main_pos = merged.iter().position(|(_, m)| *m).unwrap_or(0);
        let main = merged[main_pos].0;
        let extra = merged
            .into_iter()
            .enumerate()
            .filter(|(i, _)| *i != main_pos)
            .map(|(_, (s, _))| s)
            .collect();
        Self { main, extra }
    }
}

/// 複数カーソルの編集の計画。`all` は位置の順の選択、`wanted` はそれぞれの
/// （置き換える範囲, 入れる文字, 入れた文字の中のカーソルの位置）（None なら編集しない）。
/// 戻り値は、まとめて置き換える編集（重なるものは飛ばす）と、編集した後の各選択（`all` と同じ順）
#[allow(clippy::type_complexity)]
pub fn plan_edits(
    all: &[Selection],
    wanted: Vec<Option<(Range<usize>, String, usize)>>,
) -> (Vec<(Range<usize>, String)>, Vec<Selection>) {
    let wanted = wanted
        .into_iter()
        .map(|w| w.map(|(r, t, c)| (r, t, (c as isize, c as isize))))
        .collect();
    plan_edits_sel(all, wanted)
}

/// `plan_edits` の、編集した後の選択を（置き換える範囲の先頭からの、anchor と head のずれ）で渡す版。
/// 行の操作・書式など、カーソルではなく選択を残す編集に使う（ずれは負でもよい。前の行へ移るとき）
#[allow(clippy::type_complexity)]
pub fn plan_edits_sel(
    all: &[Selection],
    wanted: Vec<Option<(Range<usize>, String, (isize, isize))>>,
) -> (Vec<(Range<usize>, String)>, Vec<Selection>) {
    let mut edits: Vec<(Range<usize>, String)> = Vec::new();
    let mut moved = Vec::with_capacity(all.len());
    // それまでの編集で、位置がどれだけずれたか
    let mut delta: isize = 0;
    // 直前の編集の、元の終わりと、編集した後の終わり
    let mut last_end: Option<(usize, usize)> = None;
    for (s, w) in all.iter().zip(wanted) {
        let w = w.filter(|(r, _, _)| edits.last().is_none_or(|(last, _)| last.end <= r.start));
        match w {
            Some((r, text, (anchor, head))) => {
                let start = r.start as isize + delta;
                let at = |off: isize| (start + off).max(0) as usize;
                moved.push(Selection {
                    anchor: at(anchor),
                    head: at(head),
                });
                let start = start as usize;
                delta += text.len() as isize - r.len() as isize;
                last_end = Some((r.end, start + text.len()));
                edits.push((r, text));
            }
            None => {
                // 直前に編集した範囲の中の位置は、編集した所の後ろへ寄せる
                let map = |p: usize| match last_end {
                    Some((old, new)) if p < old => new,
                    _ => (p as isize + delta) as usize,
                };
                moved.push(Selection {
                    anchor: map(s.anchor),
                    head: map(s.head),
                });
            }
        }
    }
    (edits, moved)
}

/// 編集の種類。続けて打った文字は、元に戻すときにまとめて戻す
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditKind {
    /// 文字を打った（続けて打ったものはまとめる）
    Typing,
    /// 文字を消した（続けて消したものはまとめる）
    Deleting,
    /// 貼り付け・切り取りなど、1 回で 1 つにする編集
    Other,
    /// 日本語入力の変換中の書き換えと確定（変換の終わり（end_compose）まで、時間に関わらずまとめる）
    Compose,
}

#[derive(Debug, Clone)]
struct Change {
    /// 変更の位置（変更前の文字の中）
    at: usize,
    old: String,
    new: String,
}

#[derive(Debug, Clone)]
struct UndoEntry {
    changes: Vec<Change>,
    before: Cursors,
    after: Cursors,
    kind: EditKind,
    time: Instant,
}

/// 置き換えが成り立たなかった範囲（Buffer::replace・replace_many の Err）。原因をたどるための数だけを持つ
/// （本文の中身は持たない。ログに出してもユーザーのメモの中身が漏れないように）
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BadRange {
    /// 置き換えようとした範囲
    pub range: Range<usize>,
    /// その時の本文の長さ（バイト）
    pub len: usize,
    /// その時の本文の版
    pub version: u64,
}

impl std::fmt::Display for BadRange {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "置き換えの範囲 {}..{} が本文（長さ {}・版 {}）の中で成り立たない",
            self.range.start, self.range.end, self.len, self.version
        )
    }
}

/// 編集で変わった行（画面の行の作り直しに使う）
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineSplice {
    /// 変更前の行の範囲
    pub old: Range<usize>,
    /// その範囲が、変更後に何行になったか
    pub new_count: usize,
}

/// 元に戻すのまとめ方が見る時計。ふだんは今の時刻。E2E のテストは止めて、決まった分だけ進められる
/// （app/e2e/areas/editing.rs の clock。人の速さの間を sleep で作ると、命令が遅れたときに揺れるため）
static FROZEN_CLOCK: std::sync::Mutex<Option<Instant>> = std::sync::Mutex::new(None);

fn clock_now() -> Instant {
    FROZEN_CLOCK
        .lock()
        .ok()
        .and_then(|c| *c)
        .unwrap_or_else(Instant::now)
}

/// E2E: 時計を止める（`freeze`）・止めた時計を進める（`advance_ms`）・動かす（`freeze` が false）
pub fn e2e_clock(freeze: bool, advance_ms: u64) {
    if let Ok(mut c) = FROZEN_CLOCK.lock() {
        *c = if freeze {
            Some(c.unwrap_or_else(Instant::now) + Duration::from_millis(advance_ms))
        } else {
            None
        };
    }
}

/// 続けて打った文字を 1 つにまとめる間隔（@codemirror/commands の history の newGroupDelay。R163）
const GROUP_WITHIN: Duration = Duration::from_millis(500);

#[derive(Debug, Clone)]
pub struct Buffer {
    text: String,
    /// 各行の先頭の位置（最初は 0）
    line_starts: Vec<usize>,
    undo: Vec<UndoEntry>,
    redo: Vec<UndoEntry>,
    /// 編集の回数（保存した時点と比べて、未保存かを見分ける）
    version: u64,
    saved_version: u64,
    /// 保存した時の本文。元に戻して同じ本文になれば、未保存でない（Electron 版 renderer/editor.js 64 行 isKeyDirty は
    /// 本文どうしを比べる。R164）
    saved_text: String,
    /// 未保存かを最後に比べた版と、その答え（本文どうしの比べを、版ごとに 1 回にする）
    dirty_at: Cell<Option<(u64, bool)>>,
}

fn line_starts_of(text: &str) -> Vec<usize> {
    std::iter::once(0)
        .chain(text.match_indices('\n').map(|(i, _)| i + 1))
        .collect()
}

impl Buffer {
    pub fn new(text: impl Into<String>) -> Self {
        let text = text.into();
        Self {
            line_starts: line_starts_of(&text),
            saved_text: text.clone(),
            text,
            undo: Vec::new(),
            redo: Vec::new(),
            version: 0,
            saved_version: 0,
            dirty_at: Cell::new(None),
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn len(&self) -> usize {
        self.text.len()
    }

    /// 位置を本文の中の字の境にする（末尾を越えれば末尾、字の途中なら字の頭）。
    /// 選択を書き換える操作が計算で決めた位置が、本文の外や字の途中を指しても、切り出しで落ちないよう、
    /// 選択を置く所（editor の fit_cursors）で通す（R105・R109）
    pub fn fit(&self, pos: usize) -> usize {
        let mut p = pos.min(self.text.len());
        while !self.text.is_char_boundary(p) {
            p -= 1;
        }
        p
    }

    pub fn line_count(&self) -> usize {
        self.line_starts.len()
    }

    /// 行の範囲（改行を含まない）
    pub fn line_range(&self, line: usize) -> Range<usize> {
        let start = self.line_starts[line];
        let end = self
            .line_starts
            .get(line + 1)
            .map_or(self.text.len(), |next| next - 1);
        start..end
    }

    /// 位置を含む行の番号
    pub fn line_of(&self, offset: usize) -> usize {
        self.line_starts
            .partition_point(|&s| s <= offset)
            .saturating_sub(1)
    }

    /// 3 回クリックで選ぶ範囲。行の頭から次の行の頭まで（最後の行なら末尾まで）。CodeMirror の rangeForClick と同じ
    pub fn line_selection(&self, offset: usize) -> Range<usize> {
        let r = self.line_range(self.line_of(offset));
        r.start..(r.end + 1).min(self.text.len())
    }

    /// `offset` が書記素（国旗・肌の色付きの絵文字・結合文字）の途中なら、その書記素の頭。
    /// 文字の配置（GPUI の index_for_position）は char の境目を返すので、上下の移動・クリックの行き先をこれでそろえる
    pub fn grapheme_floor(&self, offset: usize) -> usize {
        let r = self.line_range(self.line_of(offset));
        if offset >= r.end {
            return offset;
        }
        let col = offset - r.start;
        self.text[r.clone()]
            .grapheme_indices(true)
            .map(|(i, _)| i)
            .take_while(|&i| i <= col)
            .last()
            .map_or(offset, |i| r.start + i)
    }

    /// 選んだ範囲の、最初の行と最後の行。行の操作（削除・移動・複製・行の書式）が使う。
    /// CodeMirror の selectedLineBlocks と同じく、次の行の頭で終わる選択は、その行を含めない
    pub fn selected_lines(&self, r: Range<usize>) -> (usize, usize) {
        let first = self.line_of(r.start);
        let mut last = self.line_of(r.end);
        if !r.is_empty() && last > first && self.line_range(last).start == r.end {
            last -= 1;
        }
        (first, last)
    }

    pub fn is_dirty(&self) -> bool {
        if self.version == self.saved_version {
            return false;
        }
        if let Some((v, dirty)) = self.dirty_at.get()
            && v == self.version
        {
            return dirty;
        }
        let dirty = self.text != self.saved_text;
        self.dirty_at.set(Some((self.version, dirty)));
        dirty
    }

    /// 本文の版（書き換えるたびに増える）
    pub fn version(&self) -> u64 {
        self.version
    }

    /// ほかのアプリで書き換えられたファイルの中身を、保存した本文として覚える（本文は変えない。R164 の続き）。
    /// Electron 版は外の書き換えを拾うと、覚えている本文（m.body）をディスクの新しい中身に入れ替え（vault.js 135 行）、
    /// 未保存かをそれと比べる。帯の「このまま編集」の後に元に戻して前の本文にしても、ディスクとは違うので未保存のまま
    pub fn set_disk_text(&mut self, text: &str) {
        self.saved_text.clear();
        self.saved_text.push_str(text);
        self.dirty_at.set(None);
        // 版が同じなら保存済み、の近道を外す（中身はディスクと比べる）
        if self.saved_version == self.version {
            self.saved_version = u64::MAX;
        }
    }

    pub fn mark_saved(&mut self) {
        self.saved_version = self.version;
        self.saved_text.clone_from(&self.text);
    }

    /// 版 `version` の本文 `text` を保存した（裏で書き終えたとき。R162 の 3）。今の本文ではなく、書いた版と書いた本文で印を
    /// 落とす: 書いている間に打っていれば未保存のまま、打った後に元に戻して書いた本文と同じになれば保存済み（R164 の saved_text）
    pub fn mark_saved_as(&mut self, version: u64, text: String) {
        self.saved_version = version;
        self.saved_text = text;
        self.dirty_at.set(None);
    }

    /// 中身をすべて置き換える（他のアプリで変更されたときの読み直し）。元に戻す履歴は消す
    pub fn reset(&mut self, text: impl Into<String>) {
        // 版は前へだけ進める（版で覚えた文字数・このメモのタグを、読み直した中身で作り直させるため）。
        // 読み直した中身は保存済みとする
        let version = self.version + 1;
        *self = Self::new(text);
        self.version = version;
        self.saved_version = version;
    }

    /// 置き換える範囲が本文の中で成り立つか（逆でない・本文の長さの中・両端が字の境目）。成り立たなければ BadRange
    fn check_range(&self, range: &Range<usize>) -> Result<(), BadRange> {
        let ok = range.start <= range.end
            && range.end <= self.text.len()
            && self.text.is_char_boundary(range.start)
            && self.text.is_char_boundary(range.end);
        if ok {
            Ok(())
        } else {
            Err(BadRange {
                range: range.clone(),
                len: self.text.len(),
                version: self.version,
            })
        }
    }

    /// `range` を `new` に置き換える。戻り値は変わった行。
    /// 範囲が成り立たなければ（逆・本文の外・字の途中）、何も変えずに Err を返す（本文・元に戻すの履歴・版の番号はそのまま）。
    /// 前は self.text[range] で panic し、画面のスレッドで巻き戻せずにアプリが終わった（「[[」→ Ctrl+Z → Enter。2.5.0 から）
    #[must_use = "置き換えが起きなかったとき（Err）に、カーソルの置き直しなどを進めないこと"]
    pub fn replace(
        &mut self,
        range: Range<usize>,
        new: &str,
        before: impl Into<Cursors>,
        after: impl Into<Cursors>,
        kind: EditKind,
    ) -> Result<LineSplice, BadRange> {
        self.check_range(&range)?;
        let change = Change {
            at: range.start,
            old: self.text[range.clone()].to_owned(),
            new: new.to_owned(),
        };
        let splice = self.apply(&change);
        self.record(vec![change], before.into(), after.into(), kind);
        Ok(splice)
    }

    /// 複数の範囲をまとめて置き換える（複数カーソルでの編集。元に戻すときも 1 回で戻る）。
    /// `edits` は位置の順で重ならないこと。戻り値は変わった行（どの置き換えにも触られていない頭と尻の行を除いた範囲。R140）。
    /// どれかの範囲が成り立たない（逆・本文の外・字の途中・前の範囲と重なる・順でない）なら、どれも置き換えずに Err を返す
    #[must_use = "置き換えが起きなかったとき（Err）に、カーソルの置き直しなどを進めないこと"]
    pub fn replace_many(
        &mut self,
        edits: &[(Range<usize>, String)],
        before: Cursors,
        after: Cursors,
        kind: EditKind,
    ) -> Result<LineSplice, BadRange> {
        let mut prev_end = 0;
        for (r, _) in edits {
            self.check_range(r)?;
            if r.start < prev_end {
                return Err(BadRange {
                    range: r.clone(),
                    len: self.text.len(),
                    version: self.version,
                });
            }
            prev_end = r.end;
        }
        let old_lines = self.line_count();
        let mut steps = Vec::with_capacity(edits.len());
        // 後ろから置き換える（前の位置がずれないように）
        let changes: Vec<Change> = edits
            .iter()
            .rev()
            .map(|(r, new)| {
                let c = Change {
                    at: r.start,
                    old: self.text[r.clone()].to_owned(),
                    new: new.clone(),
                };
                let lines_before = self.line_count();
                steps.push((self.apply(&c), lines_before));
                c
            })
            .collect();
        self.record(changes, before, after, kind);
        Ok(merged_splice(old_lines, self.line_count(), &steps))
    }

    /// 日本語入力の変換が終わった。次の変換は、この変換とまとめない
    pub fn end_compose(&mut self) {
        // 打った文字と同じ扱いに戻す（Compose のままだと、次の変換が時間に関わらずまとまる）
        if let Some(last) = self.undo.last_mut()
            && last.kind == EditKind::Compose
        {
            last.kind = EditKind::Typing;
        }
    }

    /// 編集を元に戻す履歴に残す。続けて打った（消した）文字は、前の編集とまとめる
    fn record(&mut self, changes: Vec<Change>, before: Cursors, after: Cursors, kind: EditKind) {
        self.redo.clear();
        self.version += 1;
        let now = clock_now();
        // CodeMirror の history と同じ決まりでまとめる（@codemirror/commands dist/index.js 499 行 addChanges。R163）:
        //   - 変換中の編集は、変換が終わるまで、時間・カーソルに関わらずまとめる（userEvent "input.type.compose"）
        //   - 打つ・消す（"input.type"・"delete"）だけが、前のまとまりに入れる。前のまとまりは何でもよい（Enter・貼り付けの
        //     直後に続けて打った字も、そのまとまりに入る）。Enter（"input"）・貼り付け・書式は、新しいまとまりを始める
        //   - 前の変更から 500ms 以内（newGroupDelay）で、その間に選択だけの動きが無い（前の変更の後のカーソルから打った）
        let joins = self.undo.last().is_some_and(|last| {
            if kind == EditKind::Compose && last.kind == EditKind::Compose {
                return true;
            }
            matches!(
                kind,
                EditKind::Typing | EditKind::Deleting | EditKind::Compose
            ) && !changes.iter().any(|c| c.new.contains('\n'))
                && now.duration_since(last.time) < GROUP_WITHIN
                && last.after == before
        });
        if joins && let Some(last) = self.undo.last_mut() {
            last.changes.extend(changes);
            last.after = after;
            last.time = now;
            // 変換の始まりが前の打鍵に入ったら、変換の終わりまで続けて入れる
            if kind == EditKind::Compose {
                last.kind = kind;
            }
        } else {
            self.undo.push(UndoEntry {
                changes,
                before,
                after,
                kind,
                time: now,
            });
        }
    }

    fn apply(&mut self, c: &Change) -> LineSplice {
        let start_line = self.line_of(c.at);
        let old_end_line = self.line_of(c.at + c.old.len());
        self.text.replace_range(c.at..c.at + c.old.len(), &c.new);
        self.line_starts = line_starts_of(&self.text);
        let new_end_line = self.line_of(c.at + c.new.len());
        LineSplice {
            old: start_line..old_end_line + 1,
            new_count: new_end_line - start_line + 1,
        }
    }

    fn invert(c: &Change) -> Change {
        Change {
            at: c.at,
            old: c.new.clone(),
            new: c.old.clone(),
        }
    }

    /// 元に戻す。戻り値は戻した後の選択と、変わった行（どの変更にも触られていない頭と尻の行を除いた範囲）。
    /// 前は文書の全部を返したので、編集欄の一覧が全部の行の高さを捨て、スクロールが一番上へ戻った（R140）
    pub fn undo(&mut self) -> Option<(Cursors, LineSplice)> {
        let entry = self.undo.pop()?;
        let old_lines = self.line_count();
        let mut steps = Vec::with_capacity(entry.changes.len());
        for c in entry.changes.iter().rev() {
            let lines_before = self.line_count();
            steps.push((self.apply(&Self::invert(c)), lines_before));
        }
        self.version += 1;
        let sel = entry.before.clone();
        self.redo.push(entry);
        Some((sel, merged_splice(old_lines, self.line_count(), &steps)))
    }

    /// やり直す。戻り値は undo と同じ形
    pub fn redo(&mut self) -> Option<(Cursors, LineSplice)> {
        let entry = self.redo.pop()?;
        let old_lines = self.line_count();
        let mut steps = Vec::with_capacity(entry.changes.len());
        for c in &entry.changes {
            let lines_before = self.line_count();
            steps.push((self.apply(c), lines_before));
        }
        self.version += 1;
        let sel = entry.after.clone();
        self.undo.push(entry);
        Some((sel, merged_splice(old_lines, self.line_count(), &steps)))
    }

    /// 1 つ前の文字（書記素）の境目
    pub fn prev_boundary(&self, offset: usize) -> usize {
        let line = self.line_range(self.line_of(offset));
        if offset == line.start {
            return offset.saturating_sub(1); // 前の行の末尾（改行の手前）
        }
        self.text[line.start..offset]
            .grapheme_indices(true)
            .next_back()
            .map_or(line.start, |(i, _)| line.start + i)
    }

    /// 1 つ後の文字（書記素）の境目
    pub fn next_boundary(&self, offset: usize) -> usize {
        let line = self.line_range(self.line_of(offset));
        if offset >= line.end {
            return (offset + 1).min(self.text.len()); // 次の行の先頭
        }
        self.text[offset..line.end]
            .graphemes(true)
            .next()
            .map_or(line.end, |g| offset + g.len())
    }

    /// 前の単語の先頭（Ctrl+Backspace で消す範囲。行の中だけ）
    pub fn prev_word(&self, offset: usize) -> usize {
        let line = self.line_range(self.line_of(offset));
        if offset == line.start {
            return offset.saturating_sub(1);
        }
        word_groups(&self.text[line.start..offset])
            .into_iter()
            .rev()
            .find(|(_, w)| !w.trim().is_empty())
            .map_or(line.start, |(i, _)| line.start + i)
    }

    /// 次の単語の末尾（Ctrl+Delete で消す範囲。行の中だけ）
    pub fn next_word(&self, offset: usize) -> usize {
        let line = self.line_range(self.line_of(offset));
        if offset >= line.end {
            return (offset + 1).min(self.text.len());
        }
        word_groups(&self.text[offset..line.end])
            .into_iter()
            .find(|(_, w)| !w.trim().is_empty())
            .map_or(line.end, |(i, w)| offset + i + w.len())
    }

    /// Ctrl+←→ の行き先（R150）。CodeMirror の moveByGroup と同じ（@codemirror/view dist/index.js 3727 行 moveByChar・
    /// 3751 行 byGroup）: 最初に越える字の種類で決め、空白（改行を含む）なら次の字の種類に乗り換え、同じ種類が続く間進む。
    /// 行の頭・尻では改行をまたいで、その先の語の境目まで進む。書記素の途中では止まらない
    pub fn move_by_group(&self, offset: usize, forward: bool) -> usize {
        let text = &self.text;
        let mut cur = offset.min(text.len());
        let mut cat: Option<CharCat> = None;
        loop {
            let step = if forward {
                text[cur..]
                    .graphemes(true)
                    .next()
                    .map(|g| (cur + g.len(), g))
            } else {
                text[..cur]
                    .graphemes(true)
                    .next_back()
                    .map(|g| (cur - g.len(), g))
            };
            let Some((next, g)) = step else {
                return cur;
            };
            let next_cat = categorize(g);
            match cat {
                None => cat = Some(next_cat),
                Some(c) => {
                    let c = if c == CharCat::Space { next_cat } else { c };
                    if c != next_cat {
                        return cur;
                    }
                    cat = Some(c);
                }
            }
            cur = next;
        }
    }

    /// ダブルクリックで選ぶ範囲（R154）。CodeMirror の groupAt と同じ（@codemirror/view dist/index.js 3656 行）:
    /// 空の行では選ばない。押した字（行の尻なら前の字）と同じ種類の続きを、行の中で選ぶ
    pub fn group_at(&self, offset: usize) -> Range<usize> {
        let line = self.line_range(self.line_of(offset));
        let text = &self.text[line.clone()];
        let at = offset.clamp(line.start, line.end) - line.start;
        if text.is_empty() {
            return offset..offset;
        }
        let (mut from, mut to) = (at, at);
        let first = if at == text.len() {
            let g = text[..at].graphemes(true).next_back().unwrap_or("");
            from -= g.len();
            g
        } else {
            let g = text[at..].graphemes(true).next().unwrap_or("");
            to += g.len();
            g
        };
        let cat = categorize(first);
        while let Some(g) = text[..from].graphemes(true).next_back() {
            if categorize(g) != cat {
                break;
            }
            from -= g.len();
        }
        while let Some(g) = text[to..].graphemes(true).next() {
            if categorize(g) != cat {
                break;
            }
            to += g.len();
        }
        line.start + from..line.start + to
    }

    /// 上下の行の、同じ列の位置（行が短ければ末尾）。`col` は行頭からの書記素の数
    pub fn offset_in_line(&self, line: usize, col: usize) -> usize {
        let r = self.line_range(line);
        self.text[r.clone()]
            .grapheme_indices(true)
            .nth(col)
            .map_or(r.end, |(i, _)| r.start + i)
    }

    /// 行頭からの書記素の数（列）
    pub fn column_of(&self, offset: usize) -> usize {
        let start = self.line_range(self.line_of(offset)).start;
        self.text[start..offset].graphemes(true).count()
    }

    /// UTF-8 の位置を UTF-16 の位置にする（IME とのやりとり用）
    pub fn utf16_of(&self, offset: usize) -> usize {
        self.text[..offset.min(self.text.len())]
            .encode_utf16()
            .count()
    }

    /// UTF-16 の位置を UTF-8 の位置にする（範囲外は末尾）
    pub fn offset_from_utf16(&self, units: usize) -> usize {
        let mut count = 0;
        for (i, ch) in self.text.char_indices() {
            if count >= units {
                return i;
            }
            count += ch.len_utf16();
        }
        self.text.len()
    }
}

/// 字の種類（CodeMirror の CharCategory。@codemirror/state dist/index.js 2518 行 makeCategorizer）
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum CharCat {
    Word,
    Space,
    Other,
}

/// 書記素の種類: 空白だけなら Space、語の字（\p{Alphabetic}・\p{Number}・_）を 1 つでも含めば Word、ほかは Other。
/// 改行も Space（CodeMirror は行をまたぐとき "\n" を越えた字として数える）
fn categorize(g: &str) -> CharCat {
    if g.chars().all(char::is_whitespace) {
        CharCat::Space
    } else if g.chars().any(|c| c.is_alphanumeric() || c == '_') {
        CharCat::Word
    } else {
        CharCat::Other
    }
}

/// 語の単位の削除（Ctrl+Backspace・Ctrl+Delete）の区切り。CodeMirror の charCategorizer と
/// 同じく、語の文字（かな・漢字を含む文字・数字・_）・空白・それ以外の 3 種類の、同じ種類の続きを 1 つにする。
/// 戻り値は（始まりの位置, 文字）。書記素の途中では区切らない
fn word_groups(s: &str) -> Vec<(usize, &str)> {
    let kind = |g: &str| {
        let c = g.chars().next().unwrap_or(' ');
        if c.is_whitespace() {
            0
        } else if c.is_alphanumeric() || c == '_' {
            1
        } else {
            2
        }
    };
    let mut out: Vec<(usize, &str)> = Vec::new();
    let mut last = None;
    for (i, g) in s.grapheme_indices(true) {
        let k = kind(g);
        match out.last_mut() {
            Some((start, run)) if last == Some(k) => *run = &s[*start..i + g.len()],
            _ => out.push((i, g)),
        }
        last = Some(k);
    }
    out
}

/// 本文を丸ごと入れ替えるとき（外のアプリでの書き換えの取り込み）の、変わった行の範囲。同じ頭の行と同じ尻の行を除く（R160）
pub fn changed_lines(old: &str, new: &str) -> LineSplice {
    let (a, b): (Vec<&str>, Vec<&str>) = (old.split('\n').collect(), new.split('\n').collect());
    let head = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let tail = a[head..]
        .iter()
        .rev()
        .zip(b[head..].iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    LineSplice {
        old: head..a.len() - tail,
        new_count: b.len() - tail - head,
    }
}

/// 続けて当てた変更（それぞれの変わった行と、当てる前の行の数）を、1 つの変わった行の範囲にまとめる。
/// どの変更も触っていないのは、頭の行（どの変更の始まりよりも前）と、尻の行（どの変更の終わりよりも後。
/// 尻から数えた行の位置は、その後の変更でも変わらない）。その間を、前の `old_total` 行から後の `new_total` 行への置き換えとする
fn merged_splice(old_total: usize, new_total: usize, steps: &[(LineSplice, usize)]) -> LineSplice {
    let head = steps.iter().map(|(s, _)| s.old.start).min().unwrap_or(0);
    let tail = steps
        .iter()
        .map(|(s, before)| before.saturating_sub(s.old.end))
        .min()
        .unwrap_or(0);
    let head = head.min(old_total).min(new_total);
    let tail = tail.min(old_total - head).min(new_total - head);
    LineSplice {
        old: head..old_total - tail,
        new_count: new_total - tail - head,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // 画面で、旗の絵文字の行へ ↓ で動くと、カーソルが旗の 2 つの字の間に入った（2026-11-29）
    #[test]
    fn 書記素の途中は頭へそろえる() {
        let b = Buffer::new("ab\n🇯🇵x");
        let l1 = b.line_range(1).start;
        assert_eq!(b.grapheme_floor(l1 + 4), l1);
        assert_eq!(b.grapheme_floor(l1 + 8), l1 + 8);
        assert_eq!(b.grapheme_floor(b.len()), b.len());
        assert_eq!(b.grapheme_floor(1), 1);
    }

    #[test]
    fn 読み直しても版は戻らない() {
        // 版で覚えた値（文字数・このメモのタグ）が、読み直しの後に古いまま使われないよう、版は前へだけ進む
        let mut b = Buffer::new("#a");
        let before = b.version();
        b.reset("#b");
        assert!(b.version() > before);
        // 読み直した中身は保存済み（未保存の変更ではない）
        assert!(!b.is_dirty());
        assert_eq!(b.text(), "#b");
    }

    #[test]
    fn 三回クリックで行を選ぶ() {
        let b = Buffer::new("ab\ncd");
        assert_eq!(b.line_selection(1), 0..3);
        assert_eq!(b.line_selection(4), 3..5);
    }

    // R150: Ctrl+←→ は CodeMirror の moveByGroup と同じ。期待値は、Electron 版の編集欄で同じ操作をした結果
    // （tools/cm-parity の場面の表。位置は UTF-16 で、ここでは字の数で書く）
    #[test]
    fn ctrl_矢印は改行をまたいで次の語の境目まで進む() {
        let at = |b: &Buffer, chars: usize| {
            b.text()
                .char_indices()
                .nth(chars)
                .map_or(b.len(), |(i, _)| i)
        };
        let b = Buffer::new("一つ目の段落です。\n\n二つ目の段落 with English words here.\n");
        // 空行の頭から ← : 改行 2 つ（空白）を越え、「。」（その他）の前で止まる
        assert_eq!(b.move_by_group(at(&b, 10), false), at(&b, 8));
        // 空行の頭から → : 改行を越え、「二つ目の段落」（語）の後ろまで
        assert_eq!(b.move_by_group(at(&b, 10), true), at(&b, 17));
        // 最後の空の行の頭から ← : 改行と「.」を越え、「here」の後ろ
        assert_eq!(b.move_by_group(at(&b, 43), false), at(&b, 41));
        let hr = Buffer::new("上\n\n---\n\n下\n");
        // 記号の並び（---）は 1 つの塊
        let h = |chars: usize| {
            hr.text()
                .char_indices()
                .nth(chars)
                .map_or(hr.len(), |(i, _)| i)
        };
        assert_eq!(hr.move_by_group(h(2), true), h(6));
        assert_eq!(hr.move_by_group(h(2), false), 0);
        // 本文の頭・尻では止まる
        assert_eq!(hr.move_by_group(0, false), 0);
        assert_eq!(hr.move_by_group(hr.len(), true), hr.len());
    }

    // R154: ダブルクリックは CodeMirror の groupAt と同じ
    #[test]
    fn ダブルクリックは押した字と同じ種類の続きを行の中で選ぶ() {
        let b = Buffer::new("本文 **太字** と *斜体*\n\nabc def");
        let at = |chars: usize| {
            b.text()
                .char_indices()
                .nth(chars)
                .map_or(b.len(), |(i, _)| i)
        };
        assert_eq!(b.group_at(at(0)), at(0)..at(2)); // 「本文」
        assert_eq!(b.group_at(at(2)), at(2)..at(3)); // 押した字が空白なら、空白の続き
        assert_eq!(b.group_at(at(3)), at(3)..at(5)); // 「**」
        let blank = at(17);
        assert_eq!(b.group_at(blank), blank..blank); // 空の行では選ばない
        assert_eq!(b.group_at(b.len()), b.len() - 3..b.len()); // 行の尻では前の字の続き（def）
    }

    // CodeMirror の cursorGroupRight/Left: 語の文字（かな・漢字も）・空白・それ以外の続きでまとめて動く
    #[test]
    fn 日本語の文は語の文字の続きで動く() {
        let b = Buffer::new("今日は良い天気です。hello world");
        let s = "今日は良い天気です".len();
        assert_eq!(b.next_word(0), s);
        assert_eq!(b.next_word(s), s + "。".len());
        assert_eq!(b.prev_word(s), 0);
        assert_eq!(b.prev_word(b.len()), b.len() - "world".len());
    }

    // CodeMirror の履歴は、変換中の編集（input.type.compose）を時間に関わらず 1 つにまとめる
    #[test]
    fn 変換中の書き換えと確定は_1_回で戻る() {
        let c = Selection::caret;
        let mut b = Buffer::new("");
        b.replace(0..0, "き", c(0), c(3), EditKind::Compose)
            .unwrap();
        b.replace(0..3, "きょう", c(3), c(9), EditKind::Compose)
            .unwrap();
        // 候補を選ぶのに 1 秒より長くかかり、IME が文節を選んでいる
        std::thread::sleep(Duration::from_millis(1100));
        let clause = Selection { anchor: 0, head: 9 };
        b.replace(0..9, "今日", clause, c(6), EditKind::Compose)
            .unwrap();
        b.end_compose();
        b.undo();
        assert_eq!(b.text(), "");
    }

    #[test]
    // 次の変換の最初の変更は、ふつうの打鍵と同じ決まり（CodeMirror の "input.type.compose.start"。@codemirror/view
    // dist/index.js 4468 行）: 500ms 空けば別のまとまり、続けて変換すれば前の変換と 1 つ（R163）
    fn 次の変換は_500ms_空けば別の取り消しになる() {
        let c = Selection::caret;
        let mut b = Buffer::new("");
        b.replace(0..0, "今日", c(0), c(6), EditKind::Compose)
            .unwrap();
        b.end_compose();
        std::thread::sleep(Duration::from_millis(550));
        b.replace(6..6, "は", c(6), c(9), EditKind::Compose)
            .unwrap();
        b.end_compose();
        b.undo();
        assert_eq!(b.text(), "今日");
        let mut b = Buffer::new("");
        b.replace(0..0, "今日", c(0), c(6), EditKind::Compose)
            .unwrap();
        b.end_compose();
        b.replace(6..6, "は", c(6), c(9), EditKind::Compose)
            .unwrap();
        b.end_compose();
        b.undo();
        assert_eq!(b.text(), "");
    }

    // CodeMirror の selectedLineBlocks: 次の行の頭で終わる選択は、その行を含めない
    #[test]
    fn 次の行の頭で終わる選択はその行を含めない() {
        let b = Buffer::new("a\nb\nc");
        assert_eq!(b.selected_lines(0..2), (0, 0));
        assert_eq!(b.selected_lines(0..3), (0, 1));
        // 空の選択（カーソル）は、その行
        assert_eq!(b.selected_lines(2..2), (1, 1));
    }

    #[test]
    fn plan_edits_keeps_selections() {
        // 2 行のそれぞれを ** で囲み、選択は中身のまま残す
        let all = [
            Selection { anchor: 0, head: 2 },
            Selection { anchor: 3, head: 5 },
        ];
        let wanted = vec![
            Some((0..2, "**aa**".to_owned(), (2, 4))),
            Some((3..5, "**bb**".to_owned(), (2, 4))),
        ];
        let (edits, moved) = plan_edits_sel(&all, wanted);
        assert_eq!(edits.len(), 2);
        assert_eq!(moved[0], Selection { anchor: 2, head: 4 });
        // 前の編集で 4 バイト増えた分だけ後ろへ
        assert_eq!(
            moved[1],
            Selection {
                anchor: 9,
                head: 11
            }
        );
        // 範囲の先頭より前へ戻る選択（負のずれ）も扱う
        let (_, moved) = plan_edits_sel(
            &[Selection::caret(5)],
            vec![Some((3..6, String::new(), (-3, -3)))],
        );
        assert_eq!(moved[0], Selection::caret(0));
    }
    fn caret(i: usize) -> Selection {
        Selection::caret(i)
    }

    #[test]
    fn lines() {
        let b = Buffer::new("ab\n\ncd");
        assert_eq!(b.line_count(), 3);
        assert_eq!(b.line_range(0), 0..2);
        assert_eq!(b.line_range(1), 3..3);
        assert_eq!(b.line_range(2), 4..6);
        assert_eq!(b.line_of(3), 1);
        assert_eq!(b.line_of(6), 2);
        assert_eq!(Buffer::new("").line_count(), 1);
    }

    #[test]
    fn replace_reports_changed_lines() {
        let mut b = Buffer::new("a\nb\nc");
        // 2 行目に改行を 2 つ入れる → 1 行が 3 行に
        let s = b
            .replace(2..3, "x\ny\nz", caret(2), caret(7), EditKind::Other)
            .unwrap();
        assert_eq!(b.text(), "a\nx\ny\nz\nc");
        assert_eq!(
            s,
            LineSplice {
                old: 1..2,
                new_count: 3
            }
        );
        // 2〜4 行目を消して 1 行に
        let s = b
            .replace(2..7, "", caret(7), caret(2), EditKind::Deleting)
            .unwrap();
        assert_eq!(b.text(), "a\n\nc");
        assert_eq!(
            s,
            LineSplice {
                old: 1..4,
                new_count: 1
            }
        );
    }

    #[test]
    fn typing_is_grouped_for_undo() {
        let mut b = Buffer::new("");
        for (i, ch) in ["あ", "い", "う"].iter().enumerate() {
            let at = i * 3;
            b.replace(at..at, ch, caret(at), caret(at + 3), EditKind::Typing)
                .unwrap();
        }
        assert!(b.is_dirty());
        let (sel, _) = b.undo().unwrap();
        assert_eq!(b.text(), "");
        assert_eq!(sel.main, caret(0));
        let (sel, _) = b.redo().unwrap();
        assert_eq!(b.text(), "あいう");
        assert_eq!(sel.main, caret(9));
        assert!(b.undo().is_some());
        assert!(b.undo().is_none());
    }

    #[test]
    // R163: CodeMirror の history と同じく、改行（Enter）は新しいまとまりを始め、続けて打った字・消した字はそこに入る
    fn 改行は新しいまとまりを始め_続けて打った字と消した字はそこに入る() {
        let mut b = Buffer::new("");
        b.replace(0..0, "a", caret(0), caret(1), EditKind::Typing)
            .unwrap();
        b.replace(1..1, "\n", caret(1), caret(2), EditKind::Typing)
            .unwrap();
        b.replace(2..2, "b", caret(2), caret(3), EditKind::Typing)
            .unwrap();
        b.replace(2..3, "", caret(3), caret(2), EditKind::Deleting)
            .unwrap();
        b.undo();
        assert_eq!(b.text(), "a");
        b.undo();
        assert_eq!(b.text(), "");
        // 書式・貼り付け（Other）は、前の打鍵とまとめない
        let mut b = Buffer::new("");
        b.replace(0..0, "a", caret(0), caret(1), EditKind::Typing)
            .unwrap();
        b.replace(0..1, "**a**", caret(1), caret(3), EditKind::Other)
            .unwrap();
        b.undo();
        assert_eq!(b.text(), "a");
        // 500ms 空けば、別のまとまり（newGroupDelay）
        std::thread::sleep(Duration::from_millis(550));
        b.replace(1..1, "c", caret(1), caret(2), EditKind::Typing)
            .unwrap();
        b.undo();
        assert_eq!(b.text(), "a");
    }

    #[test]
    fn replace_many_is_one_undo_step() {
        let mut b = Buffer::new("a\nb\nc");
        let before = Cursors {
            main: caret(0),
            extra: vec![caret(2), caret(4)],
        };
        let after = Cursors {
            main: caret(1),
            extra: vec![caret(4), caret(7)],
        };
        let edits = [
            (0..0, "-".to_owned()),
            (2..2, "-".to_owned()),
            (4..4, "-".to_owned()),
        ];
        b.replace_many(&edits, before.clone(), after.clone(), EditKind::Typing)
            .unwrap();
        assert_eq!(b.text(), "-a\n-b\n-c");
        // 続けて打った文字は、複数カーソルでもまとめて戻る
        let edits = [
            (1..1, "x".to_owned()),
            (4..4, "x".to_owned()),
            (7..7, "x".to_owned()),
        ];
        let after2 = Cursors {
            main: caret(2),
            extra: vec![caret(6), caret(10)],
        };
        b.replace_many(&edits, after, after2, EditKind::Typing)
            .unwrap();
        assert_eq!(b.text(), "-xa\n-xb\n-xc");
        let (sel, _) = b.undo().unwrap();
        assert_eq!(b.text(), "a\nb\nc");
        assert_eq!(sel, before);
    }

    #[test]
    fn plan_moves_cursors_by_earlier_edits() {
        // 「ab|cd|ef」の 2 か所と、選択（ef）。前の 2 か所に「XY」を入れ、選択は動かすだけ
        let all = [caret(2), caret(4), Selection { anchor: 4, head: 6 }];
        let wanted = vec![
            Some((2..2, "XY".to_owned(), 2)),
            Some((4..4, "XY".to_owned(), 1)),
            None,
        ];
        let (edits, moved) = plan_edits(&all, wanted);
        assert_eq!(edits.len(), 2);
        assert_eq!(moved[0], caret(4)); // 2 + 2
        assert_eq!(moved[1], caret(4 + 2 + 1)); // 前の編集で 2 ずれ、入れた文字の 1 文字目の後ろ
        assert_eq!(
            moved[2],
            Selection {
                anchor: 8,
                head: 10
            }
        );
        // 重なる編集は飛ばす（カーソルは動かすだけ）
        let all = [Selection { anchor: 0, head: 3 }, caret(2)];
        let wanted = vec![
            Some((0..3, String::new(), 0)),
            Some((1..2, String::new(), 0)),
        ];
        let (edits, moved) = plan_edits(&all, wanted);
        assert_eq!(edits.len(), 1);
        assert_eq!(moved[1], caret(0)); // 消した範囲の中なので、消した所へ寄せる
    }

    #[test]
    fn cursors_are_sorted_and_merged() {
        let c = Cursors {
            main: caret(5),
            extra: vec![
                caret(1),
                caret(5),
                Selection { anchor: 2, head: 4 },
                caret(3),
            ],
        }
        .normalize();
        // 同じ位置・重なった選択は 1 つにまとめる
        assert_eq!(c.main, caret(5));
        assert_eq!(c.extra, vec![caret(1), Selection { anchor: 2, head: 4 }]);
        let (all, main) = c.sorted();
        assert_eq!(all.len(), 3);
        assert_eq!(main, 2);
    }

    #[test]
    fn saved_state() {
        let mut b = Buffer::new("x");
        assert!(!b.is_dirty());
        b.replace(1..1, "y", caret(1), caret(2), EditKind::Typing)
            .unwrap();
        b.mark_saved();
        assert!(!b.is_dirty());
        b.undo();
        assert!(b.is_dirty());
        // ほかのアプリでの書き換えを覚えたら、未保存かはディスクの新しい中身と比べる（R164 の続き）
        let mut d = Buffer::new("前");
        d.replace(3..3, "x", caret(3), caret(4), EditKind::Typing)
            .unwrap();
        d.set_disk_text("新");
        d.undo();
        assert_eq!(d.text(), "前");
        assert!(d.is_dirty(), "前の本文は、ディスクの新しい中身と違う");
        d.reset("新");
        assert!(!d.is_dirty());
        // 保存した時の本文に戻れば、未保存でない（R164。Electron 版は本文どうしを比べる）
        b.redo();
        assert!(!b.is_dirty());
        b.replace(2..2, "z", caret(2), caret(3), EditKind::Other)
            .unwrap();
        assert!(b.is_dirty());
        b.undo();
        assert!(!b.is_dirty());
    }

    #[test]
    fn boundaries_and_words() {
        let b = Buffer::new("a👍🏽b\nhello world");
        assert_eq!(b.next_boundary(1), 1 + "👍🏽".len()); // 肌の色付きの絵文字は 1 文字
        assert_eq!(b.prev_boundary(1 + "👍🏽".len()), 1);
        let line2 = b.line_range(1).start;
        assert_eq!(b.prev_boundary(line2), line2 - 1); // 行頭からは前の行の末尾へ
        assert_eq!(b.next_word(line2), line2 + 5);
        assert_eq!(b.next_word(line2 + 5), line2 + 11);
        assert_eq!(b.prev_word(line2 + 11), line2 + 6);
    }

    // 列は書記素で数える（国旗・肌の色付きの絵文字の途中にカーソルを置かない）
    #[test]
    fn 列は書記素で数える() {
        let b = Buffer::new("ab\n🇯🇵x");
        let l1 = b.line_range(1).start;
        assert_eq!(b.offset_in_line(1, 1), l1 + "🇯🇵".len());
        assert_eq!(b.column_of(l1 + "🇯🇵".len()), 1);
    }
    #[test]
    fn columns_and_utf16() {
        let b = Buffer::new("あい𠮷\nab");
        assert_eq!(b.column_of(6), 2);
        assert_eq!(b.offset_in_line(1, 1), b.line_range(1).start + 1);
        assert_eq!(b.offset_in_line(1, 99), b.len()); // 短い行は末尾
        assert_eq!(b.utf16_of(10), 4); // 𠮷 は 2 単位
        assert_eq!(b.offset_from_utf16(4), 10);
        assert_eq!(b.offset_from_utf16(99), b.len());
    }

    // ---- 無作為の編集（Electron 版の test/renderer/randomops.js の、本文と元に戻すの部分。docs/parity-random.md） ----

    /// 本文の中の、文字の境目の位置を無作為に 1 つ
    fn boundary(b: &Buffer, r: &mut jade_core::seeded::Rng) -> usize {
        let ats: Vec<usize> = b
            .text()
            .char_indices()
            .map(|(i, _)| i)
            .chain([b.len()])
            .collect();
        *r.pick(&ats)
    }

    /// 行の先頭の位置・UTF-16 の往復・文字の境目が、本文と食い違っていないか
    fn consistent(b: &Buffer) -> Result<(), String> {
        let text = b.text();
        if b.line_count() != text.matches('\n').count() + 1 {
            return Err(format!(
                "行の数 {} が本文と合わない: {text:?}",
                b.line_count()
            ));
        }
        for l in 0..b.line_count() {
            let r = b.line_range(l);
            if r.start > r.end || r.end > text.len() || text[r.clone()].contains('\n') {
                return Err(format!("{l} 行目の範囲 {r:?} がおかしい: {text:?}"));
            }
        }
        for (i, _) in text.char_indices().chain([(text.len(), ' ')]) {
            if b.offset_from_utf16(b.utf16_of(i)) != i {
                return Err(format!("位置 {i} が UTF-16 の往復で変わる: {text:?}"));
            }
        }
        Ok(())
    }

    fn within(b: &Buffer, c: &Cursors) -> bool {
        std::iter::once(c.main)
            .chain(c.extra.iter().copied())
            .all(|s| {
                [s.anchor, s.head]
                    .iter()
                    .all(|&p| p <= b.len() && b.text().is_char_boundary(p))
            })
    }

    /// 変わった行の範囲の外の行が、前と後で同じか（頭の行と尻の行）、範囲の行の数が後の本文と合うか（R140）
    fn splice_ok(before: &str, after: &str, s: &LineSplice) -> Result<(), String> {
        let (a, z): (Vec<&str>, Vec<&str>) =
            (before.split('\n').collect(), after.split('\n').collect());
        let tail = a
            .len()
            .checked_sub(s.old.end)
            .ok_or(format!("範囲 {s:?} が前の行の数 {} を超える", a.len()))?;
        if s.old.start + s.new_count + tail != z.len() {
            return Err(format!(
                "範囲 {s:?} の行の数が後の本文（{} 行）と合わない",
                z.len()
            ));
        }
        if a[..s.old.start] != z[..s.old.start] || a[s.old.end..] != z[z.len() - tail..] {
            return Err(format!("範囲 {s:?} の外の行が変わった"));
        }
        Ok(())
    }

    /// 元に戻す・やり直すは、変わった行だけを返す（文書の全部を返すと、編集欄の一覧が全部の行の高さを捨て、
    /// スクロールが一番上へ戻った。R140）。返した範囲で行を組み直すと、本文と同じ行の並びになる
    #[test]
    fn 丸ごと入れ替えた本文は_変わった行だけを返す() {
        let old: String = (0..100).map(|i| format!("行 {i}\n")).collect();
        for new in [
            old.replace("行 50\n", "行 50 を変えた\n"),
            old.replace("行 50\n", "行 50\n足した\n"),
            old.replace("行 50\n行 51\n", ""),
            format!("頭\n{old}尻"),
            String::new(),
            old.clone() + "末尾",
        ] {
            let s = changed_lines(&old, &new);
            splice_ok(&old, &new, &s).unwrap();
        }
        let s = changed_lines(&old, &old.replace("行 50\n", "行 50 を変えた\n"));
        assert_eq!((s.old, s.new_count), (50..51, 1));
    }

    #[test]
    fn 元に戻す_やり直すは_変わった行だけを返す() {
        let text: String = (0..200).map(|i| format!("行 {i}\n")).collect();
        let mut b = Buffer::new(text.clone());
        let at = b.line_range(150).start + "行 ".len();
        b.replace(
            at..at,
            "あ\nい",
            Selection::caret(at),
            Selection::caret(at + 7),
            EditKind::Other,
        )
        .unwrap();
        let lines_after_edit = b.line_count();
        let (_, splice) = b.undo().unwrap();
        assert_eq!(
            splice.old,
            150..152,
            "元に戻す: 変わった行だけ（2 行に分けた 150 行目を 1 行に戻す）"
        );
        assert_eq!(splice.new_count, 1);
        assert_eq!(b.text(), text);
        let (_, splice) = b.redo().unwrap();
        assert_eq!(splice.old, 150..151, "やり直す");
        assert_eq!(splice.new_count, 2);
        assert_eq!(b.line_count(), lines_after_edit);
        // 最後の行の末尾・先頭の行でも、範囲は行の数の中
        let end = b.text().len();
        b.replace(
            end..end,
            "末尾",
            Selection::caret(end),
            Selection::caret(end + 6),
            EditKind::Other,
        )
        .unwrap();
        let (_, splice) = b.undo().unwrap();
        assert!(
            splice.old.end <= b.line_count() + 1 && splice.old.start >= b.line_count() - 2,
            "{splice:?}"
        );
    }

    #[test]
    fn 無作為の編集と元に戻すで_本文がこわれず_押し切ると最初の本文に戻る() {
        // 打つ文字（Markdown の記号・改行・日本語・サロゲートペア・結合文字）
        const PIECES: &[&str] = &[
            "a", "あ", "\n", "**", "`", "[[", "- ", "| x |", "𠮷", "🇯🇵", "e\u{301}", "",
        ];
        const FIRST: &[&str] = &[
            "",
            "# 見出し\n\n本文 **太字**\n",
            "- 項目\n  - 入れ子\n",
            "| a | b |\n|---|---|\n",
            "あ𠮷\n\n",
        ];
        jade_core::seeded::for_each_seed(0, 300, |r| {
            let first = *r.pick(FIRST);
            let mut b = Buffer::new(first);
            // 最後に編集したときの本文（元に戻したあと、やり直しを押し切ると、ここへ戻る）
            let mut top = first.to_owned();
            let mut log = Vec::new();
            for _ in 0..1 + r.below(40) {
                let version = b.version();
                match r.below(10) {
                    // 1 か所の置き換え（打つ・消す・まとめて 1 回の編集）
                    0..=4 => {
                        let (a, z) = (boundary(&b, r), boundary(&b, r));
                        let range = a.min(z)..a.max(z);
                        let new = *r.pick(PIECES);
                        let kind = *r.pick(&[
                            EditKind::Typing,
                            EditKind::Deleting,
                            EditKind::Other,
                            EditKind::Compose,
                        ]);
                        log.push(format!("置き換え {range:?} → {new:?}（{kind:?}）"));
                        let after = Selection::caret(range.start + new.len());
                        b.replace(range.clone(), new, Selection::caret(range.end), after, kind)
                            .unwrap();
                        top = b.text().to_owned();
                    }
                    // 複数カーソルの編集（重ならない範囲をまとめて）
                    5 => {
                        let mut ats: Vec<usize> = (0..4).map(|_| boundary(&b, r)).collect();
                        ats.sort();
                        ats.dedup();
                        let edits: Vec<(Range<usize>, String)> = ats
                            .chunks(2)
                            .map(|c| {
                                (
                                    c[0]..*c.last().unwrap_or(&c[0]),
                                    (*r.pick(PIECES)).to_owned(),
                                )
                            })
                            .collect();
                        log.push(format!("まとめて置き換え {edits:?}"));
                        let before = b.text().to_owned();
                        let s = b
                            .replace_many(
                                &edits,
                                Selection::caret(0).into(),
                                Selection::caret(0).into(),
                                EditKind::Other,
                            )
                            .unwrap();
                        splice_ok(&before, b.text(), &s)
                            .map_err(|e| format!("{e}\n{}", log.join("\n")))?;
                        top = b.text().to_owned();
                    }
                    6 => {
                        log.push("変換の終わり".into());
                        b.end_compose();
                    }
                    7 | 8 => {
                        log.push("元に戻す".into());
                        let before = b.text().to_owned();
                        if let Some((c, s)) = b.undo()
                            && (!within(&b, &c) || splice_ok(&before, b.text(), &s).is_err())
                        {
                            splice_ok(&before, b.text(), &s)
                                .map_err(|e| format!("{e}\n{}", log.join("\n")))?;
                            return Err(format!(
                                "元に戻したあとの選択 {c:?} が本文の外か文字の途中\n{}",
                                log.join("\n")
                            ));
                        }
                    }
                    _ => {
                        log.push("やり直す".into());
                        let before = b.text().to_owned();
                        if let Some((c, s)) = b.redo()
                            && (!within(&b, &c) || splice_ok(&before, b.text(), &s).is_err())
                        {
                            splice_ok(&before, b.text(), &s)
                                .map_err(|e| format!("{e}\n{}", log.join("\n")))?;
                            return Err(format!(
                                "やり直したあとの選択 {c:?} が本文の外か文字の途中\n{}",
                                log.join("\n")
                            ));
                        }
                    }
                }
                consistent(&b).map_err(|e| format!("{e}\n{}", log.join("\n")))?;
                if b.version() < version {
                    return Err(format!("版が戻った\n{}", log.join("\n")));
                }
            }
            while b.undo().is_some() {}
            if b.text() != first {
                return Err(format!(
                    "元に戻すを押し切っても、最初の本文 {first:?} に戻らない: {:?}\n{}",
                    b.text(),
                    log.join("\n")
                ));
            }
            while b.redo().is_some() {}
            if b.text() != top {
                return Err(format!(
                    "やり直しを押し切っても、最後に編集した本文 {top:?} に戻らない: {:?}\n{}",
                    b.text(),
                    log.join("\n")
                ));
            }
            consistent(&b).map_err(|e| format!("{e}\n{}", log.join("\n")))
        });
    }
    // 裏で書き終えたとき、書いた版と書いた本文で印を落とす（R162 の 3 と R164 の saved_text の継ぎ目）
    #[test]
    fn 書いた本文で保存済みにすると_書く間の編集を取り違えない() {
        let c = Selection::caret;
        let mut b = Buffer::new("前");
        b.replace(3..3, "書く", c(3), c(9), EditKind::Other)
            .unwrap();
        let (v, written) = (b.version(), b.text().to_owned());
        // 書いている間に打つ
        b.replace(9..9, "打つ", c(9), c(15), EditKind::Other)
            .unwrap();
        b.mark_saved_as(v, written.clone());
        assert!(b.is_dirty(), "書いている間に打った字まで保存済みになった");
        // 元に戻して、書いた本文に戻れば保存済み
        b.undo();
        assert_eq!(b.text(), written);
        assert!(!b.is_dirty(), "書いた本文と同じなのに未保存");
        // さらに書く前の本文まで戻すと、ファイル（書いた本文）と違うので未保存
        b.undo();
        assert_eq!(b.text(), "前");
        assert!(b.is_dirty(), "書く前の本文に戻したのに保存済みになった");
    }

    /// 成り立たない範囲（逆・本文の外・字の途中。日本語・絵文字・結合文字の中）で置き換えても、panic せず、本文・版・元に戻すの
    /// 履歴を変えない。前は self.text[range] で panic し、画面のスレッドで巻き戻せずにアプリが終わった（2.5.0 から。
    /// 「[[」→ Ctrl+Z → Enter で 123..8 が来た）。配った版では、呼んだ側が Err を受けて、エラーのログに書いて戻る
    #[test]
    fn 成り立たない範囲で置き換えても落ちず本文を変えない() {
        use std::panic::{AssertUnwindSafe, catch_unwind};
        // 日本語 0..9・絵文字 9..13・e 13・結合文字 U+0301 14..16・x 16
        let text = "日本語😀e\u{301}x";
        #[allow(clippy::reversed_empty_ranges)]
        let bad = [5..2, 0..100, 18..18, 1..3, 0..1, 10..13, 9..11, 15..16];
        for r in bad {
            let mut b = Buffer::new(text);
            let v = b.version();
            let ok = catch_unwind(AssertUnwindSafe(|| {
                let _ = b.replace(r.clone(), "x", caret(0), caret(0), EditKind::Other);
            }));
            assert!(ok.is_ok(), "{r:?} で panic した");
            assert_eq!(b.text(), text, "{r:?} で本文が変わった");
            assert_eq!(b.version(), v, "{r:?} で版が進んだ");
            assert!(b.undo().is_none(), "{r:?} で元に戻すの履歴に残った");
        }
    }

    /// まとめての置き換えも、どれかの範囲が成り立たない（字の途中・重なる・順でない）なら、どれも置き換えない
    #[test]
    fn 成り立たない範囲を含むまとめての置き換えは何も変えない() {
        use std::panic::{AssertUnwindSafe, catch_unwind};
        let text = "日本語😀e\u{301}x";
        let sets: [Vec<(Range<usize>, String)>; 3] = [
            vec![(0..3, "a".into()), (10..11, "b".into())],
            vec![(0..6, "a".into()), (3..9, "b".into())],
            vec![(6..9, "a".into()), (0..3, "b".into())],
        ];
        for edits in sets {
            let mut b = Buffer::new(text);
            let ok = catch_unwind(AssertUnwindSafe(|| {
                let _ = b.replace_many(
                    &edits,
                    Selection::caret(0).into(),
                    Selection::caret(0).into(),
                    EditKind::Other,
                );
            }));
            assert!(ok.is_ok(), "{edits:?} で panic した");
            assert_eq!(b.text(), text, "{edits:?} で本文が変わった");
            assert!(b.undo().is_none(), "{edits:?} で元に戻すの履歴に残った");
        }
    }

    /// 成り立たない範囲の Err は、原因をたどる数（範囲・本文の長さ・版）を持つ（本文の中身は持たない）
    #[test]
    fn 成り立たない範囲の_err_は範囲と長さと版を持つ() {
        let mut b = Buffer::new("日本");
        let v = b.version();
        let e = b
            .replace(1..2, "x", caret(0), caret(0), EditKind::Other)
            .unwrap_err();
        assert_eq!(
            e,
            BadRange {
                range: 1..2,
                len: 6,
                version: v
            }
        );
        assert!(e.to_string().contains("1..2"));
        assert!(!e.to_string().contains("日本"), "ログに本文を出さない");
    }
}
