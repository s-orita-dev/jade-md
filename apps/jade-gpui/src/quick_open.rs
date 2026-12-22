//! Ctrl+P（メモを探して開く）の候補の並べ方（GPUI に依存しない部分）
//!
//! - 何も打っていなければ、最近開いた順（Electron 版と同じ）。最近のものが無ければ更新の新しい順
//! - 打った語で、「フォルダ/タイトル」とつないだ文字を絞り込む。大文字・小文字は区別しない。
//!   空白で区切った語は、すべて含むものだけを出す
//! - 並びは、タイトルの先頭が一致 → タイトルに含む → フォルダに含む、同じなら最近開いた順、更新の新しい順
//!   （Electron 版 palette.js 138〜143 行）

use crate::i18n::n_;
use std::collections::HashMap;

/// 候補の最大数（多すぎると選びにくく、描くのも重い）
pub const MAX_ITEMS: usize = 50;

/// 候補を並べる。`memos` は (番号, タイトル, フォルダ, 更新日時)、`recent` は最近開いた順のメモの番号
pub fn rank<'a>(
    query: &str,
    memos: impl IntoIterator<Item = (usize, &'a str, &'a str, f64)>,
    recent: &[usize],
) -> Vec<usize> {
    let rank_of: HashMap<usize, usize> = recent.iter().enumerate().map(|(r, &i)| (i, r)).collect();
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    let mut scored: Vec<(u8, usize, f64, String, usize)> = memos
        .into_iter()
        .filter_map(|(idx, title, folder, updated)| {
            let t = title.to_lowercase();
            let path = format!("{}/{t}", folder.to_lowercase());
            let score = if words.is_empty() {
                0
            } else if !words.iter().all(|w| path.contains(w.as_str())) {
                return None;
            } else if t.starts_with(words[0].as_str()) {
                0
            } else if words.iter().all(|w| t.contains(w.as_str())) {
                1
            } else {
                2
            };
            let recent = rank_of.get(&idx).copied().unwrap_or(usize::MAX);
            Some((score, recent, updated, t, idx))
        })
        .collect();
    // 更新日時も同じなら名前の順（更新日時を渡さない [[ の補完は、名前の順になる）
    scored.sort_by(|a, b| {
        (a.0, a.1)
            .cmp(&(b.0, b.1))
            .then(b.2.total_cmp(&a.2))
            .then_with(|| (&a.3, a.4).cmp(&(&b.3, b.4)))
    });
    scored
        .into_iter()
        .take(MAX_ITEMS)
        .map(|(.., idx)| idx)
        .collect()
}

