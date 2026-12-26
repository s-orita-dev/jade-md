//! コールアウト（`> [!NOTE] 題` で始まる引用）の判定（GPUI に依存しない部分）。
//! 種類と別名は Electron 版のヘルプの「コールアウト」と同じ。

use std::ops::Range;

/// コールアウトの種類（色と印が変わる）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CalloutKind {
    Note,
    Tip,
    Important,
    Warning,
    Danger,
}

impl CalloutKind {
    /// `[!…]` の中の名前から（大文字・小文字は区別しない）。知らない名前は NOTE と同じ扱い（Obsidian と同じ）
    pub fn from_name(name: &str) -> Self {
        match name.to_ascii_lowercase().as_str() {
            "tip" | "hint" | "success" | "check" | "done" => Self::Tip,
            "important" | "question" | "faq" => Self::Important,
            "warning" | "caution" | "attention" => Self::Warning,
            "danger" | "error" | "bug" | "failure" => Self::Danger,
            _ => Self::Note,
        }
    }

    /// 1 行目の `> [!NOTE]` の代わりに見せる文字（印と、題が無ければ種類の名前）
    /// 種類の名前（窓枠・ブロックで、箱の上の線や札に出す）
    pub fn label(self) -> &'static str {
        use crate::i18n::tr;
        match self {
            Self::Note => tr("メモ"),
            Self::Tip => tr("ヒント"),
            Self::Important => tr("重要"),
            Self::Warning => tr("注意"),
            Self::Danger => tr("警告"),
        }
    }
}

/// コールアウトの 1 行目の情報
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CalloutHead {
    pub kind: CalloutKind,
    /// `> [!NOTE]-` までの範囲（行の中の位置。後ろの空白も含む）
    pub marker: Range<usize>,
    /// 題を書いていない
    pub untitled: bool,
}

/// 行がコールアウトの 1 行目（`> [!種類]` か `> [!種類]-` / `+`）なら、その情報
pub fn head(line: &str) -> Option<CalloutHead> {
    let indent = line.len() - line.trim_start().len();
    let rest = &line[indent..];
    let after_gt = rest.strip_prefix('>')?;
    let sp = after_gt.len() - after_gt.trim_start().len();
    let body = &after_gt[sp..];
    let inner = body.strip_prefix("[!")?;
    let close = inner.find(']')?;
    let name = &inner[..close];
    if name.is_empty()
        || !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return None;
    }
    let mut end = indent + 1 + sp + 2 + close + 1;
    if line[end..].starts_with(['-', '+']) {
        end += 1;
    }
    let title = &line[end..];
    end += title.len() - title.trim_start().len();
    Some(CalloutHead {
        kind: CalloutKind::from_name(name),
        marker: 0..end,
        untitled: line[end..].trim().is_empty(),
    })
}

/// 行の並び（引用の行かどうかと、行の文字）から、コールアウトに入る行ごとの種類と、1 行目か
pub fn find_callouts(lines: &[(bool, &str)]) -> Vec<Option<(CalloutKind, bool)>> {
    let mut out = vec![None; lines.len()];
    let mut current: Option<CalloutKind> = None;
    for (i, (quote, text)) in lines.iter().enumerate() {
        if !quote {
            current = None;
            continue;
        }
        if let Some(h) = head(text) {
            current = Some(h.kind);
            out[i] = Some((h.kind, true));
        } else if let Some(k) = current {
            out[i] = Some((k, false));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_heads() {
        let h = head("> [!NOTE] 補足").unwrap();
        assert_eq!(h.kind, CalloutKind::Note);
        assert_eq!(&"> [!NOTE] 補足"[h.marker.clone()], "> [!NOTE] ");
        assert!(!h.untitled);
        let h = head(">[!warning]- ログ").unwrap();
        assert_eq!(h.kind, CalloutKind::Warning);
        assert_eq!(&">[!warning]- ログ"[h.marker], ">[!warning]- ");
        assert!(head("> [!bug]").unwrap().untitled);
        assert_eq!(head("> [!bug]").unwrap().kind, CalloutKind::Danger);
        assert_eq!(head("> ふつうの引用"), None);
        assert_eq!(head("> [リンク](x)"), None);
    }

    #[test]
    fn code_inside_a_callout_stays_in_it() {
        let lines = crate::doc::layout_with(
            "> [!NOTE] 題\n> ```js\n> let a = 1\n> ```\n> 後の文\n\n> ```\n> 外\n> ```",
            false,
        );
        let inside: Vec<bool> = lines.iter().map(|l| l.callout.is_some()).collect();
        assert_eq!(
            inside,
            [true, true, true, true, true, false, false, false, false]
        );
    }

    #[test]
    fn callout_blocks() {
        let lines = [
            (true, "> [!TIP] 題"),
            (true, "> 本文"),
            (false, "外"),
            (true, "> 引用"),
        ];
        let c = find_callouts(&lines);
        assert_eq!(c[0], Some((CalloutKind::Tip, true)));
        assert_eq!(c[1], Some((CalloutKind::Tip, false)));
        assert_eq!(c[2], None);
        assert_eq!(c[3], None);
    }
}
