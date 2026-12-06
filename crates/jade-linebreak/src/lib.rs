//! 行を折り返してよい位置を求める（GPUI の折り返しが使う。`vendor/gpui` の `line_layout.rs`・`line_wrapper.rs`）。
//!
//! Electron 版の本文（Chromium・`line-break: auto`・`lang="ja"`）と同じ禁則にする。
//! 「。」「、」・閉じ括弧・「々」などは行頭に来ず、開き括弧は行末に来ない。英字や数字の並び（`abc`・`1,234.5`）の中では折り返さないが、
//! かなと英字の間では折り返せる。小書きの仮名（っ・ゃ など）と「ー」は行頭に来てよい（Chromium の `auto` と同じ。`strict` ではない）。
//! 規則は Unicode の行分割（UAX #14）で、Chromium も同じ規則を ICU で使う。日本語の小書きの仮名などの扱い（CJ）だけを、
//! Chromium の `auto` に合わせて「漢字・かなと同じ」にする。正解は `tools/linebreak/chromium-breaks.js` で Electron 版から取り出した。

use unicode_linebreak::{BreakClass, break_property, linebreaks};

/// jade-gpui が本文・表のセルの札の前後に足す余白（札の左右の padding の代わり。en space。jade-gpui の render.rs・table_view.rs も
/// これを使う。字を 1 か所で決める）
pub const TAG_GAP: &str = "\u{2002}";

/// `text`（改行を含まない 1 行）の中で、その位置の前で折り返してよい位置（バイト。昇順。0 と末尾は含まない）
pub fn break_opportunities(text: &str) -> Vec<usize> {
    let tailored = tailor_japanese_starters(text);
    let base = tailored.as_deref().unwrap_or(text);
    let mut out: Vec<usize> = linebreaks(base)
        .map(|(at, _)| at)
        .filter(|&at| at > 0 && at < text.len())
        .collect();
    // 漢字・かなの直後の開きの引用符（‘ “ «）の前では折り返せる（Chromium と同じ。UAX #14 の新しい版の LB19a。
    // unicode-linebreak 0.1.5 の規則は古く、引用符の前後をいつも折り返さない）
    let mut prev = None;
    for (at, c) in base.char_indices() {
        if matches!(c, '\u{2018}' | '\u{201C}' | '\u{00AB}' | '\u{2039}')
            && prev.is_some_and(|p: char| break_property(p as u32) == BreakClass::Ideographic)
            && let Err(i) = out.binary_search(&at)
        {
            out.insert(i, at);
        }
        prev = Some(c);
    }
    // 本文の #タグ の中では折り返さない（札が割れないように。Electron 版の style.css 316 行 .cm-tag の white-space: nowrap）
    // 札の左の余白（jade-gpui が札の前に足す U+2002。render.rs の TAG_GAP）は札の一部なので、余白と札の間でも折り返さない
    // （Electron 版では余白が .cm-tag の padding で、札と離れない）。余白の前では、ふつうに折り返せる
    for tag in tag_spans(text) {
        let glued = text[..tag.start].ends_with(TAG_GAP);
        out.retain(|&at| (at < tag.start || (at == tag.start && !glued)) || at >= tag.end);
    }
    out
}

/// `#タグ` の範囲（`#` からタグ名の終わりまで）。タグになるのは、行頭か、空白・`(`・`（`・`、`・`。`・`,` の後ろの `#` で、
/// 名前の文字は jade-core の tags.rs の TAG_CHARS と同じ（空白・句読点・括弧・Markdown の記号以外）
fn tag_spans(text: &str) -> Vec<std::ops::Range<usize>> {
    let is_name = |c: char| {
        !c.is_whitespace() && !"#.,;:!?()（）「」『』【】、。[]{}<>\"'`|*~=+\\".contains(c)
    };
    let mut out = Vec::new();
    let mut prev: Option<char> = None;
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        let after_ok = prev.is_none_or(|p| p.is_whitespace() || "(（、。,".contains(p));
        prev = Some(c);
        if c != '#' || !after_ok {
            continue;
        }
        let mut end = at + 1;
        while let Some(&(i, n)) = chars.peek().filter(|&&(_, n)| is_name(n)) {
            end = i + n.len_utf8();
            prev = Some(n);
            chars.next();
        }
        if end > at + 1 {
            out.push(at..end);
        }
    }
    out
}

