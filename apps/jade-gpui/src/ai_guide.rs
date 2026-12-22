//! AI 向けの書式ガイド（Electron 版の main/vault.js の placeAiGuide。GPUI に依存しない部分）。
//! ルート（メモを置くフォルダ）の直下に、AI（Codex・Claude など）が読む書式ガイドを置く。
//! - `AGENTS.md` … ガイドの本文（assets/ai-guide.md。Electron 版の renderer/ai-guide.md と同じもの）。
//!   `overwrite` でなければ、既にあるときは書かない
//! - `CLAUDE.md` … 「AGENTS.md を読む」だけの数行。利用者が書いたものかもしれないので、既にあれば書かない

use crate::i18n::{Lang, tf};
use std::path::Path;

/// ガイドの本文（改行は LF）
pub const GUIDE: &str = include_str!("../assets/ai-guide.md");

/// CLAUDE.md の中身（Electron 版と同じ）
pub const CLAUDE_MD: &str =
    "# このフォルダについて\n\nメモの書式は @AGENTS.md に従ってください。\n";

/// 置いた結果（true: 書いた / false: 既にあったので書かなかった）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placed {
    pub agents: bool,
    pub claude: bool,
}

/// 英語のガイドの本文（ai-guide.md と同じ章立てで訳したもの。docs/i18n.md の「ヘルプと書式ガイド」）
const GUIDE_EN: &str = include_str!("../assets/ai-guide.en.md");

/// 英語の CLAUDE.md の中身
const CLAUDE_MD_EN: &str = "# About this folder\n\nFollow @AGENTS.md for the note format.\n";

/// 言語 `lang` の書式ガイドの本文（置いたときの画面の言語で選ぶ。置いた後に言語を替えても、ファイルは替えない）
pub fn guide(lang: Lang) -> &'static str {
    match lang {
        Lang::Ja => GUIDE,
        Lang::En => GUIDE_EN,
    }
}

/// 言語 `lang` の CLAUDE.md の中身
pub fn claude_md(lang: Lang) -> &'static str {
    match lang {
        Lang::Ja => CLAUDE_MD,
        Lang::En => CLAUDE_MD_EN,
    }
}

/// `dir` の直下に AGENTS.md・CLAUDE.md を、画面の言語で置く
pub fn place(dir: &Path, overwrite: bool) -> Result<Placed, String> {
    place_in(dir, overwrite, jade_core::i18n::lang())
}

/// `dir` の直下に AGENTS.md・CLAUDE.md を、言語 `lang` で置く
pub fn place_in(dir: &Path, overwrite: bool, lang: Lang) -> Result<Placed, String> {
    let write = |name: &str, text: &str, force: bool| -> Result<bool, String> {
        let file = dir.join(name);
        if !force && file.exists() {
            return Ok(false);
        }
        std::fs::write(&file, text.replace("\r\n", "\n"))
            .map_err(|e| tf!("{name} を書けません: {e}", name = name, e = e))?;
        Ok(true)
    };
    Ok(Placed {
        agents: write("AGENTS.md", guide(lang), overwrite)?,
        claude: write("CLAUDE.md", claude_md(lang), false)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_without_touching_existing_claude_md() {
        let d = std::env::temp_dir().join(format!("jade-gpui-aiguide-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        // 初めて: 両方書く
        assert_eq!(
            place(&d, false).unwrap(),
            Placed {
                agents: true,
                claude: true
            }
        );
        let agents = std::fs::read_to_string(d.join("AGENTS.md")).unwrap();
        assert!(agents.starts_with("# このフォルダについて"));
        assert!(!agents.contains('\r'));
        // 2 回目: どちらも既にあるので書かない
        std::fs::write(d.join("CLAUDE.md"), "自分で書いた").unwrap();
        assert_eq!(
            place(&d, false).unwrap(),
            Placed {
                agents: false,
                claude: false
            }
        );
        // 置き換え: AGENTS.md だけ書き、CLAUDE.md は触らない
        std::fs::write(d.join("AGENTS.md"), "古い").unwrap();
        assert!(place(&d, true).unwrap().agents);
        assert_eq!(
            std::fs::read_to_string(d.join("AGENTS.md")).unwrap(),
            agents
        );
        assert_eq!(
            std::fs::read_to_string(d.join("CLAUDE.md")).unwrap(),
            "自分で書いた"
        );
        std::fs::remove_dir_all(&d).unwrap();
    }

    // ---------- 英語の書式ガイド（英語の画面で置くと、英語の版を置く。docs/i18n.md） ----------

    #[test]
    fn 英語の画面で置くと_英語の書式ガイドとclaude_mdを置く() {
        let d = tempfile::tempdir().unwrap();
        place_in(d.path(), false, Lang::En).unwrap();
        let agents = std::fs::read_to_string(d.path().join("AGENTS.md")).unwrap();
        let claude = std::fs::read_to_string(d.path().join("CLAUDE.md")).unwrap();
        assert!(
            agents.starts_with("# About this folder"),
            "{:?}",
            agents.lines().next()
        );
        assert!(claude.starts_with("# About this folder"), "{claude:?}");
        assert!(claude.contains("@AGENTS.md"));
        for (name, text) in [("AGENTS.md", &agents), ("CLAUDE.md", &claude)] {
            let ja = crate::doc_parity::japanese_in_prose(text);
            assert!(
                ja.is_empty(),
                "英語の {name} の地の文に日本語の字がある（行, 字）: {ja:?}"
            );
        }
    }

    #[test]
    fn 日本語の画面で置くと_今までの日本語の書式ガイド() {
        let d = tempfile::tempdir().unwrap();
        place_in(d.path(), false, Lang::Ja).unwrap();
        let agents = std::fs::read_to_string(d.path().join("AGENTS.md")).unwrap();
        assert_eq!(agents, GUIDE.replace("\r\n", "\n"));
        assert_eq!(
            std::fs::read_to_string(d.path().join("CLAUDE.md")).unwrap(),
            CLAUDE_MD
        );
    }

    #[test]
    fn 英語の書式ガイドは日本語と同じ章立て_コードブロック_表_コールアウト() {
        use crate::doc_parity::outline;
        assert_eq!(outline(guide(Lang::En)), outline(guide(Lang::Ja)));
    }

    /// Electron 版のガイドと同じ内容か（環境変数 JADE_DIR で Electron 版の場所を指したときだけ比べる）
    #[test]
    fn same_as_electron() {
        let Ok(dir) = std::env::var("JADE_DIR") else {
            return;
        };
        let theirs = std::fs::read_to_string(Path::new(&dir).join("renderer").join("ai-guide.md"))
            .unwrap()
            .replace("\r\n", "\n");
        assert_eq!(GUIDE.replace("\r\n", "\n"), theirs);
    }
}
