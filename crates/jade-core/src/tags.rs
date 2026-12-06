//! タグ: 本文の `#タグ` と、frontmatter の `tags`（`tag`）。
//!
//! Electron 版の `renderer/tags.js` と同じ規則にする。
//! - 行頭か、空白・`(`・`（`・`、`・`。`・`,` の後ろの `#` だけがタグになる
//! - コードの中、数字だけのもの（`#1`）、色コードの形（3・4・6・8 桁の 16 進数）、`/` で終わるものはタグにしない
//! - `親/子` の階層。`tag_matches("infra/db", "infra")` は一致する
//! - 名前の比較は大文字・小文字を区別しない

use std::sync::LazyLock;

use regex::Regex;

use crate::frontmatter::strip_quotes;
use crate::markdown::mask_code;

/// タグに使える文字（空白・句読点・括弧・Markdown の記号以外）
const TAG_CHARS: &str = r#"[^\s#.,;:!?()（）「」『』【】、。\[\]{}<>"'`|*~=+\\]"#;

// [1] タグの前の文字（行頭なら空） [2] タグ名。`^` は本文の先頭だけ（行頭は前の改行が [\s] に一致する）
static TAG_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(r"(^|[\s(（、。,])#({TAG_CHARS}+)")).expect("固定の正規表現")
});
static TAG_NAME_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!(r"^{TAG_CHARS}+$")).expect("固定の正規表現"));
static HEX_COLOR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?:[0-9a-f]{3,4}|[0-9a-f]{6}|[0-9a-f]{8})$").expect("固定の正規表現")
});
static META_SPLIT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[,\s]+").expect("固定の正規表現"));

/// 本文の `#タグ` 1 つの位置
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagRange {
    /// `#` の位置（バイト）
    pub start: usize,
    /// タグ名の末尾の位置（バイト）
    pub end: usize,
    /// タグ名（`#` を除く）
    pub tag: String,
}

/// タグとして数えてよい名前か（数字だけ・色コード・`/` で終わるものを除く）
pub fn valid_tag(tag: &str) -> bool {
    let digits_only = !tag.is_empty() && tag.bytes().all(|b| b.is_ascii_digit());
    !digits_only && !HEX_COLOR.is_match(tag) && !tag.ends_with('/')
}

/// タグの名前として使えるか（タイトルの下のタグ欄で付けるとき）
pub fn is_tag_name(tag: &str) -> bool {
    TAG_NAME_RE.is_match(tag) && valid_tag(tag)
}

/// 本文の `#タグ` の位置（コードの中は除く）
pub fn tag_ranges(text: &str) -> Vec<TagRange> {
    tag_ranges_in_masked(text, &mask_code(text))
}

/// `mask_code` 済みの文字を渡す版（同じ本文を何度も空白にしないため）
pub(crate) fn tag_ranges_in_masked(text: &str, masked: &str) -> Vec<TagRange> {
    TAG_RE
        .captures_iter(masked)
        .filter_map(|caps| {
            let name = caps.get(2)?;
            if !valid_tag(name.as_str()) {
                return None;
            }
            let start = name.start() - 1;
            Some(TagRange {
                start,
                end: name.end(),
                // 空白にしていない部分なので、元の文字と同じ
                tag: text[name.range()].to_owned(),
            })
        })
        .collect()
}

/// 編集中のメモのタグ。frontmatter の tags（無ければ tag）の後に本文の `#タグ` を並べ、重複を除く（大文字・小文字は
/// 区別する）。Electron 版の tags.js 98〜100 行の tagsOf(m, text) と同じ。`raw_frontmatter` は `---` に囲まれた元の文字
pub fn tags_of_text(raw_frontmatter: Option<&str>, body: &str) -> Vec<String> {
    let meta = raw_frontmatter.map(crate::frontmatter::parse_raw);
    let meta_tags = meta
        .as_ref()
        .and_then(|fm| fm.get("tags").or_else(|| fm.get("tag")))
        .map(meta_tags)
        .unwrap_or_default();
    dedup(meta_tags.into_iter().chain(body_tags(body)))
}

