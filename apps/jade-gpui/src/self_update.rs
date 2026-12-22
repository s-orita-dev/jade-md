//! 新しい版への入れ替え（Electron 版の main/updates.js の check の後半・prepare・launch・will-quit。GPUI に依存しない部分）。
//! Jade は Electron 版と同じ electron-builder の NSIS インストーラー（`Jade-Setup-2.0.0.exe`）で配り、同じ形で入れ替える:
//! - 用意: 確認先のインストーラーを手元（%APPDATA%\jade-gpui\updates）に写し、終わるときに起こすものとして覚える
//! - 終わった後（main.rs の application.run から戻った所）: 覚えたインストーラーを `/S --updated` で起こす（Jade は起こし直さない）
//! - 「今すぐ再起動」（app/update.rs）: `--force-run` も付けて覚え直してから終わる（入れ終わると、インストーラーが Jade を起こす）
//!
//! インストーラーで入れたもの（exe の隣にアンインストーラーがある）だけを入れ替える。zip を展開して使う人・開発中の exe
//! （target\release\jade-gpui.exe）は、Electron 版の zip の人と同じく、新しい版があることを知らせるだけにする

use crate::i18n::{tf, tr};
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
        return Err(tf!(
            "{latest} のファイル名が正しくありません: {raw}",
            latest = crate::update_check::LATEST,
            raw = raw
        ));
    }
    let path = dir.join(name);
    if !path.is_file() {
        return Err(tf!("{path} が見つかりません", path = path.display()));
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
/// 入れ替えに使ったインストーラーを、ほかのプロセス（ウイルス対策の検査など）が開いている間は、消せない。
/// 少し待てば消せる（会社の PC の記録の os error 32。2.0.0・2.2.0・2.5.0・2.6.0）。
/// アクセス拒否（5）は入れない（待ってやり直さない）。インストーラーが動いている間（exe が動いている）も 5 になる
/// （2.11.0 の記録。2026-12-09）が、インストーラーが終わるまで数秒〜数十秒かかり、5 は権限が無いときにも出て、そのときは
/// 待っても直らない（確認のたびに、ファイル 1 つにつき 7 秒待つことになる）。5 は、起動をまたいで見分ける（`Leftovers`）
fn is_busy(e: &std::io::Error) -> bool {
    matches!(e.raw_os_error(), Some(32 | 33))
}

/// アクセス拒否（5）か。権限が無いときのほか、動いている exe を消そうとしたときにも出る
/// （2026-12-10 に、置き場所に写した ping を動かしたまま、remove_file・remove_dir_all で測った）
fn is_denied(e: &std::io::Error) -> bool {
    e.raw_os_error() == Some(5)
}

/// アクセス拒否で消せなかった物の覚え（起動をまたぐ）。
/// 消せなかったその場では、「動いているインストーラー（終われば消える）」と「権限が無い（待っても直らない）」を見分けられない。
/// 入れ替えに使ったインストーラーは、次の起動のころには終わっている。そこで、続けて 2 回の起動で同じ物を消せなかったときだけ、
/// 待っても直らない物とみなす（理由を問わず「次の起動で消えたなら害は無い」と言える）。消せなかった exe が動いているかを
/// プロセスを並べて調べる形は、5 の訳が動いている exe のときしか見分けられず、Win32 の呼び出しも増えるので採らない。
/// 覚えは置き場所の隣のファイル（`updates.leftover`）に、1 行に「初めて消せなかった起動（プロセスの番号）\t名前」で書く。
/// 同じ起動のうちの確かめ直し（手で押した「更新を確認」）は、2 回目に数えない
struct Leftovers {
    path: PathBuf,
    launch: u32,
}

impl Leftovers {
    fn for_dir(dest_dir: &Path) -> Self {
        Self {
            path: dest_dir.with_extension("leftover"),
            launch: std::process::id(),
        }
    }

    /// 今回アクセス拒否で消せなかった物（`names`）を覚え直し、前の起動から消せないままの物を返す。`names` が空なら覚えを消す。
    /// - 覚えを読めない（無いのは除く）・書けない: 次の起動で見分けられないので、全部を消せないままの物として返す
    ///   （記録しすぎの方に倒す。黙ったまま、古いインストーラーが版ごとに溜まっていくのを防ぐ）
    /// - 覚えの行が壊れている・消えた: その行は無いものとみなす（知らせるのが、1 回の起動ぶん遅れるだけ）
    fn settle(&self, names: &[String]) -> Vec<String> {
        let bytes = match std::fs::read(&self.path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(e) => {
                eprintln!(
                    "消せなかった物の覚えを読めません（{}）: {e}",
                    self.path.display()
                );
                return names.to_vec();
            }
        };
        // 中身が UTF-8 でない（書きかけで字の途中で切れた、など）のは、読めないのではなく壊れているだけ。壊れた行と同じく、
        // 読めない行を無いものとみなして、消す・書き直す所まで進める。読めないで返すと、覚えがずっと残り、
        // 初めての物を毎回その場で記録した（R220 のレビュー）
        let before = String::from_utf8_lossy(&bytes);
        if names.is_empty() {
            if let Err(e) = std::fs::remove_file(&self.path)
                && e.kind() != std::io::ErrorKind::NotFound
            {
                eprintln!(
                    "消せなかった物の覚えを消せません（{}）: {e}",
                    self.path.display()
                );
            }
            return Vec::new();
        }
        let seen: std::collections::HashMap<&str, u32> = before
            .lines()
            .filter_map(|l| {
                let (launch, name) = l.split_once('\t')?;
                Some((name, launch.parse().ok()?))
            })
            .collect();
        let mut lasting = Vec::new();
        let mut text = String::new();
        for name in names {
            // 初めて消せなかった起動を残す（同じ起動の確かめ直しで、前の起動の印を上書きしない）
            let first = seen.get(name.as_str()).copied().unwrap_or(self.launch);
            if first != self.launch {
                lasting.push(name.clone());
            }
            text.push_str(&format!("{first}\t{name}\n"));
        }
        if let Err(e) = std::fs::write(&self.path, text) {
            eprintln!(
                "消せなかった物の覚えを書けません（{}）: {e}",
                self.path.display()
            );
            return names.to_vec();
        }
        lasting
    }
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
    copy_installer_with(src, dest_dir, &RETRY, &Leftovers::for_dir(dest_dir))
}

fn copy_installer_with(
    src: &Path,
    dest_dir: &Path,
    retry: &Retry,
    memo: &Leftovers,
) -> Result<PathBuf, String> {
    let err = |what: &str, e: std::io::Error| format!("{what}: {e}");
    let _lock = PLACE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let name = src
        .file_name()
        .ok_or(tr("インストーラーの名前がありません"))?;
    let dest = dest_dir.join(name);
    std::fs::create_dir_all(dest_dir).map_err(|e| err(tr("置き場所を作れません"), e))?;
    let size = std::fs::metadata(src)
        .map_err(|e| err(tr("インストーラーを読めません"), e))?
        .len();
    if std::fs::metadata(&dest).map(|m| m.len()).ok() != Some(size) {
        let mut part = dest.clone().into_os_string();
        part.push(".part");
        retry_busy(retry, || std::fs::copy(src, &part))
            .map_err(|e| err(tr("インストーラーを写せません"), e))?;
        retry_busy(retry, || std::fs::rename(&part, &dest))
            .map_err(|e| err(tr("インストーラーを置けません"), e))?;
    }
    let left = remove_others(dest_dir, name, retry);
    let denied: Vec<String> = left
        .iter()
        .filter(|(_, e)| is_denied(e))
        .map(|(what, _)| what.clone())
        .collect();
    let lasting = memo.settle(&denied);
    for (what, e) in left {
        report_leftover(dest_dir, &what, &e, lasting.contains(&what));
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
        Err(e) => return vec![(PLACE.into(), e)],
    };
    let mut left = Vec::new();
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(e) => {
                left.push((PLACE.into(), e));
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

/// 消せずに残った物（`what`: 名前）を、どう知らせるか。`lasting` は、前の起動からアクセス拒否で消せないままか（`Leftovers`）。
/// - 使用中（やり直しを使い切った）: 黙る。ほかのプロセスが開いている間などで、次の起動の確認で消える。
///   エラーの記録に書くと、起動のときに「エラーが記録されています」と出てしまう
/// - アクセス拒否（5）で、この起動で初めて: 黙る。入れ替えに使ったインストーラーがまだ動いている間（新しい版の最初の起動の
///   確認）も 5 になり、次の起動で消える（2.11.0 で、これを記録して「エラーが記録されています」と出た。2026-12-09）
/// - それ以外（続けて 2 回の起動でアクセス拒否・ディスクの異常など）: エラーの記録に残す。待っても直らず、確認のたびに
///   失敗し続けて、古いインストーラーが版ごとに溜まっていく。配る exe は窓だけで標準エラーは誰にも見えないので、eprintln
///   だけでは気づけない。起動のたびに同じ物で何行も書かないよう、同じ置き場所（`dest_dir`）の同じ名前は起動ごとに 1 行まで
///   （errlog には、数えない種類の仕組みが無い）。置き場所ごとに分けるのは、名前だけで見ると、別の置き場所（並んで走る
///   ほかのテスト）が同じ名前を先に記録したとき記録せず、テストの結果が回す順番で変わったため（配る exe の置き場所は 1 つ）
fn report_leftover(dest_dir: &Path, what: &str, e: &std::io::Error, lasting: bool) {
    static RECORDED: LazyLock<Mutex<std::collections::HashSet<(PathBuf, String)>>> =
        LazyLock::new(Default::default);
    if is_busy(e) {
        eprintln!(
            "更新の置き場所の古いインストーラーが使用中のため残しました（次の確認で消します）: {what}: {e}"
        );
        return;
    }
    if is_denied(e) && !lasting {
        eprintln!(
            "更新の置き場所の古いインストーラーを消せないため残しました（次の起動でも消せなければ記録します）: {what}: {e}"
        );
        return;
    }
    let first = RECORDED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert((dest_dir.to_path_buf(), what.to_owned()));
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
    // 消せなかった訳は、中で知らせ終えている（返すのはテストのため）
    let _ = clear_updates_with(dest_dir, &RETRY, &Leftovers::for_dir(dest_dir));
}

/// 置き場所の全体を指す名前（片付けの失敗の知らせ・消せなかった物の覚えで使う）
const PLACE: &str = "更新の置き場所";

fn clear_updates_with(dest_dir: &Path, retry: &Retry, memo: &Leftovers) -> std::io::Result<()> {
    let _lock = PLACE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let r = match retry_busy(retry, || std::fs::remove_dir_all(dest_dir)) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        other => other,
    };
    match &r {
        Ok(()) => {
            memo.settle(&[]);
        }
        Err(e) => {
            // remove_dir_all のエラーは、どの物で止まったかを言わないので、残った物の名前で覚える。
            // 5 以外（使用中など）のときは覚えを変えない: どの物が 5 でなかったか分からず、覚えから外す物を決められない
            // （写す道は 1 つずつ訳が分かるので、5 の物だけを覚え直す）
            let lasting = is_denied(e) && !memo.settle(&left_names(dest_dir)).is_empty();
            report_leftover(dest_dir, PLACE, e, lasting);
        }
    }
    r
}

/// 片付けきれなかった置き場所に残った物の名前（並べられない・空なら、置き場所そのものの名前）
fn left_names(dest_dir: &Path) -> Vec<String> {
    let names: Vec<String> = std::fs::read_dir(dest_dir)
        .map(|entries| {
            entries
                .filter_map(|e| Some(e.ok()?.file_name().to_string_lossy().into_owned()))
                .collect()
        })
        .unwrap_or_default();
    if names.is_empty() {
        vec![PLACE.into()]
    } else {
        names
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
        let r = clear_updates_with(&updates, &RETRY, &Leftovers::for_dir(&updates));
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
        let memo = Leftovers::for_dir(&updates);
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
        let r = copy_installer_with(&src, &updates, &quick, &memo);
        let cleared = clear_updates_with(&updates, &quick, &memo);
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
        clear_updates_with(&updates, &quick, &memo).unwrap();
        assert!(!updates.exists());
    }

    /// 害の無い exe（Windows の ping）を `p` に写して動かす。新しい版で最初に起動した直後の更新の確認のとき、
    /// 入れ替えに使ったインストーラー（NSIS）がまだ動いているのと同じで、動いている間は、消そうとすると
    /// 「アクセスが拒否されました (os error 5)」になる（使用中の 32 ではない）。
    /// Drop で必ず終わらせて待つ（一時フォルダーを消せるように。テストが落ちても残さない）
    #[cfg(windows)]
    struct Running(std::process::Child);

    #[cfg(windows)]
    impl Running {
        fn start(p: &Path) -> Self {
            let root = std::env::var_os("SystemRoot").expect("SystemRoot がある");
            std::fs::copy(Path::new(&root).join(r"System32\ping.exe"), p).expect("ping を写せる");
            let child = Command::new(p)
                .args(["-n", "60", "127.0.0.1"])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .expect("写した ping を動かせる");
            Self(child)
        }

        fn stop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    #[cfg(windows)]
    impl Drop for Running {
        fn drop(&mut self) {
            self.stop();
        }
    }

    /// 2.11.0 の会社の PC の記録（2026-12-09）の「更新の置き場所の古いインストーラーを消せませんでした（更新の置き場所）:
    /// アクセスが拒否されました。 (os error 5)」。2.11.0 に入れ替えた直後の最初の起動で、確認が最新になり、置き場所を
    /// 片付けようとして、まだ動いている入れ替えのインストーラーを消せなかった。次の起動では消える無害な物なのに、
    /// エラーとして記録し、次の起動で「エラーが記録されています」と出た
    #[cfg(windows)]
    #[test]
    fn 入れ替えに使ったインストーラーが動いている間の片付けは_記録しない() {
        let d = tempfile::TempDir::new().unwrap();
        let updates = d.path().join("updates");
        std::fs::create_dir_all(&updates).unwrap();
        let exe = updates.join("busy-installer.exe");
        let mut running = Running::start(&exe);
        // 動いている exe は、消そうとすると 5 になる（ファイルでも、置き場所ごとでも）
        let denied = |r: std::io::Result<()>| r.err().and_then(|e| e.raw_os_error());
        assert_eq!(denied(std::fs::remove_file(&exe)), Some(5));
        assert_eq!(denied(std::fs::remove_dir_all(&updates)), Some(5));
        crate::errlog::take_recorded();
        clear_updates(&updates);
        assert_eq!(
            crate::errlog::take_recorded(),
            [],
            "動いているインストーラーが残っただけで、エラーとして記録した"
        );
        assert!(exe.exists(), "動いている間に消えた");
        // 終わった後の確認（次の起動）では、消える
        running.stop();
        clear_updates(&updates);
        assert!(!updates.exists(), "終わった後の確認で、消えなかった");
        assert_eq!(crate::errlog::take_recorded(), []);
    }

    /// 同じく、新しい版を写すときに、ほかの名前の古い版がまだ動いていても、記録しない（次の確認で消える）
    #[cfg(windows)]
    #[test]
    fn 古い版のインストーラーが動いていても_記録せず_次の確認で消す() {
        let d = tempfile::TempDir::new().unwrap();
        let (share, updates) = (d.path().join("share"), d.path().join("updates"));
        std::fs::create_dir_all(&share).unwrap();
        std::fs::create_dir_all(&updates).unwrap();
        let src = share.join("Jade-Setup-2.12.0.exe");
        std::fs::write(&src, b"new version").unwrap();
        let old = updates.join("busy-installer.exe");
        let mut running = Running::start(&old);
        crate::errlog::take_recorded();
        let r = copy_installer(&src, &updates);
        assert_eq!(r, Ok(updates.join("Jade-Setup-2.12.0.exe")));
        assert_eq!(
            crate::errlog::take_recorded(),
            [],
            "動いている古い版が残っただけで、エラーとして記録した"
        );
        assert!(old.exists(), "動いている間に消えた");
        running.stop();
        copy_installer(&src, &updates).unwrap();
        assert!(!old.exists(), "終わった後の確認で、消えなかった");
        assert_eq!(crate::errlog::take_recorded(), []);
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

    /// 消せずに残った物の知らせ方。使用中（待ってもやり直しを使い切った）と、この起動で初めてのアクセス拒否は、
    /// 次の起動の確認で消えるので、黙る。それ以外（続けて 2 回の起動でアクセス拒否・ディスクの異常など）は、待っても直らず、
    /// 古いインストーラーが版ごとに溜まっていくので、エラーの記録に残す。ただし起動のたびに同じ物で何行も書かないよう、
    /// 同じ名前は 1 行まで（配る exe は窓だけで、標準エラーは誰にも見えない）
    #[test]
    fn 残った物のうち_使用中と初めてのアクセス拒否は黙り_ほかは記録に残す() {
        let os = |code| std::io::Error::from_raw_os_error(code);
        let none = || crate::errlog::take_recorded();
        none();
        // 重なり止めは置き場所ごとなので、このテストだけの置き場所（ほかのテストと重ならない）
        let d = tempfile::TempDir::new().unwrap();
        let here = d.path();
        // 使用中（32）・ロック（33）: 黙る（前の起動から残っていても）
        report_leftover(here, "Jade-Setup-1.0.0.exe", &os(32), true);
        report_leftover(here, "Jade-Setup-1.0.1.exe", &os(33), false);
        assert_eq!(none(), [], "使用中のままの物を、エラーとして記録した");
        // この起動で初めてのアクセス拒否（5）: 黙る
        report_leftover(here, "Jade-Setup-1.1.0.exe", &os(5), false);
        assert_eq!(none(), [], "初めてのアクセス拒否を、エラーとして記録した");
        // 前の起動から消せないままのアクセス拒否・ディスクがいっぱい（112）: 記録に残す
        report_leftover(here, "Jade-Setup-1.1.0.exe", &os(5), true);
        report_leftover(here, "Jade-Setup-1.1.1.exe", &os(112), false);
        let recorded = none();
        assert_eq!(recorded.len(), 2, "{recorded:?}");
        assert!(recorded.iter().all(|(kind, _)| kind == "error"));
        assert!(
            recorded[0].1.contains("Jade-Setup-1.1.0.exe"),
            "{recorded:?}"
        );
        // 同じ名前は、起動ごとに 1 行まで
        report_leftover(here, "Jade-Setup-1.1.0.exe", &os(5), true);
        report_leftover(here, "Jade-Setup-1.1.0.exe", &os(5), true);
        assert_eq!(none(), [], "同じ物を何度も記録した");
        // 使用中で黙った物でも、後で別の訳（権限）で消せなくなれば記録する
        report_leftover(here, "Jade-Setup-1.0.0.exe", &os(5), true);
        assert_eq!(none().len(), 1);
    }

    /// 起動（`launch`）を決めた覚え。テストでは、プロセスの番号の代わりに起動を名指しして、起動し直しをまねる
    fn memo_at(updates: &Path, launch: u32) -> Leftovers {
        Leftovers {
            path: updates.with_extension("leftover"),
            launch,
        }
    }

    /// 消せなかった物の覚え: 続けて 2 回の起動で同じ物を消せなかったときだけ、消せないままの物とする。
    /// 同じ起動のうちの確かめ直しは数えない。消えた物・消せた後は忘れる
    #[test]
    fn 消せなかった物は_続けて2回の起動で消せないときだけ残り続けている物とする() {
        let d = tempfile::TempDir::new().unwrap();
        let updates = d.path().join("updates");
        let names = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let (first, second, third) = (
            memo_at(&updates, 1),
            memo_at(&updates, 2),
            memo_at(&updates, 3),
        );
        assert_eq!(
            first.settle(&names(&["a.exe", "b.exe"])),
            Vec::<String>::new()
        );
        // 同じ起動のうちの確かめ直し（手で押した「更新を確認」）
        assert_eq!(
            first.settle(&names(&["a.exe", "b.exe"])),
            Vec::<String>::new()
        );
        // 次の起動: b.exe は消えた。a.exe は続けて消せない
        assert_eq!(second.settle(&names(&["a.exe"])), names(&["a.exe"]));
        // 次の起動の確かめ直しでも、前の起動からの物のまま（記録の重なりは report_leftover が 1 行にする）
        assert_eq!(second.settle(&names(&["a.exe"])), names(&["a.exe"]));
        // 消えた b.exe が、後の起動で別の物として出ても、初めてとみなす
        assert_eq!(third.settle(&names(&["b.exe"])), Vec::<String>::new());
        // 全部消せたら、覚えも消す
        assert_eq!(third.settle(&[]), Vec::<String>::new());
        assert!(!updates.with_extension("leftover").exists(), "覚えが残った");
        assert_eq!(second.settle(&names(&["b.exe"])), Vec::<String>::new());
    }

    /// 覚えが壊れていても、その行を無いものとみなすだけ（知らせるのが 1 回の起動ぶん遅れる）。
    /// 覚えを読めない・書けないときは、次の起動で見分けられないので、その場で消せないままの物とする（記録しすぎの方に倒す）
    #[test]
    fn 覚えが壊れていれば無いものとみなし_読めない書けないならその場で記録の方に倒す() {
        let d = tempfile::TempDir::new().unwrap();
        let updates = d.path().join("updates");
        let names = vec!["a.exe".to_owned()];
        std::fs::write(
            updates.with_extension("leftover"),
            "壊れた行\nx\ta.exe\n\t\n1\n",
        )
        .unwrap();
        assert_eq!(memo_at(&updates, 1).settle(&names), Vec::<String>::new());
        assert_eq!(
            memo_at(&updates, 2).settle(&names),
            names,
            "書き直した覚えを読めない"
        );
        // 覚えの場所がフォルダー（読めない・書けない）
        let blocked = d.path().join("blocked");
        std::fs::create_dir_all(blocked.with_extension("leftover")).unwrap();
        assert_eq!(memo_at(&blocked, 1).settle(&names), names);
    }

    /// 覚えが UTF-8 でない（多バイトの字の途中で切れた書きかけ）と、読めないとして先に返り、消すのも書き直すのも
    /// しなかった。覚えがずっと残り、別の起動の初めてのアクセス拒否を毎回その場で記録した（R220 のレビュー。2026-12-10）。
    /// 中身が壊れているだけなら、壊れた行と同じく無いものとみなして進める
    #[test]
    fn 覚えが_utf8_でなくても_壊れた行とみなして消すのと書き直しを進める() {
        let d = tempfile::TempDir::new().unwrap();
        let updates = d.path().join("updates");
        let path = updates.with_extension("leftover");
        let names = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let write_broken = || {
            let mut bytes = b"1\ta.exe\n2\t".to_vec();
            bytes.extend_from_slice(&"書".as_bytes()[..2]);
            std::fs::write(&path, bytes).unwrap();
        };
        // 片付けが済めば、覚えを消す
        write_broken();
        assert_eq!(memo_at(&updates, 3).settle(&[]), Vec::<String>::new());
        assert!(!path.exists(), "読めない覚えが、片付けの後も残った");
        // 初めて消せない物は黙り、覚えを書き直す
        write_broken();
        assert_eq!(
            memo_at(&updates, 3).settle(&names(&["b.exe"])),
            Vec::<String>::new(),
            "覚えの中身が壊れているだけで、初めての物をその場で記録の方に倒した"
        );
        assert_eq!(
            memo_at(&updates, 4).settle(&names(&["b.exe"])),
            names(&["b.exe"]),
            "覚えを書き直していない"
        );
        // 壊れていない行（起動 1 の a.exe）は生きる
        write_broken();
        assert_eq!(
            memo_at(&updates, 3).settle(&names(&["a.exe"])),
            names(&["a.exe"])
        );
    }

    /// 起動ごとに 1 行までの重なり止め（report_leftover の RECORDED）が、置き場所を問わず名前だけで見ていたので、
    /// ほかの所（並んで走るほかのテスト）が同じ名前（更新の置き場所）を先に記録していると、記録しなかった。
    /// テストの結果が回す順番で変わる（R220 のレビュー。2026-12-10）。重なり止めは置き場所ごとに分ける
    #[cfg(windows)]
    #[test]
    fn 別の置き場所が同じ名前を先に記録していても_続けて2回の起動で消せなければ記録する() {
        let d = tempfile::TempDir::new().unwrap();
        let stuck = |name: &str| {
            let dir = d.path().join(name);
            std::fs::create_dir_all(&dir).unwrap();
            let running = Running::start(&dir.join("stuck-installer.exe"));
            let _ = clear_updates_with(&dir, &RETRY, &memo_at(&dir, 1));
            let _ = clear_updates_with(&dir, &RETRY, &memo_at(&dir, 2));
            (running, crate::errlog::take_recorded())
        };
        crate::errlog::take_recorded();
        let (_first, _) = stuck("first");
        let (_second, recorded) = stuck("second");
        assert_eq!(
            recorded.len(),
            1,
            "別の置き場所が同じ名前を記録した後で、記録しなかった: {recorded:?}"
        );
    }

    /// 入れ替えに使ったインストーラーが、次の起動でもまだ動いている（消せない）なら、待っても直らない物として記録する。
    /// 本当に権限が無い物と同じく、気づけるままにする
    #[cfg(windows)]
    #[test]
    fn 続けて2回の起動で消せなければ_記録する() {
        let d = tempfile::TempDir::new().unwrap();
        let (share, updates) = (d.path().join("share"), d.path().join("updates"));
        std::fs::create_dir_all(&share).unwrap();
        std::fs::create_dir_all(&updates).unwrap();
        let _running = Running::start(&updates.join("stuck-installer.exe"));
        crate::errlog::take_recorded();
        // 片付け（最新だったとき）
        assert!(clear_updates_with(&updates, &RETRY, &memo_at(&updates, 1)).is_err());
        assert!(clear_updates_with(&updates, &RETRY, &memo_at(&updates, 1)).is_err());
        assert_eq!(crate::errlog::take_recorded(), [], "1 回目の起動で記録した");
        assert!(clear_updates_with(&updates, &RETRY, &memo_at(&updates, 2)).is_err());
        let recorded = crate::errlog::take_recorded();
        assert_eq!(recorded.len(), 1, "{recorded:?}");
        assert!(
            recorded[0].1.contains("（更新の置き場所）") && recorded[0].1.contains("os error 5"),
            "{recorded:?}"
        );
        // 写すとき（新しい版があったとき）に消す古い版も同じ（別の置き場所で見る）
        let src = share.join("Jade-Setup-2.12.0.exe");
        std::fs::write(&src, b"new version").unwrap();
        let other = d.path().join("other");
        std::fs::create_dir_all(&other).unwrap();
        let _running2 = Running::start(&other.join("stuck-old.exe"));
        copy_installer_with(&src, &other, &RETRY, &memo_at(&other, 1)).unwrap();
        assert_eq!(crate::errlog::take_recorded(), [], "1 回目の起動で記録した");
        copy_installer_with(&src, &other, &RETRY, &memo_at(&other, 2)).unwrap();
        let recorded = crate::errlog::take_recorded();
        assert_eq!(recorded.len(), 1, "{recorded:?}");
        assert!(recorded[0].1.contains("stuck-old.exe"), "{recorded:?}");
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
