//! ライブプレビュー: カーソルのない行で、Markdown の記号を隠して表示する（Electron 版の既定の見え方）。
//!
//! 隠すのは表示だけで、本文はそのまま。隠した行の文字の位置（表示）と本文の位置の対応を持ち、
//! クリック・上下移動・選択の色付けで、表示の位置と本文の位置を行き来する。

use std::ops::Range;
use std::sync::atomic::{AtomicBool, Ordering};

/// 記号を常に表示するか（Electron 版の設定「Markdown の記号を常に表示する」。既定はオフ）
static SHOW_MARKS: AtomicBool = AtomicBool::new(false);

pub fn set_show_marks(on: bool) {
    SHOW_MARKS.store(on, Ordering::Relaxed);
}

pub fn show_marks() -> bool {
    SHOW_MARKS.load(Ordering::Relaxed)
}

/// カーソルの無い行でも記号を見せる編集欄か。`setting` は設定（show_marks）、`read_only` は閲覧専用
/// （閲覧専用のタブ・共有モード・ヘルプ・読めないファイル・リンクのプレビュー）か。
/// 読むだけなら記号は邪魔になるので、設定がオンでも閲覧専用の間は隠す（Electron 版の reveal.js 33 行の marksAlwaysShown と同じ）
pub fn always_marks(setting: bool, read_only: bool) -> bool {
    setting && !read_only
}

/// 行番号を出すか（Electron 版の設定「行番号を出す」。既定はオフ）
static LINE_NUMBERS: AtomicBool = AtomicBool::new(false);
/// カーソルのある行を強調するか（Electron 版の設定「カーソルのある行を強調する」。既定はオフ）
static ACTIVE_LINE: AtomicBool = AtomicBool::new(false);

pub fn set_line_numbers(on: bool) {
    LINE_NUMBERS.store(on, Ordering::Relaxed);
}

pub fn line_numbers() -> bool {
    LINE_NUMBERS.load(Ordering::Relaxed)
}

/// 長い行を枠の中で折り返すか（設定「長い行を枠の中で折り返す」。jade-rs だけ。既定はオン）。
/// 編集欄ごとの「いつも折り返す」（読むだけの面・書き留め窓）は Editor::wraps が見る
static LINE_WRAP: AtomicBool = AtomicBool::new(true);

pub fn set_line_wrap(on: bool) {
    LINE_WRAP.store(on, Ordering::Relaxed);
}

pub fn line_wrap() -> bool {
    LINE_WRAP.load(Ordering::Relaxed)
}

pub fn set_active_line(on: bool) {
    ACTIVE_LINE.store(on, Ordering::Relaxed);
}

pub fn active_line() -> bool {
    ACTIVE_LINE.load(Ordering::Relaxed)
}

/// 書式ツールバーを出すか（Electron 版の設定「書式ツールバーを表示する」。既定はオフ）
static FORMAT_BAR: AtomicBool = AtomicBool::new(false);

pub fn set_format_bar(on: bool) {
    FORMAT_BAR.store(on, Ordering::Relaxed);
}

pub fn format_bar() -> bool {
    FORMAT_BAR.load(Ordering::Relaxed)
}

use crate::doc::{DocLine, LineKind, SpanKind};
use crate::inline::Inline;

/// 記号を隠した 1 行
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Concealed {
    /// 画面に出す文字
    pub text: String,
    /// 表示の位置（バイト）→ 行の中の本文の位置（バイト）。長さは `text.len() + 1`（行末の分）
    map: Vec<usize>,
}

impl Concealed {
    /// 表示の位置を、行の中の本文の位置にする
    pub fn to_src(&self, display: usize) -> usize {
        self.map[display.min(self.map.len() - 1)]
    }

    /// 行の中の本文の位置を、表示の位置にする（隠した記号の中なら、その後ろの文字の位置）
    pub fn to_display(&self, src: usize) -> usize {
        self.map.partition_point(|&s| s < src)
    }

    /// 本文の範囲を表示の範囲にする
    pub fn range_to_display(&self, r: &Range<usize>) -> Range<usize> {
        self.to_display(r.start)..self.to_display(r.end)
    }
}

