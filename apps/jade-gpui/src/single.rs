//! 二重起動を止める（Electron 版 main.js 189〜192 行の requestSingleInstanceLock と second-instance）。
//!
//! 同じ設定のフォルダ（`%APPDATA%\jade-gpui`）を使う 2 つ目の起動は、先に動いている方の窓を前に出して終わる
//! （2 つが同じ ui-state.json・下書きに書くのを防ぐ）。Electron 版のロックもユーザーデータのフォルダごとなので、
//! 一時の APPDATA で動かすテスト・確認の道具どうしは止め合わない。Electron 版と同じく、引数は先の方に渡さない。
//!
//! 仕組みは、設定のフォルダの場所から名前を決めた名前付きパイプ 1 つ。作れた方が 1 つ目で、待ち受けて、
//! 合図が来たら `Cmd::Open`（トレイの「開く」と同じ）を送る。作れなかった方が 2 つ目で、合図を送って終わる。

use std::path::Path;

use crate::resident::{Cmd, Tx};

/// 起動したときの立場
pub enum Instance {
    /// 1 つ目。`listen` で、2 つ目からの合図を待つ
    First(Listener),
    /// 2 つ目。先の方には合図を送った（送れなかったときも、二重に動かないよう終わる）
    Second,
}

/// 設定のフォルダの場所から、パイプの名前を決める（大文字・小文字と区切りの向きの違いは同じ場所とみなす）
pub fn pipe_name(config_dir: &Path) -> String {
    let key = config_dir
        .to_string_lossy()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_lowercase();
    // FNV-1a（版や作りが違っても同じ値になるよう、標準のハッシュは使わない）
    let hash = key.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    });
    format!(r"\\.\pipe\jade-gpui-{hash:016x}")
}

/// この起動の設定のフォルダ（`%APPDATA%\jade-gpui`。APPDATA が無ければ None で、二重起動は止めない）
pub fn config_dir() -> Option<std::path::PathBuf> {
    std::env::var_os("APPDATA").map(|d| Path::new(&d).join("jade-gpui"))
}

#[cfg(windows)]
pub use imp::{Listener, claim};
#[cfg(not(windows))]
pub use stub::{Listener, claim};

#[cfg(windows)]
mod imp {
    use std::io::Write;
    use std::time::Duration;

