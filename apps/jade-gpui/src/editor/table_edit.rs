//! 表の編集（GPUI に依存しない部分）。Electron 版（renderer/tableedit.js）と同じ操作:
//!
//! - Tab / Shift+Tab … 次 / 前のセル（最後のセルで Tab を押すと行を足す）
//! - 見出しの行の最後のセルで Tab … 列の外（最後の | の後ろ）へ。そこに文字を打って Tab … 列を足し、また列の外へ /
//!   Enter … 列を足して 2 行目の最初のセルへ。何も打たずに Tab・Enter … 2 行目の最初のセルへ
//! - Enter … 下の行の同じ列。一番下の行なら、行を足さずに表の下へ抜ける（どのセルも空の行なら、その行を消して抜ける）
//!   （列の外と、一番下の行の Enter は、Electron 版とわざと違える。2026-12-27 のユーザーの頼み。docs/PARITY.md）
//! - 「| 項目 | 値 |」だけの行の末尾で Enter … 表にする
//! - Alt+↑↓ … 行の入れ替え / Shift+Alt+矢印 … 行・列を足す / Shift+Alt+F … 表を整える
//! - 列の入れ替え・並べ替え・寄せ方・行と列の削除（コマンドパレット）
//! - タブ・カンマ区切りの文字（Excel のセルの貼り付けなど）を表にする
//!
//! どの操作でも、列の幅（全角は 2 文字分）をそろえて書き直す。

use std::cmp::Ordering;
use std::ops::Range;

use crate::doc::DocLine;
use crate::table::{display_width, split_cells};

/// 列の寄せ方
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Align {
    #[default]
    None,
    Left,
    Center,
    Right,
}

fn align_of(c: &str) -> Align {
    match (c.starts_with(':'), c.ends_with(':') && c.len() > 1) {
        (true, true) => Align::Center,
        (false, true) => Align::Right,
        (true, false) => Align::Left,
        (false, false) => Align::None,
    }
}

/// カーソルのある表
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Table {
    /// 表の行（行の番号。見出しから最後の行まで）
    pub lines: Range<usize>,
    /// セルの文字（区切りの行を除く。1 行目が見出し）
    pub rows: Vec<Vec<String>>,
    pub aligns: Vec<Align>,
    /// カーソルのセル（row は rows の番号）
    pub row: usize,
    pub col: usize,
}

/// 表の操作
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TableOp {
    RowAbove,
    RowBelow,
    ColLeft,
    ColRight,
    ColMoveLeft,
    ColMoveRight,
    SortAsc,
    SortDesc,
    DeleteRow,
    DeleteCol,
    Align(Align),
    Format,
}

fn cells_of(line: &str) -> Vec<String> {
    split_cells(line)
        .into_iter()
        .map(|r| line[r].to_owned())
        .collect()
}

/// 行 `line_ix` の `col_byte`（行の中の位置）にカーソルがあるときの表（表の中でなければ None）
pub fn table_at(lines: &[DocLine], line_ix: usize, col_byte: usize) -> Option<Table> {
    lines.get(line_ix)?.table.as_ref()?;
    let mut start = line_ix;
    while !lines[start].table.as_ref()?.header {
        start = start.checked_sub(1)?;
    }
    let mut end = start + 1;
    while lines
        .get(end)
        .and_then(|l| l.table.as_ref())
        .is_some_and(|t| !t.header)
    {
        end += 1;
    }
    let texts: Vec<&str> = lines[start..end].iter().map(|l| l.text.as_str()).collect();
    if texts.len() < 2 {
        return None;
    }
    let aligns = cells_of(texts[1]).iter().map(|c| align_of(c)).collect();
    let rows: Vec<Vec<String>> = std::iter::once(texts[0])
        .chain(texts[2..].iter().copied())
        .map(cells_of)
        .collect();
    let col = cell_at(texts[line_ix - start], col_byte);
    let k = line_ix - start;
    // 区切りの行にいれば、1 行目のデータ行とみなす。データ行が無ければ見出しの行とみなす
    let row = if k == 0 { 0 } else { (k - 1).max(1) }.min(rows.len() - 1);
    Some(Table {
        lines: start..end,
        rows,
        aligns,
        row,
        col,
    })
}

/// 行の `col_byte` にあるカーソルのセル（カーソルより前にある | の数で決める。最後の | の後ろは、列の数と同じ番号）
fn cell_at(line: &str, col_byte: usize) -> usize {
    let before = &line[..col_byte.min(line.len())];
    let lead = usize::from(line.trim_start().starts_with('|'));
    unescaped_pipes(before).saturating_sub(lead)
}

/// 見出しの行（`line_ix`）の、列の外（区切りの行の列より後ろ）にカーソルがあり、そこに打った文字で見出しのセルが
/// 増えているときの、列を足した表。見出しと区切りの行のセルの数が違う間は表とみなさないので（table.rs の find_tables）、
/// table_at では見つからない。カーソルは列の外（col は列の数）。当てはまらなければ None
pub fn table_with_outside_cell(
    lines: &[DocLine],
    line_ix: usize,
    col_byte: usize,
) -> Option<Table> {
    // 表の行にしてよい行か（コードの中・箇条書きなどは除く）。すでに表の行かは、見出しの行だけで見る。下の行は、「-」だけの
    // データの行を区切りの行とする別の表と読まれていることがある（見出しと区切りの行のセルの数が違う間だけ）
    let plain = |l: &DocLine| !crate::doc::never_table(&l.kind);
    let head = lines
        .get(line_ix)
        .filter(|l| plain(l) && l.table.is_none())?;
    let sep = lines.get(line_ix + 1).filter(|l| plain(l))?;
    if !crate::table::looks_like_row(&head.text) || !crate::table::is_separator(&sep.text) {
        return None;
    }
    let cells = cells_of(&head.text);
    let aligns: Vec<Align> = cells_of(&sep.text).iter().map(|c| align_of(c)).collect();
    if cells.len() <= aligns.len() || cell_at(&head.text, col_byte) < aligns.len() {
        return None;
    }
    let body = lines[line_ix + 2..]
        .iter()
        .take_while(|l| plain(l) && crate::table::looks_like_row(&l.text));
    let rows: Vec<Vec<String>> = std::iter::once(cells)
        .chain(body.map(|l| cells_of(&l.text)))
        .collect();
    let mut t = Table {
        lines: line_ix..line_ix + 1 + rows.len(),
        rows,
        aligns,
        row: 0,
        col: 0,
    };
    t.col = t.cols();
    Some(t)
}

