//! 同梱物（描画のページ・Mermaid・KaTeX・KaTeX のフォント）。実行ファイルに埋め込み、使うときにフォルダへ書き出す。
//!
//! WebView2 は、フォルダを仮想ホスト名に割り当てて読ませる（file:// では ES Module とフォントが読めない）。
//! そのため、実行ファイルの中の同梱物を、版ごとのフォルダ（`%LOCALAPPDATA%\jade-gpui\webview\<版>\`）へ書き出す。
//! 出典と版は `assets/webview/README.md`。

use crate::i18n::tf;
use std::path::{Path, PathBuf};

/// 同梱物（フォルダの中での場所, 中身）
const FILES: &[(&str, &[u8])] = &[
    (
        "page.html",
        include_bytes!("../../assets/webview/page.html"),
    ),
    (
        "mermaid.min.js",
        include_bytes!("../../assets/webview/mermaid.min.js"),
    ),
    ("katex.js", include_bytes!("../../assets/webview/katex.js")),
    (
        "katex/katex.min.css",
        include_bytes!("../../assets/webview/katex/katex.min.css"),
    ),
    (
        "katex/fonts/KaTeX_AMS-Regular.ttf",
        include_bytes!("../../assets/webview/katex/fonts/KaTeX_AMS-Regular.ttf"),
    ),
    (
        "katex/fonts/KaTeX_AMS-Regular.woff2",
        include_bytes!("../../assets/webview/katex/fonts/KaTeX_AMS-Regular.woff2"),
    ),
    (
        "katex/fonts/KaTeX_Caligraphic-Bold.ttf",
        include_bytes!("../../assets/webview/katex/fonts/KaTeX_Caligraphic-Bold.ttf"),
    ),
    (
        "katex/fonts/KaTeX_Caligraphic-Bold.woff2",
        include_bytes!("../../assets/webview/katex/fonts/KaTeX_Caligraphic-Bold.woff2"),
    ),
    (
        "katex/fonts/KaTeX_Caligraphic-Regular.ttf",
        include_bytes!("../../assets/webview/katex/fonts/KaTeX_Caligraphic-Regular.ttf"),
    ),
    (
        "katex/fonts/KaTeX_Caligraphic-Regular.woff2",
        include_bytes!("../../assets/webview/katex/fonts/KaTeX_Caligraphic-Regular.woff2"),
    ),
    (
        "katex/fonts/KaTeX_Fraktur-Bold.ttf",
        include_bytes!("../../assets/webview/katex/fonts/KaTeX_Fraktur-Bold.ttf"),
    ),
    (
        "katex/fonts/KaTeX_Fraktur-Bold.woff2",
        include_bytes!("../../assets/webview/katex/fonts/KaTeX_Fraktur-Bold.woff2"),
    ),
    (
        "katex/fonts/KaTeX_Fraktur-Regular.ttf",
        include_bytes!("../../assets/webview/katex/fonts/KaTeX_Fraktur-Regular.ttf"),
    ),
    (
        "katex/fonts/KaTeX_Fraktur-Regular.woff2",
        include_bytes!("../../assets/webview/katex/fonts/KaTeX_Fraktur-Regular.woff2"),
    ),
    (
        "katex/fonts/KaTeX_Main-Bold.ttf",
        include_bytes!("../../assets/webview/katex/fonts/KaTeX_Main-Bold.ttf"),
    ),
    (
        "katex/fonts/KaTeX_Main-Bold.woff2",
        include_bytes!("../../assets/webview/katex/fonts/KaTeX_Main-Bold.woff2"),
    ),
    (
        "katex/fonts/KaTeX_Main-BoldItalic.ttf",
        include_bytes!("../../assets/webview/katex/fonts/KaTeX_Main-BoldItalic.ttf"),
    ),
    (
        "katex/fonts/KaTeX_Main-BoldItalic.woff2",
        include_bytes!("../../assets/webview/katex/fonts/KaTeX_Main-BoldItalic.woff2"),
    ),
    (
        "katex/fonts/KaTeX_Main-Italic.ttf",
        include_bytes!("../../assets/webview/katex/fonts/KaTeX_Main-Italic.ttf"),
    ),
    (
        "katex/fonts/KaTeX_Main-Italic.woff2",
        include_bytes!("../../assets/webview/katex/fonts/KaTeX_Main-Italic.woff2"),
    ),
    (
        "katex/fonts/KaTeX_Main-Regular.ttf",
        include_bytes!("../../assets/webview/katex/fonts/KaTeX_Main-Regular.ttf"),
    ),
    (
        "katex/fonts/KaTeX_Main-Regular.woff2",
        include_bytes!("../../assets/webview/katex/fonts/KaTeX_Main-Regular.woff2"),
    ),
    (
        "katex/fonts/KaTeX_Math-BoldItalic.ttf",
        include_bytes!("../../assets/webview/katex/fonts/KaTeX_Math-BoldItalic.ttf"),
    ),
    (
        "katex/fonts/KaTeX_Math-BoldItalic.woff2",
        include_bytes!("../../assets/webview/katex/fonts/KaTeX_Math-BoldItalic.woff2"),
    ),
    (
        "katex/fonts/KaTeX_Math-Italic.ttf",
        include_bytes!("../../assets/webview/katex/fonts/KaTeX_Math-Italic.ttf"),
    ),
    (
        "katex/fonts/KaTeX_Math-Italic.woff2",
        include_bytes!("../../assets/webview/katex/fonts/KaTeX_Math-Italic.woff2"),
    ),
    (
        "katex/fonts/KaTeX_SansSerif-Bold.ttf",
        include_bytes!("../../assets/webview/katex/fonts/KaTeX_SansSerif-Bold.ttf"),
    ),
    (
        "katex/fonts/KaTeX_SansSerif-Bold.woff2",
        include_bytes!("../../assets/webview/katex/fonts/KaTeX_SansSerif-Bold.woff2"),
    ),
    (
        "katex/fonts/KaTeX_SansSerif-Italic.ttf",
        include_bytes!("../../assets/webview/katex/fonts/KaTeX_SansSerif-Italic.ttf"),
    ),
    (
        "katex/fonts/KaTeX_SansSerif-Italic.woff2",
        include_bytes!("../../assets/webview/katex/fonts/KaTeX_SansSerif-Italic.woff2"),
    ),
    (
        "katex/fonts/KaTeX_SansSerif-Regular.ttf",
        include_bytes!("../../assets/webview/katex/fonts/KaTeX_SansSerif-Regular.ttf"),
    ),
    (
        "katex/fonts/KaTeX_SansSerif-Regular.woff2",
        include_bytes!("../../assets/webview/katex/fonts/KaTeX_SansSerif-Regular.woff2"),
    ),
    (
        "katex/fonts/KaTeX_Script-Regular.ttf",
        include_bytes!("../../assets/webview/katex/fonts/KaTeX_Script-Regular.ttf"),
    ),
    (
        "katex/fonts/KaTeX_Script-Regular.woff2",
        include_bytes!("../../assets/webview/katex/fonts/KaTeX_Script-Regular.woff2"),
    ),
    (
        "katex/fonts/KaTeX_Size1-Regular.ttf",
        include_bytes!("../../assets/webview/katex/fonts/KaTeX_Size1-Regular.ttf"),
    ),
    (
        "katex/fonts/KaTeX_Size1-Regular.woff2",
        include_bytes!("../../assets/webview/katex/fonts/KaTeX_Size1-Regular.woff2"),
    ),
    (
        "katex/fonts/KaTeX_Size2-Regular.ttf",
        include_bytes!("../../assets/webview/katex/fonts/KaTeX_Size2-Regular.ttf"),
    ),
    (
        "katex/fonts/KaTeX_Size2-Regular.woff2",
        include_bytes!("../../assets/webview/katex/fonts/KaTeX_Size2-Regular.woff2"),
    ),
    (
        "katex/fonts/KaTeX_Size3-Regular.ttf",
        include_bytes!("../../assets/webview/katex/fonts/KaTeX_Size3-Regular.ttf"),
    ),
    (
        "katex/fonts/KaTeX_Size3-Regular.woff2",
        include_bytes!("../../assets/webview/katex/fonts/KaTeX_Size3-Regular.woff2"),
    ),
    (
        "katex/fonts/KaTeX_Size4-Regular.ttf",
        include_bytes!("../../assets/webview/katex/fonts/KaTeX_Size4-Regular.ttf"),
    ),
    (
        "katex/fonts/KaTeX_Size4-Regular.woff2",
        include_bytes!("../../assets/webview/katex/fonts/KaTeX_Size4-Regular.woff2"),
    ),
    (
        "katex/fonts/KaTeX_Typewriter-Regular.ttf",
        include_bytes!("../../assets/webview/katex/fonts/KaTeX_Typewriter-Regular.ttf"),
    ),
    (
        "katex/fonts/KaTeX_Typewriter-Regular.woff2",
        include_bytes!("../../assets/webview/katex/fonts/KaTeX_Typewriter-Regular.woff2"),
    ),
];

