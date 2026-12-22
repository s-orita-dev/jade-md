//! 本文の 1 行の見た目（行の種類ごとの文字の大きさ・書式・リンクの色・選択の地色）

use std::ops::Range;

use gpui::{Div, FontFallbacks, FontWeight, HighlightStyle, Pixels, div, prelude::*, px, rgba};

use crate::doc::{self, DocLine, LineKind, SpanKind};
use crate::inline::Inline;
use crate::shape::{FS_SM, FS_XS, Fs, FsCalc};
use crate::theme;
use crate::theme_table::{FONT_MONO, FONT_UI};

/// 文字の装飾 1 つ
#[derive(Clone)]
enum Deco {
    Inline(Inline),
    Color(gpui::Hsla),
    /// 下線（色。[[リンク]] は文字の色の 45%）
    Underline(gpui::Hsla),
    /// メモ内の検索に一致した所
    Found,
    /// メモ内の検索の今の一致（選択の色より前に出す）
    FoundCurrent,
    /// コードブロックの色付け
    Syntax(crate::highlight::Tok),
    /// {{変数}}（強調色の太字。地の札は render.rs の pills_canvas）
    Var,
    /// 引用の中の字（書式の色を当てず、引用の字の色。style.css 578 行の .tok-quote）
    QuoteText,
    /// 字の太さだけ
    Weight(FontWeight),
    /// 表示中の表のセルの中の書式（cell_highlights）
    Cell(Inline),
}

impl Deco {
    fn apply(self, style: &mut HighlightStyle) {
        match self {
            Deco::Syntax(t) => {
                style.color = Some(theme::syntax(t).into());
                // コメントは斜体（Electron 版と同じ）
                if t == crate::highlight::Tok::Comment {
                    style.font_style = Some(gpui::FontStyle::Italic);
                }
            }
            Deco::Color(c) => style.color = Some(c),
            Deco::QuoteText => style.color = Some(theme::muted().into()),
            Deco::Weight(w) => style.font_weight = Some(w),
            Deco::Cell(s) => match s {
                Inline::Bold => style.font_weight = Some(FontWeight::BOLD),
                Inline::Italic => style.font_style = Some(gpui::FontStyle::Italic),
                Inline::Strike => {
                    style.strikethrough = Some(gpui::StrikethroughStyle {
                        thickness: px(1.),
                        color: None,
                    })
                }
                Inline::Code => {
                    style.color = Some(rgba(theme::current().c.code_inline_text).into())
                }
                Inline::Link(_) => {
                    style.underline = Some(gpui::UnderlineStyle {
                        thickness: px(1.),
                        color: None,
                        wavy: false,
                    })
                }
                other => Deco::Inline(other).apply(style),
            },
            // {{変数}} は強調色の 600（style.css 816 行の .cm-var）
            Deco::Var => {
                style.color = Some(rgba(theme::md().accent).into());
                style.font_weight = Some(FontWeight::SEMIBOLD);
            }
            Deco::Underline(c) => {
                style.underline = Some(gpui::UnderlineStyle {
                    thickness: px(1.),
                    color: Some(c),
                    wavy: false,
                })
            }
            // 一致した所は --mark-bg の地に --mark-text の字、今の一致は橙の地（style.css 818・819 行）
            Deco::Found => {
                style.background_color = Some(theme::found().into());
                style.color = Some(theme::mark_text().into());
            }
            Deco::FoundCurrent => {
                style.background_color = Some(theme::found_current().into());
                style.color = Some(theme::found_current_text().into());
            }
            // 記号は、まわりの太字・斜体・見出しの太さを受けない（style.css 580 行の .tok-mark・589 行の .cm-md-mark）
            Deco::Inline(Inline::Marker) => {
                style.color = Some(rgba(theme::md().mark).into());
                style.font_weight = Some(FontWeight::NORMAL);
                style.font_style = Some(gpui::FontStyle::Normal);
            }
            // 太字は 600（style.css 574 行 .tok-strong）
            Deco::Inline(Inline::Bold) => {
                style.font_weight = Some(FontWeight::SEMIBOLD);
                style.color = Some(rgba(theme::md().strong).into());
            }
            Deco::Inline(Inline::Italic) => {
                style.font_style = Some(gpui::FontStyle::Italic);
                style.color = Some(rgba(theme::md().em).into());
            }
            Deco::Inline(Inline::Strike) => {
                style.color = Some(rgba(theme::md().strike).into());
                style.strikethrough = Some(gpui::StrikethroughStyle {
                    thickness: px(1.),
                    color: None,
                })
            }
            // 地は角丸の札として、文字の後ろに別に敷く（render.rs の pills_canvas。文字の装飾では角丸と余白を付けられない）
            Deco::Inline(Inline::Code) => style.color = Some(theme::code_text().into()),
            // 脚注の番号はリンクの色で（クリックで説明の行へ移る）
            Deco::Inline(Inline::Footnote(_)) => style.color = Some(theme::link()),
            // 行頭の説明の見出し [^名前]: は、リンクの色（style.css 635 行の .cm-fn-def-label）
            Deco::Inline(Inline::FootnoteDef) => style.color = Some(theme::link()),
            Deco::Inline(Inline::Link(_)) => {
                style.underline = Some(gpui::UnderlineStyle {
                    thickness: px(1.),
                    color: None,
                    wavy: false,
                })
            }
        }
    }
}