/// 最近開いたメモの並びに、開いたメモを足す（先頭へ。重なりは除き、最大 50 件）
pub fn touch(recent: &mut Vec<String>, file: &str) {
    recent.retain(|f| f != file);
    recent.insert(0, file.to_owned());
    recent.truncate(MAX_ITEMS);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// (番号, タイトル, フォルダ, 更新日時)
    const MEMOS: [(usize, &str, &str, f64); 4] = [
        (0, "サーバー手順", "V/infra", 30.0),
        (1, "議事録", "V/meeting", 10.0),
        (2, "手順書の書き方", "V", 40.0),
        (3, "DB設定", "V/infra", 20.0),
    ];

    #[test]
    fn empty_query_uses_recent_then_updated() {
        // 最近開いていないメモは、更新の新しい順（Electron 版 palette.js 142 行。名前の順ではない。レビュー 6 の 8）
        assert_eq!(rank("", MEMOS, &[3, 1]), [3, 1, 2, 0]);
    }

    #[test]
    fn folder_and_title_match_as_one_path() {
        // 「フォルダ/タイトル」とつないだ文字で絞り込む（Electron 版 palette.js 140 行）
        assert_eq!(rank("infra/サーバー", MEMOS, &[]), [0]);
    }

    #[test]
    fn prefix_then_contains_then_folder() {
        assert_eq!(rank("手順", MEMOS, &[]), [2, 0]);
        // どちらもフォルダだけが一致するので、更新の新しい順
        assert_eq!(rank("infra", MEMOS, &[]), [0, 3]);
        // 語はすべて含むものだけ
        assert_eq!(rank("手順 infra", MEMOS, &[]), [0]);
        assert_eq!(rank("db", MEMOS, &[]), [3]);
        assert!(rank("無い", MEMOS, &[]).is_empty());
    }

    #[test]
    fn body_line_keeps_the_word_in_view() {
        // 語が行の後ろにあっても、頭を切って見えるようにする
        assert_eq!(
            around_hit(
                "サーバーの設定を変える前に、必ずバックアップを取る。",
                "バックアップ"
            ),
            "…変える前に、必ずバックアップを取る。"
        );
        // 前が短ければ切らない。行の頭の記号は出さない
        assert_eq!(around_hit("- [x] 連絡した", "連絡"), "連絡した");
        assert_eq!(around_hit("", "語"), "");
    }

    #[test]
    fn first_line_with_returns_the_line_head() {
        assert_eq!(first_line_with("ああ\n# 目印\n目印", "目印"), Some(7));
        assert_eq!(first_line_with("本文", "目印"), None);
    }

    #[test]
    fn touch_moves_to_front() {
        let mut r = vec!["a".to_owned(), "b".to_owned()];
        touch(&mut r, "b");
        touch(&mut r, "c");
        assert_eq!(r, ["c", "b", "a"]);
    }
}

/// 本文に語があるメモ 1 つ
#[derive(Debug, Clone, PartialEq)]
pub struct BodyHit {
    /// メモの番号
    pub memo: usize,
    /// 語のある行の、語のまわりの字
    pub text: String,
    /// 本文の中の、その行の頭の位置（バイト）
    pub offset: usize,
}

/// 行の中の、語のまわりだけを取り出す。語より前が長ければ頭を「…」で切る（右の端で切られても、語が見えるように）
pub fn around_hit(line: &str, query: &str) -> String {
    const BEFORE: usize = 8;
    const MAX: usize = 60;
    let line = line
        .trim()
        .trim_start_matches(['-', '*', '+', '>', '#', ' ']);
    let line = ["[ ] ", "[x] ", "[X] "]
        .iter()
        .find_map(|m| line.strip_prefix(m))
        .unwrap_or(line)
        .trim();
    let at = marks(line, query).first().map_or(0, |r| r.start);
    let before = line[..at].chars().count();
    if before <= BEFORE {
        return line.chars().take(MAX).collect();
    }
    let rest: String = line.chars().skip(before - BEFORE).take(MAX).collect();
    format!("…{rest}")
}

/// 語のどれかがある最初の行の、頭の位置（バイト）
pub fn first_line_with(body: &str, query: &str) -> Option<usize> {
    let mut start = 0;
    for line in body.split('\n') {
        if !marks(line, query).is_empty() {
            return Some(start);
        }
        start += line.len() + 1;
    }
    None
}

/// Ctrl+P の見出しの候補 1 つ
#[derive(Debug, Clone, PartialEq)]
pub struct HeadingHit {
    /// メモの番号
    pub memo: usize,
    pub memo_title: String,
    /// メモの更新日時（「#」の並びに使う）
    pub updated_ms: f64,
    /// 見出しの階層（1〜6）
    pub level: u8,
    /// 見出しの文字（`#` を除く）
    pub text: String,
    /// 本文の中の見出しの行の位置（バイト）
    pub offset: usize,
}

/// Ctrl+P の欄で何を探すか（Electron 版の palette.js の MODES。入力の先頭の 1 文字で決まる）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// メモの名前（先頭の文字なし）
    Memo,
    /// `>` コマンド
    Command,
    /// `@` このメモの見出し
    Outline,
    /// `#` すべてのメモの見出し
    AllHeadings,
}