/// 作りかけの表（見出しと区切りの行のセルの数が違い、表とみなさない行の並び）に、表の情報を付けた、描くための行
/// （付ける表が無ければ None）。そのまま描くと、秘密のセルの伏せ字が外れ、字体と行の高さも変わる。付けるのは、秘密のセルの
/// ある表（カーソルがどこにあっても、閲覧専用でも）と、見出しの列の外に文字を打っている表。`caret` はカーソルの行と行の中の位置
pub fn lines_with_loose_tables(lines: &[DocLine], caret: (usize, usize)) -> Option<Vec<DocLine>> {
    let row =
        |l: &DocLine| !crate::doc::never_table(&l.kind) && crate::table::looks_like_row(&l.text);
    let mut out: Option<Vec<DocLine>> = None;
    let mut i = 0;
    while i + 1 < lines.len() {
        let (head, sep) = (&lines[i], &lines[i + 1]);
        if head.table.is_some()
            || !row(head)
            || !row(sep)
            || !crate::table::is_separator(&sep.text)
            || split_cells(&head.text).len() == split_cells(&sep.text).len()
        {
            i += 1;
            continue;
        }
        let end = i + 2 + lines[i + 2..].iter().take_while(|l| row(l)).count();
        let texts: Vec<&str> = lines[i..end].iter().map(|l| l.text.as_str()).collect();
        let rows = crate::table::table_rows(&texts);
        let typing = caret.0 == i && table_with_outside_cell(lines, i, caret.1).is_some();
        if typing || rows.iter().any(|r| r.secret.contains(&true)) {
            let out = out.get_or_insert_with(|| lines.to_vec());
            for (line, mut info) in out[i..end].iter_mut().zip(rows) {
                info.loose = true;
                line.table = Some(info);
            }
        }
        i = end;
    }
    out
}

/// 表の行に、伏せたセル（パスワードなど）があるか
pub fn has_secret(rows: &[DocLine]) -> bool {
    rows.iter()
        .any(|l| l.table.as_ref().is_some_and(|r| r.secret.contains(&true)))
}

/// 表の下の空の行（`line_ix`。表のすぐ下か、空行を 1 行はさんだ下。Enter・Shift+Enter で抜けた所）から戻る、表の最後の
/// セル（行の番号, 列, セルの文字の末尾の、行の中の位置）。当てはまらなければ None
pub fn last_cell_above(lines: &[DocLine], line_ix: usize) -> Option<(usize, usize, usize)> {
    // 空白のある行の Shift+Tab は、字下げを戻す
    if !lines.get(line_ix)?.text.is_empty() {
        return None;
    }
    let mut last = line_ix.checked_sub(1)?;
    if lines[last].text.trim().is_empty() {
        last = last.checked_sub(1)?;
    }
    // データの行が無い表なら、区切りの行ではなく見出しの行へ
    if lines[last].table.as_ref()?.separator {
        last = last.checked_sub(1)?;
    }
    let line = &lines[last].text;
    // 見出しより多いセルは描かないので、見出しの列までで数える
    let cols = lines[last].table.as_ref()?.cols.len();
    let cells = split_cells(line);
    let cell = cells.iter().take(cols).next_back()?;
    // 空のセルは、左の | と空白 1 つの後ろ（format と同じ所）。空白が全角なら、| のすぐ後ろ（字の途中に置かない）
    let at = if cell.is_empty() {
        let bar = line[..cell.start].rfind('|').map_or(0, |i| i + 1);
        bar + usize::from(line[bar..].starts_with(' '))
    } else {
        cell.end
    };
    Some((last, cols - 1, at))
}

/// 見出しの行 `line` を書き直さずにカーソルを置ける、列の外の位置（最後の | の後ろ）。行の終わりの | を省いていれば None
pub fn outside_of(line: &str) -> Option<usize> {
    let t = line.trim_end();
    (t.ends_with('|') && cell_at(line, t.len()) >= split_cells(line).len()).then_some(t.len())
}

/// エスケープしていない | の数。split_cells と同じく、\ は次の 1 バイトと組にして飛ばす（`\\|` の | は区切り）
fn unescaped_pipes(s: &str) -> usize {
    let b = s.as_bytes();
    let (mut i, mut n) = (0, 0);
    while i < b.len() {
        match b[i] {
            b'\\' => i += 2,
            b'|' => {
                n += 1;
                i += 1;
            }
            _ => i += 1,
        }
    }
    n
}

/// 書き直した表の文字と、カーソルを置く位置（表の先頭から）
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Formatted {
    pub text: String,
    pub caret: usize,
}

impl Table {
    fn cols(&self) -> usize {
        self.rows
            .iter()
            .map(Vec::len)
            .max()
            .unwrap_or(0)
            .max(self.aligns.len())
            .max(1)
    }

    /// 行の長さ・寄せ方の数を列数にそろえ、カーソルの列を表の中に収める
    fn normalize(&mut self) {
        let cols = self.cols();
        for r in &mut self.rows {
            r.resize(cols, String::new());
        }
        self.aligns.resize(cols, Align::None);
        self.col = self.col.min(cols - 1);
    }

    fn empty_row(&self) -> Vec<String> {
        vec![String::new(); self.cols()]
    }

