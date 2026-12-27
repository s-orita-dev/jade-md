//! 読み直しの後に、ファイルが無くなったメモのタブを外す（Electron 版の renderer/nav.js 241〜251 行の renderTabs）。
//!
//! 起動の 1 段目（前の起動のキャッシュ）で戻したタブのメモが、2 段目（実際のフォルダ）で無くなっていたときや、
//! 外のアプリでメモを消したときに、タブだけが残らないようにする。未保存の変更があるタブは残す
//! （Electron 版の vault.js 112〜120 行。保存すると作り直す）。

use super::*;
use crate::i18n::{tf, tr};

/// このタブを外すか。`file` はタブの仮想パス、`is_new` は保存していない新しいメモか、`dirty` は未保存の変更があるか、
/// `memo_exists` は今の Vault にそのメモがあるか、`is_file` はツリーに出すメモ以外のファイル（画像など）のタブか
fn tab_is_gone(file: &str, is_new: bool, dirty: bool, memo_exists: bool, is_file: bool) -> bool {
    !file.is_empty() && !is_new && !dirty && !memo_exists && !is_file && !help::is_help(file)
}

/// 読み直しの前と後の、開いているタブ 1 つ分の様子（知らせを決めるのに使う）
pub(super) struct ReloadedTab<'a> {
    /// 知らせに出すメモの呼び方（Electron 版の vault.js 102 行の memoLabel。「題」か「共有範囲外のメモ」）
    pub label: &'a str,
    pub dirty: bool,
    /// 読み直しの前の一覧にあったか・後の一覧にあるか
    pub was_listed: bool,
    pub listed: bool,
    /// フォルダの外のメモか（app/loose.rs）
    pub loose: bool,
    /// この読み直しで、外での更新の帯が出たか
    pub newly_outdated: bool,
    /// 出しているタブか
    pub active: bool,
}

/// 読み直しで、外のアプリで更新・移動・削除されたメモの知らせ（Electron 版の vault.js 109〜142 行）
pub(super) fn reload_notices(tabs: &[ReloadedTab]) -> Vec<String> {
    tabs.iter()
        .filter_map(|t| {
            if t.dirty && t.was_listed && !t.listed && t.loose {
                Some(tf!(
                    "{label}のファイルが、他のアプリで移動・削除されました。編集中の内容は、このタブに残しています",
                    label = t.label
                ))
            } else if t.dirty && t.was_listed && !t.listed {
                // 編集中の内容は捨てない。保存すると、ファイルを作り直す
                Some(tf!(
                    "{label}のファイルが、他のアプリで移動・削除されました。編集中の内容を保存すると作り直します",
                    label = t.label
                ))
            } else if t.newly_outdated && !t.active {
                Some(tf!(
                    "{label}が他のアプリで更新されました（未保存の編集があるタブです）",
                    label = t.label
                ))
            } else {
                None
            }
        })
        .collect()
}

/// 知らせに出すメモの名前。共有範囲の外のメモは題を出さない（Electron 版の memoLabel）
pub(super) fn tab_label(file: &str, folder: &str) -> String {
    if !crate::share::allows(folder) {
        return tr("共有範囲外のメモ").to_owned();
    }
    let label = super::rename::memo_label(file);
    tf!(
        "「{title}」",
        title = label.rsplit('/').next().unwrap_or("")
    )
}

impl JadeApp {
    /// 読み直しの後に、外のアプリで更新・移動・削除された、開いているメモを知らせる（reload_notices）。
    /// `was_listed` は読み直しの前の一覧にあったメモ、`outdated` はこの読み直しで外での更新の帯を出したメモ
    pub(super) fn notify_reloaded_tabs(
        &mut self,
        vault: &Vault,
        was_listed: &HashSet<String>,
        outdated: &[String],
        cx: &mut Context<Self>,
    ) {
        let _span = crate::jank::span("読み直し: タブの知らせ");
        let active = self.doc.as_ref().map(|d| d.editor.clone());
        let info: Vec<(String, bool, bool, bool, bool, bool)> = self
            .editors
            .iter()
            // フォルダの外のメモは、そのファイルを読んだときに知らせる（loose.rs の on_loose_read）
            .filter(|(f, o)| !o.editor.read(cx).is_new && !crate::vpath::is_loose(f))
            .map(|(file, o)| {
                let e = o.editor.read(cx);
                (
                    tab_label(file, &e.folder),
                    e.is_dirty(),
                    was_listed.contains(file),
                    vault.find(file).is_some(),
                    outdated.contains(file),
                    active.as_ref() == Some(&o.editor),
                )
            })
            .collect();
        let tabs: Vec<ReloadedTab> = info
            .iter()
            .map(
                |(label, dirty, was_listed, listed, newly_outdated, active)| ReloadedTab {
                    label,
                    dirty: *dirty,
                    was_listed: *was_listed,
                    listed: *listed,
                    newly_outdated: *newly_outdated,
                    active: *active,
                    loose: false,
                },
            )
            .collect();
        let notices = reload_notices(&tabs);
        if !notices.is_empty() {
            self.notify(notices.join("\n"));
        }
    }

