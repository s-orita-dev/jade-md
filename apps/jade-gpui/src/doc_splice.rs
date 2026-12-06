//! 編集した後の行の並びを、変わった所だけ組み直す（`doc::layout_with` の結果と同じものを、早く作る）。
//!
//! 行の組み立てが前後の行に頼るのは、コードブロック（囲みの中か・色付け）、表（続いた行の列の幅）、
//! コールアウト（続いた引用の行）で、どれも「区切りの行」（コードの外で、引用でも表でもなく、`|` を含まない行）を越えない。
//! そこで、編集した行を前後の区切りの行まで広げた範囲だけを組み直し、後ろの行は本文の位置をずらすだけにする。
//! ほかに Setext の見出し（段落の行と次の === か --- の行）が前後 1 行に頼るので、区切りの行がその形なら 1 行だけ広げる。
//! 囲み（``` と ~~~）に触れる編集は、以後のすべての行の「コードの中か」を変えうるので、全体を組み直す。

use std::ops::Range;

use crate::doc::{DocLine, LineKind, layout_with};

/// `lines`（編集前の本文の `layout_with(_, false)`）を、編集後の本文 `body` のものにする。
/// `old` は編集前の行の範囲で、編集後は `new_count` 行になった（`editor::buffer::LineSplice` と同じ）
pub fn splice_layout(lines: &mut Vec<DocLine>, body: &str, old: Range<usize>, new_count: usize) {
    // 行の数が本文と合わないときは、前の並びが今の本文のものでなかったので、全体を組み直す
    if !try_splice(lines, body, old, new_count) || lines.len() != body.matches('\n').count() + 1 {
        *lines = layout_with(body, false);
    }
}

/// 変わった所だけを組み直す。できないとき（囲みに触れた・範囲が合わない）は何もせずに false
fn try_splice(lines: &mut Vec<DocLine>, body: &str, old: Range<usize>, new_count: usize) -> bool {
    if old.is_empty() || old.end > lines.len() || new_count == 0 {
        return false;
    }
    if lines[old.clone()].iter().any(|l| touches_fence(&l.text)) {
        return false;
    }
    // 前後の区切りの行まで広げる（区切りの行そのものは、前後の行に頼らないので組み直さない）
    let mut a = old.start;
    while a > 0 && !is_boundary(&lines[a - 1]) {
        a -= 1;
    }
    let mut b = old.end;
    while b < lines.len() && !is_boundary(&lines[b]) {
        b += 1;
    }
    // Setext の見出し: 段落の行は次の行で見出しになり、=== と --- の行は前の行で下線になる。
    // 手前の区切りが段落の行なら、それも組み直す（その種類は次の行だけで決まる）。
    // 後ろの区切りが下線の形の行なら、それも組み直す（その種類は前の行だけで決まり、次の行を変えない）
    if a > 0 && is_setext_text(&lines[a - 1]) {
        a -= 1;
    }
    if b < lines.len() && crate::doc::setext_level(&lines[b].text).is_some() {
        b += 1;
    }
    // 編集後の本文で、組み直す範囲（a 行目から n 行）の位置
    let n = (b - a) + new_count - old.len();
    let start = lines[a].start;
    let Some(end) = end_of_lines(body, start, n).filter(|&e| b < lines.len() || e == body.len())
    else {
        return false;
    };
    let region = &body[start..end];
    // 編集した行に囲みができた（または消えた）なら、全体を組み直す
    if region
        .split('\n')
        .skip(old.start - a)
        .take(new_count)
        .any(touches_fence)
    {
        return false;
    }
    let mut fresh = layout_with(region, false);
    if fresh.len() != n {
        return false;
    }
    for l in &mut fresh {
        l.start += start;
        l.src += start;
    }
    // 後ろの行は、組み直した範囲の長さの差だけずらす
    let old_end = lines[b - 1].start + lines[b - 1].text.len();
    let shift = end as isize - old_end as isize;
    if shift != 0 {
        for l in &mut lines[b..] {
            l.start = l.start.wrapping_add_signed(shift);
            l.src = l.src.wrapping_add_signed(shift);
        }
    }
    lines.splice(a..b, fresh);
    true
}

/// `start` から数えて `n` 行目の終わり（改行の手前）。本文が足りなければ None
fn end_of_lines(body: &str, start: usize, n: usize) -> Option<usize> {
    let mut end = start;
    for i in 0..n {
        match body[end..].find('\n') {
            Some(at) if i + 1 < n => end += at + 1,
            Some(at) => return Some(end + at),
            None => return (i + 1 == n).then_some(body.len()),
        }
    }
    None
}

