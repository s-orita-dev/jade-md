//! `[[` の入力補完（メモ名の候補）の、GPUI に依存しない部分

/// 候補にするメモ 1 件
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkName {
    /// 入れる名前（同じ名前のメモが別のフォルダにもあれば `フォルダ/メモ名`。Electron 版と同じ）
    pub insert: String,
    pub title: String,
    pub folder: String,
}

/// メモ（タイトル, フォルダ）の一覧から、候補を作る
pub fn link_names<'a>(memos: impl IntoIterator<Item = (&'a str, &'a str)>) -> Vec<LinkName> {
    let memos: Vec<(&str, &str)> = memos.into_iter().collect();
    let mut count = std::collections::HashMap::new();
    for (title, _) in &memos {
        *count.entry(title.to_lowercase()).or_insert(0) += 1;
    }
    memos
        .into_iter()
        .map(|(title, folder)| LinkName {
            insert: if count[&title.to_lowercase()] > 1 {
                format!("{folder}/{title}")
            } else {
                title.to_owned()
            },
            title: title.to_owned(),
            folder: folder.to_owned(),
        })
        .collect()
}

/// 行の `col` の位置が、インラインコード（`` `…` ``）の中か（入力候補を出さない。codeblock.js 28〜33 行の inCode）
/// 閉じの ` が後ろにあるものだけ（本文の書式と同じ読み方。閉じていない ` はインラインコードではない）
pub fn in_inline_code(line: &str, col: usize) -> bool {
    crate::inline::inline_styles(line)
        .iter()
        .any(|(r, k)| matches!(k, crate::inline::Inline::Code) && r.start <= col && col <= r.end)
}

/// `[[メモ#` の候補にする、見出しの行の文字（`## 見出し` の行。候補にしないなら None）。
/// wikilink.js 118 行の HEADING_RE と同じく閉じの `#` を落とし、`#`・`|`・`[`・`]` を含む見出しは出さない
/// （`[[メモ#A|B]]` と書くと B が表示名と読まれ、その見出しへ移れないため）。`**太字**` などの記号は書いたまま
pub fn heading_choice(line: &str) -> Option<&str> {
    static HEADING: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"^#{1,6}\s+(.+?)\s*#*\s*$").expect("固定の正規表現")
    });
    let text = HEADING.captures(line)?.get(1)?.as_str();
    (!text.contains(['#', '|', '[', ']'])).then_some(text)
}

/// カーソルの前の文字（同じ行）が `[[検索語` で終わっていれば、`[[` の直後の位置と検索語。
/// 閉じた `]]` の後ろや、`|`（表示名）・`#`（見出し）を書き始めたら補完しない
pub fn wiki_query(before: &str) -> Option<(usize, &str)> {
    let open = before.rfind("[[")?;
    let start = open + 2;
    let query = &before[start..];
    if query.contains([']', '[', '|', '#']) {
        return None;
    }
    Some((start, query))
}

/// カーソルの前の文字（同じ行）が `[[メモ名#検索語` で終わっていれば、（メモ名, `#` の直後の位置, 検索語）
pub fn wiki_heading_query(before: &str) -> Option<(&str, usize, &str)> {
    let open = before.rfind("[[")?;
    let inner = &before[open + 2..];
    if inner.contains([']', '[', '|']) {
        return None;
    }
    let hash = inner.find('#')?;
    let (target, query) = (&inner[..hash], &inner[hash + 1..]);
    if target.trim().is_empty() || query.contains('#') {
        return None;
    }
    Some((target, open + 2 + hash + 1, query))
}

/// 見出しを絞る（大文字小文字を区別しない部分一致。本文の順のまま）
pub fn filter_headings(query: &str, headings: &[String]) -> Vec<usize> {
    let q = query.trim().to_lowercase();
    headings
        .iter()
        .enumerate()
        .filter(|(_, h)| h.to_lowercase().contains(&q))
        .map(|(i, _)| i)
        .collect()
}

/// タグに使える文字か（jade-core の TAG_CHARS と同じ）
fn is_tag_char(c: char) -> bool {
    !c.is_whitespace() && !"#.,;:!?()（）「」『』【】、。[]{}<>\"'`|*~=+\\".contains(c)
}

/// カーソルの前の文字（同じ行）が `#検索語` で終わっていれば、`#` の位置と検索語（Electron 版の tagSource と同じ条件）。
/// `#` の前は行頭・空白・`(（、。,` のどれか。行頭の `#` だけ（見出しを書こうとしている）では出さない
pub fn tag_query(before: &str) -> Option<(usize, &str)> {
    let hash = before.rfind('#')?;
    let query = &before[hash + 1..];
    if !query.chars().all(is_tag_char) {
        return None;
    }
    let prev = before[..hash].chars().next_back();
    let ok_prev = prev.is_none_or(|c| c.is_whitespace() || "(（、。,".contains(c));
    if !ok_prev || (prev.is_none() && query.is_empty()) {
        return None;
    }
    Some((hash, query))
}

