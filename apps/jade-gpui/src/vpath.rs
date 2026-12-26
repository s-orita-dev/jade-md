//! 仮想パスの決まり。仮想パスは `ルートの名前/フォルダ/メモ.md` の形で、区切りは `/`。
//! 「このフォルダの中か」を文字の頭だけで比べると、`V/a` の中に `V/ab` が入ってしまう。判断と付け替えはここだけで行う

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

#[cfg(test)]
mod tests {
    use super::*;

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
