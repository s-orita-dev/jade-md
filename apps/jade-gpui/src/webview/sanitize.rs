//! 本文の HTML ブロックの無害化（GPUI にも WebView2 にも依存しない）。
//!
//! Electron 版の `renderer/sanitize.js`（DOMPurify の `forEditor: true`）と同じ規則を、HTML の解析器（ammonia）で作り直す。
//! 正規表現で HTML を削らない。正規表現を使うのは、属性の値（URL）が許す形かを見る所だけ。
//!
//! 入れないもの（本文の HTML が、アプリ自身の画面や描画のページに干渉できてしまうため）:
//! - `<script>`・`on` で始まる属性・`<style>` と `style` 属性・`id`・`class`・`data-` 属性
//! - `<form>` `<iframe>` `<frame>` `<object>` `<embed>` `<base>` `<meta>` `<link>`
//! - `<dialog>` `<input>` `<textarea>` `<select>` `<button>`
//!
//! 入れない要素は、DOMPurify と同じく、中の文字を残す（`<dialog open>x</dialog>` → `x`）。
//! ただし `script` `style` `iframe` など、中の文字が見せるものでない要素は、中ごと消す。

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, LazyLock, Mutex};

use ammonia::{Builder, UrlRelative};
use regex::Regex;

/// リンク・画像に使ってよい URL（Electron 版 `sanitize.js` の `ALLOWED_URI_REGEXP` と同じ）。
/// http・https・mailto など、file:・相対パス・ドライブのパス（`D:\…` `D:/…`）・`\\server\…`・`%5C` を許し、
/// `javascript:` などは通さない
static ALLOWED_URI: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)^(?:(?:(?:f|ht)tps?|mailto|tel|callto|sms|cid|xmpp|matrix|file):|[a-z]:(?:[\\/]|%5c)|\\\\|[^a-z]|[a-z+.-]+(?:[^a-z+.\-:]|$))",
    )
    .expect("固定の正規表現")
});

/// 値が URL でも調べない属性（DOMPurify の `URI_SAFE_ATTRIBUTES`）
const URI_SAFE: &[&str] = &[
    "alt", "label", "role", "summary", "title", "lang", "dir", "color",
];

/// DOMPurify は、URL の判定の前に、空白・制御文字を取り除く（`java\tscript:` を見逃さないため）
fn strip_attr_whitespace(v: &str) -> String {
    v.chars()
        .filter(|c| {
            !matches!(*c,
                '\u{0}'..='\u{20}' | '\u{a0}' | '\u{1680}' | '\u{180e}' | '\u{2000}'..='\u{2029}' | '\u{205f}' | '\u{3000}')
        })
        .collect()
}

/// 画像の行き先が、許す形か（`ALLOWED_URI` を通るか）
fn uri_allowed(value: &str) -> bool {
    ALLOWED_URI.is_match(&strip_attr_whitespace(value))
}

/// 許す要素（DOMPurify の既定の HTML 要素から、上の入れないものと、ネットにつながる・描けない要素
/// （`audio` `video` `source` `picture` `svg` `math` など）を除いたもの）
const TAGS: &[&str] = &[
    "a",
    "abbr",
    "acronym",
    "address",
    "area",
    "article",
    "aside",
    "b",
    "bdi",
    "bdo",
    "big",
    "blockquote",
    "br",
    "caption",
    "center",
    "cite",
    "code",
    "col",
    "colgroup",
    "data",
    "dd",
    "del",
    "details",
    "dfn",
    "dir",
    "div",
    "dl",
    "dt",
    "em",
    "fieldset",
    "figcaption",
    "figure",
    "font",
    "footer",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "header",
    "hgroup",
    "hr",
    "i",
    "img",
    "ins",
    "kbd",
    "label",
    "legend",
    "li",
    "main",
    "map",
    "mark",
    "menu",
    "meter",
    "nav",
    "nobr",
    "ol",
    "optgroup",
    "option",
    "p",
    "pre",
    "progress",
    "q",
    "rp",
    "rt",
    "ruby",
    "s",
    "samp",
    "section",
    "small",
    "span",
    "strike",
    "strong",
    "sub",
    "summary",
    "sup",
    "table",
    "tbody",
    "td",
    "tfoot",
    "th",
    "thead",
    "time",
    "tr",
    "tt",
    "u",
    "ul",
    "var",
    "wbr",
];

/// 許す属性（DOMPurify の既定のうち、許す要素に意味のあるもの。`id` `class` `style` `data-` と、`on` で始まるものは入れない）
const ATTRS: &[&str] = &[
    "align",
    "alt",
    "bgcolor",
    "border",
    "cellpadding",
    "cellspacing",
    "cite",
    "clear",
    "color",
    "cols",
    "colspan",
    "coords",
    "datetime",
    "dir",
    "face",
    "headers",
    "height",
    "hidden",
    "href",
    "hreflang",
    "label",
    "lang",
    "noshade",
    "nowrap",
    "open",
    "rel",
    "reversed",
    "role",
    "rowspan",
    "rows",
    "scope",
    "shape",
    "size",
    "span",
    "src",
    "start",
    "summary",
    "title",
    "translate",
    "type",
    "valign",
    "value",
    "width",
];

/// 中の文字ごと消す要素（DOMPurify の `FORBID_CONTENTS` のうち、HTML の要素）。
/// これ以外の入れない要素は、タグだけを消して中の文字を残す
const DROP_CONTENT: &[&str] = &[
    "script",
    "style",
    "iframe",
    "noscript",
    "noembed",
    "noframes",
    "plaintext",
    "template",
    "title",
    "xmp",
    "head",
    "audio",
    "video",
    "svg",
    "math",
];

