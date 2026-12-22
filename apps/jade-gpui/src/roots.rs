//! 開くフォルダ（ルート）を決める。
//!
//! - 引数でフォルダを渡されたら、それを開く（表示名はフォルダ名。重なれば「名前 (2)」）
//! - 引数が無ければ、jade-gpui で選んだフォルダ（`%APPDATA%\jade-gpui\ui-state.json` の roots）を開く
//! - まだ選んでいなければ、Electron 版 Jade が開いているフォルダ（`%APPDATA%\Jade\roots.json`）を開く
//! - フォルダの追加・削除の規則（Electron 版の main/vault.js の addRootDir・closeRoot と同じ）
//!
//! Electron 版の設定ファイルは読むだけで、書き換えない。

use crate::i18n::{tf, tr};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Root {
    /// 表示名（仮想パスの先頭）
    pub name: String,
    pub dir: PathBuf,
}

/// Electron 版の roots.json の場所
pub fn jade_roots_file() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|d| Path::new(&d).join("Jade").join("roots.json"))
}

/// Electron 版のお気に入り（`favorites`。仮想パスの並び）。読むだけで、書き換えない
pub fn jade_favorites() -> Vec<String> {
    let Some(path) =
        std::env::var_os("APPDATA").map(|d| Path::new(&d).join("Jade").join("ui-state.json"))
    else {
        return Vec::new();
    };
    let Some(v) = std::fs::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
    else {
        return Vec::new();
    };
    v["favorites"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|s| s.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

/// roots.json の中身（`[{ "name": …, "dir": … }]`）を読む。名前か場所が無いものは飛ばす（Electron 版と同じ）
pub fn parse_roots_json(text: &str) -> Result<Vec<Root>, String> {
    let value: Value = serde_json::from_str(text)
        .map_err(|e| tf!("roots.json が JSON ではありません: {e}", e = e))?;
    let list = value
        .as_array()
        .ok_or_else(|| tr("roots.json が配列ではありません").to_owned())?;
    Ok(list
        .iter()
        .filter_map(|r| {
            let name = r.get("name")?.as_str()?;
            let dir = r.get("dir")?.as_str()?;
            (!name.is_empty() && !dir.is_empty() && !name.contains('/')).then(|| Root {
                name: name.to_owned(),
                dir: PathBuf::from(dir),
            })
        })
        .collect())
}

/// 重ならない表示名にする（「メモ」「メモ (2)」…。大文字・小文字は区別しない。Electron 版の uniqueRootName と同じ）
pub fn unique_root_name(roots: &[Root], dir: &Path) -> String {
    let base = dir
        .file_name()
        .and_then(|n| n.to_str())
        .map(|n| n.replace('/', "／"))
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "フォルダ".to_owned());
    let mut name = base.clone();
    let mut n = 2;
    while roots
        .iter()
        .any(|r| r.name.to_lowercase() == name.to_lowercase())
    {
        name = format!("{base} ({n})");
        n += 1;
    }
    name
}

/// ドライブ直下（`D:\` など）か
pub fn is_drive_root(dir: &Path) -> bool {
    let p = std::path::absolute(dir).unwrap_or_else(|_| dir.to_path_buf());
    p.parent().is_none()
}

/// ドライブ直下が選ばれたときに使う、中のフォルダ（Electron 版と同じ名前）
pub const DRIVE_SUBDIR: &str = "Jade";

/// `child` が `parent` と同じか、その中か（Windows なので大文字・小文字は区別しない）
fn is_inside(child: &Path, parent: &Path) -> bool {
    let norm = |p: &Path| {
        let p = std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf());
        p.to_string_lossy()
            .trim_end_matches(['\\', '/'])
            .to_lowercase()
            .replace('/', "\\")
    };
    let (c, p) = (norm(child), norm(parent));
    c == p || c.starts_with(&format!("{p}\\"))
}

/// フォルダを開くフォルダ（ルート）に足せるか確かめて、足すルートを返す。
/// ドライブ直下・開いているフォルダと内外が重なるフォルダは足さない（理由を返す）
pub fn new_root(roots: &[Root], dir: &Path) -> Result<Root, String> {
    let full = std::path::absolute(dir).unwrap_or_else(|_| dir.to_path_buf());
    if is_drive_root(&full) {
        return Err(tr("ドライブ直下は開けません。中にフォルダを作って選んでください").into());
    }
    if let Some(clash) = roots
        .iter()
        .find(|r| is_inside(&full, &r.dir) || is_inside(&r.dir, &full))
    {
        return Err(tf!(
            "「{name}」（{dir}）と重なるため開けません",
            name = clash.name,
            dir = clash.dir.display()
        ));
    }
    Ok(Root {
        name: unique_root_name(roots, &full),
        dir: full,
    })
}
/// 起動の引数（exe の名前を除いたもの）から、開くフォルダを取り出す。
/// `--` で始まるもの（インストーラーが付ける `--updated` など）は、開くフォルダにしない（Electron 版も引数を見ない）
pub fn folder_args(args: impl IntoIterator<Item = OsString>) -> Vec<PathBuf> {
    args.into_iter()
        .filter(|a| !a.to_string_lossy().starts_with("--"))
        .map(PathBuf::from)
        .collect()
}

