//! メモ内の検索（Ctrl+F）・置換（Ctrl+H）の一致の位置と置き換え（GPUI に依存しない部分）

use std::ops::Range;

use regex::{Regex, RegexBuilder};

/// 一致の数の上限（一致が多すぎる語で固まらないように）
pub const MAX_MATCHES: usize = 10_000;

/// 探し方（Electron 版の Aa・.* と同じ）
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FindOpts {
    /// 大文字・小文字を区別する
    pub case: bool,
    /// 正規表現として探す（置換で $1 などの後方参照が使える）
    pub regex: bool,
}

/// 探す語の正規表現。正規表現として読めなければ、その理由
fn build(query: &str, opts: FindOpts) -> Result<Regex, String> {
    let pat = if opts.regex {
        query.to_owned()
    } else {
        regex::escape(query)
    };
    RegexBuilder::new(&pat)
        .case_insensitive(!opts.case)
        .size_limit(1 << 20)
        .build()
        .map_err(|e| crate::i18n::tf!("正規表現が正しくありません: {e}", e = e))
}

/// `text` の中の `query` の位置（大文字・小文字は区別しない。語はそのままの文字として探す）
#[cfg(test)]
pub fn find_all(text: &str, query: &str) -> Vec<Range<usize>> {
    find_all_with(text, query, FindOpts::default()).unwrap_or_default()
}

/// `text` の中の `query` の位置（探し方は `opts`）。空の一致は数えない
pub fn find_all_with(text: &str, query: &str, opts: FindOpts) -> Result<Vec<Range<usize>>, String> {
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let re = build(query, opts)?;
    Ok(re
        .find_iter(text)
        .map(|m| m.range())
        .filter(|r| !r.is_empty())
        .take(MAX_MATCHES)
        .collect())
}

/// 一致 1 つの置き換え後の文字。正規表現なら `$1`・`$&`・`$<name>` を、一致した部分で置き換える
pub fn expand(text: &str, query: &str, opts: FindOpts, m: &Range<usize>, rep: &str) -> String {
    let re = opts.regex.then(|| build(query, opts).ok()).flatten();
    expand_with(re.as_ref(), text, m, rep)
}

/// `expand` の、組んだ正規表現を使い回す形（すべて置換で、一致ごとに組み直さないため）。`re` が None なら `rep` のまま
fn expand_with(re: Option<&Regex>, text: &str, m: &Range<usize>, rep: &str) -> String {
    let Some(re) = re else {
        return rep.to_owned();
    };
    match re.captures_at(text, m.start) {
        Some(caps) if caps.get(0).is_some_and(|c| c.range() == *m) => expand_caps(rep, &caps),
        _ => rep.to_owned(),
    }
}

/// `$$`・`$&`・`$1`〜`$99`・`$<名前>` の展開（find.js 52〜58 行）。
/// regex の `Captures::expand` は `$1a` を名前「1a」と読んで空にするので使わない
fn expand_caps(rep: &str, caps: &regex::Captures) -> String {
    let mut out = String::new();
    let mut rest = rep;
    while let Some(i) = rest.find('$') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        let digits = after.bytes().take(2).take_while(u8::is_ascii_digit).count();
        let used = if after.starts_with('$') {
            out.push('$');
            1
        } else if after.starts_with('&') {
            out.push_str(&caps[0]);
            1
        } else if digits > 0 {
            // 無い番号（参加しなかったグループも）は、書いたまま残す
            match caps.get(after[..digits].parse().unwrap_or(usize::MAX)) {
                Some(g) => out.push_str(g.as_str()),
                None => out.push_str(&rest[i..i + 1 + digits]),
            }
            digits
        } else if let Some(close) = after
            .strip_prefix('<')
            .and_then(|s| s.find('>'))
            .filter(|&n| n > 0)
        {
            // 無い名前は空
            out.push_str(caps.name(&after[1..1 + close]).map_or("", |g| g.as_str()));
            close + 2
        } else {
            out.push('$');
            0
        };
        rest = &after[used..];
    }
    out.push_str(rest);
    out
}

/// `from` 以降（`forward` が false なら `from` より前）で最も近い一致の番号。端まで行ったら反対の端から
pub fn nearest(matches: &[Range<usize>], from: usize, forward: bool) -> Option<usize> {
    if matches.is_empty() {
        return None;
    }
    if forward {
        Some(matches.iter().position(|m| m.start >= from).unwrap_or(0))
    } else {
        Some(
            matches
                .iter()
                .rposition(|m| m.start < from)
                .unwrap_or(matches.len() - 1),
        )
    }
}

/// 行の範囲（本文の位置）に入る一致を、行の中の位置にして返す
pub fn clip(matches: &[Range<usize>], line: Range<usize>) -> Vec<Range<usize>> {
    let first = matches.partition_point(|m| m.end <= line.start);
    matches[first..]
        .iter()
        .take_while(|m| m.start < line.end)
        .map(|m| m.start.max(line.start) - line.start..m.end.min(line.end) - line.start)
        .filter(|r| !r.is_empty())
        .collect()
}

