//! メモの出力（HTML・PDF・印刷）の HTML を組み立てる（GPUI にも WebView2 にも依存しない）。
//! 出典は Electron 版の `renderer/exporthtml.js`。Markdown の変換は pulldown-cmark（GFM の表・取り消し線・チェックリスト・脚注）。
//!
//! 作り方は 2 段。WebView2 が要る図と式は、先に「預ける」。
//! 1. `prepare`: 本文から、図（```mermaid）・行の数式（`$$…$$`）・文中の数式（`$…$`）・画像・`[[リンク]]` を見つけて、
//!    印（私用領域の文字で囲んだ番号）に置き換え、Markdown → HTML にする。図と式は `Plan::pieces` で WebView2 に頼む部品になる。
//!    画像はここでファイルを読み、data: URL にして埋め込む（1 つのファイルで持ち運べる）
//! 2. `Plan::finish`: 頼んだ結果（図の SVG・式の MathML）を印の場所に戻し、無害化して、1 枚の HTML にする
//!
//! 本文に書かれた HTML は無害化する（`<script>` などは出さない）。印にしておいたものは無害化の対象にしない
//! （アプリが作った図・式・画像を崩さないため。Electron 版と同じ）。

use std::ops::Range;
use std::path::Path;
use std::sync::LazyLock;

use jade_core::markdown::{code_blocks, mask_code};
use pulldown_cmark::{
    Event, LinkType, Options as MdOptions, Parser, Tag, TagEnd, TextMergeStream, html,
};
use regex::Regex;

use crate::callout::CalloutKind;
use crate::i18n::{tf, tr};
use crate::image::{ImageRef, ImageTarget};
use crate::webview::Piece;
use crate::webview::sanitize::{image_mime, local_image, sanitize_output};

/// 出力の種類
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// 1 つの HTML ファイル（画像・図・式を埋め込む）
    Html,
    /// PDF ファイル
    Pdf,
    /// 印刷（OS の印刷の画面）
    Print,
}

/// 出力の指定
pub struct Options<'a> {
    pub title: &'a str,
    /// 秘密の値（`パスワード: 値`）を ●●●●●● にする
    pub mask_secrets: bool,
    /// 紙に出す（PDF・印刷）。閉じておくコールアウトも開いて出し、外のものを読み込まないようにする
    pub for_paper: bool,
    /// 画像を探すメモのフォルダと、開いているフォルダ（ルート）。無ければ画像は「見つかりません」になる
    pub image_dirs: Option<(&'a Path, Option<&'a Path>)>,
}

/// 印の場所に戻すもの
enum Hold {
    /// そのまま入れる HTML（画像・`[[リンク]]`）
    Raw(String),
    /// 図。`piece` は `Plan::pieces` の番号。失敗したときに出す中身を持つ
    Mermaid { piece: usize, code: String },
    /// 式。失敗したときは式の文字を出す
    Math {
        piece: usize,
        tex: String,
        display: bool,
    },
}

/// 本文を HTML にしたもの。図と式を入れる前の形
pub struct Plan {
    title: String,
    html: String,
    holds: Vec<Hold>,
    pieces: Vec<Piece>,
    for_paper: bool,
}

/// 印は、私用領域の文字で番号を挟んだもの（本文に現れない文字なので、Markdown にも無害化にも壊されない）
fn token(n: usize) -> String {
    format!("\u{E000}{n}\u{E001}")
}

struct Builder {
    holds: Vec<Hold>,
    pieces: Vec<Piece>,
}

impl Builder {
    fn hold(&mut self, h: Hold) -> String {
        self.holds.push(h);
        token(self.holds.len() - 1)
    }

    fn mermaid(&mut self, code: &str) -> String {
        self.pieces.push(Piece::Mermaid(code.to_owned()));
        let piece = self.pieces.len() - 1;
        self.hold(Hold::Mermaid {
            piece,
            code: code.to_owned(),
        })
    }

    fn math(&mut self, tex: &str, display: bool) -> String {
        self.pieces.push(Piece::Math {
            tex: tex.to_owned(),
            display,
        });
        let piece = self.pieces.len() - 1;
        self.hold(Hold::Math {
            piece,
            tex: tex.to_owned(),
            display,
        })
    }
}

/// HTML の文字として安全にする
fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// 出力で秘密の値の代わりに出す文字（Electron 版の出力の `maskSecrets` と同じ 4 つ）
const MASK: &str = "●●●●";

/// 値を囲む強調の記号（`abc`・**abc**）を除いた範囲（Electron 版 `secrets.js` の `trimMarks`）
fn trim_marks(line: &str, r: Range<usize>) -> Range<usize> {
    let s = &line[r.clone()];
    let lead = s.len() - s.trim_start_matches(['`', '*', '_']).len();
    // 頭の記号の並びのうち、末尾にも同じ並びがある最も長いもの（記号はどれも 1 バイト）
    let both = (1..=lead)
        .rev()
        .find(|&l| s.len() >= 2 * l && s.ends_with(&s[..l]));
    match both {
        Some(l) if s.len() > 2 * l => r.start + l..r.end - l,
        _ => r,
    }
}

/// 伏せ字にする値（パスワード等）があるか（出力の前に、伏せるかを聞くのに使う。Electron 版の secretRanges(text).length）
pub fn has_secrets(body: &str) -> bool {
    masked(body) != body
}

/// 秘密の値を ●●●● にした本文
pub fn masked(body: &str) -> String {
    let reps = secret_ranges(body)
        .into_iter()
        .map(|r| (r, MASK.to_owned()))
        .collect();
    replace_ranges(body, reps)
}

/// 秘密の値の範囲（Electron 版 `secretRanges` と同じ規則。「項目: 値」の行と、表の値のセル。コードの中は対象にしない）
fn secret_ranges(body: &str) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    // コードと見て外すのは、code_blocks と、行の頭の囲みを数えるだけの見方（Electron 版と同じ）の両方がコードと言う行だけ。
    // どちらも箇条書きの中の囲みの終わりを読み違えることがあり、片方だけで外すと、後ろの値を全部伏せ残す
    let blocks = jade_core::markdown::code_blocks(body);
    let mut blocks = blocks.iter().map(|b| &b.range).peekable();
    let mut in_fence = false;
    // 表の見出し行のセル（表の外では None）
    let mut header: Option<Vec<&str>> = None;
    let mut next = 0;
    for line in body.split('\n') {
        let at = next;
        next += line.len() + 1;
        let t = line.trim_start();
        while blocks.next_if(|r| r.end < at).is_some() {}
        let in_block = blocks.peek().is_some_and(|r| r.start <= at);
        let fence = t.starts_with("```") || t.starts_with("~~~");
        in_fence ^= fence;
        if in_block && (in_fence || fence) {
            continue;
        }
        if line.starts_with('■') || HEADING.is_match(line) {
            header = None; // 見出しの行は対象にしない
            continue;
        }
        if t.starts_with('|') {
            let cells = crate::table::split_cells(line);
            let texts: Vec<&str> = cells.iter().map(|r| &line[r.clone()]).collect();
            let Some(head) = &header else {
                header = Some(texts);
                continue;
            };
            let separator = texts
                .iter()
                .all(|c| c.is_empty() || SEPARATOR_CELL.is_match(c));
            if separator {
                continue;
            }
            let secret = crate::secrets::secret_cells(head, &texts);
            out.extend(
                cells
                    .into_iter()
                    .zip(secret)
                    .filter(|(_, s)| *s)
                    .map(|(r, _)| trim_marks(line, r))
                    .map(|r| at + r.start..at + r.end),
            );
            continue;
        }
        header = None;
        out.extend(crate::secrets::secret_value(line).map(|r| at + r.start..at + r.end));
    }
    out
}

static HEADING: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^#{1,6}\s").expect("固定の正規表現"));
static SEPARATOR_CELL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^:?-+:?$").expect("固定の正規表現"));

/// 範囲を置き換える。範囲は重ならず、本文の順に並べる
fn replace_ranges(text: &str, mut reps: Vec<(Range<usize>, String)>) -> String {
    reps.sort_by_key(|(r, _)| r.start);
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for (r, with) in reps {
        if r.start < at {
            continue; // 重なったものは、先に見つけた方だけ
        }
        out.push_str(&text[at..r.start]);
        out.push_str(&with);
        at = r.end;
    }
    out.push_str(&text[at..]);
    out
}

