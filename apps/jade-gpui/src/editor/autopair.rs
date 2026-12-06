//! 括弧を打ったときに、閉じる記号も入れる（GPUI に依存しない部分）
//!
//! Electron 版と同じく `(` `{` `"` と、日本語の `「` `『` `（` `【` `《` を対象にする。
//! `[` と `` ` `` は、`[[リンク]]` やコードブロックを書くので閉じない。

/// 打った文字に対してすること
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnType {
    /// 閉じる記号も入れる（選んでいれば、その範囲を囲む）
    Pair(char),
    /// すぐ後ろにある同じ閉じる記号を飛び越える（重ねて入れない）
    Skip,
    /// そのまま入れる
    Plain,
}

const PAIRS: [(char, char); 8] = [
    ('(', ')'),
    ('{', '}'),
    ('"', '"'),
    ('「', '」'),
    ('『', '』'),
    ('（', '）'),
    ('【', '】'),
    ('《', '》'),
];

/// 後ろにこの文字（か行末・空白）があるときだけ閉じる記号を入れる。
/// CodeMirror の closeBrackets の before と、Electron 版の typing.js の OK_BEFORE を合わせたもの
const CLOSE_BEFORE: &str = ")]}>」』）】》、。，．,.:;：；！？!?";

/// `text` を打ったときにすることを決める。`prev`・`next` はカーソルのすぐ前・後ろの文字、`selected` は選んでいるか
pub fn on_type(text: &str, prev: Option<char>, next: Option<char>, selected: bool) -> OnType {
    let mut chars = text.chars();
    let (Some(c), None) = (chars.next(), chars.next()) else {
        return OnType::Plain; // 1 文字でなければ（貼り付け・IME の長い確定など）そのまま
    };
    // 閉じる記号を打って、すぐ後ろに同じ記号があれば飛び越える
    if !selected && next == Some(c) && PAIRS.iter().any(|(_, close)| *close == c) {
        return OnType::Skip;
    }
    let Some(&(_, close)) = PAIRS.iter().find(|(open, _)| *open == c) else {
        return OnType::Plain;
    };
    if selected {
        return OnType::Pair(close);
    }
    // 文字の直前では閉じない（すでにある文字を括弧でくくろうとして、余計な閉じる記号が入らないように）
    let before_ok = next.is_none_or(|n| n.is_whitespace() || CLOSE_BEFORE.contains(n));
    // " は、単語の直後では閉じない（it"s のような打ち間違いで " が 2 つ入らないように）
    let after_word = c == '"' && prev.is_some_and(|p| p.is_alphanumeric() || p == '_');
    if before_ok && !after_word {
        OnType::Pair(close)
    } else {
        OnType::Plain
    }
}

/// 自動で入れた閉じる記号の位置。本文の末尾からの距離で覚える（括弧の中を打っても変わらない）。
/// 閉じる記号を打って飛び越えるのは、ここにある記号だけ（CodeMirror の closedBracketAt・typing.js の autoClosers）
#[derive(Debug, Default)]
pub struct AutoClosers(Vec<usize>);

impl AutoClosers {
    /// 本文の長さ `len` のとき、`pos` に閉じる記号を自動で入れた
    pub fn add(&mut self, pos: usize, len: usize) {
        // 入れ子の括弧の分だけあればよい（古いものから捨てる）
        const KEEP: usize = 32;
        self.0.push(len - pos);
        if self.0.len() > KEEP {
            self.0.remove(0);
        }
    }

    /// `pos` の閉じる記号が自動で入れたものか。そうなら覚えから外す（飛び越えたら使い終わり）
    pub fn take(&mut self, pos: usize, len: usize) -> bool {
        let Some(i) = self.0.iter().rposition(|&d| d == len - pos) else {
            return false;
        };
        self.0.remove(i);
        true
    }
}

/// 選んでいるときだけ囲む記号（Markdown で記号そのものを打つことが多いので、ふだんは閉じない）
const WRAP_ONLY: [(char, char); 6] = [
    ('`', '`'),
    ('*', '*'),
    ('_', '_'),
    ('~', '~'),
    ('$', '$'),
    ('[', ']'),
];

/// 文字を選んで `text` を打ったとき、選んだ文字を囲む閉じる記号（囲まなければ None）。
/// 複数行にまたがる選択は、装飾が行をまたげないので囲まない（Electron 版と同じ）
pub fn wrap_only(text: &str, selected: &str) -> Option<char> {
    let mut chars = text.chars();
    let (Some(c), None) = (chars.next(), chars.next()) else {
        return None;
    };
    if selected.is_empty() || selected.contains('\n') {
        return None;
    }
    WRAP_ONLY
        .iter()
        .find(|(open, _)| *open == c)
        .map(|(_, close)| *close)
}

/// 複数の選択で `text` を打ったとき、すべての選択を囲む閉じる記号。
/// どれかが空・複数行なら囲まない（Electron 版の typing.js の wrapSelection と同じ）
pub fn wrap_all(text: &str, selected: &[&str]) -> Option<char> {
    let mut closes = selected.iter().map(|s| wrap_only(text, s));
    let first = closes.next()??;
    closes.all(|c| c == Some(first)).then_some(first)
}

