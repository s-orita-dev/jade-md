//! 本文の下の帯に出す、保存の状態と文字数（Electron 版の `docstats.js`・`savestatus.js`）。
//!
//! - 文字数は改行を除いて数える。`char` はコードポイントなので、絵文字（UTF-16 のサロゲートペア）も 1 文字
//! - 行数は改行の数 + 1（末尾が改行なら、その後ろの空の行も数える。CodeMirror の `doc.lines` と同じ）
//! - 保存の状態は、新規 → 保存の失敗 → 未保存の変更 → 最後の保存、の順に見る。
//!   失敗は、次に保存できるまで残す（編集を続けても、保存されていないことは変わらないため）

use crate::i18n::{tf, tr};

/// 最後の保存の結果（タブごとに持つ）
#[derive(Clone, Debug, PartialEq)]
pub struct LastSave {
    pub kind: SaveKind,
    /// 保存した時刻（`HH:MM`）
    pub at: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum SaveKind {
    /// Ctrl+S で保存した
    Saved,
    /// 自動保存で保存した
    Auto,
    /// 保存できなかった（理由）
    Failed(String),
}

/// 状態の文字の色分け
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tone {
    Saved,
    Dirty,
    Error,
    /// 閲覧専用だけ（style.css 463 行の .e-save.locked。強調色）
    Locked,
}

/// 帯に出す保存の状態。開いたまま、まだ編集も保存もしていなければ None（何も出さない）
pub fn save_status(is_new: bool, dirty: bool, last: Option<&LastSave>) -> Option<(String, Tone)> {
    if is_new {
        return Some((tr("新規（未保存）").into(), Tone::Dirty));
    }
    if let Some(LastSave {
        kind: SaveKind::Failed(_),
        ..
    }) = last
    {
        return Some((tr("保存できませんでした").into(), Tone::Error));
    }
    if dirty {
        return Some((tr("未保存の変更あり").into(), Tone::Dirty));
    }
    match last {
        Some(LastSave {
            kind: SaveKind::Saved,
            at,
        }) => Some((tf!("保存しました {at}", at = at), Tone::Saved)),
        Some(LastSave {
            kind: SaveKind::Auto,
            at,
        }) => Some((tf!("自動保存しました {at}", at = at), Tone::Saved)),
        _ => None,
    }
}

/// 改行を除いた文字数
pub fn count_chars(text: &str) -> usize {
    text.chars().filter(|&c| c != '\n' && c != '\r').count()
}

/// 行数（空の本文も 1 行）
pub fn count_lines(text: &str) -> usize {
    text.bytes().filter(|&b| b == b'\n').count() + 1
}

/// 文字数の表示の組（Electron 版の docstats.js の .c-sel・.c-chars・.c-lines）
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stat {
    Selected,
    Chars,
    Lines,
}

/// 文字数の表示の組の並び。選んでいれば先頭に選んだ文字数
pub fn stats_parts(chars: usize, lines: usize, selected: usize) -> Vec<(Stat, String)> {
    let mut parts = Vec::with_capacity(3);
    if selected > 0 {
        parts.push((Stat::Selected, tf!("選択 {n} 文字", n = group(selected))));
    }
    parts.push((Stat::Chars, tf!("{n} 文字", n = group(chars))));
    parts.push((Stat::Lines, tf!("{n} 行", n = group(lines))));
    parts
}

/// 文字数の表示（Electron 版と同じく、組の間は全角の空白）
pub fn stats_text(chars: usize, lines: usize, selected: usize) -> String {
    stats_parts(chars, lines, selected)
        .into_iter()
        .map(|(_, t)| t)
        .collect::<Vec<_>>()
        .join("\u{3000}")
}

/// 3 桁ごとにカンマを入れる（`toLocaleString('ja-JP')` と同じ）
fn group(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// 保存の状態にマウスを乗せたときの説明（Electron 版の savestatus.js 35〜39 行の title と同じ）。無ければ None
pub fn save_status_tip(is_new: bool, dirty: bool, last: Option<&LastSave>) -> Option<String> {
    if is_new {
        return Some(tr("Ctrl+S で保存すると、ファイルが作られます").into());
    }
    if let Some(LastSave {
        kind: SaveKind::Failed(reason),
        ..
    }) = last
    {
        return Some(tf!(
            "{reason}\n（Ctrl+S でもう一度保存できます）",
            reason = reason
        ));
    }
    dirty.then(|| tr("Ctrl+S で保存").into())
}

/// 閲覧専用のタブの、右下の保存の状態と吹き出し（savestatus.js 24〜31 行の saveStatusOf）。
/// 状態があれば「閲覧専用 ・ 状態」にして、吹き出しの頭に鍵の案内を足す。状態が無ければ「閲覧専用」だけ。
/// 状態の帯では添えない（帯の左端の札に出す。savestatus.js 45〜49 行の barStatusOf）
pub fn with_lock(
    status: Option<(String, Tone)>,
    tip: Option<String>,
    locked: bool,
) -> (Option<(String, Tone)>, Option<String>) {
    if !locked {
        return (status, tip);
    }
    let lock_tip =
        tr("書き換えられません（ペイン右上の鍵ボタンか Ctrl+Shift+E で編集できるようにします）");
    match status {
        Some((text, tone)) => (
            Some((tf!("閲覧専用 ・ {text}", text = text), tone)),
            Some(match tip {
                Some(t) => format!("{lock_tip}\n{t}"),
                None => lock_tip.into(),
            }),
        ),
        None => (
            Some((tr("閲覧専用").into(), Tone::Locked)),
            Some(lock_tip.into()),
        ),
    }
}

/// 本文の位置（Electron 版の docstats.js 26〜34 行の renderPos と同じ）: 先頭・末尾、その間は見えている範囲の上の端が
/// 全体の何 % か。`top` はスクロールした量、`max` はスクロールできる量（px）。はみ出していなければ None
pub fn scroll_position(top: f32, max: f32) -> Option<String> {
    if max <= 1. {
        return None;
    }
    Some(if top <= 1. {
        tr("先頭").into()
    } else if top >= max - 1. {
        tr("末尾").into()
    } else {
        format!("{}%", (top / max * 100.).round())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn last(kind: SaveKind) -> LastSave {
        LastSave {
            kind,
            at: "14:32".into(),
        }
    }

    /// 閲覧専用のタブは、右下の保存の状態に「閲覧専用」と添え、吹き出しで解除の仕方を案内する（前は何も添えなかった）
    #[test]
    fn 閲覧専用のタブは保存の状態に添える() {
        const TIP: &str =
            "書き換えられません（ペイン右上の鍵ボタンか Ctrl+Shift+E で編集できるようにします）";
        // 状態が無い（開いたまま）: 「閲覧専用」だけ
        assert_eq!(
            with_lock(None, None, true),
            (Some(("閲覧専用".into(), Tone::Locked)), Some(TIP.into()))
        );
        // 状態があれば添える。吹き出しは、案内の後ろに元の吹き出し
        let dirty = save_status(false, true, None);
        let tip = save_status_tip(false, true, None);
        assert_eq!(
            with_lock(dirty, tip, true),
            (
                Some(("閲覧専用 ・ 未保存の変更あり".into(), Tone::Dirty)),
                Some(format!(
                    "{TIP}
Ctrl+S で保存"
                ))
            )
        );
        // 吹き出しの無い状態（保存しました）は、案内だけ
        let saved = save_status(false, false, Some(&last(SaveKind::Saved)));
        assert_eq!(
            with_lock(saved, None, true),
            (
                Some(("閲覧専用 ・ 保存しました 14:32".into(), Tone::Saved)),
                Some(TIP.into())
            )
        );
        // 閲覧専用でなければ、そのまま
        assert_eq!(with_lock(None, None, false), (None, None));
    }

    #[test]
    fn 本文の位置は先頭・末尾・割合() {
        assert_eq!(scroll_position(0., 0.5), None);
        assert_eq!(scroll_position(0., 300.).as_deref(), Some("先頭"));
        assert_eq!(scroll_position(299.5, 300.).as_deref(), Some("末尾"));
        assert_eq!(scroll_position(100., 300.).as_deref(), Some("33%"));
    }

    #[test]
    fn 保存の状態の吹き出し() {
        assert_eq!(
            save_status_tip(true, false, None).as_deref(),
            Some("Ctrl+S で保存すると、ファイルが作られます")
        );
        let failed = last(SaveKind::Failed(
            "他のアプリで更新されたため、自動保存していません".into(),
        ));
        assert_eq!(
            save_status_tip(false, true, Some(&failed)).as_deref(),
            Some(
                "他のアプリで更新されたため、自動保存していません\n（Ctrl+S でもう一度保存できます）"
            )
        );
        assert_eq!(
            save_status_tip(false, true, None).as_deref(),
            Some("Ctrl+S で保存")
        );
        assert_eq!(
            save_status_tip(false, false, Some(&last(SaveKind::Saved))),
            None
        );
    }

    #[test]
    fn 改行を除き絵文字は1文字と数える() {
        assert_eq!(count_chars("あい\nう"), 3);
        assert_eq!(count_chars("a\r\nb"), 2);
        // 👍 は UTF-16 ではサロゲートペア（2 単位）だが 1 文字
        assert_eq!(count_chars("👍x"), 2);
        assert_eq!(count_chars(""), 0);
    }

    #[test]
    fn 行数は末尾の改行の後ろも数える() {
        assert_eq!(count_lines(""), 1);
        assert_eq!(count_lines("a"), 1);
        assert_eq!(count_lines("a\n"), 2);
        assert_eq!(count_lines("a\nb\nc"), 3);
    }

    #[test]
    fn 文字数の表示() {
        assert_eq!(stats_text(336, 41, 0), "336 文字\u{3000}41 行");
        assert_eq!(
            stats_text(12345, 1000, 7),
            "選択 7 文字\u{3000}12,345 文字\u{3000}1,000 行"
        );
        // ブロックの形は、組ごとに四角いアイコンを付けて並べる
        let kinds: Vec<Stat> = stats_parts(1, 1, 3).into_iter().map(|(k, _)| k).collect();
        assert_eq!(kinds, [Stat::Selected, Stat::Chars, Stat::Lines]);
        assert_eq!(stats_parts(1, 1, 0).len(), 2);
        assert_eq!(group(1234567), "1,234,567");
        assert_eq!(group(100), "100");
    }

    #[test]
    fn 保存の状態の順番() {
        // 新規は、ほかの何よりも先
        assert_eq!(
            save_status(true, true, None),
            Some(("新規（未保存）".into(), Tone::Dirty))
        );
        // 開いたまま何もしていなければ出さない
        assert_eq!(save_status(false, false, None), None);
        assert_eq!(
            save_status(false, true, None),
            Some(("未保存の変更あり".into(), Tone::Dirty))
        );
        assert_eq!(
            save_status(false, false, Some(&last(SaveKind::Saved))),
            Some(("保存しました 14:32".into(), Tone::Saved))
        );
        assert_eq!(
            save_status(false, false, Some(&last(SaveKind::Auto))),
            Some(("自動保存しました 14:32".into(), Tone::Saved))
        );
        // 保存した後に編集したら、未保存の変更あり
        assert_eq!(
            save_status(false, true, Some(&last(SaveKind::Saved))),
            Some(("未保存の変更あり".into(), Tone::Dirty))
        );
        // 失敗は、編集を続けても残す
        assert_eq!(
            save_status(false, true, Some(&last(SaveKind::Failed("x".into())))),
            Some(("保存できませんでした".into(), Tone::Error))
        );
    }
}