/// 行の数式（`$$式$$` の 1 行、または `$$` で始まって `$$` で終わる複数行）の範囲と式。
/// 見分け方は編集欄と同じ（`doc::block_math_line`）。閉じが無いものは数式にしない（Electron 版の出力と同じ）
fn block_maths(text: &str, code: &[Range<usize>]) -> Vec<(Range<usize>, String)> {
    let mut out = Vec::new();
    let mut at = 0;
    while at < text.len() {
        let line_end = text[at..].find('\n').map_or(text.len(), |i| at + i);
        let line = &text[at..line_end];
        let in_code = code.iter().any(|r| r.contains(&at));
        if in_code || !line.starts_with("$$") {
            at = (line_end + 1).min(text.len() + 1);
            continue;
        }
        let found = match crate::doc::block_math_line(line) {
            Some(crate::doc::MathLine::Single { close }) => {
                Some((at..line_end, line[2..2 + close].trim().to_owned()))
            }
            Some(crate::doc::MathLine::Open) => multi_line_math(text, at),
            None => None,
        };
        match found {
            Some((range, tex)) => {
                at = range.end;
                out.push((range, tex));
            }
            None => at = line_end + 1,
        }
    }
    out
}

/// 複数行の数式。閉じは「`$$` の後ろが空白だけ」の最初の行末（行の途中の `$$` は閉じにしない）
fn multi_line_math(text: &str, start: usize) -> Option<(Range<usize>, String)> {
    let first_nl = text[start..].find('\n').map(|i| start + i)?;
    let mut at = first_nl + 1;
    while at <= text.len() {
        let line_end = text[at..].find('\n').map_or(text.len(), |i| at + i);
        let line = &text[at..line_end];
        if let Some(close) = line
            .find("$$")
            .filter(|c| line[c + 2..].trim_matches([' ', '\t']).is_empty())
        {
            let tex = text[start + 2..at + close].trim().to_owned();
            return Some((start..line_end, tex));
        }
        if line_end >= text.len() {
            break;
        }
        at = line_end + 1;
    }
    None
}

/// 行頭の図と行の数式を印にする。コードブロックの中の `$$` は見ない
fn hold_blocks(text: &str, b: &mut Builder) -> String {
    let blocks = code_blocks(text);
    let mut reps: Vec<(Range<usize>, String)> = Vec::new();
    for c in &blocks {
        let closed = c.content.end < c.range.end;
        let at_line_start = text[c.range.start..].starts_with("```");
        let is_mermaid = c.lang.as_deref().is_some_and(|l| {
            l.split_whitespace()
                .next()
                .is_some_and(|w| w.eq_ignore_ascii_case("mermaid"))
        });
        if closed && at_line_start && is_mermaid && !text[c.content.clone()].trim().is_empty() {
            let code = text[c.content.clone()].trim_end_matches('\n');
            // 前後に空行を足して、段落に取り込まれないようにする
            reps.push((c.range.clone(), format!("\n{}\n", b.mermaid(code))));
        }
    }
    let code: Vec<Range<usize>> = blocks.iter().map(|c| c.range.clone()).collect();
    for (range, tex) in block_maths(text, &code) {
        reps.push((range, format!("\n{}\n", b.math(&tex, true))));
    }
    replace_ranges(text, reps)
}

static MD_ALT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^!\[([^\]\n]*?)(?:\|\d+)?\]").expect("固定の正規表現"));

/// 1 つの画像の大きさの上限（これを超えるものは読まず、「見つかりません」にする。埋め込むと HTML が極端に大きくなるため）
const MAX_IMAGE_BYTES: u64 = 64 * 1024 * 1024;

/// 画像 1 つを埋め込む HTML。ファイルが読めなければ「見つかりません」の印
fn image_html(markup: &str, image: &ImageRef, dirs: Option<(&Path, Option<&Path>)>) -> String {
    // 見つからないときの知らせの名前は Electron 版の `imageRef` と同じ（`images/名前` は名前だけ）
    let shown = match &image.target {
        ImageTarget::Path(href) => {
            local_image(href).unwrap_or_else(|| href.strip_prefix("./").unwrap_or(href).to_owned())
        }
        ImageTarget::Wiki(name) => format!("[[{name}]]"),
    };
    let data = dirs
        .and_then(|(memo_dir, root)| crate::image::resolve(&image.target, memo_dir, root))
        .and_then(|path| data_url(&path));
    match data {
        Some(src) => {
            let alt = MD_ALT
                .captures(markup)
                .map_or("", |c| c.get(1).map_or("", |m| m.as_str()));
            let width = image
                .width
                .map_or(String::new(), |w| format!(" width=\"{w}\""));
            format!("<img src=\"{src}\" alt=\"{}\"{width}>", escape(alt))
        }
        None => format!(
            "<span class=\"missing\">[{}]</span>",
            tf!("画像が見つかりません: {name}", name = escape(&shown))
        ),
    }
}

/// 画像ファイルを data: URL にする（読めない・大きすぎる・画像でない拡張子は None）
fn data_url(path: &Path) -> Option<String> {
    let mime = image_mime(path.file_name()?.to_str()?)?;
    let small = std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() <= MAX_IMAGE_BYTES);
    let bytes = small.then(|| std::fs::read(path).ok()).flatten()?;
    Some(format!(
        "data:{mime};base64,{}",
        base64::Engine::encode(&base64::engine::general_purpose::STANDARD, bytes)
    ))
}

/// `[[メモ|別名]]` の表示。別名が無ければメモ名（見出しがあれば `メモ › 見出し`）
fn wiki_shown(w: &jade_core::links::WikiTarget) -> String {
    if !w.alias.is_empty() {
        w.alias.clone()
    } else if !w.heading.is_empty() {
        format!("{} › {}", w.target, w.heading)
    } else {
        w.target.clone()
    }
}

/// 文中の画像・数式・`[[リンク]]` を印にする（コードの中は変えない）
fn hold_inline(text: &str, b: &mut Builder, dirs: Option<(&Path, Option<&Path>)>) -> String {
    let masked = mask_code(text);
    let mut reps: Vec<(Range<usize>, String)> = Vec::new();
    for (range, image) in crate::image::inline_images(&masked) {
        let html = image_html(&text[range.clone()], &image, dirs);
        reps.push((range, b.hold(Hold::Raw(html))));
    }
    for range in crate::inline::inline_math(&masked) {
        let tex = &text[range.start + 1..range.end - 1];
        reps.push((range, b.math(tex, false)));
    }
    for l in jade_core::links::wiki_links(text) {
        // ![[画像]] は画像として見つけてある（重なる分は、後で画像を残す）。画像でない `![[メモ]]` は、
        // Electron 版と同じく `!` の後ろの `[[メモ]]` だけを文字にする
        let Some(close) = text[l.pos..].find("]]").map(|i| l.pos + i + 2) else {
            continue;
        };
        let html = format!(
            "<span class=\"wikilink\">{}</span>",
            escape(&wiki_shown(&l.parsed))
        );
        reps.push((l.pos..close, b.hold(Hold::Raw(html))));
    }
    // 重なったとき（画像の alt の中の `$` など）は、本文の前にある方を残す
    reps.sort_by_key(|(r, _)| (r.start, std::cmp::Reverse(r.end)));
    let mut kept: Vec<(Range<usize>, String)> = Vec::new();
    for rep in reps {
        if kept.last().is_none_or(|(r, _)| rep.0.start >= r.end) {
            kept.push(rep);
        }
    }
    replace_ranges(text, kept)
}

/// 本文の脚注（Electron 版 `exporthtml.js` の footnoteDef・footnoteRef と同じ形）。
/// 参照 `[^名前]` は、初めて出てきた順に番号を振り、上付きの番号（一覧へのリンク）にする。
/// 説明 `[^名前]: 説明` は本文から抜き、末尾の一覧に参照の順で並べる（参照されない説明は、その後ろに書いた順で）
#[derive(Default)]
struct Footnotes {
    /// 名前（番号の順）
    order: Vec<String>,
    /// 名前 → 説明の Markdown（同じ名前を 2 度書いたら後の方。並びは初めて書いた位置のまま）
    defs: Vec<(String, String)>,
}

/// 行頭の `[^名前]: 説明`。2 文字以上の字下げの行は、説明の続き
static FOOTNOTE_DEF: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^\[\^([^\]\s\[]+)\]:[ \t]*([^\n]*(?:\n(?: {2,}|\t)[^\n]*)*)(?:\n+|$)")
        .expect("固定の正規表現")
});
static FOOTNOTE_REF: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\[\^([^\]\s\[]+)\]").expect("固定の正規表現"));
static CONTINUED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\n\s+").expect("固定の正規表現"));