    use windows::Win32::Foundation::{
        CloseHandle, ERROR_NO_DATA, ERROR_PIPE_CONNECTED, HANDLE, INVALID_HANDLE_VALUE,
    };
    use windows::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_INBOUND};
    use windows::Win32::System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE,
        PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT,
    };
    use windows::core::HSTRING;

    use super::{Cmd, Instance, Tx};

    /// 2 つ目が送る合図
    const SIGNAL: &[u8] = b"show";

    /// 1 つ目の待ち受け（パイプを持っている間は、ほかの起動がパイプを作れない）
    pub struct Listener {
        pipe: HANDLE,
    }

    // パイプの HANDLE は、待ち受けのスレッドへ渡して、そこでだけ使う
    unsafe impl Send for Listener {}

    impl Drop for Listener {
        fn drop(&mut self) {
            // SAFETY: claim で作った、まだ閉じていない HANDLE
            unsafe {
                let _ = CloseHandle(self.pipe);
            }
        }
    }

    /// パイプを作れれば 1 つ目、作れなければ 2 つ目として合図を送る
    pub fn claim(name: &str) -> Instance {
        match create(name) {
            Some(listener) => Instance::First(listener),
            None => {
                signal(name);
                Instance::Second
            }
        }
    }

    /// パイプを「最初の 1 つ」として作る。ほかの起動が持っていれば None
    fn create(name: &str) -> Option<Listener> {
        // SAFETY: 名前は呼び出しの間だけ使われる
        let pipe = unsafe {
            CreateNamedPipeW(
                &HSTRING::from(name),
                PIPE_ACCESS_INBOUND | FILE_FLAG_FIRST_PIPE_INSTANCE,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                1,
                0,
                64,
                0,
                None,
            )
        };
        (pipe != INVALID_HANDLE_VALUE).then_some(Listener { pipe })
    }

    /// 先の方へ合図を送る。先の方が合図を読んでいる途中なら、少し待ってやり直す
    fn signal(name: &str) {
        for _ in 0..20 {
            match std::fs::OpenOptions::new().write(true).open(name) {
                Ok(mut f) => {
                    if let Err(e) = f.write_all(SIGNAL) {
                        crate::errlog::record(
                            "error",
                            &format!("先に起動した Jade に合図を送れません: {e}"),
                        );
                    }
                    return;
                }
                Err(_) => std::thread::sleep(Duration::from_millis(100)),
            }
        }
        crate::errlog::record(
            "error",
            "先に起動した Jade に合図を送れません（応答が無い）",
        );
    }

    impl Listener {
        /// 別のスレッドで合図を待ち、2 つ目がつながるたびに `Cmd::Open` を送る（アプリが動く間ずっと）。
        /// このパイプにつなぐのは同じ設定の Jade の 2 つ目だけなので、つながったこと自体を合図にする
        /// （2 つ目は書いてすぐ閉じるので、待ち始めより先に閉じていることがある。そのときは ERROR_NO_DATA）
        pub fn listen(self, tx: Tx) {
            let spawned = std::thread::Builder::new()
                .name("single-instance".into())
                .spawn(move || {
                    let listener = self;
                    loop {
                        // SAFETY: 自分のパイプに、つながるのを待つ（つながるまで止まる）
                        let came = match unsafe { ConnectNamedPipe(listener.pipe, None) } {
                            Ok(()) => true,
                            Err(e) => [ERROR_PIPE_CONNECTED, ERROR_NO_DATA]
                                .iter()
                                .any(|c| e.code() == c.to_hresult()),
                        };
                        if !came {
                            crate::errlog::record("error", "二重起動の待ち受けができません");
                            return;
                        }
                        if tx.unbounded_send(Cmd::Open).is_err() {
                            return; // アプリが終わる途中
                        }
                        // SAFETY: 次の 2 つ目を待てるよう、今のつながりを切る
                        let _ = unsafe { DisconnectNamedPipe(listener.pipe) };
                    }
                });
            if let Err(e) = spawned {
                crate::errlog::record("error", &format!("二重起動の待ち受けを始められません: {e}"));
            }
        }
    }
}

/// Windows 以外では二重起動を止めない（常駐も無い）
#[cfg(not(windows))]
mod stub {
    use super::{Instance, Tx};

    pub struct Listener;

    pub fn claim(_name: &str) -> Instance {
        Instance::First(Listener)
    }

    impl Listener {
        pub fn listen(self, _tx: Tx) {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 同じ設定のフォルダなら同じ名前で_違えば違う名前() {
        let a = pipe_name(Path::new(r"C:\Users\u\AppData\Roaming\jade-gpui"));
        assert_eq!(
            a,
            pipe_name(Path::new(r"c:\users\u\appdata\roaming\JADE-GPUI\"))
        );
        assert_eq!(
            a,
            pipe_name(Path::new("C:/Users/u/AppData/Roaming/jade-gpui"))
        );
        assert_ne!(
            a,
            pipe_name(Path::new(r"C:\Temp\jade-verify-1\AppData\jade-gpui"))
        );
        assert!(a.starts_with(r"\\.\pipe\jade-gpui-"));
    }

    #[cfg(windows)]
    #[test]
    fn 二つ目の起動は先の方に合図を送り_先の方は窓を開く() {
        let name = pipe_name(Path::new(&format!(
            r"C:\jade-single-test\{}",
            std::process::id()
        )));
        let Instance::First(listener) = claim(&name) else {
            panic!("1 つ目がパイプを作れない");
        };
        let (tx, mut rx) = futures::channel::mpsc::unbounded();
        listener.listen(tx);
        // 2 つ目（同じ名前）は作れず、合図を送る
        assert!(matches!(claim(&name), Instance::Second));
        // 先の方の待ち受けのスレッドが、合図を受けて Cmd::Open を送る（3 秒まで待つ）
        let mut got = None;
        for _ in 0..30 {
            if let Ok(cmd) = rx.try_recv() {
                got = Some(cmd);
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        assert_eq!(got, Some(Cmd::Open));
        // 3 つ目も同じ（1 つ目は待ち受けを続ける）
        assert!(matches!(claim(&name), Instance::Second));
    }
}