/// リンクの行き先に使える URL の頭（ammonia の確かめ用。本物の判定は `ALLOWED_URI`）。
/// ドライブのパス `D:\…` は、`d:` という 1 文字の頭として読まれるので、英字 1 文字もすべて許す
fn schemes() -> HashSet<&'static str> {
    const LETTERS: &[&str] = &[
        "a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", "m", "n", "o", "p", "q", "r",
        "s", "t", "u", "v", "w", "x", "y", "z",
    ];
    [
        "ftp", "ftps", "http", "https", "mailto", "tel", "callto", "sms", "cid", "xmpp", "matrix",
        "file",
    ]
    .into_iter()
    .chain(LETTERS.iter().copied())
    .collect()
}

/// 画像の行き先を決めたあとの、画像の `src` の頭。表示する画像（メモのフォルダの `images/` の画像）
pub const IMAGE_SCHEME: &str = "jade-image:";
/// 表示しない画像（外部の URL・`images/` 以外など）。`[画像: 説明]` にする。頭の後ろは、書いてあった `src`
pub const NOIMAGE_SCHEME: &str = "jade-noimg:";

/// 無害化の共通の設定（許す要素・属性・中ごと消す要素・URL の頭）。DOMPurify は、リンクに rel を足さない
fn builder(
    tags: &[&'static str],
    attrs: &[&'static str],
    drop: &[&'static str],
    schemes: HashSet<&'static str>,
) -> Builder<'static> {
    let mut b = Builder::empty();
    b.tags(tags.iter().copied().collect())
        .generic_attributes(attrs.iter().copied().collect())
        .generic_attribute_prefixes(HashSet::from(["aria-"]))
        .tag_attributes(HashMap::new())
        .clean_content_tags(drop.iter().copied().collect())
        .url_schemes(schemes)
        .url_relative(UrlRelative::PassThrough)
        .link_rel(None)
        .strip_comments(true);
    b
}

/// `sanitize_editor` の本体。`images` が true なら、`<img>` の `src` を画像の行き先の決まりで書き換え、
/// 表示する画像の名前を返す（重ならない。出てきた順）
fn clean(html: &str, images: bool) -> (String, Vec<String>) {
    let found: Arc<Mutex<Vec<String>>> = Arc::default();
    let sink = found.clone();
    let mut b = builder(TAGS, ATTRS, DROP_CONTENT, schemes());
    b.attribute_filter(move |element, attr, value| -> Option<Cow<'_, str>> {
        if images && element == "img" && attr == "src" {
            return Some(Cow::Owned(match local_image(value) {
                Some(name) => {
                    let token = image_token(&name);
                    let mut names = sink.lock().unwrap_or_else(|e| e.into_inner());
                    if !names.contains(&name) {
                        names.push(name);
                    }
                    token
                }
                None => format!("{NOIMAGE_SCHEME}{value}"),
            }));
        }
        // 値が空の属性（`open` など）は、DOMPurify と同じく通す
        if URI_SAFE.contains(&attr) || value.trim().is_empty() || uri_allowed(value) {
            Some(Cow::Borrowed(value))
        } else {
            None
        }
    });
    let out = b.clean(html).to_string();
    let names = std::mem::take(&mut *found.lock().unwrap_or_else(|e| e.into_inner()));
    (out, names)
}

/// 編集欄向けの無害化（Electron 版 `sanitizeHtml(html, { forEditor: true })` と同じ）。
/// 画面に出すのは、画像の行き先も決める `prepare_block`。この関数は、DOMPurify との同じさをテストで確かめるために置く
#[cfg(test)]
pub fn sanitize_editor(html: &str) -> String {
    clean(html, false).0
}

/// 描画のページに渡すもの
#[derive(Debug, PartialEq)]
pub struct Prepared {
    pub html: String,
    /// 表示する画像（メモのフォルダの `images/` の下のファイル名。`html` の `jade-image:` の画像）。
    /// 呼ぶ側がファイルを読み、`image_token` を鍵にして、ページに渡す
    pub images: Vec<String>,
}

/// 描画のページに渡す HTML にする。`sanitize_editor` に加えて、`<img>` の `src` を決める
/// （Electron 版 `htmlblock.js` の `buildHtmlBlock` の画像の扱い）。
/// メモのフォルダの `images/名前.拡張子` は `image_token`（`jade-image:<符号化した名前>`）にし、
/// それ以外（外部の URL・ドライブのパスなど）は `jade-noimg:<書いてあった src>` にする（ページが `[画像: 説明]` にする）
pub fn prepare_block(html: &str) -> Prepared {
    let (html, images) = clean(html, true);
    Prepared { html, images }
}

/// 出力（HTML・PDF）向けで、編集欄向けに加えて許す要素。Electron 版の `sanitizeHtml(html)`（DOMPurify の BASE）は
/// `<style>`・入力欄・ボタン・`<dialog>` を入れる（出力したファイルは、アプリの画面と関わらないため）
const OUTPUT_EXTRA_TAGS: &[&str] = &["style", "dialog", "input", "textarea", "select", "button"];

/// 出力向けで、編集欄向けに加えて許す属性（`style`・`id`・`class` と、入力欄・チェックボックスの属性）
const OUTPUT_EXTRA_ATTRS: &[&str] = &[
    "class",
    "id",
    "style",
    "checked",
    "disabled",
    "for",
    "name",
    "placeholder",
    "readonly",
    "selected",
    "multiple",
];

/// 値が URL でも調べない属性のうち、出力向けで増えるもの（DOMPurify の `URI_SAFE_ATTRIBUTES`）
const OUTPUT_URI_SAFE: &[&str] = &[
    "class",
    "for",
    "id",
    "name",
    "pattern",
    "placeholder",
    "style",
    "value",
];

/// 出力向けで許す SVG の要素（DOMPurify の既定の `svg`・`svgFilters`。`use`・`foreignObject`・`animate`・`set` などは入れない）。
/// 名前は HTML の解析器が直した形（`clipPath` など）で書く（ammonia は解析後の名前で照らし合わせるため）
const OUTPUT_SVG_TAGS: &[&str] = &[
    "svg",
    "a",
    "altGlyph",
    "altGlyphDef",
    "altGlyphItem",
    "animateColor",
    "animateMotion",
    "animateTransform",
    "circle",
    "clipPath",
    "defs",
    "desc",
    "ellipse",
    "filter",
    "font",
    "g",
    "glyph",
    "glyphRef",
    "hkern",
    "image",
    "line",
    "linearGradient",
    "marker",
    "mask",
    "metadata",
    "mpath",
    "path",
    "pattern",
    "polygon",
    "polyline",
    "radialGradient",
    "rect",
    "stop",
    "style",
    "switch",
    "symbol",
    "text",
    "textPath",
    "title",
    "tref",
    "tspan",
    "view",
    "vkern",
    "feBlend",
    "feColorMatrix",
    "feComponentTransfer",
    "feComposite",
    "feConvolveMatrix",
    "feDiffuseLighting",
    "feDisplacementMap",
    "feDistantLight",
    "feDropShadow",
    "feFlood",
    "feFuncA",
    "feFuncB",
    "feFuncG",
    "feFuncR",
    "feGaussianBlur",
    "feImage",
    "feMerge",
    "feMergeNode",
    "feMorphology",
    "feOffset",
    "fePointLight",
    "feSpecularLighting",
    "feSpotLight",
    "feTile",
    "feTurbulence",
];

/// 出力向けで許す MathML の要素（DOMPurify の既定の `mathMl`。`semantics`・`annotation` は入れず、中の文字を残す）
const OUTPUT_MATH_TAGS: &[&str] = &[
    "math",
    "menclose",
    "merror",
    "mfenced",
    "mfrac",
    "mglyph",
    "mi",
    "mlabeledtr",
    "mmultiscripts",
    "mn",
    "mo",
    "mover",
    "mpadded",
    "mphantom",
    "mroot",
    "mrow",
    "ms",
    "mspace",
    "msqrt",
    "mstyle",
    "msub",
    "msup",
    "msubsup",
    "mtable",
    "mtd",
    "mtext",
    "mtr",
    "munder",
    "munderover",
    "mprescripts",
];

/// 出力向けで許す SVG・MathML の属性（DOMPurify の既定の `svg`・`mathMl` の属性。解析器が直した形で書く）
const OUTPUT_SVG_MATH_ATTRS: &[&str] = &[
    "accent-height",
    "accumulate",
    "additive",
    "alignment-baseline",
    "amplitude",
    "ascent",
    "attributeName",
    "attributeType",
    "azimuth",
    "baseFrequency",
    "baseline-shift",
    "begin",
    "bias",
    "by",
    "clip",
    "clipPathUnits",
    "clip-path",
    "clip-rule",
    "color-interpolation",
    "color-interpolation-filters",
    "color-profile",
    "color-rendering",
    "cx",
    "cy",
    "d",
    "dx",
    "dy",
    "diffuseConstant",
    "direction",
    "display",
    "divisor",
    "dominant-baseline",
    "dur",
    "edgeMode",
    "elevation",
    "end",
    "exponent",
    "fill",
    "fill-opacity",
    "fill-rule",
    "filter",
    "filterUnits",
    "flood-color",
    "flood-opacity",
    "font-family",
    "font-size",
    "font-size-adjust",
    "font-stretch",
    "font-style",
    "font-variant",
    "font-weight",
    "fx",
    "fy",
    "g1",
    "g2",
    "glyph-name",
    "glyphRef",
    "gradientUnits",
    "gradientTransform",
    "image-rendering",
    "in",
    "in2",
    "intercept",
    "k",
    "k1",
    "k2",
    "k3",
    "k4",
    "kerning",
    "keyPoints",
    "keySplines",
    "keyTimes",
    "lengthAdjust",
    "letter-spacing",
    "kernelMatrix",
    "kernelUnitLength",
    "lighting-color",
    "local",
    "marker-end",
    "marker-mid",
    "marker-start",
    "markerHeight",
    "markerUnits",
    "markerWidth",
    "maskContentUnits",
    "maskUnits",
    "max",
    "mask",
    "mask-type",
    "media",
    "method",
    "mode",
    "min",
    "numOctaves",
    "offset",
    "operator",
    "opacity",
    "order",
    "orient",
    "orientation",
    "origin",
    "overflow",
    "paint-order",
    "path",
    "pathLength",
    "patternContentUnits",
    "patternTransform",
    "patternUnits",
    "pointer-events",
    "points",
    "preserveAlpha",
    "preserveAspectRatio",
    "primitiveUnits",
    "r",
    "rx",
    "ry",
    "radius",
    "refX",
    "refY",
    "repeatCount",
    "repeatDur",
    "restart",
    "result",
    "rotate",
    "scale",
    "seed",
    "shape-rendering",
    "slope",
    "specularConstant",
    "specularExponent",
    "spreadMethod",
    "startOffset",
    "stdDeviation",
    "stitchTiles",
    "stop-color",
    "stop-opacity",
    "stroke-dasharray",
    "stroke-dashoffset",
    "stroke-linecap",
    "stroke-linejoin",
    "stroke-miterlimit",
    "stroke-opacity",
    "stroke",
    "stroke-width",
    "surfaceScale",
    "systemLanguage",
    "tabindex",
    "tableValues",
    "targetX",
    "targetY",
    "transform",
    "transform-origin",
    "text-anchor",
    "text-decoration",
    "text-orientation",
    "text-rendering",
    "textLength",
    "u1",
    "u2",
    "unicode",
    "values",
    "vector-effect",
    "viewBox",
    "visibility",
    "version",
    "vert-adv-y",
    "vert-origin-x",
    "vert-origin-y",
    "word-spacing",
    "wrap",
    "writing-mode",
    "xChannelSelector",
    "yChannelSelector",
    "x",
    "x1",
    "x2",
    "xmlns",
    "y",
    "y1",
    "y2",
    "z",
    "zoomAndPan",
    "accent",
    "accentunder",
    "bevelled",
    "close",
    "columnalign",
    "columnlines",
    "columnspacing",
    "columnspan",
    "denomalign",
    "depth",
    "displaystyle",
    "encoding",
    "fence",
    "frame",
    "largeop",
    "length",
    "linethickness",
    "lquote",
    "lspace",
    "mathbackground",
    "mathcolor",
    "mathsize",
    "mathvariant",
    "maxsize",
    "minsize",
    "movablelimits",
    "notation",
    "numalign",
    "rowalign",
    "rowlines",
    "rowspacing",
    "rspace",
    "rquote",
    "scriptlevel",
    "scriptminsize",
    "scriptsizemultiplier",
    "selection",
    "separator",
    "separators",
    "stretchy",
    "subscriptshift",
    "supscriptshift",
    "symmetric",
    "voffset",
];

/// 出力向けで、中の文字ごと消す要素に足すもの（DOMPurify の `FORBID_CONTENTS` のうち、SVG・MathML の要素）
const OUTPUT_EXTRA_DROP: &[&str] = &["foreignObject", "annotation-xml"];

/// 出力向けの無害化（Electron 版 `sanitizeHtml(html)` と同じ。本文の `<script>`・`on` 属性・`javascript:` は取り除く）。
/// 編集欄向け（`prepare_block`）と違い、`style`・`id`・`class` と入力欄と、本文の `<svg>`・`<math>` を残し、
/// 画像の行き先は変えない（`data:image/…` の画像は DOMPurify と同じく通す）。アプリが作った図・式・画像は、呼ぶ側が先に預けておく
pub fn sanitize_output(html: &str) -> String {
    let tags: Vec<&'static str> = TAGS
        .iter()
        .chain(OUTPUT_EXTRA_TAGS)
        .chain(OUTPUT_SVG_TAGS)
        .chain(OUTPUT_MATH_TAGS)
        .copied()
        .collect();
    let attrs: Vec<&'static str> = ATTRS
        .iter()
        .chain(OUTPUT_EXTRA_ATTRS)
        .chain(OUTPUT_SVG_MATH_ATTRS)
        .copied()
        .collect();
    // 入れる要素（`style`・`svg`・`math`・`title`）は、中ごと消す要素から外す
    let drop: Vec<&'static str> = DROP_CONTENT
        .iter()
        .copied()
        .filter(|t| !tags.contains(t))
        .chain(OUTPUT_EXTRA_DROP.iter().copied())
        .collect();
    let mut schemes = schemes();
    schemes.insert("data");
    let mut b = builder(&tags, &attrs, &drop, schemes);
    b.attribute_filter(|element, attr, value| -> Option<Cow<'_, str>> {
        let data_image = element == "img" && attr == "src" && value.starts_with("data:image/");
        let safe = URI_SAFE.contains(&attr) || OUTPUT_URI_SAFE.contains(&attr);
        if safe || data_image || value.trim().is_empty() || uri_allowed(value) {
            Some(Cow::Borrowed(value))
        } else {
            None
        }
    });
    b.clean(html).to_string()
}

