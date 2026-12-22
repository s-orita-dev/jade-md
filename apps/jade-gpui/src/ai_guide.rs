//! AI 向けの書式ガイド（Electron 版の main/vault.js の placeAiGuide。GPUI に依存しない部分）。
//! ルート（メモを置くフォルダ）の直下に、AI（Codex・Claude など）が読む書式ガイドを置く。
//! - `AGENTS.md` … ガイドの本文（assets/ai-guide.md。Electron 版の renderer/ai-guide.md と同じもの）。
//!   `overwrite` でなければ、既にあるときは書かない
//! - `CLAUDE.md` … 「AGENTS.md を読む」だけの数行。利用者が書いたものかもしれないので、既にあれば書かない

use crate::i18n::tf;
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

/// `dir` の直下に AGENTS.md・CLAUDE.md を置く
pub fn place(dir: &Path, overwrite: bool) -> Result<Placed, String> {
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
        agents: write("AGENTS.md", GUIDE, overwrite)?,
        claude: write("CLAUDE.md", CLAUDE_MD, false)?,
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
