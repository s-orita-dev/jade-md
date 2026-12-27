//! 読み込んだメモの集まり。検索・タグの集計・`[[リンク]]` の解決・バックリンクを受け持つ。
//!
//! メモごとに、検索に使う小文字の文字・タグ・コードブロック・リンクを最初に 1 回だけ求めておく
//! （Electron 版は、メモごとに WeakMap で覚えておく作り。ここでは作るときにまとめて並列に求める）。

use std::collections::{HashMap, HashSet};

use rayon::prelude::*;

use crate::frontmatter::Frontmatter;
use crate::links::{self, WikiLink, target_matches, title_of};
use crate::markdown::{code_blocks, mask_code};
use crate::search::{Cond, Field, Query};
use crate::status::Status;
use crate::tags::{self, dedup, meta_tags, tag_matches};

/// メモ 1 件
#[derive(Debug, Clone, PartialEq)]
pub struct Memo {
    /// 仮想パス（`ルート名/サブフォルダ/タイトル.md`）
    pub file: String,
    /// 入っているフォルダの仮想パス
    pub folder: String,
    /// タイトル（ファイル名から拡張子を除いたもの）
    pub title: String,
    /// 本文（frontmatter を除く。LF）
    pub body: String,
    pub meta: Frontmatter,
    /// 更新日時（UNIX 時刻のミリ秒。Node の mtimeMs と同じ）
    pub updated_ms: f64,
    /// UTF-8 として読めない部分があったか
    pub broken: bool,
}

impl Memo {
    /// frontmatter の tags（無ければ tag）の値
    fn meta_tags_value(&self) -> Option<&str> {
        self.meta.get("tags").or_else(|| self.meta.get("tag"))
    }
}

/// メモから求めておく値
#[derive(Debug, Clone)]
struct Derived {
    /// `フォルダ タイトル 本文` を小文字にしたもの（条件の対象が「すべて」のとき）
    lower_all: String,
    lower_title: String,
    lower_folder: String,
    /// タグと、そのメモの中で書いた回数（本文の #タグ の数 ＋ frontmatter にあれば 1）
    tag_counts: Vec<(String, usize)>,
    /// コードブロックの中身を小文字にしてつないだもの
    lower_code: String,
    /// コードブロックの言語名（小文字）
    langs: HashSet<String>,
    links: Vec<WikiLink>,
    status: Option<Status>,
}

impl Derived {
    fn new(m: &Memo) -> Self {
        let masked = mask_code(&m.body);
        // タグ: frontmatter → 本文の順（Electron 版の cachedTags と同じ）
        let mut counts: Vec<(String, usize)> =
            dedup(m.meta_tags_value().map(meta_tags).unwrap_or_default())
                .into_iter()
                .map(|t| (t, 1))
                .collect();
        for r in tags::tag_ranges_in_masked(&m.body, &masked) {
            match counts.iter_mut().find(|(t, _)| *t == r.tag) {
                Some((_, n)) => *n += 1,
                None => counts.push((r.tag, 1)),
            }
        }
        let blocks = code_blocks(&m.body);
        let lower_code = blocks
            .iter()
            .map(|b| &m.body[b.content.clone()])
            .collect::<Vec<_>>()
            .join("\n")
            .to_lowercase();
        let langs = blocks
            .iter()
            .filter_map(|b| b.lang.as_deref())
            .map(str::to_lowercase)
            .collect();
        Self {
            lower_all: format!("{} {} {}", m.folder, m.title, m.body).to_lowercase(),
            lower_title: m.title.to_lowercase(),
            lower_folder: m.folder.to_lowercase(),
            tag_counts: counts,
            lower_code,
            langs,
            links: links::wiki_links_in_masked(&m.body, &masked),
            status: m.meta.get("status").and_then(Status::parse),
        }
    }
}

/// あるメモへのバックリンク（リンクしているメモと、その行）
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Backlink {
    /// リンクしているメモの番号
    pub source: usize,
    /// リンクのある行の先頭の位置（バイト。同じ行は 1 回だけ）
    pub line_starts: Vec<usize>,
}