/// 記号を常に見せる設定のときだけ足す装飾（リンク・タグの色より後に並べ、それに勝たせる）。
/// - [[リンク先|表示名]]: `[[`・リンク先・`|`・`]]` は記号の色にし、見せる文字（表示名。無ければリンク先）だけをリンクの色に残す
///   （wikilink.js 41〜50 行。表示名は 1 つ目の `|` から 2 つ目の `|`（無ければ末尾）まで）
/// - リストの記号（`- `・`1. `・`- [ ] `）: 強調色（style.css 671 行の .cm-list-src-mark。記号の色より優先する）
fn always_mark_decos(line: &DocLine) -> Vec<(Range<usize>, Deco)> {
    let mut out = Vec::new();
    for s in &line.spans {
        let SpanKind::Wiki(_) = s.kind else { continue };
        let (start, end) = (s.range.start, s.range.end);
        let Some(inner) = line.text.get(start + 2..end.saturating_sub(2)) else {
            continue;
        };
        let (from, to) = match inner.find('|') {
            Some(bar) => {
                let to = inner[bar + 1..]
                    .find('|')
                    .map_or(end - 2, |b2| start + 2 + bar + 1 + b2);
                (start + 2 + bar + 1, to)
            }
            None => (start + 2, end - 2),
        };
        for r in [start..from, to..end] {
            if !r.is_empty() {
                out.push((r, Deco::Inline(Inline::Marker)));
            }
        }
    }
    if line.kind == LineKind::ListItem
        && let Some((kind, end)) = crate::editor::lists::mark(&line.text)
    {
        use crate::editor::lists::ListMark;
        let indent = line.text.len() - line.text.trim_start().len();
        let accent = Deco::Color(rgba(theme::md().accent).into());
        match kind {
            // 番号は補助の色（style.css 672 行の .cm-list-src-mark.ol）
            ListMark::Ordered(_) => out.push((indent..end, Deco::Color(theme::muted().into()))),
            // チェックリストの「[ ]」「[x]」は数の色（Electron 版は Lezer の Task の印を tok-number で色付けする）。
            // 前の「- 」は箇条書きと同じ強調色
            ListMark::Task(_) => {
                let open = line.text[indent..end].find('[').map_or(end, |i| indent + i);
                out.push((indent..open, accent));
                let number = crate::highlight::Tok::Number;
                out.push((open..end, Deco::Color(theme::syntax(number).into())));
            }
            ListMark::Bullet => out.push((indent..end, accent)),
        }
    }
    out
}

/// 引用の行の書式（style.css 578 行の .tok-quote。Electron 版は引用の中の字を tok-quote の span で包み、色を補助の色に決める）。
/// - 行頭の「>」は記号の色
/// - 太字・斜体・取り消し線・リンクの文字・URL は、書式の色ではなく引用の字の色（太字の太さ・斜体は残す）。
///   [文字](URL) の文字の下線は、リンクの色のまま（下線は外側の .cm-link の物）。[[メモ]] の外側の [ と ] も引用の字の色
///   （Electron 版は、外側の括弧が .cm-md-mark の中の .tok-quote、内側の括弧が .tok-mark）
/// - コールアウトの 1 行目の「[!NOTE]」は、「[」「]」が記号の色、「!NOTE」が引用の字の色・400
fn quote_decos(line: &DocLine) -> Vec<(Range<usize>, Deco)> {
    let mut out = Vec::new();
    if line.kind != LineKind::Quote {
        return out;
    }
    let text = &line.text;
    // 行頭の「>」（入れ子なら「> >」）
    let mut i = 0;
    for (at, c) in text.char_indices() {
        match c {
            '>' => out.push((at..at + 1, Deco::Inline(Inline::Marker))),
            ' ' | '\t' => {}
            _ => break,
        }
        i = at + c.len_utf8();
    }
    // コールアウトの「[!NOTE]」
    if let Some(head) = text[i..].strip_prefix("[!")
        && let Some(close) = head.find(']')
    {
        out.push((i..i + 1, Deco::Inline(Inline::Marker)));
        out.push((i + 1..i + 2 + close, Deco::QuoteText));
        out.push((i + 1..i + 2 + close, Deco::Weight(FontWeight::NORMAL)));
        out.push((i + 2 + close..i + 3 + close, Deco::Inline(Inline::Marker)));
    }
    for (r, s) in &line.inline {
        match s {
            Inline::Bold | Inline::Italic | Inline::Strike => {
                out.push((r.clone(), Deco::QuoteText));
            }
            Inline::Link(_) => {
                out.push((r.clone(), Deco::QuoteText));
                if !bare_url(line, r) {
                    out.push((r.clone(), Deco::Underline(theme::link())));
                }
            }
            _ => {}
        }
    }
    // [文字](URL) の URL（記号の「](」と「)」の間）
    for (r, s) in &line.inline {
        if *s == Inline::Marker
            && text[r.clone()].starts_with("](")
            && text[r.clone()].ends_with(')')
            && r.len() > 3
        {
            out.push((r.start + 2..r.end - 1, Deco::QuoteText));
        }
    }
    for s in &line.spans {
        match s.kind {
            SpanKind::Url(_) => out.push((s.range.clone(), Deco::QuoteText)),
            SpanKind::Wiki(_) if s.range.len() >= 4 => {
                let (a, b) = (s.range.start, s.range.end);
                out.push((a + 2..b - 2, Deco::QuoteText));
                out.push((a..a + 1, Deco::QuoteText));
                out.push((b - 1..b, Deco::QuoteText));
            }
            _ => {}
        }
    }
    out
}

/// 文の中にそのまま書いた URL か（[文字](URL) の文字ではない。前に記号の「[」が無い）
fn bare_url(line: &DocLine, r: &Range<usize>) -> bool {
    !line
        .inline
        .iter()
        .any(|(m, s)| *s == Inline::Marker && m.end == r.start)
}

/// 行の文字に付ける装飾（重ならない区間）。
/// `link_exists` は [[リンク]] の先があるか（無いものは薄く出す）、
/// `selected` は選択している範囲、`marked` は IME で変換中の範囲、`found` は検索の一致、`current` は今の一致
/// （どれも行の文字の中の位置）
pub fn line_highlights(
    line: &DocLine,
    link_exists: &dyn Fn(&str) -> bool,
    selected: &[Range<usize>],
    marked: Option<Range<usize>>,
    found: &[Range<usize>],
    current: Option<Range<usize>>,
) -> Vec<(Range<usize>, HighlightStyle)> {
    highlights(line, link_exists, selected, marked, found, current, false)
}

