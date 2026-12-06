//! `[[メモ名]]` のリンク。
//!
//! Electron 版の `renderer/links.js`（`parseWiki`）・`renderer/infopanel.js`（`wikiLinksOf`）・
//! `renderer/wiki.js`（`resolveWiki`）に合わせる。
//! - `[[メモ名]]` / `[[メモ名#見出し]]` / `[[メモ名|表示名]]` / `[[フォルダ/メモ名]]`。末尾の `.md` は無くてもよい
//!
//! **Electron 版との違い**
//! - コードの中の `[[…]]` はリンクとして数えない（Electron 版はバックリンクでだけ数えていた。
//!   編集画面ではコードの中をリンクにしていないので、表示とそろえる）
//! - `[[a/b]]` は、フォルダ名の区切りで一致するものだけを対象にする（Electron 版は文字列の末尾一致のため、
//!   フォルダ `xa` の中の `b` にも一致していた）

use std::sync::LazyLock;

use regex::Regex;

static WIKI_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\[\[([^\[\]\n]+?)\]\]").expect("固定の正規表現"));

/// `[[ ]]` の中身を分けたもの
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WikiTarget {
    /// リンク先（`メモ名` か `フォルダ/メモ名`）
    pub target: String,
    /// `#` の後ろの見出し（無ければ空）
    pub heading: String,
    /// `|` の後ろの表示名（無ければ空）
    pub alias: String,
}

/// `[[ ]]` の中身を、リンク先・見出し・表示名に分ける（Electron 版の `parseWiki` と同じ）
pub fn parse_wiki(inner: &str) -> WikiTarget {
    let mut bars = inner.split('|');
    let target_part = bars.next().unwrap_or("");
    let alias = bars.next().unwrap_or("");
    let mut hashes = target_part.split('#');
    let target = hashes.next().unwrap_or("");
    let heading = hashes.next().unwrap_or("");
    WikiTarget {
        target: target.trim().to_owned(),
        heading: heading.trim().to_owned(),
        alias: alias.trim().to_owned(),
    }
}

/// ファイル名・リンク先から、メモのタイトルにする（前後の空白と末尾の `.md` を除く）
pub fn title_of(name: &str) -> &str {
    let s = name.trim();
    let n = s.len();
    if n >= 3 && s.is_char_boundary(n - 3) && s[n - 3..].eq_ignore_ascii_case(".md") {
        s[..n - 3].trim()
    } else {
        s
    }
}

/// 本文の中の `[[ ]]` リンク 1 つ
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WikiLink {
    /// リンク先・見出し・表示名
    pub parsed: WikiTarget,
    /// リンク先のメモ名（最後の `/` の後ろ、小文字）。バックリンクを探すときの見出しに使う
    pub name: String,
    /// `[[` の位置（バイト）
    pub pos: usize,
    /// リンクのある行の先頭の位置（バイト）
    pub line_start: usize,
    /// `![[…]]`（画像などの埋め込み）か
    pub embed: bool,
}

/// 本文の `[[ ]]` リンク（コードの中は除く）。`masked` は `mask_code(body)` の結果
pub(crate) fn wiki_links_in_masked(body: &str, masked: &str) -> Vec<WikiLink> {
    WIKI_RE
        .captures_iter(masked)
        .filter_map(|caps| {
            let whole = caps.get(0)?;
            let inner = caps.get(1)?;
            let parsed = parse_wiki(&body[inner.range()]);
            let name = title_of(&parsed.target)
                .rsplit('/')
                .next()
                .unwrap_or("")
                .to_lowercase();
            if name.is_empty() {
                return None;
            }
            let pos = whole.start();
            Some(WikiLink {
                parsed,
                name,
                pos,
                line_start: body[..pos].rfind('\n').map_or(0, |i| i + 1),
                embed: body[..pos].ends_with('!'),
            })
        })
        .collect()
}

/// 本文の `[[ ]]` リンク（コードの中は除く）
pub fn wiki_links(body: &str) -> Vec<WikiLink> {
    wiki_links_in_masked(body, &crate::markdown::mask_code(body))
}

/// リンク先（小文字にしたもの）が、メモ（フォルダ・タイトル）を指すか。
/// `フォルダ/メモ名` の形は、フォルダの区切りで後ろから一致すればよい
pub(crate) fn target_matches(target_lower: &str, folder: &str, title: &str) -> bool {
    if !target_lower.contains('/') {
        return title.to_lowercase() == target_lower;
    }
    let full = format!("{folder}/{title}").to_lowercase();
    full == target_lower
        || full
            .strip_suffix(target_lower)
            .is_some_and(|head| head.ends_with('/'))
}

