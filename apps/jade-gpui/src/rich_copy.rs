//! 書式付きコピー（GPUI に依存しない部分）。本文の選択を、Teams・Outlook・Word に貼れる HTML にする。
//! 変換は HTML の出力（export.rs）と同じ。貼り付け先は `<style>` とクラスを捨てることが多いので、
//! 見た目は要素ごとの `style` 属性に書き直し、Jade だけの要素（札・コールアウトの箱など）は、どこでも通る要素に替える。
//!
//! 流れ: `selection_markdown`（選択 → 変換できる Markdown）→ `export::prepare` → `Plan::clip_body` →
//! `style_fragment` → `cf_html`（クリップボードの「HTML Format」の形）

use std::cell::OnceCell;
use std::ops::Range;
use std::sync::LazyLock;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use jade_core::markdown::{CodeBlock, code_blocks};
use regex::Regex;

use crate::export::Plan;
use crate::webview::{Piece, SvgPng};

/// 選択の前に残った文字が、行の頭の記号（引用・箇条書き・チェック・見出し・コールアウトの種類）だけか。
/// ライブプレビューは記号を隠すので、見た目の行の頭から選ぶと、記号の後ろから選んだことになる
static ONLY_MARKS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^(?:\s|>|[-*+]\s|\d+[.)]\s|\[[ xX]\]\s|#{1,6}\s|\[!\w+\][+-]?)*(?:[-*+]|\d+[.)]|\[[ xX]\]|#{1,6})?$",
    )
    .expect("固定の正規表現")
});

fn line_start(body: &str, pos: usize) -> usize {
    body[..pos].rfind('\n').map_or(0, |i| i + 1)
}

fn line_end(body: &str, pos: usize) -> usize {
    body[pos..].find('\n').map_or(body.len(), |i| pos + i)
}

/// 行（頭の位置 `at`）が表の中なら、その表の見出しの行の頭と、区切りの行の末尾
fn table_head(body: &str, at: usize) -> Option<Range<usize>> {
    // 引用の中の表も同じに見る
    let line = |s: usize| body[s..line_end(body, s)].trim_start_matches([' ', '\t', '>']);
    if !line(at).contains('|') {
        return None;
    }
    // 自分が見出しの行なら、次の行が区切り
    let next = line_end(body, at) + 1;
    if next <= body.len() && crate::table::is_separator(line(next)) {
        return Some(at..line_end(body, next));
    }
    let mut s = at;
    loop {
        if s == 0 {
            return None;
        }
        let above = line_start(body, s - 1);
        if !line(above).contains('|') {
            return None;
        }
        if crate::table::is_separator(line(s)) {
            return Some(above..line_end(body, s));
        }
        s = above;
    }
}

/// 全部の行から、1 行目の字下げと同じ深さまでの空白を除く（入れ子の項目だけを選んだとき、字下げのコードと読まれないように）
fn dedent(text: &str) -> String {
    let lead = |l: &str| l.len() - l.trim_start_matches([' ', '\t']).len();
    let n = lead(text);
    if n == 0 {
        return text.to_owned();
    }
    text.split('\n')
        .map(|l| &l[n.min(lead(l))..])
        .collect::<Vec<_>>()
        .join("\n")
}

/// コードブロックの開きの行の、囲みの前（引用・字下げ・箇条書きの記号）と、囲みの記号
fn fence_of(open: &str) -> (&str, &str) {
    let at = open.find(['`', '~']).unwrap_or(open.len());
    let marks = &open[at..];
    let ch = marks.chars().next().unwrap_or('`');
    (
        &open[..at],
        &marks[..marks.len() - marks.trim_start_matches(ch).len()],
    )
}

/// コードの行の頭から、開きの行の囲みの前にあった引用の記号と字下げの分を除いた残りの位置
fn code_indent(line: &str, before: &str) -> usize {
    let mut at = 0;
    for mark in before.chars() {
        match line[at..].chars().next() {
            Some('>') if mark == '>' => at += 1,
            Some(' ' | '\t') if mark != '>' => at += 1,
            _ => break,
        }
    }
    at
}

