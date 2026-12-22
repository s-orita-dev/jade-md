//! メモの履歴（保存で中身が変わるたびに、変わる前の中身を「版」として残す）。
//!
//! Electron 版の `main/history.js` と同じ置き場所・形式にする（どちらで保存しても、同じ履歴に残る）。
//! - `%APPDATA%\Jade\history\<フォルダ名>\<保存した時刻（ミリ秒、13 桁）>.md` と `meta.json`
//! - フォルダ名は、ファイルの絶対パスを小文字にしたものの SHA-1 の先頭 20 文字（16 進）
//! - 1 メモにつき新しいものから 50 件まで残す
//! - 版の中身は、frontmatter を含むファイルの中身（LF にそろえたもの）

use crate::i18n::{tf, tr};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// 1 メモに残す版の数
pub const MAX_VERSIONS: usize = 50;

/// Electron 版の履歴の置き場所（`%APPDATA%\Jade\history`）
pub fn default_root() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|d| Path::new(&d).join("Jade").join("history"))
}

/// ファイルの履歴のフォルダ
pub fn dir_of(root: &Path, file: &Path) -> PathBuf {
    let abs = std::path::absolute(file).unwrap_or_else(|_| file.to_owned());
    let key = abs.to_string_lossy().to_lowercase();
    let hex = sha1_smol::Sha1::from(key.as_bytes()).digest().to_string();
    root.join(&hex[..20])
}

fn is_version(name: &str) -> bool {
    name.len() == 16 && name.ends_with(".md") && name[..13].bytes().all(|b| b.is_ascii_digit())
}

/// 版のファイル名（新しい順）
pub fn list(root: &Path, file: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(dir_of(root, file)) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|n| is_version(n))
        .collect();
    names.sort();
    names.reverse();
    names
}

/// JSON の文字列にする（meta.json 用。serde を使うほどではないので手で書く）
fn json_string(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// 書き換える前の中身を、版として残す（古い版は MAX_VERSIONS 件を超えたら消す）
pub fn snapshot(root: &Path, file: &Path, text: &str) -> Result<PathBuf, String> {
    crate::slow_io::pause();
    let dir = dir_of(root, file);
    fs::create_dir_all(&dir).map_err(|e| tf!("履歴のフォルダを作れません: {e}", e = e))?;
    let abs = std::path::absolute(file).unwrap_or_else(|_| file.to_owned());
    fs::write(
        dir.join("meta.json"),
        format!("{{\"file\":{}}}", json_string(&abs.to_string_lossy())),
    )
    .map_err(|e| tf!("履歴の meta.json を書けません: {e}", e = e))?;
    let mut time = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    // 同じ時刻に続けて保存しても重ならないようにする
    while dir.join(format!("{time}.md")).exists() {
        time += 1;
    }
    let path = dir.join(format!("{time}.md"));
    fs::write(&path, text).map_err(|e| tf!("履歴を書けません: {e}", e = e))?;
    for old in list(root, file).into_iter().skip(MAX_VERSIONS) {
        if let Err(e) = fs::remove_file(dir.join(&old)) {
            // 古い版が消せなくても、残すこと自体はできている
            eprintln!("古い履歴を消せませんでした: {old} ({e})");
        }
    }
    Ok(path)
}

/// 版の中身（`name` は `list` が返した名前）。読めなければ理由
pub fn read(root: &Path, file: &Path, name: &str) -> Result<String, String> {
    if !is_version(name) {
        // 名前に `..` などを入れて、履歴の外を読ませない（文は main/history.js 30 行と同じ）
        return Err(tr("版の指定が正しくありません").to_owned());
    }
    let bytes = fs::read(dir_of(root, file).join(name)).map_err(|e| e.to_string())?;
    Ok(crate::textfile::decode(&bytes).text)
}

/// ファイルの名前の変更・移動に合わせて、履歴を新しい場所の履歴へ移す（Electron 版の history.move と同じ）。
/// 移せなくてもメモの操作は続ける（履歴が古い場所に残るだけ）。失敗したら理由を返す
pub fn move_versions(root: &Path, from: &Path, to: &Path) -> Result<(), String> {
    let (src, dest) = (dir_of(root, from), dir_of(root, to));
    if src == dest || !src.exists() {
        return Ok(());
    }
    fs::create_dir_all(&dest).map_err(|e| tf!("履歴のフォルダを作れません: {e}", e = e))?;
    let names: Vec<String> = fs::read_dir(&src)
        .map_err(|e| tf!("履歴を読めません: {e}", e = e))?
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|n| is_version(n))
        .collect();
    for name in names {
        fs::rename(src.join(&name), dest.join(&name))
            .map_err(|e| tf!("履歴を移せません: {e}", e = e))?;
    }
    let abs = std::path::absolute(to).unwrap_or_else(|_| to.to_owned());
    fs::write(
        dest.join("meta.json"),
        format!("{{\"file\":{}}}", json_string(&abs.to_string_lossy())),
    )
    .map_err(|e| tf!("履歴の meta.json を書けません: {e}", e = e))?;
    fs::remove_dir_all(&src).map_err(|e| tf!("古い履歴のフォルダを消せません: {e}", e = e))
}