impl Footnotes {
    fn number(&mut self, label: &str) -> usize {
        match self.order.iter().position(|l| l == label) {
            Some(i) => i + 1,
            None => {
                self.order.push(label.to_owned());
                self.order.len()
            }
        }
    }

    /// 末尾の一覧の HTML（脚注が無ければ空）。説明は文中の Markdown として HTML にする
    fn list_html(mut self) -> String {
        let labels: Vec<String> = self.defs.iter().map(|(l, _)| l.clone()).collect();
        for l in &labels {
            self.number(l);
        }
        if self.order.is_empty() {
            return String::new();
        }
        let items: String = self
            .order
            .iter()
            .enumerate()
            .map(|(i, label)| {
                let n = i + 1;
                let body = match self.defs.iter().find(|(l, _)| l == label) {
                    Some((_, md)) => inline_markdown(md),
                    None => format!(
                        "<span class=\"missing\">{}</span>",
                        tf!(
                            "（脚注「{label}」の説明がありません）",
                            label = escape(label)
                        )
                    ),
                };
                format!(
                    "<li id=\"fn-{n}\">{body} <a href=\"#fnref-{n}\" class=\"fn-back\">↩</a></li>"
                )
            })
            .collect();
        format!("<section class=\"footnotes\"><ol>{items}</ol></section>\n")
    }
}

/// 脚注の説明を本文から抜き、参照を上付きの番号の印にする（コードの中は見ない）。
/// 説明は Electron 版と同じく、本文の行頭にあるものだけ（箇条書き・引用の中の説明は見ない）
fn hold_footnotes(text: &str, b: &mut Builder) -> (String, Footnotes) {
    let masked = mask_code(text);
    let mut notes = Footnotes::default();
    let defs: Vec<(Range<usize>, Range<usize>, String)> = FOOTNOTE_DEF
        .captures_iter(&masked)
        .filter_map(|c| {
            let all = c.get(0)?;
            Some((all.range(), c.get(2)?.range(), c[1].to_owned()))
        })
        .collect();
    let head_of = |at: usize| {
        defs.iter()
            .any(|(r, body, _)| (r.start..body.start).contains(&at))
    };
    // 参照は、説明の中のものも含めて本文の順に番号を振る（Electron 版は説明をその位置で描くので、同じ順になる）
    let mut linked = Vec::new();
    let mut refs: Vec<(Range<usize>, String)> = Vec::new();
    for c in FOOTNOTE_REF.captures_iter(&masked) {
        let m = c.get(0).expect("全体の一致");
        if head_of(m.start()) {
            continue;
        }
        let n = notes.number(&c[1]);
        // 同じ脚注を何度も参照したときは、一覧からは最初の参照に戻る
        let id = if linked.contains(&n) {
            String::new()
        } else {
            linked.push(n);
            format!(" id=\"fnref-{n}\"")
        };
        let html = format!("<sup class=\"fn-ref\"><a href=\"#fn-{n}\"{id}>{n}</a></sup>");
        refs.push((m.range(), b.hold(Hold::Raw(html))));
    }
    let with_refs = |range: Range<usize>| {
        let inner: Vec<(Range<usize>, String)> = refs
            .iter()
            .filter(|(r, _)| range.contains(&r.start))
            .map(|(r, t)| (r.start - range.start..r.end - range.start, t.clone()))
            .collect();
        replace_ranges(&text[range], inner)
    };
    let mut reps: Vec<(Range<usize>, String)> = refs
        .iter()
        .filter(|(r, _)| !defs.iter().any(|(d, _, _)| d.contains(&r.start)))
        .cloned()
        .collect();
    for (all, body, label) in &defs {
        let md = CONTINUED
            .replace_all(&with_refs(body.clone()), " ")
            .into_owned();
        match notes.defs.iter_mut().find(|(l, _)| l == label) {
            Some(d) => d.1 = md,
            None => notes.defs.push((label.clone(), md)),
        }
        // 説明の行は段落を切る（Electron 版の marked でも、説明の前後は別の段落になる）
        reps.push((all.clone(), "\n".to_owned()));
    }
    (replace_ranges(text, reps), notes)
}

/// 文中の Markdown だけを HTML にする（行頭の `#` などを見出しにしない。marked の `parseInline` に当たる）
fn inline_markdown(md: &str) -> String {
    // 段落の頭に本文に現れない文字を置き、ブロックの書き方として読まれないようにする
    const LEAD: char = '\u{E002}';
    let html = markdown_to_html(&format!("{LEAD}{md}"));
    let html = html.trim_end();
    html.strip_prefix(&format!("<p>{LEAD}"))
        .and_then(|h| h.strip_suffix("</p>"))
        .map_or_else(|| html.replace(LEAD, ""), str::to_owned)
}

/// Markdown → HTML（GFM・改行をそのまま改行に）。脚注は先に `hold_footnotes` で扱う
fn markdown_to_html(text: &str) -> String {
    let mut opts = MdOptions::empty();
    opts.insert(MdOptions::ENABLE_TABLES);
    opts.insert(MdOptions::ENABLE_STRIKETHROUGH);
    opts.insert(MdOptions::ENABLE_TASKLISTS);
    let mut events = Vec::new();
    // リンク・画像の説明・コードブロックの中の文字は、自動リンクにしない
    let (mut in_link, mut in_code) = (0usize, false);
    for e in TextMergeStream::new(Parser::new_ext(text, opts)) {
        match &e {
            Event::Start(Tag::Link { .. } | Tag::Image { .. }) => in_link += 1,
            Event::End(TagEnd::Link | TagEnd::Image) => in_link -= 1,
            Event::Start(Tag::CodeBlock(_)) => in_code = true,
            Event::End(TagEnd::CodeBlock) => in_code = false,
            _ => {}
        }
        match e {
            Event::Text(t) if in_link == 0 && !in_code => push_autolinked(&t, &mut events),
            // Electron 版は marked の `breaks: true`。段落の中の改行を、そのまま改行にする
            Event::SoftBreak => events.push(Event::HardBreak),
            other => events.push(other),
        }
    }
    let mut out = String::new();
    html::push_html(&mut out, events.into_iter());
    // 表の列の揃えは、marked と同じく align 属性で出す
    TABLE_ALIGN
        .replace_all(&out, "<$1 align=\"$2\">")
        .into_owned()
}

static TABLE_ALIGN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"<(th|td) style="text-align: (left|center|right)">"#).expect("固定の正規表現")
});

/// 自動リンクの頭（marked の GFM の `url`。`WWW.` のような大文字はリンクにしない）
static URL_START: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?:(?:ftp|https?)://|www\.)[a-zA-Z0-9\-]").expect("固定の正規表現")
});
/// メールアドレスの `@` から後ろ（marked の GFM の `email`）
static EMAIL_DOMAIN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^@[a-zA-Z0-9\-_]+(?:\.[a-zA-Z0-9\-_]*[a-zA-Z0-9])+").expect("固定の正規表現")
});

