//! メモの本文を、画面に出す行の並びにする（GPUI に依存しない部分）。
//!
//! 行ごとに種類（見出し・コード・引用・箇条書き・本文・空行）を決め、
//! `[[リンク]]` と `#タグ` の位置を、その行の文字の中の位置にしておく（クリックできるようにするため）。

use std::ops::Range;
use std::sync::LazyLock;

use jade_core::links::{WikiTarget, wiki_links};
use jade_core::markdown::code_blocks;
use jade_core::tags::tag_ranges;
use pulldown_cmark::{Event, Tag};
use regex::Regex;

use crate::highlight::{self, Tok};
use crate::inline::{Inline, inline_styles};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LineKind {
    /// 見出し（1〜6）
    Heading(u8),
    /// コードブロックの囲み（``` の行）
    Fence,
    /// コードブロックの中身
    Code,
    Quote,
    ListItem,
    Text,
    Blank,
    /// 区切り線（`---` `***` `___`）
    Rule,
}

/// 表の行にしない種類の行（コードの中・見出し・箇条書き・引用）
pub fn never_table(kind: &LineKind) -> bool {
    matches!(
        kind,
        LineKind::Code
            | LineKind::Fence
            | LineKind::Heading(_)
            | LineKind::ListItem
            | LineKind::Quote
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpanKind {
    /// `[[ ]]` リンク
    Wiki(WikiTarget),
    /// `#タグ`（`#` を除いた名前）
    Tag(String),
    /// Markdown のリンク `[文字](URL)` と、本文に書いた URL
    Url(String),
}

/// 行の中の、クリックできる部分
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    /// `DocLine::text` の中の位置（バイト）
    pub range: Range<usize>,
    pub kind: SpanKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocLine {
    pub kind: LineKind,
    /// 画面に出す文字（見出しは先頭の `#` と空白を除く）
    pub text: String,
    /// 本文の中での、この行の先頭の位置（バイト）
    pub start: usize,
    /// 本文の中での、`text` の先頭の位置（バイト。見出しは `#` と空白の後ろ）。
    /// `text` の中の位置に足すと本文の位置になる（選択した範囲のコピーに使う）
    pub src: usize,
    pub spans: Vec<Span>,
    /// 行の中の書式（太字・斜体・コード・リンクなど。`text` の中の位置）
    pub inline: Vec<(Range<usize>, Inline)>,
    /// 表の行なら、その情報（列の幅など）
    pub table: Option<crate::table::TableRow>,
    /// コールアウトに入る行なら、その種類と、1 行目（`> [!NOTE] 題` の行）か
    pub callout: Option<(crate::callout::CalloutKind, bool)>,
    /// コードブロックの中身の行の色付け（`text` の中の位置。言語の分からないものは空）
    pub syntax: Vec<(Range<usize>, Tok)>,
    /// 引用の中のコードブロック（囲みと中身の行）なら、開きの行の引用の段の数（`> ` を隠す数）。ほかは 0
    pub quote: u8,
}

impl DocLine {
    /// 引用の中の行か（引用の中のコードブロックの行も含む）
    pub fn in_quote(&self) -> bool {
        self.kind == LineKind::Quote || self.quote > 0
    }

    /// 引用の段の数（`> > 文` は 2。引用の行でなければ 0）
    pub fn quote_depth(&self) -> usize {
        if self.kind != LineKind::Quote {
            return usize::from(self.quote);
        }
        self.text[..quote_marks_end(&self.text)]
            .matches('>')
            .count()
    }
}

/// 引用の行の、記号（`> > `）の終わりの位置。リストの中の引用のように字下げしていてもよい（字下げは記号の前に残る）
pub(crate) fn quote_marks_end(line: &str) -> usize {
    line.len() - strip_quote(line.trim_start_matches([' ', '\t']), usize::MAX).len()
}

/// 本文を行の並びにする
#[cfg(test)]
pub fn layout(body: &str) -> Vec<DocLine> {
    layout_with(body, true)
}

/// 本文を行の並びにする。`strip_headings` が false なら、見出しの `#` も表示する文字に含める
/// （編集欄では、書いた文字をそのまま見せる）
pub fn layout_with(body: &str, strip_headings: bool) -> Vec<DocLine> {
    // コードブロックの行（開き・閉じ・中身）を先に求める
    let blocks = code_blocks(body);
    // コードブロックの色付け（本文の位置。ブロックごとにまとめて読む。複数行の文字列・コメントがあるため）
    let mut syntax: Vec<(Range<usize>, Tok)> = blocks
        .iter()
        .filter_map(|b| Some((b, b.lang.as_deref()?)))
        .flat_map(|(b, lang)| {
            highlight::highlight(lang, &body[b.content.clone()])
                .into_iter()
                .map(move |(r, t)| (r.start + b.content.start..r.end + b.content.start, t))
        })
        .collect();
    syntax.sort_by_key(|(r, _)| r.start);
    let mut syn_ix = 0;
    let links = wiki_links(body);
    let tags = tag_ranges(body);

    let mut out = Vec::new();
    let mut pos = 0;
    let mut block_iter = blocks.iter().peekable();
    let mut link_iter = links.iter().peekable();
    let mut tag_iter = tags.iter().peekable();
    let raws: Vec<&str> = body.split('\n').collect();
    // 前の行が、Setext の見出しの文字になれる段落の行か
    let mut prev_para = false;
    for (i, &raw) in raws.iter().enumerate() {
        let start = pos;
        let end = pos + raw.len();
        pos = end + 1;

        // この行より前で終わったコードブロックは捨てる
        while block_iter.peek().is_some_and(|b| b.range.end < start) {
            block_iter.next();
        }
        let in_block = block_iter.peek().filter(|b| b.range.start <= start);
        // 引用の中のコードブロックなら、開きの行の引用の段の数（行の頭の `> ` を、その数だけ隠す）
        let quote = in_block.map_or(0, |b| {
            let open = body[b.range.start..].split('\n').next().unwrap_or("");
            let prefix = &open[..open.len() - open.trim_start_matches([' ', '\t', '>']).len()];
            u8::try_from(prefix.matches('>').count()).unwrap_or(u8::MAX)
        });
        let kind = match in_block {
            // 開きの行
            Some(b) if start == b.range.start => LineKind::Fence,
            // 閉じの行（閉じていれば、中身は閉じの行の手前で終わる。閉じていなければ末尾まで中身）
            Some(b) if end == b.range.end && b.content.end < b.range.end => LineKind::Fence,
            Some(_) => LineKind::Code,
            // Setext の見出しの下線（段落の次の行の === と ---）は、区切り線にせず文字のまま残す（livepreview.js 317 行）
            None if prev_para && setext_level(raw).is_some() => LineKind::Text,
            None => match classify(raw) {
                LineKind::Text if is_para(raw) => {
                    match raws.get(i + 1).and_then(|n| setext_level(n)) {
                        Some(level) => LineKind::Heading(level),
                        None => LineKind::Text,
                    }
                }
                k => k,
            },
        };
        prev_para = in_block.is_none() && classify(raw) == LineKind::Text && is_para(raw);

        // 見出しは先頭の「# 」を除いて出す。除いた分だけ、リンク・タグの位置をずらす（Setext の見出しには # が無い）
        let skip = match kind {
            LineKind::Heading(level) if strip_headings && raw.starts_with('#') => {
                let after = &raw[level as usize..];
                level as usize + (after.len() - after.trim_start().len())
            }
            _ => 0,
        };
        let mut spans = Vec::new();
        while link_iter.peek().is_some_and(|l| l.pos < end) {
            let l = link_iter.next().expect("peek で確かめた");
            // [[ から ]] まで。中身の長さは本文から求める
            let close = body[l.pos..end].find("]]").map_or(end, |i| l.pos + i + 2);
            if l.pos >= start + skip {
                spans.push(Span {
                    range: l.pos - start - skip..close - start - skip,
                    kind: SpanKind::Wiki(l.parsed.clone()),
                });
            }
        }
        while tag_iter.peek().is_some_and(|t| t.start < end) {
            let t = tag_iter.next().expect("peek で確かめた");
            if t.start >= start + skip {
                spans.push(Span {
                    range: t.start - start - skip..t.end - start - skip,
                    kind: SpanKind::Tag(t.tag.clone()),
                });
            }
        }
        // 行の中の書式とリンク（コードの中は付けない）。Markdown のリンク・URL もクリックできるようにする
        let text = &raw[skip..];
        let inline = match kind {
            LineKind::Code | LineKind::Fence | LineKind::Rule => Vec::new(),
            _ => inline_styles(text),
        };
        for (range, style) in &inline {
            if let Inline::Link(url) = style {
                spans.push(Span {
                    range: range.clone(),
                    kind: SpanKind::Url(url.clone()),
                });
            }
        }
        // 本文に書いたパス（D:\…・\\サーバー\…）も開けるようにする（書式・リンクの中・コードの中は除く）
        if !matches!(kind, LineKind::Code | LineKind::Fence | LineKind::Rule) {
            for r in crate::href::bare_paths(text) {
                let covered = inline
                    .iter()
                    .filter(|(_, k)| matches!(k, Inline::Code | Inline::Link(_)))
                    .any(|(s, _)| s.start < r.end && r.start < s.end)
                    || spans
                        .iter()
                        .any(|s| s.range.start < r.end && r.start < s.range.end);
                if !covered {
                    let path = text[r.clone()].to_owned();
                    spans.push(Span {
                        range: r,
                        kind: SpanKind::Url(path),
                    });
                }
            }
        }
        spans.sort_by_key(|s| s.range.start);
        // この行にかかる色付けを、行の中の位置にして切り出す（複数行にまたがるものは行ごとに切る）
        let mut line_syntax = Vec::new();
        if kind == LineKind::Code {
            while syntax.get(syn_ix).is_some_and(|(r, _)| r.end <= start) {
                syn_ix += 1;
            }
            let mut j = syn_ix;
            while let Some((r, t)) = syntax.get(j).filter(|(r, _)| r.start < end) {
                let (s, e) = (r.start.max(start), r.end.min(end));
                if s < e {
                    line_syntax.push((s - start..e - start, *t));
                }
                j += 1;
            }
        }
        out.push(DocLine {
            kind,
            text: text.to_owned(),
            start,
            src: start + skip,
            spans,
            inline,
            table: None,
            callout: None,
            syntax: line_syntax,
            quote,
        });
    }
    // 表（コードの中・見出し・箇条書き・引用は除く。行頭に | の無い表も読むので、| を含む箇条書きと引用を表にしない）
    let texts: Vec<&str> = out.iter().map(|l| l.text.as_str()).collect();
    let tables = crate::table::find_tables(&texts, |i| never_table(&out[i].kind));
    // コールアウト（引用の行の並び）
    let quotes: Vec<(bool, &str)> = out
        .iter()
        // コードの行の「[!NOTE]」は題ではないので、文字は渡さない
        .map(|l| (l.in_quote(), if l.quote > 0 { "" } else { l.text.as_str() }))
        .collect();
    let callouts = crate::callout::find_callouts(&quotes);
    for (line, c) in out.iter_mut().zip(callouts) {
        line.callout = c;
    }
    for (line, t) in out.iter_mut().zip(tables) {
        line.table = t;
    }
    out
}

/// 図・式・HTML のように、カーソルが無いときは画像に置き換えて見せるブロックの種類
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockKind {
    /// ```mermaid の囲み
    Mermaid,
    /// 行の数式（`$$` だけの行から `$$` だけの行まで、または 1 行の `$$式$$`）
    Math,
    /// 文書の直下の HTML ブロック（行頭から始まり、開きタグと閉じタグがそろっているもの）
    Html,
}

/// 画像に置き換えられるブロック 1 つ
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RichBlock {
    pub kind: BlockKind,
    /// 開きの囲みの行から閉じの囲みの行までの、行の番号（終わりは含まない）
    pub lines: Range<usize>,
    /// 描くもとの文字（図なら中身。開き・閉じの囲みは含まない。式なら `$$` を除いて前後の空白を落としたもの。式は空のことがある。
    /// HTML ブロックなら、行をそのまま改行でつないだもの）
    pub text: String,
}

impl RichBlock {
    /// 画像をクリックしたときにカーソルを置く行（図は中身の先頭。中身が空なら開きの行。式は開きの行）
    pub fn content_line(&self) -> usize {
        match self.kind {
            BlockKind::Mermaid => (self.lines.start + 1).min(self.lines.end - 1),
            BlockKind::Math | BlockKind::Html => self.lines.start,
        }
    }

    /// `content_line` の行の中で、カーソルを置く位置（バイト。式は開きの `$$` の後ろ。Electron 版の `node.from + 2`。HTML ブロックは行頭）
    pub fn content_col(&self) -> usize {
        match self.kind {
            BlockKind::Mermaid | BlockKind::Html => 0,
            BlockKind::Math => 2,
        }
    }
}

/// 行頭が `$$` の行の種類（Electron 版 math.js の `blockMathLine`）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MathLine {
    /// `$$式$$` で行が終わる。`close` は、`$$` の後ろから数えた閉じの `$$` の位置
    Single { close: usize },
    /// 複数行の数式の始まり（閉じの `$$` は後の行）
    Open,
}

/// 行頭が `$$` の行の種類。`text` は字下げの後ろから。
/// 「`$$式$$` に続けて文」のように閉じの後ろに文字がある行と、式が空の `$$$$` は、行の数式にしない
/// （段落の文の中の `$$` として扱う。そうしないと、閉じの `$$` だけの行を探して文末まで数式に取り込んでしまう）
pub fn block_math_line(text: &str) -> Option<MathLine> {
    let rest = text.strip_prefix("$$")?;
    let Some(close) = rest.find("$$") else {
        return Some(MathLine::Open);
    };
    if rest[..close].trim().is_empty() || !rest[close + 2..].trim().is_empty() {
        return None;
    }
    Some(MathLine::Single { close })
}

/// 行の数式の閉じの行か（「`$$` の後ろが空白だけ」の行。行の途中の `$$` は閉じにしない）
fn is_math_close(text: &str) -> bool {
    text.find("$$")
        .is_some_and(|at| text[at + 2..].trim().is_empty())
}

/// 箇条書きの記号（`- `・`1. ` など）か、引用の `>` の並びの後ろの文字
fn after_container_mark(text: &str) -> &str {
    let t = text.trim_start();
    if t.starts_with('>') {
        return t.trim_start_matches([' ', '>']);
    }
    let digits = t.bytes().take_while(u8::is_ascii_digit).count();
    let marker = if digits > 0 { digits + 1 } else { 1 };
    t.get(marker..).map_or("", str::trim_start)
}

/// 行の数式を 1 つ見つける。`i` は `$$` で始まりうる行。戻り値: （次に見る行, 数式のブロック）。
/// 式でなければ `None`。
/// 閉じの `$$` が無いときは、本文の終わりまでが 1 つの式になる（Electron 版と同じ。途中でカーソルが触れれば記号に戻る）。
/// 字下げした式（引用・箇条書きの中のものを含む）は、画像にせず式のまま見せるのでブロックは `None` だが、
/// 閉じの行までは式の中として飛ばす（中の行を別のブロックと読まないため）
fn math_block_at(lines: &[DocLine], i: usize) -> Option<(usize, Option<RichBlock>)> {
    let line = &lines[i];
    // 箇条書き・引用の行で開いた式（「- $$」「> $$」）は、記号のまま見せる。閉じの行までは式の中として飛ばす
    // （閉じの行「  $$」を、別の式の開きと読まないため）
    if matches!(line.kind, LineKind::ListItem | LineKind::Quote) {
        let after = after_container_mark(&line.text);
        if !matches!(block_math_line(after)?, MathLine::Open) {
            return None;
        }
        let close = (i + 1..lines.len()).find(|&j| is_math_close(&lines[j].text))?;
        return Some((close + 1, None));
    }
    if line.kind != LineKind::Text || line.table.is_some() {
        return None;
    }
    // 4 つ以上の空白・タブの字下げは、コードブロック（式ではない）
    let indent = line.text.len() - line.text.trim_start_matches(' ').len();
    if indent > 3 {
        return None;
    }
    let rest = &line.text[indent..];
    let (end, tex) = match block_math_line(rest)? {
        MathLine::Single { close } => (i + 1, rest[2..2 + close].to_owned()),
        MathLine::Open => {
            let mut tex = rest[2..].to_owned();
            // 閉じが無ければ本文の終わりまで。ただし字下げした式（ブロックにしない）は、後ろの図・式を隠さないよう、
            // 開きの行だけにする
            let mut end = if indent == 0 { lines.len() } else { i + 1 };
            for (j, l) in lines.iter().enumerate().skip(i + 1) {
                let close = is_math_close(&l.text).then(|| l.text.find("$$")).flatten();
                tex.push('\n');
                tex.push_str(&l.text[..close.unwrap_or(l.text.len())]);
                if close.is_some() {
                    end = j + 1;
                    break;
                }
            }
            (end, tex)
        }
    };
    let block = (indent == 0).then(|| RichBlock {
        kind: BlockKind::Math,
        lines: i..end,
        text: tex.trim().to_owned(),
    });
    Some((end, block))
}

/// 画像に置き換えられるブロックの一覧（行の順）。
/// 閉じていない囲み・中身が空の囲みは対象にしない（途中まで書いた図が、以後の本文をすべて隠さないように）。
/// 行の数式は、閉じが無ければ本文の終わりまでを式にする（Electron 版の math.js と同じ）。
/// HTML ブロックは、図・式・コードの囲みと行が重なるものを除く
pub fn rich_blocks(lines: &[DocLine]) -> Vec<RichBlock> {
    let mut out = Vec::new();
    // 図・式・コードの囲みが使った行（ブロックにならない式・コードブロックも含む）
    let mut taken: Vec<Range<usize>> = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        if lines[i].kind != LineKind::Fence {
            match math_block_at(lines, i) {
                Some((end, block)) => {
                    taken.push(i..end);
                    out.extend(block);
                    i = end;
                }
                None => i += 1,
            }
            continue;
        }
        let open = i;
        let mut close = open + 1;
        while lines.get(close).is_some_and(|l| l.kind == LineKind::Code) {
            close += 1;
        }
        let closed = lines.get(close).is_some_and(|l| l.kind == LineKind::Fence);
        let end = if closed { close + 1 } else { close };
        taken.push(open..end.max(open + 1));
        if closed && fence_lang(&lines[open].text).eq_ignore_ascii_case("mermaid") {
            let text = code_block_text(lines, open + 1);
            if !text.trim().is_empty() {
                out.push(RichBlock {
                    kind: BlockKind::Mermaid,
                    lines: open..end,
                    text,
                });
            }
        }
        i = end.max(open + 1);
    }
    out.extend(html_blocks(lines).into_iter().filter(|h| {
        !taken
            .iter()
            .any(|t| t.start < h.lines.end && h.lines.start < t.end)
    }));
    out.sort_by_key(|b| b.lines.start);
    out
}