/// タグの集計 1 行
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagSummary {
    pub tag: String,
    /// そのタグが付いたメモの数
    pub memos: usize,
    /// 書いた回数の合計
    pub uses: usize,
}

/// 読み込んだメモの集まり
#[derive(Debug, Default)]
pub struct Vault {
    memos: Vec<Memo>,
    derived: Vec<Derived>,
    /// リンク先のメモ名（小文字）→ [(リンクしているメモ, そのメモの links の番号)]
    links_by_name: HashMap<String, Vec<(usize, usize)>>,
    /// タイトル（小文字）→ メモの番号（仮想パスの順）。リンクの解決に使う
    by_title: HashMap<String, Vec<usize>>,
    /// 仮想パス（小文字）→ メモの番号。同じものが複数あれば、仮想パスの順で先のもの
    by_file: HashMap<String, usize>,
}

/// 検索の語に一致した本文の行（`Vault::hit_lines` の結果）
#[derive(Debug, Default, PartialEq, Eq)]
pub struct HitLines {
    /// 一致した行の行頭の位置（バイト）。本文の順で、先頭から指定の行数まで
    pub starts: Vec<usize>,
    /// 一致した行の数
    pub total: usize,
}

impl Vault {
    /// メモから作る。メモは仮想パスの順に並べ直す（同じ名前のメモが複数あるときの選び方を毎回同じにするため）
    pub fn new(mut memos: Vec<Memo>) -> Self {
        memos.sort_by(|a, b| a.file.cmp(&b.file));
        let derived: Vec<Derived> = memos.par_iter().map(Derived::new).collect();
        let mut links_by_name: HashMap<String, Vec<(usize, usize)>> = HashMap::new();
        for (i, d) in derived.iter().enumerate() {
            for (j, l) in d.links.iter().enumerate() {
                links_by_name
                    .entry(l.name.clone())
                    .or_default()
                    .push((i, j));
            }
        }
        let mut by_title: HashMap<String, Vec<usize>> = HashMap::new();
        let mut by_file: HashMap<String, usize> = HashMap::new();
        for (i, (m, d)) in memos.iter().zip(&derived).enumerate() {
            by_title.entry(d.lower_title.clone()).or_default().push(i);
            by_file.entry(m.file.to_lowercase()).or_insert(i);
        }
        Self {
            memos,
            derived,
            links_by_name,
            by_title,
            by_file,
        }
    }

    pub fn memos(&self) -> &[Memo] {
        &self.memos
    }

    pub fn len(&self) -> usize {
        self.memos.len()
    }

    pub fn is_empty(&self) -> bool {
        self.memos.is_empty()
    }

    /// 仮想パスからメモの番号を探す（大文字・小文字は区別しない。Windows のファイル名と同じ）。
    /// 大文字・小文字だけ違うメモが 2 つある（区別するフォルダ）ときは、同じ名前のものを選ぶ
    pub fn find(&self, file: &str) -> Option<usize> {
        // メモは仮想パスの順に並んでいる（new）
        self.memos
            .binary_search_by(|m| m.file.as_str().cmp(file))
            .ok()
            .or_else(|| self.by_file.get(&file.to_lowercase()).copied())
    }

    /// メモのタグ（frontmatter と本文。重複なし）
    /// （番号が範囲の外なら、無いものとして扱う。古い番号で引いても落ちないように）
    pub fn tags_of(&self, idx: usize) -> impl Iterator<Item = &str> {
        self.derived
            .get(idx)
            .into_iter()
            .flat_map(|d| d.tag_counts.iter().map(|(t, _)| t.as_str()))
    }

    pub fn status_of(&self, idx: usize) -> Option<Status> {
        self.derived.get(idx)?.status
    }

    /// メモの本文の `[[ ]]` リンク
    pub fn links_of(&self, idx: usize) -> &[WikiLink] {
        self.derived.get(idx).map_or(&[], |d| &d.links)
    }