/// 版の名前から、保存した時刻（UNIX 時刻のミリ秒）
pub fn time_of(name: &str) -> Option<u64> {
    is_version(name).then(|| name[..13].parse().ok()).flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 版を読めなければ理由を返し_文は_electron_版と同じ() {
        let root = std::env::temp_dir().join(format!("jade-core-hist-read-{}", std::process::id()));
        let file = Path::new(r"C:\V\メモ.md");
        // main/history.js 30 行と同じ文
        assert_eq!(
            read(&root, file, "../../秘密.md"),
            Err("版の指定が正しくありません".to_owned())
        );
        // 形は正しいが無い版は、OS の理由を返す（空にしない）
        let missing = read(&root, file, "1700000000000.md");
        assert!(
            missing.as_ref().is_err_and(|e| !e.is_empty()),
            "{missing:?}"
        );
    }

    #[test]
    fn same_folder_name_as_electron() {
        // Node で計算した値: crypto.createHash('sha1').update(path.resolve(f).toLowerCase()).digest('hex').slice(0, 20)
        let dir = dir_of(
            Path::new("R"),
            Path::new(r"C:\Users\taro\Documents\Vault\メモ.md"),
        );
        assert_eq!(dir, Path::new("R").join("0720aaab3338fb26e33f"));
        // 大文字・小文字の違いは同じフォルダ
        assert_eq!(
            dir_of(
                Path::new("R"),
                Path::new(r"c:\users\TARO\Documents\Vault\メモ.MD")
            ),
            dir
        );
    }

    #[test]
    fn snapshots_and_prunes() {
        let root = std::env::temp_dir().join(format!("jade-core-history-{}", std::process::id()));
        let file = root.join("vault").join("a.md");
        for i in 0..MAX_VERSIONS + 3 {
            snapshot(&root, &file, &format!("v{i}")).unwrap();
        }
        let versions = list(&root, &file);
        assert_eq!(versions.len(), MAX_VERSIONS);
        let newest = fs::read_to_string(dir_of(&root, &file).join(&versions[0])).unwrap();
        assert_eq!(newest, format!("v{}", MAX_VERSIONS + 2));
        assert_eq!(
            read(&root, &file, &versions[0]).ok().as_deref(),
            Some(newest.as_str())
        );
        assert!(time_of(&versions[0]).is_some());
        // 版の名前でないもの（履歴の外を指すもの）は読まない
        assert!(read(&root, &file, "../meta.json").is_err());
        let meta = fs::read_to_string(dir_of(&root, &file).join("meta.json")).unwrap();
        assert!(meta.starts_with("{\"file\":\"") && meta.contains("a.md"));
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn moves_versions_with_file() {
        let root =
            std::env::temp_dir().join(format!("jade-core-history-mv-{}", std::process::id()));
        let from = root.join("vault").join("a.md");
        let to = root.join("vault").join("sub").join("a.md");
        snapshot(&root, &from, "v1").unwrap();
        snapshot(&root, &from, "v2").unwrap();
        move_versions(&root, &from, &to).unwrap();
        assert!(list(&root, &from).is_empty());
        assert_eq!(list(&root, &to).len(), 2);
        let meta = fs::read_to_string(dir_of(&root, &to).join("meta.json")).unwrap();
        assert!(meta.contains("sub"));
        // 履歴の無いファイルは何もしない
        move_versions(&root, &root.join("none.md"), &to).unwrap();
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn json_escape() {
        assert_eq!(json_string(r#"C:\a "b""#), r#""C:\\a \"b\"""#);
    }
}
