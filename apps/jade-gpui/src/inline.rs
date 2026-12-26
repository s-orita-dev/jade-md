//! 1 行の中の Markdown の書式（太字・斜体・取り消し線・インラインコード・リンク・URL）。
//!
//! 表示する文字は元の文字のままにし（記号は消さずに薄く出す）、位置がずれないようにする。
//! Electron 版の「Markdown の記号を常に表示する」と同じ見え方。選択とコピーの位置がそのまま本文の位置になる。

use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;

/// 区間に付ける書式
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Inline {
    /// 書式の記号（`**`・`` ` ``・`[`・`](url)` など）。薄く出す
    Marker,
    Bold,
    Italic,
    Strike,
    Code,
    /// リンクの文字・URL（クリックで開く先）
    Link(String),
    /// 本文の脚注の参照 `[^名前]` の名前（上付きにし、クリックで説明の行へ移る）
    Footnote(String),
    /// 行頭の脚注の説明の見出し `[^名前]:`（色付けする）
    FootnoteDef,
}

static BOLD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\*\*([^*\n]+?)\*\*|__([^_\n]+?)__").expect("固定の正規表現"));
static BOLD_ITALIC: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\*\*\*([^*\n]+?)\*\*\*").expect("固定の正規表現"));
static STRIKE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"~~([^~\n]+?)~~").expect("固定の正規表現"));
// *a* と _a_（_ は単語の途中では斜体にしない: snake_case_name）。前後の 1 文字を含めて探す
static ITALIC: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"\*([^*\s](?:[^*\n]*[^*\s])?)\*|(?:^|[^\w])(_([^_\s](?:[^_\n]*[^_\s])?)_)(?:$|[^\w])",
    )
    .expect("固定の正規表現")
});
static MD_LINK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\[([^\[\]\n]+)\]\((<[^<>\n]+>|[^()\s]+)\)").expect("固定の正規表現")
});
/// 脚注の参照 `[^名前]`（名前に空白・括弧は使えない。Electron 版と同じ）
static FOOTNOTE_REF: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\[\^([^\]\s\[]+)\]").expect("固定の正規表現"));
/// 行頭の脚注の説明 `[^名前]:`（Electron 版の FOOTNOTE_DEF_RE と同じ）
static FOOTNOTE_DEF: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\[\^([^\]\s\[]+)\]:").expect("固定の正規表現"));
static URL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"https?://[^\s<>"'`）」』】\]\)]+[^\s<>"'`）」』】\]\).,、。:;!?]"#)
        .expect("固定の正規表現")
});

/// `i` の文字の前に `\` が奇数個続く（その文字はエスケープされている）
pub fn escaped(bytes: &[u8], i: usize) -> bool {
    bytes[..i].iter().rev().take_while(|&&b| b == b'\\').count() % 2 == 1
}

/// 範囲を空白にした文字（位置は変えない）。すでに書式を付けた所を、後の書式の対象から外すために使う
fn blank(text: &mut String, range: Range<usize>) {
    let replaced: String = text[range.clone()]
        .chars()
        .flat_map(|c| std::iter::repeat_n(' ', c.len_utf8()))
        .collect();
    text.replace_range(range, &replaced);
}

/// インラインコードの区間（開きの位置, ` の数, 閉じの位置）。同じ数の ` で閉じる。閉じていないものは含めない
fn code_spans(text: &str) -> Vec<(usize, usize, usize)> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        // `\`` は記号ではない（エスケープ）
        if bytes[i] != b'`' || escaped(bytes, i) {
            i += 1;
            continue;
        }
        let run = bytes[i..].iter().take_while(|&&b| b == b'`').count();
        let open_end = i + run;
        let fence = &text[i..open_end];
        match text[open_end..].find(fence) {
            Some(rel) => {
                let close = open_end + rel;
                out.push((i, run, close));
                i = close + run;
            }
            None => i = open_end,
        }
    }
    out
}

