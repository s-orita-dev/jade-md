//! エクスプローラーで、ファイルを選んだ状態でフォルダを開く（Electron 版の shell.showItemInFolder）

use std::path::Path;

/// エクスプローラーを起動する（explorer は成功しても 1 を返すことがあるので、起動できたかだけを見る）
pub fn show_in_folder(path: &Path) -> std::io::Result<()> {
    // E2E のときは開かずに記録する（e2e_outside.rs）
    if crate::e2e_outside::opened("reveal", &path.display().to_string()) {
        return Ok(());
    }
    use std::os::windows::process::CommandExt;
    std::process::Command::new("explorer")
        .raw_arg(select_arg(path))
        .spawn()
        .map(|_| ())
}

/// explorer に渡す引数。explorer は引数を「,」で区切って読むので、パスを「"」で囲む
///   （囲まないと、`a,b.md` を選ぶつもりが、フォルダ `a` を選んだ。Windows のパスに「"」は使えない）
fn select_arg(path: &Path) -> String {
    format!("/select,\"{}\"", path.display())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_with_comma_is_quoted() {
        assert_eq!(
            select_arg(Path::new(r"C:\メモ\a,b.md")),
            r#"/select,"C:\メモ\a,b.md""#
        );
    }
}
