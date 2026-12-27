//! 本文の画像（`![説明](images/x.png)`・`![説明|300](…)`・`![[名前]]`・`![[名前|300]]`）の判定と、
//! ファイルの場所の解決（GPUI に依存しない部分）。Electron 版のヘルプの「画像」と同じ規則にする。
//! - 行き先はメモのフォルダからの相対パス。`%20` などの符号化と `<…>` の囲みを読む
//! - 開いているフォルダ（ルート）の外を指すもの・`https://` などは表示しない

use std::path::{Component, Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;

/// 画像の書き方
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ImageTarget {
    /// `![…](相対パス)`
    Path(String),
    /// `![[名前]]`（Obsidian の書き方）
    Wiki(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageRef {
    pub target: ImageTarget,
    /// 表示する幅（px）
    pub width: Option<u32>,
    /// 画像の説明（`![説明](…)` の説明。拡大表示の下に出す。`![[名前]]` は空）
    pub alt: String,
}

static MD_IMAGE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^!\[([^\]\n]*?)(?:\|(\d+))?\]\((?:<([^>\n]+)>|([^\s()]+))\)$")
        .expect("固定の正規表現")
});
static WIKI_IMAGE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^!\[\[([^\]|\n]+?)(?:\|(\d+))?\]\]$").expect("固定の正規表現"));

static MD_IMAGE_ANY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"!\[([^\]\n]*?)(?:\|(\d+))?\]\((?:<([^>\n]+)>|([^\s()]+))\)")
        .expect("固定の正規表現")
});
static WIKI_IMAGE_ANY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"!\[\[([^\]|\n]+?)(?:\|(\d+))?\]\]").expect("固定の正規表現"));

/// 文の途中の画像（行の中の範囲と画像）。画像の拡張子のものだけ（`![[メモ]]` はメモの埋め込みなので対象外）。
/// ネットの画像（`https://`）は表示しないので対象外（文字のまま残す。Electron 版と同じ）
pub fn inline_images(text: &str) -> Vec<(std::ops::Range<usize>, ImageRef)> {
    let width = |m: Option<regex::Match>| m.and_then(|w| w.as_str().parse().ok());
    let mut out: Vec<_> = MD_IMAGE_ANY
        .captures_iter(text)
        .filter_map(|c| {
            let href = c.get(3).or(c.get(4))?.as_str();
            if !is_image(&percent_decode(href)) {
                return None;
            }
            let image = ImageRef {
                target: ImageTarget::Path(href.to_owned()),
                width: width(c.get(2)),
                alt: c.get(1).map_or_else(String::new, |m| m.as_str().to_owned()),
            };
            Some((c.get(0)?.range(), image))
        })
        .collect();
    out.extend(WIKI_IMAGE_ANY.captures_iter(text).filter_map(|c| {
        let name = c.get(1)?.as_str().trim();
        if !is_image(name) {
            return None;
        }
        let image = ImageRef {
            target: ImageTarget::Wiki(name.to_owned()),
            width: width(c.get(2)),
            alt: String::new(),
        };
        Some((c.get(0)?.range(), image))
    }));
    out.sort_by_key(|(r, _)| r.start);
    out
}

/// 画像として描く行き先か（符号を戻した後の文字で見る）。画像の拡張子で、URL（`https:` など）・ドライブ名・
/// `/` で始まるもの（ルートの外）でないもの。`![[メモ]]` はメモへのリンクのまま残す（Electron 版の images.js 48・58 行）
fn is_image(t: &str) -> bool {
    !t.is_empty()
        && !t.starts_with(['/', '\\'])
        && !t.contains([':', '\0'])
        && crate::image_store::is_image_path(Path::new(t))
}

/// 行が画像 1 つだけなら、その画像（前後の空白は許す）。画像として描かないもの（`is_image`）は None
pub fn image_line(text: &str) -> Option<ImageRef> {
    let t = text.trim();
    if let Some(c) = MD_IMAGE.captures(t) {
        let href = c.get(3).or(c.get(4))?.as_str();
        if !is_image(&percent_decode(href)) {
            return None;
        }
        return Some(ImageRef {
            target: ImageTarget::Path(href.to_owned()),
            width: c.get(2).and_then(|w| w.as_str().parse().ok()),
            alt: c.get(1).map_or_else(String::new, |m| m.as_str().to_owned()),
        });
    }
    let c = WIKI_IMAGE.captures(t)?;
    let name = c.get(1)?.as_str().trim();
    if !is_image(name) {
        return None;
    }
    Some(ImageRef {
        target: ImageTarget::Wiki(name.to_owned()),
        width: c.get(2).and_then(|w| w.as_str().parse().ok()),
        alt: String::new(),
    })
}