/// 文中の数式 `$…$` の範囲（`$` を含む。中の式は `&text[r.start + 1..r.end - 1]`）。
/// Electron 版 math.js の `inlineMath` と同じ決まり。金額やシェルの変数を数式と読まないよう、Pandoc の決まりを日本語の文にも効くように強めてある。
/// - 開きの `$` の直後と、閉じの `$` の直前は空白でない（「$5 と $10」は数式にしない）
/// - 閉じの `$` の直後は英数字・`_` でない。日本語は語の間に空白を入れないので、「$HOMEと$PATH」の 2 つ目の `$` が閉じになるのを防ぐ
/// - `$$` は文中の数式にしない。閉じが無ければ（行末まで）数式ではない（行をまたがない）
/// - `\$` は開きにも閉じにもしない。インラインコードの中の `$` は開きにしない
/// - 閉じにできない `$` に出会ったら、そこで数式でないとする（その先の `$` まで探すと、
///   「$HOMEと$PATH と $x$」が先頭から最後の `$` まで 1 つの数式になる）
pub fn inline_math(text: &str) -> Vec<Range<usize>> {
    inline_math_outside(text, &code_spans(text))
}

fn inline_math_outside(text: &str, code: &[(usize, usize, usize)]) -> Vec<Range<usize>> {
    let b = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let in_code = code
            .iter()
            .any(|&(open, run, close)| (open..close + run).contains(&i));
        if b[i] != b'$' || in_code || escaped(b, i) {
            i += 1;
            continue;
        }
        match math_end(b, i) {
            Some(end) => {
                out.push(i..end);
                i = end;
            }
            None => i += 1,
        }
    }
    out
}

/// `pos` の `$` を開きとする数式の終わり（閉じの `$` の次の位置）
fn math_end(b: &[u8], pos: usize) -> Option<usize> {
    let space = |c: u8| matches!(c, b' ' | b'\t' | b'\n');
    // 開きの直後が、行末・空白・`$` なら数式ではない。直前が `$` なら、`$$` の 2 つ目
    if b.get(pos + 1).is_none_or(|&c| c == b'$' || space(c)) || (pos > 0 && b[pos - 1] == b'$') {
        return None;
    }
    let mut i = pos + 1;
    while i < b.len() {
        match b[i] {
            // `\$` などは閉じの `$` にしない
            b'\\' => i += 2,
            b'$' => {
                let word = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
                let next_blocks = b.get(i + 1).is_some_and(|&c| word(c) || c == b'$');
                return (!space(b[i - 1]) && !next_blocks).then_some(i + 1);
            }
            _ => i += 1,
        }
    }
    None
}

