//! 新しい版への入れ替え（Electron 版の main/updates.js の check の後半・prepare・launch・will-quit。GPUI に依存しない部分）。
//! Jade は Electron 版と同じ electron-builder の NSIS インストーラー（`Jade-Setup-2.0.0.exe`）で配り、同じ形で入れ替える:
//! - 用意: 確認先のインストーラーを手元（%APPDATA%\jade-gpui\updates）に写し、終わるときに起こすものとして覚える
//! - 終わった後（main.rs の application.run から戻った所）: 覚えたインストーラーを `/S --updated` で起こす（Jade は起こし直さない）
//! - 「今すぐ再起動」（app/update.rs）: `--force-run` も付けて覚え直してから終わる（入れ終わると、インストーラーが Jade を起こす）
//!
//! インストーラーで入れたもの（exe の隣にアンインストーラーがある）だけを入れ替える。zip を展開して使う人・開発中の exe
//! （target\release\jade-gpui.exe）は、Electron 版の zip の人と同じく、新しい版があることを知らせるだけにする

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{LazyLock, Mutex};

use regex::Regex;

/// 用意した新しい版（版と、手元に写したインストーラー）
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreparedUpdate {
    pub version: String,
    pub installer: PathBuf,
}

/// 配るインストーラーの名前の形（Electron 版の check の正規表現と同じ。大文字小文字を区別しない。
/// `-u` で \w・\d を ASCII だけにする（JavaScript の \w・\d と同じ））
static INSTALLER_NAME: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i-u)^[\w.-]+-Setup-\d+\.\d+\.\d+\.exe$").expect("正しい正規表現")
});

/// 版の情報の `file` が指す、確認先のフォルダの中のインストーラー。版の情報に別の場所を書かれても、
/// 確認先のフォルダの中の、決まった形の名前のものだけを使う（Electron 版の check と同じ）
pub fn installer(dir: &Path, file: Option<&str>) -> Result<PathBuf, String> {
    let raw = file.unwrap_or_default();
    // Windows の区切り（\ と /）のどちらで書かれても、名前だけを取る
    let name = raw.rsplit(['\\', '/']).next().unwrap_or_default();
    if !INSTALLER_NAME.is_match(name) {
        return Err(format!(
            "{} のファイル名が正しくありません: {raw}",
            crate::update_check::LATEST
        ));
    }
    let path = dir.join(name);
    if !path.is_file() {
        return Err(format!("{} が見つかりません", path.display()));
    }
    Ok(path)
}

/// インストーラーで入れた exe か。electron-builder のインストーラーは、`<製品名>.exe` の隣に
/// `Uninstall <製品名>.exe` を置く（Electron 版の installed。exe の名前の stem が製品名）
pub fn installed(exe: &Path) -> bool {
    let (Some(dir), Some(stem)) = (exe.parent(), exe.file_stem()) else {
        return false;
    };
    let mut uninstaller = std::ffi::OsString::from("Uninstall ");
    uninstaller.push(stem);
    uninstaller.push(".exe");
    dir.join(uninstaller).is_file()
}

/// 別のプロセスが使っている間だけ起きるエラーか（使用中 32・ロック 33）。
/// 入れ替えに使ったインストーラーは、動いている間（NSIS は自分のファイルを読みに開いている）と、終わった直後の
/// ウイルス対策の検査の間は、消せない。少し待てば消せる（会社の PC の記録の os error 32。2.0.0・2.2.0・2.5.0・2.6.0）。
/// アクセス拒否（5）は入れない。動いている exe を消すと 5 になる（2026-12-02 に Windows で測った）が、記録に残っていたのは
/// 32 だけで、5 は権限が無いときにも出て、そのときは待っても直らない（確認のたびに、ファイル 1 つにつき 7 秒待つことになる）
fn is_busy(e: &std::io::Error) -> bool {
    matches!(e.raw_os_error(), Some(32 | 33))
}

/// 使用中のときのやり直し（回数・間）。更新の確認は裏のスレッドなので、待っても画面は止まらない
struct Retry {
    tries: u32,
    wait: std::time::Duration,
}

