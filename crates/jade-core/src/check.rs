//! Vault の点検。切れた `[[リンク]]`・どこからもリンクされないメモ・同じ名前のメモを、全メモから探す。
//!
//! Electron 版には無い機能（X0 の試作。`docs/x0-candidates.md`）。
//! Electron 版は、開いているメモの中の「まだ無いメモ」へのリンクを薄く出すだけで、Vault 全体は調べない。
//!
//! `Vault` の公開の関数（`links_of`・`resolve_wiki`）だけで作る。リンクの解決はバックリンクと同じ規則になる。

use std::collections::HashMap;

use rayon::prelude::*;

use crate::vault::Vault;

/// 行き先のメモが無い `[[リンク]]`
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrokenLink {
    /// リンクを書いたメモの番号
    pub source: usize,
    /// `vault.links_of(source)` の中の番号
    pub link: usize,
}

/// 点検の結果。メモはすべて `Vault` の番号（仮想パスの順）
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VaultCheck {
    /// 切れたリンク（書いたメモの順、メモの中では書いた順）
    pub broken: Vec<BrokenLink>,
    /// ほかのメモからリンクされていないメモ（自分へのリンクは数えない）
    pub orphans: Vec<usize>,
    /// タイトルが同じ（大文字・小文字は区別しない）メモの組。`[[名前]]` だけでは行き先が 1 つに決まらない
    pub same_titles: Vec<Vec<usize>>,
}

/// 全メモを点検する
pub fn check(vault: &Vault) -> VaultCheck {
    let memos = vault.memos();
    // メモごとに、リンクを解決する（解決が一番重いので並列に）
    let resolved: Vec<Vec<Option<usize>>> = (0..memos.len())
        .into_par_iter()
        .map(|i| {
            vault
                .links_of(i)
                .iter()
                .map(|l| vault.resolve_wiki(&l.parsed.target, &memos[i].folder))
                .collect()
        })
        .collect();

    let mut broken = Vec::new();
    let mut linked = vec![false; memos.len()];
    for (source, targets) in resolved.iter().enumerate() {
        for (link, target) in targets.iter().enumerate() {
            match target {
                Some(t) if *t != source => linked[*t] = true,
                Some(_) => {}
                // `![[画像.png]]` はメモではなくファイルを指すので、切れたリンクに数えない
                None if vault.links_of(source)[link].embed => {}
                None => broken.push(BrokenLink { source, link }),
            }
        }
    }
    let orphans = (0..memos.len()).filter(|&i| !linked[i]).collect();

    let mut by_title: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, m) in memos.iter().enumerate() {
        by_title.entry(m.title.to_lowercase()).or_default().push(i);
    }
    let mut same_titles: Vec<Vec<usize>> = by_title.into_values().filter(|g| g.len() > 1).collect();
    same_titles.sort();

    VaultCheck {
        broken,
        orphans,
        same_titles,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frontmatter;
    use crate::vault::Memo;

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

    fn files(v: &Vault, idx: &[usize]) -> Vec<String> {
        idx.iter().map(|&i| v.memos()[i].file.clone()).collect()
    }

    fn sample() -> Vault {
        Vault::new(vec![
            memo(
                "V/索引.md",
                "[[手順]] [[無いメモ]] [[a/Note#見出し|別名]] ![[図.png]]",
            ),
            memo("V/手順.md", "`[[コードの中]]`"),
            memo("V/a/Note.md", "[[x/Note]]"),
            memo("V/b/note.md", "[[索引]]"),
            memo("V/自分.md", "[[自分]]"),
        ])
    }

    #[test]
    fn finds_broken_links() {
        let v = sample();
        let c = check(&v);
        let broken: Vec<(String, String)> = c
            .broken
            .iter()
            .map(|b| {
                (
                    v.memos()[b.source].file.clone(),
                    v.links_of(b.source)[b.link].parsed.target.clone(),
                )
            })
            .collect();
        // 画像の埋め込み・コードの中・自分へのリンクは切れたリンクにしない。
        // `[[x/Note]]` はフォルダ x に Note が無いので切れている
        assert_eq!(
            broken,
            [
                ("V/a/Note.md".to_owned(), "x/Note".to_owned()),
                ("V/索引.md".to_owned(), "無いメモ".to_owned()),
            ]
        );
    }

    #[test]
    fn orphans_have_no_backlinks() {
        let v = sample();
        let c = check(&v);
        // 自分は自分へのリンクしか無く、b/note はどこからもリンクされない
        assert_eq!(files(&v, &c.orphans), ["V/b/note.md", "V/自分.md"]);
        // バックリンクの欄が空になるメモと同じ
        let empty: Vec<usize> = (0..v.len())
            .filter(|&i| v.backlinks(i).is_empty())
            .collect();
        assert_eq!(c.orphans, empty);
    }

    #[test]
    fn groups_same_titles_ignoring_case() {
        let v = sample();
        let c = check(&v);
        let groups: Vec<Vec<String>> = c.same_titles.iter().map(|g| files(&v, g)).collect();
        assert_eq!(groups, [["V/a/Note.md", "V/b/note.md"]]);
    }
}