impl Mode {
    /// 欄の文字から、探し方と残りの検索語を決める
    pub fn parse(text: &str) -> (Self, &str) {
        let mode = match text.chars().next() {
            Some('>') => Self::Command,
            Some('@') => Self::Outline,
            Some('#') => Self::AllHeadings,
            _ => return (Self::Memo, text),
        };
        (mode, &text[1..])
    }

    /// 候補が無いときの案内。`has_doc` はメモを開いているか、`query` は検索語
    pub fn empty(self, has_doc: bool, query: &str) -> &'static str {
        match self {
            Self::Outline if has_doc => n_("見出しがありません"),
            Self::Outline => n_("メモを開いていません"),
            Self::AllHeadings if query.trim().is_empty() => n_("探す見出しの語を入力してください"),
            _ => n_("一致するものがありません"),
        }
    }
}

/// 文字の中で、検索語（空白区切り。大文字・小文字は区別しない）に一致した所（バイトの範囲。重ならない）。
/// 左から、その位置で一致する最初の語を取る（Electron 版の highlight の正規表現と同じ）
pub fn marks(text: &str, query: &str) -> Vec<std::ops::Range<usize>> {
    let words: Vec<Vec<char>> = query
        .split_whitespace()
        .map(|w| w.to_lowercase().chars().collect())
        .collect();
    let lower = |c: char| c.to_lowercase().next().unwrap_or(c);
    let mut out = Vec::new();
    let mut from = 0;
    for (i, _) in text.char_indices() {
        if i < from {
            continue;
        }
        let rest = &text[i..];
        let hit = words.iter().find_map(|w| {
            let mut end = 0;
            let mut it = rest.char_indices();
            for &wc in w {
                let (at, c) = it.next()?;
                if lower(c) != wc {
                    return None;
                }
                end = at + c.len_utf8();
            }
            (end > 0).then_some(end)
        });
        if let Some(len) = hit {
            out.push(i..i + len);
            from = i + len;
        }
    }
    out
}

/// 「@」このメモの見出しを、見出しの文字だけで絞る（本文の順のまま。Electron 版 palette.js 155 行の outlineItems）
pub fn filter_outline(query: &str, hits: &[HeadingHit]) -> Vec<usize> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    hits.iter()
        .enumerate()
        .filter(|(_, h)| {
            let text = h.text.to_lowercase();
            words.iter().all(|w| text.contains(w.as_str()))
        })
        .map(|(i, _)| i)
        .collect()
}

/// 「#」すべてのメモの見出しを絞る（Electron 版 palette.js 179〜197 行の allHeadItems）。
/// 見出しに語を 1 つ以上含み、語はすべてメモ名か見出しにあるもの。見出しの先頭が一致するものを先に、同じなら更新の新しい順。
/// 語を打つまでは出さない。MAX_ITEMS で切る
pub fn filter_all_headings(query: &str, hits: &[HeadingHit]) -> Vec<usize> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    let Some(first) = words.first() else {
        return Vec::new();
    };
    let mut out: Vec<(u8, f64, usize)> = hits
        .iter()
        .enumerate()
        .filter_map(|(i, h)| {
            let text = h.text.to_lowercase();
            if !words.iter().any(|w| text.contains(w.as_str())) {
                return None;
            }
            let hay = format!("{} {text}", h.memo_title.to_lowercase());
            if !words.iter().all(|w| hay.contains(w.as_str())) {
                return None;
            }
            Some((u8::from(!text.starts_with(first.as_str())), h.updated_ms, i))
        })
        .collect();
    // 同じ点・同じ更新日時なら、元の順（メモの並び・本文の順）
    out.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.total_cmp(&a.1)).then(a.2.cmp(&b.2)));
    out.into_iter().take(MAX_ITEMS).map(|(.., i)| i).collect()
}

#[cfg(test)]
mod heading_tests {
    use super::*;

