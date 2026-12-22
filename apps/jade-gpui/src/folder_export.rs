//! フォルダ単位の書き出し（Electron 版の export.js の exportFolder と main/files.js の exportFolderFiles。
//! GPUI に依存しない部分）。
//! - 選んだ書き出し先の中に「フォルダ名」のフォルダを作り（あれば「名前 (2)」）、フォルダの階層をそのままファイルの階層にする
//! - 1 メモを 1 つの .md にする。本文が参照する `images/…` の画像も、書き出し先のメモのフォルダの images にコピーする
//!   （よそのツールの書き方（相対パス・`![[名前]]`）の画像は、書き出し先で同じ場所に置けるとは限らないので書き出さない）
//! - ファイル名・フォルダ名に使えない文字は全角にする

use crate::i18n::{tf, tr};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;

/// 書き出すメモ 1 件
#[derive(Debug, Clone)]
pub struct ExportFile {
    /// 書き出し先のサブフォルダ（選んだフォルダからの階層）
    pub dirs: Vec<String>,
    /// タイトル（ファイル名にする）
    pub name: String,
    /// ファイルの中身（frontmatter を含む）
    pub content: String,
    /// 本文（画像の参照を探す）
    pub body: String,
    /// メモの実際のフォルダ（画像を探す）
    pub memo_dir: PathBuf,
}

/// ファイル名・フォルダ名に使えない文字を全角にする（末尾の `.` と空白は除く。空なら「無題」。Electron 版の safeName と同じ）
pub fn safe_name(s: &str) -> String {
    let wide: String = s
        .chars()
        .map(|c| match c {
            '\\' => '＼',
            '/' => '／',
            ':' => '：',
            '*' => '＊',
            '?' => '？',
            '"' => '”',
            '<' => '＜',
            '>' => '＞',
            '|' => '｜',
            c => c,
        })
        .collect();
    let t = wide.trim_end_matches(['.', ' ']).trim();
    if t.is_empty() {
        tr("無題").into()
    } else {
        t.to_owned()
    }
}

/// 同じ名前があれば「名前 (2)」のように重ならない場所にする（ファイルなら拡張子の前に付ける）
pub fn unique_path(p: &Path, is_file: bool) -> PathBuf {
    if !p.exists() {
        return p.to_path_buf();
    }
    let parent = p.parent().unwrap_or(Path::new(""));
    let (stem, ext) = if is_file {
        (
            p.file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default(),
            p.extension()
                .map(|e| format!(".{}", e.to_string_lossy()))
                .unwrap_or_default(),
        )
    } else {
        (
            p.file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default(),
            String::new(),
        )
    };
    (2..)
        .map(|n| parent.join(format!("{stem} ({n}){ext}")))
        .find(|c| !c.exists())
        .expect("いつかは空いている名前がある")
}

/// 認証情報らしき内容を含むか（書き出す前に確かめる。Electron 版の looksSensitive と同じ）
pub fn looks_sensitive(s: &str) -> bool {
    static RE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)pass|パスワード|pwd|token|secret|キー").expect("固定の正規表現")
    });
    RE.is_match(s)
}

/// 認証情報らしき内容を含むメモの名前（書き出す前に確かめる）。
/// Electron 版は本文だけを書くので本文を見るが、こちらは frontmatter も書くので、書く中身の全部を見る
pub fn risky_names(files: &[ExportFile]) -> Vec<&str> {
    files
        .iter()
        .filter(|f| looks_sensitive(&f.content))
        .map(|f| f.name.as_str())
        .collect()
}

/// 書き出す。`dest` は選んだ書き出し先、`root_name` は作るフォルダの名前。戻り値は作ったフォルダ
pub fn export_folder(
    dest: &Path,
    root_name: &str,
    files: &[ExportFile],
) -> Result<PathBuf, String> {
    let root = unique_path(&dest.join(safe_name(root_name)), false);
    std::fs::create_dir_all(&root).map_err(|e| tf!("フォルダを作れません: {e}", e = e))?;
    for f in files {
        let dir = f
            .dirs
            .iter()
            .fold(root.clone(), |d, s| d.join(safe_name(s)));
        std::fs::create_dir_all(&dir).map_err(|e| tf!("フォルダを作れません: {e}", e = e))?;
        let path = unique_path(&dir.join(format!("{}.md", safe_name(&f.name))), true);
        std::fs::write(&path, &f.content).map_err(|e| {
            tf!(
                "書き出せません: {path}（{e}）",
                path = path.display(),
                e = e
            )
        })?;
        // 本文が参照する images の画像を、書き出し先のメモのフォルダの images にコピーする
        for name in crate::image_store::referenced_images(&f.body) {
            let src = Some(f.memo_dir.join(crate::image_store::IMAGE_DIR).join(name))
                .filter(|p| p.is_file())
                .or_else(|| crate::image_store::staged_image(&format!("images/{name}")));
            let Some(src) = src else {
                continue;
            };
            let images = dir.join(crate::image_store::IMAGE_DIR);
            std::fs::create_dir_all(&images)
                .map_err(|e| tf!("フォルダを作れません: {e}", e = e))?;
            std::fs::copy(&src, images.join(name))
                .map_err(|e| tf!("画像をコピーできません: {name}（{e}）", name = name, e = e))?;
        }
    }
    Ok(root)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("jade-gpui-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn names() {
        assert_eq!(safe_name("a/b:c?. "), "a／b：c？");
        assert_eq!(safe_name(" . "), "無題");
        assert!(looks_sensitive("APIトークン: x token"));
        assert!(!looks_sensitive("ふつうのメモ"));
    }

    #[test]
    fn frontmatterだけにある秘密の値も_書き出す前に確かめる() {
        let file = |name: &str, content: &str, body: &str| ExportFile {
            dirs: vec![],
            name: name.into(),
            content: content.into(),
            body: body.into(),
            memo_dir: PathBuf::new(),
        };
        let files = vec![
            file("鍵", "---\napi_token: abc123\n---\n本文", "本文"),
            file("ふつう", "---\ntags: [x]\n---\n本文", "本文"),
            file("本文に", "パスワード: x", "パスワード: x"),
        ];
        assert_eq!(risky_names(&files), ["鍵", "本文に"]);
    }

    #[test]
    fn exports_with_dirs_and_images() {
        let src = temp("fexp-src");
        let dest = temp("fexp-dest");
        std::fs::create_dir_all(src.join("sub").join("images")).unwrap();
        std::fs::write(src.join("sub").join("images").join("a.png"), b"a").unwrap();
        let files = vec![
            ExportFile {
                dirs: vec![],
                name: "上".into(),
                content: "---\ntags: [x]\n---\n上".into(),
                body: "上".into(),
                memo_dir: src.clone(),
            },
            ExportFile {
                dirs: vec!["sub".into()],
                name: "図: 1".into(),
                content: "![図](images/a.png)".into(),
                body: "![図](images/a.png)".into(),
                memo_dir: src.join("sub"),
            },
        ];
        let root = export_folder(&dest, "V", &files).unwrap();
        assert_eq!(root, dest.join("V"));
        assert_eq!(
            std::fs::read_to_string(root.join("上.md")).unwrap(),
            "---\ntags: [x]\n---\n上"
        );
        assert!(root.join("sub").join("図： 1.md").is_file());
        assert!(root.join("sub").join("images").join("a.png").is_file());
        // もう一度書き出すと「V (2)」
        assert_eq!(
            export_folder(&dest, "V", &files).unwrap(),
            dest.join("V (2)")
        );
        std::fs::remove_dir_all(&src).unwrap();
        std::fs::remove_dir_all(&dest).unwrap();
    }
}