    /// 表の文字を作り、カーソルを (row, col) のセルの文字の末尾に置く
    pub fn format(&self, row: usize, col: usize) -> Formatted {
        let cols = self.cols();
        let rows: Vec<Vec<&str>> = self
            .rows
            .iter()
            .map(|r| {
                (0..cols)
                    .map(|i| r.get(i).map_or("", String::as_str))
                    .collect()
            })
            .collect();
        let widths: Vec<usize> = (0..cols)
            .map(|i| {
                rows.iter()
                    .map(|r| display_width(r[i]))
                    .max()
                    .unwrap_or(0)
                    .max(3)
            })
            .collect();
        let pad =
            |s: &str, w: usize| format!("{s}{}", " ".repeat(w.saturating_sub(display_width(s))));
        let line = |cells: &[&str]| {
            let inner: Vec<String> = cells
                .iter()
                .enumerate()
                .map(|(i, c)| pad(c, widths[i]))
                .collect();
            format!("| {} |", inner.join(" | "))
        };
        let sep: Vec<String> = (0..cols)
            .map(|i| {
                let w = widths[i];
                match self.aligns.get(i).copied().unwrap_or_default() {
                    Align::Center => format!(":{}:", "-".repeat(w - 2)),
                    Align::Right => format!("{}:", "-".repeat(w - 1)),
                    Align::Left => format!(":{}", "-".repeat(w - 1)),
                    Align::None => "-".repeat(w),
                }
            })
            .collect();
        let sep_refs: Vec<&str> = sep.iter().map(String::as_str).collect();
        let mut lines = vec![line(&rows[0]), line(&sep_refs)];
        lines.extend(rows[1..].iter().map(|r| line(r)));
        let row = row.min(rows.len() - 1);
        let col = col.min(cols - 1);
        // セルの先頭: その行の前の行の長さ + 「| 」+ 前のセル（幅に合わせた空白と「 | 」）
        let line_no = if row == 0 { 0 } else { row + 1 };
        let mut caret: usize = lines[..line_no].iter().map(|l| l.len() + 1).sum::<usize>() + 2;
        for (i, c) in rows[row].iter().enumerate().take(col) {
            caret += c.len() + widths[i].saturating_sub(display_width(c)) + 3;
        }
        caret += rows[row][col].len();
        Formatted {
            text: lines.join("\n"),
            caret,
        }
    }

    /// Tab: 次のセル（最後のセルなら行を足す）。見出しの行の最後のセルからは列の外へ、列の外からは 2 行目の最初のセルへ
    pub fn next_cell(mut self) -> Formatted {
        let cols = self.cols();
        if self.row == 0 && self.col + 1 == cols {
            return self.caret_outside_header();
        }
        let (mut row, mut col) = (self.row, self.col + 1);
        if col >= cols {
            col = 0;
            row += 1;
            if row >= self.rows.len() {
                let r = self.empty_row();
                self.rows.push(r);
            }
        }
        self.format(row, col)
    }

    /// Shift+Tab: 前のセル
    pub fn prev_cell(self) -> Formatted {
        let cols = self.cols();
        match (self.row, self.col) {
            (0, 0) => self.format(0, 0),
            (r, 0) => self.format(r - 1, cols - 1),
            (r, c) => self.format(r, (c - 1).min(cols - 1)),
        }
    }

    /// 表を整え、カーソルを見出しの行の列の外（最後の | の後ろ）に置く（続けて文字を打てば、また列を足せる）
    pub fn caret_outside_header(self) -> Formatted {
        let mut f = self.format(0, 0);
        f.caret = f.text.find('\n').unwrap_or(f.text.len());
        f
    }

    /// カーソルが一番下のデータの行にあるか（ここで Enter を押すと、表の下へ抜ける）
    pub fn at_last_row(&self) -> bool {
        self.row > 0 && self.row + 1 >= self.rows.len()
    }

    /// 一番下の行のどのセルも空なら消す（データの行を 1 行は残す。apply_cell の DeleteRow と同じ）。消したら true
    pub fn drop_empty_last_row(&mut self) -> bool {
        let empty = self.rows.len() > 2
            && self
                .rows
                .last()
                .is_some_and(|r| r.iter().all(|c| c.trim().is_empty()));
        if empty {
            self.rows.pop();
        }
        empty
    }

    /// Enter: 下の行の同じ列（データの行の無い表なら行を足す。一番下の行からは表の下へ抜けるので使わない）。見出しの行の列の外からは、2 行目の最初のセル
    pub fn next_row(mut self) -> Formatted {
        if self.row == 0 && self.col >= self.cols() {
            self.col = 0;
        }
        if self.row + 1 >= self.rows.len() {
            let r = self.empty_row();
            self.rows.push(r);
        }
        self.format(self.row + 1, self.col)
    }

    /// Alt+↑↓: 行を上下に入れ替える（見出し行は動かさない・見出し行とは入れ替えない）。端なら None
    pub fn move_row(mut self, down: bool) -> Option<Formatted> {
        let to = if down {
            self.row + 1
        } else {
            self.row.checked_sub(1)?
        };
        if self.row == 0 || to < 1 || to >= self.rows.len() {
            return None;
        }
        self.rows.swap(self.row, to);
        Some(self.format(to, self.col))
    }

    /// 行・列の操作。何もしないときは None
    pub fn apply(mut self, op: TableOp) -> Option<Formatted> {
        let (row, col) = self.apply_cell(op)?;
        Some(self.format(row, col))
    }

    /// 表示中の表のセルの値を書き換える（改行は <br>、| は \|）。足りないセルは足す
    pub fn set_cell(&mut self, row: usize, col: usize, value: &str) {
        let r = &mut self.rows[row];
        if r.len() <= col {
            r.resize(col + 1, String::new());
        }
        r[col] = cell_text(value);
    }

    /// 末尾に空の行を足す（セルの編集で、最後のセルで Tab を押したとき）
    pub fn push_row(&mut self) {
        let r = self.empty_row();
        self.rows.push(r);
    }

    /// 行・列の操作をして、操作の後にカーソルを置くセル（行, 列）を返す。何もしないときは None
    pub fn apply_cell(&mut self, op: TableOp) -> Option<(usize, usize)> {
        self.normalize();
        let (row, col) = (self.row, self.col);
        let cell = match op {
            // 見出し行の上には足さない（見出し行で押すと、すぐ下に足す）
            TableOp::RowAbove => {
                let at = row.max(1);
                let r = self.empty_row();
                self.rows.insert(at, r);
                (at, col)
            }
            TableOp::RowBelow => {
                let r = self.empty_row();
                self.rows.insert(row + 1, r);
                (row + 1, col)
            }
            TableOp::ColLeft | TableOp::ColRight => {
                let at = if op == TableOp::ColLeft { col } else { col + 1 };
                self.rows
                    .iter_mut()
                    .for_each(|r| r.insert(at, String::new()));
                self.aligns.insert(at, Align::None);
                (row, at)
            }
            TableOp::ColMoveLeft | TableOp::ColMoveRight => {
                let to = if op == TableOp::ColMoveLeft {
                    col.checked_sub(1)?
                } else {
                    col + 1
                };
                if to >= self.aligns.len() {
                    return None;
                }
                self.rows.iter_mut().for_each(|r| r.swap(col, to));
                self.aligns.swap(col, to);
                (row, to)
            }
            TableOp::SortAsc | TableOp::SortDesc => {
                let desc = op == TableOp::SortDesc;
                // 空のセルの行は、どちらの順でも最後に回す。同じ値の行は元の順のまま
                self.rows[1..].sort_by(|a, b| {
                    let (ea, eb) = (sort_text(&a[col]).is_empty(), sort_text(&b[col]).is_empty());
                    ea.cmp(&eb).then_with(|| {
                        if ea {
                            return Ordering::Equal;
                        }
                        let o = compare_cells(&a[col], &b[col]);
                        if desc { o.reverse() } else { o }
                    })
                });
                // 行がどこへ動いたか分かりにくいので、カーソルはその列の見出しに置く
                (0, col)
            }
            TableOp::DeleteRow => {
                if row == 0 {
                    (0, col) // 見出し行は消さない
                } else {
                    self.rows.remove(row);
                    if self.rows.len() == 1 {
                        let r = self.empty_row();
                        self.rows.push(r); // データ行を 1 行は残す
                    }
                    (row.min(self.rows.len() - 1), col)
                }
            }
            TableOp::DeleteCol => {
                if self.aligns.len() <= 1 {
                    return None; // 最後の 1 列は消さない
                }
                self.rows.iter_mut().for_each(|r| {
                    r.remove(col);
                });
                self.aligns.remove(col);
                (row, col.saturating_sub(1))
            }
            TableOp::Align(a) => {
                self.aligns[col] = a;
                (row, col)
            }
            TableOp::Format => (row, col),
        };
        Some(cell)
    }

