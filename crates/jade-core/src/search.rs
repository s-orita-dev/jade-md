//! サイドバーの検索の書き方を、条件にする。
//!
//! Electron 版の `renderer/list.js`（`parseQuery`・`matches`）と同じ書き方を受け付ける。
//!
//! | 書き方 | 意味 |
//! | --- | --- |
//! | `A B` | A と B の両方を含む |
//! | `A OR B` / `A \| B` | A か B を含む |
//! | `-A` | A を含まない |
//! | `"A B"` | 語句そのまま |
//! | `folder:` `tag:` `#名前` `title:` `code:` `lang:` `status:` | 対象を絞る |
//! | `/正規表現/` `/…/i` | 正規表現（フラグは i・m・s・u） |
//!
//! **Electron 版との違い**: 正規表現は Rust の `regex` crate で解釈する。先読み・後読み・後方参照は
//! 使えない（`QueryError` として知らせる）。`\w` などは Unicode の文字にも一致する。

use crate::i18n::tf;
use std::sync::LazyLock;

use regex::{Regex, RegexBuilder};

static TOKEN_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)-?(?:(?:folder|tag|title|code|lang|status):)?"[^"]*"?|\S+"#)
        .expect("固定の正規表現")
});
static FIELD_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(folder|tag|title|code|lang|status):").expect("固定の正規表現")
});
static FIELD_PREFIX_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^(?:[a-z]+:|#)").expect("固定の正規表現"));
static REGEX_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^/(.+)/([imsu]*)$").expect("固定の正規表現"));

/// 条件の対象
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    /// フォルダ・タイトル・本文のどれか
    All,
    Folder,
    Tag,
    Title,
    Code,
    Lang,
    Status,
    Regex,
}

/// 条件 1 つ
#[derive(Debug, Clone)]
pub struct Cond {
    /// 語（小文字）。正規表現のときは書いたままの文字
    pub term: String,
    /// 含まないことを求めるか（`-A`）
    pub neg: bool,
    pub field: Field,
    /// `field` が `Regex` のときの正規表現
    pub regex: Option<Regex>,
}

/// 条件にできなかった語
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueryError {
    pub text: String,
    pub detail: String,
}

/// 検索の条件。`groups` のどれか 1 つの組の、すべての条件を満たせば一致
#[derive(Debug, Clone, Default)]
pub struct Query {
    pub groups: Vec<Vec<Cond>>,
    pub errors: Vec<QueryError>,
}

impl Query {
    /// 検索欄の文字を条件にする
    pub fn parse(q: &str) -> Query {
        let mut groups: Vec<Vec<Cond>> = vec![Vec::new()];
        let mut errors = Vec::new();
        for raw in TOKEN_RE.find_iter(q.trim()).map(|m| m.as_str()) {
            if raw == "OR" || raw == "|" {
                groups.push(Vec::new());
                continue;
            }
            let neg = raw.chars().count() > 1 && raw.starts_with('-');
            let t = if neg { &raw[1..] } else { raw };
            let current = groups.last_mut().expect("groups は空にならない");

            if let Some(caps) = REGEX_RE.captures(t) {
                match build_regex(&caps[1], &caps[2]) {
                    Ok(re) => current.push(Cond {
                        term: t.to_owned(),
                        neg,
                        field: Field::Regex,
                        regex: Some(re),
                    }),
                    // 誤った正規表現は条件にしない。黙って捨てると「検索できた」と誤解するので、理由を返す
                    Err(e) => errors.push(QueryError {
                        text: tf!("正規表現が正しくありません: {t}", t = t),
                        detail: regex_detail(&e),
                    }),
                }
                continue;
            }

            let field = match FIELD_RE.captures(t) {
                Some(c) => field_of(&c[1].to_lowercase()),
                None if is_hash_tag(t) => Field::Tag,
                None => Field::All,
            };
            let t = if field == Field::All {
                t
            } else {
                &t[FIELD_PREFIX_RE.find(t).map_or(0, |m| m.end())..]
            };
            let t = t.strip_prefix('"').unwrap_or(t);
            let t = t.strip_suffix('"').unwrap_or(t).to_lowercase();
            if !t.is_empty() {
                current.push(Cond {
                    term: t,
                    neg,
                    field,
                    regex: None,
                });
            }
        }
        groups.retain(|g| !g.is_empty());
        Query { groups, errors }
    }

    /// 条件が無い（すべてのメモが一致する）か
    pub fn is_empty(&self) -> bool {
        self.groups.is_empty()
    }

    /// メモ以外のファイル（画像など）の名前 `name`（拡張子を含む）が、条件に合うか。中身は読んでいないので、
    /// ふつうの語・`title:` の条件を名前がすべて満たせば合う。中身を見る条件（`tag:` など）があれば合わない
    /// （Electron 版の renderer/list.js 262〜268 行の fileMatches）
    pub fn matches_file_name(&self, name: &str) -> bool {
        let name = name.to_lowercase();
        self.groups.iter().any(|g| {
            g.iter().all(|c| {
                matches!(c.field, Field::All | Field::Title) && name.contains(&c.term) != c.neg
            })
        })
    }
}

