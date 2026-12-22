//! メモ・フォルダの削除（OS のごみ箱へ移す）と、元に戻す。
//! OS のごみ箱へ移すのは、ここの to_trash だけ（E2E のときは、ユーザーのごみ箱ではなく一時フォルダのごみ箱へ移す。tools/e2e）

use crate::i18n::tf;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// 削除したメモ（元に戻すのに使う）
pub struct Deleted {
    pub path: PathBuf,
    /// 削除する前の中身（ごみ箱から探さず、この中身で作り直す。Electron 版と同じ）
    pub bytes: Vec<u8>,
}

/// ファイルの中身を控えてから、ごみ箱へ移す
pub fn move_to_trash(path: &Path) -> Result<Vec<u8>, String> {
    let bytes = fs::read(path).map_err(|e| tf!("読めませんでした: {e}", e = e))?;
    to_trash(path).map_err(|e| tf!("ごみ箱へ移せませんでした: {e}", e = e))?;
    Ok(bytes)
}

/// ファイルかフォルダを、OS のごみ箱へ移す。
/// E2E のときは、ユーザーのごみ箱に入れず、ケースの一時フォルダの中のごみ箱（APPDATA の e2e-trash）へ移す
pub fn to_trash(path: &Path) -> Result<(), String> {
    if let Some(r) = crate::e2e_outside::trash(path) {
        return r;
    }
    trash::delete(path).map_err(|e| e.to_string())
}

// ごみ箱へ移す仕事（move_to_trash・to_trash）は、保存の列（save_queue.rs）の専用のスレッドで行う（R116・R162 の 3）。
//   ごみ箱へ移す OS の呼び出しは、そのプロセスで初めての 1 回が 100〜200ms、後も 20ms ほどかかるので、画面のスレッドでは待たない。
//   GPUI の裏の実行器のスレッドは使わない: trash::delete は呼んだスレッドで COM を STA で初期化し、できなければ panic する
//   （アプリが落ちる）が、裏の実行器のスレッドは MTA で初期化されている（RPC_E_CHANGED_MODE）。保存の列のスレッドは、COM をまだ
//   初期化していない（下のテスト）

/// 削除したファイルを、控えた中身で作り直す。
/// 同じ名前のファイルが既にあれば、上書きせずに失敗する
pub fn restore(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut f = OpenOptions::new().write(true).create_new(true).open(path)?;
    f.write_all(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("jade-gpui-delete-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    /// GPUI の裏のスレッドと同じく、COM を MTA で初期化したスレッドから呼んでも、ごみ箱へ移す仕事のスレッドでは
    /// trash::delete と同じく STA で初期化できる（できないと trash の中で panic し、アプリが落ちる。R116）
    #[cfg(windows)]
    #[test]
    fn ごみ箱へ移す仕事は_comをstaで初期化できるスレッドで行う() {
        use windows::Win32::System::Com::{
            COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED, CoInitializeEx,
        };
        let r = std::thread::spawn(|| {
            unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.unwrap();
            // 呼んだスレッドでは STA にできない（RPC_E_CHANGED_MODE）。ここで trash::delete を呼ぶと落ちる
            assert!(unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_err());
            futures::executor::block_on(crate::save_queue::write(|| {
                unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }
                    .ok()
                    .map_err(|e| e.to_string())
            }))
            .unwrap()
        })
        .join()
        .unwrap();
        assert_eq!(r, Ok(()));
    }

    #[test]
    fn 消したフォルダごと作り直す() {
        let dir = temp_dir("restore");
        let path = dir.join("sub").join("メモ.md");
        restore(&path, "# メモ\r\n本文".as_bytes()).unwrap();
        assert_eq!(fs::read(&path).unwrap(), "# メモ\r\n本文".as_bytes());
        fs::remove_dir_all(&dir).unwrap();
    }

    /// OS のごみ箱へ移すのは to_trash からだけ（E2E のとき、ユーザーのごみ箱に入れないため。tools/e2e）
    #[test]
    fn ごみ箱へ移すのはここからだけ() {
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut found = Vec::new();
        let mut stack = vec![src];
        while let Some(dir) = stack.pop() {
            for e in fs::read_dir(&dir).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    stack.push(p);
                } else if p.extension().is_some_and(|x| x == "rs")
                    && p.file_name().is_some_and(|n| n != "delete.rs")
                {
                    let text = fs::read_to_string(&p).unwrap();
                    for (i, line) in text.lines().enumerate() {
                        let code = line.split("//").next().unwrap_or("");
                        if code.contains("trash::delete") {
                            found.push(format!("{}:{}", p.display(), i + 1));
                        }
                    }
                }
            }
        }
        assert!(
            found.is_empty(),
            "ごみ箱へは delete::to_trash で移す: {found:?}"
        );
    }

    #[test]
    fn 同じ名前のファイルがあれば上書きしない() {
        let dir = temp_dir("exists");
        let path = dir.join("メモ.md");
        restore(&path, b"new").unwrap();
        let err = restore(&path, b"other").unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read(&path).unwrap(), b"new");
        fs::remove_dir_all(&dir).unwrap();
    }
}