/// 文字の中の `https://…`・`www.…`・メールアドレスをリンクにして積む（Electron 版の marked の `gfm: true` と同じ）
fn push_autolinked<'a>(text: &str, out: &mut Vec<Event<'a>>) {
    let mut at = 0;
    let mut plain_from = 0;
    while at < text.len() {
        let found = URL_START
            .find_at(text, at)
            .map(|m| (m.start(), Link::Url))
            .into_iter()
            .chain(text[at..].find('@').map(|i| (at + i, Link::Email)))
            .min_by_key(|(start, _)| *start);
        let Some((start, kind)) = found else {
            break;
        };
        let link = match kind {
            Link::Url => {
                // 空白・`<`・アプリの印の手前まで。末尾の句読点・閉じていない括弧は外す
                let end = text[start..]
                    .find(|c: char| c.is_whitespace() || c == '<' || c == '\u{E000}')
                    .map_or(text.len(), |i| start + i);
                let url = backpedal(&text[start..end]);
                let href = if url.starts_with("www.") {
                    format!("http://{url}")
                } else {
                    url.to_owned()
                };
                Some((start..start + url.len(), href, LinkType::Autolink))
            }
            Link::Email => {
                let local = text[..start]
                    .rfind(|c: char| !(c.is_ascii_alphanumeric() || "._+-".contains(c)))
                    .map_or(0, |i| i + 1);
                // 名前の前が、名前に使える記号（`!` など）なら、marked はメールアドレスにしない
                let before = text[..local].chars().next_back();
                let ok_before = before.is_none_or(|c| {
                    !(c.is_ascii_alphanumeric() || ".!#$%&'*+/=?_`{|}~-".contains(c))
                });
                let domain = EMAIL_DOMAIN.find(&text[start..]).map(|m| m.end());
                let next = domain.and_then(|d| text[start + d..].chars().next());
                match domain {
                    Some(d) if local < start && ok_before && !matches!(next, Some('-' | '_')) => {
                        let addr = &text[local..start + d];
                        Some((local..start + d, addr.to_owned(), LinkType::Email))
                    }
                    _ => None,
                }
            }
        };
        let Some((range, href, link_type)) = link.filter(|(r, ..)| r.start >= plain_from) else {
            at = start + 1;
            while !text.is_char_boundary(at) {
                at += 1;
            }
            continue;
        };
        if range.start > plain_from {
            out.push(Event::Text(text[plain_from..range.start].to_owned().into()));
        }
        out.push(Event::Start(Tag::Link {
            link_type,
            dest_url: href.into(),
            title: "".into(),
            id: "".into(),
        }));
        out.push(Event::Text(text[range.clone()].to_owned().into()));
        out.push(Event::End(TagEnd::Link));
        plain_from = range.end;
        at = range.end;
    }
    if plain_from < text.len() {
        out.push(Event::Text(text[plain_from..].to_owned().into()));
    }
}

enum Link {
    Url,
    Email,
}

/// URL の末尾から、句読点・閉じていない括弧・文字参照を外す（marked の `_backpedal` を、変わらなくなるまで繰り返すのと同じ）
fn backpedal(url: &str) -> &str {
    let mut s = url;
    loop {
        let t = backpedal_once(s);
        if t.len() == s.len() {
            return s;
        }
        s = t;
    }
}

/// marked の `_backpedal`（`(?:[^?!.,:;*_'"~()&]+|\([^)]*\)|&(?![a-zA-Z0-9]+;$)|[?!.,:;*_'"~)]+(?!$))+`）の 1 回分
fn backpedal_once(s: &str) -> &str {
    const SPECIAL: &str = "?!.,:;*_'\"~()&";
    const PUNCT: &str = "?!.,:;*_'\"~)";
    let chars: Vec<(usize, char)> = s.char_indices().collect();
    let mut k = 0;
    while k < chars.len() {
        let c = chars[k].1;
        if !SPECIAL.contains(c) {
            k += 1;
        } else if c == '(' {
            // 括弧は、閉じまでをひとまとまりにする。閉じが無ければ、そこで終わり
            match (k + 1..chars.len()).find(|&j| chars[j].1 == ')') {
                Some(j) => k = j + 1,
                None => break,
            }
        } else if c == '&' {
            // 末尾まで続く文字参照（`&amp;` など）の頭なら、そこで終わり
            let rest = &s[chars[k].0 + 1..];
            let entity = rest.len() > 1
                && rest.ends_with(';')
                && rest[..rest.len() - 1]
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric());
            if entity {
                break;
            }
            k += 1;
        } else {
            let mut j = k;
            while j < chars.len() && PUNCT.contains(chars[j].1) {
                j += 1;
            }
            if j == chars.len() {
                // 末尾に届く句読点の並びは、最後の 1 文字を残した所まで（後ろに文字が続かないと一致しない）
                if j - k >= 2 {
                    k = j - 1;
                }
                break;
            }
            k = j;
        }
    }
    &s[..chars.get(k).map_or(s.len(), |c| c.0)]
}

/// コールアウトの種類ごとの、色の名前・印・種類の名前（Electron 版 `livepreview.js` の `CALLOUT_TYPES`）
fn callout_type(kind: CalloutKind) -> (&'static str, &'static str, &'static str) {
    match kind {
        CalloutKind::Note => ("note", "📝", kind.label()),
        CalloutKind::Tip => ("tip", "💡", kind.label()),
        CalloutKind::Important => ("important", "❗", kind.label()),
        CalloutKind::Warning => ("warning", "⚠", kind.label()),
        CalloutKind::Danger => ("danger", "⛔", kind.label()),
    }
}

static CALLOUT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?s)<blockquote>\s*<p>\[!(\w+)\]([+-]?)[ \t]*([^\n<]*)(?:<br\s*/?>\s*|\n)?(.*?)</blockquote>")
        .expect("固定の正規表現")
});

/// `> [!NOTE] 見出し` の引用を、色付きの枠にする。折りたたみの記号を付けたもの（`[!NOTE]-` は閉じる・`[!NOTE]+` は開く）は
/// 開け閉めできる `<details>` にする。`open_all` なら、閉じるものも開いて出す（紙では開けないため）
fn callouts(html: &str, open_all: bool) -> String {
    CALLOUT
        .replace_all(html, |c: &regex::Captures| {
            let (key, mark, label) = callout_type(CalloutKind::from_name(&c[1]));
            let title = c[3].trim();
            let head = format!("{mark} {}", if title.is_empty() { label } else { title });
            let rest = &c[4];
            let fold = &c[2];
            if fold.is_empty() {
                format!(
                    "<div class=\"callout callout-{key}\"><div class=\"callout-title\">{head}</div><p>{rest}</div>"
                )
            } else {
                let open = if fold == "+" || open_all { " open" } else { "" };
                format!(
                    "<details class=\"callout callout-{key}\"{open}><summary class=\"callout-title\">{head}</summary><p>{rest}</details>"
                )
            }
        })
        .into_owned()
}

/// 本文の `#タグ` を札にする（コード・リンクの中は除く）。タグの決まりは編集欄と同じ（`jade_core::tags`）
fn tag_pills(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut skip: Option<&str> = None; // 閉じるまで中を見ない要素
    let mut at = 0;
    while at < html.len() {
        let Some(lt) = html[at..].find('<').map(|i| at + i) else {
            push_text(&mut out, &html[at..], skip.is_none());
            break;
        };
        push_text(&mut out, &html[at..lt], skip.is_none());
        let gt = html[lt..].find('>').map_or(html.len(), |i| lt + i + 1);
        let tag = &html[lt..gt];
        let name = tag
            .trim_start_matches('<')
            .trim_start_matches('/')
            .split(|c: char| !c.is_ascii_alphanumeric())
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        let closing = tag.starts_with("</");
        match skip {
            None if !closing && matches!(name.as_str(), "code" | "pre" | "a") => {
                skip = Some(match name.as_str() {
                    "code" => "code",
                    "pre" => "pre",
                    _ => "a",
                });
            }
            Some(s) if closing && name == s => skip = None,
            _ => {}
        }
        out.push_str(tag);
        at = gt;
    }
    out
}

/// 文字（タグの外）を出す。`pills` なら `#タグ` を札にする
fn push_text(out: &mut String, text: &str, pills: bool) {
    if !pills {
        out.push_str(text);
        return;
    }
    // タグの範囲は、HTML の文字（&amp; など）を本文の字に戻してから決める。HTML の文字のまま決めると、&amp; の ; で
    //   タグが切れる（#a&b が「#a&amp;」の札と「;b」になる。R100）。Electron 版も &amp; をタグの字に数える（exporthtml.js 96 行）
    let (plain, at_html) = unescape_with_map(text);
    let mut at = 0;
    for r in jade_core::tags::tag_ranges(&plain) {
        let (start, end) = (at_html[r.start], at_html[r.end]);
        out.push_str(&text[at..start]);
        // 札の中は、元の HTML の文字のまま出す（&amp; は &amp; のまま）
        out.push_str(&format!("<span class=\"tag\">{}</span>", &text[start..end]));
        at = end;
    }
    out.push_str(&text[at..]);
}

/// HTML の文字の参照（Markdown → HTML が書く &amp; &lt; &gt; &quot; &#39;）を字に戻した文字と、
/// 戻した文字のバイト位置 → 元の文字のバイト位置の表（末尾の位置も含む）。ほかの `&` はそのまま
fn unescape_with_map(text: &str) -> (String, Vec<usize>) {
    const REFS: [(&str, char); 6] = [
        ("&amp;", '&'),
        ("&lt;", '<'),
        ("&gt;", '>'),
        ("&quot;", '"'),
        ("&#39;", '\''),
        ("&#x27;", '\''),
    ];
    let mut plain = String::with_capacity(text.len());
    let mut map = Vec::with_capacity(text.len() + 1);
    let mut i = 0;
    while i < text.len() {
        let rest = &text[i..];
        let (c, len) = REFS
            .iter()
            .find(|(r, _)| rest.starts_with(r))
            .map(|(r, c)| (*c, r.len()))
            .unwrap_or_else(|| {
                let c = rest.chars().next().expect("i は文字の境目");
                (c, c.len_utf8())
            });
        for _ in 0..c.len_utf8() {
            map.push(i);
        }
        plain.push(c);
        i += len;
    }
    map.push(text.len());
    (plain, map)
}