/// 小書きの仮名・「ー」など（UAX #14 の CJ）を、同じ長さの漢字・かな（ID）に置き換えた文字。置き換える物が無ければ None。
/// UAX #14 は CJ を「行頭に来ない」（NS）として扱うが、Chromium の `line-break: auto` は行頭に来てよい（ID）として扱うため
fn tailor_japanese_starters(text: &str) -> Option<String> {
    let is_cj = |c: char| break_property(c as u32) == BreakClass::ConditionalJapaneseStarter;
    if !text.chars().any(is_cj) {
        return None;
    }
    Some(
        text.chars()
            .map(|c| match (is_cj(c), c.len_utf8()) {
                (true, 3) => 'あ',
                (true, 4) => '\u{20000}',
                _ => c,
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `text` の文字の番号 `i`（文字の数え方）の前で折り返せるか
    fn breaks_before(text: &str, i: usize) -> bool {
        let at = text.char_indices().nth(i).expect("文字がある").0;
        break_opportunities(text).contains(&at)
    }

    // Electron 版（Chromium）で取り出した正解（tools/linebreak/chromium-breaks.js、2026-11-28）。
    // 「ああああX ああ」で X の前で折り返さず、前の「あ」ごと次の行へ送った文字
    const NO_START: &str =
        "、。，．・：；？！゛゜ヽヾゝゞ々〻〜‐–…‥）］｝」』】〕〉》〙〗〟’”｠»)]},.:;!?'\"%-/|";
    // 「あああX あああ」で X の後で折り返さず、X の前で折り返した文字
    const NO_END: &str = "（［｛「『【〔〈《〘〖〝‘“｟«'\"+$([{";
    // 行頭に来てよい（前で折り返せる）文字。小書きの仮名と「ー」を含む
    const START_OK: &str = "ー～—ぁぃぅぇぉっゃゅょゎゕゖァィゥェォッャュョヮヵヶㇰㇱㇲㇳㇴㇵㇶㇷㇸㇹㇺㇻㇼㇽㇾㇿ（［｛「『【〔〈《〘〖〝‘“｟«>&*+=#@$^_~`(<[{あア漢aA1";

    #[test]
    fn 行頭に来ない文字の前では折り返さない() {
        for x in NO_START.chars() {
            assert!(
                !breaks_before(&format!("ああああ{x}ああ"), 4),
                "{x:?} が行頭に来た"
            );
        }
    }

    #[test]
    fn 行頭に来てよい文字の前では折り返せる() {
        for x in START_OK.chars() {
            assert!(
                breaks_before(&format!("ああああ{x}ああ"), 4),
                "{x:?} の前で折り返せない"
            );
        }
    }

    #[test]
    fn 行末に来ない文字の後では折り返さない() {
        for x in NO_END.chars() {
            assert!(
                !breaks_before(&format!("あああ{x}あああ"), 4),
                "{x:?} が行末に来た"
            );
        }
        for x in "あ。」漢".chars() {
            assert!(
                breaks_before(&format!("あああ{x}あああ"), 4),
                "{x:?} の後で折り返せない"
            );
        }
    }

    #[test]
    fn 英数の並びの中では折り返さず_かなとの間では折り返せる() {
        let s = "ああabc def 1,234.5円";
        let at = |sub: &str| s.find(sub).unwrap();
        let b = break_opportunities(s);
        assert!(b.contains(&at("abc")), "かなと英字の間");
        assert!(!b.contains(&at("bc")), "単語の中");
        assert!(b.contains(&at("def")), "空白の後");
        assert!(
            !b.contains(&(at("def") - 1)),
            "空白の前（空白は行末に残る）"
        );
        assert!(
            !b.contains(&at(",234")) && !b.contains(&at("234")),
            "数の中"
        );
    }

    #[test]
    fn 位置は文字の境目で昇順() {
        let s = "日本語の文。「括弧」と English、𠀀ぁ";
        let b = break_opportunities(s);
        assert!(b.windows(2).all(|w| w[0] < w[1]));
        assert!(
            b.iter()
                .all(|&i| s.is_char_boundary(i) && i > 0 && i < s.len())
        );
        assert!(break_opportunities("").is_empty());
    }

    /// 本文の #タグ は、札が割れないよう、中で折り返さない（Electron 版の style.css 316 行 .cm-tag の white-space: nowrap）。
    /// タグになるのは、行頭か空白・括弧・読点の後ろの # だけ（jade-core の tags.rs と同じ）
    #[test]
    fn タグの中では折り返さない() {
        let s = "本文の段落 #タグ名 の後";
        let tag = s.find('#').unwrap();
        let end = tag + "#タグ名".len();
        let inside: Vec<usize> = break_opportunities(s)
            .into_iter()
            .filter(|&at| at > tag && at < end)
            .collect();
        assert!(inside.is_empty(), "{inside:?}");
        // タグの前では折り返せる
        assert!(break_opportunities(s).contains(&tag));
        // 階層のタグも 1 つの札
        let s = "あ #親/子 い";
        let (tag, end) = (s.find('#').unwrap(), s.find(" い").unwrap());
        assert!(
            !break_opportunities(s)
                .iter()
                .any(|&at| at > tag && at < end)
        );
        // 文の途中の # はタグではないので、ふつうに折り返す
        let s = "ああ#いい";
        assert!(
            break_opportunities(s)
                .iter()
                .any(|&at| at > s.find('#').unwrap())
        );
    }

    /// 札の左の余白（jade-gpui が札の前に足す U+2002。render.rs の TAG_GAP）と札の間でも折り返さない。
    /// 折り返すと、余白だけの行と札の行に割れ、表のセルでは札だけ 1 行下に落ちて、余白が字の左の端より左に出た
    /// （Electron 版は余白が .cm-tag の padding なので、札と離れない。style.css 316 行）
    #[test]
    fn 札の左の余白と札の間では折り返さない() {
        // セルの中身がタグだけ
        let s = "\u{2002}#表タグ\u{2002}";
        assert_eq!(break_opportunities(s), Vec::<usize>::new());
        // 字の後ろのタグは、余白の前で折り返せる
        let s = "字と \u{2002}#後ろタグ\u{2002}";
        let gap = s.find('\u{2002}').unwrap();
        let b = break_opportunities(s);
        assert!(b.contains(&gap), "{b:?}");
        assert!(!b.contains(&s.find('#').unwrap()), "{b:?}");
    }
}