/// 同梱物を書き出すフォルダの名前。同梱物を変えたときに、古いフォルダと混ざらないよう版を付ける
const DIR_VERSION: &str = "1";

/// WebView2 が使うフォルダ（`<base>\webview\`）の下の、描画のページのフォルダ
pub fn site_dir(base: &Path) -> PathBuf {
    base.join("site").join(DIR_VERSION)
}

/// WebView2 のユーザーデータのフォルダ
pub fn profile_dir(base: &Path) -> PathBuf {
    base.join("profile")
}

/// 書き出す先のもと（`%LOCALAPPDATA%\jade-gpui\webview`。無ければ一時フォルダの下）。
/// テストでは、ユーザーのアプリのプロファイルを掴まないよう、一時フォルダの下の別の場所を使う
pub fn base_dir() -> PathBuf {
    if cfg!(test) {
        return std::env::temp_dir().join("jade-gpui-test").join("webview");
    }
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("jade-gpui")
        .join("webview")
}

/// 同梱物をフォルダへ書き出す。同じ中身のファイルは書き直さない
pub fn export(dir: &Path) -> Result<(), String> {
    for (name, bytes) in FILES {
        let path = dir.join(name);
        if std::fs::read(&path).is_ok_and(|have| have == *bytes) {
            continue;
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| tf!("{path} を作れません: {e}", path = parent.display(), e = e))?;
        }
        std::fs::write(&path, bytes)
            .map_err(|e| tf!("{path} を書き出せません: {e}", path = path.display(), e = e))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 書き出して_2_回目は書き直さない() {
        let dir = std::env::temp_dir().join(format!("jade-assets-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        export(&dir).unwrap();
        for (name, bytes) in FILES {
            assert_eq!(std::fs::read(dir.join(name)).unwrap(), *bytes, "{name}");
        }
        // 2 回目は、更新日時が変わらない（書き直していない）
        let stamp = |n: &str| std::fs::metadata(dir.join(n)).unwrap().modified().unwrap();
        let before = stamp("mermaid.min.js");
        std::thread::sleep(std::time::Duration::from_millis(30));
        export(&dir).unwrap();
        assert_eq!(stamp("mermaid.min.js"), before);
        // 壊れたファイルは直す
        std::fs::write(dir.join("page.html"), b"x").unwrap();
        export(&dir).unwrap();
        assert_eq!(std::fs::read(dir.join("page.html")).unwrap(), FILES[0].1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn 描画のページが必要な関数を持つ() {
        let html = std::str::from_utf8(FILES[0].1).unwrap();
        for f in [
            "jadeReady",
            "mermaidSvg",
            "mathSvg",
            "domToSvg",
            "bake",
            "foreignToText",
            "exportPieces",
        ] {
            assert!(html.contains(f), "{f}");
        }
    }
}