/// 行の中の書式の区間（重なることがある。後のものが前のものに重ねて効く）
pub fn inline_styles(text: &str) -> Vec<(Range<usize>, Inline)> {
    let mut out = Vec::new();
    let mut work = text.to_owned();

    // 1. インラインコード（中は他の書式にしない）。同じ数の ` で閉じる
    let code = code_spans(text);
    for &(open, run, close) in &code {
        out.push((open..open + run, Inline::Marker));
        out.push((open + run..close, Inline::Code));
        out.push((close..close + run, Inline::Marker));
        blank(&mut work, open..close + run);
    }

    // 1a. 文中の数式 `$…$`（中の `_` `*` `\` を、強調やエスケープと読まない。描くのは編集欄の側）
    for r in inline_math_outside(text, &code) {
        blank(&mut work, r);
    }

    // 1b. エスケープ（`\*`・`\#` など）: `\` は記号として薄く（記号を隠す行では隠し）、後ろの記号は書式にしない（CommonMark と同じ）
    //     本文に書いた Windows のパス（`\\サーバー\共有`・`D:\.git`）の中の `\` はエスケープにしない
    let paths = crate::href::bare_paths(text);
    let wb = work.clone().into_bytes();
    let mut i = 0;
    while i + 1 < wb.len() {
        let in_path = paths.iter().any(|p| p.contains(&i));
        if wb[i] == b'\\' && wb[i + 1].is_ascii_punctuation() && !in_path {
            out.push((i..i + 1, Inline::Marker));
            blank(&mut work, i..i + 2);
            i += 2;
        } else {
            i += 1;
        }
    }

    // 2. 脚注。行頭の説明の見出し `[^名前]:` と、本文の参照 `[^名前]`（リンクと読まないよう、リンクより先に見る）
    if let Some(m) = FOOTNOTE_DEF.find(&work.clone()) {
        out.push((m.range(), Inline::FootnoteDef));
        blank(&mut work, m.range());
    }
    for c in FOOTNOTE_REF.captures_iter(&work.clone()) {
        let whole = c.get(0).expect("一致した全体");
        let label = c.get(1).expect("グループ 1");
        out.push((whole.start()..label.start(), Inline::Marker));
        out.push((label.range(), Inline::Footnote(label.as_str().to_owned())));
        out.push((label.end()..whole.end(), Inline::Marker));
        blank(&mut work, whole.range());
    }

    // 3. リンク [文字](URL)。画像 ![…](…) は別に扱うので除く
    for c in MD_LINK.captures_iter(&work.clone()) {
        let whole = c.get(0).expect("一致した全体");
        if work[..whole.start()].ends_with('!') {
            continue;
        }
        let label = c.get(1).expect("グループ 1");
        let url = c.get(2).expect("グループ 2");
        out.push((whole.start()..label.start(), Inline::Marker));
        // 空白を含む行き先は <…> で囲んで書く（ファイルのドロップで入れるリンク）。囲みは行き先に含めない
        let dest = url.as_str();
        let dest = dest
            .strip_prefix('<')
            .and_then(|d| d.strip_suffix('>'))
            .unwrap_or(dest);
        out.push((label.range(), Inline::Link(dest.to_owned())));
        out.push((label.end()..whole.end(), Inline::Marker));
        blank(&mut work, url.start() - 2..whole.end());
    }

    // 4. 本文にそのまま書いた URL
    for m in URL.find_iter(&work.clone()) {
        out.push((m.range(), Inline::Link(m.as_str().to_owned())));
        blank(&mut work, m.range());
    }

    // 5. 太字斜体 `***…***`・太字・取り消し線・斜体（記号は薄く、中身に書式）。
    //    太字斜体は、外側の `*` も内側の `**` も記号にし、中身を太字と斜体の両方にする（Electron 版の Lezer の読み方と同じ。
    //    斜体を後に並べて、色は斜体の色を勝たせる。style.css 574・576 行は .tok-em が後）
    for c in BOLD_ITALIC.captures_iter(&work.clone()) {
        let whole = c.get(0).expect("一致した全体");
        let inner = c.get(1).expect("中身のグループ");
        out.push((whole.start()..inner.start(), Inline::Marker));
        out.push((inner.range(), Inline::Bold));
        out.push((inner.range(), Inline::Italic));
        out.push((inner.end()..whole.end(), Inline::Marker));
        blank(&mut work, whole.range());
    }
    for (re, style) in [(&*BOLD, Inline::Bold), (&*STRIKE, Inline::Strike)] {
        for c in re.captures_iter(&work.clone()) {
            let whole = c.get(0).expect("一致した全体");
            let inner = c.get(1).or_else(|| c.get(2)).expect("中身のグループ");
            out.push((whole.start()..inner.start(), Inline::Marker));
            out.push((inner.range(), style.clone()));
            out.push((inner.end()..whole.end(), Inline::Marker));
            blank(&mut work, whole.range());
        }
    }
    for c in ITALIC.captures_iter(&work.clone()) {
        let (whole, inner) = match (c.get(1), c.get(2), c.get(3)) {
            (Some(inner), _, _) => (c.get(0).expect("一致した全体"), inner),
            (None, Some(whole), Some(inner)) => (whole, inner),
            _ => continue,
        };
        out.push((whole.start()..inner.start(), Inline::Marker));
        out.push((inner.range(), Inline::Italic));
        out.push((inner.end()..whole.end(), Inline::Marker));
    }
    out.retain(|(r, _)| !r.is_empty());
    out.sort_by_key(|(r, _)| r.start);
    out
}

/// 本文の中の、脚注 `label` の説明の行（行頭の `[^名前]:`）の範囲（無ければ None）
pub fn find_footnote_def(body: &str, label: &str) -> Option<Range<usize>> {
    let mut start = 0;
    for line in body.split('\n') {
        let end = start + line.len();
        if FOOTNOTE_DEF
            .captures(line)
            .is_some_and(|c| c.get(1).is_some_and(|m| m.as_str() == label))
        {
            return Some(start..end);
        }
        start = end + 1;
    }
    None
}
#[cfg(test)]
mod tests {
    use super::*;

