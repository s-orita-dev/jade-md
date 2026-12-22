//! メモの履歴（版）を、画面のスレッドの外の 1 本のスレッドで書く。
//! - 名前を変えた・移したときに、履歴を新しい場所へ移す（jade_core::history::move_versions）。フォルダを作る・版のファイルを
//!   移す・meta.json を書く・古いフォルダを消すを行い、この PC で 25〜275ms かかった（E2E で測った。2026-12-01。R117・R122）。
//! - 保存・ステータスの変更で、書き換える前の中身を版として残す（jade_core::history::snapshot）。ディスクが混むと、保存の
//!   止まりの半分がこれだった（R162）。
//!
//! 1 本にまとめるのは、版と移し替えを頼んだ順に行うため（保存してすぐ名前を変えたら、版を古い場所に書いてから移す。
//! 続けて名前を変えた A → B → A でも、前の移し替えと次の移し替えが入り混じらない）

use crate::i18n::tr;
use std::path::{Path, PathBuf};

/// 履歴のスレッドの仕事が終わったら届く結果（失敗したら理由）
pub type Done = futures::channel::oneshot::Receiver<Result<(), String>>;

/// 履歴を移す（呼んだスレッドで待つ）。E2E のときは、環境変数 JADE_E2E_SLOW_HISTORY_MS（ミリ秒。1 分まで）の分だけ待ってから
/// 移す（E2E の一時フォルダの履歴は小さく速いので、遅いディスクを見せかけ、画面のスレッドで待たないことを確かめる。
/// tools/e2e/cases/move-stall.test.mjs）
pub fn move_versions(root: PathBuf, from: PathBuf, to: PathBuf) -> Result<(), String> {
    if crate::e2e_outside::on()
        && let Some(ms) = std::env::var("JADE_E2E_SLOW_HISTORY_MS")
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
    {
        std::thread::sleep(std::time::Duration::from_millis(ms.min(60_000)));
    }
    jade_core::history::move_versions(&root, &from, &to)
}

/// 履歴のスレッドへの頼み
enum Work {
    /// 名前の変更・移動に合わせて、履歴を from から to へ移す
    Move { from: PathBuf, to: PathBuf },
    /// file の、書き換える前の中身 text を版として残す
    Snapshot { file: PathBuf, text: String },
}

struct Job {
    root: PathBuf,
    work: Work,
    done: futures::channel::oneshot::Sender<Result<(), String>>,
}

fn run(root: PathBuf, work: Work) -> Result<(), String> {
    match work {
        Work::Move { from, to } => move_versions(root, from, to),
        Work::Snapshot { file, text } => {
            let r = jade_core::history::snapshot(&root, &file, &text).map(|_| ());
            // 頼んだ側（編集欄など）が先に無くなっていても、残せなかったことは記録に残す
            if let Err(e) = &r {
                crate::errlog::record(
                    "error",
                    &format!("前の版を履歴に残せませんでした: {} ({e})", file.display()),
                );
            }
            r
        }
    }
}

/// 履歴を、画面のスレッドの外の 1 本のスレッドで、頼んだ順に移す。終わったら結果が届く（R117・R122）
pub fn queue(root: PathBuf, from: PathBuf, to: PathBuf) -> Done {
    send(root, Work::Move { from, to })
}

/// 書き換える前の中身 `text` を、`file` の版として、履歴のスレッドで残す。残せたか（残せなかった理由）が届く（R162）
pub fn queue_snapshot(root: PathBuf, file: PathBuf, text: String) -> Done {
    send(root, Work::Snapshot { file, text })
}

/// `create` は、ファイルが無ければ作るか（新しいメモの最初の保存・取り込みの新しいメモだけ。ほかは、無ければ移動・削除されたとして書かない）。
/// メモを保存し、書き換える前の中身を、履歴のスレッドで版として残す（jade_core::save::save_memo_with_history の、版を
/// 画面のスレッドで書かない形）。版を残せたかは、返す受け口に届く（版を残さなかった保存は None）。
/// 残せなかったときは、ここ（run）で errors.log に残す。知らせを出すかは呼ぶ側が決める
pub fn save_memo(
    path: &Path,
    raw_frontmatter: Option<&str>,
    body: &str,
    base_updated_ms: Option<f64>,
    force: bool,
    create: bool,
) -> Result<(jade_core::save::Saved, Option<Done>), jade_core::save::SaveError> {
    save_memo_in(
        jade_core::history::default_root().as_deref(),
        path,
        raw_frontmatter,
        body,
        base_updated_ms,
        force,
        create,
    )
}

