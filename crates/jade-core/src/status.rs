//! メモのステータス（frontmatter の `status`）。Electron 版の `renderer/status.js` と同じ。

use crate::i18n::n_;

/// メモの状態。知らない値（`status: wip` など）は、ステータスなしとして扱う
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Status {
    Active,
    OnHold,
    Done,
    Dropped,
}

impl Status {
    pub const ALL: [Status; 4] = [
        Status::Active,
        Status::OnHold,
        Status::Done,
        Status::Dropped,
    ];

    /// frontmatter に書く値
    pub fn key(self) -> &'static str {
        match self {
            Status::Active => "active",
            Status::OnHold => "on-hold",
            Status::Done => "done",
            Status::Dropped => "dropped",
        }
    }

    /// 検索の語に使う日本語の名前（`status:進行中`。E2E の目印も使う）。言語で変わらないので、画面には出さない
    ///   （画面は `display`。前の名前 `label` は、描く所が古い名前を呼ぶとコンパイルで止まるように消した。docs/i18n.md）
    pub fn search_name(self) -> &'static str {
        match self {
            Status::Active => n_("進行中"),
            Status::OnHold => n_("保留"),
            Status::Done => n_("完了"),
            Status::Dropped => n_("中止"),
        }
    }

    /// 画面に出す名前（今の言語）
    pub fn display(self) -> &'static str {
        crate::i18n::tr(self.search_name())
    }

    /// frontmatter の値から読む。大文字・小文字と、前後をそろって囲む引用符は問わない
    pub fn parse(value: &str) -> Option<Status> {
        let v = value.trim();
        let v = ['"', '\'']
            .iter()
            .find_map(|q| v.strip_prefix(*q).and_then(|s| s.strip_suffix(*q)))
            .unwrap_or(v)
            .trim()
            .to_lowercase();
        Status::ALL.into_iter().find(|s| s.key() == v)
    }

    /// 検索の `status:` の語（小文字）に合うか。値（`active`）でも名前（`進行中`）でもよい
    pub fn matches_query(self, want: &str) -> bool {
        self.key() == want || self.search_name() == want
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_values() {
        assert_eq!(Status::parse("active"), Some(Status::Active));
        assert_eq!(Status::parse(" 'On-Hold' "), Some(Status::OnHold));
        assert_eq!(Status::parse("\"done\""), Some(Status::Done));
        assert_eq!(Status::parse("wip"), None);
        // 片側だけの引用符は外さない
        assert_eq!(Status::parse("\"done"), None);
    }

    #[test]
    fn query_by_key_or_label() {
        assert!(Status::Active.matches_query("active"));
        assert!(Status::Active.matches_query("進行中"));
        assert!(!Status::Active.matches_query("done"));
    }
}