    /// 行の数（見出しを含む）と列の数
    pub fn size(&self) -> (usize, usize) {
        (self.rows.len(), self.cols())
    }
}

/// 表の下へ抜けるときの書き換え（`range` を `text` にし、カーソルを `caret` に置く。どれも本文の中の位置）
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Exit {
    pub range: Range<usize>,
    pub text: String,
    pub caret: usize,
}

/// 表を終えて、表の後ろの新しい行へ移る。表との間に空行を 1 行はさむ（表のすぐ下の行は、表の行とみなされることがあるため）。
/// 空行がすでにあれば、足りない分だけ足す。`table` は本文 `body` の中の表の範囲、`rewritten` は表を書き直すときの文字
pub fn exit_below(body: &str, table: Range<usize>, rewritten: Option<&str>) -> Exit {
    // 表のすぐ下の行と、その下の行の終わり（空行のときだけ）
    let blank_after = |end: usize| {
        let line = body[end..].strip_prefix('\n')?;
        let len = line.find('\n').unwrap_or(line.len());
        line[..len].trim().is_empty().then_some(end + 1 + len)
    };
    let (at, insert) = match blank_after(table.end) {
        // 空行が 2 つ: 2 つ目の頭へ
        Some(first) if blank_after(first).is_some() => (first + 1, ""),
        // 空行が 1 つ: その後ろに行を足す
        Some(first) => (first, "\n"),
        // 空行が無い（文末・すぐ下に文）: 空行と、新しい行を足す
        None => (table.end, "\n\n"),
    };
    match rewritten {
        Some(new) if new != &body[table.clone()] => {
            let text = format!("{new}{}{insert}", &body[table.end..at]);
            let caret = table.start + text.len();
            Exit {
                range: table.start..at,
                text,
                caret,
            }
        }
        _ => Exit {
            range: at..at,
            text: insert.to_owned(),
            caret: at + insert.len(),
        },
    }
}

/// セルの編集で、次に編集するセルへの移り方
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CellMove {
    /// Tab
    Next,
    /// Shift+Tab
    Prev,
    /// Enter
    Down,
}

/// 次に編集するセル（行, 列, 行を足すか）。移る先が無ければ None（Electron 版の nextTarget と同じ）
pub fn next_target(
    rows: usize,
    cols: usize,
    row: usize,
    col: usize,
    mv: CellMove,
) -> Option<(usize, usize, bool)> {
    match mv {
        CellMove::Next if col + 1 < cols => Some((row, col + 1, false)),
        // 最後のセルで Tab は行を足す（記号の表示と同じ）
        CellMove::Next if row + 1 < rows => Some((row + 1, 0, false)),
        CellMove::Next => Some((rows, 0, true)),
        CellMove::Prev if col > 0 => Some((row, col - 1, false)),
        CellMove::Prev if row > 0 => Some((row - 1, cols - 1, false)),
        CellMove::Prev => None,
        CellMove::Down if row + 1 < rows => Some((row + 1, col, false)),
        CellMove::Down => None,
    }
}

/// セルの文字を、編集の入力欄に出す形にする（\| は |、<br> は改行の代わりに空白にはせず、そのまま）
pub fn edit_text(cell: &str) -> String {
    cell.replace("\\|", "|")
}

/// `/表` の大きさの選択の上限（列・データ行。Electron 版と同じ）
pub const PICK_MAX: usize = 8;

/// 空の表（`cols` 列 × `rows` 行のデータ行）。カーソルは見出しの最初のセル
pub fn empty_table(cols: usize, rows: usize) -> Formatted {
    let blank = || vec![String::new(); cols.max(1)];
    table_text(
        std::iter::once(blank())
            .chain((0..rows.max(1)).map(|_| blank()))
            .collect(),
        false,
    )
}

/// 並べ替えで比べるセルの文字（太字・コードなどの記号は除く）
fn sort_text(s: &str) -> String {
    s.replace("[[", "")
        .replace("]]", "")
        .replace(['*', '_', '`', '~'], "")
        .trim()
        .to_owned()
}

/// 数として読めるセル（1,200・-5・1.5・80% など）の値
fn cell_number(s: &str) -> Option<f64> {
    let t: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    let t = t.strip_suffix('%').unwrap_or(&t);
    let body = t.strip_prefix(['-', '+']).unwrap_or(t);
    let ok = !body.is_empty()
        && body
            .chars()
            .all(|c| c.is_ascii_digit() || c == ',' || c == '.')
        && body.chars().filter(|c| *c == '.').count() <= 1
        && body.ends_with(|c: char| c.is_ascii_digit());
    ok.then(|| t.replace(',', "").parse().ok()).flatten()
}

/// 2 つのセルを比べる。どちらも数なら数として、そうでなければ日本語の読み順（数は数として）で
pub fn compare_cells(a: &str, b: &str) -> Ordering {
    let (x, y) = (sort_text(a), sort_text(b));
    match (cell_number(&x), cell_number(&y)) {
        (Some(nx), Some(ny)) => nx.partial_cmp(&ny).unwrap_or(Ordering::Equal),
        _ => jade_core::collate::compare(&x, &y),
    }
}

