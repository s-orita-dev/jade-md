//! メモに付く印（最近開いた・お気に入り・閲覧専用）。どれも仮想パスで覚え、再起動の後も残す。
//! メモの名前・場所が変わったときは `renamed` を 1 回呼べば、全部の印が付いたまま移る。
//! 印を足すときは、ここに項目を足して `renamed` で移す（画面の側に別の集まりを作ると、名前の変更で外れる）

use std::collections::HashSet;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MemoMarks {
    /// 最近開いたメモ（新しい順。先頭は、再起動で選ぶメモ）
    recent: Vec<String>,
    /// お気に入り（ユーザーが並べた順）
    favorites: Vec<String>,
    /// お気に入りをこの版で変えたか。変えるまでは Electron 版のお気に入りを見せ、こちらには書かない
    favorites_chosen: bool,
    /// 閲覧専用にしたメモ
    locked: HashSet<String>,
}

impl MemoMarks {
    /// 覚えておいた印から作る。`favorites` が None（この版でまだ変えていない）なら、`inherited`（Electron 版のもの）を見せる
    pub fn restore(
        recent: Vec<String>,
        favorites: Option<Vec<String>>,
        locked: Vec<String>,
        inherited: impl FnOnce() -> Vec<String>,
    ) -> Self {
        Self {
            recent,
            favorites_chosen: favorites.is_some(),
            favorites: favorites.unwrap_or_else(inherited),
            locked: locked.into_iter().collect(),
        }
    }

    /// 最近開いたメモ（新しい順）
    pub fn recent(&self) -> &[String] {
        &self.recent
    }

    /// メモを開いた（最近開いたメモの先頭にする。重なりは除き、最大 50 件）
    pub fn opened(&mut self, file: &str) {
        crate::quick_open::touch(&mut self.recent, file);
    }

    /// お気に入り（並べた順）
    pub fn favorites(&self) -> &[String] {
        &self.favorites
    }

    /// 覚えるお気に入り（この版で変えていなければ None）
    pub fn favorites_to_save(&self) -> Option<Vec<String>> {
        self.favorites_chosen.then(|| self.favorites.clone())
    }

    pub fn is_favorite(&self, file: &str) -> bool {
        self.favorites.iter().any(|f| f == file)
    }

    /// お気に入りに足す・外す。足したら true
    pub fn toggle_favorite(&mut self, file: &str) -> bool {
        self.favorites_chosen = true;
        if let Some(pos) = self.favorites.iter().position(|f| f == file) {
            self.favorites.remove(pos);
            false
        } else {
            self.favorites.push(file.to_owned());
            true
        }
    }

    /// お気に入りを並べ替える（番号は `favorites` の番号）
    pub fn reorder_favorite(&mut self, from: usize, to: usize) {
        crate::tree::move_item(&mut self.favorites, from, to);
        self.favorites_chosen = true;
    }

    pub fn is_locked(&self, file: &str) -> bool {
        self.locked.contains(file)
    }

    pub fn set_locked(&mut self, file: String, locked: bool) {
        if locked {
            self.locked.insert(file);
        } else {
            self.locked.remove(&file);
        }
    }

    /// 覚える閲覧専用のメモ（書くたびに順が変わらないよう、名前の順）
    pub fn locked_to_save(&self) -> Vec<String> {
        let mut v: Vec<String> = self.locked.iter().cloned().collect();
        v.sort();
        v
    }

    /// メモの名前・場所が変わった: 付いている印を、並びのまま新しい仮想パスに移す
    pub fn renamed(&mut self, file: &str, new_file: &str) {
        for r in self.recent.iter_mut().filter(|r| *r == file) {
            new_file.clone_into(r);
        }
        if let Some(f) = self.favorites.iter_mut().find(|f| *f == file) {
            new_file.clone_into(f);
            self.favorites_chosen = true;
        }
        if self.locked.remove(file) {
            self.locked.insert(new_file.to_owned());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strs(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| (*s).to_owned()).collect()
    }

    fn marks(favorites: Option<&[&str]>) -> MemoMarks {
        MemoMarks::restore(
            strs(&["V/a.md", "V/b.md"]),
            favorites.map(strs),
            strs(&["V/b.md", "V/a.md"]),
            || strs(&["V/e.md", "V/a.md"]),
        )
    }

    #[test]
    fn 開いたメモは先頭へ移り_50_件まで() {
        let mut m = marks(None);
        m.opened("V/b.md");
        m.opened("V/c.md");
        assert_eq!(m.recent(), ["V/c.md", "V/b.md", "V/a.md"]);
        for i in 0..60 {
            m.opened(&format!("V/{i}.md"));
        }
        assert_eq!(m.recent().len(), 50);
        assert_eq!(m.recent()[0], "V/59.md");
    }

    #[test]
    fn お気に入りは_この版で変えるまで_受け継いだものを見せて書かない() {
        let mut m = marks(None);
        assert_eq!(m.favorites(), ["V/e.md", "V/a.md"]);
        assert_eq!(m.favorites_to_save(), None);
        // お気に入りでないメモの名前を変えても、変えたことにしない
        m.renamed("V/b.md", "V/x.md");
        assert_eq!(m.favorites_to_save(), None);
        // 受け継いだお気に入りのメモの名前を変えたら、この版のものとして書く（書かないと、再起動で外れる）
        let mut n = m.clone();
        n.renamed("V/a.md", "V/z.md");
        assert_eq!(n.favorites_to_save(), Some(strs(&["V/e.md", "V/z.md"])));
        assert!(!m.toggle_favorite("V/e.md"));
        assert!(m.toggle_favorite("V/c.md"));
        assert_eq!(m.favorites_to_save(), Some(strs(&["V/a.md", "V/c.md"])));
        // 空にしたお気に入りは、受け継いだものに戻さない
        assert_eq!(marks(Some(&[])).favorites_to_save(), Some(vec![]));
    }

    #[test]
    fn お気に入りを並べ替えると_この版のものとして書く() {
        let mut m = marks(None);
        m.reorder_favorite(0, 1);
        assert_eq!(m.favorites_to_save(), Some(strs(&["V/a.md", "V/e.md"])));
    }

    #[test]
    fn 名前を変えると_全部の印が並びのまま移る() {
        let mut m = marks(Some(&["V/c.md", "V/a.md", "V/d.md"]));
        m.renamed("V/a.md", "V/z.md");
        assert_eq!(m.recent(), ["V/z.md", "V/b.md"]);
        assert_eq!(m.favorites(), ["V/c.md", "V/z.md", "V/d.md"]);
        assert_eq!(m.locked_to_save(), ["V/b.md", "V/z.md"]);
        assert!(!m.is_locked("V/a.md") && !m.is_favorite("V/a.md"));
    }

    #[test]
    fn 閲覧専用を付ける_外す() {
        let mut m = marks(None);
        m.set_locked("V/c.md".to_owned(), true);
        m.set_locked("V/a.md".to_owned(), false);
        assert_eq!(m.locked_to_save(), ["V/b.md", "V/c.md"]);
    }
}
