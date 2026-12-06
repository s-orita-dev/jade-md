//! 読み直しを越えて持つ、メモの指し先

use jade_core::Vault;

/// メモの指し先（仮想パス）。Vault の番号は、読み直しで変わる（並びは仮想パスの順なので、1 つ消えると後ろがずれる）。
/// 読み直しを越えて持つもの（開いているメモ・右クリックのメニュー・リンクの行）は番号でなくこれで持ち、
/// 使うたびに `resolve` で今の Vault から引き直す（Electron 版がメモを id で持つのと同じ）
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MemoRef(String);

impl MemoRef {
    /// 今の Vault の番号から作る（範囲の外なら None）
    pub fn of(vault: &Vault, idx: usize) -> Option<Self> {
        vault.memos().get(idx).map(|m| Self(m.file.clone()))
    }

    /// 今の Vault での番号（ファイルが無くなっていれば None）
    pub fn resolve(&self, vault: &Vault) -> Option<usize> {
        vault.find(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jade_core::frontmatter;
    use jade_core::vault::{Memo, Vault};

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

    fn vault(files: &[&str]) -> Vault {
        Vault::new(
            files
                .iter()
                .map(|f| memo(f, "---\nstatus: active\n---\n本文\n"))
                .collect(),
        )
    }

    #[test]
    fn 消えたメモは隣のメモを指さない() {
        let before = vault(&["V/a.md", "V/b.md", "V/c.md"]);
        let b = MemoRef::of(&before, 1).unwrap();
        // ほかのアプリで b が消された（並びは仮想パスの順なので、番号 1 は c になる）
        let after = vault(&["V/a.md", "V/c.md"]);
        assert_eq!(after.memos()[1].file, "V/c.md", "番号のままだと隣を指す");
        assert_eq!(b.resolve(&after), None);
    }

    #[test]
    fn 並びの最後のメモが消えても引ける() {
        let before = vault(&["V/a.md", "V/b.md", "V/c.md"]);
        let c = MemoRef::of(&before, 2).unwrap();
        let after = vault(&["V/a.md", "V/b.md"]);
        // 番号 2 は新しい件数と同じ（`status_of(2)` は範囲の外で panic する）
        assert_eq!(after.len(), 2);
        assert_eq!(c.resolve(&after), None);
    }

    #[test]
    fn 前にメモが増えても同じメモを引く() {
        let before = vault(&["V/b.md", "V/c.md"]);
        let c = MemoRef::of(&before, 1).unwrap();
        let after = vault(&["V/a.md", "V/b.md", "V/c.md"]);
        assert_eq!(c.resolve(&after), Some(2));
    }

    /// 画面の状態の欄のうち、説明に「メモの番号」とあるもの（番号で持つ欄）の名前
    fn index_fields(src: &str) -> Vec<String> {
        let lines: Vec<&str> = src.lines().collect();
        lines
            .windows(2)
            .filter(|w| w[0].trim_start().starts_with("///") && w[0].contains("メモの番号"))
            .filter_map(|w| {
                Some(
                    w[1].trim()
                        .split_once(':')?
                        .0
                        .trim_start_matches("pub ")
                        .to_owned(),
                )
            })
            .collect()
    }

    /// 番号で持ってよいのは、読み直しのたびに作り直す欄だけ（`on_loaded` が update_results・quick_after_reload で作り直す）。
    /// それ以外は MemoRef で持つ。番号の欄を足したら、作り直すか MemoRef にする
    #[test]
    fn 読み直しを越えて番号で持つ欄が無い() {
        const REBUILT: [&str; 2] = ["results", "items"];
        let fields = index_fields(include_str!("app/mod.rs"));
        let stale: Vec<&String> = fields
            .iter()
            .filter(|f| !REBUILT.contains(&f.as_str()))
            .collect();
        assert!(stale.is_empty(), "番号で持つ欄: {stale:?}");
        // 見落としの実例（レビュー 6 の 5 の前の形）を見つけられる
        let before = concat!(
            "    /// 一覧のメモの右クリックのメニュー（出した位置, メモの番号）\n",
            "    memo_menu: Option<(Point<Pixels>, usize)>,\n",
        );
        assert_eq!(index_fields(before), ["memo_menu"]);
    }

    #[test]
    fn 範囲の外の番号からは作らない() {
        assert_eq!(MemoRef::of(&vault(&["V/a.md"]), 1), None);
    }
}
