//! 見せてよいメモ（隠したフォルダの外で、共有中なら範囲の中。`share::visible`）だけから作る一覧と集計。
//! Electron 版は folders.js 68 行の visibleMemos を、[[ の候補（wiki.js 82 行）・# の候補とタグ欄（tags.js 128・160 行）・
//! ステータス欄（list.js 683 行）・情報パネル（infopanel.js 99 行）が使う

use super::*;
use crate::editor::complete::LinkName;
use jade_core::{Backlink, Status, TagNode};

/// 情報パネルの「すべてのタグ」の 1 件（タグ, (付いたメモの数, 使った数)）
pub(super) type TagCount = (String, Option<(usize, usize)>);

/// 見せてよいメモから作ったもの
pub(super) struct Shown {
    /// 見せてよいメモだけの Vault（情報パネルの「すべてのタグ」が数える）
    pub vault: Rc<Vault>,
    /// `[[` のメモ名（Vault の並び）
    pub link_names: Vec<LinkName>,
    /// `#` のタグ（付いたメモの数の多い順。同じ数なら名前の順）
    pub tag_choices: Vec<(String, usize)>,
    /// 情報パネルの「すべてのタグ」（タグ, (付いたメモの数, 使った数)。tag_choices と同じ並び）
    pub all_tags: Vec<TagCount>,
    /// タグ欄の木
    pub tag_tree: Vec<TagNode>,
    /// ステータス欄の件数
    pub status_counts: Vec<(Status, usize)>,
}

pub(super) fn shown(vault: &Rc<Vault>, hidden: &[String]) -> Shown {
    // 見せてよいメモだけの Vault を作り、集計はその Vault の関数に任せる（数え方・並び方を Vault 全体と同じにするため）。
    // 隠したフォルダが無く、共有もしていなければ、元の Vault をそのまま使う（作り直さない）
    let visible = |m: &jade_core::Memo| crate::share::visible(&m.folder, hidden);
    let vault = if vault.memos().iter().all(visible) {
        vault.clone()
    } else {
        Rc::new(Vault::new(
            vault
                .memos()
                .iter()
                .filter(|m| visible(m))
                .cloned()
                .collect(),
        ))
    };
    let link_names = crate::editor::complete::link_names(
        vault
            .memos()
            .iter()
            .map(|m| (m.title.as_str(), m.folder.as_str())),
    );
    // タグの集計は 1 回だけ（# の候補と、情報パネルの「すべてのタグ」で使う）
    let summary = vault.tag_summary();
    Shown {
        link_names,
        tag_choices: summary.iter().map(|t| (t.tag.clone(), t.memos)).collect(),
        all_tags: summary
            .into_iter()
            .map(|t| (t.tag, Some((t.memos, t.uses))))
            .collect(),
        tag_tree: vault.tag_tree(),
        status_counts: vault.status_counts(),
        vault,
    }
}

/// メモ `idx` へのバックリンク（リンク元が見せてよいメモのものだけ）
pub(super) fn visible_backlinks(vault: &Vault, idx: usize, hidden: &[String]) -> Vec<Backlink> {
    let mut out = vault.backlinks(idx);
    out.retain(|b| crate::share::visible(&vault.memos()[b.source].folder, hidden));
    out
}

