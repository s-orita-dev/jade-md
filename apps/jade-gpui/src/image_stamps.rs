//! 描いた画像のファイルが、ほかのアプリで書き換わったかを見る。
//!
//! 画像は、パスごとに解いたものを持ち続ける（編集欄の入れ物・scaled_images.rs・大きさと向きの覚え）ので、
//! ファイルが書き換わっても、そのままでは描き直さない。Electron 版は、ファイルの変更を拾うと img を付け直して描き直す。
//! 初めて描いたときの更新日時と大きさを覚え、フォルダを読み直すたびに（監視が拾った変更・ウィンドウに戻ったとき）
//! 見比べて、変わったものだけを解き直させる（app/loading.rs の refresh_images）。
//!
//! ファイルを読むのは、いつも画面のスレッドの外で行う（届かない共有フォルダの上の画像では、1 回に 20 秒ほど止まる）。
//! 初めて描いた画像の更新日時は、このモジュールの読み役のスレッドが 1 つずつ読む。

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, mpsc};
use std::time::SystemTime;

/// ファイルの更新日時と大きさ（読めなければ None）
pub type Stamp = Option<(SystemTime, u64)>;

/// 覚えた画像の、今の見立て
enum Known {
    /// 描いたが、まだ更新日時を読んでいない（読み役のスレッドか、次の見比べが読む）
    Unread,
    /// 読んだ更新日時と大きさ（読めなかった画像は None）
    Read(Stamp),
}

/// 描いた画像のファイル → 覚えた更新日時と大きさ（読み役のスレッドも書くので、鍵で守る）
static STAMPS: LazyLock<Mutex<HashMap<PathBuf, Known>>> = LazyLock::new(Mutex::default);

fn stamps() -> std::sync::MutexGuard<'static, HashMap<PathBuf, Known>> {
    // 読み役のスレッドが落ちて鍵が毒になっていても、中身はそのまま使える（覚えを足し替えするだけ）
    STAMPS.lock().unwrap_or_else(|e| e.into_inner())
}

/// 初めて描いた画像の更新日時を読む役（1 つのスレッドで順に読む。届かない共有フォルダでも、スレッドが積み重ならない）
static READER: LazyLock<Mutex<mpsc::Sender<PathBuf>>> = LazyLock::new(|| {
    let (tx, rx) = mpsc::channel::<PathBuf>();
    std::thread::spawn(move || {
        for path in rx {
            let s = stamp(&path);
            // 読んでいる間に見比べ（take_changed）が読んでいれば、そちらを残す
            if let Some(k @ Known::Unread) = stamps().get_mut(&path) {
                *k = Known::Read(s);
            }
        }
    });
    Mutex::new(tx)
});

/// 今のファイルの更新日時と大きさ
pub fn stamp(path: &Path) -> Stamp {
    let meta = std::fs::metadata(path).ok()?;
    Some((meta.modified().ok()?, meta.len()))
}

/// 描く画像を覚える。初めてのときだけ、読み役に更新日時を読ませる（画面のスレッドでは読まない）
pub fn remember(path: &Path) {
    let mut m = stamps();
    if m.contains_key(path) {
        return;
    }
    m.insert(path.to_path_buf(), Known::Unread);
    drop(m);
    let _ = READER
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .send(path.to_path_buf());
}

/// 開いている画像 `open` のほかを忘れる（閉じたタブの画像は見比べない。また開いたら、初めてとして覚え直す）。
/// 戻り値は、残った（見比べる）画像のファイル
pub fn keep_only(open: &HashSet<PathBuf>) -> Vec<PathBuf> {
    keep_only_in(&mut stamps(), open)
}

fn keep_only_in(m: &mut HashMap<PathBuf, Known>, open: &HashSet<PathBuf>) -> Vec<PathBuf> {
    m.retain(|p, _| open.contains(p));
    m.keys().cloned().collect()
}