/// 表示中の表のセルの文字の装飾。Electron 版のセルは HTML の strong・em・s・code・a で描く（table.js の inlineHtml）ので、
/// 書式の色を当てない: 太字は 700 で字の色のまま、斜体・取り消し線も字の色、コードはテーマのコードの色（--code-inline-text）、
/// リンクは URL だけのものも下線（style.css 790 行の .cm-table-view code・a）。記号を常に見せる設定でも、記号は出さない
pub fn cell_highlights(
    line: &DocLine,
    link_exists: &dyn Fn(&str) -> bool,
    selected: &[Range<usize>],
) -> Vec<(Range<usize>, HighlightStyle)> {
    highlights(line, link_exists, selected, None, &[], None, true)
}

fn highlights(
    line: &DocLine,
    link_exists: &dyn Fn(&str) -> bool,
    selected: &[Range<usize>],
    marked: Option<Range<usize>>,
    found: &[Range<usize>],
    current: Option<Range<usize>>,
    cell: bool,
) -> Vec<(Range<usize>, HighlightStyle)> {
    // コードの色付け・行の中の書式（太字など）を先に、リンク・タグの色を後に並べる（後のものの色が勝つ）
    let mut decos: Vec<(Range<usize>, Deco)> = line
        .syntax
        .iter()
        .map(|(r, t)| (r.clone(), Deco::Syntax(*t)))
        .collect();
    decos.extend(
        line.inline
            .iter()
            // 文の中にそのまま書いた URL は下線を引かない（style.css 597 行の .cm-url。色はリンクの span で付ける）
            .filter(|(r, s)| cell || !matches!(s, Inline::Link(_)) || !bare_url(line, r))
            .map(|(r, s)| {
                let d = if cell {
                    Deco::Cell(s.clone())
                } else {
                    Deco::Inline(s.clone())
                };
                (r.clone(), d)
            }),
    );
    // 脚注の参照の「[^」「]」もリンクの色（style.css 634 行の .cm-fn-ref-src。記号を隠す行では隠れる）
    for (r, s) in &line.inline {
        if let Inline::Footnote(_) = s {
            for (m, k) in &line.inline {
                if *k == Inline::Marker && (m.end == r.start || m.start == r.end) {
                    decos.push((m.clone(), Deco::Color(theme::link())));
                }
            }
        }
    }
    // 見出しの行頭の「## 」も記号（記号を見せている行で、見出しの太さ・色にしない。style.css 580・589 行）
    if let LineKind::Heading(_) = line.kind {
        let hashes = line.text.len() - line.text.trim_start_matches('#').len();
        let spaces = line.text[hashes..].len() - line.text[hashes..].trim_start().len();
        if hashes > 0 {
            decos.push((0..hashes + spaces, Deco::Inline(Inline::Marker)));
        }
    }
    for s in &line.spans {
        let color = match &s.kind {
            SpanKind::Wiki(w) if link_exists(&w.target) => theme::link(),
            SpanKind::Wiki(_) => theme::link_missing(),

            SpanKind::Tag(_) => theme::tag(),
            SpanKind::Url(_) => theme::link(),
        };
        decos.push((s.range.clone(), Deco::Color(color)));
        // [[リンク]] は、文字の色の 45% の下線（style.css 601 行 .cm-wikilink。無いリンクの破線は GPUI に無いので実線）
        if let SpanKind::Wiki(_) = s.kind {
            let mut under = color;
            under.a *= 0.45;
            decos.push((s.range.clone(), Deco::Underline(under)));
        }
    }
    if crate::editor::preview::show_marks() && !cell {
        decos.extend(always_mark_decos(line));
    }
    decos.extend(quote_decos(line));
    decos.extend(
        crate::vars::var_ranges(&line.text)
            .into_iter()
            .map(|r| (r, Deco::Var)),
    );
    decos.extend(found.iter().map(|r| (r.clone(), Deco::Found)));
    decos.extend(current.map(|r| (r, Deco::FoundCurrent)));
    if let Some(m) = &marked {
        decos.push((
            m.clone(),
            Deco::Inline(Inline::Link(String::new())), // 下線だけを借りる
        ));
    }
    // 書式と選択の地色を、重ならない区間にまとめる（StyledText は重なった装飾を受け付けない）
    doc::merge_styles(&decos, selected)
        .into_iter()
        .map(|(range, covering, sel)| {
            let mut style = HighlightStyle::default();
            // 今の一致は選んだ状態でもあるが、選択の色ではなく橙で見せる（Electron 版は選択の層の上に一致の地を描く）
            let current = covering.iter().any(|d| matches!(d, Deco::FoundCurrent));
            for d in covering {
                d.apply(&mut style);
            }
            if sel && !current {
                style.background_color = Some(theme::selection().into());
            }
            (range, style)
        })
        .collect()
}

/// 本文の行の左右の余白（Electron 版の CodeMirror の .cm-line。左 6px・右 2px。style.css 545 行の説明）
pub const LINE_PAD_L: f32 = 6.;
pub const LINE_PAD_R: f32 = 2.;

/// 本文の紙の左右の余白（style.css 446 行 .e-page の padding: clamp(16px, 4%, 40px)）。`width` は編集欄の幅（px）。
/// タイトルも同じ余白の内側に置く（タイトルの左端と本文の左端をそろえる）
pub fn page_pad(width: f32) -> Pixels {
    px((width * 0.04).clamp(16., 40.))
}

/// 紙の左右の余白に、本文の幅（`page_width`）を抑えて真ん中に置くための空きを足したもの。
/// 題・行・図のどれも、この余白だけで置き場所と幅が決まる（ほかで幅を抑えたり寄せたりしない）
fn side_pad(width: f32, page_width: Option<f32>) -> Pixels {
    let spare = page_width.map_or(0., |w| (width - w).max(0.) / 2.);
    // 半端な画素に置くと、画面の倍率によって字の左の端がそろわないので、整数にする
    page_pad(width) + px(spare.floor())
}