/// 選んだ範囲 1 つを、それだけで変換できる Markdown にする。
/// - コードの途中で始まる・終わるなら、囲みを補う（囲みの片方だけが残ると、コードと外の文が入れ替わる）
/// - 表の途中から始まるなら、行の全体にして、見出しの行を足す（見出しが無いと表にならない）。1 つのセルの中だけなら、その文字だけ
/// - 行の頭の記号だけを選び残したなら、記号も入れる
fn one_selection(body: &str, r: Range<usize>) -> String {
    let (mut start, mut end) = (r.start, r.end);
    // 囲みの記号だけを選んだときは、囲みと読まれないように、文字にする
    let literal = |r: Range<usize>| body[r].replace('`', "\\`").replace('~', "\\~");
    let blocks = code_blocks(body);
    let open_end = |b: &CodeBlock| line_end(body, b.range.start);
    if let Some(b) = blocks
        .iter()
        .find(|b| b.range.start <= start && start <= b.range.end && end > b.range.start)
    {
        if end <= open_end(b) {
            return literal(start..end);
        }
        if start <= open_end(b) {
            start = b.range.start;
        } else {
            let (before, fence) = fence_of(&body[b.range.start..open_end(b)]);
            let code_end = end.min(b.content.end);
            let mut lines = Vec::new();
            let mut at = line_start(body, start);
            while start < code_end && at < code_end {
                let to = line_end(body, at);
                let from = (at + code_indent(&body[at..to], before)).max(start);
                let to_sel = to.min(code_end);
                lines.push(&body[from.min(to_sel)..to_sel]);
                at = to + 1;
            }
            let code = lines.join("\n");
            let code = (!code.trim().is_empty()).then(|| format!("{fence}\n{code}\n{fence}"));
            if end <= b.range.end {
                return code.unwrap_or_else(|| literal(start..end));
            }
            let rest = one_selection(body, b.range.end + 1..end);
            return match code {
                Some(code) if rest.trim().is_empty() => code,
                Some(code) => format!("{code}\n\n{rest}"),
                None => rest,
            };
        }
    }
    // コードの途中で終わるなら、囲みを閉じる。開きの囲みの行で終わるなら、囲みは入れない
    let mut close = String::new();
    if let Some(b) = blocks
        .iter()
        .find(|b| start <= b.range.start && b.range.start < end && end < b.range.end)
    {
        if end <= open_end(b) {
            end = b.range.start;
        } else {
            let (before, fence) = fence_of(&body[b.range.start..open_end(b)]);
            let before: String = before
                .chars()
                .map(|c| if matches!(c, '>' | '\t') { c } else { ' ' })
                .collect();
            end = end.min(b.content.end);
            let nl = if body[..end].ends_with('\n') {
                ""
            } else {
                "\n"
            };
            close = format!("{nl}{before}{fence}");
        }
    }
    let first = line_start(body, start);
    let mut head = "";
    if let Some(t) = table_head(body, first) {
        if !body[start..end].contains(['|', '\n']) {
            return body[start..end].to_owned();
        }
        if first > t.start {
            head = &body[t.clone()];
        }
        // 区切りの行から選んだときは、足した見出しの行と重ならないよう、次の行から
        start = first.max(if first > t.start { t.end } else { first });
    } else if ONLY_MARKS.is_match(&body[first..start]) {
        start = first;
    }
    // 終わりが表の途中なら、行の全体（見出しの行で終わるなら、区切りの行まで）
    if close.is_empty() && end > start && !body[..end].ends_with('\n') {
        let last = line_start(body, end);
        if let Some(t) = table_head(body, last) {
            end = line_end(body, end).max(t.end);
        }
    }
    let text = format!("{}{close}", &body[start..end.max(start)]);
    if head.is_empty() {
        dedent(&text)
    } else {
        dedent(&format!("{head}\n{}", text.trim_start_matches('\n')))
    }
}

