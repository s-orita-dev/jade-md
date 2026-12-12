//! 設定の「ツリーに出す拡張子」の下の候補の札（Electron 版の prefs.js の chips と、fileviewer の treeExts の chips・pick）。
//! 開いているフォルダにあって、まだ書いていない拡張子を、多い順に件数付きで出す。押すと欄の終わりに足す

use std::collections::BTreeMap;

use super::*;
use crate::i18n::{n_, tf, tr};
use crate::style::JadeStyled;
use crate::text_input::TextInput;

/// 候補の札を付ける項目（Electron 版で chips を持つのは fileviewer の treeExts だけ）
const KEY: &str = "treeExts";

impl JadeApp {
    /// 項目 `key` の欄の下の候補の行（.set-row.set-hint.pref-chips。style.css 1057〜1062 行）。
    /// 候補が無い・候補の無い項目なら None（Electron 版の row.hidden）。`input` はその項目の入力欄
    pub(super) fn render_ext_chips(
        &self,
        key: &'static str,
        input: Option<Entity<TextInput>>,
        _cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if key != KEY {
            return None;
        }
        let input = input?;
        let current = crate::prefs::str_of(KEY).unwrap_or_default();
        let list = candidates(&self.ext_counts, &current);
        if list.is_empty() {
            return None;
        }
        let chips = list.into_iter().enumerate().map(|(i, (ext, label))| {
            let input = input.clone();
            // .pref-chips .chip: 上下 1px・左右 8px、罫の枠、角丸（radius_chip）、地なし、--fs-xs の等幅
            div()
                .id(("pref-chip", i))
                .px(px(8.))
                .py(px(1.))
                .border_1()
                .border_color(theme::border())
                .rounded(crate::shape::radius_chip())
                .font_mono()
                .text_size(style::fs_xs())
                .cursor_pointer()
                .child(label)
                // 押したら欄の値を足した値にする（欄の変更として設定に入る。Electron 版の onChipClick）
                .on_click(move |_, _, cx| {
                    let next = pick(&crate::prefs::str_of(KEY).unwrap_or_default(), &ext);
                    // 押したら値が決まるので、すぐ読み直す（Enter と同じ。Electron 版の onChipClick → changed）
                    input.update(cx, |i, cx| {
                        i.set_text(next, cx);
                        cx.emit(crate::text_input::InputEvent::Submitted);
                    });
                })
        });
        // 行: 左は項目名の列の幅（150px）を空け、右に説明と札を並べる（上 -6px・下 12px。1057・1061・1062 行）
        Some(
            div()
                .flex()
                .gap(px(12.))
                .mt(px(-6.))
                .mb(px(12.))
                .child(div().w(px(150.)).flex_none())
                .child(
                    div()
                        .flex_1()
                        .max_w(px(380.))
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(4.))
                        .child(
                            div()
                                .w_full()
                                .text_size(style::fs_xs())
                                .text_color(theme::muted())
                                .child(tr(CHIPS_TEXT)),
                        )
                        .children(chips),
                )
                .into_any_element(),
        )
    }
}

/// 候補の前の説明（fileviewer/index.js 98 行の chipsText）
pub(super) const CHIPS_TEXT: &str = n_("フォルダにあるもの（押すと足します）:");

/// 候補の数の上限（main/vault.js の CANDIDATES）
const CANDIDATES: usize = 12;

/// 候補（押したときに足す値と、札の文字）。`counts` はフォルダにある拡張子の件数、`current` は欄の今の値
pub(super) fn candidates(counts: &BTreeMap<String, usize>, current: &str) -> Vec<(String, String)> {
    // 欄に書いてあるもの（fileviewer/index.js 100 行: 空白・カンマ・; で区切り、頭の * と . を外して小文字）
    let shown: Vec<String> = current
        .to_lowercase()
        .split([' ', '\t', ',', ';'])
        .map(|s| s.trim_start_matches('*').trim_start_matches('.').to_owned())
        .collect();
    // 多い順・同じ数なら名前の順に 12 件（vault.js の extCandidates）。そのあとで書いてあるものを除く（Electron 版と同じ順）
    let mut all: Vec<(&String, &usize)> = counts.iter().collect();
    all.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
    all.into_iter()
        .take(CANDIDATES)
        .filter(|(ext, _)| !shown.contains(ext))
        .map(|(ext, n)| {
            (
                ext.clone(),
                tf!("{ext}（{n}）", ext = ext, n = with_commas(*n)),
            )
        })
        .collect()
}

/// 3 桁ごとにカンマ（toLocaleString の ja-JP と同じ）
fn with_commas(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// 札を押したときの欄の値（fileviewer/index.js 103 行の pick: 今の値の終わりに空白で足す）
pub(super) fn pick(current: &str, ext: &str) -> String {
    format!("{} {ext}", current.trim()).trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn counts(list: &[(&str, usize)]) -> BTreeMap<String, usize> {
        list.iter().map(|(e, n)| ((*e).to_owned(), *n)).collect()
    }

    /// 多い順（同じ数なら名前の順）に 12 件まで。欄に書いてあるもの（* や . 付き・大文字でも）は除く。
    /// 件数は 3 桁ごとにカンマ（toLocaleString）
    #[test]
    fn candidates_follow_electron() {
        let c = counts(&[("pdf", 3), ("xlsx", 1200), ("png", 3), ("svg", 9)]);
        let got = candidates(&c, "*.SVG");
        assert_eq!(
            got,
            [
                ("xlsx".to_owned(), "xlsx（1,200）".to_owned()),
                ("pdf".to_owned(), "pdf（3）".to_owned()),
                ("png".to_owned(), "png（3）".to_owned()),
            ]
        );
        let many: BTreeMap<String, usize> = (0..20).map(|i| (format!("e{i:02}"), 1)).collect();
        assert_eq!(candidates(&many, "").len(), CANDIDATES);
        assert!(candidates(&BTreeMap::new(), "").is_empty());
    }

    #[test]
    fn pick_appends_with_a_space() {
        assert_eq!(pick("", "pdf"), "pdf");
        assert_eq!(pick("svg  ", "pdf"), "svg pdf");
    }
}