/// 通常: 最大 8 回、1 秒おき（待つのは最大 7 秒）
const RETRY: Retry = Retry {
    tries: 8,
    wait: std::time::Duration::from_secs(1),
};

/// `op` を、使用中のエラーのあいだだけやり直す。ほかのエラーは、すぐ返す
fn retry_busy<T>(retry: &Retry, mut op: impl FnMut() -> std::io::Result<T>) -> std::io::Result<T> {
    let mut n = 1;
    loop {
        match op() {
            Err(e) if is_busy(&e) && n < retry.tries => {
                n += 1;
                std::thread::sleep(retry.wait);
            }
            other => return other,
        }
    }
}

/// 更新の置き場所を触る処理（写す・片付ける）を、同時に 2 つ走らせない。起動の確認と、手で押した「更新を確認」が
/// 重なると、一方がもう一方の書きかけ（.part）を、ほかの名前の古い版として消しに行き、消せずに失敗する・消えて置けずに
/// 失敗した（2.0.0 の「古い版を消せません (os error 32)」「インストーラーを置けません (os error 2)」・2.2.0 の
/// 「インストーラーを写せません (os error 32)」）。Jade は二重起動しない（single.rs）ので、プロセスの中だけで足りる
static PLACE_LOCK: Mutex<()> = Mutex::new(());

/// インストーラーを `dest_dir` に写す。同じ名前・同じ大きさがあれば写し直さない。途中で止まっても壊れたものを使わないよう、
/// `.part` に書いてから名前を変える。ほかの名前（古い版）のファイルは消す（Electron 版の copyInstaller と同じ）。
/// 古い版を消せなくても、新しいインストーラーは置けているので、用意できたことにする（残ったものは、次の確認で消す）
pub fn copy_installer(src: &Path, dest_dir: &Path) -> Result<PathBuf, String> {
    copy_installer_with(src, dest_dir, &RETRY)
}

fn copy_installer_with(src: &Path, dest_dir: &Path, retry: &Retry) -> Result<PathBuf, String> {
    let err = |what: &str, e: std::io::Error| format!("{what}: {e}");
    let _lock = PLACE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let name = src.file_name().ok_or("インストーラーの名前がありません")?;
    let dest = dest_dir.join(name);
    std::fs::create_dir_all(dest_dir).map_err(|e| err("置き場所を作れません", e))?;
    let size = std::fs::metadata(src)
        .map_err(|e| err("インストーラーを読めません", e))?
        .len();
    if std::fs::metadata(&dest).map(|m| m.len()).ok() != Some(size) {
        let mut part = dest.clone().into_os_string();
        part.push(".part");
        retry_busy(retry, || std::fs::copy(src, &part))
            .map_err(|e| err("インストーラーを写せません", e))?;
        retry_busy(retry, || std::fs::rename(&part, &dest))
            .map_err(|e| err("インストーラーを置けません", e))?;
    }
    for (what, e) in remove_others(dest_dir, name, retry) {
        report_leftover(&what, &e);
    }
    Ok(dest)
}

/// `dest_dir` の、`keep` 以外（古い版・書きかけ）を消す。使用中なら待ってやり直し、消せずに残ったものを（名前, 理由で）返す
fn remove_others(
    dest_dir: &Path,
    keep: &std::ffi::OsStr,
    retry: &Retry,
) -> Vec<(String, std::io::Error)> {
    let entries = match std::fs::read_dir(dest_dir) {
        Ok(entries) => entries,
        Err(e) => return vec![("置き場所".into(), e)],
    };
    let mut left = Vec::new();
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(e) => {
                left.push(("置き場所".into(), e));
                continue;
            }
        };
        if entry.file_name() == keep {
            continue;
        }
        let p = entry.path();
        let gone = retry_busy(retry, || {
            if p.is_dir() {
                std::fs::remove_dir_all(&p)
            } else {
                std::fs::remove_file(&p)
            }
        });
        if let Err(e) = gone
            && e.kind() != std::io::ErrorKind::NotFound
        {
            left.push((entry.file_name().to_string_lossy().into_owned(), e));
        }
    }
    left
}

