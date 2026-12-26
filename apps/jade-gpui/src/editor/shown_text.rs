//! 見た目どおりの文字（Electron 版の plaintext.js の shownText）。ヘルプからコピーするときに、
//! Markdown の記号（見出しの #・強調・インラインコードの `・引用の >・リンクの [ ](URL)）を除いた文字にする（help.js 30 行）。
//! コードブロックの ``` の行と表の区切りの行は改行ごと消し、表の行はセルのタブ区切りにする。
//! リストの記号（- や 1.、チェックボックス）と URL の無い括弧（[[メモ名]]）は残す

use std::ops::Range;

use crate::doc::{DocLine, LineKind};

/// 置き換え 1 つ（`range` を `insert` に）
struct Cut {
    range: Range<usize>,
    insert: String,
}

/// 本文 `text`（行は `lines`）の `[from, to)` を、見た目どおりの文字にする
pub fn shown_text(lines: &[DocLine], text: &str, sel: Range<usize>) -> String {
    let mut cuts: Vec<Cut> = Vec::new();
    let mut cut = |range: Range<usize>, insert: String| {
        if range.start < range.end {
            cuts.push(Cut { range, insert });
        }
    };
    for line in lines {
        let end = text[line.start..]
            .find('\n')
            .map_or(text.len(), |i| line.start + i);
        if end < sel.start || line.start >= sel.end {
            continue;
        }
        // 行を改行ごと消す（コードブロックの ``` の行・表の区切りの行）
        let whole = line.start..(end + 1).min(text.len());
        if line.kind == LineKind::Fence {
            cut(whole, String::new());
            continue;
        }
        if let Some(row) = &line.table {
            if row.separator {
                cut(whole, String::new());
                continue;
            }
            // 行をまるごと選んでいれば、セルのタブ区切りにする（途中で切れるなら、中の記号だけを除く）
            if sel.start <= line.start && end <= sel.end {
                let raw = &text[line.start..end];
                let cells: Vec<String> = crate::table::split_cells(raw)
                    .into_iter()
                    .map(|r| {
                        let a = line.start + r.start;
                        shown_text(lines, text, a..line.start + r.end)
                            .trim()
                            .to_owned()
                    })
                    .collect();
                cut(line.start..end, cells.join("\t"));
                continue;
            }
        }
        // 見出しの # と空白（行の文字の外にある分）
        cut(line.start..line.src, String::new());
        // 画面で隠す記号（置き換えが空・細い空白のものだけ。上付きの数字にした脚注などは元の文字のまま）。
        //   ただしリストの記号（画面では図形で描く）と [[ ]] は残す（plaintext.js と同じ）
        let list_mark = (line.kind == LineKind::ListItem)
            .then(|| super::lists::mark(&line.text).map(|(_, end)| 0..end))
            .flatten();
        let in_wiki = |r: &Range<usize>| {
            line.spans.iter().any(|s| {
                matches!(s.kind, crate::doc::SpanKind::Wiki(_))
                    && s.range.start <= r.start
                    && r.end <= s.range.end
            })
        };
        for (r, repl) in crate::editor::preview::hidden_ranges(line) {
            if list_mark.as_ref() == Some(&r) || in_wiki(&r) {
                continue;
            }
            // 空の引用の行は、行の高さを残すために幅の無い字を置いている（preview.rs）。写すときは除く
            let empty_quote =
                line.kind == LineKind::Quote && repl == "\u{200B}" && !line.text.contains("[!");
            if repl.is_empty() || repl == "\u{2009}" || empty_quote {
                cut(line.src + r.start..line.src + r.end, String::new());
            }
        }
    }
    cuts.sort_by_key(|c| c.range.start);
    // 選んだ範囲に、置き換えを当てはめる（範囲からはみ出す置き換えは、範囲の中の分だけ。plaintext.js と同じ）
    let mut out = String::new();
    let mut pos = sel.start;
    for c in &cuts {
        if c.range.end <= pos || c.range.start >= sel.end {
            continue;
        }
        out.push_str(&text[pos..pos.max(c.range.start)]);
        if c.range.start >= sel.start && c.range.end <= sel.end {
            out.push_str(&c.insert);
        }
        pos = sel.end.min(pos.max(c.range.end));
    }
    out.push_str(&text[pos..sel.end]);
    out
}