/// 見出しの、GitHub の目印の形（小文字にし、文字・数字・`_`・`-`・空白のほかを除き、空白を `-` にする）。
/// Electron 版の `slug`（renderer/wiki.js）と同じ
pub fn heading_slug(s: &str) -> String {
    static DROP_RE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"[^\p{L}\p{N}\p{M}\s_-]").expect("固定の正規表現"));
    DROP_RE
        .replace_all(&s.trim().to_lowercase(), "")
        .chars()
        .map(|c| if c.is_whitespace() { '-' } else { c })
        .collect()
}

/// 見出しの文字 `heading` が、リンクの `#見出し` の `wanted` を指すか。
/// 大文字小文字を区別せずに同じか、GitHub の目印の形（`[文字](other.md#手順-1)`）で同じなら指す
/// （Electron 版の `scrollToHeading` と同じ）
pub fn heading_matches(heading: &str, wanted: &str) -> bool {
    heading.trim().to_lowercase() == wanted.trim().to_lowercase()
        || heading_slug(heading) == heading_slug(wanted)
}

/// メモの名前を `old` から `new` に変えたときの、`[[old]]` / `[[フォルダ/old]]` の書き換え。
/// 見出し・表示名・末尾の `.md` の有無はそのまま残し、名前の部分だけを変える（大文字小文字は区別しない）。
/// 書き換えた本文と、書き換えた数を返す（無ければ None）。
///
/// Electron 版の `linkChanges`（renderer/wiki.js）と同じく、コードの中の `[[…]]` も書き換える
pub fn rewrite_wiki_links(text: &str, old: &str, new: &str) -> Option<(String, usize)> {
    let changes = wiki_link_changes(text, old);
    if changes.is_empty() {
        return None;
    }
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    for r in &changes {
        out.push_str(&text[last..r.start]);
        out.push_str(new);
        last = r.end;
    }
    out.push_str(&text[last..]);
    Some((out, changes.len()))
}

