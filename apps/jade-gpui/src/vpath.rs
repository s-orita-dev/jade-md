//! 仮想パスの決まり。仮想パスは `ルートの名前/フォルダ/メモ.md` の形で、区切りは `/`。
//! 「このフォルダの中か」を文字の頭だけで比べると、`V/a` の中に `V/ab` が入ってしまう。判断と付け替えはここだけで行う

use std::path::{Path, PathBuf};

/// `path` が `dir` そのものか、その中か（Electron 版の folders.js の isInside）
pub fn is_inside(path: &str, dir: &str) -> bool {
    path.strip_prefix(dir)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// `path` が `dir` の中か（`dir` そのものは含めない）
pub fn is_below(path: &str, dir: &str) -> bool {
    path != dir && is_inside(path, dir)
}

/// `dir` の中のパスを `to` の中へ付け替える（`dir` の外はそのまま。Electron 版の renameFolder の move）
pub fn moved(path: &str, dir: &str, to: &str) -> String {
    if is_inside(path, dir) {
        format!("{to}{}", &path[dir.len()..])
    } else {
        path.to_owned()
    }
}

/// フォルダの外のメモ（app/loose.rs）の名前か。名前は絶対パスを `/` で区切った物（`D:/メモ/a.md`・`//サーバー/共有/a.md`）。
/// ルートの名前はフォルダの名前なので `:` を含まず、空にもならない。仮想パスとは取り違えない
pub fn is_loose(file: &str) -> bool {
    file.starts_with("//")
        || file
            .split('/')
            .next()
            .is_some_and(|d| d.len() == 2 && d.ends_with(':'))
}

/// 絶対パスから、フォルダの外のメモの名前を作る
pub fn loose_key(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

/// フォルダの外のメモ（とそのフォルダ）の名前から、実際の場所を引く。仮想パスなら None
pub fn loose_path(file: &str) -> Option<PathBuf> {
    is_loose(file).then(|| PathBuf::from(file.replace('/', "\\")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 外のメモの名前は_仮想パスと取り違えず_場所に戻る() {
        for p in [r"D:\メモ\a.md", r"\\srv\share\a.md"] {
            let key = loose_key(Path::new(p));
            assert!(is_loose(&key), "{key}");
            assert_eq!(loose_path(&key), Some(PathBuf::from(p)));
        }
        for v in [
            "V/a.md",
            "V",
            "",
            "ヘルプ",
            "（新規 1）",
            "DD/a.md",
            "あ:/a.md",
        ] {
            assert!(!is_loose(v), "{v}");
            assert_eq!(loose_path(v), None);
        }
    }

    #[test]
    fn 中かどうかは_区切りまで見る() {
        assert!(is_inside("V/a", "V/a"));
        assert!(is_inside("V/a/b", "V/a"));
        assert!(!is_inside("V/ab", "V/a"));
        assert!(!is_inside("V", "V/a"));
        assert!(!is_inside("V/顧客/A社2", "V/顧客/A社"));
        assert!(is_below("V/a/b", "V/a"));
        assert!(!is_below("V/a", "V/a"));
        assert!(!is_below("V/ab", "V/a"));
    }

    #[test]
    fn 付け替えは_フォルダの中だけ() {
        assert_eq!(moved("V/a/b.md", "V/a", "V/x"), "V/x/b.md");
        assert_eq!(moved("V/a", "V/a", "V/x"), "V/x");
        assert_eq!(moved("V/ab/c.md", "V/a", "V/x"), "V/ab/c.md");
    }
}