/// 選んだ範囲（複数カーソルなら本文の順に並べた全部）を、変換できる Markdown にする
pub fn selection_markdown(body: &str, ranges: &[Range<usize>]) -> String {
    let parts: Vec<String> = ranges
        .iter()
        .map(|r| one_selection(body, r.clone()))
        .collect();
    // 矩形選択のように 1 行ずつなら行を並べ、複数の行の選択が混ざれば段落を分ける
    let sep = if parts.iter().any(|p| p.contains('\n')) {
        "\n\n"
    } else {
        "\n"
    };
    parts.join(sep)
}

/// 図だけを WebView2 に頼む（式は、MathML を貼れるアプリが少ないので、式の文字のまま入れる）。
/// 返すのは、`Plan::pieces` の番号と頼む部品
pub fn wanted(plan: &Plan) -> Vec<(usize, Piece)> {
    plan.pieces()
        .iter()
        .enumerate()
        .filter_map(|(i, p)| match p {
            Piece::Mermaid(code) => Some((i, Piece::Picture(code.clone()))),
            _ => None,
        })
        .collect()
}

/// できた図（`Plan::pieces` の番号と SVG）を入れて、貼り付ける HTML にする
pub fn finish(plan: Plan, svgs: &[(usize, String)]) -> String {
    let png = OnceCell::new();
    let body = plan.clip_body(|piece| {
        let (_, svg) = svgs.iter().find(|(i, _)| *i == piece)?;
        svg_img(png.get_or_init(SvgPng::new), svg)
    });
    style_fragment(&body, &png)
}

/// SVG を PNG の `<img>` にする（SVG の画像を貼れるアプリが少ないため）
fn svg_img(png: &SvgPng, svg: &str) -> Option<String> {
    match png.render(svg) {
        Ok((bytes, width)) => Some(format!(
            "<img src=\"data:image/png;base64,{}\" width=\"{width}\">",
            BASE64.encode(bytes)
        )),
        Err(why) => {
            crate::errlog::record("error", &why);
            None
        }
    }
}

// 地の色を付ける所は、字の色も付ける（貼り付け先が暗い配色でも読めるように）
const CELL: &str = "border:1px solid #d0d7de;padding:5px 12px;vertical-align:top";
const HEAD: &str = "border:1px solid #d0d7de;padding:5px 12px;background:#f6f8fa;color:#1f2328";
const PRE: &str =
    "font-family:Consolas,monospace;background:#f6f8fa;color:#1f2328;padding:12px 16px";
const CODE: &str = "font-family:Consolas,monospace;background:#f0f2f4;color:#1f2328";
const QUOTE: &str = "margin:1em 0;padding:0 1em;border-left:3px solid #d0d7de";

/// コールアウトの種類の色（export.rs の STYLE の --co と同じ）
fn callout_color(class: &str) -> &'static str {
    const COLORS: [(&str, &str); 4] = [
        ("callout-tip", "#2ea36b"),
        ("callout-important", "#9a6bd8"),
        ("callout-warning", "#c98a13"),
        ("callout-danger", "#d64541"),
    ];
    COLORS
        .iter()
        .find(|(k, _)| class.split(' ').any(|c| c == *k))
        .map_or("#4a8fe0", |(_, c)| c)
}

/// タグの終わり（`>` の次）。引用符の中の `>` は飛ばす
fn tag_end(html: &str, lt: usize) -> usize {
    let mut quote = None;
    for (i, b) in html.as_bytes()[lt..].iter().enumerate() {
        match (quote, b) {
            (None, b'"' | b'\'') => quote = Some(*b),
            (Some(q), b) if q == *b => quote = None,
            (None, b'>') => return lt + i + 1,
            _ => {}
        }
    }
    html.len()
}