    /// 条件に合うメモの番号（仮想パスの順）
    pub fn search(&self, query: &Query) -> Vec<usize> {
        if query.is_empty() {
            return (0..self.memos.len()).collect();
        }
        (0..self.memos.len())
            .into_par_iter()
            .filter(|&i| {
                query
                    .groups
                    .iter()
                    .any(|g| g.iter().all(|c| self.hit(i, c) != c.neg))
            })
            .collect()
    }

    fn hit(&self, i: usize, c: &Cond) -> bool {
        let m = &self.memos[i];
        let d = &self.derived[i];
        match c.field {
            Field::All => d.lower_all.contains(&c.term),
            Field::Folder => d.lower_folder.contains(&c.term),
            Field::Title => d.lower_title.contains(&c.term),
            Field::Tag => d.tag_counts.iter().any(|(t, _)| tag_matches(t, &c.term)),
            Field::Code => d.lower_code.contains(&c.term),
            Field::Lang => d.langs.contains(&c.term),
            Field::Status => d.status.is_some_and(|s| s.matches_query(&c.term)),
            Field::Regex => c
                .regex
                .as_ref()
                .is_some_and(|re| re.is_match(&m.title) || re.is_match(&m.body)),
        }
    }

    /// 検索の語に一致した本文の行。`starts` は先頭から `max` 行までの行頭の位置（バイト）、
    /// `total` は一致した行の数（「他 N 行」の N を出すため）。
    /// 語は「すべて」と code: の語・正規表現（除外の語は除く）。どれも本文の行に無ければ空
    pub fn hit_lines(&self, idx: usize, query: &Query, max: usize) -> HitLines {
        let mut out = HitLines::default();
        let conds: Vec<&Cond> = query
            .groups
            .iter()
            .flatten()
            .filter(|c| !c.neg && matches!(c.field, Field::All | Field::Code | Field::Regex))
            .collect();
        if conds.is_empty() {
            return out;
        }
        let body = &self.memos[idx].body;
        let mut start = 0;
        for line in body.split('\n') {
            // 行ごとに小文字にして比べる（本文全体を小文字にすると、文字によっては位置がずれるため）
            let lower = line.to_lowercase();
            let hit = conds.iter().any(|c| match &c.regex {
                Some(re) => re.is_match(line),
                None => lower.contains(&c.term),
            });
            if hit {
                if out.starts.len() < max {
                    out.starts.push(start);
                }
                out.total += 1;
            }
            start += line.len() + 1;
        }
        out
    }

    /// リンク先 `target`（`メモ名` か `フォルダ/メモ名`）のメモ。
    /// 同じ名前のメモが複数あれば、`from_folder`（リンクを書いたメモのフォルダ）にあるものを先に使う
    pub fn resolve_wiki(&self, target: &str, from_folder: &str) -> Option<usize> {
        let t = title_of(target).to_lowercase();
        if t.is_empty() {
            return None;
        }
        // 候補は、タイトルがリンク先の最後の部分と同じメモだけ（全メモを比べると、2 万件で 1 本に数 ms かかる）
        let last = t.rsplit('/').next().unwrap_or("");
        let candidates = self.by_title.get(last)?;
        let mut first = None;
        for &i in candidates {
            let m = &self.memos[i];
            if !target_matches(&t, &m.folder, &m.title) {
                continue;
            }
            if m.folder == from_folder {
                return Some(i);
            }
            first.get_or_insert(i);
        }
        first
    }

    /// `idx` のメモへのバックリンク（リンクしているメモのタイトル順）
    pub fn backlinks(&self, idx: usize) -> Vec<Backlink> {
        let target = &self.memos[idx];
        let Some(candidates) = self.links_by_name.get(&target.title.to_lowercase()) else {
            return Vec::new();
        };
        let mut by_source: Vec<Backlink> = Vec::new();
        for &(source, j) in candidates {
            if source == idx {
                continue;
            }
            let link = &self.derived[source].links[j];
            if self.resolve_wiki(&link.parsed.target, &self.memos[source].folder) != Some(idx) {
                continue;
            }
            match by_source.last_mut() {
                Some(b) if b.source == source => {
                    if b.line_starts.last() != Some(&link.line_start) {
                        b.line_starts.push(link.line_start);
                    }
                }
                _ => by_source.push(Backlink {
                    source,
                    line_starts: vec![link.line_start],
                }),
            }
        }
        // 並びは UI 側で日本語の読み順にする想定。ここでは単純な文字の順にしておく
        by_source.sort_by(|a, b| {
            self.memos[a.source]
                .title
                .cmp(&self.memos[b.source].title)
                .then(a.source.cmp(&b.source))
        });
        by_source
    }