static PLAIN_TOKEN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new("\u{E000}(\\d+)\u{E001}").expect("固定の正規表現"));
static PARA_TOKEN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new("<p>\u{E000}(\\d+)\u{E001}</p>").expect("固定の正規表現"));

/// 本文から、図と式を預けた HTML を作る
pub fn prepare(body: &str, o: &Options) -> Plan {
    let text = if o.mask_secrets {
        masked(body)
    } else {
        body.to_owned()
    };
    let mut b = Builder {
        holds: Vec::new(),
        pieces: Vec::new(),
    };
    let text = hold_blocks(&text, &mut b);
    let text = hold_inline(&text, &mut b, o.image_dirs);
    let (text, notes) = hold_footnotes(&text, &mut b);
    // 脚注の一覧も、コールアウト・タグの札・無害化の対象にする（Electron 版と同じ順）
    let html = markdown_to_html(&text) + &notes.list_html();
    let html = callouts(&html, o.for_paper);
    let html = tag_pills(&html);
    Plan {
        title: o.title.to_owned(),
        // 本文に書かれた HTML の <script>・on〜 属性などを取り除く。印は無害化の前後で変わらない
        html: sanitize_output(&html),
        holds: b.holds,
        pieces: b.pieces,
        for_paper: o.for_paper,
    }
}

impl Plan {
    /// WebView2 に頼む、図と式（`finish` に渡す結果は、この順）
    pub fn pieces(&self) -> &[Piece] {
        &self.pieces
    }

    /// 頼んだ結果（図の SVG・式の MathML。失敗は理由）を印の場所に戻して、1 枚の HTML にする
    pub fn finish(self, results: &[Result<String, String>]) -> String {
        let result = |piece: usize| {
            results
                .get(piece)
                .cloned()
                .unwrap_or_else(|| Err(tr("描けませんでした").into()))
        };
        let content = |h: &Hold| match h {
            Hold::Raw(html) => html.clone(),
            Hold::Mermaid { piece, code } => match result(*piece) {
                Ok(svg) => format!("<div class=\"mermaid\">{svg}</div>"),
                Err(why) => format!(
                    "<pre class=\"error\">{}</pre>",
                    escape(&tf!(
                        "図を描けませんでした: {why}\n\n{code}",
                        why = why,
                        code = code
                    ))
                ),
            },
            Hold::Math {
                piece,
                tex,
                display,
            } => match (result(*piece), display) {
                (Ok(ml), true) => format!("<div class=\"math-block\">{ml}</div>"),
                (Ok(ml), false) => ml,
                // 式を描けなかったときは、式の文字のまま見せる
                (Err(why), true) => format!(
                    "<div class=\"math-block\"><span class=\"math-error\" title=\"{}\">{}</span></div>",
                    escape(&why),
                    escape(tex)
                ),
                (Err(why), false) => format!(
                    "<span class=\"math-error\" title=\"{}\">{}</span>",
                    escape(&why),
                    escape(tex)
                ),
            },
        };
        document(&self.title, &self.fill(content), self.for_paper)
    }

    /// 書式付きコピーの本文（題・<style> の無い断片）。図は `picture`（`pieces` の番号 → 画像の HTML）で入れ、
    /// 描けなければ図の書き方のまま、式はいつも式の文字のまま入れる（貼り付け先で直せるように、理由は書かない）
    pub fn clip_body(&self, picture: impl Fn(usize) -> Option<String>) -> String {
        self.fill(|h| match h {
            Hold::Raw(html) => html.clone(),
            Hold::Mermaid { piece, code } => match picture(*piece) {
                Some(img) => format!("<p>{img}</p>"),
                None => format!("<pre><code>{}</code></pre>", escape(code)),
            },
            Hold::Math {
                tex, display: true, ..
            } => format!("<p><code>{}</code></p>", escape(tex)),
            Hold::Math { tex, .. } => format!("<code>{}</code>", escape(tex)),
        })
    }

    /// 印の場所に、`content` の作る HTML を戻す
    fn fill(&self, content: impl Fn(&Hold) -> String) -> String {
        let restore = |n: &str| {
            n.parse::<usize>()
                .ok()
                .and_then(|i| self.holds.get(i))
                .map(&content)
                .unwrap_or_default()
        };
        // 1 行に図だけなら、<p> で囲まない
        let body = PARA_TOKEN.replace_all(&self.html, |c: &regex::Captures| restore(&c[1]));
        PLAIN_TOKEN
            .replace_all(&body, |c: &regex::Captures| restore(&c[1]))
            .into_owned()
    }
}

/// 出力する HTML 文書。紙に出すときは、外のものを読み込まない決まり（CSP）を付ける
/// （本文の HTML が、PDF を作る間にネットへつなぐのを防ぐ。画像・図・式は埋め込んであるので要らない）
fn document(title: &str, body: &str, for_paper: bool) -> String {
    let csp = if for_paper {
        "<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; img-src data:; style-src 'unsafe-inline'; font-src data:\">\n"
    } else {
        ""
    };
    format!(
        "<!doctype html>\n<html lang=\"ja\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n{csp}<title>{}</title><style>{STYLE}</style></head>\n<body><h1 class=\"doc-title\">{}</h1>\n{body}\n</body></html>\n",
        escape(title),
        escape(title)
    )
}