/// 前後の行と組み合わさらない行か。コードの中・引用（コールアウト）・表になりうる行（`|` を含む）は違う。
/// 表の行は `|` で始まり、区切りの行も `|` を含むので、`|` を含まない行は表に入らず、表を作りもしない
fn is_boundary(l: &DocLine) -> bool {
    matches!(
        l.kind,
        LineKind::Blank
            | LineKind::Text
            | LineKind::ListItem
            | LineKind::Heading(_)
            | LineKind::Rule
    ) && !l.text.contains('|')
}

/// Setext の見出しの文字になりうる段落の行か（今は本文か、もう Setext の見出しになっている行。`text` は記号ごとの文字）
fn is_setext_text(l: &DocLine) -> bool {
    let setext = matches!(l.kind, LineKind::Heading(_)) && !l.text.starts_with('#');
    (l.kind == LineKind::Text || setext) && crate::doc::is_para(&l.text)
}

/// コードブロックの囲みになりうる行か（`jade_core::markdown::code_blocks` より広く取る。広い分は全体を組み直すだけ）
fn touches_fence(line: &str) -> bool {
    line.contains("```") || line.contains("~~~")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 編集前の本文に `at` から `del` バイトを `ins` に置き換えたときの、`LineSplice` と同じ値
    fn edit(body: &str, at: usize, del: usize, ins: &str) -> (String, Range<usize>, usize) {
        let mut next = body.to_owned();
        next.replace_range(at..at + del, ins);
        let line_of = |s: &str, pos: usize| s[..pos].matches('\n').count();
        let first = line_of(body, at);
        let old = first..line_of(body, at + del) + 1;
        let new_count = line_of(&next, at + ins.len()) - first + 1;
        (next, old, new_count)
    }

    fn check(body: &str, at: usize, del: usize, ins: &str) {
        let mut lines = layout_with(body, false);
        let (next, old, new_count) = edit(body, at, del, ins);
        splice_layout(&mut lines, &next, old, new_count);
        assert_eq!(
            lines,
            layout_with(&next, false),
            "{body:?} の {at} から {del} バイトを {ins:?} にした"
        );
    }

    const DOC: &str = "# 見出し #tag\n\n本文 [[リンク]] と `コード` と https://example.com\n- 箇条書き #タグ\n  - 下の段\n\n| 列 | 列2 |\n|---|:-:|\n| あ | いいいい |\n\n> [!NOTE] 題\n> 中身\n\n```rust\nfn main() {\n\n    let x = 1; // #not\n}\n```\n\n$$\nx^2\n$$\n\n<div>\nhtml\n</div>\n---\n最後の行";

    #[test]
    fn 行の中の打鍵は全体を組み直したものと同じ() {
        for (i, _) in DOC.char_indices() {
            check(DOC, i, 0, "a");
        }
    }

    #[test]
    fn 改行や消す編集も全体を組み直したものと同じ() {
        let ats: Vec<usize> = DOC.char_indices().map(|(i, _)| i).collect();
        for (k, &at) in ats.iter().enumerate() {
            check(DOC, at, 0, "\n");
            check(DOC, at, 0, "| x |");
            check(DOC, at, 0, "> ");
            check(DOC, at, 0, "\n\n");
            if let Some(&next) = ats.get(k + 1) {
                check(DOC, at, next - at, "");
            }
            if let Some(&far) = ats.get(k + 7) {
                check(DOC, at, far - at, "x\ny");
            }
        }
    }

    /// Setext の見出しは、前後の行で決まる（段落の行と、次の行の === と ---）
    #[test]
    fn setext_の見出しの前後の編集も全体を組み直したものと同じ() {
        const SETEXT: &str =
            "前の段落\n\n手順\n---\n本文\n議事録\n===\n\n- a\n---\n| a |\n---\n最後";
        let ats: Vec<usize> = SETEXT
            .char_indices()
            .map(|(i, _)| i)
            .chain([SETEXT.len()])
            .collect();
        for (k, &at) in ats.iter().enumerate() {
            for ins in ["-", "=", "a", "\n", "\n---", "---\n", "|"] {
                check(SETEXT, at, 0, ins);
            }
            if let Some(&next) = ats.get(k + 1) {
                check(SETEXT, at, next - at, "");
            }
        }
    }

    #[test]
    fn 囲みを作る編集は全体を組み直す() {
        for (i, _) in DOC.char_indices() {
            check(DOC, i, 0, "```");
            check(DOC, i, 0, "~~~\n");
        }
    }

    #[test]
    fn 決まった種から作った編集を続けても全体を組み直したものと同じ() {
        // 本文を変えながら 3000 回編集し、毎回くらべる（前の編集の結果の上に、次の編集を重ねる）
        let pieces = [
            "a",
            "\n",
            "\n\n",
            "|",
            "| a | b |\n|---|---|\n",
            "> ",
            "> [!TIP]\n",
            "#t ",
            "[[x]]",
            "`",
            "```",
            "\n```\n",
            "$$",
            "- ",
            "# ",
            "あ",
            "<b>",
        ];
        let mut seed: u64 = 1;
        let mut rnd = |n: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % n as u64) as usize
        };
        let mut body = DOC.to_owned();
        let mut lines = layout_with(&body, false);
        let mut spliced = 0;
        for _ in 0..3000 {
            let ats: Vec<usize> = body
                .char_indices()
                .map(|(i, _)| i)
                .chain([body.len()])
                .collect();
            let at = ats[rnd(ats.len())];
            let del = if rnd(3) == 0 {
                let to =
                    ats[(ats.iter().position(|&x| x == at).unwrap() + rnd(4)).min(ats.len() - 1)];
                to - at
            } else {
                0
            };
            let ins = if rnd(4) == 0 {
                ""
            } else {
                pieces[rnd(pieces.len())]
            };
            let (next, old, new_count) = edit(&body, at, del, ins);
            // 変わった所だけで組み直せた回を数える（いつも全体を組み直していたら、くらべる意味が無い）
            if try_splice(&mut lines, &next, old, new_count) {
                spliced += 1;
            } else {
                lines = layout_with(&next, false);
            }
            assert_eq!(lines, layout_with(&next, false), "{body:?} → {next:?}");
            body = next;
        }
        assert!(
            spliced > 1500,
            "変わった所だけで組み直せたのは 3000 回のうち {spliced} 回"
        );
    }

    #[test]
    fn 大きいメモの打鍵では編集した行だけを組み直す() {
        // 空行の無い 9000 行のメモ（tools/bench-ui.ps1 の大きいメモと同じ形）。打った行の前後は区切りの行なので、1 行だけを組み直す
        let mut body = String::from("# 大きいメモ\n\n");
        for i in 0..9000 {
            body.push_str(&format!("{i} 本文の行 [[リンク]] #タグ\n"));
        }
        let mut lines = layout_with(&body, false);
        let tail = lines[100].clone();
        let at = lines[50].start + 3;
        let (next, old, new_count) = edit(&body, at, 0, "a");
        assert!(try_splice(&mut lines, &next, old, new_count));
        assert_eq!(lines, layout_with(&next, false));
        assert_eq!(lines[100].text, tail.text);
        assert_eq!(lines[100].start, tail.start + 1);
    }
}