    fn shown(text: &str) -> Vec<(&str, Inline)> {
        inline_styles(text)
            .into_iter()
            .map(|(r, s)| (&text[r], s))
            .collect()
    }

    #[test]
    fn bold_italic_strike() {
        use Inline::*;
        assert_eq!(
            shown("a **太字** b"),
            [("**", Marker), ("太字", Bold), ("**", Marker)]
        );
        assert_eq!(
            shown("*斜体* と ~~消す~~"),
            [
                ("*", Marker),
                ("斜体", Italic),
                ("*", Marker),
                ("~~", Marker),
                ("消す", Strike),
                ("~~", Marker),
            ]
        );
        assert_eq!(shown("_x_"), [("_", Marker), ("x", Italic), ("_", Marker)]);
    }

    #[test]
    fn not_formatting() {
        // 単語の途中の _、箇条書きの *、閉じていない記号
        assert!(shown("snake_case_name").is_empty());
        assert!(shown("* 箇条書き").is_empty());
        assert!(shown("a ** b").is_empty());
        assert!(shown("`閉じていない").is_empty());
    }

    #[test]
    fn code_hides_other_formats() {
        use Inline::*;
        assert_eq!(
            shown("x `**a** http://e.com` y"),
            [("`", Marker), ("**a** http://e.com", Code), ("`", Marker)]
        );
        assert_eq!(shown("``a ` b``")[1], ("a ` b", Code));
    }

    #[test]
    fn links_and_urls() {
        let s = shown("[社内 wiki](https://w.example/x) と https://a.example/p?q=1。");
        assert_eq!(s[0], ("[", Inline::Marker));
        assert_eq!(
            s[1],
            ("社内 wiki", Inline::Link("https://w.example/x".into()))
        );
        assert_eq!(s[2], ("](https://w.example/x)", Inline::Marker));
        // 句点は URL に含めない
        assert_eq!(
            s[3],
            (
                "https://a.example/p?q=1",
                Inline::Link("https://a.example/p?q=1".into())
            )
        );
        // 画像は対象外
        assert!(shown("![図](img.png)").is_empty());
        // [[リンク]] は対象外（別に扱う）
        assert!(shown("[[メモ]]").is_empty());
    }

    #[test]
    fn angle_bracket_destination() {
        let s = shown("[見積 書.xlsx](<file:///D:/資料/見積 書.xlsx>)");
        assert_eq!(
            s[1],
            (
                "見積 書.xlsx",
                Inline::Link("file:///D:/資料/見積 書.xlsx".into())
            )
        );
    }

    #[test]
    fn bold_inside_link_label_is_not_double_marked() {
        let s = shown("**[a](u)**");
        assert!(s.contains(&("a", Inline::Link("u".into()))));
    }

    #[test]
    fn footnotes() {
        use Inline::*;
        assert_eq!(
            shown("本文[^1] と [^note]"),
            [
                ("[^", Marker),
                ("1", Footnote("1".into())),
                ("]", Marker),
                ("[^", Marker),
                ("note", Footnote("note".into())),
                ("]", Marker),
            ]
        );
        // 行頭の説明は見出しとして色付けし、参照にはしない
        assert_eq!(shown("[^1]: 説明")[0], ("[^1]:", FootnoteDef));
        assert_eq!(shown("[^1]: 説明").len(), 1);
        // 空白・空の名前は脚注にしない。コードの中も
        assert!(shown("[^a b] [^]").is_empty());
        assert!(
            !shown("`[^1]`")
                .iter()
                .any(|(_, s)| matches!(s, Footnote(_)))
        );
        let body = "本文[^1]\n\n[^2]: 別\n[^1]: 説明";
        let r = find_footnote_def(body, "1").unwrap();
        assert_eq!(&body[r], "[^1]: 説明");
        assert_eq!(find_footnote_def(body, "3"), None);
    }

