//! タグの名前を変える前の確かめ（Electron 版の tagrename.js の makePlan・newName・render。GPUI に依存しない部分）。
//! 書き換えるメモの一覧・か所の数と、入れた名前を使えるか（既にある別のタグへまとめることになるか）を出す

use crate::i18n::{tf, tr};
use jade_core::tags;

/// 確認の画面に並べるメモの数の上限（それより多ければ「他 N 件」。Electron 版と同じ）
pub const LIST_MAX: usize = 200;

/// 書き換えを調べるメモ 1 件
pub struct Source<'a> {
    pub file: &'a str,
    /// 一覧に出す名前（フォルダ/タイトル）
    pub label: String,
    pub body: &'a str,
    pub raw_frontmatter: Option<&'a str>,
    /// 未保存の編集がある（編集とぶつかるので書き換えない）
    pub dirty: bool,
}

/// 書き換えるメモ 1 件
#[derive(Debug, Clone, PartialEq)]
pub struct Target {
    pub file: String,
    pub label: String,
    /// 書き換えるか所の数（本文の #タグ と frontmatter の tags の合計）
    pub count: usize,
    /// 書き換えた本文（本文に当たるものが無ければ、元のまま）
    pub body: String,
    /// 書き換えた frontmatter（tags に当たるものが無ければ None。元のままにする）
    pub raw_frontmatter: Option<String>,
}

/// 書き換えるメモ（フォルダ/タイトルの読み順）と、未保存の編集があるため変えないメモの名前
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Plan {
    pub targets: Vec<Target>,
    pub dirty: Vec<String>,
    /// 書き換えるか所の合計
    pub total: usize,
}

/// `from` を `to` に変えるときの計画（`children` なら子のタグ `from/…` も）。
/// `to` を `from` と同じにすれば、数えるだけになる（確認の画面は、入れている名前に関わらずこれで数える）
pub fn plan<'a>(
    sources: impl IntoIterator<Item = Source<'a>>,
    from: &str,
    to: &str,
    children: bool,
) -> Plan {
    let mut p = Plan::default();
    for s in sources {
        let body = tags::rename_tag_in_body(s.body, from, to, children);
        let raw = s
            .raw_frontmatter
            .and_then(|r| tags::rename_tag_in_frontmatter(r, from, to, children));
        let count = body.as_ref().map_or(0, |b| b.1) + raw.as_ref().map_or(0, |r| r.1);
        if count == 0 {
            continue;
        }
        if s.dirty {
            p.dirty.push(s.label);
            continue;
        }
        p.total += count;
        p.targets.push(Target {
            file: s.file.to_owned(),
            label: s.label,
            count,
            body: body.map_or_else(|| s.body.to_owned(), |b| b.0),
            raw_frontmatter: raw.map(|r| r.0),
        });
    }
    p.targets
        .sort_by(|a, b| crate::tree::name_cmp(&a.label, &b.label));
    p.dirty.sort_by(|a, b| crate::tree::name_cmp(a, b));
    p
}

/// 入れた新しい名前の確かめ
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Check {
    /// 変えられない（理由）
    Error(&'static str),
    /// 同じ名前（何もしない。知らせるほどではない）
    Same,
    /// 既にある別のタグと同じ名前（まとめることになる）
    Merge,
    Ok,
}

/// 入れた新しい名前（先頭の # は外す）を確かめる。`existing` は今あるタグの名前
pub fn check<'a>(from: &str, to: &str, existing: impl IntoIterator<Item = &'a str>) -> Check {
    let to = to.trim().trim_start_matches('#');
    if to.is_empty() {
        return Check::Error(tr("新しいタグ名を入れてください"));
    }
    if !tags::is_tag_name(to) {
        return Check::Error(tr(
            "空白・記号（, . # | など）は使えません。数字だけ・色コードの形（fff など）もタグになりません",
        ));
    }
    if to == from {
        return Check::Same;
    }
    // 大文字・小文字の違いだけなら、そろえるだけ
    let lower = to.to_lowercase();
    if lower != from.to_lowercase() && existing.into_iter().any(|t| t.to_lowercase() == lower) {
        return Check::Merge;
    }
    Check::Ok
}