/// `#名前` の形か（JS: /^#[^#\s]/）
fn is_hash_tag(t: &str) -> bool {
    let mut chars = t.chars();
    chars.next() == Some('#') && chars.next().is_some_and(|c| c != '#' && !c.is_whitespace())
}

fn field_of(name: &str) -> Field {
    match name {
        "folder" => Field::Folder,
        "tag" => Field::Tag,
        "title" => Field::Title,
        "code" => Field::Code,
        "lang" => Field::Lang,
        "status" => Field::Status,
        _ => Field::All,
    }
}

/// 誤った正規表現の理由を 1 行にする。regex の文は「regex parse error:」・パターン・「^」の印・「error: 理由」を
/// 行に分けて並べるので、理由の行だけを使う。その形でなければ、行をつないで 1 行にする（検索欄の吹き出しに出すため。list.js 614 行）
fn regex_detail(e: &regex::Error) -> String {
    let text = e.to_string();
    text.lines()
        .rev()
        .find_map(|l| l.trim().strip_prefix("error: "))
        .map(str::to_owned)
        .unwrap_or_else(|| text.lines().map(str::trim).collect::<Vec<_>>().join(" "))
}

fn build_regex(pattern: &str, flags: &str) -> Result<Regex, regex::Error> {
    RegexBuilder::new(pattern)
        .case_insensitive(flags.contains('i'))
        .multi_line(flags.contains('m'))
        .dot_matches_new_line(flags.contains('s'))
        .build()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn summary(q: &Query) -> Vec<Vec<(String, bool, Field)>> {
        q.groups
            .iter()
            .map(|g| g.iter().map(|c| (c.term.clone(), c.neg, c.field)).collect())
            .collect()
    }

    #[test]
    fn file_names_match_plain_and_title_terms_only() {
        let hit = |q: &str| Query::parse(q).matches_file_name("Flow.SVG");
        assert!(hit("flow"));
        assert!(hit("title:svg"));
        assert!(hit("-xlsx flow"));
        assert!(hit("xlsx OR flow"));
        assert!(!hit("flow -svg"));
        assert!(!hit("集計"));
        // 中身を見る条件があれば出さない（含まない条件でも）
        assert!(!hit("flow tag:x"));
        assert!(!hit("flow -tag:x"));
        assert!(!hit("folder:flow"));
    }

    #[test]
    fn and_or_neg() {
        let q = Query::parse("A b OR -c | d");
        assert_eq!(
            summary(&q),
            vec![
                vec![
                    ("a".into(), false, Field::All),
                    ("b".into(), false, Field::All)
                ],
                vec![("c".into(), true, Field::All)],
                vec![("d".into(), false, Field::All)],
            ]
        );
    }

    #[test]
    fn quoted_phrase_and_fields() {
        let q = Query::parse(r#""A B" title:"x y" TAG:infra #db -status:done lang:SQL"#);
        assert_eq!(
            summary(&q),
            vec![vec![
                ("a b".into(), false, Field::All),
                ("x y".into(), false, Field::Title),
                ("infra".into(), false, Field::Tag),
                ("db".into(), false, Field::Tag),
                ("done".into(), true, Field::Status),
                ("sql".into(), false, Field::Lang),
            ]]
        );
    }

    #[test]
    fn lone_minus_and_unknown_field() {
        let q = Query::parse("- foo:bar ##x");
        assert_eq!(
            summary(&q),
            vec![vec![
                ("-".into(), false, Field::All),
                ("foo:bar".into(), false, Field::All),
                ("##x".into(), false, Field::All),
            ]]
        );
    }

    #[test]
    fn regex_terms() {
        let q = Query::parse(r"/err\d+/i -/^tmp/");
        assert!(q.errors.is_empty());
        let g = &q.groups[0];
        assert_eq!(g[0].field, Field::Regex);
        assert!(g[0].regex.as_ref().unwrap().is_match("ERR42"));
        assert!(g[1].neg);
    }

    #[test]
    fn invalid_regex_is_reported() {
        let q = Query::parse("/(/ ok");
        assert_eq!(q.errors.len(), 1);
        assert_eq!(summary(&q), vec![vec![("ok".into(), false, Field::All)]]);
    }

    #[test]
    fn invalid_regex_detail_is_one_line() {
        // 理由は検索欄の吹き出しに 1 行で出す（Electron 版の list.js 614 行。JS のエラーの文は 1 行）。
        // regex の文は、パターンと「^」の印を何行も並べた形なので、最後の「error: 」の行だけを使う
        let q = Query::parse("/[/");
        assert_eq!(q.errors[0].detail, "unclosed character class");
    }

    #[test]
    fn empty_query() {
        assert!(Query::parse("   ").is_empty());
        assert!(Query::parse("OR").is_empty());
    }
}