/// `rewrite_wiki_links` で書き換える所（`[[old]]` の名前の部分の範囲。前から順）。
/// 編集中の本文に当てるときに、変わる所ごとにカーソルの位置を写すのに使う（Electron 版の linkChanges の from・to）
pub fn wiki_link_changes(text: &str, old: &str) -> Vec<std::ops::Range<usize>> {
    let old_lower = old.to_lowercase();
    let mut out = Vec::new();
    for cap in WIKI_RE.captures_iter(text) {
        let Some(inner) = cap.get(1) else { continue };
        let s = inner.as_str();
        // リンク先の部分（`|` と `#` の前）の、最後の `/` の後ろが名前
        let target_end = s.find(['|', '#']).unwrap_or(s.len());
        let target = &s[..target_end];
        let name_start = target.rfind('/').map_or(0, |i| i + 1);
        let name = target[name_start..].trim_end();
        let bare = name
            .len()
            .checked_sub(3)
            .filter(|&n| name.is_char_boundary(n) && name[n..].eq_ignore_ascii_case(".md"))
            .map_or(name, |n| &name[..n]);
        if bare.is_empty() || bare.to_lowercase() != old_lower {
            continue;
        }
        let from = inner.start() + name_start;
        out.push(from..from + name.len());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heading_matches_text_or_github_slug() {
        assert_eq!(heading_slug(" 手順 1. 準備（前） "), "手順-1-準備前");
        assert_eq!(heading_slug("API_Key-設定"), "api_key-設定");
        assert!(heading_matches("手順 1", "手順-1"));
        assert!(heading_matches("Setup Guide", "setup-guide"));
        assert!(heading_matches("1. はじめに", "1-はじめに"));
        // 見出しの文字のままでも指す（大文字小文字は区別しない）
        assert!(heading_matches("Setup Guide", " setup guide "));
        assert!(!heading_matches("手順 1", "手順-2"));
        assert!(!heading_matches("手順", "手順-1"));
    }

    #[test]
    fn rewrite_links_after_rename() {
        let text = "[[手順]] と [[手順#準備|こちら]]、[[dev/手順.md]]、[[手順書]]、[[ 手順 ]]";
        let (out, n) = rewrite_wiki_links(text, "手順", "作業手順").unwrap();
        assert_eq!(
            out,
            "[[作業手順]] と [[作業手順#準備|こちら]]、[[dev/作業手順]]、[[手順書]]、[[ 手順 ]]"
        );
        assert_eq!(n, 3);
        // 大文字小文字は区別しない・後ろの空白は残す
        let (out, _) = rewrite_wiki_links("[[Memo |x]]", "memo", "Note").unwrap();
        assert_eq!(out, "[[Note |x]]");
        assert_eq!(rewrite_wiki_links("[[別]] 手順", "手順", "x"), None);
    }

    #[test]
    fn parse_forms() {
        let p = parse_wiki(" 手順 # 準備 | 表示 ");
        assert_eq!(
            (p.target.as_str(), p.heading.as_str(), p.alias.as_str()),
            ("手順", "準備", "表示")
        );
        let p = parse_wiki("a|b|c");
        assert_eq!(p.alias, "b"); // 2 つ目の | 以降は使わない（Electron 版と同じ）
    }

    #[test]
    fn title_strips_md() {
        assert_eq!(title_of(" メモ.MD "), "メモ");
        assert_eq!(title_of("a.md.md"), "a.md");
        assert_eq!(title_of("あ"), "あ");
    }

    #[test]
    fn links_with_positions() {
        let s = "x\nsee [[Dir/Note.md#h|alias]] and ![[img.png]]";
        let links = wiki_links(s);
        assert_eq!(links.len(), 2);
        assert_eq!(links[0].name, "note");
        assert_eq!(links[0].line_start, 2);
        assert_eq!(&s[links[0].pos..links[0].pos + 2], "[[");
        assert!(!links[0].embed);
        assert!(links[1].embed);
    }

    #[test]
    fn links_in_code_are_ignored() {
        let s = "`[[a]]`\n```\n[[b]]\n```\n[[c]]";
        let names: Vec<_> = wiki_links(s).into_iter().map(|l| l.name).collect();
        assert_eq!(names, ["c"]);
    }

    #[test]
    fn folder_target_matches_on_boundary() {
        assert!(target_matches("note", "Root/sub", "Note"));
        assert!(target_matches("sub/note", "Root/sub", "Note"));
        assert!(target_matches("root/sub/note", "Root/sub", "Note"));
        assert!(!target_matches("ub/note", "Root/sub", "Note"));
    }

    // ---- 性質（docs/parity-random.md。名前を変えたときのリンクの書き換えを、部品ごとの予想と比べる） ----

    #[test]
    fn リンクの書き換えは_名前の部分だけが変わり_ほかの文字は変わらず_書き換えた後に古い名前のリンクは残らない()
     {
        // （元の文字, 書き換えた後）。名前は大文字小文字を区別せず、見出し・表示名・後ろの空白は残し、
        // 末尾の .md は名前と一緒に置き換える（rewrite_links_after_rename の例と同じ）
        const PARTS: &[(&str, &str)] = &[
            ("[[Old]]", "[[新名]]"),
            ("[[old#見出し|表示]]", "[[新名#見出し|表示]]"),
            ("[[dir/old.md]]", "[[dir/新名]]"),
            ("[[OLD |x]]", "[[新名 |x]]"),
            ("`[[old]]`", "`[[新名]]`"), // コードの中も書き換える（Electron 版の linkChanges と同じ）
            ("[[oldx]]", "[[oldx]]"),    // 名前の前半が同じだけの別のメモ
            ("[[x/old2]]", "[[x/old2]]"),
            ("[[ old ]]", "[[ old ]]"), // 前に空白のあるものは書き換えない（例のテストと同じ）
            ("old", "old"),             // リンクでない文字
            ("[old]", "[old]"),
            ("[[", "[["),
            ("あ", "あ"),
        ];
        crate::seeded::for_each_seed(0, 500, |r| {
            let (mut src, mut want, mut count) = (String::new(), String::new(), 0);
            for _ in 0..r.below(10) {
                let (s, w) = *r.pick(PARTS);
                let sep = *r.pick(&[" ", "\n", "、"]);
                src += &format!("{s}{sep}");
                want += &format!("{w}{sep}");
                count += usize::from(s != w);
            }
            let got = rewrite_wiki_links(&src, "old", "新名").unwrap_or_else(|| (src.clone(), 0));
            if got != (want.clone(), count) {
                return Err(format!(
                    "{src:?} が {got:?} になった（予想 {want:?}・{count} か所）"
                ));
            }
            let left = wiki_link_changes(&got.0, "old");
            left.is_empty().then_some(()).ok_or(format!(
                "書き換えた {:?} に、古い名前のリンクが {left:?} 残った",
                got.0
            ))
        });
    }
}