/// 引数のフォルダからルートを作る。表示名はフォルダ名で、重なれば「名前 (2)」にする
/// （Electron 版の uniqueRootName と同じ。大文字・小文字は区別しない）
pub fn roots_from_args(dirs: &[PathBuf]) -> Vec<Root> {
    let mut roots: Vec<Root> = Vec::new();
    for dir in dirs {
        let name = unique_root_name(&roots, dir);
        roots.push(Root {
            name,
            dir: dir.clone(),
        });
    }
    roots
}

/// 開くルートを決める。`saved` はこの版で選んだフォルダ（まだ選んでいなければ None）。
/// 戻り値の文字列は、どこから決めたかの説明（画面の下に出す）
pub fn resolve_roots(
    args: &[PathBuf],
    saved: Option<Vec<Root>>,
) -> Result<(Vec<Root>, String), String> {
    if !args.is_empty() {
        return Ok((roots_from_args(args), tr("引数のフォルダ").to_owned()));
    }
    if let Some(saved) = saved {
        return Ok((saved, tr("Jade で選んだフォルダ").to_owned()));
    }
    let file = jade_roots_file().ok_or(tr("APPDATA が設定されていません"))?;
    let text = std::fs::read_to_string(&file).map_err(|e| {
        tf!(
            "{file} を読めません（{e}）。開くフォルダを引数で指定してください",
            file = file.display(),
            e = e
        )
    })?;
    Ok((parse_roots_json(&text)?, format!("{}", file.display())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_jade_roots() {
        let roots = parse_roots_json(
            r#"[{"name":"Vault","dir":"C:\\V"},{"name":"","dir":"x"},{"dir":"y"},{"name":"a/b","dir":"z"}]"#,
        )
        .unwrap();
        assert_eq!(
            roots,
            [Root {
                name: "Vault".into(),
                dir: PathBuf::from("C:\\V")
            }]
        );
        assert!(parse_roots_json("{}").is_err());
        assert!(parse_roots_json("not json").is_err());
    }

    /// インストーラー（electron-builder の NSIS）は、入れ終わって Jade を起こすときに `--updated` を付ける
    /// （app-builder-lib の templates/nsis/common.nsh 123 行の StartApp）。それを開くフォルダにしない
    #[test]
    fn インストーラーが付ける引数は開くフォルダにしない() {
        let got = folder_args(["--updated", r"D:\Vault", "--force-run"].map(OsString::from));
        assert_eq!(got, [PathBuf::from(r"D:\Vault")]);
        // 引数が --updated だけなら、引数が無いのと同じ（覚えたフォルダを開く）
        assert!(folder_args([OsString::from("--updated")]).is_empty());
    }

    #[test]
    fn unique_names_from_args() {
        let roots = roots_from_args(&[
            PathBuf::from("C:\\a\\Notes"),
            PathBuf::from("D:\\b\\notes"),
            PathBuf::from("E:\\Notes"),
        ]);
        let names: Vec<_> = roots.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["Notes", "notes (2)", "Notes (3)"]);
    }

    #[test]
    fn adding_roots() {
        let root = |name: &str, dir: &str| Root {
            name: name.into(),
            dir: PathBuf::from(dir),
        };
        let roots = vec![root("Notes", r"C:\a\Notes")];
        // ドライブ直下は開かない
        assert!(new_root(&roots, Path::new(r"D:\")).is_err());
        assert!(is_drive_root(Path::new(r"D:\")));
        assert!(!is_drive_root(Path::new(r"D:\Jade")));
        // 開いているフォルダと内外が重なるものは開かない（大文字・小文字は区別しない）
        assert!(new_root(&roots, Path::new(r"c:\A\notes\sub")).is_err());
        assert!(new_root(&roots, Path::new(r"C:\a")).is_err());
        assert!(new_root(&roots, Path::new(r"C:\a\Notes2")).is_ok());
        // 同じ名前は「名前 (2)」
        let r = new_root(&roots, Path::new(r"D:\b\notes")).unwrap();
        assert_eq!(r.name, "notes (2)");
        assert_eq!(r.dir, PathBuf::from(r"D:\b\notes"));
    }

    #[test]
    fn saved_roots_come_before_jade() {
        let saved = vec![Root {
            name: "X".into(),
            dir: PathBuf::from(r"C:\x"),
        }];
        let (roots, from) = resolve_roots(&[], Some(saved.clone())).unwrap();
        assert_eq!(roots, saved);
        assert_eq!(from, "Jade で選んだフォルダ");
        // 引数が一番先
        let (roots, _) = resolve_roots(&[PathBuf::from(r"C:\y")], Some(saved)).unwrap();
        assert_eq!(roots[0].name, "y");
    }
}
