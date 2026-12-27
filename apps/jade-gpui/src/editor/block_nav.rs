//! ↑↓ で、表・図・式・HTML ブロックの中へ入る行の決め方（Electron 版の blocknav.js）。
//! これらは何行かを 1 つの部品に置き換えて見せるので、ふつうの上下移動では中へ入れない。
//! ブロックの外から隣の行がブロックの行なら、その行（↓ は最初、↑ は最後）の行頭へカーソルを置く。
//! 置くと、ブロックは記号の表示になって編集できる。

use std::ops::Range;

use crate::doc::{DocLine, RichBlock};

/// 行 `ix` を含むブロックの行の範囲（図・式・HTML ブロック、または表）。ブロックでなければ None
fn block_range(lines: &[DocLine], rich: &[RichBlock], ix: usize) -> Option<Range<usize>> {
    if let Some(b) = rich.iter().find(|b| b.lines.contains(&ix)) {
        return Some(b.lines.clone());
    }
    table_range(lines, ix)
}

/// 行 `ix` を含む表の行の範囲。表の行でなければ None
pub fn table_range(lines: &[DocLine], ix: usize) -> Option<Range<usize>> {
    lines.get(ix)?.table.as_ref()?;
    let is_table = |i: usize| lines.get(i).is_some_and(|l| l.table.is_some());
    let start = (0..ix)
        .rev()
        .take_while(|&i| is_table(i))
        .last()
        .unwrap_or(ix);
    let end = (ix + 1..lines.len())
        .find(|&i| !is_table(i))
        .unwrap_or(lines.len());
    Some(start..end)
}

/// 行 `ix` を記号の表示にするか。`shown` は、カーソルがあって記号を見せる行か。
/// 表の行は、表のどれかの行が `shown` なら表全体を記号にする（Electron 版と同じ。1 行だけ記号にすると、
/// 枠の付いた表の下に記号の行がはみ出して見える）
pub fn revealed(lines: &[DocLine], ix: usize, shown: impl Fn(usize) -> bool) -> bool {
    // 作りかけの表は、罫線付きの表にできないので、いつも記号のまま
    if lines[ix].table.as_ref().is_some_and(|t| t.loose) {
        return true;
    }
    match table_range(lines, ix) {
        Some(r) => r.into_iter().any(shown),
        None => shown(ix),
    }
}

/// 行 `line` から ↓（`down`）か ↑ で動くとき、ブロックの外から隣のブロックの行へ入るなら、その行の番号。
/// 同じブロックの中の移動・ブロックでない行への移動は None（ふつうの上下移動に任せる）
pub fn entry_line(lines: &[DocLine], rich: &[RichBlock], line: usize, down: bool) -> Option<usize> {
    let next = if down { line + 1 } else { line.checked_sub(1)? };
    if next >= lines.len() {
        return None;
    }
    let block = block_range(lines, rich, next)?;
    (!block.contains(&line)).then_some(next)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::{layout, rich_blocks};

    /// 本文の行から、`from` 行で ↓（`down`）・↑ を押したときの行き先
    fn go(body: &str, from: usize, down: bool) -> Option<usize> {
        let lines = layout(body);
        let rich = rich_blocks(&lines);
        entry_line(&lines, &rich, from, down)
    }

    // blocknav.js のテスト「表・数式のブロックを飛び越えずに、最初（↓）・最後（↑）の行へ入る」
    #[test]
    fn 表と数式へ最初と最後の行から入る() {
        // 行: 0 上 / 1 空 / ブロック / 空 / 下
        for (block, n) in [
            ("| a | b |\n| --- | --- |\n| 1 | 2 |", 3),
            ("$$\na+b\n$$", 3),
        ] {
            let body = format!("上\n\n{block}\n\n下");
            assert_eq!(go(&body, 1, true), Some(2), "{block}");
            assert_eq!(go(&body, 2 + n, false), Some(2 + n - 1), "{block}");
        }
    }

    #[test]
    fn 図とhtmlブロックにも入る() {
        assert_eq!(
            go("上\n```mermaid\ngraph TD\n  A --> B\n```\n下", 0, true),
            Some(1)
        );
        assert_eq!(
            go("上\n```mermaid\ngraph TD\n  A --> B\n```\n下", 5, false),
            Some(4)
        );
        let html = "上\n\n<div>\nx\n</div>\n\n下";
        assert_eq!(go(html, 1, true), Some(2));
        assert_eq!(go(html, 5, false), Some(4));
    }

    #[test]
    fn ブロックの中の移動と外への移動はふつうのまま() {
        let body = "上\n\n| a | b |\n| --- | --- |\n| 1 | 2 |\n\n下";
        // 表の中の行どうし・表から外へ
        assert_eq!(go(body, 2, true), None);
        assert_eq!(go(body, 4, false), None);
        assert_eq!(go(body, 2, false), None);
        assert_eq!(go(body, 4, true), None);
        // ブロックでない行どうし
        assert_eq!(go(body, 0, true), None);
        assert_eq!(go("a\nb", 1, true), None);
        // 文書の端
        assert_eq!(go("```mermaid\nx\n```", 0, false), None);
        assert_eq!(go("```mermaid\nx\n```", 2, true), None);
    }

    #[test]
    fn 続けて並ぶ別のブロックには中の行からでも入る() {
        // 図の閉じの行から、すぐ下の表の最初の行へ
        let body = "```mermaid\nx\n```\n| a |\n| --- |\n| 1 |";
        assert_eq!(go(body, 2, true), Some(3));
        assert_eq!(go(body, 3, false), Some(2));
    }

    /// 本文の行のうち、カーソルが `caret` 行にあるとき記号の表示になる行
    fn revealed_lines(body: &str, caret: usize) -> Vec<usize> {
        let lines = layout(body);
        (0..lines.len())
            .filter(|&i| revealed(&lines, i, |l| l == caret))
            .collect()
    }

    // Electron 版は、カーソルが表のどの行にあっても表全体を記号の表示にする（table.js の touches）
    #[test]
    fn カーソルが表にあれば表の全行を記号で出す() {
        let body = "上\n\n| a | b |\n| --- | --- |\n| 1 | 2 |\n\n下";
        assert_eq!(revealed_lines(body, 4), vec![2, 3, 4]);
        assert_eq!(revealed_lines(body, 2), vec![2, 3, 4]);
        // 表の外ならその行だけ
        assert_eq!(revealed_lines(body, 0), vec![0]);
        assert_eq!(revealed_lines(body, 6), vec![6]);
    }

    #[test]
    fn 画像にならないコードの囲みと字下げした式には入らない() {
        assert_eq!(go("上\n```sql\nx\n```\n下", 0, true), None);
        assert_eq!(go("上\n  $$\n  a\n  $$\n下", 0, true), None);
    }
}