/// 出力する HTML の見た目（印刷にも向くよう、明るい配色の固定のスタイル。Electron 版 `exporthtml.js` の `STYLE` と同じ）
const STYLE: &str = r#"
  body { font-family: "Yu Gothic UI", "Meiryo", sans-serif; color: #1f2328; line-height: 1.75; max-width: 860px; margin: 32px auto; padding: 0 24px; font-size: 15px; }
  h1.doc-title { font-size: 1.9em; margin: 0 0 .8em; padding-bottom: .3em; border-bottom: 2px solid #23876a; }
  h1, h2, h3, h4 { line-height: 1.4; margin: 1.4em 0 .5em; }
  h2 { font-size: 1.4em; border-bottom: 1px solid #dfe2e6; padding-bottom: .2em; }
  a { color: #1f7a5c; }
  code { font-family: Consolas, "BIZ UDGothic", monospace; font-size: .9em; background: #f0f2f4; padding: 1px 5px; border-radius: 4px; }
  pre { background: #f6f8fa; padding: 12px 16px; border-radius: 8px; overflow-x: auto; line-height: 1.55; }
  pre code { background: none; padding: 0; }
  pre.error { color: #c0392b; white-space: pre-wrap; }
  table { border-collapse: collapse; margin: 1em 0; }
  th, td { border: 1px solid #d0d7de; padding: 5px 12px; text-align: left; vertical-align: top; }
  th { background: #f6f8fa; }
  blockquote { margin: 1em 0; padding: 0 1em; color: #57606a; border-left: 3px solid #d0d7de; }
  img { max-width: 100%; }
  hr { border: none; border-top: 1px solid #dfe2e6; margin: 1.6em 0; }
  .wikilink { color: #1f7a5c; text-decoration: underline dotted; }
  .tag { color: #1f7a5c; background: #e6f4ee; border-radius: 999px; padding: 0 .45em; font-size: .92em; }
  .mermaid { text-align: center; margin: 1em 0; }
  .mermaid svg { max-width: 100%; height: auto; }
  .missing { color: #c0392b; }
  .math-block { text-align: center; margin: 1em 0; overflow-x: auto; }
  .math-error { color: #c0392b; font-family: Consolas, monospace; }
  math { font-size: 1.08em; }
  .fn-ref a { text-decoration: none; } .fn-ref a::before { content: '['; } .fn-ref a::after { content: ']'; }
  .footnotes { margin-top: 2.4em; padding-top: .6em; border-top: 1px solid #dfe2e6; font-size: .9em; color: #57606a; }
  .fn-back { text-decoration: none; }
  .callout { --co: #4a8fe0; border-left: 4px solid var(--co); background: color-mix(in srgb, var(--co) 9%, white); border-radius: 0 8px 8px 0; padding: 8px 16px; margin: 1em 0; }
  .callout > p { margin: .3em 0; }
  .callout-title { font-weight: 700; color: var(--co); }
  summary.callout-title { cursor: pointer; }
  .callout-tip { --co: #2ea36b; } .callout-important { --co: #9a6bd8; } .callout-warning { --co: #c98a13; } .callout-danger { --co: #d64541; }
  input[type=checkbox] { margin-right: .4em; }
  li:has(> input[type=checkbox]) { list-style: none; margin-left: -1.2em; }
  @media print { body { margin: 0; max-width: none; } pre, table, .callout, .mermaid, img { break-inside: avoid; } h1, h2, h3 { break-after: avoid; } .math-block { overflow: visible; } }
"#;

#[cfg(test)]
mod tests {
    use super::*;

    fn opts(title: &str) -> Options<'_> {
        Options {
            title,
            mask_secrets: false,
            for_paper: false,
            image_dirs: None,
        }
    }

    /// WebView2 なしで HTML にする（図と式は、与えた結果で埋める）
    fn build(body: &str, o: &Options, results: &[Result<String, String>]) -> String {
        prepare(body, o).finish(results)
    }

    fn plain(body: &str) -> String {
        let plan = prepare(body, &opts("t"));
        let fails = vec![Err("なし".to_owned()); plan.pieces().len()];
        plan.finish(&fails)
    }

    #[test]
    fn markdown_と_wiki_リンクを_html_にする() {
        let html = plain("# 見出し\n[[手順|こちら]] と [[準備]]\n\n`[[そのまま]]`");
        assert!(html.contains("<title>t</title>"));
        assert!(html.contains("<h1>見出し</h1>"));
        assert!(html.contains("<span class=\"wikilink\">こちら</span>"));
        assert!(html.contains("<span class=\"wikilink\">準備</span>"));
        assert!(html.contains("<code>[[そのまま]]</code>"));
        // 見出し付きのリンクは「メモ › 見出し」
        assert!(plain("[[メモ#節]]").contains("メモ › 節"));
    }

    #[test]
    fn 題は文書の見出しにし_html_の文字を逃がす() {
        let html = build("本文", &opts("題 <x>"), &[]);
        assert!(html.contains("<title>題 &lt;x&gt;</title>"));
        assert!(html.contains("<h1 class=\"doc-title\">題 &lt;x&gt;</h1>"));
    }

    #[test]
    fn 表と秘密の値() {
        let body = "| a | b |\n| --- | --- |\n| 1 | 2 |\n\nパスワード: hunter2";
        let mut o = opts("t");
        o.mask_secrets = true;
        let html = build(body, &o, &[]);
        assert!(html.contains("<table>"));
        assert!(html.contains("パスワード: ●●●●<"), "{html}");
        assert!(!html.contains("hunter2"));
        // 伏せ字にしなければ、そのまま
        assert!(plain("パスワード: hunter2").contains("hunter2"));
    }

    #[test]
    fn 伏せ字にする値があるかを見分ける() {
        assert!(has_secrets("パスワード: hunter2"));
        assert!(has_secrets("| 項目 | 値 |\n| --- | --- |\n| token | abc |"));
        assert!(!has_secrets("ふつうのメモ\n- 項目: 値"));
        // コードの中は伏せないので、値があるとは数えない
        assert!(!has_secrets("```\npassword: x\n```"));
    }

    #[test]
    fn 伏せ字は表の値のセルにも効く() {
        // Electron 版 secretRanges と同じ規則（項目と値の表・列の見出し）。値を囲む記号は残す
        let body = "| 項目 | 値 | 備考 |\n| --- | --- | --- |\n| パスワード | `s3cret` | 社内 |\n| ユーザー | taro | |\n\n| サービス | token |\n| --- | --- |\n| A | abc123 |\n\n```\npassword: そのまま\n```";
        assert_eq!(
            masked(body),
            "| 項目 | 値 | 備考 |\n| --- | --- | --- |\n| パスワード | `●●●●` | 社内 |\n| ユーザー | taro | |\n\n| サービス | token |\n| --- | --- |\n| A | ●●●● |\n\n```\npassword: そのまま\n```"
        );
    }

    #[test]
    fn コードの囲みの形が違っても_その後ろの値は伏せる() {
        for code in [
            "- ```bash\n  ls\n  ```",
            "1. ```\n   ls\n   ```",
            "```\n~~~\n```",
            "````\n```\n````",
            "```ls```",
            // 箇条書きの中の囲みは、閉じていなくても、項目が終わればコードも終わる
            "- ```\n  ls\n",
            "- ```\n  ls\n- b\n",
            // 囲みの中の「- ```」は、閉じの囲みではない
            "```\n- ```\nx\n```",
        ] {
            assert_eq!(
                masked(&format!("{code}\nパスワード: hunter2")),
                format!("{code}\nパスワード: ●●●●")
            );
        }
        // 引用の中のコードは、前から伏せている
        assert!(!masked("> ```\n> password: hunter2\n> ```").contains("hunter2"));
    }

    #[test]
    fn 改行はそのまま改行にする() {
        // ammonia は `<br />` を `<br>` で出す
        assert!(plain("a\nb").contains("a<br>"));
    }

    #[test]
    fn 図を預けて_svg_に戻す() {
        let body = "前\n\n```mermaid\ngraph TD\n  A-->B\n```\n\n後";
        let plan = prepare(body, &opts("t"));
        assert_eq!(plan.pieces(), &[Piece::Mermaid("graph TD\n  A-->B".into())]);
        let html = plan.finish(&[Ok("<svg id=\"m\"></svg>".into())]);
        // 図だけの行は <p> で囲まない
        assert!(html.contains("<div class=\"mermaid\"><svg id=\"m\"></svg></div>"));
        assert!(!html.contains("<p><div"));
        assert!(html.contains("<p>前</p>") && html.contains("<p>後</p>"));
        assert!(!html.contains('\u{E000}'));
    }

    #[test]
    fn 描けなかった図は理由と元のコードを出す() {
        let body = "```mermaid\ngraph TD\n  A--\n```";
        let plan = prepare(body, &opts("t"));
        let html = plan.finish(&[Err("Parse error on line 2:".into())]);
        assert!(html.contains("<pre class=\"error\">図を描けませんでした: Parse error on line 2:"));
        assert!(html.contains("graph TD"));
    }

    #[test]
    fn 図でないコードと閉じていない囲みと空の図は図にしない() {
        let plan = prepare(
            "```js\nlet a\n```\n\n```mermaid\n```\n\n```mermaid\nA-->B",
            &opts("t"),
        );
        assert!(plan.pieces().is_empty());
        // コードの中の $$ も数式にしない
        let plan = prepare("```\n$$\nx\n$$\n```", &opts("t"));
        assert!(plan.pieces().is_empty());
    }

    #[test]
    fn 行の数式と文中の数式を預ける() {
        let body = "文中の $e^{i\\pi}$ です。\n\n$$\\frac{a}{b}$$\n\n$$\nx = 1\n$$\n";
        let plan = prepare(body, &opts("t"));
        assert_eq!(
            plan.pieces(),
            &[
                Piece::Math {
                    tex: "\\frac{a}{b}".into(),
                    display: true
                },
                Piece::Math {
                    tex: "x = 1".into(),
                    display: true
                },
                Piece::Math {
                    tex: "e^{i\\pi}".into(),
                    display: false
                },
            ]
        );
        let ml = |s: &str| Ok(format!("<math>{s}</math>"));
        let html = plan.finish(&[ml("A"), ml("B"), ml("C")]);
        assert!(html.contains("<div class=\"math-block\"><math>A</math></div>"));
        assert!(html.contains("<div class=\"math-block\"><math>B</math></div>"));
        assert!(html.contains("文中の <math>C</math> です。"));
    }

    #[test]
    fn 金額やシェルの変数は数式にしない() {
        let plan = prepare("$5 と $10 です。$HOMEと$PATH も。", &opts("t"));
        assert!(plan.pieces().is_empty());
        // 閉じの無い複数行の $$ は、数式にしない
        assert!(prepare("$$\nx = 1\n", &opts("t")).pieces().is_empty());
        // `$$式$$ に続く文` は行の数式にしない
        assert!(prepare("$$a$$ と続く", &opts("t")).pieces().is_empty());
    }

    #[test]
    fn コードの中の式と画像とリンクは変えない() {
        let plan = prepare("`$x$` と `![a](images/a.png)` と `[[l]]`", &opts("t"));
        assert!(plan.pieces().is_empty());
        let html = plan.finish(&[]);
        assert!(html.contains("<code>$x$</code>"));
        assert!(html.contains("<code>![a](images/a.png)</code>"));
        assert!(html.contains("<code>[[l]]</code>"));
    }

    #[test]
    fn 式を描けなかったときは式の文字を出す() {
        let plan = prepare("$a<b$ と\n\n$$c$$", &opts("t"));
        let html = plan.finish(&[Err("x".into()), Err("y".into())]);
        assert!(html.contains("<span class=\"math-error\" title=\"x\">c</span>"));
        assert!(html.contains("a&lt;b"));
    }

    #[test]
    fn 画像は埋め込み_見つからなければ印を出す() {
        let dir = std::env::temp_dir().join(format!("jade-export-img-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("images")).unwrap();
        std::fs::write(dir.join("images").join("a.png"), [0x89, b'P', b'N', b'G']).unwrap();
        let body = "![図の説明|300](images/a.png)\n\n![](images/ない.png)\n\n![[a.png]]";
        let mut o = opts("t");
        o.image_dirs = Some((&dir, Some(&dir)));
        let html = build(body, &o, &[]);
        assert!(html.contains(
            "<img src=\"data:image/png;base64,iVBORw==\" alt=\"図の説明\" width=\"300\">"
        ));
        assert!(html.contains("[画像が見つかりません: ない.png]"));
        // ![[名前]] の画像も埋め込む
        assert_eq!(html.matches("data:image/png;base64,").count(), 2);
        // フォルダが分からなければ、全部「見つかりません」
        let html = plain("![x](images/a.png)");
        assert!(html.contains("[画像が見つかりません: a.png]"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ネットの画像は埋め込まず書いたまま() {
        let html = plain("![x](https://example.com/a.png)");
        assert!(html.contains("https://example.com/a.png"));
        assert!(!html.contains("data:image"));
    }

    #[test]
    fn コールアウトは枠にし_折りたたみは_details_にする() {
        let html = plain(
            "> [!TIP] 覚え書き\n> 本文です\n\n> [!NOTE]-\n> 閉じる\n\n> [!WARNING]+ 開く\n> x",
        );
        assert!(html.contains("<div class=\"callout callout-tip\"><div class=\"callout-title\">💡 覚え書き</div><p>本文です"));
        // 題が無ければ種類の名前
        assert!(html.contains("<details class=\"callout callout-note\"><summary class=\"callout-title\">📝 メモ</summary>"));
        assert!(html.contains("<details class=\"callout callout-warning\" open=\"\">"));
        // 紙に出すときは、閉じるものも開く
        let mut o = opts("t");
        o.for_paper = true;
        let paper = build("> [!NOTE]- 題\n> 中身", &o, &[]);
        assert!(paper.contains("<details class=\"callout callout-note\" open=\"\">"));
    }

    #[test]
    fn タグは札にし_コードとリンクの中は除く() {
        let html = plain("#日本語 と #tag/sub、`#code` と [#link](x) と #123 と #fff");
        assert!(html.contains("<span class=\"tag\">#日本語</span>"));
        assert!(html.contains("<span class=\"tag\">#tag/sub</span>"));
        assert!(html.contains("<code>#code</code>"));
        assert!(!html.contains("<span class=\"tag\">#link"));
        assert!(
            !html.contains("<span class=\"tag\">#123")
                && !html.contains("<span class=\"tag\">#fff")
        );
    }

    /// HTML にした後の文字（`&amp;` など）でタグを切らない。Electron 版は `&amp;` をタグの字に数える（exporthtml.js 96 行）。
    /// `<` `>` `"` `'` はタグの字ではないので、その前で切る（R100）
    #[test]
    fn 出力で_アンパサンドを含むタグも1つの札にする() {
        let html = plain("#a&b と #c<d と #e\"f と #g'h");
        assert!(
            html.contains("<span class=\"tag\">#a&amp;b</span> と"),
            "{html}"
        );
        assert!(!html.contains("</span>;b"), "{html}");
        assert!(
            html.contains("<span class=\"tag\">#c</span>&lt;d"),
            "{html}"
        );
        assert!(html.contains("<span class=\"tag\">#e</span>"), "{html}");
        assert!(html.contains("<span class=\"tag\">#g</span>"), "{html}");
    }

    #[test]
    fn 本文の_html_は無害化し_図と画像は崩さない() {
        let body = "<script>alert(1)</script><p onclick=\"x()\" style=\"color:red\">赤</p>\n<a href=\"javascript:alert(1)\">x</a>\n\n```mermaid\nA-->B\n```";
        let plan = prepare(body, &opts("t"));
        let html = plan.finish(&[Ok("<svg onload=\"y\"><style>.a{}</style></svg>".into())]);
        assert!(!html.contains("alert(1)"));
        assert!(!html.contains("onclick"));
        assert!(!html.contains("javascript:"));
        // style 属性は残す（出力向けの規則）
        assert!(html.contains("style=\"color:red\""));
        // アプリが作った SVG は、無害化の対象にしない
        assert!(html.contains("<svg onload=\"y\"><style>.a{}</style></svg>"));
    }

    #[test]
    fn 本文の_svg_と_math_は出力に入れ_中の_script_は消す() {
        let html = plain(
            "<svg viewBox=\"0 0 2 2\"><circle r=\"1\"/><script>alert(1)</script></svg>\n\n<math><mi>x</mi></math>",
        );
        assert!(
            html.contains("<svg viewBox=\"0 0 2 2\"><circle r=\"1\"></circle></svg>"),
            "{html}"
        );
        assert!(html.contains("<math><mi>x</mi></math>"), "{html}");
        assert!(!html.contains("alert(1)"));
    }

    #[test]
    fn 紙に出すときは外のものを読み込まない決まりを付ける() {
        let mut o = opts("t");
        assert!(!build("x", &o, &[]).contains("Content-Security-Policy"));
        o.for_paper = true;
        let html = build("x", &o, &[]);
        assert!(html.contains("default-src 'none'"));
        assert!(html.contains("img-src data:"));
    }

    // ---- Electron 版 test/renderer/tests.js の「出力:」の節と同じ入出力 ----

    #[test]
    fn script_と_on_属性と_javascript_を取り除く() {
        let html = plain(
            "<div><script>alert(1)</script><img src=\"x\" onerror=\"alert(2)\"><a href=\"javascript:alert(3)\">x</a></div>\n\n本文",
        );
        assert!(!html.to_lowercase().contains("<script"));
        assert!(!html.contains("onerror"));
        assert!(!html.contains("javascript:"));
        assert!(html.contains("本文"));
    }

    #[test]
    fn ローカルのファイルへのリンクは_href_を残す() {
        let html = plain(
            r"[仕様書](D:\work\spec.xlsx) [手順](file:///D:/docs/a.pdf) [悪い](javascript:alert(1))",
        );
        // Markdown の変換は `\` を `%5C` にする。どちらの形でも、ドライブのパスの href が残る
        assert!(
            html.contains("<a href=\"D:%5Cwork%5Cspec.xlsx\"")
                || html.contains(r#"<a href="D:\work\spec.xlsx""#),
            "{html}"
        );
        assert!(html.contains("href=\"file:///D:/docs/a.pdf\""));
        assert!(!html.contains("javascript:"));
    }

    #[test]
    fn 数式に続く文と変数は数式にしない() {
        // 数式は、最後の複数行の `$$` だけ
        let plan = prepare("$$x$$ はこう書く\n\n$HOMEと$PATH\n\n$$\ny\n$$", &opts("t"));
        assert_eq!(plan.pieces().len(), 1);
        let html = plan.finish(&[Ok("<math></math>".into())]);
        assert!(html.contains("$HOMEと$PATH"));
        assert_eq!(html.matches("<math").count(), 1);
    }

    #[test]
    fn 数式は_mathml_の囲みで出し_金額は数式にしない() {
        let plan = prepare(
            "式 $x^2$ と\n\n$$\n\\frac{a}{b}\n$$\n\n価格 $5 と $10",
            &opts("t"),
        );
        assert_eq!(plan.pieces().len(), 2);
        let html = plan.finish(&[Ok("<math>A</math>".into()), Ok("<math>B</math>".into())]);
        assert_eq!(html.matches("<math").count(), 2);
        assert!(html.contains("class=\"math-block\""));
        assert!(html.contains("価格 $5 と $10"));
    }

    #[test]
    fn コールアウトとタグとコードの中の式() {
        let html = plain("> [!WARNING] 注意\n> 本文\n\n#タグ\n\n```js\nconst a = \"$x$\";\n```");
        assert!(html.contains("callout-warning"));
        assert!(html.contains("<span class=\"tag\">#タグ</span>"));
        assert!(html.contains("const a = \"$x$\";"));
        assert!(!html.contains("<math"));
    }

    #[test]
    fn 相対パスと_wiki_形式の画像は探し_見つからなければ知らせる() {
        let html = plain(
            "![b](assets/b.png) と ![[w.png|50]] と ![[メモ]] と ![u](https://example.com/u.png)",
        );
        assert!(
            html.contains("[画像が見つかりません: assets/b.png]"),
            "{html}"
        );
        assert!(html.contains("[画像が見つかりません: [[w.png]]]"), "{html}");
        // `![[w.png]]` はメモへのリンクの文字にならない。画像でない `![[メモ]]` だけがリンクの文字になる
        assert_eq!(html.matches("class=\"wikilink\"").count(), 1);
        assert!(html.contains("https://example.com/u.png"));
    }

    #[test]
    fn 数字だけと色コードの形はタグの札にしない() {
        let html = plain("色は #fff と #cafe と #1 と #手順 と #coffee");
        let tags: Vec<&str> = html
            .split("<span class=\"tag\">#")
            .skip(1)
            .map(|s| s.split('<').next().unwrap_or(""))
            .collect();
        assert_eq!(tags, ["手順", "coffee"]);
    }

    #[test]
    fn チェックリスト() {
        let html = plain("- [x] 済\n- [ ] 未");
        assert!(html.contains("<input"));
        assert!(html.contains("checked"));
    }

    #[test]
    fn 脚注を番号付きのリンクと_末尾の一覧にする() {
        // Electron 版 tests.js「出力: 脚注を番号付きのリンクと、末尾の一覧にする」
        let html = plain("A[^b] と C[^a] と 再び[^b]\n\n[^a]: 説明 a\n[^b]: 説明 **b**");
        assert!(
            html.contains("<a href=\"#fn-1\" id=\"fnref-1\">1</a>"),
            "{html}"
        );
        assert!(html.contains("<a href=\"#fn-2\" id=\"fnref-2\">2</a>"));
        // 2 回目の参照は id なし
        assert!(html.contains("<sup class=\"fn-ref\"><a href=\"#fn-1\">1</a></sup>"));
        let list = &html[html.find("<section class=\"footnotes\">").expect("一覧")..];
        assert!(list.find("説明 <strong>b</strong>") < list.find("説明 a"));
        assert!(list.contains("<li id=\"fn-1\">説明 <strong>b</strong> <a href=\"#fnref-1\" class=\"fn-back\">↩</a></li>"));
    }

    #[test]
    fn 説明の無い脚注はその旨を出し_参照されない説明も載せる() {
        let html = plain("本文[^x]");
        assert!(html.contains("（脚注「x」の説明がありません）"));
        let html = plain("本文\n\n[^z]: 使われない説明");
        assert!(html.contains("<li id=\"fn-1\">使われない説明 "));
        assert!(!html.contains("[^z]"));
    }

    #[test]
    fn 脚注の説明は字下げで続き_行頭の記号を見出しにしない() {
        let html = plain("本文[^a]\n[^a]: # 一行目\n  二行目\n続きの段落");
        assert!(html.contains("<li id=\"fn-1\"># 一行目 二行目 "), "{html}");
        // 説明の前後は、別の段落になる
        assert!(html.contains("<p>続きの段落</p>"), "{html}");
        // コードの中の脚注は、そのまま
        let html = plain("`[^a]`\n\n```\n[^a]: x\n```");
        assert!(html.contains("<code>[^a]</code>") && html.contains("[^a]: x"));
        assert!(!html.contains("<section class=\"footnotes\">"));
    }

    // ---- Electron 版との突き合わせ ----

    /// 比べるために HTML をそろえる。タグの前後の空白（改行の位置の違い）を除き、タグの属性を名前の順に並べる
    fn normalize(html: &str) -> String {
        static SPACE: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r">\s+|\s+<").expect("固定の正規表現"));
        static TAG: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r#"<([a-zA-Z][^\s>/]*)((?:\s+[^\s=>/]+(?:="[^"]*")?)*)\s*/?>"#)
                .expect("固定の正規表現")
        });
        static ATTR: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r#"[^\s=]+(?:="[^"]*")?"#).expect("固定の正規表現"));
        let html = SPACE.replace_all(html.trim(), |c: &regex::Captures| {
            if c[0].starts_with('>') { ">" } else { "<" }.to_owned()
        });
        TAG.replace_all(&html, |c: &regex::Captures| {
            let mut attrs: Vec<&str> = ATTR.find_iter(&c[2]).map(|m| m.as_str()).collect();
            attrs.sort_unstable();
            let attrs: String = attrs.iter().map(|a| format!(" {a}")).collect();
            format!("<{}{attrs}>", &c[1])
        })
        .into_owned()
    }

    #[test]
    fn 見本のメモの出力は_electron_版と同じ() {
        // electron.html は Electron 版の toHtml（本文の部分）の結果。testdata/export/electron/ の道具で作り直せる
        let sample = include_str!("../testdata/export/sample.md");
        let expected = include_str!("../testdata/export/electron.html");
        let html = plain(sample);
        let body_start = html.find("</h1>\n").expect("題") + "</h1>\n".len();
        let body_end = html.rfind("\n</body>").expect("本文の終わり");
        let (ours, theirs) = (normalize(&html[body_start..body_end]), normalize(expected));
        if ours != theirs {
            // 違いの最初の所を見せる
            let at = ours
                .char_indices()
                .zip(theirs.chars())
                .find(|((_, a), b)| a != b)
                .map_or(ours.len().min(theirs.len()), |((i, _), _)| i);
            let from = ours.floor_char_boundary(at.saturating_sub(80));
            panic!(
                "jade-rs: {}\nElectron: {}",
                &ours[from..ours.ceil_char_boundary((at + 120).min(ours.len()))],
                &theirs[theirs.floor_char_boundary(from.min(theirs.len()))
                    ..theirs.ceil_char_boundary((at + 120).min(theirs.len()))]
            );
        }
    }

    #[test]
    fn 自動リンクは句読点と閉じていない括弧を外す() {
        let html = plain(
            "(https://a.example/x_(y)) と https://a.example/b.. と www.b.example。 と u@c.example と !u@d.example",
        );
        assert!(
            html.contains("(<a href=\"https://a.example/x_(y)\">https://a.example/x_(y)</a>)"),
            "{html}"
        );
        assert!(html.contains("<a href=\"https://a.example/b\">https://a.example/b</a>.."));
        assert!(html.contains("<a href=\"http://www.b.example%E3%80%82\">www.b.example。</a>"));
        assert!(html.contains("<a href=\"mailto:u@c.example\">u@c.example</a>"));
        assert!(!html.contains("mailto:u@d.example"));
    }

    // 性質（Electron 版の test/renderer/properties.js の「タグ（性質）」。docs/parity-random.md）
    #[test]
    fn html_の出力で札にするタグは_編集画面でタグと見なすものと同じ() {
        // Markdown の書式にならない文字だけで作る（* _ などは強調になり、出力の文字が変わるため）。
        const PIECES: &[&str] = &[
            "a",
            "bc",
            "f0",
            "19",
            "あ",
            "漢",
            "#fff",
            "#cafe",
            "#bad",
            "#1",
            "#12",
            "#手順",
            "#a/b",
            "#coffee",
            "x#y",
            "#abcdef80",
            "#a&b",
            "（#括弧",
        ];
        jade_core::seeded::for_each_seed(0, 300, |r| {
            let text = (0..1 + r.below(8))
                .map(|_| *r.pick(PIECES))
                .collect::<Vec<_>>()
                .join(" ");
            let html = plain(&text);
            let exported: Vec<String> = html
                .split("<span class=\"tag\">#")
                .skip(1)
                .map(|s| s.split('<').next().unwrap_or("").replace("&amp;", "&"))
                .collect();
            let shown: Vec<String> = jade_core::tags::tag_ranges(&text)
                .into_iter()
                .map(|t| t.tag)
                .collect();
            (exported == shown).then_some(()).ok_or(format!(
                "{text:?}: 出力の札 {exported:?} / 編集画面のタグ {shown:?}"
            ))
        });
    }
}