/// 「| 項目 | 値 |」とだけ書いた行で Enter を押したときの、表の文字（見出しと空の行）。表にしない行なら None
pub fn header_enter(line: &str) -> Option<Formatted> {
    let t = line.trim_end();
    if !(t.trim_start().starts_with('|') && t.ends_with('|') && t.len() > 1) {
        return None;
    }
    let cells = cells_of(line);
    if crate::table::is_separator(line) || cells.iter().all(|c| c.is_empty()) {
        return None;
    }
    let n = cells.len();
    let table = Table {
        lines: 0..1,
        rows: vec![cells, vec![String::new(); n]],
        aligns: Vec::new(),
        row: 1,
        col: 0,
    };
    Some(table.format(1, 0))
}

/// セルの文字を Markdown の表に入れられる形にする（改行は <br>、| は \|）
fn cell_text(s: &str) -> String {
    let s = s.trim().replace("\r\n", "<br>").replace('\n', "<br>");
    let mut out = String::new();
    let mut prev = ' ';
    for c in s.chars() {
        if c == '|' && prev != '\\' {
            out.push('\\');
        }
        out.push(c);
        prev = c;
    }
    out
}

/// タブ区切り・カンマ区切りの文字を、セルの一覧にする（" で囲んだセルの中の改行・区切り・"" も扱う。Excel と同じ）
pub fn parse_delimited(text: &str, sep: char) -> Vec<Vec<String>> {
    let s = text.replace("\r\n", "\n").replace('\r', "\n");
    let s = s.strip_suffix('\n').unwrap_or(&s);
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut cell = String::new();
    let mut quoted = false;
    let mut chars = s.chars().peekable();
    while let Some(ch) = chars.next() {
        if quoted {
            if ch != '"' {
                cell.push(ch);
            } else if chars.peek() == Some(&'"') {
                cell.push('"');
                chars.next();
            } else {
                quoted = false;
            }
        } else if ch == '"' && cell.is_empty() {
            quoted = true;
        } else if ch == sep {
            row.push(std::mem::take(&mut cell));
        } else if ch == '\n' {
            row.push(std::mem::take(&mut cell));
            rows.push(std::mem::take(&mut row));
        } else {
            cell.push(ch);
        }
    }
    row.push(cell);
    rows.push(row);
    rows.into_iter()
        .map(|r| r.iter().map(|c| cell_text(c)).collect())
        .collect()
}

/// 表の形か（2 行以上あり、どの行も同じ数（2 つ以上）のセルに分かれる）
pub fn is_grid(rows: &[Vec<String>]) -> bool {
    rows.len() >= 2 && rows[0].len() >= 2 && rows.iter().all(|r| r.len() == rows[0].len())
}