    #[test]
    fn escapes_are_not_markup() {
        use Inline::*;
        // \* は太字・斜体にしない。\ は記号として薄く出す（記号を隠す行では隠す）
        assert_eq!(shown(r"\*太字にしない\*"), [(r"\", Marker), (r"\", Marker)]);
        assert_eq!(shown(r"\[^1] \[a](b)"), [(r"\", Marker), (r"\", Marker)]);
        // \` はコードにしない。\\ は \ 自身
        assert_eq!(shown(r"\`a`"), [(r"\", Marker)]);
        assert_eq!(
            shown(r"\\**太字**"),
            [
                (r"\", Marker),
                ("**", Marker),
                ("太字", Bold),
                ("**", Marker)
            ]
        );
        // コードの中のエスケープはそのまま
        assert_eq!(shown(r"`\*`")[1], (r"\*", Code));
        // 記号でない文字の前の \ と、Windows のパスの中の \ はそのまま
        assert!(shown(r"D:\資料\a").is_empty());
        assert!(shown(r"\\srv\共有\.git と D:\a\[x]").is_empty());
    }

    fn maths(text: &str) -> Vec<&str> {
        inline_math(text).into_iter().map(|r| &text[r]).collect()
    }

    #[test]
    fn 文中の数式を見つける() {
        // tests.js「文中の $…$ を描く」
        assert_eq!(maths("式 $x^2$ です"), ["$x^2$"]);
        assert_eq!(maths("$a$ と $b$"), ["$a$", "$b$"]);
        // 中の _ や * を強調と読まない
        assert_eq!(maths("$a_b_c * d * e$"), ["$a_b_c * d * e$"]);
        assert!(shown("$a_b_c * d * e$").is_empty());
        assert_eq!(maths("日本語$x$の中"), ["$x$"]);
        // 閉じの $ の直後が英数字・_ でなければ閉じ（日本語・記号・空白は可）
        assert_eq!(maths("$x$、$y$"), ["$x$", "$y$"]);
    }

    #[test]
    fn 金額やシェルの変数は数式にしない() {
        // tests.js「金額（$5 と $10）は数式にしない」「日本語の文中の $変数」
        for text in [
            "価格は $5 と $10 です",
            "$HOMEと$PATHを確認する",
            "$foo、$bar を渡す",
            "$5と$10",
            "$x と書きかけ",
            "$ x$",
            "$x $",
            "$$x$$",
            "$",
        ] {
            assert!(maths(text).is_empty(), "{text}");
        }
        // 閉じにできない $ があれば、その先の $ まで 1 つの数式にしない（最後の $x$ だけが数式）
        assert_eq!(maths("$HOMEと$PATH と $x$"), ["$x$"]);
    }

    #[test]
    fn 数式の閉じと開きの細かい決まり() {
        // \$ は区切りにしない（tests.js「\$ は数式の区切りにしない」: $y\$z$ だけが数式）
        assert_eq!(maths(r"\$x$ と $y\$z$"), [r"$y\$z$"]);
        // \\ のあとの $ は閉じになる（\\ は \ 自身）
        assert_eq!(maths(r"$a\\$ b"), [r"$a\\$"]);
        // $$ の 2 つ目の $ は開きにしない
        assert!(maths("$$x$").is_empty());
        // 閉じの $ の直前が空白なら、そこで数式でない（その先の $ には進まない）
        // （開きの $ は 1 つ目だけが失敗する。2 つ目の $ からは、改めて開きとして見る）
        assert_eq!(maths("$a $b$"), ["$b$"]);
    }

    #[test]
    fn インラインコードの中は数式にしない() {
        // tests.js「コードの中の $ は数式にしない」
        assert!(maths("`$x$`").is_empty());
        assert!(maths("`$x$` と ``$y$``").is_empty());
        assert_eq!(maths("`a` $x$ `b`"), ["$x$"]);
        // コードの外の開きは、コードをまたいでもよい（Electron 版と同じ）
        assert_eq!(maths("$a `b$` c$"), ["$a `b$"]);
    }

    #[test]
    fn 数式の中の記号は書式にしない() {
        // 数式の中の \{ をエスケープの記号として隠さない
        assert!(shown(r"$\{a\}$").is_empty());
        assert!(shown(r"$a*b*c$").is_empty());
        // 数式の外は、これまでどおり
        assert_eq!(shown("$x$ **b**")[1], ("b", Inline::Bold));
    }
}
