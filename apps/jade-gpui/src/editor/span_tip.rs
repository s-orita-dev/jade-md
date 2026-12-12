//! 本文の文字の一部に付く吹き出し（Electron 版の livepreview.js 378 行・wikilink.js 36〜66 行と同じ文）。
//! 描く側（render.rs）は、行の文字を InteractiveText にして、マウスの下の文字の位置でこれを呼ぶ

use crate::doc::{DocLine, SpanKind};
use crate::i18n::tr;
use crate::inline::Inline;

/// 行の描き方（吹き出しの決め方に使う）
#[derive(Clone, Copy)]
pub struct LineState {
    /// 記号を隠して描いている行か
    pub concealed: bool,
    /// カーソルが行に触れているか（記号を見せている編集中の行）
    pub active: bool,
    /// 設定の「記号を常に表示」
    pub always_marks: bool,
}

/// 行の文字（`DocLine::text`）の `col` の位置の吹き出し。無ければ None。`link_exists` は `[[ ]]` の先があるか
pub fn span_tip(
    line: &DocLine,
    col: usize,
    state: LineState,
    link_exists: &dyn Fn(&str) -> bool,
) -> Option<String> {
    // 脚注の番号（[^ ] を隠して描いている行だけ。livepreview.js 378 行）
    if state.concealed
        && line
            .inline
            .iter()
            .any(|(r, k)| matches!(k, Inline::Footnote(_)) && r.contains(&col))
    {
        return Some(tr("脚注へ移る").into());
    }
    let span = line.spans.iter().find(|s| s.range.contains(&col))?;
    match &span.kind {
        // [[リンク]]: リンク先（見出し付きなら #見出し）。無いメモは「（まだ無いメモ。クリックで作成）」を添える（wikilink.js 36 行）。
        // 記号を常に見せる設定では、クリックはカーソルを置き、Ctrl+クリックで開く（48 行）。記号を隠した行はそのまま（56 行）
        SpanKind::Wiki(t) if state.always_marks || state.concealed => {
            let mut s = t.target.clone();
            if !t.heading.is_empty() {
                s = format!("{s}#{}", t.heading);
            }
            if !link_exists(&t.target) {
                s.push_str(tr("（まだ無いメモ。クリックで作成）"));
            }
            Some(if state.always_marks {
                crate::i18n::tf!("{s}（Ctrl+クリックで開く）", s = s)
            } else {
                s
            })
        }
        // 本文に書いたファイルのパス: カーソルが行に触れていなければ（wikilink.js 64〜66 行。記号を常に表示でも同じ）
        SpanKind::Url(_)
            if !state.active
                && crate::href::bare_paths(&line.text)
                    .iter()
                    .any(|r| r.contains(&col)) =>
        {
            Some(tr("クリックで開く").into())
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str) -> DocLine {
        crate::doc::layout_with(text, false).remove(0)
    }

    fn col(l: &DocLine, needle: &str) -> usize {
        l.text.find(needle).expect("文字がある")
    }

    const SHOWN: LineState = LineState {
        concealed: true,
        active: false,
        always_marks: false,
    };
    const EDITING: LineState = LineState {
        concealed: false,
        active: true,
        always_marks: false,
    };
    const ALWAYS: LineState = LineState {
        concealed: false,
        active: false,
        always_marks: true,
    };

    #[test]
    fn footnote_only_when_concealed() {
        let l = line("本文[^1]の続き");
        let c = col(&l, "1");
        assert_eq!(
            span_tip(&l, c, SHOWN, &|_| true).as_deref(),
            Some("脚注へ移る")
        );
        assert_eq!(span_tip(&l, c, EDITING, &|_| true), None);
    }

    #[test]
    fn wiki_link_titles() {
        let l = line("[[手順#準備]] と [[無い]]");
        let exists = |t: &str| t == "手順";
        assert_eq!(
            span_tip(&l, col(&l, "手順"), ALWAYS, &exists).as_deref(),
            Some("手順#準備（Ctrl+クリックで開く）")
        );
        assert_eq!(
            span_tip(&l, col(&l, "無い"), ALWAYS, &exists).as_deref(),
            Some("無い（まだ無いメモ。クリックで作成）（Ctrl+クリックで開く）")
        );
        // 記号を隠した行は、リンク先だけ
        assert_eq!(
            span_tip(&l, col(&l, "手順"), SHOWN, &exists).as_deref(),
            Some("手順#準備")
        );
        // 編集中の行（記号を見せている）は出さない
        assert_eq!(span_tip(&l, col(&l, "手順"), EDITING, &exists), None);
    }

    #[test]
    fn bare_path_unless_the_line_is_being_edited() {
        let l = line(r"資料は D:\共有\見積.xlsx を見る");
        let c = col(&l, "共有");
        assert_eq!(
            span_tip(&l, c, SHOWN, &|_| true).as_deref(),
            Some("クリックで開く")
        );
        // 記号を常に表示の設定でも、カーソルが無い行なら出す
        assert_eq!(
            span_tip(&l, c, ALWAYS, &|_| true).as_deref(),
            Some("クリックで開く")
        );
        assert_eq!(span_tip(&l, c, EDITING, &|_| true), None);
    }
}