/// 編集欄が描いた紙の余白。編集欄の幅は描いた後にしか分からないので、描くたびに測った幅を覚え、
/// 余白が前の描画と変わったら（開いた直後・分割・窓の大きさ）、もう一度描いてそろえる
#[derive(Default)]
pub struct PagePad {
    width: std::cell::Cell<f32>,
    page_width: std::cell::Cell<Option<f32>>,
}

impl PagePad {
    /// 測った幅 `width` で、前に描いた余白から変わるか
    pub fn stale(&self, width: f32) -> bool {
        side_pad(width, self.page_width.get()) != self.get()
    }

    /// 幅 `width`・本文の幅 `page_width` で描くことを覚え、その余白を返す
    pub fn observe(&self, width: f32, page_width: Option<f32>) -> Pixels {
        self.width.set(width);
        self.page_width.set(page_width);
        self.get()
    }

    /// 前に描いた余白（題とタグの欄を、本文の左端にそろえるのに使う）
    pub fn get(&self) -> Pixels {
        side_pad(self.width.get(), self.page_width.get())
    }
}

/// 行の入れ物（行の種類ごとの文字の大きさ・字体・地色）。中身は呼び出し側が入れる。
/// `zoom` は本文の倍率（1.0 が 100%）
pub fn line_container(kind: &LineKind, zoom: f32) -> Div {
    let size = |base: f32| px(base * zoom);
    let row = div()
        .w_full()
        .pl(px(LINE_PAD_L))
        .pr(px(LINE_PAD_R))
        .text_size(size(14.));
    match kind {
        LineKind::Heading(level) => {
            let (em, top, bottom) = heading_em(*level);
            let font = 14. * em;
            // 帳面の大見出し・中見出しは、下に点の罫を引く分だけ 10px 広げる（themes.css 422 行）
            let rule = if *level <= 2 && theme::current().key == "ledger" {
                10.
            } else {
                0.
            };
            row.pt(size(font * top))
                .pb(size(font * bottom) + px(rule))
                .text_size(size(font))
                .line_height(gpui::relative(HEADING_LINE_HEIGHT))
                .font_weight(weight_title())
                .text_color(rgba(theme::md().heading))
        }
        // 本文の .88 倍の等幅、行の高さ 1.6、左右 14px（style.css 731 行 .cm-codeblock）。箱の線と地は render.rs の code_box
        LineKind::Fence | LineKind::Code => row
            .font_mono()
            .text_size(size(14. * 0.88))
            .line_height(gpui::relative(1.6))
            .pl(px(14.))
            .pr(px(14.))
            // 囲みの行は記号の色（Electron 版は囲みの記号も言語の名前も .tok-mark。style.css 588 行）
            .when(*kind == LineKind::Fence, |d| {
                d.text_color(rgba(theme::md().mark))
            }),
        LineKind::Quote => row.text_color(theme::muted()),
        // 区切り線の記号（カーソルのある行・記号を常に見せる設定で見える）は記号の色（livepreview.js の
        // contentSeparator → .tok-mark、style.css 588 行）。線は render.rs の rule_line で引く
        LineKind::Rule => row.text_color(rgba(theme::md().mark)),
        // 上下の余白はリストの行だけ（style.css 656 行 .cm-list-line の padding .08em）。段落・空行には付けない
        LineKind::ListItem => row.py(size(14. * 0.08)),
        LineKind::Text | LineKind::Blank => row,
    }
}

/// 記号のまま出す表の行の字体（style.css 725 行 .cm-line.cm-table。全角がちょうど半角 2 字分になる字体だけで出し、
/// 縦線をそろえる。tableedit.js の TABLE_FONT と同じ）。無ければ等幅の字体
pub const TABLE_FONT: [&str; 3] = ["BIZ UDGothic", "MS Gothic", FONT_MONO[0]];

/// 記号のまま出す表の行の文字は、本文の何倍か（style.css 725 行 .cm-line.cm-table の font-size: .9em）
pub const TABLE_EM: f32 = 0.9;

/// 記号のまま出す表の行（カーソルが表の中・「Markdown で編集」）: 等幅の字体・本文の .9 倍で、折り返さない
/// （折り返すと縦線がずれる。style.css 725 行）。はみ出した分は隠し、render.rs の table_shift で横にずらして見せる
pub fn table_source_row(row: Div, zoom: f32) -> Div {
    with_fonts(row, &TABLE_FONT)
        .text_size(px(14. * TABLE_EM * zoom))
        .whitespace_nowrap()
        .overflow_hidden()
}

/// 脚注の説明の行（行頭が [^名前]:）は、.92 倍の補助の色（style.css 636 行の .cm-line.cm-fn-def）
pub fn footnote_def_line(row: Div, line: &DocLine, zoom: f32) -> Div {
    if line.inline.iter().any(|(_, s)| *s == Inline::FootnoteDef) {
        row.text_size(px(14. * 0.92 * zoom))
            .text_color(theme::muted())
    } else {
        row
    }
}

/// 見出しの文字は本文の何倍か、上下の余白はその見出しの文字の何倍か（style.css 565〜572 行 .cm-h1〜6）
pub fn heading_em(level: u8) -> (f32, f32, f32) {
    match level {
        1 => (1.7, 0.6, 0.1),
        2 => (1.4, 0.55, 0.),
        3 => (1.18, 0.4, 0.),
        _ => (1.05, 0.3, 0.),
    }
}

/// 見出しの行の高さ（文字の大きさの倍率。style.css 565 行 .cm-h）
pub const HEADING_LINE_HEIGHT: f32 = 1.4;

/// 見出しとタイトルの太さ（テーマの --weight-title。帳面だけ 700）
pub fn weight_title() -> FontWeight {
    FontWeight(theme::current().weight_title.into())
}

/// 一覧のフォルダ名の太さ（テーマの --weight-folder。themes.css 28 行は 400、帳面は 227 行で 700）。
/// ルートの名前も同じ（style.css 125 行の .fname が、164 行の li.folder.rootdir の 600 より優先する）
pub fn weight_folder() -> FontWeight {
    weight_folder_of(theme::current().key)
}