/// すべての一致を置き換えるときの、書き換える範囲（最初の一致の先頭から最後の一致の末尾）と、
/// その範囲の新しい文字（1 回の編集にして、Ctrl+Z 1 回で戻せるようにする）
pub fn replace_all(
    text: &str,
    query: &str,
    opts: FindOpts,
    matches: &[Range<usize>],
    rep: &str,
) -> Option<(Range<usize>, String)> {
    let (first, last) = (matches.first()?, matches.last()?);
    let re = opts.regex.then(|| build(query, opts).ok()).flatten();
    let mut out = String::new();
    let mut pos = first.start;
    for m in matches {
        out.push_str(&text[pos..m.start]);
        out.push_str(&expand_with(re.as_ref(), text, m, rep));
        pos = m.end;
    }
    Some((first.start..last.end, out))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAIN: FindOpts = FindOpts {
        case: false,
        regex: false,
    };

    #[test]
    fn replaces_all_in_one_edit() {
        let text = "aXbXc";
        let m = find_all(text, "x");
        let (r, s) = replace_all(text, "x", PLAIN, &m, "--").unwrap();
        assert_eq!(r, 1..4);
        assert_eq!(s, "--b--");
        assert_eq!(replace_all(text, "x", PLAIN, &[], "-"), None);
    }

    #[test]
    fn case_and_regex_options() {
        let case = FindOpts {
            case: true,
            regex: false,
        };
        assert_eq!(
            find_all_with("Error error", "error", case).unwrap(),
            vec![6..11]
        );
        let re = FindOpts {
            case: false,
            regex: true,
        };
        assert_eq!(find_all_with("a1 b22", r"\d+", re).unwrap(), [1..2, 4..6]);
        assert!(find_all_with("x", "(", re).is_err());
        // 後方参照
        let text = "2026-11-27";
        let q = r"(\d+)-(\d+)-(\d+)";
        let m = find_all_with(text, q, re).unwrap();
        let (_, s) = replace_all(text, q, re, &m, "$3/$2/$1").unwrap();
        assert_eq!(s, "27/11/2026");
        // 正規表現でなければ $1 はそのまま
        assert_eq!(expand("ab", "a", PLAIN, &(0..1), "$1"), "$1");
    }

    /// 置き換えの書き方は find.js 52〜58 行（String.prototype.replace と同じ書き方）と同じに読む
    #[test]
    fn expands_like_find_js() {
        let re = FindOpts {
            case: false,
            regex: true,
        };
        let all = |q: &str, rep: &str| {
            let text = "v1 v2";
            let m = find_all_with(text, q, re).unwrap();
            replace_all(text, q, re, &m, rep).unwrap().1
        };
        // 番号の後ろの英字・_ は、番号に含めない
        assert_eq!(all(r"v(\d)", "$1a"), "1a 2a");
        assert_eq!(all(r"v(\d)", "$1_x"), "1_x 2_x");
        // 無い番号は、そのまま残す
        assert_eq!(all(r"v(\d)", "$10"), "$10 $10");
        // $& は一致の全体、$$ は $
        assert_eq!(all(r"v(\d)", "$&!"), "v1! v2!");
        assert_eq!(all(r"v(\d)", "$$1"), "$1 $1");
        // $<名前> は名前付きグループ。無い名前は空
        assert_eq!(all(r"v(?<n>\d)", "<$<n>>"), "<1> <2>");
        assert_eq!(all(r"v(\d)", "[$<x>]"), "[] []");
        // 2 桁の番号
        let q = r"(a)(b)(c)(d)(e)(f)(g)(h)(i)(j)";
        let m = find_all_with("abcdefghij", q, re).unwrap();
        assert_eq!(
            replace_all("abcdefghij", q, re, &m, "$10$1").unwrap().1,
            "ja"
        );
    }

    #[test]
    fn finds_case_insensitively_and_literally() {
        assert_eq!(
            find_all("Error error ERROR", "error"),
            [0..5, 6..11, 12..17]
        );
        assert_eq!(find_all("a.b axb", "a.b"), vec![0..3]);
        assert_eq!(find_all("日本語の日本", "日本"), [0..6, 12..18]);
        assert!(find_all("x", "").is_empty());
    }

    #[test]
    fn nearest_wraps() {
        let m = [2..3, 5..6, 9..10];
        assert_eq!(nearest(&m, 4, true), Some(1));
        assert_eq!(nearest(&m, 10, true), Some(0));
        assert_eq!(nearest(&m, 5, false), Some(0));
        assert_eq!(nearest(&m, 1, false), Some(2));
        assert_eq!(nearest(&[], 0, true), None);
    }

    #[test]
    fn clip_to_line() {
        let m = [0..2, 4..8, 10..12];
        assert_eq!(clip(&m, 3..6), vec![1..3]);
        assert_eq!(clip(&m, 6..11), [0..2, 4..5]);
        assert!(clip(&m, 12..20).is_empty());
    }
}