    /// 全メモのタグの集計（メモの数の多い順、同数なら名前順）。
    /// 大文字・小文字の違うタグは別のタグとして数える（Electron 版の allTags と同じ）
    pub fn tag_summary(&self) -> Vec<TagSummary> {
        let mut count: HashMap<&str, (usize, usize)> = HashMap::new();
        for d in &self.derived {
            for (t, n) in &d.tag_counts {
                let c = count.entry(t.as_str()).or_default();
                c.0 += 1;
                c.1 += n;
            }
        }
        let mut out: Vec<TagSummary> = count
            .into_iter()
            .map(|(tag, (memos, uses))| TagSummary {
                tag: tag.to_owned(),
                memos,
                uses,
            })
            .collect();
        // 件数の多い順、同じなら読み順（Electron 版の tags.js 134 行の localeCompare(b, 'ja')）
        out.sort_by(|a, b| {
            b.memos
                .cmp(&a.memos)
                .then_with(|| crate::collate::compare_text(&a.tag, &b.tag))
        });
        out
    }

    /// タグの木（サイドバーのタグ欄。Electron 版の tagTree と同じ）。
    /// - `親/子` は親の下に子を並べる。親のタグを書いていなくても親の節を作る（`own` が false）
    /// - `count` は、そのタグか、その下のタグが付いたメモの数
    /// - 大文字・小文字の違いは同じタグにまとめ、名前は最初に見つかった書き方を使う
    /// - 読み順（数は数として比べる。基の字が同じものは先に見つかった順）
    pub fn tag_tree(&self) -> Vec<TagNode> {
        #[derive(Default)]
        struct Building {
            name: String,
            path: String,
            memos: HashSet<usize>,
            own: bool,
            /// 見つかった順（同じとみなす名前の並び。Electron 版は Map の入れた順を JS の sort が保つ）
            first: usize,
            children: HashMap<String, Building>,
        }
        let mut top: HashMap<String, Building> = HashMap::new();
        let mut seq = 0;
        for (i, d) in self.derived.iter().enumerate() {
            for (tag, _) in &d.tag_counts {
                let mut level = &mut top;
                // 親の節の名前（最初に見つかった書き方）に、この段の名前をつなげる（Electron 版と同じ）
                let mut parent_path = String::new();
                let parts: Vec<&str> = tag.split('/').filter(|p| !p.is_empty()).collect();
                for (k, part) in parts.iter().enumerate() {
                    let node = level
                        .entry(part.to_lowercase())
                        .or_insert_with(|| Building {
                            name: (*part).to_owned(),
                            path: if parent_path.is_empty() {
                                (*part).to_owned()
                            } else {
                                format!("{parent_path}/{part}")
                            },
                            first: {
                                seq += 1;
                                seq
                            },
                            ..Default::default()
                        });
                    node.memos.insert(i);
                    if k + 1 == parts.len() {
                        node.own = true;
                    }
                    parent_path = node.path.clone();
                    level = &mut node.children;
                }
            }
        }
        fn finish(level: HashMap<String, Building>) -> Vec<TagNode> {
            let mut level: Vec<Building> = level.into_values().collect();
            // 読み順で、数は数として比べる（Electron 版の tags.js 154・182 行の Intl.Collator('ja', numeric, base)）
            level.sort_by(|a, b| {
                crate::collate::compare_base(&a.name, &b.name).then(a.first.cmp(&b.first))
            });
            level
                .into_iter()
                .map(|b| TagNode {
                    name: b.name,
                    path: b.path,
                    count: b.memos.len(),
                    own: b.own,
                    children: finish(b.children),
                })
                .collect()
        }
        finish(top)
    }