/// タグの属性の値（無害化の後なので、値は二重引用符で囲まれている）
fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let mut at = 0;
    while let Some(i) = tag[at..].find(name).map(|i| at + i) {
        at = i + name.len();
        let before = tag[..i].ends_with(char::is_whitespace);
        if let Some(v) = tag[at..].strip_prefix("=\"")
            && before
        {
            return v.split('"').next();
        }
    }
    None
}

/// `style` の無いタグに、属性を足す（本文の HTML が自分で決めた見た目は変えない）
fn with_attrs(tag: &str, extra: &str) -> String {
    if attr(tag, "style").is_some() {
        return tag.to_owned();
    }
    let body = tag.trim_end_matches('>').trim_end_matches('/').trim_end();
    format!("{body} {extra}>")
}

/// 貼り付け先で開けるリンクか（メモへの相対パス・脚注の `#…` は、Jade の外では開けない）
fn opens_outside(href: &str) -> bool {
    ["http://", "https://", "mailto:", "file:", "ftp://"]
        .iter()
        .any(|s| {
            href.get(..s.len())
                .is_some_and(|h| h.eq_ignore_ascii_case(s))
        })
}

/// 開きのタグの替わりに出すもの
enum Open {
    /// 出す開きのタグと、閉じのタグ
    As(String, &'static str),
    /// そのまま（閉じも元のまま）
    Keep,
    /// 中ごと出さない
    Skip,
}

fn open_tag(name: &str, tag: &str, in_pre: bool) -> Open {
    let class = attr(tag, "class").unwrap_or_default();
    let is = |c: &str| class.split(' ').any(|x| x == c);
    let styled = |css: &str| with_attrs(tag, &format!("style=\"{css}\""));
    match name {
        "style" | "title" | "script" => Open::Skip,
        "div" | "details" if is("callout") => Open::As(
            format!(
                "<blockquote style=\"margin:1em 0;padding:4px 1em;border-left:4px solid {}\">",
                callout_color(class)
            ),
            "</blockquote>",
        ),
        "div" | "summary" if is("callout-title") => Open::As("<p><strong>".into(), "</strong></p>"),
        "a" if is("fn-back") => Open::Skip,
        "a" if !attr(tag, "href").is_some_and(opens_outside) => Open::As(String::new(), ""),
        "span" | "section" => Open::As(String::new(), ""),
        "table" => Open::As(
            with_attrs(
                tag,
                "border=\"1\" cellspacing=\"0\" cellpadding=\"6\" style=\"border-collapse:collapse\"",
            ),
            "</table>",
        ),
        "th" | "td" => {
            let align = match attr(tag, "align") {
                Some(a @ ("center" | "right" | "left")) => format!(";text-align:{a}"),
                _ if name == "th" => ";text-align:left".into(),
                _ => String::new(),
            };
            let (css, close) = if name == "th" {
                (HEAD, "</th>")
            } else {
                (CELL, "</td>")
            };
            Open::As(styled(&format!("{css}{align}")), close)
        }
        "pre" => Open::As(styled(PRE), "</pre>"),
        "code" if !in_pre => Open::As(styled(CODE), "</code>"),
        "blockquote" => Open::As(styled(QUOTE), "</blockquote>"),
        _ => Open::Keep,
    }
}

/// 出力の HTML（無害化の後）を、貼り付け先で形の残る HTML にする
fn style_fragment(html: &str, png: &OnceCell<SvgPng>) -> String {
    let mut out = String::with_capacity(html.len() + html.len() / 4);
    // 開いている要素の名前と、閉じで出す文字（None は中ごと出さない要素）
    let mut open: Vec<(&str, Option<String>)> = Vec::new();
    let mut at = 0;
    while at < html.len() {
        let skipping = open.iter().any(|(_, close)| close.is_none());
        // <style> などの中の `<` はタグではないので、閉じのタグまで飛ばす
        let next = match open.last() {
            Some((name @ ("style" | "script" | "title"), _)) => format!("</{name}"),
            _ => "<".to_owned(),
        };
        let lt = html[at..].find(&next).map_or(html.len(), |i| at + i);
        if !skipping {
            out.push_str(&html[at..lt]);
        }
        if lt == html.len() {
            break;
        }
        let gt = tag_end(html, lt);
        let tag = &html[lt..gt];
        at = gt;
        let closing = tag.starts_with("</");
        let name = tag
            .trim_start_matches(['<', '/'])
            .split(|c: char| !c.is_ascii_alphanumeric())
            .next()
            .unwrap_or_default();
        if closing {
            // 閉じの無い要素（<p> など）が残っていれば、一緒に閉じる
            let Some(i) = open.iter().rposition(|(n, _)| *n == name) else {
                continue;
            };
            for (_, close) in open.drain(i..).rev() {
                if !skipping {
                    out.push_str(&close.unwrap_or_default());
                }
            }
            continue;
        }
        match name {
            "br" | "hr" | "img" | "input" | "wbr" | "area" | "col" => {
                if skipping {
                    continue;
                }
                match name {
                    "input" if attr(tag, "type") == Some("checkbox") => {
                        out.push_str(if attr(tag, "checked").is_some() {
                            "☑ "
                        } else {
                            "☐ "
                        });
                    }
                    "input" => {}
                    "img" => out.push_str(&portable_img(tag, png)),
                    _ => out.push_str(tag),
                }
            }
            _ => {
                let in_pre = open.iter().any(|(n, _)| *n == "pre");
                let close = match open_tag(name, tag, in_pre) {
                    Open::Skip => None,
                    Open::As(tag, close) => {
                        if !skipping {
                            out.push_str(&tag);
                        }
                        Some(close.to_owned())
                    }
                    Open::Keep => {
                        if !skipping {
                            out.push_str(tag);
                        }
                        Some(format!("</{name}>"))
                    }
                };
                open.push((name, close));
            }
        }
    }
    out
}

/// SVG のファイルの画像は、PNG に替える（読めなければ元のまま）
fn portable_img(tag: &str, png: &OnceCell<SvgPng>) -> String {
    const SVG: &str = "data:image/svg+xml;base64,";
    let img = attr(tag, "src")
        .and_then(|s| s.strip_prefix(SVG))
        .and_then(|b| BASE64.decode(b).ok())
        .and_then(|b| String::from_utf8(b).ok())
        .and_then(|svg| svg_img(png.get_or_init(SvgPng::new), &svg));
    match (img, attr(tag, "width")) {
        // 本文で決めた幅は残す
        (Some(img), Some(w)) => match img.rfind(" width=") {
            Some(i) => format!("{} width=\"{w}\">", &img[..i]),
            None => img,
        },
        (Some(img), None) => img,
        (None, _) => tag.to_owned(),
    }
}

/// クリップボードの「HTML Format」の中身。頭の数は、UTF-8 のバイトの位置（桁をそろえるので、頭の長さは変わらない）
pub fn cf_html(fragment: &str) -> Vec<u8> {
    const OPEN: &str = "<html><head><meta charset=\"utf-8\"></head><body>\r\n<!--StartFragment-->";
    const CLOSE: &str = "<!--EndFragment-->\r\n</body></html>";
    let head = |html: usize, end: usize, from: usize, to: usize| {
        format!(
            "Version:0.9\r\nStartHTML:{html:010}\r\nEndHTML:{end:010}\r\nStartFragment:{from:010}\r\nEndFragment:{to:010}\r\n"
        )
    };
    let html = head(0, 0, 0, 0).len();
    let from = html + OPEN.len();
    let to = from + fragment.len();
    let end = to + CLOSE.len();
    let mut out = head(html, end, from, to).into_bytes();
    out.extend_from_slice(OPEN.as_bytes());
    out.extend_from_slice(fragment.as_bytes());
    out.extend_from_slice(CLOSE.as_bytes());
    out.push(0);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export::{Options, prepare};

    fn html(md: &str) -> String {
        let plan = prepare(
            md,
            &Options {
                title: "",
                mask_secrets: false,
                for_paper: false,
                image_dirs: None,
            },
        );
        finish(plan, &[])
    }

    /// `body` の中の `[` と `]` の代わりの印（«»）で囲んだ所を選んだときの Markdown
    fn picked(marked: &str) -> String {
        let start = marked.find('«').expect("選択の頭");
        let end = marked.find('»').expect("選択の尻") - '«'.len_utf8();
        let body = marked.replace(['«', '»'], "");
        one_selection(&body, start..end)
    }

    #[test]
    fn 表は罫線の付いた表になり_寄せ方も残る() {
        let h = html("| 名前 | 数 |\n| --- | --: |\n| a | 1 |");
        assert!(h.contains("<table border=\"1\""), "{h}");
        assert!(h.contains("border-collapse:collapse"), "{h}");
        assert_eq!(h.matches("<th ").count(), 2, "{h}");
        assert_eq!(h.matches("border:1px solid").count(), 4, "{h}");
        assert_eq!(h.matches("text-align:right").count(), 2, "{h}");
        assert!(h.contains("</table>"), "{h}");
    }

    #[test]
    fn 見出し_太字_コードは_そのままの要素で出る() {
        let h = html("## 手順\n\n**大事** と `ls`\n\n```bash\necho \"<a>\"\n```");
        assert!(h.contains("<h2>手順</h2>"), "{h}");
        assert!(h.contains("<strong>大事</strong>"), "{h}");
        assert!(h.contains(">ls</code>"), "{h}");
        // コードブロックの中の <code> には、行の中のコードの地を重ねない
        assert_eq!(h.matches(CODE).count(), 1, "{h}");
        assert!(h.contains("echo \"&lt;a&gt;\""), "{h}");
        // 紙の題・<style> は入れない
        assert!(!h.contains("doc-title") && !h.contains("<style"), "{h}");
    }

    #[test]
    fn jade_だけの要素は_どこでも通る形に替える() {
        let h = html(
            "- [x] 済\n- [ ] 未\n\n> [!WARNING] 注意\n> 中身\n\n[[手順|こちら]] #タグ [相対](../a.md) [外](https://example.com) 注[^1]\n\n[^1]: 説明",
        );
        assert!(
            h.contains("☑ ") && h.contains("☐ ") && !h.contains("<input"),
            "{h}"
        );
        assert!(h.contains("<blockquote") && h.contains("#c98a13"), "{h}");
        assert!(h.contains("<p><strong>⚠ 注意</strong></p>"), "{h}");
        assert!(h.contains("こちら #タグ 相対 "), "{h}");
        assert!(h.contains("href=\"https://example.com\""), "{h}");
        assert_eq!(h.matches("<a ").count(), 1, "{h}");
        assert!(
            h.contains("<sup class=\"fn-ref\">1</sup>") && !h.contains('↩'),
            "{h}"
        );
        assert!(!h.contains("<span") && !h.contains("<div"), "{h}");
    }

    #[test]
    fn 描けない図と式は_書いた文字で残る() {
        let h = html("```mermaid\ngraph TD\n A-->B\n```\n\n$x^2$");
        assert!(h.contains("graph TD\n A--&gt;B"), "{h}");
        assert!(h.contains("x^2") && !h.contains("描けません"), "{h}");
    }

    #[test]
    fn 図は_png_の画像になる() {
        let plan = prepare(
            "```mermaid\ngraph TD\n```",
            &Options {
                title: "",
                mask_secrets: false,
                for_paper: false,
                image_dirs: None,
            },
        );
        assert_eq!(wanted(&plan), [(0, Piece::Picture("graph TD".into()))]);
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="30" height="10"/>"#;
        let h = finish(plan, &[(0, svg.into())]);
        assert!(h.contains("<img src=\"data:image/png;base64,"), "{h}");
        assert!(h.contains("width=\"30\""), "{h}");
    }

    #[test]
    fn 本文の_html_のセルの結合は残し_script_は出さない() {
        let h = html("<table><tr><td colspan=\"2\">a</td></tr></table>\n\n<script>x()</script>");
        assert!(h.contains("colspan=\"2\"") && h.contains(CELL), "{h}");
        assert!(!h.contains("x()"), "{h}");
    }

    #[test]
    fn 行の頭の記号を選び残しても_見出しや箇条書きになる() {
        assert_eq!(picked("## «見出し\n本»文"), "## 見出し\n本");
        assert_eq!(picked("- [ ] «やる\n- [x] 済»"), "- [ ] やる\n- [x] 済");
        // 行の途中から選んだときは、選んだ文字だけ
        assert_eq!(picked("## 見«出し»"), "出し");
    }

    #[test]
    fn 入れ子の項目だけを選んでも_コードにならない() {
        let md = picked("- 親\n    - «子\n        - 孫»");
        assert_eq!(md, "- 子\n    - 孫");
        assert!(!html(&md).contains("<pre"));
    }

    #[test]
    fn コードの中の選択は_コードのまま() {
        assert_eq!(
            picked("```bash\nls\n«# 注\npwd»\n```\n後"),
            "```\n# 注\npwd\n```"
        );
        // 囲みの外まで選んだら、閉じの囲みが開きと読まれない
        let h = html(&picked("```bash\nls\n«pwd\n```\n\n# 後»"));
        assert!(h.contains("pwd") && h.contains("<h1>後</h1>"), "{h}");
    }

    #[test]
    fn 表の途中の選択は_行の全体に見出しの行を足す() {
        const T: &str = "| a | b |\n| --- | --- |\n";
        let whole = format!("{T}| 1 | 2 |\n| 3 | 4 |");
        assert_eq!(picked(&format!("{T}| «1 | 2 |\n| 3» | 4 |")), whole);
        assert_eq!(
            picked(&format!("前\n\n{T}| 1 | 2 |\n| 3 «| 4» |")),
            format!("{T}| 3 | 4 |")
        );
        // 表の前から、表の途中まで
        assert_eq!(
            picked("«前\n\n| a» | b |\n| --- | --- |\n| 1 | 2 |"),
            format!("前\n\n{}", T.trim_end())
        );
        // 区切りの行から選んでも、区切りの行が重ならない
        assert_eq!(
            picked("| a | b |\n«| --- | --- |\n| 1 | 2 |»"),
            format!("{T}| 1 | 2 |")
        );
        // 1 つのセルの中だけなら、その文字だけ
        assert_eq!(picked(&format!("{T}| «1» | 2 |")), "1");
        // コマンドの | は表と見なさない
        assert_eq!(picked("ls «| wc»"), "| wc");
    }

    #[test]
    fn 離れた選択は_本文の順に並べる() {
        assert_eq!(selection_markdown("あ\nい\nう", &[0..3, 8..11]), "あ\nう");
    }

    #[test]
    fn どこを選んでも_落ちず_字が欠けない() {
        // 中身の字だけに仮名を使う（囲み・表の記号は、補ったり省いたりする）
        let body = "# み\n\n- ま\n  - [ ] き\n\n| あ | む |\n|---|:-:|\n| い | `め` |\n\n> [!NOTE]- う\n> も\n> ```sh\n> え\n> ```\n> お\n\n- ```rust\n  か\n  ```\nや\n~~~\n\n| く |\n|-|\n~~~\nゆ";
        let kana = |c: &char| ('ぁ'..='ん').contains(c);
        let at: Vec<usize> = (0..=body.len())
            .filter(|i| body.is_char_boundary(*i))
            .collect();
        for (i, &s) in at.iter().enumerate() {
            for &e in &at[i..] {
                let md = one_selection(body, s..e);
                let mut rest = md.chars();
                for c in body[s..e].chars().filter(kana) {
                    assert!(
                        rest.any(|x| x == c),
                        "{c} が欠けた: {:?} → {md:?}",
                        &body[s..e]
                    );
                }
            }
        }
    }

    #[test]
    fn コードの途中までと離れた所を選んでも_後ろの文はコードにならない() {
        let body = "```sh\nls\npwd\n```\n\n# 後";
        let md = selection_markdown(body, &[0..8, body.len() - 5..body.len()]);
        assert!(html(&md).contains("<h1>後</h1>"), "{md}");
    }

    #[test]
    fn 囲みの途中で始まる_終わる選択でも_外の文とコードが入れ替わらない() {
        // 閉じの囲みの行から・コードの最後の行末から選ぶと、後ろの文だけ
        for marked in [
            "```\nls\n«```\n\n# 後»",
            "```\nls\n`«``\n\n# 後»",
            "```\nls«\n```\n\n# 後»",
        ] {
            let h = html(&picked(marked));
            assert!(
                h.contains("<h1>後</h1>") && !h.contains("<pre"),
                "{marked}: {h}"
            );
        }
        // 開きの囲みの途中からなら、囲みごと
        assert_eq!(picked("``«`sh\nls\n```»"), "```sh\nls\n```");
        // コードの途中までなら、囲みを閉じる（次の選択がコードにならない）
        assert_eq!(picked("«前\n```sh\nls»\npwd\n```"), "前\n```sh\nls\n```");
        assert_eq!(picked("«前\n```sh\nls\n`»``"), "前\n```sh\nls\n```");
        // 開きの囲みの行で終わるなら、囲みは入れない
        assert_eq!(picked("«前\n``»`sh\nls\n```").trim_end(), "前");
        // 囲みの記号だけを選んだら、その文字
        assert!(html(&picked("«```»sh\nls\n```")).contains("```"));
    }

    #[test]
    fn 引用の中のコードと表も_途中から選べる() {
        let md = picked("> ```\n> «ls\n> pwd\n> ```\n> 後»");
        assert_eq!(md, "```\nls\npwd\n```\n\n> 後");
        let h = html(&picked(
            "> | a | b |\n> | --- | --- |\n> | 1 | «2 |\n> | 3 | 4 |»",
        ));
        assert!(h.contains(">a</th>") && h.contains(">4</td>"), "{h}");
    }

    #[test]
    fn 字下げした表の途中から選んでも_表になる() {
        let h = html(&picked(
            "- 親\n\n    | a | b |\n    | --- | --- |\n    | 1 | «2 |\n    | 3 | 4 |»",
        ));
        assert!(h.contains(">a</th>") && h.contains(">4</td>"), "{h}");
    }

    #[test]
    fn style_の中の小なりで_後ろの本文が消えない() {
        let h = html("<style>/* a<b */ p{}</style>\n\n# 後ろの本文");
        assert!(h.contains("<h1>後ろの本文</h1>"), "{h}");
    }

    #[test]
    fn cf_html_の位置は_utf8_のバイトで合う() {
        let data = cf_html("<p>日本語</p>");
        let text = std::str::from_utf8(&data[..data.len() - 1]).expect("UTF-8");
        let pos = |k: &str| -> usize {
            let i = text.find(k).expect("頭の欄") + k.len();
            text[i..i + 10].parse().expect("数")
        };
        assert_eq!(
            &text[pos("StartFragment:")..pos("EndFragment:")],
            "<p>日本語</p>"
        );
        assert!(text[pos("StartHTML:")..].starts_with("<html>"));
        assert_eq!(pos("EndHTML:"), text.len());
    }
}