impl Check {
    /// 名前の欄の下に出す文（`to` は先頭の # を外した名前）。2 つ目は、変えられない理由か
    pub fn message(&self, to: &str) -> (String, bool) {
        match self {
            Self::Error(e) => ((*e).to_owned(), true),
            Self::Merge => (
                tf!("#{to} は既にあります。同じタグにまとめます", to = to),
                false,
            ),
            Self::Same | Self::Ok => (String::new(), false),
        }
    }

    pub fn can_apply(&self) -> bool {
        matches!(self, Self::Ok | Self::Merge)
    }
}

/// 一覧の上の文
pub fn summary(p: &Plan) -> String {
    if p.targets.is_empty() {
        tr("書き換えるメモがありません").into()
    } else {
        tf!(
            "{notes} 件のメモ・{places} か所を書き換えます",
            notes = p.targets.len(),
            places = p.total
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn src<'a>(file: &'a str, body: &'a str, raw: Option<&'a str>, dirty: bool) -> Source<'a> {
        Source {
            file,
            label: file.trim_end_matches(".md").to_owned(),
            body,
            raw_frontmatter: raw,
            dirty,
        }
    }

    #[test]
    fn counts_body_and_frontmatter() {
        let p = plan(
            [
                src("V/b.md", "#仕事 と #仕事/会議", Some("tags: [仕事]"), false),
                src("V/a.md", "#仕事", None, false),
                src("V/c.md", "#私用", Some("tags: 仕事"), true),
                src("V/d.md", "#私用", None, false),
            ],
            "仕事",
            "業務",
            true,
        );
        // 読み順に並べ、未保存の編集があるメモは分けておく
        let labels: Vec<_> = p.targets.iter().map(|t| t.label.as_str()).collect();
        assert_eq!(labels, ["V/a", "V/b"]);
        assert_eq!(p.targets[1].count, 3);
        assert_eq!(p.total, 4);
        assert_eq!(p.dirty, ["V/c"]);
        assert_eq!(p.targets[1].body, "#業務 と #業務/会議");
        assert_eq!(
            p.targets[1].raw_frontmatter.as_deref(),
            Some("tags: [業務]")
        );
        // frontmatter に当たるものが無ければ、元のままにする（None）
        assert_eq!(p.targets[0].raw_frontmatter, None);
        assert_eq!(summary(&p), "2 件のメモ・4 か所を書き換えます");
        // 子を含めなければ、子のタグは数えない
        let p = plan(
            [src("V/b.md", "#仕事 と #仕事/会議", None, false)],
            "仕事",
            "仕事",
            false,
        );
        assert_eq!(p.total, 1);
        assert_eq!(summary(&Plan::default()), "書き換えるメモがありません");
    }

    #[test]
    fn checks_new_name() {
        let existing = ["仕事", "業務", "Work"];
        assert_eq!(check("仕事", "#業務", existing), Check::Merge);
        assert_eq!(
            Check::Merge.message("業務").0,
            "#業務 は既にあります。同じタグにまとめます"
        );
        assert_eq!(check("仕事", "新しい", existing), Check::Ok);
        assert_eq!(check("仕事", "仕事", existing), Check::Same);
        assert!(!Check::Same.can_apply());
        // 大文字・小文字の違いだけなら、そろえるだけ（まとめるとは言わない）
        assert_eq!(check("Work", "work", existing), Check::Ok);
        assert!(matches!(check("仕事", " ", existing), Check::Error(_)));
        assert!(matches!(check("仕事", "a b", existing), Check::Error(_)));
        assert!(matches!(check("仕事", "123", existing), Check::Error(_)));
    }
}
