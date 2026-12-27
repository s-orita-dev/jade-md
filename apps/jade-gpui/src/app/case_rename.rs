//! 開いているメモの名前（かフォルダの名前）の大文字・小文字だけが、ほかのアプリで変わったとき。
//!
//! 一覧（Vault）は名前の大文字・小文字を区別しない（Windows のファイル名と同じ）が、編集欄は開いたときの名前のままで覚えている
//! （`JadeApp::editors`）。名前どうしをそのまま比べると、同じファイルの編集欄が 2 つになり、未保存の変更があるタブを押しても、
//! ディスクの中身を読んだもう一方が出て、起動し直すまで未保存の本文を出せなかった。
//! - 一覧のメモの編集欄は、`editor_of` で探す（大文字・小文字だけ違う名前で覚えている編集欄も見つける）
//! - 読み直すたびに、開いている編集欄を一覧の名前に付け替える（`follow_case_renames`）

use super::*;

/// 一覧のメモ `memo` の編集欄を、どの名前（キー）で覚えているか。`editors` は（キー, 編集欄のファイル, 未保存か）、
/// `same` は、そのキーを一覧で引くと同じメモになるか（大文字・小文字だけ違う別のファイルが一覧にあれば、別のメモになる）。
/// キーと編集欄のファイルが違うもの（「（消されたメモ n）」。open.rs の rekey_saved_editor）は、別のメモの本文なので選ばない。
/// いくつもあれば、未保存のものを選ぶ
fn editor_key<'a>(
    memo: &str,
    editors: impl Iterator<Item = (&'a str, &'a str, bool)>,
    same: impl Fn(&str) -> bool,
) -> Option<&'a str> {
    let lower = memo.to_lowercase();
    editors
        .filter(|(key, file, _)| {
            *key == memo || (key == file && key.to_lowercase() == lower && same(key))
        })
        .min_by_key(|(key, _, dirty)| (*key != memo, !dirty, *key))
        .map(|(key, _, _)| key)
}

impl JadeApp {
    /// 一覧の `idx` のメモの、開いている編集欄（開いていなければ None）。一覧と大文字・小文字だけ違う名前で覚えている編集欄も
    /// 見つける（名前の付け替えを待っている間と、このアプリで名前を変える前に読んだ古い一覧の間）
    pub(super) fn editor_of(&self, vault: &Vault, idx: usize, cx: &App) -> Option<Entity<Editor>> {
        let memo = vault.memos().get(idx)?;
        // ほとんどは同じ名前で見つかる
        if let Some(open) = self.editors.get(&memo.file) {
            return Some(open.editor.clone());
        }
        let key = editor_key(
            &memo.file,
            self.editors.iter().map(|(key, o)| {
                let e = o.editor.read(cx);
                (key.as_str(), e.file.as_str(), e.is_dirty())
            }),
            |key| vault.find(key) == Some(idx),
        )?;
        self.editors.get(key).map(|o| o.editor.clone())
    }

    /// 外で消されたメモの、未保存の変更があるタブを、名前で引けない別のキーに付け替える（同じ名前の別のメモを、一覧から開けるように）
    pub(super) fn set_editor_aside(&mut self, key: &str) {
        if let Some(old) = self.editors.remove(key) {
            self.new_count += 1;
            self.editors
                .insert(format!("（消されたメモ {}）", self.new_count), old);
        }
    }

    /// 読み直しの後: 名前の大文字・小文字だけが一覧と違う編集欄を、一覧の名前に付け替える（本文・カーソル・未保存の変更は
    /// そのまま）。保存も新しい名前のファイルへ書く。付け替えた（前の名前, 新しい名前）を返す
    pub(super) fn follow_case_renames(
        &mut self,
        vault: &Vault,
        cx: &mut Context<Self>,
    ) -> Vec<(String, String)> {
        let mut found: Vec<(bool, String, usize)> = self
            .editors
            .iter()
            .filter_map(|(key, o)| {
                let e = o.editor.read(cx);
                let idx = vault.find(key)?;
                (e.file == *key && vault.memos()[idx].file != *key)
                    .then(|| (!e.is_dirty(), key.clone(), idx))
            })
            .collect();
        // 同じメモの編集欄がいくつもあれば、未保存のものを元のメモにする
        found.sort();
        let mut moved = Vec::new();
        for (_, from, idx) in found {
            // 書いている途中なら、書き終えてから読み直して付け替える（書き終わりを待つ操作は、名前で待っている。write_wait.rs）
            if self.file_writing(&from, cx) {
                self.when_file_idle(from, Box::new(|this, cx| this.start_loading(cx)), cx);
                continue;
            }
            let memo = &vault.memos()[idx];
            // もう同じ名前の編集欄がある: 勝手に混ぜず、どちらのタブも出せるようにする
            if self.editors.contains_key(&memo.file) {
                self.set_editor_aside(&from);
                continue;
            }
            let Some(path) = self.real_path(&memo.file) else {
                continue;
            };
            let Some(open) = self.editors.remove(&from) else {
                continue;
            };
            open.editor.update(cx, |e, cx| {
                e.moved(memo.file.clone(), path, memo.folder.clone());
                e.follow_title(&memo.title, cx);
            });
            self.editors.insert(memo.file.clone(), open);
            self.marks.renamed(&from, &memo.file);
            moved.push((from, memo.file.clone()));
        }
        moved
    }
}

#[cfg(test)]
mod tests {
    use super::editor_key;

    #[test]
    fn 大文字と小文字だけ違う名前で覚えている編集欄も_同じメモの編集欄とみなす() {
        let same = |_: &str| true;
        let pick = |list: &[(&'static str, &'static str, bool)]| {
            editor_key("V/Memo.md", list.iter().copied(), same)
        };
        assert_eq!(
            pick(&[
                ("V/別.md", "V/別.md", true),
                ("V/memo.md", "V/memo.md", true)
            ]),
            Some("V/memo.md")
        );
        // 同じ名前のものがあれば、それ
        assert_eq!(
            pick(&[
                ("V/memo.md", "V/memo.md", true),
                ("V/Memo.md", "V/Memo.md", false)
            ]),
            Some("V/Memo.md")
        );
        // いくつもあれば、未保存のもの
        assert_eq!(
            pick(&[
                ("V/MEMO.md", "V/MEMO.md", false),
                ("V/memo.md", "V/memo.md", true)
            ]),
            Some("V/memo.md")
        );
        // 消されたメモのタブは、別のメモの本文
        assert_eq!(pick(&[("（消されたメモ 1）", "V/Memo.md", true)]), None);
        assert_eq!(pick(&[("V/別.md", "V/別.md", true)]), None);
        // 大文字・小文字だけ違う別のファイルが一覧にある（区別するフォルダ）
        assert_eq!(
            editor_key(
                "V/Memo.md",
                [("V/memo.md", "V/memo.md", true)].into_iter(),
                |_| false
            ),
            None
        );
    }
}