/// 本文の `#タグ`（重複なし、書かれた順）
pub fn body_tags(text: &str) -> Vec<String> {
    dedup(tag_ranges(text).into_iter().map(|r| r.tag))
}

/// frontmatter の tags の値（`[a, b]` / `a, b` / `a b`）をタグの一覧にする
pub fn meta_tags(value: &str) -> Vec<String> {
    let v = value.strip_prefix('[').unwrap_or(value);
    let v = v.strip_suffix(']').unwrap_or(v);
    META_SPLIT
        .split(v)
        .map(|t| {
            let t = strip_quotes(t.trim());
            t.strip_prefix('#').unwrap_or(t)
        })
        .filter(|t| !t.is_empty() && valid_tag(t))
        .map(str::to_owned)
        .collect()
}

/// タグ名が一致するか。`want` が親なら、その子（`want/…`）も一致にする。大文字・小文字は区別しない
pub fn tag_matches(tag: &str, want: &str) -> bool {
    let tag = tag.to_lowercase();
    let want = want.to_lowercase();
    tag == want
        || tag
            .strip_prefix(&want)
            .is_some_and(|rest| rest.starts_with('/'))
}

/// 重複を除く（最初に出た順。大文字・小文字は区別する＝Electron 版の Set と同じ）
pub(crate) fn dedup(items: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    items
        .into_iter()
        .filter(|t| seen.insert(t.clone()))
        .collect()
}

/// タグ名が `old`（`children` なら `old/…` も）に当たるなら、名前を変えた結果
fn renamed(tag: &str, old: &str, new: &str, children: bool) -> Option<String> {
    // 大文字・小文字は区別しない（Electron 版の tags.js 221 行の isRenameTarget）。子のタグは、親の部分だけを
    // 入れ替える（222 行の renamedTag: to + tag.slice(from.length)）
    let (tag_l, old_l) = (tag.to_lowercase(), old.to_lowercase());
    let hit = tag_l == old_l
        || (children
            && tag_l
                .strip_prefix(&old_l)
                .is_some_and(|rest| rest.starts_with('/')));
    hit.then(|| {
        let rest: String = tag.chars().skip(old.chars().count()).collect();
        format!("{new}{rest}")
    })
}

/// 本文の `#old`（`children` なら `#old/子` も）を `#new` にする（コードの中は変えない）。
/// 書き換えた本文と数を返す（無ければ None）。大文字・小文字の違うタグも同じタグとして扱う
pub fn rename_tag_in_body(
    body: &str,
    old: &str,
    new: &str,
    children: bool,
) -> Option<(String, usize)> {
    let mut out = String::with_capacity(body.len());
    let mut last = 0;
    let mut count = 0;
    for t in tag_ranges(body) {
        let Some(name) = renamed(&t.tag, old, new, children) else {
            continue;
        };
        out.push_str(&body[last..t.start + 1]);
        out.push_str(&name);
        last = t.end;
        count += 1;
    }
    (count > 0).then(|| {
        out.push_str(&body[last..]);
        (out, count)
    })
}