fn weight_folder_of(theme_key: &str) -> FontWeight {
    if theme_key == "ledger" {
        FontWeight::BOLD
    } else {
        FontWeight::NORMAL
    }
}

// ---------- 文字の設定（設定画面の「本文」「外観」。prefs.rs の値から set_text_prefs で入れる） ----------

/// 文字の設定（Electron 版と同じ大きさにする）
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextPrefs {
    /// 本文の文字の割合（Electron 版の docSize ÷ line_container の本文の 14px。見出し・コードも同じ割合で変える）
    pub doc_scale: f32,
    /// タイトルの文字の大きさ（Electron 版の titleSize）
    pub title_px: f32,
    /// 画面の文字の大きさ（Electron 版の uiSize）
    pub ui_px: f32,
    /// 行の高さ（文字の大きさに対する倍率。Electron 版の lineHeight）
    pub line_height: f32,
    /// 本文の幅の上限（None は編集欄の幅いっぱい = Electron 版の pageFit）
    pub page_width: Option<f32>,
}

impl Default for TextPrefs {
    /// 設定が無いとき（Electron 版の既定値と同じ）
    fn default() -> Self {
        Self::from_values(16.0, 28.0, 14.0, 1.8, 780.0, false)
    }
}

impl TextPrefs {
    /// Electron 版の設定の値から作る（範囲の外の値は、設定画面の範囲に収める）
    pub fn from_values(
        doc_size: f64,
        title_size: f64,
        ui_size: f64,
        line_height: f64,
        page_width: f64,
        page_fit: bool,
    ) -> Self {
        Self {
            doc_scale: (doc_size.clamp(12.0, 22.0) / 14.0) as f32,
            title_px: title_size.clamp(18.0, 40.0) as f32,
            ui_px: ui_size.clamp(12.0, 17.0) as f32,
            line_height: line_height.clamp(1.2, 2.6) as f32,
            page_width: (!page_fit).then_some(page_width.clamp(600.0, 1600.0) as f32),
        }
    }
}

static TEXT_PREFS: std::sync::RwLock<Option<TextPrefs>> = std::sync::RwLock::new(None);

/// 文字の設定を入れる（起動時と、設定画面で変えたとき）
pub fn set_text_prefs(p: TextPrefs) {
    *TEXT_PREFS.write().unwrap_or_else(|e| e.into_inner()) = Some(p);
}

/// 窓の根の字の作り（テーマの字体・設定の「画面の文字サイズ」・字の色）。
/// 根の外で描く物（運ぶ札。app/mod.rs の drag_ghost）と、別の窓の根（書き留め窓）も、これを通して同じ字にする
pub fn root_text<E: Styled>(el: E) -> E {
    theme::ui_font(el)
        .text_size(px(text_prefs().ui_px))
        .text_color(theme::text())
}

/// 今の文字の設定
pub fn text_prefs() -> TextPrefs {
    TEXT_PREFS
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .unwrap_or_default()
}

// ---------- 文字の段（themes.css の --fs-*。画面の文字サイズ・本文・タイトルの設定に付いてくる） ----------

/// 画面の文字（--fs-ui。設定の「画面の文字サイズ」）
pub fn fs_ui() -> Pixels {
    px(text_prefs().ui_px)
}
/// 画面の小さい文字（--fs-xs。件数・補足・欄の見出し。下限 12px）
pub fn fs_xs() -> Pixels {
    fs_calc(FS_XS)
}
/// 画面のやや小さい文字（--fs-sm。下限 12px）
pub fn fs_sm() -> Pixels {
    fs_calc(FS_SM)
}
/// メモのタイトル（--fs-title）
pub fn fs_title() -> Pixels {
    px(text_prefs().title_px)
}
/// 本文（--fs-doc）
pub fn fs_doc() -> Pixels {
    px(text_prefs().doc_scale * 14.0)
}

/// 文字の段から決まる寸法（shapes_gen.rs の FsCalc。max(min, 段 × k + add)）
pub fn fs_calc(c: FsCalc) -> Pixels {
    px(calc_px(c, text_prefs().ui_px))
}

/// `ui` は --fs-ui の px。--fs-xs は --fs-ui の式なので、元をたどって計算する
fn calc_px(c: FsCalc, ui: f32) -> f32 {
    let base = match c.base {
        Fs::Xs => calc_px(FS_XS, ui),
        Fs::Ui => ui,
    };
    (base * c.k + c.add).max(c.min)
}

/// 字体と影を、鎖で付ける（GPUI の Styled に足す）
pub trait JadeStyled: Styled + Sized {
    /// 等幅の字体（--font-mono の並び。先頭が無ければ次の字体）
    fn font_mono(self) -> Self {
        with_fonts(self, &FONT_MONO)
    }
    /// 画面の字体（--font-ui の並び）
    fn font_ui(self) -> Self {
        with_fonts(self, &FONT_UI)
    }
    /// 浮く物（メニュー・パレット・ダイアログ）の影（テーマの --shadow。帳面はぼかさない影）
    fn float_shadow(self) -> Self {
        self.shadow(theme::shadow())
    }
}

impl<E: Styled> JadeStyled for E {}