    #[test]
    fn heading_queries() {
        assert_eq!(Mode::parse("@準備"), (Mode::Outline, "準備"));
        assert_eq!(Mode::parse("#手順"), (Mode::AllHeadings, "手順"));
        assert_eq!(Mode::parse(">設定"), (Mode::Command, "設定"));
        assert_eq!(Mode::parse("メモ"), (Mode::Memo, "メモ"));
        assert_eq!(Mode::parse(""), (Mode::Memo, ""));
    }

    fn hit(memo: usize, t: &str, h: &str, updated_ms: f64) -> HeadingHit {
        HeadingHit {
            memo,
            memo_title: t.into(),
            updated_ms,
            level: 1,
            text: h.into(),
            offset: 0,
        }
    }

    #[test]
    fn outline_filters_by_heading_text_only() {
        // 「@」はこのメモの見出しの文字だけで絞る（Electron 版 palette.js 155 行。メモ名を混ぜない。レビュー 6 の 7）
        let hits = vec![
            hit(0, "手順書", "準備", 0.),
            hit(0, "手順書", "手順の確認", 0.),
        ];
        assert_eq!(filter_outline("手順", &hits), vec![1]);
        assert_eq!(filter_outline("", &hits), vec![0, 1]);
    }

    #[test]
    fn all_headings_need_a_word_in_the_heading() {
        // 「#」は見出しに語を 1 つ以上含み、語はすべてメモ名か見出しにあるもの（Electron 版 palette.js 179〜197 行）
        let hits = vec![
            hit(0, "A社", "準備", 10.),
            hit(1, "B社", "手順", 30.),
            hit(1, "B社", "準備の確認", 30.),
            hit(2, "準備の書き方", "概要", 20.),
            hit(3, "C社", "事前の準備", 40.),
        ];
        // 見出しの先頭が一致 → 含む、同じなら更新の新しい順。メモ名だけが合う「概要」は出さない
        assert_eq!(filter_all_headings("準備", &hits), vec![2, 0, 4]);
        assert_eq!(filter_all_headings("b社 準備", &hits), vec![2]);
        assert!(filter_all_headings("", &hits).is_empty());
        // 50 件まで
        let many: Vec<HeadingHit> = (0..80).map(|i| hit(i, "M", "手順", 0.)).collect();
        assert_eq!(filter_all_headings("手順", &many).len(), MAX_ITEMS);
    }
}

/// 何も打っていないとき、お気に入り（`favorites` の順）を先頭に移す（Electron 版と同じ）
pub fn favorites_first(items: &mut Vec<usize>, favorites: &[usize]) {
    let favs: Vec<usize> = favorites
        .iter()
        .copied()
        .filter(|f| items.contains(f))
        .collect();
    items.retain(|i| !favs.contains(i));
    items.splice(0..0, favs);
}

#[cfg(test)]
mod favorite_tests {
    use super::*;

    #[test]
    fn favorites_move_to_front() {
        let mut items = vec![1, 2, 3, 4];
        favorites_first(&mut items, &[3, 9, 1]);
        assert_eq!(items, vec![3, 1, 2, 4]);
    }
}

/// 一覧の抜粋の中で、検索語（大文字・小文字は区別しない）に当たる範囲（前から順に、重ならないようにまとめる）
pub fn term_ranges(text: &str, terms: &[String]) -> Vec<std::ops::Range<usize>> {
    let mut ranges: Vec<std::ops::Range<usize>> = terms
        .iter()
        .filter(|t| !t.is_empty())
        .filter_map(|t| {
            regex::RegexBuilder::new(&regex::escape(t))
                .case_insensitive(true)
                .build()
                .ok()
        })
        .flat_map(|re| re.find_iter(text).map(|m| m.range()).collect::<Vec<_>>())
        .collect();
    ranges.sort_by_key(|r| (r.start, r.end));
    let mut out: Vec<std::ops::Range<usize>> = Vec::new();
    for r in ranges {
        match out.last_mut() {
            Some(last) if r.start <= last.end => last.end = last.end.max(r.end),
            _ => out.push(r),
        }
    }
    out
}