/// frontmatter の `tags`（無ければ `tag`）の値のうち、`old` に当たるものを `new` にした frontmatter（元の文字）と、
/// 当たった数（当たるものが無ければ None）。書き換えた tags は `tags: [a, b]` の 1 行にそろえ、変えた後に同じ名前
/// （大文字・小文字は区別しない）になったものは 1 つにまとめる（Electron 版の tags.js 238〜250 行の renameTagIn と
/// withMetaTags）。ほかの行には触れない。`new` を `old` と同じにすれば、書き換えずに数えるだけになる（確認の画面の「か所」）
pub fn rename_tag_in_frontmatter(
    raw: &str,
    old: &str,
    new: &str,
    children: bool,
) -> Option<(String, usize)> {
    let fm = crate::frontmatter::parse_raw(raw);
    let before = meta_tags(fm.get("tags").or_else(|| fm.get("tag"))?);
    let mut count = 0;
    let mut seen = std::collections::HashSet::new();
    let mut after = Vec::new();
    for t in before {
        let name = match renamed(&t, old, new, children) {
            Some(n) => {
                count += 1;
                n
            }
            None => t,
        };
        if seen.insert(name.to_lowercase()) {
            after.push(name);
        }
    }
    if count == 0 {
        return None;
    }
    if old == new {
        return Some((raw.to_owned(), count));
    }
    let out = crate::frontmatter::with_tags(Some(raw), &after).unwrap_or_default();
    Some((out, count))
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renames_tags_in_body() {
        let body = "#仕事 と #仕事/会議 と #仕事場\n```\n#仕事\n```\n`#仕事` #Work";
        let (out, n) = rename_tag_in_body(body, "仕事", "業務", true).unwrap();
        assert_eq!(
            out,
            "#業務 と #業務/会議 と #仕事場\n```\n#仕事\n```\n`#仕事` #Work"
        );
        assert_eq!(n, 2);
        // 子を含めない
        let (out, n) = rename_tag_in_body(body, "仕事", "業務", false).unwrap();
        assert!(out.starts_with("#業務 と #仕事/会議"));
        assert_eq!(n, 1);
        // 大文字・小文字は区別しない（タグ欄は 1 行にまとめている。Electron 版の tags.js の isRenameTarget）
        assert_eq!(
            rename_tag_in_body("#Todo と #todo と #TODO", "todo", "done", true),
            Some(("#done と #done と #done".to_owned(), 3))
        );
        // 子のタグは、親の部分だけを入れ替える（子の部分の書き方は残す）
        assert_eq!(
            rename_tag_in_body("#Infra/DB と #infra", "infra", "infrastructure", true),
            Some(("#infrastructure/DB と #infrastructure".to_owned(), 2))
        );
    }

    #[test]
    fn renames_tags_in_frontmatter() {
        let raw = "title: 仕事\ntags: [仕事, \"仕事/会議\", 私用]\nother: 仕事";
        let (out, n) = rename_tag_in_frontmatter(raw, "仕事", "業務", true).unwrap();
        // 書き換えた tags は `tags: [a, b]` の 1 行にそろえる（Electron 版の withMetaTags。引用符は外れる）
        assert_eq!(
            out,
            "title: 仕事\ntags: [業務, 業務/会議, 私用]\nother: 仕事"
        );
        assert_eq!(n, 2);
        // 同じ名前にすれば、書き換えずに数えるだけ（確認の画面の「か所」）
        assert_eq!(
            rename_tag_in_frontmatter(raw, "仕事", "仕事", true),
            Some((raw.to_owned(), 2))
        );
        let raw = "tags:\n  - 仕事\n  - '#仕事'\n  - 仕事場\nstatus: active\n  - 仕事";
        // 箇条書きも 1 行にし、同じ名前になったものは 1 つにまとめる
        let (out, n) = rename_tag_in_frontmatter(raw, "仕事", "業務", false).unwrap();
        assert_eq!(out, "tags: [業務, 仕事場]\nstatus: active\n  - 仕事");
        assert_eq!(n, 2);
        assert_eq!(
            rename_tag_in_frontmatter("tags: a, b", "c", "d", true),
            None
        );
        assert_eq!(
            rename_tag_in_frontmatter("tags: a, b", "b", "c", true),
            Some(("tags: [a, c]".to_owned(), 1))
        );
        // tags が無ければ tag を読む（vault.rs の meta_tags_value と同じ）
        assert_eq!(
            rename_tag_in_frontmatter("tag: 仕事", "仕事", "業務", true),
            Some(("tags: [業務]".to_owned(), 1))
        );
        // 大文字・小文字は区別せず、変えた後に同じ名前になったものは 1 つにまとめる
        assert_eq!(
            rename_tag_in_frontmatter("tags: [Todo, todo]", "todo", "done", true),
            Some(("tags: [done]".to_owned(), 2))
        );
    }

    #[test]
    fn tags_of_text_reads_frontmatter_then_body() {
        assert_eq!(
            tags_of_text(
                Some(
                    "title: x
tag: 仕事, 私用"
                ),
                "#新しい #仕事 #Work"
            ),
            ["仕事", "私用", "新しい", "Work"]
        );
        assert_eq!(
            tags_of_text(
                Some(
                    "tags: [a]
tag: b"
                ),
                "#c"
            ),
            ["a", "c"]
        );
        // 保存していない新しいメモ（frontmatter が無い）も、本文のタグを出す
        assert_eq!(tags_of_text(None, "#新しい"), ["新しい"]);
    }

    #[test]
    fn basic_tags() {
        assert_eq!(
            body_tags("#手順 #infra/db #2026年度"),
            ["手順", "infra/db", "2026年度"]
        );
    }

    #[test]
    fn needs_space_or_punct_before() {
        assert!(body_tags("a#b").is_empty());
        assert_eq!(body_tags("(#a)、#b。#c,#d"), ["a", "b", "c", "d"]);
        assert_eq!(body_tags("x\n#y"), ["y"]);
        // 全角空白も空白として扱う
        assert_eq!(body_tags("x　#z"), ["z"]);
    }

    #[test]
    fn excluded_names() {
        assert!(body_tags("#1 #fff #1e1e1e #abcdef80 #cafe #a/").is_empty());
        // 12a は 3 桁の 16 進数なので色コード扱い。12x は 16 進数ではないのでタグ
        assert_eq!(body_tags("#coffee #12a #12x"), ["coffee", "12x"]);
    }

    #[test]
    fn heading_is_not_a_tag() {
        // 「# 見出し」は # の後が空白なのでタグにならない
        assert!(body_tags("# 見出し\n## 小見出し").is_empty());
    }

    #[test]
    fn code_is_excluded() {
        let s = "#ok `#inline`\n```\n#a\n#b\n```\n#after";
        assert_eq!(body_tags(s), ["ok", "after"]);
    }

    #[test]
    fn ranges_point_to_hash() {
        let s = "あ #タグ x";
        let r = &tag_ranges(s)[0];
        assert_eq!(&s[r.start..r.end], "#タグ");
    }

    /// 本文の `&` はタグの字（編集欄・一覧・タグの欄は本文に当てるので、#a&b は 1 つのタグ。R100）。< > " ' の前で切る
    #[test]
    fn ampersand_is_part_of_a_tag() {
        assert_eq!(
            body_tags("#a&b と #c<d と #e\"f と #g'h"),
            ["a&b", "c", "e", "g"]
        );
    }

    #[test]
    fn duplicates_removed_in_order() {
        assert_eq!(body_tags("#b #a #b"), ["b", "a"]);
    }

    #[test]
    fn meta_tag_forms() {
        assert_eq!(meta_tags("[a, b]"), ["a", "b"]);
        assert_eq!(meta_tags("a, \"b\" #c"), ["a", "b", "c"]);
        assert_eq!(meta_tags("x, 123, fff"), ["x"]);
        assert!(meta_tags("").is_empty());
    }

    #[test]
    fn hierarchical_match() {
        assert!(tag_matches("infra/db", "infra"));
        assert!(tag_matches("Infra", "infra"));
        assert!(!tag_matches("infrastructure", "infra"));
        assert!(!tag_matches("infra", "infra/db"));
    }

    #[test]
    fn tag_name_check() {
        assert!(is_tag_name("手順"));
        assert!(!is_tag_name("a b"));
        assert!(!is_tag_name("fff"));
    }

    // ---- 性質（Electron 版の test/renderer/properties.js の「タグの改名」。docs/parity-random.md） ----
    //   本文を部品から組み立て、書き換えた後の本文を部品ごとに予想して、実際と比べる（モデルと比べるテスト）

    const FROM: &str = "元タグ";
    const TO: &str = "改名後";

    /// 組み立てた本文と、改名した後の予想（対象だけ・子も）と、変わる数
    struct Body {
        src: String,
        renamed: String,
        child: String,
        count: usize,
        child_count: usize,
    }

    fn body(r: &mut crate::seeded::Rng) -> Body {
        // （元の本文, 改名した後, 子も改名した後）。# と ` は語に使わない（タグ・コードは部品として別に作る）。
        // ~ も使わない（行頭の ~~~ がコードの囲みになる）
        const WORD: &[&str] = &[
            "a", "b", "c", "X", "Y", "Z", "0", "1", "2", "あ", "い", "う", "漢", "字", "（", "）",
            "、", "。", ".", ",", "!", "?", "/", "-", "_", "*",
        ];
        let fixed = [
            (format!("#{FROM}"), format!("#{TO}"), format!("#{TO}")), // 対象のタグ
            (
                format!("#{FROM}/子"),
                format!("#{FROM}/子"),
                format!("#{TO}/子"),
            ), // 子のタグ（子も変えるときだけ変わる）
            (
                format!("#{FROM}x"),
                format!("#{FROM}x"),
                format!("#{FROM}x"),
            ), // 名前の前半が同じだけの別のタグ
            (
                format!("`#{FROM}`"),
                format!("`#{FROM}`"),
                format!("`#{FROM}`"),
            ), // インラインコードの中
            (
                format!("`a #{FROM}`"),
                format!("`a #{FROM}`"),
                format!("`a #{FROM}`"),
            ), // コードの中で、# の前が空白
            (
                format!("a#{FROM}"),
                format!("a#{FROM}"),
                format!("a#{FROM}"),
            ), // 語の途中の # はタグではない
            ("#123".into(), "#123".into(), "#123".into()),            // 数字だけはタグではない
        ];
        let mut b = Body {
            src: String::new(),
            renamed: String::new(),
            child: String::new(),
            count: 0,
            child_count: 0,
        };
        for _ in 0..r.below(10) {
            let (src, renamed, child) = if r.one_in(2) {
                let w: String = (0..1 + r.below(6)).map(|_| *r.pick(WORD)).collect();
                (w.clone(), w.clone(), w)
            } else {
                r.pick(&fixed).clone()
            };
            let sep = *r.pick(&[" ", "\n", "　"]);
            b.count += usize::from(src != renamed);
            b.child_count += usize::from(src != child);
            b.src += &(src + sep);
            b.renamed += &(renamed + sep);
            b.child += &(child + sep);
        }
        b
    }

    /// 改名した本文（変わらなければ元のまま）と数
    fn rename(src: &str, from: &str, to: &str, children: bool) -> (String, usize) {
        rename_tag_in_body(src, from, to, children).unwrap_or_else(|| (src.to_owned(), 0))
    }

    #[test]
    fn タグの改名は_対象のタグだけが変わり_コード_別のタグ_タグでない_シャープは変わらない() {
        crate::seeded::for_each_seed(0, 500, |r| {
            let b = body(r);
            let got = rename(&b.src, FROM, TO, false);
            (got == (b.renamed.clone(), b.count))
                .then_some(())
                .ok_or(format!(
                    "{:?} が {got:?} になった（予想 {:?}・{} か所）",
                    b.src, b.renamed, b.count
                ))
        });
    }

    #[test]
    fn タグの改名は_子のタグも変えるときは_子のタグの親の部分も変わる() {
        crate::seeded::for_each_seed(0, 500, |r| {
            let b = body(r);
            let got = rename(&b.src, FROM, TO, true);
            (got == (b.child.clone(), b.child_count))
                .then_some(())
                .ok_or(format!(
                    "{:?} が {got:?} になった（予想 {:?}・{} か所）",
                    b.src, b.child, b.child_count
                ))
        });
    }

    #[test]
    fn タグを改名して戻すと元の本文になり_改名後の本文に元の名前のタグは残らない() {
        crate::seeded::for_each_seed(0, 500, |r| {
            let b = body(r);
            let (once, _) = rename(&b.src, FROM, TO, false);
            if body_tags(&once)
                .iter()
                .any(|t| t.to_lowercase() == FROM.to_lowercase())
            {
                return Err(format!(
                    "{:?} を改名した {once:?} に、元の名前のタグが残った",
                    b.src
                ));
            }
            // 元の本文に TO が無い（部品に入れていない）ので、戻すと元どおりになるはず
            let (back, _) = rename(&once, TO, FROM, false);
            (back == b.src)
                .then_some(())
                .ok_or(format!("{:?} を改名して戻すと {back:?} になった", b.src))
        });
    }
}
