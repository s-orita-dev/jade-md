//! 選択中のフォルダ（新しいメモ・フォルダを作る場所）。出典は Electron 版の state.js 29 行の focusFolder。
//!
//! - メモを開く・一覧でフォルダを押す・フォルダを右クリックする・フォルダを作る・フォルダを開くと、そのフォルダを選ぶ
//! - 一覧の何も無い所を押す・右クリックすると、選択を外す（先頭のルートに作る）
//! - フォルダの名前を変える・削除する・隠す・閉じると、それに合わせて付け替える

/// 選択中のフォルダ（仮想パス。空なら未選択）
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FocusFolder(String);

use crate::share::in_scope;

impl FocusFolder {
    pub fn select(&mut self, folder: &str) {
        folder.clone_into(&mut self.0);
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }

    /// 選んでいるフォルダ（未選択なら None）
    pub fn get(&self) -> Option<&str> {
        Some(self.0.as_str()).filter(|f| !f.is_empty())
    }

    /// フォルダ `from` の名前を `to` に変えた（中のフォルダを選んでいても付け替える。folders.js 99 行）
    pub fn renamed(&mut self, from: &str, to: &str) {
        if in_scope(&self.0, from) {
            self.0 = format!("{to}{}", &self.0[from.len()..]);
        }
    }

    /// フォルダ `path` を削除した・隠した（中を選んでいたら、その親にする。folders.js 77・111 行）
    pub fn removed(&mut self, path: &str) {
        if !self.0.is_empty() && in_scope(&self.0, path) {
            self.0 = path
                .rsplit_once('/')
                .map_or(String::new(), |(p, _)| p.to_owned());
        }
    }

    /// ルート `name` を閉じた（中を選んでいたら、選択を外す。vault.js 228 行）
    pub fn root_closed(&mut self, name: &str) {
        if in_scope(&self.0, name) {
            self.clear();
        }
    }
}

/// 一覧を押したとき、選択を外すか（Electron 版 list.js 1135〜1150 行）。
/// メモ以外のファイル（画像など）の行は外さない。フォルダ・メモの行は外してから、行の側が選び直す
pub fn clears_on_press(file_row: bool) -> bool {
    !file_row
}

/// 新しいメモを作るフォルダ（editor.js 139〜142 行の newMemoFolder）。
/// 設定の「保存先」があればそこ（消えていれば使わない）、無ければ選択中のフォルダ、それも無ければ先頭のルート
pub fn new_memo_folder(
    setting: Option<&str>,
    setting_exists: bool,
    focus: &FocusFolder,
    first_root: Option<&str>,
) -> Option<String> {
    setting
        .filter(|_| setting_exists)
        .or(focus.get())
        .or(first_root)
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 選ぶ_外す_付け替える() {
        let mut f = FocusFolder::default();
        assert_eq!(f.get(), None);
        // メモを開く・フォルダを押すと、そのフォルダ
        f.select("V/顧客A/会議");
        assert_eq!(f.get(), Some("V/顧客A/会議"));
        // 名前の変更は、中のフォルダも付け替える
        f.renamed("V/顧客A", "V/顧客甲");
        assert_eq!(f.get(), Some("V/顧客甲/会議"));
        // 関係の無いフォルダの名前を変えても、そのまま
        f.renamed("V/顧客B", "V/顧客乙");
        assert_eq!(f.get(), Some("V/顧客甲/会議"));
        // 削除・隠すと、消したフォルダの親
        f.removed("V/顧客甲");
        assert_eq!(f.get(), Some("V"));
        // 何も無い所を押すと、外す
        f.clear();
        assert_eq!(f.get(), None);
        // ルートを閉じると、中を選んでいれば外す
        f.select("W/a");
        f.root_closed("V");
        assert_eq!(f.get(), Some("W/a"));
        f.root_closed("W");
        assert_eq!(f.get(), None);
        // 「V/ab」は「V/a」の中ではない
        f.select("V/ab");
        f.removed("V/a");
        assert_eq!(f.get(), Some("V/ab"));
    }

    #[test]
    fn メモ以外のファイルの行を押しても選択を外さない() {
        assert!(!clears_on_press(true));
        assert!(clears_on_press(false));
    }

    #[test]
    fn 新しいメモは設定の保存先_選択中のフォルダ_先頭のルートの順() {
        let mut f = FocusFolder::default();
        f.select("V/顧客A");
        // 設定の保存先があれば、そこ
        assert_eq!(
            new_memo_folder(Some("V/受信箱"), true, &f, Some("V")).as_deref(),
            Some("V/受信箱")
        );
        // 設定の保存先が消えていれば、選択中のフォルダ（開いているメモのフォルダではない）
        assert_eq!(
            new_memo_folder(Some("V/消えた"), false, &f, Some("V")).as_deref(),
            Some("V/顧客A")
        );
        assert_eq!(
            new_memo_folder(None, false, &f, Some("V")).as_deref(),
            Some("V/顧客A")
        );
        // 選んでいなければ、先頭のルート
        f.clear();
        assert_eq!(
            new_memo_folder(None, false, &f, Some("V")).as_deref(),
            Some("V")
        );
        assert_eq!(new_memo_folder(None, false, &f, None), None);
    }
}
