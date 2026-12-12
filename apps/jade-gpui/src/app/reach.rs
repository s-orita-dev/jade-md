//! ルート（開いたフォルダ）に届くかを、短い時間で確かめる（レビュー 5-list の未確認の疑い 4）。
//!
//! 切断されたネットワークドライブ・回線の切れた Box Drive では、フォルダの一覧を読むのに 20 秒ほど止まる
//! （届かない UNC の GetFileSystemEntries で 21 秒を計った）。読み込みはルートを順に読むので、その間ほかのルートも待ち、
//! 監視の読み直しのたびに止まる。読む前に、別のスレッドでフォルダの metadata を取り、時間内に返らなければ届かないとみなす。
//! 確かめのスレッドは、返ってきたら捨てる。同じルートの確かめが走っている間は、新しく起こさない（届かないとみなす）

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, mpsc};

use crate::i18n::{tf, tr};
use std::time::Duration;

/// 確かめが走っているルート（返ってくるまで、同じルートの確かめを新しく起こさない）
static IN_FLIGHT: LazyLock<Mutex<HashSet<PathBuf>>> = LazyLock::new(Mutex::default);

/// 届くかを確かめる時間
pub(super) const PROBE_TIMEOUT: Duration = Duration::from_secs(2);

/// `dir` に届くか。届かなければ理由（「フォルダを読めませんでした: 」の後ろに付ける文）
pub(super) fn probe(dir: &Path, timeout: Duration) -> Result<(), String> {
    {
        // 確かめのスレッドが落ちて鍵が毒になっていても、中身はそのまま使える（集合を足し引きするだけ）
        let mut running = IN_FLIGHT.lock().unwrap_or_else(|e| e.into_inner());
        if !running.insert(dir.to_owned()) {
            return Err(tr("応答がありません（前の確かめがまだ終わっていません）").to_owned());
        }
    }
    let (tx, rx) = mpsc::channel();
    let owned = dir.to_owned();
    // 返ってきたらスレッドは終わる（待つ側が先に諦めていれば、結果は捨てる）
    std::thread::spawn(move || {
        let result = std::fs::metadata(&owned);
        IN_FLIGHT
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&owned);
        let _ = tx.send(result);
    });
    match rx.recv_timeout(timeout) {
        Ok(Ok(meta)) if meta.is_dir() => Ok(()),
        Ok(Ok(_)) => Err(tr("フォルダではありません").to_owned()),
        Ok(Err(e)) => Err(e.to_string()),
        Err(_) => Err(tf!("{n} 秒待っても応答がありません", n = timeout.as_secs())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_root_is_unreachable_and_existing_root_is_reachable() {
        let dir = std::env::temp_dir();
        assert_eq!(probe(&dir, PROBE_TIMEOUT), Ok(()));
        let missing = dir.join(format!("jade-no-such-root-{}", std::process::id()));
        assert!(probe(&missing, PROBE_TIMEOUT).is_err());
    }
}

#[cfg(test)]
mod load_tests {
    use super::super::*;
    use std::sync::atomic::AtomicUsize;

    /// 届かないルートのメモは「消えた」と扱わない: 前の読み込み（キャッシュ）の中身を残すので、Vault に残り、
    /// タブも外れず（tab_prune は Vault にあるメモのタブを外さない）、ファイルが消えた知らせも出ない
    #[test]
    fn unreachable_root_keeps_its_previous_memos() {
        let base = std::env::temp_dir().join(format!("jade-reach-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let (a, b) = (base.join("A"), base.join("B"));
        std::fs::create_dir_all(a.join("sub")).unwrap();
        std::fs::create_dir_all(b.join("案件")).unwrap();
        std::fs::write(a.join("sub").join("a.md"), "a").unwrap();
        std::fs::write(b.join("案件").join("b.md"), "#仕事").unwrap();
        std::fs::create_dir_all(b.join("図")).unwrap();
        std::fs::write(b.join("図").join("flow.svg"), "<svg/>").unwrap();
        let exts = jade_core::parse_exts("svg");
        let roots = vec![
            crate::roots::Root {
                name: "A".into(),
                dir: a.clone(),
            },
            crate::roots::Root {
                name: "B".into(),
                dir: b.clone(),
            },
        ];
        let progress = AtomicUsize::new(0);
        // 1 回目は両方に届く（キャッシュができる）
        let first = load_roots(&roots, Vec::new(), &exts, &progress, |_| Ok(()));
        assert_eq!(first.vault.len(), 2);
        // 2 回目は B に届かない（ドライブが切れた: フォルダが見えない。読めば B のメモは 0 件になる）
        std::fs::remove_dir_all(&b).unwrap();
        let unreachable = b.clone();
        let second = load_roots(&roots, first.caches, &exts, &progress, |dir| {
            if dir == unreachable {
                Err("応答がありません".into())
            } else {
                Ok(())
            }
        });
        let files: Vec<&str> = second
            .vault
            .memos()
            .iter()
            .map(|m| m.file.as_str())
            .collect();
        assert_eq!(files, ["A/sub/a.md", "B/案件/b.md"]);
        assert!(
            second.dirs.iter().any(|d| d == "B/案件"),
            "{:?}",
            second.dirs
        );
        // メモ以外のファイル（画像）も、前の読み込みのものを残す（ツリーに出し、画像のタブを外さない）
        let kept: Vec<&str> = second.files.iter().map(|f| f.file.as_str()).collect();
        assert_eq!(kept, ["B/図/flow.svg"]);
        assert!(second.dirs.iter().any(|d| d == "B/図"), "{:?}", second.dirs);
        // 次の読み直しでも使えるよう、B のキャッシュはそのまま残す
        assert_eq!(second.caches[1].len(), 1);
        // on_loaded が出す知らせの文（loading.rs の root_load_failures）
        let names: Vec<(&str, &Path)> = roots
            .iter()
            .map(|r| (r.name.as_str(), r.dir.as_path()))
            .collect();
        assert_eq!(
            super::super::loading::root_load_failures(&names, &second.errors),
            ["「B」を読み込めませんでした: 応答がありません"]
        );
        // 「「B」を読み込めませんでした: 応答がありません」と知らせる元（ルートそのもののエラー）
        assert!(
            second
                .errors
                .iter()
                .any(|e| e.path == b && e.message.ends_with("応答がありません")),
            "{:?}",
            second.errors
        );
        let _ = std::fs::remove_dir_all(&base);
    }
}
