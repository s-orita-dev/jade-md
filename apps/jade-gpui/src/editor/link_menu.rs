//! リンクの右クリックの項目で使うもの（Electron 版の format.js の linkItems）。メニューは context_menu.rs

use super::*;
use crate::href::Href;

/// 「リンク先をコピー」で写す文字（`[[ ]]` の中身か、リンクの行き先）
pub(super) fn link_target_text(kind: &SpanKind) -> Option<String> {
    match kind {
        SpanKind::Wiki(t) => {
            let mut s = t.target.clone();
            if !t.heading.is_empty() {
                s = format!("{s}#{}", t.heading);
            }
            if !t.alias.is_empty() {
                s = format!("{s}|{}", t.alias);
            }
            Some(s)
        }
        SpanKind::Url(u) => Some(u.clone()),
        SpanKind::Tag(_) => None,
    }
}

/// ファイルへのリンクなら、そのファイルのパス
pub(super) fn file_of(kind: &SpanKind) -> Option<PathBuf> {
    match kind {
        SpanKind::Url(u) => match crate::href::classify(u) {
            Href::File(p) => Some(p),
            _ => None,
        },
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jade_core::links::parse_wiki;

    #[test]
    fn copies_wiki_inner_or_href() {
        let wiki = SpanKind::Wiki(parse_wiki("手順 # 準備 | 手順書"));
        assert_eq!(link_target_text(&wiki).as_deref(), Some("手順#準備|手順書"));
        let url = SpanKind::Url("file:///D:/a.xlsx".into());
        assert_eq!(link_target_text(&url).as_deref(), Some("file:///D:/a.xlsx"));
        // タグはリンクではない（メニューを出さない）
        assert_eq!(link_target_text(&SpanKind::Tag("a".into())), None);
    }

    #[test]
    fn reveal_only_for_file_links() {
        assert_eq!(
            file_of(&SpanKind::Url("file:///D:/資料/a.xlsx".into())),
            Some(PathBuf::from(r"D:\資料\a.xlsx"))
        );
        assert_eq!(
            file_of(&SpanKind::Url(r"\\srv\s\a.txt".into())),
            Some(PathBuf::from(r"\\srv\s\a.txt"))
        );
        assert_eq!(file_of(&SpanKind::Url("https://a.jp".into())), None);
        assert_eq!(file_of(&SpanKind::Url("other.md".into())), None);
        assert_eq!(file_of(&SpanKind::Wiki(parse_wiki("a"))), None);
    }
}
