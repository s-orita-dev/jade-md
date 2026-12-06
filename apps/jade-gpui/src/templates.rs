//! テンプレート（Electron 版の templates.js。GPUI に依存しない部分）。
//! 設定の「テンプレートフォルダ」に置いたメモを、新しいメモのひな形にする（Obsidian と同じ考え方）。
//! - 中の `%date%`（2026-01-15）・`%time%`（09:30）・`%title%`（作るメモのタイトル）は、作るときに置き換える
//! - frontmatter（tags など）は引き継ぐ。frontmatter の `title`（例: `title: 議事録 %date%`）は、
//!   作るメモのタイトルにする（引き継がない）

/// 置き換える値
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vars {
    pub date: String,
    pub time: String,
    pub title: String,
}

/// `%date%`・`%time%`・`%title%` を置き換える
pub fn fill(text: &str, v: &Vars) -> String {
    text.replace("%date%", &v.date)
        .replace("%time%", &v.time)
        .replace("%title%", &v.title)
}

/// 先頭と末尾の引用符を外す
fn unquote(s: &str) -> &str {
    let s = s.trim();
    let s = s.strip_prefix(['"', '\'']).unwrap_or(s);
    s.strip_suffix(['"', '\'']).unwrap_or(s)
}

/// テンプレートの frontmatter の title（作るメモのタイトルの形。無ければ None）
pub fn title_pattern(title: Option<&str>) -> Option<String> {
    title
        .map(unquote)
        .filter(|t| !t.is_empty())
        .map(str::to_owned)
}

/// テンプレートの frontmatter（元の文字）を、新しいメモ用にする（title の行を除き、`%date%` などを置き換える）。
/// 項目が残らなければ None
pub fn meta_for(raw: Option<&str>, v: &Vars) -> Option<String> {
    let text = raw?
        .split('\n')
        .filter(|l| !l.starts_with("title:"))
        .collect::<Vec<_>>()
        .join("\n");
    let text = fill(&text, v);
    (!text.trim().is_empty()).then_some(text)
}

/// 作るメモのタイトル（templates.js 40 行）: frontmatter の title の形（`title_pattern`）があれば、それを埋めた名前。
/// 無ければ `auto`（Ctrl+N と同じ設定の初期タイトル。空欄の設定なら None）
pub fn new_title(pattern: Option<&str>, v: &Vars, auto: Option<String>) -> Option<String> {
    match pattern {
        Some(p) => Some(jade_core::save::file_stem_from_body(&fill(p, v))),
        None => auto,
    }
}

/// テンプレートのフォルダ（仮想パス）の中のメモか（下のフォルダも含む）
pub fn is_template(folder: &str, template_folder: &str) -> bool {
    folder == template_folder || folder.starts_with(&format!("{template_folder}/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// title の形が無いテンプレートは、Ctrl+N と同じ設定の初期タイトル（日付・日時）を使い、%title% にも入れる
    #[test]
    fn title_falls_back_to_the_new_memo_title() {
        let v = vars();
        assert_eq!(
            new_title(Some("議事録 %date%"), &v, Some("2026-01-15 0930".into())).as_deref(),
            Some("議事録 2026-01-15")
        );
        assert_eq!(
            new_title(None, &v, Some("2026-01-15 0930".into())).as_deref(),
            Some("2026-01-15 0930")
        );
        // 初期タイトルが空欄の設定なら、空のまま（保存のときに本文の 1 行目から決める）
        assert_eq!(new_title(None, &v, None), None);
    }

    fn vars() -> Vars {
        Vars {
            date: "2026-01-15".into(),
            time: "09:30".into(),
            title: "議事録 2026-01-15".into(),
        }
    }

    #[test]
    fn fills_placeholders() {
        assert_eq!(
            fill("# %title%\n%date% %time% %other%", &vars()),
            "# 議事録 2026-01-15\n2026-01-15 09:30 %other%"
        );
    }

    #[test]
    fn frontmatter_drops_title() {
        assert_eq!(
            meta_for(
                Some("title: 議事録 %date%\ntags: [会議]\ncreated: %date%"),
                &vars()
            )
            .as_deref(),
            Some("tags: [会議]\ncreated: 2026-01-15")
        );
        assert_eq!(meta_for(Some("title: x"), &vars()), None);
        assert_eq!(meta_for(None, &vars()), None);
        assert_eq!(
            title_pattern(Some("\"議事録 %date%\"")).as_deref(),
            Some("議事録 %date%")
        );
        assert_eq!(title_pattern(Some("  ")), None);
    }

    #[test]
    fn template_folder() {
        assert!(is_template("V/テンプレート", "V/テンプレート"));
        assert!(is_template("V/テンプレート/会議", "V/テンプレート"));
        assert!(!is_template("V/テンプレート2", "V/テンプレート"));
    }
}
