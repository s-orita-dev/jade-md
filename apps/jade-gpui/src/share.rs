//! 共有モード（F5）の見せる範囲。出典は Electron 版の `share.js`。
//!
//! 共有モードの間は、始めたときのメモのフォルダ（とその下）のメモだけを画面に出す（ウェブ会議の画面共有で、
//! ほかの顧客・案件のメモ名を映さないため）。範囲はここに 1 つだけ持ち、メモを開く・Ctrl+P の候補・
//! リンクのプレビューが同じ判定を使う。

use std::cell::{Cell, RefCell};

use crate::i18n::{n_, tr};

thread_local! {
    /// 共有モードの見せる範囲（フォルダの仮想パス）。共有モードでなければ None。GPUI の画面は 1 つのスレッドで動く
    static SCOPE: RefCell<Option<String>> = const { RefCell::new(None) };
    /// 共有中も本文を編集できるか（設定の `shareEdit` が `body`。始めたときに読み、共有中は変わらない）
    static EDIT_BODY: Cell<bool> = const { Cell::new(false) };
    /// この共有モードの間に、閲覧専用のお知らせを出したか（Electron 版 lock.js の shareNotified）
    static NOTIFIED: Cell<bool> = const { Cell::new(false) };
}

/// 共有モードを始める（`Some`）・終える（`None`）。`edit_body` は、共有中も本文を編集できるか
pub fn set_scope(scope: Option<String>, edit_body: bool) {
    EDIT_BODY.with(|e| e.set(scope.is_some() && edit_body));
    NOTIFIED.with(|n| n.set(false));
    SCOPE.with(|s| *s.borrow_mut() = scope);
}

/// 共有中に閲覧専用のタブで打ったときのお知らせを、いま出してよいか。共有モード 1 回につき最初の 1 回だけ true
/// （Electron 版と同じ。タブを替えて打っても、同じ共有モードの間は出し直さない）
pub fn first_locked_notice() -> bool {
    is_sharing() && !NOTIFIED.with(|n| n.replace(true))
}

/// 共有モード中に、ファイルを選ぶ画面を開こうとしたときの知らせ（Electron 版 format.js 158 行と同じ文）
const PICK_BLOCKED: &str =
    n_("共有モード中は、ファイルを選ぶ画面を開けません（他のフォルダ名が映るため）");

/// 共有モード中に、まだ無いメモへのリンクを押したときの知らせ（Electron 版 wiki.js 33 行と同じ文）
const LINK_CREATE_BLOCKED: &str = n_("共有モード中は、リンク先のメモを作れません");

/// ファイルを選ぶ画面を開くのを止めるか（止めるなら知らせる文）。挿入の「画像」「ファイルへのリンク…」が使う
pub fn file_pick_blocked() -> Option<&'static str> {
    is_sharing().then(|| tr(PICK_BLOCKED))
}

/// まだ無いメモへのリンクからメモを作るのを止めるか（止めるなら知らせる文）
pub fn link_create_blocked() -> Option<&'static str> {
    is_sharing().then(|| tr(LINK_CREATE_BLOCKED))
}

/// 共有中も本文を編集できるか（共有モードでなければ false）
pub fn edit_body() -> bool {
    EDIT_BODY.with(Cell::get)
}

pub fn is_sharing() -> bool {
    SCOPE.with(|s| s.borrow().is_some())
}

/// 共有モードの見せる範囲（共有モードでなければ None）。見出しの一覧を、範囲ごとに覚えておく鍵に使う
pub fn scope() -> Option<String> {
    SCOPE.with(|s| s.borrow().clone())
}

/// `folder` のメモを、いま画面に出してよいか（共有モードでなければ、いつでもよい）
pub fn allows(folder: &str) -> bool {
    SCOPE.with(|s| {
        s.borrow()
            .as_deref()
            .is_none_or(|scope| in_scope(folder, scope))
    })
}

/// `folder` のメモを、入力候補に出してよいか（Electron 版 folders.js 68 行の visibleMemos）:
/// 隠したフォルダ（`hidden`）の外で、共有の範囲の中
pub fn visible(folder: &str, hidden: &[String]) -> bool {
    !crate::tree::is_hidden(folder, hidden) && allows(folder)
}

/// `folder` が `scope` か、その下のフォルダか（Electron 版の folders.js の isInside）
pub fn in_scope(folder: &str, scope: &str) -> bool {
    folder == scope
        || folder
            .strip_prefix(scope)
            .is_some_and(|rest| rest.starts_with('/'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 範囲のフォルダとその下だけを見せる() {
        assert!(in_scope("Vault/顧客/A社", "Vault/顧客/A社"));
        assert!(in_scope("Vault/顧客/A社/議事録", "Vault/顧客/A社"));
        assert!(!in_scope("Vault/顧客/B社", "Vault/顧客/A社"));
        assert!(!in_scope("Vault/顧客", "Vault/顧客/A社"));
        // 名前の前の方が同じだけのフォルダは、範囲の外
        assert!(!in_scope("Vault/顧客/A社2", "Vault/顧客/A社"));
    }

    #[test]
    fn 共有モードでなければすべて見せる() {
        set_scope(None, false);
        assert!(allows("Vault/顧客/B社"));
        set_scope(Some("Vault/顧客/A社".into()), false);
        assert!(allows("Vault/顧客/A社"));
        assert!(!allows("Vault/顧客/B社"));
        set_scope(None, false);
        assert!(!is_sharing());
    }

    #[test]
    fn 共有中の閲覧専用のお知らせは共有モード1回につき1回() {
        set_scope(None, false);
        assert!(!first_locked_notice());
        set_scope(Some("Vault/A".into()), false);
        assert!(first_locked_notice());
        assert!(!first_locked_notice());
        // 終えて始め直すと、また 1 回出す
        set_scope(None, false);
        set_scope(Some("Vault/A".into()), false);
        assert!(first_locked_notice());
        set_scope(None, false);
    }

    #[test]
    fn 共有中はファイルを選ぶ画面もリンク先のメモ作りも止める() {
        set_scope(None, false);
        assert_eq!(file_pick_blocked(), None);
        assert_eq!(link_create_blocked(), None);
        // 本文を編集できる設定でも止める
        set_scope(Some("Vault/A".into()), true);
        assert_eq!(
            file_pick_blocked(),
            Some("共有モード中は、ファイルを選ぶ画面を開けません（他のフォルダ名が映るため）")
        );
        assert_eq!(
            link_create_blocked(),
            Some("共有モード中は、リンク先のメモを作れません")
        );
        set_scope(None, false);
    }

    #[test]
    fn 本文を編集できるのは共有中だけ() {
        set_scope(Some("Vault/顧客/A社".into()), true);
        assert!(edit_body());
        // 終えたら、設定が「本文だけ編集できる」でも編集の許しは残らない
        set_scope(None, true);
        assert!(!edit_body());
        set_scope(Some("Vault/顧客/A社".into()), false);
        assert!(!edit_body());
        set_scope(None, false);
    }
}