/// 開きタグと閉じタグがそろわなくてよい要素（閉じタグを書かない）
const VOID_TAGS: &[&str] = &[
    "area", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source", "track",
    "wbr",
];

/// 開きタグと閉じタグが、入れ子の順にそろっているか（Electron 版 htmlblock.js の `isBalancedHtml` と同じ規則）。
/// 途中に Markdown を挟む `<details>`（空行で区切られる）は、HTML として見せると中身が消えたように見えるので、そろっていないものとして記号のまま見せる
pub fn is_balanced_html(html: &str) -> bool {
    // 名前と境目は ASCII だけで読む（JS の `\w` `\b` と同じ）
    static COMMENT: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?s)<!--.*?-->").expect("固定の正規表現"));
    static TAG: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"<(/?)([a-zA-Z][0-9A-Za-z_-]*)(?-u:\b)[^>]*?(/?)>").expect("固定の正規表現")
    });
    let html = COMMENT.replace_all(html, "");
    let mut stack: Vec<String> = Vec::new();
    for m in TAG.captures_iter(&html) {
        let name = m[2].to_ascii_lowercase();
        if VOID_TAGS.contains(&name.as_str()) || !m[3].is_empty() {
            continue;
        }
        if m[1].is_empty() {
            stack.push(name);
        } else if stack.pop().as_deref() != Some(name.as_str()) {
            return false;
        }
    }
    stack.is_empty()
}