/// 消せずに残った物（`what`: 名前）を、どう知らせるか。
/// - 使用中（やり直しを使い切った）: 黙る。入れ替えに使ったインストーラーがまだ動いている間などで、次の起動の確認で消える。
///   エラーの記録に書くと、起動のときに「エラーが記録されています」と出てしまう
/// - それ以外（権限が無い・ディスクの異常など）: エラーの記録に残す。待っても直らず、確認のたびに失敗し続けて、古い
///   インストーラーが版ごとに溜まっていく。配る exe は窓だけで標準エラーは誰にも見えないので、eprintln だけでは気づけない。
///   起動のたびに同じ物で何行も書かないよう、同じ名前は起動ごとに 1 行まで（errlog には、数えない種類の仕組みが無い）
fn report_leftover(what: &str, e: &std::io::Error) {
    static RECORDED: LazyLock<Mutex<std::collections::HashSet<String>>> =
        LazyLock::new(Default::default);
    if is_busy(e) {
        eprintln!(
            "更新の置き場所の古いインストーラーが使用中のため残しました（次の確認で消します）: {what}: {e}"
        );
        return;
    }
    let first = RECORDED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(what.to_owned());
    if first {
        crate::errlog::record(
            "error",
            &format!("更新の置き場所の古いインストーラーを消せませんでした（{what}）: {e}"),
        );
    }
}

/// 最新だったとき、入れ替え済みの版のインストーラーが残っていれば消す（Electron 版の check と同じ。無ければ何もしない）。
/// 新しい版で最初に起動した直後は、入れ替えに使ったインストーラーがまだ使われているので、使用中なら待ってやり直す。
/// 消せなければ、残して終わる（次の起動の確認で消す。残った訳は report_leftover が知らせる）
pub fn clear_updates(dest_dir: &Path) {
    if let Err(e) = clear_updates_with(dest_dir, &RETRY) {
        report_leftover("更新の置き場所", &e);
    }
}

fn clear_updates_with(dest_dir: &Path, retry: &Retry) -> std::io::Result<()> {
    let _lock = PLACE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    match retry_busy(retry, || std::fs::remove_dir_all(dest_dir)) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

/// インストーラー（electron-builder の NSIS）の引数（Electron 版の installerArgs と同じ）。
/// /S: ウィザードを出さない（前回のインストール先に入れる） --updated: 更新として入れる
/// --force-run: 入れ終わったら Jade を起動する（今すぐ再起動のときだけ）
pub fn installer_args(relaunch: bool) -> Vec<&'static str> {
    let mut args = vec!["/S", "--updated"];
    if relaunch {
        args.push("--force-run");
    }
    args
}

/// インストーラーを切り離して起こす（標準入出力はつながない。Electron 版の launch の detached・stdio: 'ignore'）
fn launch(installer: &Path, relaunch: bool) -> std::io::Result<()> {
    let mut cmd = Command::new(installer);
    cmd.args(installer_args(relaunch))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        // DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP（Node の detached: true と同じ）
        cmd.creation_flags(0x0000_0008 | 0x0000_0200);
    }
    cmd.spawn().map(drop)
}

/// 終わるときに起こすインストーラーとその引数（プロセスに 1 つだけ）。
/// JadeApp の entity は、窓が閉じた後に先に消えることがあるので、entity の外に覚えておく
static ON_QUIT: Mutex<Option<(PathBuf, bool)>> = Mutex::new(None);

/// 終わるときに `installer` を起こすよう覚える（前に覚えたものは置き換える）。`relaunch` は --force-run を付けるか
pub fn launch_on_quit(installer: &Path, relaunch: bool) {
    *ON_QUIT.lock().unwrap_or_else(|e| e.into_inner()) = Some((installer.to_path_buf(), relaunch));
}