/// セルの一覧から表の文字を作る（1 行目が見出し。データ行が無ければ空の行を 1 行足す）。
/// カーソルは `caret_at_end` なら表の末尾、そうでなければ見出しの最初のセル
pub fn table_text(mut rows: Vec<Vec<String>>, caret_at_end: bool) -> Formatted {
    if rows.len() < 2 {
        let n = rows.first().map_or(1, Vec::len);
        rows.push(vec![String::new(); n]);
    }
    let t = Table {
        lines: 0..0,
        rows,
        aligns: Vec::new(),
        row: 0,
        col: 0,
    };
    let mut f = t.format(0, 0);
    if caret_at_end {
        f.caret = f.text.len();
    } else {
        f.caret -= t.rows[0][0].len();
    }
    f
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::layout_with;

    /// 本文の `|` の位置（`^` で示す）にカーソルを置いたときの表
    fn at(src: &str) -> (Vec<DocLine>, Table) {
        let caret = src.find('^').unwrap();
        let text = src.replacen('^', "", 1);
        let lines = layout_with(&text, false);
        let line_ix = text[..caret].matches('\n').count();
        let col = caret - text[..caret].rfind('\n').map_or(0, |i| i + 1);
        let t = table_at(&lines, line_ix, col).unwrap();
        (lines, t)
    }

    const T: &str = "| 名前 | 値 |\n| --- | ---: |\n| a | 1 |\n| b^ | 22 |";

    #[test]
    fn データの行の無い表の区切りの行から行を足す・消す() {
        // 見出しと区切りの行だけの表。区切りの行のカーソルで、行の操作をしても落ちない
        let (_, t) = at("| a | b |\n| --- | -^-- |");
        let f = t.clone().apply(TableOp::RowBelow).unwrap();
        assert_eq!(f.text, "| a   | b   |\n| --- | --- |\n|     |     |");
        // 見出しの行とみなすので、消さない（表はそのまま）
        let f = t.apply(TableOp::DeleteRow).unwrap();
        assert_eq!(f.text, "| a   | b   |\n| --- | --- |");
    }

    // レビュー 2 の疑い 3: `\\|` は、エスケープした \ の後ろの区切りの | （split_cells と同じ数え方）
    #[test]
    fn エスケープした_バックスラッシュの後ろの区切りを数える() {
        let (_, t) = at(r"| x | y |
| --- | --- |
| a\\| b^ |");
        assert_eq!(t.rows[1], vec![r"a\\", "b"]);
        assert_eq!((t.row, t.col), (1, 1));
    }
    #[test]
    fn reads_table_and_cell() {
        let (_, t) = at(T);
        assert_eq!(t.lines, 0..4);
        assert_eq!(
            t.rows,
            vec![vec!["名前", "値"], vec!["a", "1"], vec!["b", "22"]]
        );
        assert_eq!(t.aligns, vec![Align::None, Align::Right]);
        assert_eq!((t.row, t.col), (2, 0));
        assert!(table_at(&layout_with("本文", false), 0, 0).is_none());
    }

    #[test]
    fn formats_with_widths() {
        let (_, t) = at(T);
        let f = t.format(1, 1);
        assert_eq!(
            f.text,
            "| 名前 | 値  |\n| ---- | --: |\n| a    | 1   |\n| b    | 22  |"
        );
        // カーソルは 2 行目のデータ行の 2 列目（「1」）の末尾
        assert_eq!(
            &f.text[..f.caret],
            "| 名前 | 値  |\n| ---- | --: |\n| a    | 1"
        );
    }

    #[test]
    fn tab_and_enter_move_and_add_rows() {
        let (_, t) = at(T);
        let f = t.clone().next_cell();
        assert!(f.text[..f.caret].ends_with("| b    | 22"));
        // 最後のセルで Tab: 行を足す
        let mut last = t.clone();
        last.col = 1;
        let f = last.next_cell();
        assert_eq!(f.text.lines().count(), 5);
        // Enter: 下の行の同じ列へ
        let mut upper = t.clone();
        (upper.row, upper.col) = (1, 1);
        assert!(!upper.at_last_row() && t.at_last_row());
        let f = upper.next_row();
        assert_eq!(f.text.lines().count(), 4);
        assert!(f.text[..f.caret].ends_with("| b    | 22"));
        // Shift+Tab: 前の行の最後のセル
        let f = t.prev_cell();
        assert!(f.text[..f.caret].ends_with("| a    | 1"));
    }

    /// `^` にカーソルを置いて、列の外の文字で列を足した表
    fn outside(src: &str) -> Option<Table> {
        let caret = src.find('^').unwrap();
        let text = src.replacen('^', "", 1);
        let line_ix = text[..caret].matches('\n').count();
        let col = caret - text[..caret].rfind('\n').map_or(0, |i| i + 1);
        table_with_outside_cell(&layout_with(&text, false), line_ix, col)
    }

    #[test]
    fn 見出しの列の外に打った文字で_列を足す() {
        let src = "前\n\n| 名前 | 値 |備考^\n| --- | ---: |\n| a | 1 |\n| b | 22 |\n\n後ろ";
        let t = outside(src).unwrap();
        assert_eq!(t.lines, 2..6);
        // Tab: 列を足し、また列の外へ
        let f = t.clone().caret_outside_header();
        assert_eq!(
            f.text,
            "| 名前 | 値  | 備考 |\n| ---- | --: | ---- |\n| a    | 1   |      |\n| b    | 22  |      |"
        );
        assert_eq!(&f.text[..f.caret], "| 名前 | 値  | 備考 |");
        // 続けて打って Tab を押せば、もう 1 列足す
        let mut again = f.text.clone();
        again.insert_str(f.caret, "日付^");
        let f = outside(&again).unwrap().caret_outside_header();
        assert_eq!(&f.text[..f.caret], "| 名前 | 値  | 備考 | 日付 |");
        // Enter: 列を足し、2 行目の最初のセルへ
        let f = t.next_row();
        assert_eq!(f.text.lines().count(), 4);
        assert!(f.text[..f.caret].ends_with("| ---- |\n| a"));
    }

    #[test]
    fn 列を足した後の列の外で_何も打たずに押せば_2_行目へ移る() {
        let (_, t) = at("| a | b |^\n| --- | --- |\n| 1 | 2 |");
        for f in [t.clone().next_cell(), t.next_row()] {
            assert_eq!(f.text.lines().count(), 3);
            assert!(f.text[..f.caret].ends_with("\n| 1"), "{f:?}");
        }
    }

    #[test]
    fn 見出しの最後のセルの_tab_は列の外へ出る() {
        let (_, t) = at("| a | b^ |\n| --- | --- |\n| 1 | 2 |");
        let f = t.next_cell();
        assert_eq!(&f.text[..f.caret], "| a   | b   |");
        assert_eq!(f.text.lines().count(), 3);
        // 列の外からの Shift+Tab は、最後のセルへ戻る
        let (_, t) = at("| a | b |^\n| --- | --- |\n| 1 | 2 |");
        let f = t.prev_cell();
        assert_eq!(&f.text[..f.caret], "| a   | b");
        // 途中の列・データの行の最後のセルは、今までどおり次のセルへ
        let (_, t) = at("| a^ | b |\n| --- | --- |\n| 1 | 2 |");
        let f = t.next_cell();
        assert_eq!(&f.text[..f.caret], "| a   | b");
    }

    #[test]
    fn 表の下の空の行から_最後のセルへ戻る() {
        let back = |src: &str| {
            let caret = src.find('^').unwrap();
            let text = src.replacen('^', "", 1);
            let lines = layout_with(&text, false);
            let line_ix = text[..caret].matches('\n').count();
            last_cell_above(&lines, line_ix)
                .map(|(l, c, at)| (l, c, lines[l].text[..at].to_owned()))
        };
        let t = "| a | b |\n| --- | --- |\n| 1 | 22 |";
        let cell = Some((2, 1, "| 1 | 22".to_owned()));
        assert_eq!(back(&format!("{t}\n\n^")), cell);
        assert_eq!(back(&format!("{t}\n^")), cell);
        assert_eq!(back(&format!("{t}\n\n^\n後ろ")), cell);
        // 最後のセルが空・データの行が無い表
        assert_eq!(
            back("| a | b |\n| --- | --- |\n| 1 |     |\n\n^"),
            Some((2, 1, "| 1 | ".to_owned()))
        );
        assert_eq!(
            back("| a | b |\n| --- | --- |\n\n^"),
            Some((0, 1, "| a | b".to_owned()))
        );
        // 離れた行・字のある行・字下げのある行・表の無い所では戻らない
        for src in [
            format!("{t}\n\n\n^"),
            format!("{t}\n\n後ろ^"),
            format!("{t}\n\n  ^"),
            "本文\n\n^".to_owned(),
            "^".to_owned(),
        ] {
            assert_eq!(back(&src), None, "{src}");
        }
    }

    // レビュー（2026-12-27）: 全角の空白だけのセルで、字の途中の位置を返し、次のキーで落ちた
    #[test]
    fn 表の下から戻る位置は_字の境目で_見出しの列の中に収まる() {
        let lines = layout_with("| a | b |\n| --- | --- |\n| 1 |\u{3000}|\n\n", false);
        let (l, c, at) = last_cell_above(&lines, 4).unwrap();
        assert!(lines[l].text.is_char_boundary(at), "{at}");
        assert_eq!((l, c), (2, 1));
        assert_eq!(table_at(&lines, l, at).unwrap().col, 1);
        assert_eq!(outside_of("|名前|値| "), Some("|名前|値|".len()));
        assert_eq!(outside_of("a | b |"), Some(7));
        assert_eq!(outside_of("a | b"), None);
        assert_eq!(outside_of(r"| a | b\|"), None);
        // 見出しより多いセルは描かないので、見出しの最後の列へ
        let lines = layout_with("| a | b |\n| --- | --- |\n| 1 | 2 | 3 |\n\n", false);
        assert_eq!(last_cell_above(&lines, 4), Some((2, 1, "| 1 | 2".len())));
    }

    #[test]
    fn 列の外に打っている間も_表の行として描き_秘密のセルを伏せる() {
        let text = "| 項目 | 値 |備考\n|---|---|\n| password | himitsu |\n| - | - |\n\n後ろ";
        let lines = layout_with(text, false);
        assert!(lines[0].table.is_none());
        let end = lines[0].text.len();
        let shown = lines_with_loose_tables(&lines, (0, end)).unwrap();
        let rows: Vec<bool> = shown.iter().map(|l| l.table.is_some()).collect();
        assert_eq!(rows, [true, true, true, true, false, false]);
        assert!(shown[0].table.as_ref().unwrap().header);
        assert!(shown[1].table.as_ref().unwrap().separator);
        assert_eq!(shown[2].table.as_ref().unwrap().secret, [false, true]);
        // 「-」の行は、区切りの行ではなくデータの行
        assert!(!shown[3].table.as_ref().unwrap().separator);
        // カーソルが列の外に無くても、秘密のセルのある表は伏せる
        for caret in [(0, 2), (2, 3), (5, 0)] {
            let shown = lines_with_loose_tables(&lines, caret).unwrap();
            let t = shown[2].table.as_ref().unwrap();
            assert!(t.loose && t.secret == [false, true], "{caret:?}");
        }
        // 見出しのセルのほうが少ない表も伏せる
        let few = layout_with("| パスワード |\n|---|---|\n| himitsu | 1 |", false);
        let shown = lines_with_loose_tables(&few, (0, 0)).unwrap();
        assert!(shown[2].table.as_ref().unwrap().secret[0]);
        // 秘密のセルの無い作りかけの表は、列の外に打っている間だけ
        let plain = layout_with("| a | b |c\n|---|---|\n| 1 | 2 |", false);
        assert!(lines_with_loose_tables(&plain, (0, 2)).is_none());
        assert!(lines_with_loose_tables(&plain, (0, 10)).is_some());
        // ふつうの表・コードの中は、何も付けない
        for text in [
            "| a | パスワード |\n|---|---|\n| 1 | himitsu |",
            "```\n| a | パスワード | c\n|---|---|\n| 1 | himitsu |\n```",
        ] {
            assert!(lines_with_loose_tables(&layout_with(text, false), (0, 0)).is_none());
        }
    }

    // レビュー（2026-12-27）: 列の外に打つと、「-」の行を区切りの行とする別の表が見つかり、列を足せなかった
    #[test]
    fn データに_ハイフンだけの行があっても_列を足す() {
        for body in [
            "| - | - |\n| 1 | 2 |",
            "| 1 | 2 |\n| - | - |\n| 3 | 4 |",
            "| 1 | 2 |\n| 3 | 4 |\n| - | - |\n| 5 | 6 |",
        ] {
            let n = body.lines().count();
            let t = outside(&format!("| a | b |c^\n| --- | --- |\n{body}")).expect(body);
            assert_eq!(t.lines, 0..n + 2, "{body}");
            assert_eq!(t.rows.len(), n + 1, "{body}");
        }
    }

    #[test]
    fn 空の一番下の行だけを消す() {
        let (_, mut t) = at("| a | b |\n| --- | --- |\n| 1 | 2 |\n|  |  |\n| ^ |  |");
        assert!(t.at_last_row() && t.drop_empty_last_row());
        // 空の行が続いていても、消すのは一番下の 1 行だけ
        assert_eq!(t.rows, vec![vec!["a", "b"], vec!["1", "2"], vec!["", ""]]);
        // 文字のある行と、1 行だけのデータの行は消さない
        let (_, mut t) = at("| a | b |\n| --- | --- |\n| 1 | 2 |\n|  | 3^ |");
        assert!(!t.drop_empty_last_row());
        let (_, mut t) = at("| a | b |\n| --- | --- |\n| ^ |  |");
        assert!(!t.drop_empty_last_row());
    }

    #[test]
    fn 表の下へ抜けるとき_足りない空行だけを足す() {
        let run = |after: &str, new: Option<&str>| {
            let body = format!("前\n表{after}");
            let e = exit_below(&body, 4..7, new);
            let mut out = body.clone();
            out.replace_range(e.range, &e.text);
            out.insert(e.caret, '^');
            out
        };
        for (new, t) in [
            (None, "表"),
            (Some("表"), "表"),
            (Some("新しい表"), "新しい表"),
        ] {
            assert_eq!(run("", new), format!("前\n{t}\n\n^"));
            assert_eq!(run("\n", new), format!("前\n{t}\n\n^"));
            assert_eq!(run("\n後", new), format!("前\n{t}\n\n^\n後"));
            assert_eq!(run("\n\n後", new), format!("前\n{t}\n\n^\n後"));
            assert_eq!(run("\n\n\n後", new), format!("前\n{t}\n\n^\n後"));
        }
    }

    #[test]
    fn 列の外に文字が無い所では_列を足さない() {
        for src in [
            // もとからの表・表の中のセル
            "| a | b |^\n| --- | --- |",
            "| a^ | b | c\n| --- | --- |",
            // データの行（見出しの行だけで足す）
            "| a | b |\n| --- | --- |\n| 1 | 2 | 3^",
            // 下が区切りの行でない・コードの中・箇条書き
            "| a | b | c^\n| 1 | 2 |",
            "```\n| a | b | c^\n| --- | --- |\n```",
            "- a | b | c^\n| --- | --- |",
        ] {
            assert!(outside(src).is_none(), "{src}");
        }
        // データの行が無い表でも足せる。Enter は空の行を作って移る
        let t = outside("| a | b | c^\n| --- | --- |").unwrap();
        let f = t.next_row();
        assert_eq!(f.text.lines().nth(2), Some("|     |     |     |"));
    }

    #[test]
    fn rows_and_columns() {
        let (_, t) = at(T);
        let f = t.clone().apply(TableOp::ColRight).unwrap();
        assert!(f.text.starts_with("| 名前 |     | 値  |"));
        let f = t.clone().apply(TableOp::RowAbove).unwrap();
        assert_eq!(f.text.lines().nth(3), Some("|      |     |"));
        let f = t.clone().apply(TableOp::DeleteRow).unwrap();
        assert_eq!(f.text.lines().count(), 3);
        let f = t.clone().apply(TableOp::ColMoveRight).unwrap();
        assert!(f.text.starts_with("| 値  | 名前 |"));
        assert!(f.text.lines().nth(1).unwrap().starts_with("| --: |"));
        assert!(t.clone().move_row(false).is_some());
        assert!(t.clone().move_row(true).is_none()); // 最後の行は下へ動かない
        let f = t.apply(TableOp::Align(Align::Center)).unwrap();
        assert!(f.text.lines().nth(1).unwrap().starts_with("| :--: |"));
    }

    #[test]
    fn sorts_numbers_and_text() {
        let (_, mut t) = at("| n |\n| - |\n| 1,200 |\n|  |\n| 10 |\n| 9^ |");
        t.col = 0;
        let f = t.clone().apply(TableOp::SortAsc).unwrap();
        let col: Vec<&str> = f
            .text
            .lines()
            .skip(2)
            .map(|l| l.trim_matches(['|', ' ']))
            .collect();
        assert_eq!(col, ["9", "10", "1,200", ""]); // 空のセルは最後
        let f = t.apply(TableOp::SortDesc).unwrap();
        let col: Vec<&str> = f
            .text
            .lines()
            .skip(2)
            .map(|l| l.trim_matches(['|', ' ']))
            .collect();
        assert_eq!(col, ["1,200", "10", "9", ""]);
        assert_eq!(compare_cells("server2", "server10"), Ordering::Less);
    }

    #[test]
    fn header_line_becomes_table() {
        let f = header_enter("| 名前 | 値 | 備考 |").unwrap();
        assert_eq!(
            f.text,
            "| 名前 | 値  | 備考 |\n| ---- | --- | ---- |\n|      |     |      |"
        );
        assert_eq!(&f.text[f.caret..f.caret + 1], " "); // 空の行の最初のセル
        assert!(header_enter("本文").is_none());
        assert!(header_enter("| --- |").is_none());
    }

    #[test]
    fn cell_editing_helpers() {
        use CellMove::*;
        // 3 行（見出しを含む）× 2 列
        assert_eq!(next_target(3, 2, 0, 0, Next), Some((0, 1, false)));
        assert_eq!(next_target(3, 2, 0, 1, Next), Some((1, 0, false)));
        assert_eq!(next_target(3, 2, 2, 1, Next), Some((3, 0, true))); // 最後のセルは行を足す
        assert_eq!(next_target(3, 2, 1, 0, Prev), Some((0, 1, false)));
        assert_eq!(next_target(3, 2, 0, 0, Prev), None);
        assert_eq!(next_target(3, 2, 1, 1, Down), Some((2, 1, false)));
        assert_eq!(next_target(3, 2, 2, 1, Down), None);
        // セルの値は | を \| にして書く。編集の入力欄には | で出す
        let (_, mut t) = at(T);
        t.set_cell(1, 1, "x|y");
        assert_eq!(t.rows[1][1], "x\\|y");
        assert_eq!(edit_text(&t.rows[1][1]), "x|y");
        // 列を足す操作の後に編集するセル
        t.col = 0;
        assert_eq!(t.apply_cell(TableOp::ColRight), Some((2, 1)));
        // 空の表（/表）
        let f = empty_table(3, 2);
        assert_eq!(f.text.lines().count(), 4);
        assert_eq!(f.caret, 2); // 見出しの最初のセル
    }

    #[test]
    fn delimited_text() {
        let rows = parse_delimited("a\tb\n\"x\ny\"\t\"q\"\"\"\n", '\t');
        assert_eq!(rows, vec![vec!["a", "b"], vec!["x<br>y", "q\""]]);
        assert!(is_grid(&rows));
        assert!(!is_grid(&parse_delimited("a,b\nc", ',')));
        assert_eq!(parse_delimited("a|b,c", ','), vec![vec!["a\\|b", "c"]]);
        let f = table_text(rows, true);
        assert_eq!(f.caret, f.text.len());
    }

    // 性質（Electron 版の test/renderer/properties.js の「表の整形」。docs/parity-random.md）
    #[test]
    fn 表の整形は_セルの文字を変えず_もう一度整えても変わらない() {
        // セルの文字: | と \ は使わない（区切りとエスケープになる）。前後の空白は整形で外れるので付けない
        const UNITS: &[&str] = &[
            "a", "b", "c", "X", "Y", "Z", "0", "1", " ", "あ", "い", "漢", "字", "*", "_", "-",
            ":", ".",
        ];
        jade_core::seeded::for_each_seed(0, 300, |r| {
            let cols = 1 + r.below(4);
            let cell = |r: &mut jade_core::seeded::Rng| {
                (0..r.below(6))
                    .map(|_| *r.pick(UNITS))
                    .collect::<String>()
                    .trim()
                    .to_owned()
            };
            let mut head: Vec<String> = (0..cols).map(|_| cell(r)).collect();
            // 見出しが空のセルだけだと表にならないことがあるので、1 列目には必ず文字を入れる
            if head[0].is_empty() {
                head[0] = "h".into();
            }
            let n = 1 + r.below(4);
            let body: Vec<Vec<String>> = (0..n)
                .map(|_| (0..cols).map(|_| cell(r)).collect())
                .collect();
            let aligns: Vec<&str> = (0..cols)
                .map(|_| *r.pick(&["-", ":-", "-:", ":-:"]))
                .collect();
            let line = |cells: &[String]| format!("|{}|", cells.join("|"));
            let doc = [line(&head), format!("|{}|", aligns.join("|"))]
                .into_iter()
                .chain(body.iter().map(|b| line(b)))
                .collect::<Vec<_>>()
                .join("\n");
            // 作る入力は、どれも表になるはずのもの。表と見なされなければ、それ自体を失敗にする
            let read = |text: &str| table_at(&layout_with(text, false), 0, 1);
            let before = read(&doc).ok_or(format!("表と見なされない: {doc:?}"))?;
            let once = before
                .clone()
                .apply(TableOp::Format)
                .ok_or("整えられない")?
                .text;
            let after = read(&once).ok_or(format!("整えた後が表と見なされない: {once:?}"))?;
            let twice = after
                .clone()
                .apply(TableOp::Format)
                .ok_or("もう一度整えられない")?
                .text;
            if after.rows != before.rows {
                return Err(format!("セルの文字が変わった\n前: {doc:?}\n後: {once:?}"));
            }
            (twice == once).then_some(()).ok_or(format!(
                "もう一度整えると変わる\n1 回: {once:?}\n2 回: {twice:?}"
            ))
        });
    }
}