/// 画像だけの行の、画像の書き方の範囲（行の中の位置。前後の空白は含まない）。画像だけの行でなければ None
pub fn image_line_range(text: &str) -> Option<std::ops::Range<usize>> {
    image_line(text)?;
    Some(text.len() - text.trim_start().len()..text.trim_end().len())
}

/// 位置 `pos` が画像の範囲 `range` の中（両端を除く）なら、進む向き（`forward`）の端へ押し出す。
/// 画像は 1 文字として扱い、カーソルを中に入れない（Electron 版の atomicRanges と同じ）
pub fn snap_out(range: &std::ops::Range<usize>, pos: usize, forward: bool) -> usize {
    if range.start < pos && pos < range.end {
        if forward { range.end } else { range.start }
    } else {
        pos
    }
}

/// 画像の書き方（`markup`。画像 1 つだけ）を、幅を変えて書き直す（`None` で元の大きさ）。
/// 説明と行き先は書いてあったとおりに残す（Electron 版の images.js の setWidth と同じ）
pub fn with_width(markup: &str, width: Option<u32>) -> Option<String> {
    let w = width.map(|w| format!("|{w}")).unwrap_or_default();
    if let Some(c) = MD_IMAGE.captures(markup) {
        let alt = c.get(1).map_or("", |m| m.as_str());
        let dest = match c.get(3) {
            Some(d) => format!("<{}>", d.as_str()),
            None => c.get(4)?.as_str().to_owned(),
        };
        return Some(format!("![{alt}{w}]({dest})"));
    }
    let c = WIKI_IMAGE.captures(markup)?;
    Some(format!("![[{}{w}]]", c.get(1)?.as_str()))
}

/// `%20` などを戻す（UTF-8 として読めなければ元のまま）
fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && s.is_char_boundary(i + 3)
            && let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16)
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