pub fn with_fonts<E: Styled>(mut el: E, fonts: &[&'static str]) -> E {
    let style = el.text_style().get_or_insert_with(Default::default);
    style.font_family = Some(fonts[0].into());
    style.font_fallbacks = Some(FontFallbacks::from_fonts(
        fonts[1..].iter().map(|f| f.to_string()).collect(),
    ));
    el
}

/// 本文の倍率の範囲と刻み（Electron 版と同じく 50〜200%）
/// 共有モード中の本文の倍率の既定（ウェブ会議の相手の画面では、文字が小さく見えるため。zoom.js 12 行）
pub const SHARE_ZOOM: f32 = 1.5;
pub const ZOOM_MIN: f32 = 0.5;
pub const ZOOM_MAX: f32 = 2.0;
pub const ZOOM_STEP: f32 = 0.1;

/// 倍率を 1 段変える（`dir` が正なら拡大、負なら縮小）。10% 刻みにそろえる
pub fn step_zoom(zoom: f32, dir: i32) -> f32 {
    let next = ((zoom / ZOOM_STEP).round() + dir as f32) * ZOOM_STEP;
    next.clamp(ZOOM_MIN, ZOOM_MAX)
}

/// ホイールの 1 行の量（ピクセル）。Chromium が Windows のホイールの「行」を deltaY に直す量（100/3px）と同じにする。
/// Windows の既定の 1 目盛り（3 行）が 100 になる
pub const WHEEL_LINE_PX: f32 = 100. / 3.;

/// Ctrl+ホイールで 1 段変えるのに要る、ためた量（ピクセル。ホイール半目盛り。zoom.js 61 行）
const WHEEL_ZOOM_PX: f32 = 50.;

/// Ctrl+ホイールの量をためて、変える段（1・0・-1。上へ回すと正 = 拡大）を返す。
/// Electron 版（zoom.js 58〜75 行）と同じく、半目盛り分たまったら 1 段だけ変え、ためた量を捨てる。
/// タッチパッドのピンチは小さな量を何度も送るので、たまるまで変えない。速く回して 1 回に何目盛りも届いても 1 段
pub fn wheel_zoom_steps(acc: &mut f32, dy: f32) -> i32 {
    *acc += dy;
    if acc.abs() < WHEEL_ZOOM_PX {
        return 0;
    }
    let step = if *acc > 0. { 1 } else { -1 };
    *acc = 0.;
    step
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 紙の余白は、描くたびに測った幅で決め直す。前の描画と変わったら描き直しを頼む（レビュー 9 の V01。
    /// 開いた直後は幅 0 で 16px、分割した直後は前の幅のまま 40px になっていた）
    #[test]
    fn page_pad_follows_the_measured_width() {
        let p = PagePad::default();
        // 開いた直後（まだ測っていない）
        assert_eq!(p.observe(0., None), px(16.));
        // 測れたら描き直しを頼み、余白を決め直す
        assert!(p.stale(1100.));
        assert_eq!(p.observe(1100., None), px(40.));
        assert!(!p.stale(1100.));
        // 分割して狭くなったら、また描き直す（467px のペインは 4% で約 19px）
        assert!(p.stale(467.));
        assert_eq!(p.observe(467., None), px(467. * 0.04));
        // 余白の変わらない幅の違い（上限の 40px のまま）では描き直さない
        p.observe(1100., None);
        assert!(!p.stale(1300.));
    }

    /// 本文の幅を抑えたときは、残りを左右に分けて真ん中に置く。狭い窓では、ふだんの余白だけになる
    #[test]
    fn page_pad_centers_a_limited_page() {
        let p = PagePad::default();
        assert_eq!(p.observe(1180., Some(780.)), px(200. + 40.));
        // 幅が変われば余白も変わるので、描き直す
        assert!(p.stale(1300.));
        assert_eq!(p.observe(700., Some(780.)), px(28.));
    }

    #[test]
    fn folder_names_are_bold_only_in_ledger() {
        assert_eq!(weight_folder_of("light"), FontWeight::NORMAL);
        assert_eq!(weight_folder_of("dark"), FontWeight::NORMAL);
        assert_eq!(weight_folder_of("ledger"), FontWeight::BOLD);
    }

    /// 検索の今の一致は、選んでいても選択の色ではなく --mark-cur-bg（ほかの一致は --mark-bg）
    #[test]
    fn current_match_wins_over_selection() {
        let line = &crate::doc::layout("abc abc")[0];
        let hl = line_highlights(
            line,
            &|_| true,
            std::slice::from_ref(&(4..7)),
            None,
            &[0..3, 4..7],
            Some(4..7),
        );
        let bg = |r: Range<usize>| {
            hl.iter()
                .find(|(x, _)| *x == r)
                .and_then(|(_, s)| s.background_color)
        };
        assert_eq!(bg(0..3), Some(theme::found().into()));
        assert_eq!(bg(4..7), Some(theme::found_current().into()));
    }

    /// 記号を常に見せる設定: [[リンク先|表示名]] は表示名のほかを記号の色に、リストの記号は強調色に
    /// （wikilink.js 41〜50 行・style.css 671 行の .cm-list-src-mark）
    #[test]
    fn always_shown_marks_color_wiki_marks_and_list_marks() {
        let lines =
            crate::doc::layout_with("[[先|表示名]] と [[メモ]]\n- [ ] 項目\n  1. 番号", false);
        let ranges = |ix: usize| -> Vec<(Range<usize>, bool)> {
            always_mark_decos(&lines[ix])
                .into_iter()
                .map(|(r, d)| (r, matches!(d, Deco::Inline(Inline::Marker))))
                .collect()
        };
        let t = &lines[0].text;
        let name = t.find("表示名").unwrap();
        let memo = t.find("[[メモ").unwrap();
        assert_eq!(
            ranges(0),
            vec![
                (0..name, true),
                (name + "表示名".len()..name + "表示名]]".len(), true),
                (memo..memo + 2, true),
                (memo + "[[メモ".len()..t.len(), true),
            ]
        );
        // リストの記号（字下げは除き、後ろの空白まで）は、記号の色ではなく強調色
        // チェックリストは「- 」と「[ ] 」に分ける（色が違う。always_shown_list_marks_by_kind）
        assert_eq!(ranges(1), vec![(0..2, false), (2.."- [ ] ".len(), false)]);
        assert_eq!(ranges(2), vec![(2.."  1. ".len(), false)]);
    }

    /// 行の中の `at` の文字（`text` の中の位置）に付く書式
    fn style_at(text: &str, at: usize) -> HighlightStyle {
        let line = &crate::doc::layout_with(text, false)[0];
        line_highlights(line, &|_| true, &[], None, &[], None)
            .into_iter()
            .find(|(r, _)| r.contains(&at))
            .map_or_else(HighlightStyle::default, |(_, s)| s)
    }

    fn md(c: u32) -> Option<gpui::Hsla> {
        Some(rgba(c).into())
    }

    /// `***太字斜体***`: 記号はすべて記号の色、字は斜体の色・600・斜体（style.css 574〜576 行。.tok-em は .tok-strong より後に書くので、色は斜体が勝つ）
    #[test]
    fn bold_italic_takes_em_color() {
        let t = "前 ***太字斜体*** 後";
        let open = t.find('*').unwrap();
        let close = t.rfind('*').unwrap();
        let body = style_at(t, t.find("太").unwrap());
        assert_eq!(style_at(t, open).color, md(theme::md().mark), "外側の *");
        assert_eq!(
            style_at(t, open + 1).color,
            md(theme::md().mark),
            "内側の **"
        );
        assert_eq!(style_at(t, close).color, md(theme::md().mark), "閉じの *");
        assert_eq!(body.color, md(theme::md().em));
        assert_eq!(body.font_weight, Some(FontWeight::SEMIBOLD));
        assert_eq!(body.font_style, Some(gpui::FontStyle::Italic));
    }

    /// 文の中にそのまま書いた URL はリンクの色で、下線を引かない（style.css 597 行の .cm-url）。[文字](URL) の文字は下線（596 行）
    #[test]
    fn bare_url_has_no_underline() {
        let t = "見て https://example.com/url と [文字](https://example.com)";
        let url = style_at(t, t.find("https").unwrap());
        assert_eq!(url.color, Some(theme::link()));
        assert_eq!(url.underline, None);
        assert!(style_at(t, t.find("文字").unwrap()).underline.is_some());
    }

    /// 脚注の参照 `[^1]` は、括弧も番号もリンクの色（style.css 634 行の .cm-fn-ref-src）
    #[test]
    fn footnote_ref_brackets_are_link_colored() {
        let t = "注[^1]です";
        for (at, what) in [
            (t.find('[').unwrap(), "[^"),
            (t.find('1').unwrap(), "1"),
            (t.find(']').unwrap(), "]"),
        ] {
            assert_eq!(style_at(t, at).color, Some(theme::link()), "{what}");
        }
    }

    /// 引用の行: 「>」は記号の色。中の太字・リンクの文字・URL は引用の字の色（--sub。太字は太さだけ）で、
    /// リンクの下線はリンクの色で引く（style.css 578 行の .tok-quote が字の色を決め、下線は .cm-link の物）
    #[test]
    fn quote_text_keeps_quote_color() {
        let t = "> 引用 **太字** と [リンク](https://example.com) と https://e.example/x";
        let sub = Some(theme::muted().into());
        assert_eq!(style_at(t, 0).color, md(theme::md().mark), ">");
        let strong = style_at(t, t.find("太字").unwrap());
        assert_eq!(strong.color, sub, "太字の色");
        assert_eq!(strong.font_weight, Some(FontWeight::SEMIBOLD), "太字の太さ");
        let link = style_at(t, t.find("リンク").unwrap());
        assert_eq!(link.color, sub, "リンクの文字の色");
        // 下線は親の .cm-link の物なので、リンクの色で残る（Electron 版の画面。字の色は .tok-quote）
        assert_eq!(
            link.underline.and_then(|u| u.color),
            Some(theme::link()),
            "リンクの下線はリンクの色"
        );
        assert_eq!(
            style_at(t, t.find("https://example").unwrap()).color,
            sub,
            "(…) の中の URL"
        );
        assert_eq!(
            style_at(t, t.find('(').unwrap()).color,
            md(theme::md().mark),
            "("
        );
        assert_eq!(
            style_at(t, t.find("https://e.example").unwrap()).color,
            sub,
            "そのままの URL"
        );
    }

    /// コールアウトの 1 行目: 「>」「[」「]」は記号の色、「!NOTE」は引用の字の色・400
    #[test]
    fn callout_head_marks() {
        let t = "> [!NOTE]";
        let mark = md(theme::md().mark);
        assert_eq!(style_at(t, 0).color, mark, ">");
        assert_eq!(style_at(t, 2).color, mark, "[");
        assert_eq!(style_at(t, t.len() - 1).color, mark, "]");
        let kind = style_at(t, 3);
        assert_eq!(kind.color, Some(theme::muted().into()), "!NOTE の色");
        assert_eq!(kind.font_weight, Some(FontWeight::NORMAL), "!NOTE の太さ");
    }

    /// 記号を常に見せる設定のリストの記号: 箇条書きは強調色、番号は補助の色（style.css 671・672 行）、
    /// チェックリストの「[ ]」は数の色（Electron 版は tok-number で色付けする）
    #[test]
    fn always_shown_list_marks_by_kind() {
        let lines = crate::doc::layout_with("1. 番号\n- [ ] 作業", false);
        let color_of = |ix: usize, at: usize| {
            let mut style = HighlightStyle::default();
            for (r, d) in always_mark_decos(&lines[ix]) {
                if r.contains(&at) {
                    d.apply(&mut style);
                }
            }
            style.color
        };
        assert_eq!(color_of(0, 0), Some(theme::muted().into()), "1.");
        assert_eq!(color_of(1, 0), md(theme::md().accent), "-");
        assert_eq!(
            color_of(1, 2),
            Some(theme::syntax(crate::highlight::Tok::Number).into()),
            "[ ]"
        );
    }

    /// 表示中の表のセル: 太字は 700 で字の色のまま、コードはテーマのコードの色（書式の色を当てない）、URL だけのリンクも下線
    /// （Electron 版のセルは strong・code・a。style.css 790 行）
    #[test]
    fn cell_text_does_not_take_md_colors() {
        let t = "**太字** と `code` と https://example.com";
        let line = &crate::doc::layout_with(t, false)[0];
        let at = |s: &str| {
            let at = t.find(s).unwrap();
            cell_highlights(line, &|_| true, &[])
                .into_iter()
                .find(|(r, _)| r.contains(&at))
                .map_or_else(HighlightStyle::default, |(_, s)| s)
        };
        let strong = at("太字");
        assert_eq!(strong.font_weight, Some(FontWeight::BOLD));
        assert_eq!(strong.color, None, "太字は字の色のまま");
        assert_eq!(at("code").color, md(theme::current().c.code_inline_text));
        assert!(at("https").underline.is_some(), "URL の下線");
    }

    /// 見出しの「## 」と太字の「**」は細字の記号、脚注の説明の見出しはリンクの色（style.css 580・589・635 行）
    #[test]
    fn marks_are_thin_and_footnote_def_is_link() {
        let lines = crate::doc::layout_with("## 見出し\n**太**\n[^1]: 説明", false);
        let hl = |ix: usize| line_highlights(&lines[ix], &|_| true, &[], None, &[], None);
        let weight_at = |ix: usize, at: usize| {
            hl(ix)
                .into_iter()
                .find(|(r, _)| r.contains(&at))
                .and_then(|(_, s)| s.font_weight)
        };
        assert_eq!(weight_at(0, 0), Some(FontWeight::NORMAL));
        assert_eq!(weight_at(1, 0), Some(FontWeight::NORMAL));
        assert_eq!(weight_at(1, 2), Some(FontWeight::SEMIBOLD));
        let def = hl(2)
            .into_iter()
            .find(|(r, _)| r.start == 0)
            .map(|(_, s)| (s.color, s.font_weight));
        assert_eq!(def, Some((Some(theme::link()), None)));
        // {{変数}} は強調色の 600（style.css 816 行）
        let var = &crate::doc::layout_with("値は {{名前}} です", false)[0];
        let at = var.text.find("{{").unwrap();
        let style = line_highlights(var, &|_| true, &[], None, &[], None)
            .into_iter()
            .find(|(r, _)| r.start == at)
            .map(|(r, s)| (r.len(), s.font_weight));
        assert_eq!(style, Some(("{{名前}}".len(), Some(FontWeight::SEMIBOLD))));
    }

    /// Ctrl+ホイールは 1 目盛りで 1 段（10%）。Windows の 1 目盛りは、GPUI では既定 3 行（ScrollDelta::Lines）で届く。
    /// 前は 1 行を 20px と読んで 20px ごとに 1 段変え、1 目盛りで 3 段（30%）変わっていた
    #[test]
    fn wheel_notch_is_one_zoom_step() {
        let notch = |lines: f32| {
            let d = gpui::ScrollDelta::Lines(gpui::point(0., lines));
            f32::from(d.pixel_delta(px(WHEEL_LINE_PX)).y)
        };
        let mut acc = 0.0;
        assert_eq!(wheel_zoom_steps(&mut acc, notch(3.)), 1);
        assert_eq!(wheel_zoom_steps(&mut acc, notch(-3.)), -1);
        // 速く回して 1 回に 2 目盛り届いても 1 段（zoom.js は 1 回の wheel で 1 段）
        assert_eq!(wheel_zoom_steps(&mut acc, notch(6.)), 1);
        // 「一度にスクロールする行数」が 1 行なら、2 目盛りで 1 段（Chromium も deltaY 33 ずつ）
        assert_eq!(wheel_zoom_steps(&mut acc, notch(1.)), 0);
        assert_eq!(wheel_zoom_steps(&mut acc, notch(1.)), 1);
        // タッチパッドの小さな量は、半目盛り分たまるまで変えない
        for _ in 0..6 {
            assert_eq!(wheel_zoom_steps(&mut acc, 8.0), 0);
        }
        assert_eq!(wheel_zoom_steps(&mut acc, 8.0), 1);
        assert_eq!(acc, 0.0);
    }

    #[test]
    fn text_prefs_like_electron() {
        // 本文 14px なら、これまでの jade-gpui の見た目（本文 14px）のまま
        let p = TextPrefs::from_values(14.0, 22.0, 14.0, 1.75, 900.0, true);
        assert_eq!(p.doc_scale, 1.0);
        assert_eq!(p.title_px, 22.0);
        assert_eq!(p.page_width, None);
        // 範囲の外の値は収める
        let p = TextPrefs::from_values(21.0, 40.0, 99.0, 2.6, 300.0, false);
        assert!((p.doc_scale - 1.5).abs() < 1e-6);
        assert_eq!(p.title_px, 40.0);
        assert_eq!(p.ui_px, 17.0);
        assert_eq!(p.page_width, Some(600.0));
    }

    #[test]
    fn font_steps_follow_ui_size_with_floor() {
        // 既定の 14px で 12px・13px。小さくしても 12px より小さくしない（themes.css 16・17 行）
        assert_eq!(calc_px(FS_XS, 14.0), 12.0);
        assert_eq!(calc_px(FS_SM, 14.0), 13.0);
        assert_eq!(calc_px(FS_XS, 12.0), 12.0);
        assert_eq!(calc_px(FS_XS, 17.0), 15.0);
        // 文字数の帯の高さは --fs-xs の式（--st-h: --fs-xs × 1.6 + 6px）
        let st = crate::shape::STATUS_BAR_H;
        assert!((calc_px(st, 14.0) - (12.0 * 1.6 + 6.0)).abs() < 1e-4);
    }

    #[test]
    fn zoom_steps_and_limits() {
        assert!((step_zoom(1.0, 1) - 1.1).abs() < 1e-6);
        assert!((step_zoom(1.0, -1) - 0.9).abs() < 1e-6);
        assert!((step_zoom(2.0, 1) - 2.0).abs() < 1e-6);
        assert!((step_zoom(0.5, -1) - 0.5).abs() < 1e-6);
        // 端数があっても 10% 刻みにそろえる
        assert!((step_zoom(1.04, 1) - 1.1).abs() < 1e-6);
    }
}