/// 表示する画像の、`<img src>` に入れる印。ページはこれを鍵に、読んだ画像の data: URL を探す
pub fn image_token(name: &str) -> String {
    format!("{IMAGE_SCHEME}{}", encode_name(name))
}

/// 画像の拡張子から MIME（表示してよい拡張子だけ）
pub fn image_mime(name: &str) -> Option<&'static str> {
    let (_, ext) = name.rsplit_once('.')?;
    let ext = ext.to_ascii_lowercase();
    Some(match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "svg" => "image/svg+xml",
        _ => return None,
    })
}

/// `%20` などを戻す（`decodeURIComponent` と同じく、UTF-8 として読めなければ書いたとおりに読む）
fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && let Some(v) = s
                .get(i + 1..i + 3)
                .and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            out.push(v);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| s.to_owned())
}

/// 画像のファイル名に使える文字（文字・数字・結合文字・`_`・`.`・`-`。Electron 版の `IMAGE_NAME`）
static IMAGE_NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[\p{L}\p{N}\p{M}_.\-]+$").expect("固定の正規表現"));
/// 画像の拡張子（Electron 版の `IMAGE_EXTS`）
static IMAGE_EXT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\.(?:png|jpe?g|gif|webp|bmp|svg)$").expect("固定の正規表現"));
static HAS_SCHEME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^[a-z][a-z0-9+.\-]*:").expect("固定の正規表現"));