/// save_memo と同じで、版を `root` の履歴に残す（None なら残さない）。一括の書き込み（app/write_jobs.rs）と取り込み
/// （app/import_apply.rs）も、版はこのスレッドに頼む（保存の版が待っている間に、別のスレッドで直に版を書くと、版の順が入れ替わる）
pub fn save_memo_in(
    root: Option<&Path>,
    path: &Path,
    raw_frontmatter: Option<&str>,
    body: &str,
    base_updated_ms: Option<f64>,
    force: bool,
    create: bool,
) -> Result<(jade_core::save::Saved, Option<Done>), jade_core::save::SaveError> {
    let root = root.map(Path::to_path_buf);
    let mut kept = None;
    let saved = jade_core::save::save_memo_keeping(
        path,
        raw_frontmatter,
        body,
        base_updated_ms,
        force,
        create,
        |before| {
            if let Some(root) = root {
                kept = Some(queue_snapshot(root, path.to_owned(), before.to_owned()));
            }
            None
        },
    )?;
    Ok((saved, kept))
}

fn send(root: PathBuf, work: Work) -> Done {
    use std::sync::{Mutex, OnceLock, mpsc};
    // スレッドを作れなかったら None（そのときは、呼んだスレッドで行う）
    static WORKER: OnceLock<Option<Mutex<mpsc::Sender<Job>>>> = OnceLock::new();
    let (done, rx) = futures::channel::oneshot::channel();
    pending_add(1);
    let job = Job { root, work, done };
    let sender = WORKER.get_or_init(|| {
        let (tx, jobs) = mpsc::channel::<Job>();
        let spawned = std::thread::Builder::new()
            .name("jade-history".into())
            .spawn(move || {
                for j in jobs {
                    // 仕事が panic しても、履歴のスレッドは続け、頼んだ数を必ず減らす（保存の列と同じ。受け口は取り消しになる）
                    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        run(j.root, j.work)
                    }));
                    pending_add(-1);
                    match r {
                        Ok(r) => {
                            let _ = j.done.send(r);
                        }
                        Err(_) => {
                            let _ = j
                                .done
                                .send(Err(tr("履歴の仕事が途中で止まりました").to_owned()));
                        }
                    }
                }
            });
        match spawned {
            Ok(_) => Some(Mutex::new(tx)),
            Err(e) => {
                eprintln!("履歴を書くスレッドを作れません（呼んだスレッドで書きます）: {e}");
                None
            }
        }
    });
    // 送れない（スレッドが無い・終わった・錠が壊れた）ときは、ここで行う
    let job = match sender.as_ref().map(|m| m.lock()) {
        Some(Ok(s)) => match s.send(job) {
            Ok(()) => return rx,
            Err(mpsc::SendError(job)) => job,
        },
        _ => job,
    };
    let r = run(job.root, job.work);
    pending_add(-1);
    let _ = job.done.send(r);
    rx
}

/// 頼んで、まだ終わっていない履歴の仕事の数（終わるときに待つ。wait_idle）
static PENDING: (std::sync::Mutex<usize>, std::sync::Condvar) =
    (std::sync::Mutex::new(0), std::sync::Condvar::new());

fn pending_add(n: isize) {
    let mut p = PENDING
        .0
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    *p = (*p as isize + n).max(0) as usize;
    if *p == 0 {
        PENDING.1.notify_all();
    }
}

/// 頼んだ履歴の仕事（版・移し替え）が全部終わるまで待つ（アプリを終えるとき。main.rs の窓を閉じるとき・quit.rs。
/// 履歴の画面を開くとき。scan_cache::wait_for_writes と同じ考え: 途中で終わると、版が書かれない・版の一部だけが新しい場所へ
/// 移り、古い場所が残る）。止まったままにならないよう、待つのは 10 秒まで。切ったら、そのことを記録に残す
pub fn wait_idle() {
    let guard = PENDING
        .0
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let (left, waited) = PENDING
        .1
        .wait_timeout_while(guard, std::time::Duration::from_secs(10), |n| *n > 0)
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if waited.timed_out() {
        let msg = format!(
            "履歴の版・移し替えを 10 秒待ちましたが、{} 件が終わらないまま進みます",
            *left
        );
        drop(left);
        eprintln!("{msg}");
        crate::errlog::record("error", &msg);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 版を頼んですぐ移し替えを頼んでも版は新しい場所に移る() {
        // 保存してすぐ名前を変えたとき: 版を古い場所に書いてから移す（頼んだ順。R162）
        let dir = std::env::temp_dir().join(format!("jade-gpui-histq-{}", std::process::id()));
        let root = dir.join("history");
        let (from, to) = (dir.join("前.md"), dir.join("後.md"));
        for i in 0..3 {
            drop(queue_snapshot(
                root.clone(),
                from.clone(),
                format!("版 {i}"),
            ));
        }
        drop(queue(root.clone(), from.clone(), to.clone()));
        wait_idle();
        assert!(jade_core::history::list(&root, &from).is_empty());
        let moved = jade_core::history::list(&root, &to);
        assert_eq!(moved.len(), 3);
        // 新しい順。先頭は最後に頼んだ版
        assert_eq!(
            jade_core::history::read(&root, &to, &moved[0]).unwrap(),
            "版 2"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
