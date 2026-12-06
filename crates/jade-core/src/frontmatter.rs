//! frontmatter（ファイル先頭の `---` 〜 `---`）の読み取り。
//!
//! Electron 版の `main/vault.js` の `parseFile` と同じ規則で読む。
//! - `key: value` の単純な形と、値が空の key に続く箇条書き（`  - a`）を読む。箇条書きは `"a, b"` にまとめる
//! - 書き戻すときに元の形を崩さないよう、元の文字（`raw`）をそのまま残す
//! - key に使える文字は ASCII の英数字・`_`・`-`（JS の `\w` は ASCII のみのため）

use std::sync::LazyLock;

use regex::Regex;

// JS: /^---\n([\s\S]*?)\n---\n?/ 。閉じの `---` の後ろに文字が続いても閉じとみなす点も同じにする
static BLOCK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s)\A---\n(.*?)\n---\n?").expect("固定の正規表現"));
static KEY_VALUE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^([A-Za-z0-9_-]+):\s*(.*)$").expect("固定の正規表現"));
static LIST_ITEM: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s+-\s*(.*)$").expect("固定の正規表現"));

/// 読み取った frontmatter
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Frontmatter {
    /// `---` に囲まれた元の文字（frontmatter が無ければ `None`）
    pub raw: Option<String>,
    /// 読み取った項目（書かれた順。同じ key が複数あれば後のもので上書きする）
    fields: Vec<(String, String)>,
}