/// 表示してよい画像の行き先なら、`images/` の下のファイル名を返す。
/// 表示するのは、メモのフォルダからの相対の `images/名前.拡張子`（`./images/…` も同じ）だけ。
/// URL（`https://` など）・ドライブ名・`/` や `\` で始まるもの・`images/` 以外は表示しない
/// （社外への通信・フォルダの外のファイルを読まないため。Electron 版の `imageRef` の、`images/` の場合だけ）
pub fn local_image(src: &str) -> Option<String> {
    let p = percent_decode(src.trim());
    if p.is_empty()
        || HAS_SCHEME.is_match(&p)
        || p.starts_with(['/', '\\'])
        || p.contains([':', '\0'])
        || !IMAGE_EXT.is_match(&p)
    {
        return None;
    }
    let rest = p.strip_prefix("./").unwrap_or(&p);
    let name = rest.strip_prefix("images/")?;
    IMAGE_NAME.is_match(name).then(|| name.to_owned())
}

/// URL に入れるファイル名の符号化（英数字と `-_.` 以外を `%XX` にする）
fn encode_name(name: &str) -> String {
    let mut out = String::new();
    for b in name.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    // ---- 出力向け（Electron 版 `sanitizeHtml(html)`。編集欄向けとの違い） ----

    #[test]
    fn 編集欄向けは_style_を入れず_出力向けは入れる() {
        // Electron 版 tests.js「無害化: 編集欄向けは style を入れず、出力向けは入れる」
        assert_eq!(sanitize_editor("<b style=\"color:red\">x</b>"), "<b>x</b>");
        assert_eq!(
            sanitize_output("<b style=\"color:red\">x</b>"),
            "<b style=\"color:red\">x</b>"
        );
    }

    #[test]
    fn 出力向けは本文の_svg_と_math_を残し_危ないものだけ消す() {
        // DOMPurify（Electron 版の出力）と同じ。解析器が直した大文字の名前（viewBox・linearGradient）も残す
        let out = sanitize_output(
            "<svg width=\"20\" viewBox=\"0 0 20 20\" onload=\"x()\"><defs><linearGradient id=\"g\"><stop offset=\"0\"/></linearGradient></defs><circle cx=\"10\" r=\"8\" fill=\"url(#g)\"/><script>alert(1)</script><use href=\"#g\"/><foreignObject><b>中</b></foreignObject><a href=\"javascript:alert(2)\"><text>t</text></a></svg>",
        );
        assert_eq!(
            out,
            "<svg width=\"20\" viewBox=\"0 0 20 20\"><defs><linearGradient id=\"g\"><stop offset=\"0\"></stop></linearGradient></defs><circle cx=\"10\" r=\"8\" fill=\"url(#g)\"></circle><a><text>t</text></a></svg>"
        );
        let out = sanitize_output(
            "<math display=\"block\"><mfrac><mi>a</mi><mn>2</mn></mfrac><semantics><mi>x</mi><annotation encoding=\"application/x-tex\">x</annotation></semantics></math>",
        );
        assert_eq!(
            out,
            "<math display=\"block\"><mfrac><mi>a</mi><mn>2</mn></mfrac><mi>x</mi>x</math>"
        );
    }

    #[test]
    fn 出力向けは_id_と_class_と入力欄を残し_script_と_on_属性を消す() {
        let out = sanitize_output(
            "<div id=\"a\" class=\"b\" onclick=\"x()\"><input type=\"checkbox\" checked disabled><script>x</script>ok</div>",
        );
        assert!(
            out.contains("id=\"a\"") && out.contains("class=\"b\""),
            "{out}"
        );
        assert!(out.contains("<input") && out.contains("checked"), "{out}");
        assert!(!out.contains("onclick") && !out.contains("script"), "{out}");
        assert!(out.contains("ok"));
    }

    #[test]
    fn 出力向けも_form_と_iframe_は入れず_危ない_url_は消す() {
        let out = sanitize_output(
            "<form action=\"x\"><iframe src=\"y\"></iframe></form><a href=\"javascript:alert(1)\">a</a><a href=\"D:\\a\\b.xlsx\">b</a>",
        );
        assert!(!out.contains("<form") && !out.contains("<iframe"), "{out}");
        assert!(!out.contains("javascript:"), "{out}");
        assert!(out.contains("href=\"D:\\a\\b.xlsx\""), "{out}");
    }

    #[test]
    fn 出力向けは_data_の画像だけを通す() {
        let ok = sanitize_output("<img src=\"data:image/png;base64,AAAA\">");
        assert!(ok.contains("data:image/png;base64,AAAA"), "{ok}");
        let bad = sanitize_output("<a href=\"data:text/html,<b>x</b>\">x</a>");
        assert!(!bad.contains("data:text"), "{bad}");
    }

    // ---- Electron 版 test/renderer/tests.js の「無害化」の節と同じ入出力 ----

    #[test]
    fn ドライブのパスは残す() {
        assert_eq!(
            sanitize_editor(r"<a href='D:\a\b.xlsx'>x</a>"),
            r#"<a href="D:\a\b.xlsx">x</a>"#
        );
        assert_eq!(
            sanitize_editor(r#"<a href="D:/a/b.xlsx">x</a>"#),
            r#"<a href="D:/a/b.xlsx">x</a>"#
        );
        assert_eq!(
            sanitize_editor(r#"<a href="D:%5Ca%5Cb.xlsx">x</a>"#),
            r#"<a href="D:%5Ca%5Cb.xlsx">x</a>"#
        );
    }

    #[test]
    fn ネットワークのパスと_file_は残す() {
        assert_eq!(
            sanitize_editor(r"<a href='\\server\share\a.docx'>x</a>"),
            r#"<a href="\\server\share\a.docx">x</a>"#
        );
        assert_eq!(
            sanitize_editor(r#"<a href="file:///C:/a.pdf">x</a>"#),
            r#"<a href="file:///C:/a.pdf">x</a>"#
        );
    }

    #[test]
    fn 通常の_url_と相対パスは残す() {
        for href in [
            "https://example.com/a?b=1#c",
            "http://example.com",
            "mailto:a@example.com",
            "tel:0312345678",
            "other.md#見出し",
            "../a/b.md",
            "#anchor",
            "/abs/path",
        ] {
            assert_eq!(
                sanitize_editor(&format!(r#"<a href="{href}">x</a>"#)),
                format!(r#"<a href="{href}">x</a>"#),
                "{href}"
            );
        }
    }

    #[test]
    fn javascript_と_vbscript_は_href_ごと消す() {
        assert_eq!(
            sanitize_editor(r#"<a href="javascript:alert(1)">x</a>"#),
            "<a>x</a>"
        );
        assert_eq!(sanitize_editor(r#"<a href="vbscript:x">x</a>"#), "<a>x</a>");
        // 大文字・空白・制御文字・文字参照で隠したもの
        for href in [
            "JaVaScRiPt:alert(1)",
            " javascript:alert(1)",
            "java\tscript:alert(1)",
            "java&#x0A;script:alert(1)",
            "&#106;avascript:alert(1)",
            "data:text/html,<b>x</b>",
        ] {
            assert_eq!(
                sanitize_editor(&format!(r#"<a href="{href}">x</a>"#)),
                "<a>x</a>",
                "{href}"
            );
        }
    }

    #[test]
    fn style_は要素も属性も入れない() {
        assert_eq!(sanitize_editor(r#"<b style="color:red">x</b>"#), "<b>x</b>");
        // <style> は中ごと消す（CSS の文字が本文に出ない）
        assert_eq!(
            sanitize_editor("<style>body{display:none}</style><b>x</b>"),
            "<b>x</b>"
        );
    }

    #[test]
    fn dialog_と入力欄とボタンは入れず_中の文字は残す() {
        assert_eq!(sanitize_editor("<dialog open>x</dialog>"), "x");
        assert_eq!(
            sanitize_editor(r#"<input value="a"><button>b</button>"#),
            "b"
        );
        assert_eq!(
            sanitize_editor(
                "<form action='x'><select><option>o</option></select><textarea>t</textarea></form>"
            ),
            "<option>o</option>t"
        );
    }

    #[test]
    fn script_と_on_属性と外部画像() {
        // tests.js: <script>・on〜 属性・style・外部画像を入れない
        let html = r#"<div><script>window.__xss = 1</script><b onclick="window.__xss = 2" style="position:fixed">太字</b><img src="https://example.com/x.png" onerror="window.__xss = 3"></div>"#;
        // 無害化だけの結果。外部画像の img は、ここでは残る（表示しないのは prepare_block のあと、ページが決める）
        assert_eq!(
            sanitize_editor(html),
            r#"<div><b>太字</b><img src="https://example.com/x.png"></div>"#
        );
        // 描画のページに渡す形では、外部画像は表示しない印になる（読む画像は無い）
        assert_eq!(
            prepare_block(html),
            Prepared {
                html: r#"<div><b>太字</b><img src="jade-noimg:https://example.com/x.png"></div>"#
                    .into(),
                images: vec![]
            }
        );
    }

    #[test]
    fn id_と_class_と_data_属性を入れない() {
        // tests.js: id・class を入れない（アプリの要素の探し方や CSS に入り込ませない）
        assert_eq!(
            sanitize_editor(
                r#"<div id="toast" class="lightbox e-save"><span class="e-save">x</span></div>"#
            ),
            "<div><span>x</span></div>"
        );
        assert_eq!(sanitize_editor(r#"<p data-x="1" data-y>t</p>"#), "<p>t</p>");
    }

    #[test]
    fn details_と_summary_と表は残す() {
        // 値の無い属性は `open=""` と書く（DOMPurify の innerHTML も同じ書き方）
        assert_eq!(
            sanitize_editor("<details open><summary>見出し</summary><p>中身</p></details>"),
            r#"<details open=""><summary>見出し</summary><p>中身</p></details>"#
        );
        let table = r#"<table border="1"><thead><tr><th colspan="2">h</th></tr></thead><tbody><tr><td align="right">1</td><td>2</td></tr></tbody></table>"#;
        assert_eq!(sanitize_editor(table), table);
    }

    #[test]
    fn コメントは消し_リンクに_rel_を足さない() {
        assert_eq!(sanitize_editor("<!-- c --><b>x</b>"), "<b>x</b>");
        assert_eq!(
            sanitize_editor(r#"<a href="https://a.jp">x</a>"#),
            r#"<a href="https://a.jp">x</a>"#
        );
    }

    #[test]
    fn 埋め込みと_form_と_base_を入れない() {
        for tag in ["iframe", "frame", "object", "embed"] {
            assert_eq!(
                sanitize_editor(&format!(r#"<{tag} src="https://a.jp">t</{tag}>"#)),
                if tag == "iframe" { "" } else { "t" },
                "{tag}"
            );
        }
        assert_eq!(
            sanitize_editor(
                r#"<base href="https://a.jp"><meta charset="x"><link rel="stylesheet" href="a.css">x"#
            ),
            "x"
        );
        assert_eq!(
            sanitize_editor("<svg><text>s</text></svg><math>m</math>x"),
            "x"
        );
    }

    #[test]
    fn 壊れた_html_も_閉じて安全な形にする() {
        assert_eq!(sanitize_editor("<div><b>x"), "<div><b>x</b></div>");
        // `<scr<script>` は、`scr<script` という名前の要素として読まれる。要素にならないので、文字として残るだけ
        assert_eq!(
            sanitize_editor("<scr<script>ipt>alert(1)</script>"),
            "ipt&gt;alert(1)"
        );
    }

    #[test]
    fn aria_は残す() {
        assert_eq!(
            sanitize_editor(r#"<p aria-label="a">x</p>"#),
            r#"<p aria-label="a">x</p>"#
        );
    }

    // ---- 画像の行き先（htmlblock.js の buildHtmlBlock・images.js の imageRef）----

    #[test]
    fn メモのフォルダの_images_だけを画像にする() {
        assert_eq!(local_image("images/a.png").as_deref(), Some("a.png"));
        assert_eq!(local_image("./images/a.PNG").as_deref(), Some("a.PNG"));
        // 空白の入った名前は画像にしない（Electron 版の IMAGE_NAME と同じ）
        assert_eq!(local_image("images/%E5%9B%B3%201.jpg"), None);
        assert_eq!(local_image("images/図1.jpg").as_deref(), Some("図1.jpg"));
        assert_eq!(
            local_image("images/%E5%9B%B31.webp").as_deref(),
            Some("図1.webp")
        );
    }

    #[test]
    fn 画像にしない行き先() {
        for src in [
            "",
            "https://example.com/x.png",
            "http://a/images/x.png",
            "//example.com/images/x.png",
            "data:image/png;base64,AAAA",
            "file:///C:/a.png",
            r"D:\a\images\x.png",
            "/images/x.png",
            r"\images\x.png",
            "x.png",
            "pics/x.png",
            "../images/x.png",
            "images/sub/x.png",
            "images/x.txt",
            "images/x",
            "images/a b.png",
            "images/..%2Fx.png",
            "images/a:b.png",
        ] {
            assert_eq!(local_image(src), None, "{src:?}");
        }
    }

    #[test]
    fn 画像の_src_を決める() {
        let p = |html: &str| prepare_block(html);
        // 空白の入った名前は、画像にしない
        assert_eq!(
            p(r#"<img src="images/図 1.png" alt="a">"#),
            Prepared {
                html: r#"<img src="jade-noimg:images/図 1.png" alt="a">"#.into(),
                images: vec![]
            }
        );
        // 表示する画像は、印にし、名前を集める（属性の順は変えない）
        assert_eq!(
            p(r#"<img alt="a" src="./images/図1.png" width="100">"#),
            Prepared {
                html: r#"<img alt="a" src="jade-image:%E5%9B%B31.png" width="100">"#.into(),
                images: vec!["図1.png".into()]
            }
        );
        assert_eq!(image_token("図1.png"), "jade-image:%E5%9B%B31.png");
        // 同じ画像は 1 回だけ数える
        assert_eq!(
            p(r#"<img src="images/a.png"><img src="images/b.jpg"><img src="images/a.png">"#).images,
            ["a.png", "b.jpg"]
        );
        // src の無い画像はそのまま（ページが `[画像: 説明]` にする）
        assert_eq!(p(r#"<img alt="a">"#).html, r#"<img alt="a">"#);
        // 書いた人が jade-image: を直に書いても、画像にならない（知らない頭なので、ammonia が src ごと消す）
        assert_eq!(p(r#"<img src="jade-image:a.png">"#).html, "<img>");
        // 画像でないものの href は書き換えない
        assert_eq!(
            p(r#"<a href="images/a.png">x</a>"#).html,
            r#"<a href="images/a.png">x</a>"#
        );
        // data: の画像は、ammonia が src ごと消す。ページは `[画像: …]` にする
        assert_eq!(
            p(r#"<img src="data:image/png;base64,AAAA" alt="d">"#).html,
            r#"<img alt="d">"#
        );
    }

    #[test]
    fn 画像の_mime() {
        assert_eq!(image_mime("a.PNG"), Some("image/png"));
        assert_eq!(image_mime("a.jpeg"), Some("image/jpeg"));
        assert_eq!(image_mime("a.svg"), Some("image/svg+xml"));
        assert_eq!(image_mime("a.txt"), None);
        assert_eq!(image_mime("png"), None);
    }

    // ---- 性質（Electron 版の test/renderer/properties.js の「HTML の無害化」。docs/parity-random.md） ----

    /// 無害化した HTML を、ブラウザが読んだときにできる要素（名前と、属性の名前・値）。ammonia は文字の `<` を `&lt;` にして
    /// 書き出すので、文字の外の `<名前` だけを要素として拾う（属性の値の中の `>` は、引用符の中なので飛ばす）。
    /// HTML の中の `<style>`・`<textarea>` などの中身は、ブラウザは要素にせず文字として読むので飛ばす。
    /// ただし `<svg>`・`<math>` の中では、`<style>` の中身も要素として読む（その中も確かめる）
    fn elements(html: &str) -> Vec<(String, Vec<(String, String)>)> {
        const RAW_TEXT: &[&str] = &[
            "style", "script", "textarea", "title", "xmp", "iframe", "noembed", "noframes",
            "noscript",
        ];
        let name_of = |s: &str| -> String {
            s.chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == ':')
                .collect()
        };
        let mut out = Vec::new();
        let mut foreign = 0usize; // svg・math の入れ子の深さ
        let mut rest = html;
        while let Some(i) = rest.find('<') {
            rest = &rest[i + 1..];
            if let Some(after) = rest.strip_prefix('/') {
                if ["svg", "math"].contains(&name_of(after).to_ascii_lowercase().as_str()) {
                    foreign = foreign.saturating_sub(1);
                }
                continue;
            }
            let name = name_of(rest);
            if name.is_empty() {
                continue; // コメントなど
            }
            let lower = name.to_ascii_lowercase();
            if ["svg", "math"].contains(&lower.as_str()) {
                foreign += 1;
            }
            rest = &rest[name.len()..];
            let mut attrs = Vec::new();
            loop {
                rest = rest.trim_start();
                if rest.starts_with('>') || rest.starts_with("/>") || rest.is_empty() {
                    break;
                }
                let key: String = rest
                    .chars()
                    .take_while(|c| !c.is_whitespace() && *c != '=' && *c != '>')
                    .collect();
                rest = &rest[key.len()..];
                let mut value = String::new();
                if let Some(r) = rest.strip_prefix("=\"") {
                    let end = r.find('"').unwrap_or(r.len());
                    value = r[..end].replace("&quot;", "\"").replace("&amp;", "&");
                    rest = &r[(end + 1).min(r.len())..];
                }
                if key.is_empty() {
                    rest = &rest[rest.chars().next().map_or(0, char::len_utf8)..];
                    continue;
                }
                attrs.push((key.to_ascii_lowercase(), value));
            }
            out.push((lower.clone(), attrs));
            // 中身を文字として読む要素は、閉じのタグまで飛ばす
            if foreign == 0 && RAW_TEXT.contains(&lower.as_str()) {
                let close = format!("</{lower}");
                rest = rest
                    .to_ascii_lowercase()
                    .find(&close)
                    .map_or("", |at| &rest[at..]);
            }
        }
        out
    }

    /// 危ない HTML を、要素・属性の組み合わせで作る
    fn risky_html(r: &mut jade_core::seeded::Rng, depth: usize) -> String {
        const TAG: &[&str] = &[
            "div", "p", "a", "img", "span", "script", "iframe", "form", "style", "svg", "dialog",
            "button", "details", "base", "object",
        ];
        const URL: &[&str] = &[
            "https://example.com/",
            "javascript:alert(1)",
            " JaVaScRiPt:alert(1)",
            "java\tscript:alert(1)",
            r"D:\a\b.xlsx",
            "data:text/html,<script>alert(1)</script>",
            "#x",
        ];
        if depth == 0 || r.one_in(3) {
            return (*r.pick(&["text", "alert(1)", "<", "&amp;"])).to_owned();
        }
        let tag = *r.pick(TAG);
        let attrs: String = (0..r.below(4))
            .map(|_| {
                let (k, v) = match r.below(3) {
                    0 => (
                        *r.pick(&["onclick", "onerror", "onload", "onmouseover"]),
                        "alert(1)",
                    ),
                    1 => (
                        *r.pick(&["href", "src", "xlink:href", "action", "formaction"]),
                        *r.pick(URL),
                    ),
                    _ => (
                        *r.pick(&["style", "id", "class", "title", "open"]),
                        *r.pick(&["x", "position:fixed", "lightbox"]),
                    ),
                };
                format!(" {k}=\"{}\"", v.replace('"', "&quot;"))
            })
            .collect();
        let kids: String = (0..r.below(4)).map(|_| risky_html(r, depth - 1)).collect();
        format!("<{tag}{attrs}>{kids}</{tag}>")
    }

    fn is_script_url(v: &str) -> bool {
        strip_attr_whitespace(v)
            .to_ascii_lowercase()
            .starts_with("javascript:")
    }

    /// 危ないもの（禁じた要素・on〜 属性・javascript: の URL）が無いか。あれば、その説明
    fn danger(html: &str, forbidden: &[&str]) -> Option<String> {
        elements(html).into_iter().find_map(|(name, attrs)| {
            if forbidden.contains(&name.as_str()) {
                return Some(format!("要素 <{name}> が残った"));
            }
            attrs.into_iter().find_map(|(k, v)| {
                (k.starts_with("on")
                    || (["href", "src", "action", "xlink:href", "formaction"]
                        .contains(&k.as_str())
                        && is_script_url(&v)))
                .then(|| format!("<{name}> の属性 {k}=\"{v}\" が残った"))
            })
        })
    }

    const BASE_FORBIDDEN: &[&str] = &[
        "script", "iframe", "form", "base", "object", "embed", "frame", "meta", "link",
    ];

    #[test]
    fn 無害化すると_スクリプト_on_属性_javascript_の_url_禁止した要素が残らない() {
        jade_core::seeded::for_each_seed(0, 400, |r| {
            let src: String = (0..1 + r.below(3)).map(|_| risky_html(r, 3)).collect();
            let out = sanitize_output(&src);
            danger(&out, BASE_FORBIDDEN)
                .map_or(Ok(()), |d| Err(format!("{d}\n元: {src:?}\n後: {out:?}")))
        });
    }

    #[test]
    fn 編集欄向けでは_さらに_style_id_class_と画面に干渉する要素も残らない() {
        let forbidden: Vec<&str> = BASE_FORBIDDEN
            .iter()
            .copied()
            .chain(["style", "dialog", "input", "textarea", "select", "button"])
            .collect();
        jade_core::seeded::for_each_seed(0, 400, |r| {
            let src: String = (0..1 + r.below(3)).map(|_| risky_html(r, 3)).collect();
            let out = sanitize_editor(&src);
            if let Some(d) = danger(&out, &forbidden) {
                return Err(format!("{d}\n元: {src:?}\n後: {out:?}"));
            }
            let kept = elements(&out).into_iter().find(|(_, attrs)| {
                attrs
                    .iter()
                    .any(|(k, _)| ["style", "id", "class"].contains(&k.as_str()))
            });
            kept.map_or(Ok(()), |e| {
                Err(format!("{e:?} に style・id・class が残った\n元: {src:?}"))
            })
        });
    }

    #[test]
    fn 無害化した_html_をもう一度無害化しても_危ないものが現れない() {
        // Electron 版は、無害化した HTML をブラウザで読み直して確かめる（mXSS）。Rust の試験には HTML を読み直す口が無いので、
        // 同じ解析器（ammonia の html5ever）でもう一度読ませて確かめる
        jade_core::seeded::for_each_seed(0, 300, |r| {
            let src: String = (0..1 + r.below(3)).map(|_| risky_html(r, 3)).collect();
            let editor = r.one_in(2);
            let once = if editor {
                sanitize_editor(&src)
            } else {
                sanitize_output(&src)
            };
            let twice = if editor {
                sanitize_editor(&once)
            } else {
                sanitize_output(&once)
            };
            danger(&twice, BASE_FORBIDDEN).map_or(Ok(()), |d| Err(format!("{d}\n元: {src:?}")))
        });
    }
}