impl JadeApp {
    /// 見せてよいメモから一覧と集計を作り直し、開いたことのある編集欄に候補を配る
    /// （読み込み・共有の開始と終了・フォルダを隠す・再表示するとき）
    pub(super) fn rebuild_shown(&mut self, cx: &mut Context<Self>) {
        let _span = crate::jank::span("読み直し: 出す一覧を作る");
        let Some(vault) = self.vault.clone() else {
            return;
        };
        let s = shown(&vault, &self.hidden_folders);
        self.link_names = Rc::new(s.link_names);
        self.tag_choices = Rc::new(s.tag_choices);
        self.tag_tree = Rc::new(s.tag_tree);
        self.all_tags = Rc::new(s.all_tags);
        self.status_counts = s.status_counts;
        self.shown_vault = Some(s.vault);
        // 開いているメモのバックリンクも、見せてよいメモからのものにし直す。
        // （doc.memo は仮想パスで持つので、読み直しの途中でも今の Vault で引き直せる）
        let hidden = self.hidden_folders.clone();
        if let Some(doc) = self.doc.as_mut()
            && let Some(idx) = doc.memo.as_ref().and_then(|m| m.resolve(&vault))
        {
            doc.backlinks = super::open::backlink_rows(&vault, idx, &hidden);
        }
        for (file, open) in &self.editors {
            let (names, tags) = (self.link_names.clone(), self.tag_choices.clone());
            let headings = vault.find(file).map(|i| {
                Self::heading_lister(&vault, &vault.memos()[i].folder, &self.hidden_folders)
            });
            open.editor.update(cx, |e, _| {
                e.set_link_names(names);
                e.set_tag_names(tags);
                if let Some(h) = headings {
                    e.set_heading_source(h);
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn memo(folder: &str, title: &str, body: &str) -> jade_core::Memo {
        memo_with(folder, title, body, "")
    }

    fn memo_with(folder: &str, title: &str, body: &str, meta: &str) -> jade_core::Memo {
        jade_core::Memo {
            file: format!("{folder}/{title}.md"),
            folder: folder.into(),
            title: title.into(),
            body: body.into(),
            meta: jade_core::frontmatter::parse(&format!(
                "---
{meta}
---
"
            ))
            .0,
            updated_ms: 0.0,
            broken: false,
        }
    }

    fn vault() -> Rc<Vault> {
        Rc::new(Vault::new(vec![
            memo("V/客A", "議事録", "# 準備\n#客A"),
            memo("V/客A/下", "手順", "#共通"),
            memo("V/客B", "議事録", "# 価格\n#客B #共通"),
            memo_with(
                "V/秘密",
                "鍵",
                "# 合図
#秘密 [[手順]]",
                "status: done",
            ),
        ]))
    }

    fn titles(names: &[LinkName]) -> Vec<&str> {
        names.iter().map(|n| n.insert.as_str()).collect()
    }

    fn tags(tags: &[(String, usize)]) -> Vec<(&str, usize)> {
        tags.iter().map(|(t, n)| (t.as_str(), *n)).collect()
    }

    /// 一覧と集計の元を、shown を通さずに作る所が無いこと（範囲を見ない候補を足し直さないため）。
    /// 前は loading.rs が Vault の全メモから link_names・タグの木・ステータスの件数を作り、open.rs が Vault 全体のタグを
    /// 編集欄に配り、バックリンクを Vault 全体から求めていた
    #[test]
    fn choices_come_only_from_shown() {
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut stack = vec![src];
        let mut bad = Vec::new();
        while let Some(dir) = stack.pop() {
            for e in std::fs::read_dir(&dir).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    stack.push(p);
                    continue;
                }
                let name = p.file_name().unwrap().to_string_lossy().into_owned();
                if !name.ends_with(".rs") || name == "choices.rs" || name == "complete.rs" {
                    continue;
                }
                let text = std::fs::read_to_string(&p).unwrap();
                for (n, line) in text.lines().enumerate() {
                    if [
                        "complete::link_names(",
                        "tag_names.clone()",
                        ".tag_tree()",
                        ".status_counts()",
                        ".backlinks(",
                        // 情報パネルの「すべてのタグ」は、描くたびに数え直さず、shown で作ったもの（all_tags）を使う
                        // （1 万件で 1 回 4 ms ほど。5-list.md の未確認の疑い 2）
                        "choices::tag_summary(",
                    ]
                    .iter()
                    .any(|p| line.contains(p))
                    {
                        bad.push(format!("{name}:{}: {}", n + 1, line.trim()));
                    }
                }
            }
        }
        assert!(bad.is_empty(), "候補は choices::shown から作る: {bad:#?}");
    }

    /// 隠したフォルダのメモは、`[[` と `#` の候補に出さない（wiki.js 82 行・tags.js 128 行の visibleMemos）
    #[test]
    fn hidden_folders_stay_out_of_choices() {
        let v = vault();
        let hidden = ["V/秘密".to_owned()];
        let s = shown(&v, &hidden);
        assert_eq!(
            titles(&s.link_names),
            ["手順", "V/客A/議事録", "V/客B/議事録"]
        );
        assert!(
            tags(&s.tag_choices).iter().all(|(t, _)| *t != "秘密"),
            "{:?}",
            s.tag_choices
        );
        // タグ欄・ステータス欄・情報パネルのすべてのタグ・バックリンク・見出しの候補（5-list.md の重要 3）
        let tree: Vec<&str> = s.tag_tree.iter().map(|n| n.name.as_str()).collect();
        assert!(!tree.contains(&"秘密"), "{tree:?}");
        let done = jade_core::Status::parse("done").unwrap();
        assert_eq!(
            s.status_counts
                .iter()
                .find(|(st, _)| *st == done)
                .map(|(_, n)| *n),
            Some(0)
        );
        assert!(
            s.all_tags.iter().all(|(t, _)| t != "秘密"),
            "{:?}",
            s.all_tags
        );
        let target = v.find("V/客A/下/手順.md").unwrap();
        assert!(visible_backlinks(&v, target, &hidden).is_empty());
        assert_eq!(visible_backlinks(&v, target, &[]).len(), 1);
        let headings = JadeApp::heading_lister(&v, "V/客A", &hidden);
        assert!(headings("鍵").is_empty());
        assert_eq!(JadeApp::heading_lister(&v, "V/客A", &[])("鍵"), ["合図"]);
    }

    /// 共有中は、範囲の外のメモ名・フォルダ名・タグ・見出しを候補に出さない
    #[test]
    fn share_scope_limits_choices() {
        let v = vault();
        crate::share::set_scope(Some("V/客A".into()), true);
        let Shown {
            link_names: names,
            tag_choices: t,
            ..
        } = shown(&v, &[]);
        let headings = JadeApp::heading_lister(&v, "V/客A", &[]);
        let (b, a) = (headings("V/客B/議事録"), headings("V/客A/議事録"));
        crate::share::set_scope(None, false);
        // 同じ題のメモが範囲の外にしか無ければ、フォルダを付けない（範囲の外のフォルダ名を出さない）
        assert_eq!(titles(&names), ["手順", "議事録"]);
        // 並びは Vault::tag_summary と同じ（数の多い順、同じ数なら collate::compare_text の順）
        assert_eq!(tags(&t), [("客A", 1), ("共通", 1)]);
        assert!(b.is_empty(), "{b:?}");
        assert_eq!(a, ["準備"]);
    }
}