/// レビュー 3 の未確認の疑い 1・レビュー 2 の疑い 1 の計測（1 万行のメモで、1 打・1 回の描画で回す処理の時間）。
/// `cargo test --release -- --ignored per_frame_cost --nocapture` で回す
#[cfg(test)]
mod per_frame_bench {
    use std::time::Instant;

    fn big_note() -> String {
        let mut s = String::new();
        for i in 0..500 {
            s.push_str(&format!("## 見出し {i}\n"));
            for j in 0..12 {
                s.push_str(&format!("- 項目 {i}-{j} の本文の文。[[リンク]] #タグ\n"));
            }
            if i % 3 == 0 {
                s.push_str("```rust\nfn f() {}\nlet x = 1;\n```\n");
            }
            s.push('\n');
        }
        s.push_str("<div>\nhtml\n</div>\n");
        s
    }

    #[test]
    #[ignore]
    fn per_frame_cost() {
        let body = big_note();
        let lines = crate::doc::layout_with(&body, false);
        let n = 20;
        let time = |name: &str, f: &dyn Fn()| {
            let t = Instant::now();
            for _ in 0..n {
                f();
            }
            println!(
                "{name}: {:.2} ms（{} 行）",
                t.elapsed().as_secs_f64() * 1000. / n as f64,
                lines.len()
            );
        };
        time("layout_with（全体の組み立て）", &|| {
            crate::doc::layout_with(&body, false);
        });
        time("rich_blocks", &|| {
            crate::doc::rich_blocks(&lines);
        });
        time("hidden_lines", &|| {
            crate::editor::fold::hidden_lines(&lines, &mut Vec::new());
        });
        time("heading_ranges", &|| {
            crate::editor::fold::heading_ranges(&lines);
        });
        time("guide_columns", &|| {
            crate::editor::lists::guide_columns(&lines);
        });
        time("code_blocks（本文全体）", &|| {
            jade_core::markdown::code_blocks(&body);
        });
        time(
            "本文の行の数え直し（改行を数える）",
            &|| {
                std::hint::black_box(body.matches('\n').count());
            },
        );
    }
}