/// 終わるときに起こすインストーラーを忘れる（最新だった・用意できなかったとき）
pub fn forget_on_quit() {
    *ON_QUIT.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// 終わった後（main.rs の application.run から戻った所）に呼ぶ: 覚えたインストーラーがあれば起こす。起こせなければエラーの記録に残し、写しを消す。
///
/// サインアウト・シャットダウンでは起こさない（途中で止められると入れ替えが中途半端になる。Electron 版の isSessionEnding）。
/// GPUI 0.2.2 の Windows（vendor/gpui/src/platform/windows/platform.rs の run）は、メッセージの繰り返しが WM_QUIT で
/// 抜けたときだけ on_quit（App::shutdown → on_app_quit）を呼んで run から戻る。WM_QUERYENDSESSION・WM_ENDSESSION は扱わず
/// （events.rs に無い）DefWindowProcW に渡すので、OS はそのままプロセスを終わらせ、WM_QUIT は来ない。
/// だからサインアウト・シャットダウンでは、ここは呼ばれない
pub fn launch_pending() {
    let Some((installer, relaunch)) = ON_QUIT.lock().unwrap_or_else(|e| e.into_inner()).take()
    else {
        return;
    };
    if let Err(e) = launch(&installer, relaunch) {
        crate::errlog::record(
            "error",
            &format!(
                "新しい版のインストーラーを起動できませんでした（{}）: {e}",
                installer.display()
            ),
        );
        // 写しが壊れていると、大きさが同じなので次の確認でも写し直さず、同じ失敗を繰り返す。消して、次の確認で写し直す
        if let Err(e) = std::fs::remove_file(&installer)
            && e.kind() != std::io::ErrorKind::NotFound
        {
            crate::errlog::record(
                "error",
                &format!(
                    "起動できなかったインストーラーの写しを消せませんでした（{}）: {e}",
                    installer.display()
                ),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 一時フォルダ（使い終わると消える）
    struct Dir(PathBuf);

    impl Dir {
        fn new(name: &str) -> Self {
            let d = std::env::temp_dir().join(format!(
                "jade-gpui-self-update-{name}-{}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(&d).expect("一時フォルダを作れる");
            Self(d)
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn 確認先の中の_決まった形の名前のインストーラーだけを使う() {
        let d = Dir::new("name");
        let ok = [
            "Jade-Setup-2.0.0.exe",
            "JadeTest-Setup-12.0.30.EXE",
            "jade_test.1-setup-1.0.0.exe",
        ];
        for name in ok {
            std::fs::write(d.0.join(name), b"x").unwrap();
            assert_eq!(installer(&d.0, Some(name)), Ok(d.0.join(name)), "{name}");
        }
        let bad = [
            "jade-gpui-0.1.1-win.zip",
            "Jade-Setup-2.0.exe",
            "Jade-Setup-2.0.0.exe.zip",
            "Jade-Setup-2.0.x.exe",
            "-Setup-2.0.0.exe",
            "Jade Setup-2.0.0.exe",
            // \w は ASCII だけ（Electron 版の正規表現と同じ）
            "ジェイド-Setup-2.0.0.exe",
        ];
        for name in bad {
            std::fs::write(d.0.join(name), b"x").unwrap();
            assert_eq!(
                installer(&d.0, Some(name)),
                Err(format!(
                    "Jade-latest.json のファイル名が正しくありません: {name}"
                )),
                "{name}"
            );
        }
        assert!(installer(&d.0, None).is_err());
        // 別の場所を書かれても、確認先の中の同じ名前だけを見る
        std::fs::write(d.0.join("Jade-Setup-1.0.0.exe"), b"x").unwrap();
        for raw in [
            r"..\Jade-Setup-1.0.0.exe",
            r"\\other\share\Jade-Setup-1.0.0.exe",
            "../Jade-Setup-1.0.0.exe",
        ] {
            assert_eq!(
                installer(&d.0, Some(raw)),
                Ok(d.0.join("Jade-Setup-1.0.0.exe")),
                "{raw}"
            );
        }
        // 形は合っていても、確認先に無ければ使わない
        assert!(installer(&d.0, Some("Jade-Setup-3.0.0.exe")).is_err());
    }

    #[test]
    fn 隣にアンインストーラーがある_exe_だけをインストーラーで入れたものとみなす() {
        let d = Dir::new("installed");
        let exe = d.0.join("JadeTest.exe");
        std::fs::write(&exe, b"x").unwrap();
        // 開発中の target\release\jade-gpui.exe と同じく、隣に無ければ入れ替えない
        assert!(!installed(&exe));
        std::fs::write(d.0.join("Uninstall Jade.exe"), b"x").unwrap();
        assert!(
            !installed(&exe),
            "ほかの製品名のアンインストーラーでは決めない"
        );
        std::fs::write(d.0.join("Uninstall JadeTest.exe"), b"x").unwrap();
        assert!(installed(&exe));
        assert!(installed(&d.0.join("Jade.exe")));
    }

    #[test]
    fn 写すときは同じものを写し直さず_古い版を消す() {
        let d = Dir::new("copy");
        let share = d.0.join("share");
        let updates = d.0.join("updates");
        std::fs::create_dir_all(&share).unwrap();
        std::fs::create_dir_all(updates.join("old-dir")).unwrap();
        std::fs::write(updates.join("Jade-Setup-1.0.0.exe"), b"stale").unwrap();
        let src = share.join("Jade-Setup-2.0.0.exe");
        std::fs::write(&src, b"new version").unwrap();
        let dest = copy_installer(&src, &updates).unwrap();
        assert_eq!(dest, updates.join("Jade-Setup-2.0.0.exe"));
        assert_eq!(std::fs::read(&dest).unwrap(), b"new version");
        let left: Vec<_> = std::fs::read_dir(&updates)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(left, ["Jade-Setup-2.0.0.exe"], "古い版・.part を残さない");
        // 同じ大きさなら写し直さない（手元の方を書き換えておき、そのまま残ることで見る）
        std::fs::write(&dest, b"kept versio").unwrap();
        copy_installer(&src, &updates).unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), b"kept versio");
        // 大きさが違えば写し直す
        std::fs::write(&dest, b"short").unwrap();
        copy_installer(&src, &updates).unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), b"new version");
        // 最新だったときは置き場所ごと消す。無くても失敗にしない
        clear_updates(&updates);
        assert!(!updates.exists());
        clear_updates(&updates);
    }

    /// `p` を、消されない形（FILE_SHARE_DELETE 無し）で `ms` ミリ秒開いたままにする。入れ替えに使ったインストーラー
    /// （NSIS は動いている間、自分のファイルを読みに開いている）やウイルス対策の検査が、更新の置き場所のファイルを
    /// 開いている間と同じで、消そうとすると「別のプロセスが使用中 (os error 32)」になる
    #[cfg(windows)]
    fn hold_open(p: &Path, ms: u64) -> std::thread::JoinHandle<()> {
        use std::os::windows::fs::OpenOptionsExt as _;
        let f = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(1) // FILE_SHARE_READ だけ
            .open(p)
            .expect("開ける");
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(ms));
            drop(f);
        })
    }

    /// 更新のたびに 1 回出ていた「入れ替え済みの版のインストーラーを消せませんでした: …使用中 (os error 32)」
    /// （2.5.0・2.6.0）。新しい版で最初に起動した直後は、入れ替えに使ったインストーラーがまだ使われている。
    /// 少し待てば終わるので、待ってやり直して消す
    #[cfg(windows)]
    #[test]
    fn 入れ替え済みのインストーラーが少しの間使われていても_待って消す() {
        let d = Dir::new("clear-busy");
        let updates = d.0.join("updates");
        std::fs::create_dir_all(&updates).unwrap();
        let used = updates.join("Jade-Setup-2.6.0.exe");
        std::fs::write(&used, b"x").unwrap();
        let hold = hold_open(&used, 300);
        let r = clear_updates_with(&updates, &RETRY);
        hold.join().unwrap();
        assert!(
            r.is_ok(),
            "少しの間使われているだけで、消せないと決めた: {r:?}"
        );
        assert!(!updates.exists());
    }

    /// 2.0.0 の「新しい版を用意できませんでした: 古い版を消せません: …使用中 (os error 32)」。新しいインストーラーは
    /// もう置けているのに、古い版を消せないだけで、用意できなかったことにして、終わるときの入れ替えを諦めていた
    #[cfg(windows)]
    #[test]
    fn 古い版のインストーラーが少しの間使われていても_新しい版を用意できる() {
        let d = Dir::new("copy-busy");
        let (share, updates) = (d.0.join("share"), d.0.join("updates"));
        std::fs::create_dir_all(&share).unwrap();
        std::fs::create_dir_all(&updates).unwrap();
        let src = share.join("Jade-Setup-2.6.0.exe");
        std::fs::write(&src, b"new version").unwrap();
        let old = updates.join("Jade-Setup-2.5.0.exe");
        std::fs::write(&old, b"old").unwrap();
        let hold = hold_open(&old, 300);
        let r = copy_installer(&src, &updates);
        hold.join().unwrap();
        assert_eq!(r, Ok(updates.join("Jade-Setup-2.6.0.exe")));
        assert!(!old.exists(), "待ってやり直せば消せた古い版が残った");
    }

    /// 2.0.0 の「…インストーラーを置けません: 指定されたファイルが見つかりません (os error 2)」と、その前の
    /// 「古い版を消せません: …使用中 (os error 32)」。更新の確認が 2 つ重なる（起動の確認と、手で押した「更新を確認」）と、
    /// 一方が、もう一方の書きかけ（.part）を、ほかの名前の古い版として消しに行き、消せずに失敗する・消えて置けずに失敗する
    #[test]
    fn 写す処理が重なっても_どちらも成功する() {
        let d = Dir::new("copy-race");
        let (share, updates) = (d.0.join("share"), d.0.join("updates"));
        std::fs::create_dir_all(&share).unwrap();
        let src = share.join("Jade-Setup-2.6.0.exe");
        std::fs::write(&src, vec![7u8; 40 * 1024 * 1024]).unwrap();
        for round in 0..8 {
            let _ = std::fs::remove_dir_all(&updates);
            let barrier = std::sync::Arc::new(std::sync::Barrier::new(2));
            let runs: Vec<_> = (0..2)
                .map(|_| {
                    let (src, updates, barrier) = (src.clone(), updates.clone(), barrier.clone());
                    std::thread::spawn(move || {
                        barrier.wait();
                        copy_installer(&src, &updates)
                    })
                })
                .collect();
            for r in runs {
                let r = r.join().unwrap();
                assert_eq!(r, Ok(updates.join("Jade-Setup-2.6.0.exe")), "{round} 回目");
            }
            let left: Vec<_> = std::fs::read_dir(&updates)
                .unwrap()
                .map(|e| e.unwrap().file_name())
                .collect();
            assert_eq!(left, ["Jade-Setup-2.6.0.exe"], "{round} 回目");
        }
    }

    /// 鍵（PLACE_LOCK）が要る訳。先に写している処理が、書きかけ（.part）を置いている間に、後の処理が始まると、
    /// 後の処理は書きかけを「ほかの名前の古い版」として消し、先の処理は置こうとして「見つかりません (os error 2)」で失敗する
    /// （2.0.0 の記録）。使用中のやり直しは、消えた物には効かない（見つからないエラーは、やり直さない）ので、鍵で防ぐ。
    /// 先の処理の代わりに、テストが鍵を持って書きかけを置き、後の処理が手を出さずに待つことを見る
    #[test]
    fn 先に写している処理がある間は_後の処理は始めない() {
        let d = Dir::new("copy-lock");
        let (share, updates) = (d.0.join("share"), d.0.join("updates"));
        std::fs::create_dir_all(&share).unwrap();
        std::fs::create_dir_all(&updates).unwrap();
        let src = share.join("Jade-Setup-2.6.0.exe");
        std::fs::write(&src, b"new version").unwrap();
        let (dest, part) = (
            updates.join("Jade-Setup-2.6.0.exe"),
            updates.join("Jade-Setup-2.6.0.exe.part"),
        );
        let lock = PLACE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        std::fs::write(&part, b"new vers").unwrap(); // 先の処理の書きかけ
        let (tx, rx) = std::sync::mpsc::channel();
        let second = {
            let (src, updates) = (src.clone(), updates.clone());
            std::thread::spawn(move || {
                let _ = tx.send(copy_installer(&src, &updates));
            })
        };
        // 鍵を持っている間は、後の処理は終わらない。終わらないことを見るので、少しは待つ（進んでしまえば、結果がすぐ届く）。
        // 狙いの確かめは、書きかけに触れる前（置き直す前）に済ませる
        let early = rx.recv_timeout(std::time::Duration::from_millis(300));
        assert!(
            early.is_err(),
            "先の処理が終わる前に、後の処理が進んだ: {early:?}"
        );
        assert!(part.exists(), "後の処理が、先の処理の書きかけを消した");
        // 先の処理が置き終えて、鍵を返す
        std::fs::rename(&part, &dest).unwrap();
        std::fs::write(&dest, b"new version").unwrap();
        drop(lock);
        let r = rx
            .recv_timeout(std::time::Duration::from_secs(10))
            .expect("鍵を返しても、後の処理が終わらない");
        second.join().unwrap();
        assert_eq!(r, Ok(dest.clone()));
        assert_eq!(std::fs::read(&dest).unwrap(), b"new version");
    }

    /// 使用中が続いても、古い版を消せないだけでは、新しい版の用意を諦めない（残ったものは次の確認で消す）
    #[cfg(windows)]
    #[test]
    fn 古い版を消せないままでも_新しい版は用意できたことにする() {
        let d = Dir::new("copy-stuck");
        let (share, updates) = (d.0.join("share"), d.0.join("updates"));
        std::fs::create_dir_all(&share).unwrap();
        std::fs::create_dir_all(&updates).unwrap();
        let src = share.join("Jade-Setup-2.6.0.exe");
        std::fs::write(&src, b"new version").unwrap();
        let old = updates.join("Jade-Setup-2.5.0.exe");
        std::fs::write(&old, b"old").unwrap();
        let hold = hold_open(&old, 1500);
        let quick = Retry {
            tries: 3,
            wait: std::time::Duration::from_millis(20),
        };
        let r = copy_installer_with(&src, &updates, &quick);
        let cleared = clear_updates_with(&updates, &quick);
        hold.join().unwrap();
        assert_eq!(r, Ok(updates.join("Jade-Setup-2.6.0.exe")));
        // 残った古い版は、次の起動で片付く無害な物。エラーの印（起動のときの「エラーが記録されています」）に数えさせない
        assert_eq!(
            crate::errlog::take_recorded(),
            [],
            "古い版が残っただけで、エラーとして記録した"
        );
        assert!(old.exists(), "使われている間に、古い版が消えた");
        assert!(cleared.is_err(), "使われているのに、片付けが成功した");
        // 使い終わった次の確認では、消える
        clear_updates_with(&updates, &quick).unwrap();
        assert!(!updates.exists());
    }

    #[test]
    fn 使用中のあいだだけやり直し_ほかのエラーはすぐ返す() {
        let quick = Retry {
            tries: 4,
            wait: std::time::Duration::from_millis(1),
        };
        let os = |code| std::io::Error::from_raw_os_error(code);
        let mut calls = 0;
        let r = retry_busy(&quick, || {
            calls += 1;
            if calls < 3 { Err(os(32)) } else { Ok(calls) }
        });
        assert_eq!(r.unwrap(), 3);
        // ロック（33）も使用中の仲間
        let mut calls = 0;
        let r = retry_busy(&quick, || {
            calls += 1;
            if calls < 2 { Err(os(33)) } else { Ok(calls) }
        });
        assert_eq!(r.unwrap(), 2);
        // 回数を使い切ったら、最後のエラーを返す
        let mut calls = 0;
        let r: std::io::Result<()> = retry_busy(&quick, || {
            calls += 1;
            Err(os(32))
        });
        assert_eq!((calls, r.unwrap_err().raw_os_error()), (4, Some(32)));
        // 使用中ではないエラー（見つからない・ディスクがいっぱい）は、やり直さない
        for code in [2, 5, 112] {
            let mut calls = 0;
            let r: std::io::Result<()> = retry_busy(&quick, || {
                calls += 1;
                Err(os(code))
            });
            assert_eq!((calls, r.is_err()), (1, true), "os error {code}");
        }
    }

    /// 消せずに残った物の知らせ方。使用中（待ってもやり直しを使い切った）だけは、次の起動の確認で消えるので、黙る。
    /// それ以外（権限が無い・ディスクの異常など）は、待っても直らず、古いインストーラーが版ごとに溜まっていくので、
    /// エラーの記録に残す。ただし起動のたびに同じ物で何行も書かないよう、同じ名前は 1 行まで
    /// （配る exe は窓だけで、標準エラーは誰にも見えない）
    #[test]
    fn 残った物のうち_使用中だけは黙り_ほかは記録に残す() {
        let os = |code| std::io::Error::from_raw_os_error(code);
        let none = || crate::errlog::take_recorded();
        none();
        // 使用中（32）・ロック（33）: 黙る
        report_leftover("Jade-Setup-1.0.0.exe", &os(32));
        report_leftover("Jade-Setup-1.0.1.exe", &os(33));
        assert_eq!(none(), [], "使用中のままの物を、エラーとして記録した");
        // アクセス拒否（5）・ディスクがいっぱい（112）: 記録に残す
        report_leftover("Jade-Setup-1.1.0.exe", &os(5));
        report_leftover("Jade-Setup-1.1.1.exe", &os(112));
        let recorded = none();
        assert_eq!(recorded.len(), 2, "{recorded:?}");
        assert!(recorded.iter().all(|(kind, _)| kind == "error"));
        assert!(
            recorded[0].1.contains("Jade-Setup-1.1.0.exe"),
            "{recorded:?}"
        );
        // 同じ名前は、起動ごとに 1 行まで
        report_leftover("Jade-Setup-1.1.0.exe", &os(5));
        report_leftover("Jade-Setup-1.1.0.exe", &os(5));
        assert_eq!(none(), [], "同じ物を何度も記録した");
        // 使用中で黙った物でも、後で別の訳（権限）で消せなくなれば記録する
        report_leftover("Jade-Setup-1.0.0.exe", &os(5));
        assert_eq!(none().len(), 1);
    }

    #[test]
    fn インストーラーの引数は_electron_版と同じ() {
        assert_eq!(installer_args(false), ["/S", "--updated"]);
        assert_eq!(installer_args(true), ["/S", "--updated", "--force-run"]);
    }

    /// 終わるときに、覚えたインストーラーを 1 回だけ、覚えた引数で起こす。忘れたら起こさない
    #[test]
    fn 終わるときに覚えたインストーラーを一回だけ起こす() {
        let d = Dir::new("on-quit");
        let out = d.0.join("args.txt");
        // 起こされた引数をファイルに書くだけのインストーラーの代わり（cmd の後ろの引数が、そのまま渡る）
        let fake = d.0.join("fake.cmd");
        std::fs::write(&fake, format!("@echo %*> \"{}\"\r\n", out.display())).unwrap();
        let wait_for_args = || {
            for _ in 0..50 {
                if let Ok(text) = std::fs::read_to_string(&out)
                    && !text.is_empty()
                {
                    return Some(text.trim().to_owned());
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            None
        };
        launch_on_quit(&fake, false);
        launch_on_quit(&fake, true); // 置き換える
        launch_pending();
        assert_eq!(wait_for_args().as_deref(), Some("/S --updated --force-run"));
        std::fs::remove_file(&out).unwrap();
        launch_pending(); // 2 回目は何もしない
        launch_on_quit(&fake, false);
        forget_on_quit();
        launch_pending();
        std::thread::sleep(std::time::Duration::from_millis(500));
        assert!(!out.exists(), "忘れたインストーラーを起こした");
        // 手元の写しが壊れていて起こせなければ、写しを消す（次の確認で写し直す。大きさが同じでも使い続けない）。
        // ON_QUIT はプロセスに 1 つなので、並んで走るほかのテストと取り合わないよう、同じテストの中で見る
        let broken = d.0.join("Jade-Setup-9.9.9.exe");
        std::fs::write(&broken, "壊れた写し").unwrap();
        launch_on_quit(&broken, false);
        launch_pending();
        assert!(!broken.exists(), "起こせなかった写しが残った");
    }
}