/// 読み直した更新日時と大きさ `fresh` を、覚えたものと見比べ、変わったファイルを返す（覚えは新しいものに替える）。
///   読めなくなったもの（共有フォルダが切れた など）は、変わったとしない（覚えを残す。解き直すと、次に描くときに
///   画面のスレッドで大きさを読み直し、届かない共有フォルダで止まる。本当に消えたときの扱いは、次に描くときに任せる）。
///   まだ読んでいなかったものは、ここで読んだものを覚えるだけにする
pub fn take_changed(fresh: Vec<(PathBuf, Stamp)>) -> Vec<PathBuf> {
    let mut m = stamps();
    fresh
        .into_iter()
        .filter_map(|(path, now)| {
            let known = m.get_mut(&path)?;
            match known {
                Known::Unread => {
                    *known = Known::Read(now);
                    None
                }
                Known::Read(_) if now.is_none() => None,
                Known::Read(old) if *old == now => None,
                Known::Read(old) => {
                    *old = now;
                    Some(path)
                }
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("jade-gpui-stamps-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// 見比べる 1 回（ファイルを読み直して take_changed に渡す）
    fn check(paths: &[&PathBuf]) -> Vec<PathBuf> {
        take_changed(paths.iter().map(|p| ((*p).clone(), stamp(p))).collect())
    }

    /// 読めなくなった（共有フォルダが切れた など）ものは変わったとしない（覚えを残す。解き直すと、画面のスレッドで
    /// 大きさを読み直し、届かない共有フォルダで止まる）。読めるようになったもの・中身が替わったものは、変わった
    #[test]
    fn unreadable_file_is_not_reported_as_changed() {
        let dir = temp_dir("gone");
        let (gone, late) = (dir.join("gone.png"), dir.join("late.png"));
        std::fs::write(&gone, "1").unwrap();
        remember(&gone);
        remember(&late); // まだ無い（None）
        // 初めての見比べは、読んだものを覚えるだけ（読み役のスレッドが先に読んでいても同じ）
        assert!(
            check(&[&gone, &late]).is_empty(),
            "描いたばかりの画像を、変わったとした"
        );
        // Some → None: 変わったとしない
        std::fs::remove_file(&gone).unwrap();
        assert!(
            check(&[&gone]).is_empty(),
            "読めなくなっただけで、変わったとした"
        );
        // None → Some: 変わった
        std::fs::write(&late, "1").unwrap();
        assert_eq!(check(&[&late]), vec![late.clone()]);
        // Some(a) → Some(b): 変わった（覚えは、読めなくなる前のもの）
        std::fs::write(&gone, "22").unwrap();
        assert_eq!(check(&[&gone]), vec![gone.clone()]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn rewritten_file_is_reported_once() {
        let dir = temp_dir("rewrite");
        let (a, b) = (dir.join("a.svg"), dir.join("b.svg"));
        std::fs::write(&a, "<svg/>").unwrap();
        std::fs::write(&b, "<svg/>").unwrap();
        remember(&a);
        remember(&b);
        assert!(
            check(&[&a, &b]).is_empty(),
            "書き換えていないのに、変わったとした"
        );
        // 大きさが変わる書き換え（更新日時の刻みが粗い所でも拾う）
        std::fs::write(&a, "<svg width='2'/>").unwrap();
        assert_eq!(check(&[&a, &b]), vec![a.clone()]);
        assert!(check(&[&a, &b]).is_empty(), "同じ書き換えを 2 回知らせた");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// 開いている画像のほかは忘れ、見比べない。また描けば、初めてとして覚え直す
    #[test]
    fn closed_images_are_forgotten() {
        let dir = temp_dir("closed");
        let (open, closed) = (dir.join("open.png"), dir.join("closed.png"));
        // ほかのテストの覚えを消さないよう、全体の覚えでなく、手元の覚えで見る
        let mut m = HashMap::from([
            (open.clone(), Known::Unread),
            (closed.clone(), Known::Unread),
        ]);
        let kept = keep_only_in(&mut m, &HashSet::from([open.clone()]));
        assert_eq!(kept, vec![open.clone()]);
        assert!(!m.contains_key(&closed), "閉じた画像を覚えたまま");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