/// 行で隠す・置き換える記号（行の中の範囲と、代わりに見せる文字。空なら隠すだけ）
pub fn hidden_ranges(line: &DocLine) -> Vec<(Range<usize>, &'static str)> {
    // インラインコードの「`」は、細い空白（約 .2em）にする。地の札（render.rs の pills_canvas）の左右の余白の分を空けるため
    // （Electron 版の .cm-inline-code の padding 0 4px。札は文字の装飾では余白を持てない）
    let code: Vec<&Range<usize>> = line
        .inline
        .iter()
        .filter(|(_, s)| *s == Inline::Code)
        .map(|(r, _)| r)
        .collect();
    let mut out: Vec<(Range<usize>, &'static str)> = line
        .inline
        .iter()
        .filter(|(_, s)| *s == Inline::Marker)
        .map(|(r, _)| {
            let beside_code = code.iter().any(|c| r.end == c.start || r.start == c.end);
            (r.clone(), if beside_code { "\u{2009}" } else { "" })
        })
        .collect();
    // 脚注の番号は、数字だけの名前なら上付きの数字にする（GPUI の文字は上付きにできないため）
    const SUP: [&str; 10] = ["⁰", "¹", "²", "³", "⁴", "⁵", "⁶", "⁷", "⁸", "⁹"];
    for (r, s) in &line.inline {
        if let Inline::Footnote(label) = s
            && label.bytes().all(|b| b.is_ascii_digit())
        {
            for (i, b) in label.bytes().enumerate() {
                let at = r.start + i;
                out.push((at..at + 1, SUP[(b - b'0') as usize]));
            }
        }
    }
    let text = &line.text;
    let indent = text.len() - text.trim_start_matches([' ', '\t']).len();
    match line.kind {
        // 引用の中のコードブロックの行の頭の「> 」（開きの行の段の数だけ。Electron 版は QuoteMark を行ごとに隠す）
        LineKind::Code | LineKind::Fence if line.quote > 0 => {
            let kept = crate::doc::strip_quote(text, usize::from(line.quote)).len();
            if kept < text.len() {
                out.push((0..text.len() - kept, ""));
            }
        }
        // 見出しの「## 」
        LineKind::Heading(_) => {
            let hashes = text.len() - text.trim_start_matches('#').len();
            let spaces = text[hashes..].len() - text[hashes..].trim_start().len();
            if hashes > 0 {
                out.push((0..hashes + spaces, ""));
            }
        }
        // 引用の「> 」は隠す（行の左の線は render.rs で引く）。コールアウトは、1 行目の「> [!NOTE]」を印と題に、
        // 2 行目からの「> 」は隠す（枠の色と線で囲んで見せるため）
        LineKind::Quote => {
            match line.callout {
                Some((_, true)) => {
                    if let Some(h) = crate::callout::head(text) {
                        // 種類の名前は札で描く（render.rs の callout_head。帳面も themes.css 624 行の札）ので、記号は隠すだけ。
                        // 題が無ければ、行が空にならないよう幅 0 の空白を置く
                        let shown = if h.untitled { "\u{200B}" } else { "" };
                        out.push((h.marker, shown));
                    }
                }
                _ => {
                    // 引用の中の引用の「>」も隠す（段の数は、render.rs の quote_bars が線の数で見せる）
                    let at = crate::doc::quote_marks_end(text);
                    // 中身の無い行（段落の間の `>`）が空にならないよう、幅 0 の空白を置く
                    let blank = |rest: &str| if rest.is_empty() { "\u{200B}" } else { "" };
                    out.push((indent..at, blank(&text[at..])));
                    // 中の箇条書き・チェック・見出しの記号。引用の行は図形の印を置かないので、字で見せる
                    let body = &text[at..];
                    if let LineKind::Heading(_) = crate::doc::classify(body) {
                        let hashes = body.len() - body.trim_start_matches('#').len();
                        let gap = body[hashes..].len() - body[hashes..].trim_start().len();
                        out.push((at..at + hashes + gap, blank(&body[hashes + gap..])));
                    } else if let Some((mark, end)) = super::lists::mark(body) {
                        let lead = body.len() - body.trim_start().len();
                        let shown = match mark {
                            super::lists::ListMark::Bullet => "• ",
                            super::lists::ListMark::Task(false) => "☐ ",
                            super::lists::ListMark::Task(true) => "☑ ",
                            super::lists::ListMark::Ordered(_) => "",
                        };
                        if !shown.is_empty() {
                            out.push((at + lead..at + end, shown));
                        }
                    }
                }
            }
        }
        // リストの行頭の字下げと記号は隠す。代わりに、行の左に深さの分の幅の記号（丸・チェックボックス・番号）を描く
        // （render.rs の list_mark_box。Electron 版の lists.js と同じく、文字ではなく図形で）
        // 区切り線（--- *** ___）は、記号を隠して線を引く（線は render.rs の rule_line。Electron 版の livepreview.js の
        // HrWidget）。行が空にならないよう、幅 0 の空白を置く
        LineKind::Rule => out.push((0..text.len(), "\u{200B}")),
        LineKind::ListItem => {
            if let Some((_, end)) = super::lists::mark(text) {
                out.push((0..end, ""));
            }
        }
        _ => {}
    }
    // 秘密の値（パスワード: 値）は、1 文字を「•」1 つにして隠す（コードの中は対象にしない。Electron 版の -webkit-text-security: disc）
    if !matches!(line.kind, LineKind::Code | LineKind::Fence)
        && let Some(r) = crate::secrets::secret_value(text)
    {
        out.extend(crate::secrets::mask_ranges(text, r));
    }
    // [[リンク]] の括弧。表示名（[[先|表示名]]）があれば、表示名だけを見せる。表示名は 1 つ目の | から 2 つ目の |
    // （無ければ ]]）まで。表示名が空なら、[[ と ]] だけを隠す（Electron 版の wikilink.js 32〜35 行）
    for s in &line.spans {
        if let SpanKind::Wiki(_) = s.kind {
            let inner = &line.text[s.range.clone()];
            if inner.starts_with("[[") && inner.ends_with("]]") && inner.len() >= 4 {
                let body = &inner[2..inner.len() - 2];
                let at = s.range.start + 2;
                let (open_end, close_start) = match body.split_once('|') {
                    Some((head, rest)) => {
                        let alias = rest.split('|').next().unwrap_or("");
                        if alias.trim().is_empty() {
                            (at, s.range.end - 2)
                        } else {
                            let from = at + head.len() + 1;
                            (from, from + alias.len())
                        }
                    }
                    None => (at, s.range.end - 2),
                };
                out.push((s.range.start..open_end, ""));
                out.push((close_start..s.range.end, ""));
            }
        }
    }
    out
}

/// 行の文字から記号を隠し・置き換えたものを作る。何も変わらなければ None。
/// 置き換えた文字の位置は、元の記号の先頭に対応させる。長さ 0 の範囲は、その位置に文字を足す
pub fn conceal(text: &str, hidden: &[(Range<usize>, &'static str)]) -> Option<Concealed> {
    let mut hide = vec![false; text.len()];
    let mut replace: Vec<(usize, &str)> = Vec::new();
    for (r, shown) in hidden {
        let r = r.start.min(text.len())..r.end.min(text.len());
        for h in &mut hide[r.clone()] {
            *h = true;
        }
        if !shown.is_empty() {
            replace.push((r.start, shown));
        }
    }
    if !hide.contains(&true) && replace.is_empty() {
        return None;
    }
    let mut out = String::with_capacity(text.len());
    let mut map = Vec::with_capacity(text.len() + 1);
    for (i, c) in text.char_indices() {
        for (_, shown) in replace.iter().filter(|(at, _)| *at == i) {
            out.push_str(shown);
            map.extend(std::iter::repeat_n(i, shown.len()));
        }
        if hide[i] {
            continue;
        }
        out.push(c);
        map.extend(i..i + c.len_utf8());
    }
    // 行末に足す文字（長さ 0 の範囲）
    for (_, shown) in replace.iter().filter(|(at, _)| *at == text.len()) {
        out.push_str(shown);
        map.extend(std::iter::repeat_n(text.len(), shown.len()));
    }
    map.push(text.len());
    Some(Concealed { text: out, map })
}

/// 分けた文字の塊（塊の始まりの表示の位置, 文字, 塊の中の位置にした色付け）
pub type Piece<T> = (usize, String, Vec<(Range<usize>, T)>);

/// 表示の文字を、`cuts`（表示の位置。小さい順）で分ける（文の途中の画像を間に描くため）。
/// 色付けも分けて、それぞれの塊の中の位置にする。戻り値: （塊の始まりの位置, 文字, 色付け）。`cuts` が空なら 1 つ
pub fn split_display<T: Clone>(
    text: &str,
    highlights: &[(Range<usize>, T)],
    cuts: &[usize],
) -> Vec<Piece<T>> {
    let mut bounds = vec![0];
    bounds.extend(cuts.iter().map(|&c| c.min(text.len())));
    bounds.push(text.len());
    bounds
        .windows(2)
        .map(|w| {
            let (start, end) = (w[0], w[1].max(w[0]));
            let hl = highlights
                .iter()
                .filter_map(|(r, s)| {
                    let (a, b) = (r.start.max(start), r.end.min(end));
                    (a < b).then(|| (a - start..b - start, s.clone()))
                })
                .collect();
            (start, text[start..end].to_owned(), hl)
        })
        .collect()
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::layout_with;

    fn concealed(src: &str) -> Concealed {
        let line = &layout_with(src, false)[0];
        conceal(&line.text, &hidden_ranges(line)).expect("隠すものがある")
    }

    #[test]
    fn hides_inline_marks_and_heading() {
        assert_eq!(concealed("a **太字** b").text, "a 太字 b");
        assert_eq!(concealed("## 見出し").text, "見出し");
        assert_eq!(
            concealed("`code` と [リンク](https://x.jp)").text,
            "\u{2009}code\u{2009} と リンク"
        );
        assert_eq!(concealed("[[手順]] と [[a|表示]]").text, "手順 と 表示");
        assert!(conceal("ふつう", &[]).is_none());
    }

    #[test]
    fn footnote_numbers_are_superscript() {
        let c = concealed("本文[^12] と [^注]");
        assert_eq!(c.text, "本文¹² と 注");
        // 上付きの数字は、元の数字の位置に対応する
        assert_eq!(c.to_src("本文".len()), "本文[^".len());
    }

    #[test]
    fn rule_marks_are_hidden() {
        // 記号は幅 0 の空白にし、線だけを見せる（線は render.rs で引く）
        for src in ["---", "***", "_ _ _"] {
            assert_eq!(concealed(src).text, "\u{200B}", "{src}");
        }
    }

    #[test]
    fn maps_positions_both_ways() {
        let c = concealed("a **b** c");
        // 表示 "a b c": 表示の 2（b）は本文の 4
        assert_eq!(c.to_src(2), 4);
        assert_eq!(c.to_src(5), 9); // 行末
        assert_eq!(c.to_display(4), 2);
        // 隠した ** の中は、後ろの文字の位置へ
        assert_eq!(c.to_display(2), 2);
        assert_eq!(c.to_display(9), 5);
        assert_eq!(c.range_to_display(&(4..5)), 2..3);
    }

    #[test]
    fn callout_heads_and_bodies() {
        let lines = layout_with(
            "> [!TIP] 題
> 本文
> [!bug]",
            false,
        );
        let c = |i: usize| {
            conceal(&lines[i].text, &hidden_ranges(&lines[i]))
                .unwrap()
                .text
        };
        // 既定の形（窓枠）: 記号は隠し、種類の名前は札で描く。題が無ければ幅 0 の空白
        assert_eq!(c(0), "題");
        assert_eq!(c(1), "本文");
        assert_eq!(c(2), "\u{200B}");
    }

    #[test]
    fn masks_secret_values() {
        assert_eq!(concealed("パスワード: hunter2").text, "パスワード: •••••••");
        let c = concealed("token: abc");
        // 伏せ字の位置は、値の先頭に対応する
        assert_eq!(c.to_src("token: ".len()), "token: ".len());
    }

    /// 表示名は 1 つ目の | から 2 つ目の |（無ければ ]]）まで。表示名が空なら、[[ と ]] だけを隠す（wikilink.js 32〜35 行）
    #[test]
    fn wiki_link_alias_like_electron() {
        assert_eq!(concealed("[[先|表示名|300]]").text, "表示名");
        assert_eq!(concealed("[[先|]]").text, "先|");
        assert_eq!(concealed("[[先| ]]").text, "先| ");
        assert_eq!(concealed("[[先|表示名]]").text, "表示名");
    }

    /// 引用の中のコードブロックは、各行の頭の引用の記号を隠す（Electron 版の livepreview.js は QuoteMark を行ごとに隠す）。
    /// 引用の外のコードの「> 」は、コードの中身なので隠さない
    #[test]
    fn quoted_code_block_hides_quote_marks() {
        let lines = layout_with("> ```\n> quoted code\n> ```", false);
        let shown = |l: &DocLine| {
            conceal(&l.text, &hidden_ranges(l)).map_or_else(|| l.text.clone(), |c| c.text)
        };
        assert_eq!(shown(&lines[1]), "quoted code");
        // 閉じていないものも同じ
        let lines = layout_with("> ```\n> 閉じていない", false);
        assert_eq!(shown(&lines[1]), "閉じていない");
        // 入れ子の引用の中のブロックは、開きの行の段の数だけ
        let lines = layout_with("> > ```\n> > a\n> > ```", false);
        assert_eq!(shown(&lines[1]), "a");
        // 引用の外のコードは、中身の「> 」を残す
        let lines = layout_with("```\n> プロンプト\n```", false);
        assert_eq!(shown(&lines[1]), "> プロンプト");
    }

    #[test]
    fn hides_nested_quote_marks() {
        assert_eq!(concealed(">> 二段").text, "二段");
        assert_eq!(concealed("> > > 三段").text, "三段");
    }

    /// 引用の中の箇条書き・チェック・見出しも、記号のまま出さない（箇条書きは「•」、チェックは箱の字、見出しは「#」を隠す）
    #[test]
    fn replaces_marks_inside_a_quote() {
        for (src, want) in [
            ("> - 点", "• 点"),
            ("> - [ ] まだ", "☐ まだ"),
            ("> - [x] 済み", "☑ 済み"),
            ("> ## 見出し", "見出し"),
            ("> 1. 番号", "1. 番号"),
            ("> -5 度", "-5 度"),
            ("> #タグ", "#タグ"),
            // 字下げした引用（リストの中など）。前の空白は残す
            ("    > 深い", "    深い"),
            ("\t> > タブ", "\tタブ"),
            // 中身の無い行は、記号のまま出さず、幅 0 の空白で高さだけを持つ
            ("> >", "\u{200B}"),
            ("> ", "\u{200B}"),
            ("> ## ", "\u{200B}"),
        ] {
            assert_eq!(concealed(src).text, want, "{src}");
        }
    }

    #[test]
    fn replaces_list_and_quote_marks() {
        // リストの字下げと記号は隠す（記号は行の左に図形で描く）
        assert_eq!(concealed("- 項目").text, "項目");
        assert_eq!(concealed("  - [ ] やる").text, "やる");
        assert_eq!(concealed("- [x] 済み").text, "済み");
        assert_eq!(concealed("  12. 番号").text, "番号");
        assert_eq!(concealed("> 引用").text, "引用");
        // 表示の頭は、記号の後ろの文字の位置。記号の中の位置は、表示の頭へ
        let c = concealed("  - [ ] a");
        assert_eq!(c.to_src(0), "  - [ ] ".len());
        assert_eq!(c.to_src(1), "  - [ ] a".len());
        assert_eq!(c.to_display(0), 0);
        assert_eq!(c.to_display(4), 0);
        assert_eq!(c.range_to_display(&(0..9)), 0..1);
    }

    #[test]
    fn inserts_at_empty_ranges() {
        // 長さ 0 の範囲は、その位置に文字を足す（行末も）。足した文字は、その位置に対応する
        let c = conceal("a #t", &[(2..2, "_"), (4..4, "_")]).unwrap();
        assert_eq!(c.text, "a _#t_");
        assert_eq!(c.to_src(2), 2);
        assert_eq!(c.to_src(3), 2);
        assert_eq!(c.to_src(6), 4);
        assert_eq!(c.range_to_display(&(2..4)), 2..5);
    }

    #[test]
    fn multibyte_positions() {
        let c = concealed("**日本**語");
        assert_eq!(c.text, "日本語");
        assert_eq!(c.to_src(3), 5); // 「本」
        assert_eq!(c.to_src(6), 10); // 「語」
        assert_eq!(c.to_display(10), 6);
    }

    /// 「記号を常に表示する」がオンでも、閲覧専用の間は記号を隠す（Electron 版の test/renderer/tests.js 441 行と同じ。読むだけなら記号は邪魔になる）。
    /// 編集できるようにすれば、設定のとおりに戻る
    #[test]
    fn read_only_hides_marks_even_if_always_shown() {
        assert!(!always_marks(true, true), "閲覧専用なのに記号を見せる");
        assert!(always_marks(true, false));
        assert!(!always_marks(false, true));
        assert!(!always_marks(false, false));
    }

    #[test]
    fn splits_display_at_images() {
        let hl = vec![(0..5, 'a'), (6..9, 'b')];
        let got = split_display("abcdefghi", &hl, &[3, 6]);
        assert_eq!(
            got,
            vec![
                (0, "abc".to_owned(), vec![(0..3, 'a')]),
                (3, "def".to_owned(), vec![(0..2, 'a')]),
                (6, "ghi".to_owned(), vec![(0..3, 'b')]),
            ]
        );
        // 分けなければ 1 つ。行頭の画像は空の塊から始まる
        assert_eq!(split_display("ab", &hl, &[]).len(), 1);
        assert_eq!(split_display("ab", &hl, &[0])[0].1, "");
    }
}