/// 表の見た目のまま選んだ文字（閲覧専用で、表のセルの文字をドラッグで選んだとき）。選択の両端が同じ表の行の中にあれば、
/// 行ごとに、選択に重なるセルの選んだ部分（前後の空白を除き、`\|` は `|`）をタブでつなぎ、行を改行でつなぐ。
/// Electron 版は表を HTML の表で描くので、ブラウザが見た目の文字（セルはタブ区切り）をコピーする。表の外にかかれば None
pub fn table_selection_text(lines: &[DocLine], text: &str, sel: Range<usize>) -> Option<String> {
    if sel.is_empty() {
        return None;
    }
    let row_of = |pos: usize| {
        let ix = lines.partition_point(|l| l.start <= pos).checked_sub(1)?;
        lines[ix].table.as_ref().map(|_| ix)
    };
    let (first, last) = (row_of(sel.start)?, row_of(sel.end)?);
    // 間の行もすべて表の行（別の表をまたがない）
    if lines[first..=last].iter().any(|l| l.table.is_none()) {
        return None;
    }
    // （表の外で押した選択は原文にする。その見分けは、選んだ位置でなく押した所で、呼ぶ側（on_copy の selecting_cells）がする。
    //   位置で見ると、端の「|」の無い表ではセルの頭・尻が行の頭・尻と重なり、セルの上だけで選んでも原文になった。R167 の追いレビュー）
    let rows: Vec<String> = lines[first..=last]
        .iter()
        .filter(|l| !l.table.as_ref().is_some_and(|t| t.separator))
        .map(|l| {
            crate::table::split_cells(&l.text)
                .into_iter()
                .filter_map(|r| {
                    let (a, b) = (
                        (l.src + r.start).max(sel.start),
                        (l.src + r.end).min(sel.end),
                    );
                    (a < b).then(|| text[a..b].trim().replace("\\|", "|"))
                })
                .collect::<Vec<_>>()
                .join("\t")
        })
        .collect();
    Some(rows.join("\n"))
}

impl super::Editor {
    /// 選んでいる範囲（複数なら改行でつなぐ）を見た目どおりの文字にする。何も選んでいなければ None
    pub(super) fn shown_selection(&self) -> Option<String> {
        let (all, _) = self.cursors().sorted();
        let parts: Vec<String> = all
            .iter()
            .filter(|s| !s.is_empty())
            .map(|s| shown_text(&self.lines, self.buffer.text(), s.range()))
            .collect();
        (!parts.is_empty()).then(|| parts.join("\n"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::layout;

    fn shown(body: &str) -> String {
        shown_text(&layout(body), body, 0..body.len())
    }

    #[test]
    fn 表の見た目のまま選んだ文字はセルの文字() {
        let body = "前\n| a | b |\n| - | - |\n| 1 | 2 |\n後";
        let lines = layout(body);
        let sel = |s: &str, len: usize| {
            let at = body.find(s).unwrap();
            table_selection_text(&lines, body, at..at + len)
        };
        // セルの文字だけ
        assert_eq!(sel("a |", 1).as_deref(), Some("a"));
        // 行の端から端まで: セルの文字をタブでつなぐ（前は「1 | 2」の記号のままだった）
        assert_eq!(sel("1 | 2", "1 | 2".len()).as_deref(), Some("1\t2"));
        // 行をまたぐ: 区切りの行は除き、改行でつなぐ
        let from = body.find("b").unwrap();
        let to = body.find("1").unwrap() + 1;
        assert_eq!(
            table_selection_text(&lines, body, from..to).as_deref(),
            Some("b\n1")
        );
        // 表の外にかかれば、ふつうのコピー
        assert_eq!(
            table_selection_text(&lines, body, 0..body.find("a").unwrap() + 1),
            None
        );
        // 何も選んでいなければ None
        assert_eq!(sel("a", 0), None);
        // 端の「|」の無い表は、セルの頭・尻が行の頭・尻と重なる。セルの上だけで行の端から端まで選んでも、セルのタブ区切り
        //   （表の外で押した選択を原文にする見分けは、呼ぶ側の selecting_cells。R167 の追いレビュー）
        let bare = "前\na | b\n---|---\n1 | 2\n後";
        let bare_lines = layout(bare);
        let from = bare.find("1 | 2").unwrap();
        assert_eq!(
            table_selection_text(&bare_lines, bare, from..from + "1 | 2".len()).as_deref(),
            Some("1\t2")
        );
    }

    #[test]
    fn 記号を除いた文字() {
        assert_eq!(
            shown("書き方は `[[メモ名]]` です"),
            "書き方は [[メモ名]] です"
        );
        assert_eq!(shown("**太字**と*斜体*"), "太字と斜体");
        assert_eq!(shown("[リンク](https://a.jp)"), "リンク");
        assert_eq!(shown("> 引用"), "引用");
        assert_eq!(shown("> 前\n>\n> 後"), "前\n\n後");
    }

    #[test]
    fn コードブロックの囲みと表の区切りの行は消す() {
        assert_eq!(shown("```\nx = 1\n```\n後"), "x = 1\n後");
        assert_eq!(shown("| a | b |\n| --- | --- |\n| 1 | 2 |"), "a\tb\n1\t2");
    }

    #[test]
    fn リストの記号とurlの無い括弧は残す() {
        // plaintext.js: リストの記号は項目の区切りとして残し、URL の無い [文字]（[[…]] も）はそのまま。
        //   チェックボックスの [ ] も構文の木では TaskMarker で、除く記号ではない
        let bodies = [
            "- 項目1\n- 項目2",
            "1. 一\n2. 二",
            "- [ ] 未完了",
            "[[メモ名]] を書く",
        ];
        assert_eq!(bodies.map(shown), bodies);
    }

    #[test]
    fn 選んだ範囲の中だけ() {
        let body = "前 **太字** 後";
        // 「太字** 後」だけを選ぶ（閉じの ** は除き、開きの ** は範囲の外）
        let from = body.find("太").unwrap();
        assert_eq!(shown_text(&layout(body), body, from..body.len()), "太字 後");
    }
}