/// Backspace で消す空の括弧の対（`(|)` の 2 文字）。`at` はカーソルの位置。対でなければ None。
/// Electron 版の closeBracketsKeymap（deleteBracketPair）と同じ
pub fn empty_pair_at(text: &str, at: usize) -> Option<std::ops::Range<usize>> {
    let open = text[..at].chars().next_back()?;
    let close = text[at..].chars().next()?;
    PAIRS
        .contains(&(open, close))
        .then(|| at - open.len_utf8()..at + close.len_utf8())
}

#[cfg(test)]
mod tests {
    use super::*;

    // レビュー 2 の疑い 4: 自分で打った閉じる記号の前で同じ記号を打っても、飛び越えない
    #[test]
    fn 自動で入れた閉じる記号だけを飛び越える() {
        let mut a = AutoClosers::default();
        // "(" を打って "()" になった（閉じる記号は 1、本文の長さ 2）。中に "ab" を打つと閉じる記号は 3
        a.add(1, 2);
        assert!(a.take(3, 4));
        // 1 回飛び越えたら使い終わり
        assert!(!a.take(3, 4));
        // 自分で打った記号（覚えていない位置）は飛び越えない
        assert!(!a.take(5, 9));
    }

    // CodeMirror の handleOpen・handleSame、typing.js の OK_BEFORE: 後ろが行末・空白・閉じる記号・句読点のときだけ閉じる
    #[test]
    fn 文字の直前では閉じない() {
        assert_eq!(on_type("(", None, Some('x'), false), OnType::Plain);
        assert_eq!(on_type("「", None, Some('あ'), false), OnType::Plain);
        assert_eq!(on_type("(", None, Some(' '), false), OnType::Pair(')'));
        assert_eq!(on_type("「", None, Some('。'), false), OnType::Pair('」'));
        assert_eq!(on_type("(", None, Some(')'), false), OnType::Pair(')'));
        // " は単語の直後では閉じない
        assert_eq!(on_type("\"", Some('t'), None, false), OnType::Plain);
        assert_eq!(on_type("\"", Some(' '), None, false), OnType::Pair('"'));
    }

    #[test]
    fn 複数の選択をまとめて囲む() {
        assert_eq!(wrap_all("*", &["ab", "cd"]), Some('*'));
        assert_eq!(wrap_all("[", &["ab", "cd"]), Some(']'));
        // どれかが空・複数行なら、ふつうに打つ
        assert_eq!(wrap_all("*", &["ab", ""]), None);
        assert_eq!(wrap_all("*", &["a\nb", "c"]), None);
        assert_eq!(wrap_all("a", &["ab", "cd"]), None);
    }

    #[test]
    fn 空の括弧の対を消す範囲() {
        assert_eq!(empty_pair_at("a()", 2), Some(1..3));
        assert_eq!(empty_pair_at("「」", "「".len()), Some(0..6));
        assert_eq!(empty_pair_at("\"\"", 1), Some(0..2));
        // 中身がある・対でない・端
        assert_eq!(empty_pair_at("(a)", 1), None);
        assert_eq!(empty_pair_at("(]", 1), None);
        assert_eq!(empty_pair_at("[]", 1), None);
        assert_eq!(empty_pair_at("()", 0), None);
        assert_eq!(empty_pair_at("(", 1), None);
    }

    #[test]
    fn wraps_selection_with_markdown_marks() {
        assert_eq!(wrap_only("*", "太字"), Some('*'));
        assert_eq!(wrap_only("[", "名前"), Some(']'));
        assert_eq!(wrap_only("`", "code"), Some('`'));
        // 選んでいない・複数行・対象外の文字は囲まない
        assert_eq!(wrap_only("*", ""), None);
        assert_eq!(wrap_only("*", "a\nb"), None);
        assert_eq!(wrap_only("a", "x"), None);
        assert_eq!(wrap_only("**", "x"), None);
    }

    #[test]
    fn pairs_and_skips() {
        assert_eq!(on_type("(", None, None, false), OnType::Pair(')'));
        assert_eq!(on_type(")", None, Some(')'), false), OnType::Skip);
        assert_eq!(on_type("」", None, Some('」'), false), OnType::Skip);
        assert_eq!(on_type("\"", None, Some('"'), false), OnType::Skip);
        assert_eq!(on_type("\"", None, None, false), OnType::Pair('"'));
        assert_eq!(on_type("(", None, None, true), OnType::Pair(')'));
    }

    #[test]
    fn plain_cases() {
        assert_eq!(on_type("[", None, None, false), OnType::Plain);
        assert_eq!(on_type("`", None, None, false), OnType::Plain);
        assert_eq!(on_type("a", None, None, false), OnType::Plain);
        assert_eq!(on_type("()", None, None, false), OnType::Plain);
        assert_eq!(on_type(")", None, Some('x'), false), OnType::Plain);
        assert_eq!(on_type("\"", None, Some('s'), false), OnType::Plain);
    }
}