    /// ステータスごとのメモの数（Status::ALL の順。0 件のものも含む）
    pub fn status_counts(&self) -> Vec<(Status, usize)> {
        Status::ALL
            .into_iter()
            .map(|s| {
                (
                    s,
                    self.derived.iter().filter(|d| d.status == Some(s)).count(),
                )
            })
            .collect()
    }
}

/// タグの木の節
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagNode {
    /// この段の名前
    pub name: String,
    /// タグ全体（`親/子`）
    pub path: String,
    /// このタグか、その下のタグが付いたメモの数
    pub count: usize,
    /// このタグそのものが書かれているか（親の節だけのものは false）
    pub own: bool,
    pub children: Vec<TagNode>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frontmatter;

    fn memo(file: &str, text: &str) -> Memo {
        let (meta, body) = frontmatter::parse(text);
        let (folder, name) = file.rsplit_once('/').unwrap();
        Memo {
            file: file.to_owned(),
            folder: folder.to_owned(),
            title: name.trim_end_matches(".md").to_owned(),
            body: body.to_owned(),
            meta,
            updated_ms: 0.0,
            broken: false,
        }
    }

    fn sample() -> Vault {
        Vault::new(vec![
            memo(
                "V/手順.md",
                "---\ntags: [infra, 手順]\nstatus: active\n---\nDB の #infra/db 手順\n```sql\nselect 1;\n```\n",
            ),
            memo(
                "V/a/Note.md",
                "[[手順]] を参照\n[[手順#準備]] [[手順]]\n\n`[[手順]]`",
            ),
            memo("V/b/Note.md", "別フォルダの同名メモ #todo"),
            memo("V/b/Ref.md", "[[Note]] と [[a/Note]] と [[x/Note]]"),
            memo("V/完了.md", "---\nstatus: done\n---\n#todo #TODO"),
        ])
    }

    fn titles(v: &Vault, q: &str) -> Vec<String> {
        v.search(&Query::parse(q))
            .into_iter()
            .map(|i| v.memos()[i].file.clone())
            .collect()
    }

    /// 読み直しの前の番号（今の件数以上）で引いても落ちず、無いものとして返す
    #[test]
    fn out_of_range_index_is_empty() {
        let v = sample();
        let past = v.len();
        assert_eq!(v.status_of(past), None);
        assert_eq!(v.tags_of(past).count(), 0);
        assert!(v.links_of(past).is_empty());
    }

    /// 大文字・小文字は区別しないが、両方あれば（区別するフォルダ）同じ名前の方を引く
    #[test]
    fn find_prefers_the_exact_name() {
        let v = Vault::new(vec![memo("V/memo.md", "小"), memo("V/Memo.md", "大")]);
        for file in ["V/memo.md", "V/Memo.md"] {
            assert_eq!(v.memos()[v.find(file).unwrap()].file, file);
        }
        assert!(v.find("V/MEMO.md").is_some());
        assert_eq!(v.find("V/無い.md"), None);
    }

    #[test]
    fn search_fields() {
        let v = sample();
        assert_eq!(titles(&v, "tag:infra"), ["V/手順.md"]);
        assert_eq!(titles(&v, "#todo"), ["V/b/Note.md", "V/完了.md"]);
        assert_eq!(titles(&v, "lang:sql"), ["V/手順.md"]);
        assert_eq!(titles(&v, "code:SELECT"), ["V/手順.md"]);
        assert_eq!(titles(&v, "code:DB"), Vec::<String>::new());
        assert_eq!(titles(&v, "status:進行中"), ["V/手順.md"]);
        assert_eq!(titles(&v, "folder:b -title:ref"), ["V/b/Note.md"]);
        assert_eq!(titles(&v, "同名 OR 参照"), ["V/a/Note.md", "V/b/Note.md"]);
        assert_eq!(titles(&v, r"/^\[\[/"), ["V/a/Note.md", "V/b/Ref.md"]);
        assert_eq!(v.search(&Query::parse("")).len(), 5);
    }

    #[test]
    fn resolve_prefers_same_folder() {
        let v = sample();
        let a = v.find("V/a/Note.md").unwrap();
        let b = v.find("V/b/Note.md").unwrap();
        assert_eq!(v.resolve_wiki("Note", "V/b"), Some(b));
        assert_eq!(v.resolve_wiki("Note", "V"), Some(a)); // 仮想パスの順で先のもの
        assert_eq!(v.resolve_wiki("a/Note.md", "V/b"), Some(a));
        assert_eq!(v.resolve_wiki("x/Note", "V/b"), None);
        assert_eq!(v.resolve_wiki("  ", "V"), None);
    }

    #[test]
    fn backlinks_group_lines_and_skip_code() {
        let v = sample();
        let target = v.find("V/手順.md").unwrap();
        let src = v.find("V/a/Note.md").unwrap();
        let bl = v.backlinks(target);
        assert_eq!(bl.len(), 1);
        assert_eq!(bl[0].source, src);
        // 1 行目と 2 行目（2 行目の 2 つのリンクは 1 回だけ）。コードの中の行は含めない
        assert_eq!(bl[0].line_starts, vec![0, "[[手順]] を参照\n".len()]);
    }

    #[test]
    fn backlinks_resolve_same_name_by_folder() {
        let v = sample();
        let a = v.find("V/a/Note.md").unwrap();
        let b = v.find("V/b/Note.md").unwrap();
        let r = v.find("V/b/Ref.md").unwrap();
        // Ref は b にあるので、[[Note]] は b/Note、[[a/Note]] は a/Note を指す
        assert_eq!(
            v.backlinks(b).iter().map(|x| x.source).collect::<Vec<_>>(),
            [r]
        );
        assert_eq!(
            v.backlinks(a).iter().map(|x| x.source).collect::<Vec<_>>(),
            [r]
        );
    }

    fn hits(body: &str, query: &str, max: usize) -> HitLines {
        let v = Vault::new(vec![memo("V/a.md", body)]);
        v.hit_lines(0, &Query::parse(query), max)
    }

    #[test]
    fn hit_lines_count_zero_one_three_five() {
        assert_eq!(hits("あ\nい", "error", 3), HitLines::default());
        let one = hits("一行目\nERROR は\n三行目", "error", 3);
        assert_eq!((one.starts, one.total), (vec!["一行目\n".len()], 1));
        let three = hits("e1\nx\ne2\ne3", "e", 3);
        assert_eq!((three.starts, three.total), (vec![0, 5, 8], 3));
        let five = hits("e\ne\ne\ne\ne", "e", 3);
        assert_eq!((five.starts, five.total), (vec![0, 2, 4], 5));
    }

    #[test]
    fn hit_lines_cap_by_max() {
        let h = hits("e\ne\ne", "e", 1);
        assert_eq!((h.starts, h.total), (vec![0], 3));
        let h = hits("e\ne", "e", 0);
        assert_eq!((h.starts, h.total), (vec![], 2));
    }

    #[test]
    fn hit_lines_regex() {
        let h = hits("一行目\nERROR は\n三行目 error", "/三行目/", 3);
        assert_eq!(h.starts, vec!["一行目\nERROR は\n".len()]);
        // 正規表現は元の行に当てる（大文字小文字を区別する）
        let h = hits("ab\nAB\ncd", "/ab/", 3);
        assert_eq!((h.starts, h.total), (vec![0], 1));
    }

    #[test]
    fn hit_lines_ignore_negated_and_field_only() {
        // 除外の語・タグ・タイトルの条件では行を探さない
        assert_eq!(hits("error", "-error title:a", 3), HitLines::default());
        assert_eq!(hits("error", "title:error", 3), HitLines::default());
    }

    #[test]
    fn tag_summary_order_is_like_locale_compare() {
        // 件数の多い順、同じなら Electron 版の tags.js 134 行の localeCompare(b, 'ja')（数は文字として比べる）。
        // 期待値は Node で同じ比べ方をした結果
        let v = Vault::new(vec![
            memo("V/1.md", "#v10 #TODO #a #Tag #todo/sub #Todo #v2 #V3"),
            memo("V/2.md", "#ｖ4 #い"),
            memo("V/3.md", "#い"),
        ]);
        let tags: Vec<_> = v.tag_summary().into_iter().map(|t| t.tag).collect();
        assert_eq!(
            tags,
            [
                "い", "a", "Tag", "Todo", "TODO", "todo/sub", "v10", "v2", "V3", "ｖ4"
            ]
        );
    }

    #[test]
    fn tag_tree_and_status_counts() {
        let v = Vault::new(vec![
            memo("V/a.md", "#db/postgres #Todo"),
            memo("V/b.md", "#DB/mysql #todo"),
            memo("V/c.md", "---\nstatus: done\n---\n#db"),
            memo("V/d.md", "---\nstatus: active\n---\n"),
        ]);
        let tree = v.tag_tree();
        let names: Vec<_> = tree
            .iter()
            .map(|n| (n.name.as_str(), n.count, n.own))
            .collect();
        // 大文字・小文字の違いはまとめる。名前は最初に見つかった書き方
        assert_eq!(names, [("db", 3, true), ("Todo", 2, true)]);
        let db = &tree[0];
        let kids: Vec<_> = db
            .children
            .iter()
            .map(|n| (n.path.as_str(), n.count))
            .collect();
        assert_eq!(kids, [("db/mysql", 1), ("db/postgres", 1)]);

        // 並びは Electron 版の tags.js 154 行（Intl.Collator('ja', numeric, sensitivity: base)）と同じ。期待値は Node で
        // 同じ collator を動かした結果。数は数として比べ、全角・半角・大文字・小文字の違いだけのものは、先に見つかった順
        let names =
            |v: &Vault| -> Vec<String> { v.tag_tree().into_iter().map(|n| n.name).collect() };
        let minutes = Vault::new(vec![memo(
            "V/m.md",
            "#議事録/2026-1 #議事録/2026-10 #議事録/2026-2",
        )]);
        let kids: Vec<_> = minutes.tag_tree()[0]
            .children
            .iter()
            .map(|n| n.name.clone())
            .collect();
        assert_eq!(kids, ["2026-1", "2026-2", "2026-10"]);
        let w = Vault::new(vec![memo("V/v.md", "#v2 #v10 #V3 #ｖ4")]);
        assert_eq!(names(&w), ["v2", "V3", "ｖ4", "v10"]);
        let w = Vault::new(vec![memo("V/k.md", "#ア #あ #い")]);
        assert_eq!(names(&w), ["ア", "あ", "い"]);
        let w = Vault::new(vec![memo("V/k.md", "#あ #ア #い")]);
        assert_eq!(names(&w), ["あ", "ア", "い"]);
        let w = Vault::new(vec![memo("V/o.md", "#ok-2 #ok_1 #手順 #見出しタグ")]);
        assert_eq!(names(&w), ["ok_1", "ok-2", "見出しタグ", "手順"]);

        let only_child = Vault::new(vec![memo("V/x.md", "#infra/net")]).tag_tree();
        assert_eq!(
            (only_child[0].name.as_str(), only_child[0].own),
            ("infra", false)
        );

        let counts = v.status_counts();
        assert_eq!(counts[0], (Status::Active, 1));
        assert_eq!(counts[2], (Status::Done, 1));
        assert_eq!(counts[1].1 + counts[3].1, 0);
    }

    #[test]
    fn tag_summary_counts() {
        let v = sample();
        let s = v.tag_summary();
        let todo = s.iter().find(|t| t.tag == "todo").unwrap();
        assert_eq!((todo.memos, todo.uses), (2, 2));
        // 大文字・小文字の違いは別のタグ（Electron 版と同じ）
        assert!(s.iter().any(|t| t.tag == "TODO"));
        let infra = s.iter().find(|t| t.tag == "infra").unwrap();
        assert_eq!((infra.memos, infra.uses), (1, 1));
        assert_eq!(
            v.tags_of(v.find("V/手順.md").unwrap()).collect::<Vec<_>>(),
            ["infra", "手順", "infra/db"]
        );
    }
}