/// `..` と `.` を畳んだパス（ファイルには触らない）
fn normalize(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// 画像のファイルの場所。`memo_dir` はメモのフォルダ、`root` は開いているフォルダ。
/// ルートの外・ネットの画像・見つからないものは None。
/// フォルダの外のメモは `root` が無い。メモのフォルダの中だけを見て、名前だけの画像を下のフォルダまで探さない
/// （ダウンロードやホームなど、大きいフォルダのことがあり、探す間に画面が止まる）
pub fn resolve(target: &ImageTarget, memo_dir: &Path, root: Option<&Path>) -> Option<PathBuf> {
    let inside = |p: &Path| normalize(p).starts_with(normalize(root.unwrap_or(memo_dir)));
    match target {
        ImageTarget::Path(href) => {
            if href.contains("://") || href.starts_with("data:") {
                return None;
            }
            let href = percent_decode(href);
            let path = normalize(&memo_dir.join(&href));
            // メモのフォルダに無い `images/名前` は、一時置き場（保存前に貼った画像）も見る
            (inside(&path) && path.is_file())
                .then_some(path)
                .or_else(|| crate::image_store::staged_image(&href))
        }
        ImageTarget::Wiki(name) => {
            // まずメモのフォルダ、次に images/、無ければルートの中を浅い順に探す
            [memo_dir.join(name), memo_dir.join("images").join(name)]
                .into_iter()
                .find(|p| inside(p) && p.is_file())
                .or_else(|| find_shallowest(root?, name, 6))
        }
    }
}

/// ルートの中から、名前の一致するファイルを浅い順に探す（`.` で始まるフォルダは見ない）
fn find_shallowest(root: &Path, name: &str, max_depth: usize) -> Option<PathBuf> {
    let mut level = vec![root.to_path_buf()];
    for _ in 0..=max_depth {
        let mut next = Vec::new();
        for dir in &level {
            let Ok(entries) = std::fs::read_dir(dir) else {
                continue;
            };
            for e in entries.flatten() {
                let p = e.path();
                let file_name = e.file_name();
                let n = file_name.to_string_lossy();
                if p.is_dir() {
                    if !n.starts_with('.') {
                        next.push(p);
                    }
                } else if n.eq_ignore_ascii_case(name) {
                    return Some(p);
                }
            }
        }
        if next.is_empty() {
            return None;
        }
        level = next;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    // Electron 版（livepreview.js の atomicRanges）: 画像は 1 文字として扱い、カーソルは中に入らない
    #[test]
    fn 画像だけの行の画像の範囲とカーソルの押し出し() {
        assert_eq!(image_line_range("  ![青](images/a.png) "), Some(2..22));
        assert_eq!(image_line_range("文 ![青](images/a.png)"), None);
        let r = 2..22;
        // 中に来たら、進む向きの端へ
        assert_eq!(snap_out(&r, 3, true), 22);
        assert_eq!(snap_out(&r, 21, false), 2);
        // 端と外はそのまま
        assert_eq!(snap_out(&r, 2, true), 2);
        assert_eq!(snap_out(&r, 22, false), 22);
        assert_eq!(snap_out(&r, 0, true), 0);
    }

    #[test]
    fn parses_image_lines() {
        assert_eq!(
            image_line("![構成図](images/arch.png)"),
            Some(ImageRef {
                target: ImageTarget::Path("images/arch.png".into()),
                width: None,
                alt: "構成図".into()
            })
        );
        assert_eq!(image_line("![図|300](a.png)").unwrap().width, Some(300));
        assert_eq!(
            image_line("![図](<assets/空白 入り.png>)").unwrap().target,
            ImageTarget::Path("assets/空白 入り.png".into())
        );
        assert_eq!(
            image_line("![[arch.png|200]]"),
            Some(ImageRef {
                target: ImageTarget::Wiki("arch.png".into()),
                width: Some(200),
                alt: String::new()
            })
        );
        // 文の途中の画像・ふつうのリンクは対象外
        assert_eq!(image_line("見て ![図](a.png)"), None);
        assert_eq!(image_line("[図](a.png)"), None);
    }

    // Electron 版（images.js 43〜66 行の imageRef・imageOf）: 画像でないもの・ネット・ルートの外は画像にしない（文字かリンクのまま）
    #[test]
    fn 画像でない埋め込みは画像だけの行にしない() {
        assert_eq!(image_line("![[会議メモ]]"), None);
        assert_eq!(image_line("![図](https://example.com/a.png)"), None);
        assert_eq!(image_line("![資料](docs/a.pdf)"), None);
        assert_eq!(image_line("![図](/abs/a.png)"), None);
        assert_eq!(image_line("![図](C:/x/a.png)"), None);
        assert_eq!(image_line_range("![[会議メモ]]"), None);
        // %20 などは戻してから見る
        assert!(image_line("![図](a%20b.png)").is_some());
    }

    #[test]
    fn finds_inline_images() {
        let t = "前 ![図|120](images/a.png) 中 ![[b.jpg]] ![[メモ]] ![外](https://x.jp/c.png) 後";
        let got = inline_images(t);
        assert_eq!(got.len(), 2);
        assert_eq!(&t[got[0].0.clone()], "![図|120](images/a.png)");
        assert_eq!(got[0].1.width, Some(120));
        assert_eq!(got[1].1.target, ImageTarget::Wiki("b.jpg".into()));
        assert!(inline_images("ふつうの [リンク](a.md)").is_empty());
    }

    #[test]
    fn rewrites_width() {
        assert_eq!(
            with_width("![構成図](images/a.png)", Some(300)).as_deref(),
            Some("![構成図|300](images/a.png)")
        );
        assert_eq!(
            with_width("![図|300](<a b.png>)", Some(40)).as_deref(),
            Some("![図|40](<a b.png>)")
        );
        assert_eq!(
            with_width("![図|300](a.png)", None).as_deref(),
            Some("![図](a.png)")
        );
        assert_eq!(
            with_width("![[a.png|200]]", Some(640)).as_deref(),
            Some("![[a.png|640]]")
        );
        assert_eq!(
            with_width("![[a.png]]", None).as_deref(),
            Some("![[a.png]]")
        );
        assert_eq!(with_width("[図](a.png)", Some(1)), None);
    }

    #[test]
    fn resolves_inside_root_only() {
        let root = std::env::temp_dir().join(format!("jade-gpui-img-{}", std::process::id()));
        let memo_dir = root.join("sub");
        std::fs::create_dir_all(memo_dir.join("images")).unwrap();
        std::fs::create_dir_all(root.join("deep").join("x")).unwrap();
        std::fs::write(memo_dir.join("images").join("a b.png"), b"x").unwrap();
        std::fs::write(root.join("deep").join("x").join("w.png"), b"x").unwrap();

        let p = ImageTarget::Path("images/a%20b.png".into());
        assert_eq!(
            resolve(&p, &memo_dir, Some(&root)),
            Some(memo_dir.join("images").join("a b.png"))
        );
        let w = ImageTarget::Wiki("a b.png".into());
        assert!(resolve(&w, &memo_dir, Some(&root)).is_some());
        let deep = ImageTarget::Wiki("w.png".into());
        assert_eq!(
            resolve(&deep, &memo_dir, Some(&root)),
            Some(root.join("deep").join("x").join("w.png"))
        );
        // ルートの外・ネット・無いものは None
        assert_eq!(
            resolve(
                &ImageTarget::Path("../../x.png".into()),
                &memo_dir,
                Some(&root)
            ),
            None
        );
        assert_eq!(
            resolve(
                &ImageTarget::Path("https://a.jp/x.png".into()),
                &memo_dir,
                Some(&root)
            ),
            None
        );
        assert_eq!(
            resolve(
                &ImageTarget::Wiki("none.png".into()),
                &memo_dir,
                Some(&root)
            ),
            None
        );
        std::fs::remove_dir_all(&root).unwrap();
    }
}