/// 文書の直下の HTML ブロック（CommonMark の HTML ブロック）のうち、行頭から始まり、タグがそろっているもの
/// （Electron 版 htmlblock.js の `build`）。引用・箇条書きの中のもの、字下げしたものは対象にしない。
/// 本文は行をつないで作り直し、pulldown-cmark の位置つきの解析で見つける
fn html_blocks(lines: &[DocLine]) -> Vec<RichBlock> {
    // `<` で始まる行が無ければ、HTML ブロックは無い（入力のたびに解析しないための足切り）
    if !lines.iter().any(|l| l.text.starts_with('<')) {
        return Vec::new();
    }
    let mut body = String::new();
    let mut starts = Vec::with_capacity(lines.len());
    for (i, l) in lines.iter().enumerate() {
        if i > 0 {
            body.push('\n');
        }
        starts.push(body.len());
        body.push_str(&l.text);
    }
    let mut out = Vec::new();
    // 入れ子の深さ（引用・箇条書きなどの中のブロックは、深さが 1 以上）
    let mut depth = 0usize;
    for (event, range) in pulldown_cmark::Parser::new(&body).into_offset_iter() {
        match event {
            Event::Start(tag) => {
                if tag == Tag::HtmlBlock && depth == 0 {
                    out.extend(html_block_in(lines, &body, &starts, range));
                }
                depth += 1;
            }
            Event::End(_) => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    out
}

/// 解析が見つけた HTML ブロック（`range` は `body` の中の位置、`starts` は各行の `body` の中の始まり）を、
/// 行頭から始まり、タグがそろっているときだけブロックにする
fn html_block_in(
    lines: &[DocLine],
    body: &str,
    starts: &[usize],
    range: Range<usize>,
) -> Option<RichBlock> {
    let line_of = |off: usize| starts.partition_point(|&s| s <= off) - 1;
    let first = line_of(range.start);
    let mut last_byte = range.end.saturating_sub(1).max(range.start);
    // 範囲は、末尾の改行を含むことがある
    if body.as_bytes()[last_byte] == b'\n' && last_byte > range.start {
        last_byte -= 1;
    }
    let last = line_of(last_byte);
    // 行頭から始まるものだけ（字下げした `  <div>` は、記号のまま見せる）
    let at_line_start = range.start == starts[first]
        && lines[first].text.starts_with('<')
        && !matches!(lines[first].kind, LineKind::Code | LineKind::Fence);
    if !at_line_start {
        return None;
    }
    let text = lines[first..=last]
        .iter()
        .map(|l| l.text.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    is_balanced_html(&text).then(|| RichBlock {
        kind: BlockKind::Html,
        lines: first..last + 1,
        text,
    })
}

/// 開きの囲みの行から、言語名（無ければ空）
fn fence_lang(line: &str) -> &str {
    jade_core::markdown::fence_info(line)
        .and_then(|r| r.split_whitespace().next())
        .unwrap_or("")
}

/// Setext の見出しの下線の行なら、見出しの深さ（`=` は 1、`-` は 2）。字下げは 3 つまで、後ろは空白だけを許す。
/// `-` 1 つだけの行は、箇条書きを打ち始めたところなので下線にしない（Electron 版はカーソルがその行にある間だけ除く。
/// こちらは行の組み立てがカーソルを知らないので、いつも除く。livepreview.js 299〜306 行）
pub(crate) fn setext_level(line: &str) -> Option<u8> {
    let body = line.trim_end();
    let t = body.trim_start_matches(' ');
    if body.len() - t.len() > 3 || t.is_empty() {
        return None;
    }
    if t.bytes().all(|b| b == b'=') {
        Some(1)
    } else if t.len() >= 2 && t.bytes().all(|b| b == b'-') {
        Some(2)
    } else {
        None
    }
}

/// `classify` が本文とした行が、Setext の見出しの文字になれる段落の行か。表の行（`|` を含む）と、
/// 下線の形の行（`===` など。前の段落の下線か、それ自体が段落でも、次の下線で見出しにしない）は除く。
/// 前後 1 行だけで決まるようにするため（打鍵の道 doc_splice が、編集した所の前後 1 行だけを組み直せる）
pub(crate) fn is_para(line: &str) -> bool {
    !line.contains('|') && setext_level(line).is_none()
}

/// コードブロックの外の行の種類
pub(crate) fn classify(line: &str) -> LineKind {
    let t = line.trim_start();
    if t.is_empty() {
        return LineKind::Blank;
    }
    let hashes = line.len() - line.trim_start_matches('#').len();
    if (1..=6).contains(&hashes) && line[hashes..].starts_with([' ', '\t']) {
        return LineKind::Heading(hashes as u8);
    }
    if t.starts_with('>') {
        return LineKind::Quote;
    }
    // 区切り線: 同じ記号（- * _）が 3 つ以上で、間の空白だけを許す
    let marks: String = t.chars().filter(|c| !c.is_whitespace()).collect();
    if marks.len() >= 3
        && let Some(first) = marks.chars().next()
        && matches!(first, '-' | '*' | '_')
        && marks.chars().all(|c| c == first)
    {
        return LineKind::Rule;
    }
    let bullet = t.starts_with("- ") || t.starts_with("* ") || t.starts_with("+ ");
    // 番号は「1. 」と「1) 」（CommonMark。editor/lists.rs の parse と同じ）
    let digits = t.bytes().take_while(u8::is_ascii_digit).count();
    let numbered = digits > 0 && (t[digits..].starts_with(". ") || t[digits..].starts_with(") "));
    if bullet || numbered {
        return LineKind::ListItem;
    }
    LineKind::Text
}

/// 行の中の文字の装飾を、重ならない区間にまとめる。
/// `styles` は (範囲, 装飾) の並び（重なってもよい）、`selected` は選択している範囲。
/// 戻り値は (範囲, その区間に掛かる装飾（`styles` の順）, 選択中か) で、何も付かない区間は含めない
pub fn merge_styles<T: Clone>(
    styles: &[(Range<usize>, T)],
    selected: &[Range<usize>],
) -> Vec<(Range<usize>, Vec<T>, bool)> {
    let mut cuts: Vec<usize> = styles
        .iter()
        .flat_map(|(r, _)| [r.start, r.end])
        .chain(selected.iter().flat_map(|r| [r.start, r.end]))
        .collect();
    cuts.sort_unstable();
    cuts.dedup();
    cuts.windows(2)
        .filter_map(|w| {
            let (a, b) = (w[0], w[1]);
            let covering: Vec<T> = styles
                .iter()
                .filter(|(r, _)| r.start <= a && b <= r.end)
                .map(|(_, t)| t.clone())
                .collect();
            let sel = selected.iter().any(|s| s.start <= a && b <= s.end);
            (!covering.is_empty() || sel).then_some((a..b, covering, sel))
        })
        .collect()
}

/// コードブロックの中身（`first` は中身の 1 行目）。コピーボタンで使う。
/// 開きの ``` の字下げ（リストの中のブロックなど）の分だけ、各行の頭の空白を除く（CommonMark と同じ）。
/// 引用の中のブロックは、開きの行と同じ段の数だけ、各行の頭の `>` と後ろの空白 1 つも除く（livepreview.js 171〜206 行）
pub fn code_block_text(lines: &[DocLine], first: usize) -> String {
    let open = first.checked_sub(1).and_then(|i| lines.get(i));
    let depth = open.map_or(0, |f| {
        let t = &f.text;
        t[..t.len() - t.trim_start_matches([' ', '\t', '>']).len()]
            .matches('>')
            .count()
    });
    // 開きの ``` の桁（タブは 4 桁ごとの位置まで進む）
    let indent = open.map_or(0, |f| {
        let t = strip_quote(&f.text, depth);
        lead_columns(t, usize::MAX).1
    });
    lines[first.min(lines.len())..]
        .iter()
        .take_while(|l| l.kind == LineKind::Code)
        .map(|l| {
            let t = strip_quote(&l.text, depth);
            &t[lead_columns(t, indent).0..]
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// 行の頭の空白・タブのうち、`limit` 桁を越えない所までの（バイト数, 桁）。
/// タブは 4 桁ごとの位置まで進む（livepreview.js 175〜194 行の column・strip）
fn lead_columns(t: &str, limit: usize) -> (usize, usize) {
    let mut w = 0;
    for (i, b) in t.bytes().enumerate() {
        let next = match b {
            b' ' => w + 1,
            b'\t' => w + 4 - w % 4,
            _ => return (i, w),
        };
        if next > limit {
            return (i, w);
        }
        w = next;
    }
    (t.len(), w)
}

/// 行の頭の引用の記号を `depth` 段まで除く（段ごとに、3 つまでの空白・`>`・後ろの空白 1 つ）
pub(crate) fn strip_quote(line: &str, depth: usize) -> &str {
    let mut s = line;
    for _ in 0..depth {
        let t = s.trim_start_matches(' ');
        let Some(rest) = t.strip_prefix('>').filter(|_| s.len() - t.len() <= 3) else {
            break;
        };
        s = rest.strip_prefix(' ').unwrap_or(rest);
    }
    s
}
/// 本文の中の範囲（バイト）のうち、この行の `text` に入る部分（`text` の中の位置）
pub fn clip_to_line(line: &DocLine, range: &Range<usize>) -> Option<Range<usize>> {
    let start = range.start.max(line.src);
    let end = range.end.min(line.src + line.text.len());
    (start < end).then(|| start - line.src..end - line.src)
}

/// 本文の位置（バイト）を含む行の番号
/// 本文の先頭の見出し（`# 題`）がタイトルと同じなら、その行の番号（Electron 版の `titleecho.js`）。
/// タイトルの大きな文字の直下に同じ文の大きな見出しが並ぶと二重に見えるので、この行は控えめに描く。
/// 先頭の空行は飛ばし、最初の文の行だけを見る（5 行まで）。末尾の飾りの `#` は除いて比べる
pub fn title_echo_line(lines: &[DocLine], title: &str) -> Option<usize> {
    let title = title.trim();
    if title.is_empty() {
        return None;
    }
    let (ix, line) = lines
        .iter()
        .enumerate()
        .take(5)
        .find(|(_, l)| l.kind != LineKind::Blank)?;
    if line.kind != LineKind::Heading(1) {
        return None;
    }
    // 見出しの `#` を除いた文字（編集欄は `#` を含めて並べるので、どちらでも同じになるようにする）
    let text = line.text.trim_start_matches('#').trim();
    let without_tail = text.trim_end_matches('#');
    let text = if without_tail.len() < text.len() && without_tail.ends_with(char::is_whitespace) {
        without_tail.trim_end()
    } else {
        text
    };
    (text == title).then_some(ix)
}

/// アウトラインに出す見出しの文字（Electron 版の infopanel.js 30〜31 行）。行頭の `#` と、末尾の飾りの `#` を除き、
/// `*`・`_`・`` ` ``・`[[`・`]]` を消す。`line` は見出しの行の文字（`#` を含む）
pub fn outline_text(line: &str) -> String {
    let rest = line.trim_start_matches('#').trim_start();
    // /(.+?)\s*#*\s*$/: 1 文字以上を残し、その後ろが空白と # だけになる一番短い所で切る
    let tail_only = |s: &str| s.trim().trim_start_matches('#').trim().is_empty();
    let end = rest
        .char_indices()
        .skip(1)
        .map(|(i, _)| i)
        .chain(std::iter::once(rest.len()))
        .find(|&i| tail_only(&rest[i..]))
        .unwrap_or(rest.len());
    rest[..end]
        .replace("[[", "")
        .replace("]]", "")
        .replace(['*', '_', '`'], "")
}

#[cfg(test)]
pub fn line_at(lines: &[DocLine], offset: usize) -> usize {
    lines
        .partition_point(|l| l.start <= offset)
        .saturating_sub(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(body: &str) -> Vec<LineKind> {
        layout(body).into_iter().map(|l| l.kind).collect()
    }

    /// 「1) 項目」も番号付きの箇条書き（CommonMark。Enter で続ける editor/lists.rs の parse も ) を受ける）
    #[test]
    fn paren_numbered_list_items() {
        use LineKind::*;
        assert_eq!(
            kinds("1) 項目\n  12) 下\n1)なし\na) 字"),
            [ListItem, ListItem, Text, Text]
        );
    }

    #[test]
    fn outline_text_drops_marks() {
        // 期待値は Electron 版の正規表現（infopanel.js 30〜31 行）を Node で動かした結果
        assert_eq!(outline_text("## **重要** な [[手順]] ##"), "重要 な 手順");
        assert_eq!(outline_text("## C#"), "C");
        assert_eq!(outline_text("# a_b `code`"), "ab code");
        assert_eq!(outline_text("### 見出し ###  "), "見出し");
        assert_eq!(outline_text("## ##"), "#");
    }

    #[test]
    fn line_kinds() {
        use LineKind::*;
        assert_eq!(
            kinds("---\n* * *\n___\n--\n- a"),
            [Rule, Rule, Rule, Text, ListItem]
        );
        assert_eq!(
            kinds("# 見出し\n\n本文\n- 箇条\n1. 番号\n> 引用\n#タグだけ\n####### 7つ"),
            [
                Heading(1),
                Blank,
                Text,
                ListItem,
                ListItem,
                Quote,
                Text,
                Text
            ]
        );
    }

    /// Setext の見出し（段落の次の行の === と ---）。Electron 版の livepreview.js 311 行は h1・h2 にし、下線の行は残す
    #[test]
    fn setext_の見出し() {
        use LineKind::*;
        assert_eq!(kinds("議事録\n==="), [Heading(1), Text]);
        assert_eq!(kinds("手順\n---"), [Heading(2), Text]);
        assert_eq!(kinds("手順\n  --  "), [Heading(2), Text]);
        assert_eq!(kinds("手順\n="), [Heading(1), Text]);
        // 見出しの文字は # が無いので、そのまま
        assert_eq!(layout("手順\n---")[0].text, "手順");
        // 段落の後ろでなければ、区切り線のまま
        assert_eq!(kinds("\n---"), [Blank, Rule]);
        assert_eq!(kinds("- a\n---"), [ListItem, Rule]);
        assert_eq!(kinds("# 見出し\n---"), [Heading(1), Rule]);
        assert_eq!(kinds("> 引用\n---"), [Quote, Rule]);
        assert_eq!(kinds("```\nx\n```\n---"), [Fence, Code, Fence, Rule]);
        // 表の行の後ろも見出しにしない（表が切れるため）
        assert_eq!(kinds("| a |\n---"), [Text, Rule]);
        // 間に空白のある線・* と _ の線は区切り線
        assert_eq!(kinds("手順\n- - -"), [Text, Rule]);
        assert_eq!(kinds("手順\n***"), [Text, Rule]);
        // - を 1 つだけ打った途中は、箇条書きを打ち始めたところなので見出しにしない（livepreview.js 299〜306 行）
        assert_eq!(kinds("手順\n-"), [Text, Text]);
        assert_eq!(kinds("手順\n- "), [Text, ListItem]);
        // 下線の行は、次の下線の見出しの文字にならない
        assert_eq!(kinds("a\n===\n==="), [Heading(1), Text, Text]);
        assert_eq!(kinds("a\n---\n---"), [Heading(2), Text, Rule]);
    }

    /// 行頭に | の無い表も表にする。箇条書き・引用の中の | は表にしない（前と同じ）
    #[test]
    fn 行頭に縦線の無い表() {
        let tables =
            |body: &str| -> Vec<bool> { layout(body).iter().map(|l| l.table.is_some()).collect() };
        assert_eq!(
            tables("名前 | 値\n--- | ---\nhost | db01\n\n後"),
            [true, true, true, false, false]
        );
        assert_eq!(tables("- a | b\n--- | ---"), [false, false]);
        assert_eq!(tables("> a | b\n> --- | ---"), [false, false]);
    }

    #[test]
    fn code_block_lines() {
        use LineKind::*;
        assert_eq!(
            kinds("a\n```sql\nselect 1;\n# not heading\n```\nb"),
            [Text, Fence, Code, Code, Fence, Text]
        );
        // 閉じていないコードブロックは末尾までコード
        assert_eq!(kinds("```\nx\ny"), [Fence, Code, Code]);
        // 空のコードブロック
        assert_eq!(kinds("```\n```\nz"), [Fence, Fence, Text]);
    }

    #[test]
    fn heading_text_and_spans_are_shifted() {
        let lines = layout("## 手順 [[準備#a]] #infra");
        let l = &lines[0];
        assert_eq!(l.text, "手順 [[準備#a]] #infra");
        assert_eq!(&l.text[l.spans[0].range.clone()], "[[準備#a]]");
        assert!(
            matches!(&l.spans[0].kind, SpanKind::Wiki(w) if w.target == "準備" && w.heading == "a")
        );
        assert_eq!(&l.text[l.spans[1].range.clone()], "#infra");
        assert_eq!(l.spans[1].kind, SpanKind::Tag("infra".into()));
    }

    #[test]
    fn mermaid_の囲みを見つける() {
        let lines = layout(
            "前\n```mermaid\nflowchart LR\n  A --> B\n```\n後\n```Mermaid title\ngraph TD\n```",
        );
        let blocks = rich_blocks(&lines);
        assert_eq!(blocks.len(), 2);
        assert_eq!(blocks[0].kind, BlockKind::Mermaid);
        assert_eq!(blocks[0].lines, 1..5);
        assert_eq!(blocks[0].text, "flowchart LR\n  A --> B");
        assert_eq!(blocks[0].content_line(), 2);
        // 言語名の大文字・小文字は区別しない
        assert_eq!(blocks[1].lines, 6..9);
        assert_eq!(blocks[1].text, "graph TD");
    }

    #[test]
    fn mermaid_以外_閉じていない_空の囲みは対象にしない() {
        assert!(rich_blocks(&layout("```sql\nselect 1\n```\n```\nx\n```")).is_empty());
        // 閉じていない囲みは、以後を隠さないよう対象外
        assert!(rich_blocks(&layout("```mermaid\ngraph TD\n  A --> B")).is_empty());
        assert!(rich_blocks(&layout("```mermaid\n```")).is_empty());
        assert!(rich_blocks(&layout("```mermaid\n  \n```")).is_empty());
        // 別の囲みの中身にある ```mermaid は、囲みではない
        assert!(rich_blocks(&layout("````\n```mermaid\nx\n```\n````")).is_empty());
    }

    #[test]
    fn 字下げした囲みも見つけ_字下げを除いた中身を返す() {
        let lines = layout("- 手順\n  ```mermaid\n  graph TD\n    A --> B\n  ```");
        let blocks = rich_blocks(&lines);
        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0].text, "graph TD\n  A --> B");
    }

    fn math(body: &str) -> Vec<RichBlock> {
        rich_blocks(&layout_with(body, false))
            .into_iter()
            .filter(|b| b.kind == BlockKind::Math)
            .collect()
    }

    #[test]
    fn 行の数式は_で囲んだ行から閉じの行まで() {
        // tests.js「$$ の行で囲んだ式を、独立した行で描く」
        let b = math("前の段落\n\n$$\n\\frac{a}{b}\n$$\n\n後の段落");
        assert_eq!(b.len(), 1);
        assert_eq!(b[0].lines, 2..5);
        assert_eq!(b[0].text, "\\frac{a}{b}");
        // クリックでは、開きの $$ の後ろに置く
        assert_eq!((b[0].content_line(), b[0].content_col()), (2, 2));
        // 段落の直後の行の $$ からも式にする
        let b = math("段落\n$$\nx\n$$");
        assert_eq!(b[0].lines, 1..4);
        // 開きの行に式が続いてもよい。閉じの行の $$ の前の式も取る
        let b = math("$$ a +\nb\nc $$");
        assert_eq!(b[0].text, "a +\nb\nc");
        // 閉じの後ろが空白だけなら閉じ
        assert_eq!(math("$$\nx\n$$  ")[0].lines, 0..3);
    }

    #[test]
    fn 行の数式は_1_行の式も式にする() {
        // tests.js「1 行の $$式$$ も行の数式にする」
        let b = math("$$E = mc^2$$");
        assert_eq!(b[0].lines, 0..1);
        assert_eq!(b[0].text, "E = mc^2");
        assert_eq!(math("$$ x $$  ")[0].text, "x");
        // 続く行は別
        let b = math("$$a$$\n$$b$$");
        assert_eq!(
            b.iter().map(|b| b.text.as_str()).collect::<Vec<_>>(),
            ["a", "b"]
        );
    }

    #[test]
    fn 閉じの後ろに文字がある行と空の式は行の数式にしない() {
        // tests.js「行頭の $$式$$ の後ろに文が続く行は行の数式にせず、後ろの本文を取り込まない」
        assert!(math("$$x^2$$ はこう書く\n\n後ろの段落\n\n# 見出し").is_empty());
        assert!(math("$$$$").is_empty());
        assert!(math("$$  $$").is_empty());
        assert_eq!(block_math_line("$$x$$ y"), None);
        assert_eq!(
            block_math_line("$$x$$"),
            Some(MathLine::Single { close: 1 })
        );
        assert_eq!(block_math_line("$$"), Some(MathLine::Open));
        assert_eq!(block_math_line(" $$x$$"), None);
        // 行頭が $$ でなければ式ではない
        assert!(math("前 $$x$$").is_empty());
    }

    #[test]
    fn 閉じの無い数式は本文の終わりまでを式にする() {
        // Electron 版と同じ（カーソルが触れれば、記号に戻る）
        let b = math("前\n$$\na\nb");
        assert_eq!(b[0].lines, 1..4);
        assert_eq!(b[0].text, "a\nb");
        // 閉じ（行の途中の $$ ではない）が先にある行まで
        let b = math("$$\na $$ b\nc\n$$\nd");
        assert_eq!(b[0].lines, 0..4);
    }

    #[test]
    fn 空の式も_ブロックにする() {
        let b = math("$$\n$$");
        assert_eq!(b.len(), 1);
        assert_eq!(b[0].text, "");
    }

    #[test]
    fn 引用_箇条書き_字下げ_コードの中の数式は対象にしない() {
        // 引用・箇条書きの中は、記号のまま見せる（math.js の build は、行頭から始まらない式を置き換えない）
        assert!(math("> $$\n> x\n> $$").is_empty());
        assert!(math("- $$x$$").is_empty());
        assert!(math("- 項目\n  $$\n  x\n  $$").is_empty());
        assert!(math(" $$\n x\n $$").is_empty());
        // コードブロックの中
        assert!(math("```\n$$\nx\n$$\n```").is_empty());
        assert!(math("    $$\n    x\n    $$").is_empty());
        // 字下げした式の中の行は、別のブロックにならない（外のものは取る）
        let b = math(" $$\n$$y$$\n $$\n$$z$$");
        assert_eq!(b.len(), 1);
        assert_eq!(b[0].text, "z");
    }

    /// 箇条書き・引用の行で開いた式の閉じの行を、別の式の開きと読まない。後ろの図・式を残す（レビュー 3 の細かい 8）
    #[test]
    fn 箇条書きで開いた式の後ろの図と式も見つける() {
        let body = "- $$\n  a\n  $$\n\n```mermaid\ngraph TD\n```";
        let kinds: Vec<BlockKind> = rich_blocks(&layout(body)).iter().map(|b| b.kind).collect();
        assert_eq!(kinds, [BlockKind::Mermaid]);
        let b = math("- $$\n  a\n  $$\n\n$$\nx\n$$");
        assert_eq!(b.len(), 1);
        assert_eq!(b[0].text, "x");
        assert_eq!(b[0].lines, 4..7);
        let b = math("> $$\n> a\n> $$\n\n$$\nx\n$$");
        assert_eq!(b.len(), 1);
        assert_eq!(b[0].text, "x");
    }

    #[test]
    fn 数式と_mermaid_は並べて見つける() {
        let b = rich_blocks(&layout_with(
            "$$a$$\n```mermaid\ngraph TD\n```\n$$\nb\n$$",
            false,
        ));
        let kinds: Vec<_> = b.iter().map(|b| (b.kind, b.lines.clone())).collect();
        assert_eq!(
            kinds,
            [
                (BlockKind::Math, 0..1),
                (BlockKind::Mermaid, 1..4),
                (BlockKind::Math, 4..7)
            ]
        );
    }

    fn html(body: &str) -> Vec<RichBlock> {
        rich_blocks(&layout_with(body, false))
            .into_iter()
            .filter(|b| b.kind == BlockKind::Html)
            .collect()
    }

    #[test]
    fn タグがそろっているか() {
        // tests.js「HTML ブロック: タグがそろっていないもの（途中に Markdown を挟む）は記号のまま」
        assert!(!is_balanced_html("<details><summary>a</summary>"));
        assert!(is_balanced_html(r#"<div><br><img src="a"><p>x</p></div>"#));
        assert!(is_balanced_html("<div><!-- </div> --></div>"));
        // 順が入れ子でない・閉じだけ・自己閉じ
        assert!(!is_balanced_html("<b><i></b></i>"));
        assert!(!is_balanced_html("</div>"));
        assert!(is_balanced_html("<div/>"));
        assert!(is_balanced_html("<hr><br/><DIV>x</div>"));
        assert!(is_balanced_html("<a href=\"x/\">y</a>"));
        assert!(is_balanced_html("タグの無い文字"));
    }

    #[test]
    fn html_ブロックは_行頭から始まり_タグがそろったものだけ() {
        // tests.js「HTML ブロック: カーソルが外なら HTML で見せる」
        let b =
            html("前の段落\n\n<details><summary>見出し</summary>\n<p>中身</p>\n</details>\n\n後");
        assert_eq!(b.len(), 1);
        assert_eq!(b[0].lines, 2..5);
        assert_eq!(
            b[0].text,
            "<details><summary>見出し</summary>\n<p>中身</p>\n</details>"
        );
        // クリックでは、ブロックの先頭にカーソルを置く
        assert_eq!((b[0].content_line(), b[0].content_col()), (2, 0));
        // 1 行だけのもの・文書の最初と最後
        assert_eq!(html("<div>x</div>")[0].lines, 0..1);
        assert_eq!(
            html("a\n\n<table><tr><td>1</td></tr></table>")[0].lines,
            2..3
        );
        // 空行までが 1 つのブロック（次の段落は含まない）
        let b = html("<div>\n<b>x</b>\n</div>\n\n本文");
        assert_eq!(b[0].lines, 0..3);
        // 続くものは別のブロック
        let b = html("<div>a</div>\n\n<p>b</p>");
        assert_eq!(
            b.iter().map(|b| b.lines.clone()).collect::<Vec<_>>(),
            [0..1, 2..3]
        );
    }

    #[test]
    fn タグがそろっていない_html_は対象にしない() {
        // 途中に Markdown を挟む <details> は、開きと閉じが別のブロックになる
        assert!(html("<details>\n\n**本文**\n\n</details>").is_empty());
        assert!(html("<details><summary>a</summary>").is_empty());
    }

    #[test]
    fn 引用_箇条書き_字下げ_コードの中の_html_は対象にしない() {
        assert!(html("> <div>x</div>").is_empty());
        assert!(html("- <div>x</div>").is_empty());
        assert!(html("- 項目\n\n  <div>x</div>").is_empty());
        assert!(html("1. <div>x</div>").is_empty());
        // 字下げした HTML は、行頭から始まらない
        assert!(html("  <div>x</div>").is_empty());
        assert!(html("    <div>x</div>").is_empty());
        // コードブロックの中
        assert!(html("```html\n<div>x</div>\n```").is_empty());
        assert!(html("~~~\n<div>x</div>\n~~~").is_empty());
        // 段落の途中の <b> は HTML ブロックではない（インラインの HTML）
        assert!(html("文 <b>x</b> 文").is_empty());
        assert!(html("段落\n<b>x</b>").is_empty());
    }

    #[test]
    fn html_ブロックは図や式の中の行を取らない() {
        // $$ の式の中・mermaid の中に書いた HTML は、別のブロックにしない
        assert!(html("$$\n<div>x</div>\n$$").is_empty());
        assert!(html("```mermaid\ngraph TD\n```\n").is_empty());
        let b = rich_blocks(&layout_with(
            "<div>x</div>\n\n```mermaid\ngraph TD\n  A --> B\n```\n\n<p>y</p>",
            false,
        ));
        let kinds: Vec<_> = b.iter().map(|b| (b.kind, b.lines.clone())).collect();
        assert_eq!(
            kinds,
            [
                (BlockKind::Html, 0..1),
                (BlockKind::Mermaid, 2..6),
                (BlockKind::Html, 7..8)
            ]
        );
        // 空行なしで図の囲みが続くと、CommonMark では囲みも HTML ブロックに入る。重なるので、HTML は対象にしない
        let b = rich_blocks(&layout_with(
            "<div>\n```mermaid\ngraph TD\n```\n</div>",
            false,
        ));
        assert!(b.iter().all(|b| b.kind != BlockKind::Html));
    }

    #[test]
    fn html_ブロックの見つけ方は_どんな並びでも落ちず_行の範囲に収まる() {
        // 記号の並びを総当たりにして、パニックと範囲の誤りが無いことを確かめる
        const TOKENS: &[&str] = &[
            "<div>",
            "</div>",
            "
",
            "

",
            "
",
            "- ",
            "> ",
            "```",
            "<!--",
            "-->",
            "<br>",
            "x",
            "  ",
            "$$",
            "<details>",
            "</details>",
        ];
        let mut count = 0;
        // 長さ 4 までのすべての並び
        let mut seqs: Vec<Vec<usize>> = vec![vec![]];
        for _ in 0..4 {
            let mut next = Vec::new();
            for q in &seqs {
                for t in 0..TOKENS.len() {
                    let mut q2 = q.clone();
                    q2.push(t);
                    next.push(q2);
                }
            }
            for q in &next {
                let body: String = q.iter().map(|&t| TOKENS[t]).collect();
                let lines = layout_with(&body, false);
                for b in rich_blocks(&lines) {
                    assert!(
                        b.lines.start < b.lines.end && b.lines.end <= lines.len(),
                        "{body:?}"
                    );
                    count += 1;
                }
            }
            seqs = next;
        }
        assert!(count > 0);
    }

    #[test]
    fn html_ブロックは文書の最後と_crlf_でも見つける() {
        let b = html("<div>x</div>");
        assert_eq!(
            (b[0].lines.clone(), b[0].text.as_str()),
            (0..1, "<div>x</div>")
        );
        let b = html(
            "a

<div>x</div>

b",
        );
        assert_eq!(b[0].lines, 2..3);
        assert!(html("").is_empty());
        assert!(html("<").is_empty());
    }

    #[test]
    fn html_のコメントのブロックも見つける() {
        // 閉じを含むコメントは、1 つのブロック（描くと空の箱になる）
        let b = html("<!--\n説明\n-->\n\n本文");
        assert_eq!(b[0].lines, 0..3);
    }
    /// 引用の中のブロックは、各行の頭の引用の記号を除いてコピーし、図にも渡す（livepreview.js 171〜206 行の codeBlockText）
    #[test]
    fn quoted_code_block_text_has_no_quote_marks() {
        let lines = layout("> ```js\n> console.log(1)\n>   x\n>\n> ```");
        assert_eq!(code_block_text(&lines, 1), "console.log(1)\n  x\n");
        let lines = layout("> > ```\n> > a\n> > ```");
        assert_eq!(code_block_text(&lines, 1), "a");
        let lines = layout("> ```mermaid\n> graph TD\n> ```");
        let blocks = rich_blocks(&lines);
        assert_eq!(blocks[0].text, "graph TD");
    }

    #[test]
    fn code_block_text_for_copy() {
        let lines = layout("前\n  ```sql\n  select 1\n    from t\n  ```\n後");
        assert_eq!(code_block_text(&lines, 2), "select 1\n  from t");
        // 閉じていないブロックは末尾まで
        let lines = layout("```\na\nb");
        assert_eq!(code_block_text(&lines, 1), "a\nb");
        // タブは 4 桁ごとの位置まで進むとみて、開きの ``` の桁まで除く（livepreview.js 171〜206 行）
        let lines = layout("- a\n    ```\n\tx\n      y\n    ```");
        assert_eq!(code_block_text(&lines, 2), "x\n  y");
        // 開きの桁を越えるタブは残す
        let lines = layout("  ```\n\tx\n  ```");
        assert_eq!(code_block_text(&lines, 1), "\tx");
    }
    #[test]
    fn bare_paths_are_clickable_spans() {
        let lines =
            layout("置き場 D:\\共有\\a.xlsx と `C:\\code\\x` と [資料](<file:///D:/b.docx>)");
        let urls: Vec<&str> = lines[0]
            .spans
            .iter()
            .filter_map(|s| match &s.kind {
                SpanKind::Url(u) => Some(u.as_str()),
                _ => None,
            })
            .collect();
        // コードの中のパスは対象外。リンクは書いた行き先のまま
        assert_eq!(urls, vec!["D:\\共有\\a.xlsx", "file:///D:/b.docx"]);
    }

    #[test]
    fn urls_are_clickable_spans() {
        let lines = layout("見る: [手順](https://x.example/a) **大事**");
        let l = &lines[0];
        assert!(
            l.spans
                .iter()
                .any(|s| s.kind == SpanKind::Url("https://x.example/a".into())
                    && &l.text[s.range.clone()] == "手順")
        );
        assert!(
            l.inline
                .iter()
                .any(|(r, s)| *s == Inline::Bold && &l.text[r.clone()] == "大事")
        );
        // コードの中は書式を付けない
        assert!(layout("```\n**a**\n```")[1].inline.is_empty());
    }

    #[test]
    fn spans_are_per_line_and_skip_code() {
        let lines = layout("x [[a]]\n`[[b]]` #t\n```\n[[c]] #u\n```\ny [[d]] [[e]]");
        let texts: Vec<Vec<&str>> = lines
            .iter()
            .map(|l| l.spans.iter().map(|s| &l.text[s.range.clone()]).collect())
            .collect();
        assert_eq!(
            texts,
            vec![
                vec!["[[a]]"],
                vec!["#t"],
                vec![],
                vec![],
                vec![],
                vec!["[[d]]", "[[e]]"]
            ]
        );
    }

    #[test]
    fn merged_styles_do_not_overlap() {
        // [[a #b]] のようにタグがリンクの中にあっても、区間は重ならない
        let styles = [(0..8, 'L'), (4..6, 'T')];
        let selected = [Range { start: 5, end: 10 }];
        let m = merge_styles(&styles, &selected);
        assert_eq!(
            m,
            vec![
                (0..4, vec!['L'], false),
                (4..5, vec!['L', 'T'], false),
                (5..6, vec!['L', 'T'], true),
                (6..8, vec!['L'], true),
                (8..10, vec![], true),
            ]
        );
        assert!(merge_styles::<char>(&[], &[]).is_empty());
    }

    #[test]
    fn selection_is_clipped_per_line() {
        let lines = layout("## 見出し\nabc\n\nxyz");
        // 見出しの `## ` は表示していないので、本文の位置は 3 つずれる
        assert_eq!(lines[0].src, 3);
        // 「出」から次の行の「ab」まで
        let body_range = "## 見".len().."## 見出し\nab".len();
        assert_eq!(
            clip_to_line(&lines[0], &body_range),
            Some("見".len()..lines[0].text.len())
        );
        assert_eq!(clip_to_line(&lines[1], &body_range), Some(0..2));
        assert_eq!(clip_to_line(&lines[2], &body_range), None);
        assert_eq!(clip_to_line(&lines[3], &body_range), None);
    }

    #[test]
    fn line_lookup() {
        let lines = layout("ab\ncd\n\nef");
        assert_eq!(line_at(&lines, 0), 0);
        assert_eq!(line_at(&lines, 3), 1);
        assert_eq!(line_at(&lines, 6), 2);
        assert_eq!(line_at(&lines, 7), 3);
        assert_eq!(line_at(&lines, 100), 3);
    }

    #[test]
    fn タイトルと同じ先頭の見出し() {
        let echo = |body: &str, title: &str| {
            // 編集欄（`#` を含める）と表示（`#` を除く）のどちらの並べ方でも同じ答えになる
            let raw = title_echo_line(&layout_with(body, false), title);
            assert_eq!(raw, title_echo_line(&layout_with(body, true), title));
            raw
        };
        assert_eq!(echo("# 議事録\n本文", "議事録"), Some(0));
        // 先頭の空行は飛ばす
        assert_eq!(echo("\n\n# 議事録", "議事録"), Some(2));
        // 末尾の飾りの # は除く
        assert_eq!(echo("# 議事録 ##", "議事録"), Some(0));
        // 違う題・見出し 2・先頭が文の行は対象外
        assert_eq!(echo("# 日報", "議事録"), None);
        assert_eq!(echo("## 議事録", "議事録"), None);
        assert_eq!(echo("前書き\n# 議事録", "議事録"), None);
        // 題の一部が # で終わるもの（C#）はそのまま比べる
        assert_eq!(echo("# C#", "C#"), Some(0));
        assert_eq!(echo("# 議事録", ""), None);
    }
}