    /// 両方のペインから、ファイルが無くなったメモのタブを外す（読み直しの後に呼ぶ）。出していたタブを外したペインは、
    /// 残りのタブを出す（Electron 版の nav.js 251 行の showFallback）
    pub(super) fn prune_gone_tabs(&mut self, vault: &Vault, cx: &mut Context<Self>) {
        let _span = crate::jank::span("読み直し: 無くなったタブを外す");
        let editors: Vec<Entity<Editor>> = self
            .tabs
            .items()
            .iter()
            .chain(self.other.iter().flat_map(|p| p.tabs.items()))
            .map(|t| t.id.clone())
            .collect();
        let gone: Vec<Entity<Editor>> = editors
            .into_iter()
            .filter(|e| {
                let ed = e.read(cx);
                tab_is_gone(
                    &ed.file,
                    ed.is_new,
                    // 表のセルに打った、まだ確定していない字も、未保存の変更とみなす（タブを閉じて失わない）
                    ed.is_dirty() || ed.has_pending_input(cx),
                    vault.find(&ed.file).is_some() || crate::vpath::is_loose(&ed.file),
                    self.files.iter().any(|f| f.file == ed.file),
                )
            })
            .collect();
        self.discard_gone(&gone, cx);
    }

    /// ファイルが無くなったタブを外し、何も出していなければ残りのタブを出す
    pub(super) fn discard_gone(&mut self, gone: &[Entity<Editor>], cx: &mut Context<Self>) {
        if gone.is_empty() {
            return;
        }
        for e in gone {
            self.discard_tab(e, cx);
        }
        // 出していたメモが無くなって何も出していなければ、残りのタブを出す
        if self.doc.is_none()
            && let Some(next) = self.tabs.active().cloned()
        {
            self.activate_tab(next, cx);
        }
        self.save_ui(cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tab(label: &str) -> ReloadedTab<'_> {
        ReloadedTab {
            label,
            dirty: false,
            was_listed: true,
            listed: true,
            newly_outdated: false,
            active: false,
            loose: false,
        }
    }

    /// フォルダの外のメモは、保存しても作り直さないので、そう書かない
    #[test]
    fn 外のメモのファイルが消えたら_内容が残っていることを知らせる() {
        let gone = ReloadedTab {
            dirty: true,
            listed: false,
            loose: true,
            ..tab("「議事録」")
        };
        assert_eq!(
            reload_notices(&[gone]),
            vec!["「議事録」のファイルが、他のアプリで移動・削除されました。編集中の内容は、このタブに残しています".to_owned()]
        );
    }

    /// 未保存の編集があるタブのメモが外で消えたら、出していないタブでも知らせる（vault.js 120 行）。
    /// 出していないタブのメモが外で更新されたら知らせる（141 行。出しているタブは帯で分かる）
    #[test]
    fn reload_notices_follow_electron() {
        let gone = ReloadedTab {
            dirty: true,
            listed: false,
            ..tab("「議事録」")
        };
        let updated = ReloadedTab {
            dirty: true,
            newly_outdated: true,
            ..tab("「見積」")
        };
        let shown_updated = ReloadedTab {
            active: true,
            ..updated
        };
        // 未保存でないタブ・前から無かったメモ・出しているタブの更新は知らせない
        let clean_gone = ReloadedTab {
            listed: false,
            ..tab("「手順」")
        };
        let already_gone = ReloadedTab {
            was_listed: false,
            ..gone
        };
        assert_eq!(
            reload_notices(&[gone, updated, shown_updated, clean_gone, already_gone]),
            vec![
                "「議事録」のファイルが、他のアプリで移動・削除されました。編集中の内容を保存すると作り直します".to_owned(),
                "「見積」が他のアプリで更新されました（未保存の編集があるタブです）".to_owned(),
            ]
        );
    }

    #[test]
    fn tabs_of_deleted_memos_close_unless_edited() {
        // ファイルが無くなったメモのタブは外す（キャッシュには有ったが、実際のフォルダには無いものも）
        assert!(tab_is_gone("V/表.md", false, false, false, false));
        // 未保存の変更があれば残す
        assert!(!tab_is_gone("V/表.md", false, true, false, false));
        // あるメモ・保存していない新しいメモ・画像のファイル・ヘルプは外さない
        assert!(!tab_is_gone("V/画像.md", false, false, true, false));
        assert!(!tab_is_gone("", true, false, false, false));
        assert!(!tab_is_gone("V/図.png", false, false, false, true));
        assert!(!tab_is_gone(
            crate::editor::HELP_KEY,
            false,
            false,
            false,
            false
        ));
    }
}