/// 検索の結果に出す、一致した行の抜粋（Electron 版の list.js の hitText と同じ）。
/// 行頭の記号（箇条書き・番号・見出し・引用）と装飾の記号を除き、最初に一致した語が見えるよう、
/// その 12 文字前から 70 文字を切り出す（行の先頭から切ると、長い行では一致した語が欄の外に出るため）
pub fn hit_excerpt(line: &str, terms: &[String]) -> String {
    let text: String = strip_line_marker(line)
        .chars()
        .map(|c| if matches!(c, '`' | '*' | '|') { ' ' } else { c })
        .collect();
    let text = text.trim();
    let first = term_ranges(text, terms).first().map_or(0, |r| r.start);
    let at = text[..first].chars().count().saturating_sub(12);
    let body: String = text.chars().skip(at).take(70).collect();
    if at > 0 { format!("…{body}") } else { body }
}

/// 行頭の記号（`- `・`* `・`+ `・`1. `・`# `〜`###### `・`>`）を除いた残り
fn strip_line_marker(line: &str) -> &str {
    // 記号の後に空白があるときだけ、空白の後ろを返す
    fn after_space(rest: &str) -> Option<&str> {
        rest.starts_with(char::is_whitespace)
            .then(|| rest.trim_start())
    }
    let s = line.trim_start();
    if let Some(rest) = s.strip_prefix(['-', '*', '+']).and_then(after_space) {
        return rest;
    }
    let digits = s.len() - s.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    if digits > 0
        && let Some(rest) = s[digits..].strip_prefix('.').and_then(after_space)
    {
        return rest;
    }
    let hashes = s.len() - s.trim_start_matches('#').len();
    if (1..=6).contains(&hashes)
        && let Some(rest) = after_space(&s[hashes..])
    {
        return rest;
    }
    s.strip_prefix('>').map_or(s, str::trim_start)
}

#[cfg(test)]
mod term_tests {
    use super::*;

    #[test]
    fn excerpt_strips_markers_and_shows_the_match() {
        let t = |s: &str| vec![s.to_owned()];
        assert_eq!(hit_excerpt("- [[x]] を参照", &t("参照")), "[[x]] を参照");
        assert_eq!(hit_excerpt("12. 番号 **太字**", &t("番号")), "番号   太字");
        assert_eq!(hit_excerpt("## 見出し", &t("見出し")), "見出し");
        assert_eq!(hit_excerpt(">引用の行", &t("引用")), "引用の行");
        // 記号の後に空白が無ければ、行頭の記号とは見なさない
        assert_eq!(hit_excerpt("#タグ だけ", &t("タグ")), "#タグ だけ");
        // 一致した語が後ろにあれば、その 12 文字前から切り出す
        let long = format!("{}brown fox", "あ".repeat(40));
        assert_eq!(
            hit_excerpt(&long, &t("BROWN")),
            format!("…{}brown fox", "あ".repeat(12))
        );
        // 語が無ければ先頭から 70 文字
        assert_eq!(hit_excerpt(&"い".repeat(100), &t("x")).chars().count(), 70);
    }

    #[test]
    fn finds_and_merges_terms() {
        let t = "Error と エラー error";
        assert_eq!(term_ranges(t, &["error".into()]), vec![0..5, 20..25]);
        assert_eq!(term_ranges("abcd", &["ab".into(), "bc".into()]), vec![0..3]);
        assert!(term_ranges("x", &[String::new()]).is_empty());
    }
}

#[cfg(test)]
mod mark_tests {
    use super::*;

    #[test]
    fn marks_each_word_without_case() {
        assert_eq!(marks("サンプルのメモ", "メモ"), vec![15..21]);
        assert_eq!(marks("Read Me readme", "readme"), vec![8..14]);
        assert_eq!(marks("AbcAbc", "a bc"), vec![0..1, 1..3, 3..4, 4..6]);
        assert!(marks("abc", "").is_empty());
        assert!(marks("abc", "x").is_empty());
    }
}