impl Frontmatter {
    /// 元の文字と項目から作る（Node から渡されたメモなど、読み取り済みの値から作るとき）。
    /// 同じ key が複数あれば後のものを使う
    pub fn from_parts(
        raw: Option<String>,
        fields: impl IntoIterator<Item = (String, String)>,
    ) -> Self {
        let mut fm = Self {
            raw,
            fields: Vec::new(),
        };
        for (k, v) in fields {
            fm.set(&k, v);
        }
        fm
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.fields
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    pub fn fields(&self) -> &[(String, String)] {
        &self.fields
    }

    fn set(&mut self, key: &str, value: String) {
        match self.fields.iter_mut().find(|(k, _)| k == key) {
            Some((_, v)) => *v = value,
            None => self.fields.push((key.to_owned(), value)),
        }
    }
}

/// 先頭と末尾の引用符を 1 つずつ外す（JS: `.replace(/^["']|["']$/g, '')`）
pub(crate) fn strip_quotes(s: &str) -> &str {
    let s = s.strip_prefix(['"', '\'']).unwrap_or(s);
    s.strip_suffix(['"', '\'']).unwrap_or(s)
}

/// frontmatter の元の文字の、`status:` の行だけを書き換える（Electron 版の withMetaStatus と同じ）。
/// `key` が None なら `status` の行を消す。同じ項目が 2 回書かれていれば 1 つにまとめ、無ければ末尾に足す。
/// ほかの項目と、書いた形・並びは崩さない。項目が無くなったら None（frontmatter ごと消す）
pub fn with_status(raw: Option<&str>, key: Option<&str>) -> Option<String> {
    let line = key.map(|k| format!("status: {k}"));
    let Some(raw) = raw else {
        return line;
    };
    let mut out: Vec<String> = Vec::new();
    let mut replaced = false;
    for l in raw.split('\n') {
        if l.starts_with("status:") {
            if !replaced && let Some(line) = &line {
                out.push(line.clone());
            }
            replaced = true;
            continue;
        }
        out.push(l.to_owned());
    }
    if !replaced && let Some(line) = line {
        out.push(line);
    }
    let text = out.join("\n");
    (!text.trim().is_empty()).then_some(text)
}

/// frontmatter の元の文字の、`tags:`（`tag:`）の行とその下の箇条書き（`  - a`）を、
/// `tags: [a, b]` の 1 行にする（Electron 版の withMetaTags と同じ）。`tags` が空なら行を消す。
/// 無ければ末尾に足す。ほかの項目と、書いた形・並びは崩さない。項目が無くなったら None（frontmatter ごと消す）
pub fn with_tags(raw: Option<&str>, tags: &[String]) -> Option<String> {
    let line = (!tags.is_empty()).then(|| format!("tags: [{}]", tags.join(", ")));
    let Some(raw) = raw else {
        return line;
    };
    let mut out: Vec<String> = Vec::new();
    let mut replaced = false;
    let mut in_list = false;
    for l in raw.split('\n') {
        if in_list && LIST_ITEM.is_match(l) {
            continue;
        }
        in_list = false;
        if l.starts_with("tags:") || l.starts_with("tag:") {
            if !replaced && let Some(line) = &line {
                out.push(line.clone());
            }
            replaced = true;
            in_list = true;
            continue;
        }
        out.push(l.to_owned());
    }
    if !replaced && let Some(line) = line {
        out.push(line);
    }
    let text = out.join("\n");
    (!text.trim().is_empty()).then_some(text)
}

/// 文字列（LF にそろえたもの）を frontmatter と本文に分ける
pub fn parse(text: &str) -> (Frontmatter, &str) {
    let Some(caps) = BLOCK.captures(text) else {
        return (Frontmatter::default(), text);
    };
    let raw = caps.get(1).map_or("", |m| m.as_str());
    let body = &text[caps.get(0).map_or(0, |m| m.end())..];
    (parse_raw(raw), body)
}

/// `---` に囲まれた元の文字を読む
pub(crate) fn parse_raw(raw: &str) -> Frontmatter {
    let mut fm = Frontmatter {
        raw: Some(raw.to_owned()),
        fields: Vec::new(),
    };
    let mut list_key: Option<String> = None; // 値が空の key（この後の箇条書きを値にする）
    for line in raw.split('\n') {
        if let Some(kv) = KEY_VALUE.captures(line) {
            let value = kv[2].trim();
            fm.set(&kv[1], value.to_owned());
            list_key = value.is_empty().then(|| kv[1].to_owned());
        } else if let (Some(item), Some(key)) = (LIST_ITEM.captures(line), list_key.as_deref()) {
            let value = strip_quotes(item[1].trim());
            let joined = match fm.get(key) {
                Some(cur) if !cur.is_empty() => format!("{cur}, {value}"),
                _ => value.to_owned(),
            };
            fm.set(key, joined);
        }
    }
    fm
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_frontmatter() {
        let (fm, body) = parse("# 見出し\n本文");
        assert_eq!(fm, Frontmatter::default());
        assert_eq!(body, "# 見出し\n本文");
    }

    #[test]
    fn key_values_and_body() {
        let (fm, body) = parse("---\ntitle: 議事録\nstatus: active\n---\n本文\n");
        assert_eq!(fm.get("title"), Some("議事録"));
        assert_eq!(fm.get("status"), Some("active"));
        assert_eq!(fm.raw.as_deref(), Some("title: 議事録\nstatus: active"));
        assert_eq!(body, "本文\n");
    }

    #[test]
    fn list_items_are_joined() {
        let (fm, _) = parse("---\ntags:\n  - a\n  - \"b\"\nother: x\n  - ignored\n---\n");
        assert_eq!(fm.get("tags"), Some("a, b"));
        assert_eq!(fm.get("other"), Some("x"));
    }

    #[test]
    fn status_line_is_rewritten_in_place() {
        assert_eq!(
            with_status(None, Some("done")).as_deref(),
            Some("status: done")
        );
        assert_eq!(with_status(None, None), None);
        assert_eq!(
            with_status(Some("a: 1\nstatus: active\nb: 2"), Some("done")).as_deref(),
            Some("a: 1\nstatus: done\nb: 2")
        );
        assert_eq!(
            with_status(Some("status: a\nx: 1\nstatus: b"), Some("on-hold")).as_deref(),
            Some("status: on-hold\nx: 1")
        );
        assert_eq!(
            with_status(Some("a: 1"), Some("active")).as_deref(),
            Some("a: 1\nstatus: active")
        );
        assert_eq!(
            with_status(Some("a: 1\nstatus: x"), None).as_deref(),
            Some("a: 1")
        );
        assert_eq!(with_status(Some("status: x"), None), None);
    }

    #[test]
    fn tags_line_is_rewritten_in_place() {
        let t = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(with_tags(None, &t(&["a"])).as_deref(), Some("tags: [a]"));
        assert_eq!(with_tags(None, &[]), None);
        // 箇条書きの形も 1 行にまとめ、ほかの項目の並びは崩さない
        assert_eq!(
            with_tags(
                Some("created: 1\ntags:\n  - a\n  - b\nstatus: done"),
                &t(&["a", "b", "c"])
            )
            .as_deref(),
            Some("created: 1\ntags: [a, b, c]\nstatus: done")
        );
        // tag: も同じ。2 回書かれていれば 1 つに
        assert_eq!(
            with_tags(Some("tag: x\na: 1\ntags: y"), &t(&["x"])).as_deref(),
            Some("tags: [x]\na: 1")
        );
        assert_eq!(
            with_tags(Some("a: 1"), &t(&["新規"])).as_deref(),
            Some("a: 1\ntags: [新規]")
        );
        // 最後のタグを外すと行を消す。項目が無くなれば frontmatter ごと消す
        assert_eq!(
            with_tags(Some("a: 1\ntags: [x]"), &[]).as_deref(),
            Some("a: 1")
        );
        assert_eq!(with_tags(Some("tags: [x]"), &[]), None);
        // 書き直した結果を読むと、同じタグになる
        let raw = with_tags(Some("tags:\n  - 古い"), &t(&["a", "b"])).unwrap();
        let (fm, _) = parse(&format!("---\n{raw}\n---\n"));
        assert_eq!(fm.get("tags"), Some("[a, b]"));
    }

    #[test]
    fn from_parts_dedups_keys() {
        let fm = Frontmatter::from_parts(
            Some("a: 1".into()),
            [
                ("a".into(), "1".into()),
                ("b".into(), "2".into()),
                ("a".into(), "3".into()),
            ],
        );
        assert_eq!(fm.get("a"), Some("3"));
        assert_eq!(fm.fields().len(), 2);
    }

    #[test]
    fn duplicate_key_takes_last() {
        let (fm, _) = parse("---\nstatus: active\nstatus: done\n---\n");
        assert_eq!(fm.get("status"), Some("done"));
        assert_eq!(fm.fields().len(), 1);
    }

    #[test]
    fn non_ascii_key_is_not_read() {
        // JS の \w は ASCII のみ
        let (fm, _) = parse("---\n名前: 値\n---\n");
        assert_eq!(fm.get("名前"), None);
        assert!(fm.raw.is_some());
    }

    #[test]
    fn unclosed_block_is_body() {
        let text = "---\ntitle: x\n本文";
        let (fm, body) = parse(text);
        assert!(fm.raw.is_none());
        assert_eq!(body, text);
    }

    #[test]
    fn empty_block_needs_a_blank_line() {
        // JS の正規表現と同じく、"---\n---\n" は frontmatter にならない
        assert!(parse("---\n---\n").0.raw.is_none());
        assert_eq!(parse("---\n\n---\nx").0.raw.as_deref(), Some(""));
    }
}