/// タグの候補を絞る（前方一致を先に、次に部分一致。それぞれの中は元の順＝メモの多い順）
pub fn rank_tags<'a>(query: &str, tags: impl IntoIterator<Item = &'a str>) -> Vec<usize> {
    let q = query.to_lowercase();
    let mut prefix = Vec::new();
    let mut contains = Vec::new();
    for (i, t) in tags.into_iter().enumerate() {
        let t = t.to_lowercase();
        if t.starts_with(&q) {
            prefix.push(i);
        } else if t.contains(&q) {
            contains.push(i);
        }
    }
    prefix.extend(contains);
    prefix
}

#[cfg(test)]
mod tests {
    use super::*;

    /// インラインコードの中では、[[・/・# の候補を出さない
    #[test]
    fn inline_code_blocks_choices() {
        let line = "`see [[x` と [[y";
        assert!(in_inline_code(line, line.find("[[x").unwrap() + 3));
        assert!(!in_inline_code(line, line.len()));
        // 閉じた ` の直後は外
        assert!(!in_inline_code("`a`", 3));
        // 閉じの無い ` は、インラインコードではない
        assert!(!in_inline_code("`cd /h", 6));
        assert!(in_inline_code("`cd /h`", 6));
    }

    /// 見出しの候補は、閉じの # を落とし、# | [ ] を含む見出しは出さない（wikilink.js 118〜138 行の headingChoices）
    #[test]
    fn heading_choices_like_wikilink_js() {
        assert_eq!(heading_choice("## 準備"), Some("準備"));
        assert_eq!(heading_choice("## 見出し ##"), Some("見出し"));
        assert_eq!(heading_choice("# **太字** の節"), Some("**太字** の節"));
        // [[メモ#A|B]] は B が表示名と読まれるので、出さない
        assert_eq!(heading_choice("## A|B"), None);
        assert_eq!(heading_choice("## C# 入門"), None);
        assert_eq!(heading_choice("## [下書き]"), None);
    }

    #[test]
    fn finds_heading_query() {
        assert_eq!(wiki_heading_query("[[手順#"), Some(("手順", 9, "")));
        assert_eq!(
            wiki_heading_query("見て [[手順#準"),
            Some(("手順", 16, "準"))
        );
        assert_eq!(wiki_heading_query("[[手順"), None);
        assert_eq!(wiki_heading_query("[[#見出し"), None);
        assert_eq!(wiki_heading_query("[[手順#a|b"), None);
        assert_eq!(wiki_heading_query("[[手順#a]]"), None);
        let hs = vec![
            "準備".to_owned(),
            "手順".to_owned(),
            "後片付けの準備".to_owned(),
        ];
        assert_eq!(filter_headings("準備", &hs), vec![0, 2]);
        assert_eq!(filter_headings("", &hs), vec![0, 1, 2]);
    }

    #[test]
    fn finds_tag_query() {
        assert_eq!(tag_query("メモ #"), Some((7, "")));
        assert_eq!(tag_query("メモ #仕事"), Some((7, "仕事")));
        assert_eq!(tag_query("#仕事"), Some((0, "仕事")));
        assert_eq!(tag_query("（#a"), Some((3, "a")));
        // 行頭の # だけ・見出し・単語の途中・タグに使えない文字の後は出さない
        assert_eq!(tag_query("#"), None);
        assert_eq!(tag_query("## 見出し"), None);
        assert_eq!(tag_query("a#b"), None);
        assert_eq!(tag_query("#a b"), None);
    }

    #[test]
    fn ranks_tags_prefix_first() {
        let tags = ["dev/rust", "rust", "trust", "go"];
        assert_eq!(rank_tags("ru", tags), vec![1, 0, 2]);
        assert_eq!(rank_tags("", tags), vec![0, 1, 2, 3]);
    }

    #[test]
    fn finds_query_after_open_brackets() {
        assert_eq!(wiki_query("見て [["), Some((9, "")));
        assert_eq!(wiki_query("見て [[手順"), Some((9, "手順")));
        assert_eq!(wiki_query("[[a]] と [[b"), Some((12, "b")));
        assert_eq!(wiki_query("[[a]] と"), None);
        assert_eq!(wiki_query("[[a|表示"), None);
        assert_eq!(wiki_query("[[a#見出し"), None);
        assert_eq!(wiki_query("ふつうの文"), None);
    }

    #[test]
    fn duplicate_titles_get_folder() {
        let names = link_names([("手順", "a"), ("手順", "b"), ("メモ", "a")]);
        assert_eq!(names[0].insert, "a/手順");
        assert_eq!(names[1].insert, "b/手順");
        assert_eq!(names[2].insert, "メモ");
    }
}
