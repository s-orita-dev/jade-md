//! メモのファイルの書き込み（保存・ステータスとタグ）を、画面のスレッドの外の 1 本のスレッドで、頼んだ順に行う（R162 の 3）。
//! 前は画面のスレッドで書いていたので、ディスクが混むと、保存のたびに画面が止まった（ディスク 300ms で約 300ms）。
//!
//! 1 本にまとめるのは、同じファイルへの書き込みを頼んだ順に 1 つずつ行うため（2 つの編集欄・保存とステータスの書き込みが、
//! 同じファイルに並んで書かない）。ほかのアプリでの更新との食い違いの確かめ（基準の更新日時と今の更新日時を比べる）と、
//! 履歴に残す前の中身の読み込みは、頼んだ物の中（jade_core::save::save_memo_keeping）で、書く直前に、このスレッドで行う
//! （頼んだ時点で比べると、並んで待つ間の外の書き換えを踏みつぶし、1 つ前の保存より古い中身を版にするため）。
//! 書く仕方（write_atomic: 一時ファイル → sync → 入れ替え）は変えない。
//!
//! Vault のファイルを動かす・消す仕事（メモとフォルダの名前の変更・移動・ごみ箱）も、この列に入れる（レビューの重要 1・2）。
//! 列の外でファイルを動かすと、待っている書き込みが、動かす前の道に書いて古い場所に作り直していた。
//! 道の付け替え: 列は、済んだ移動（前の道 → 後の道。消したら後の道は無し）を番号つきで覚える（record_move）。書き込みは、
//! 頼んだ時に「画面が当て終えた移動の番号」（applied）を写し、書く時に、それより後の移動を当てて今の道を引く（resolve）。
//! 画面の道（編集欄・一覧）は、移動を書き終えた知らせで付け替え、note_applied で番号を進める。
//!
//! 道の文字列を範囲の添字（`s[a..b]`）で切らない（clippy::string_slice を止める）。小文字にしてバイト数が変わる字で、
//! 字の途中を指して落ちた（R221 の洗い出し）。`get` で切る
#![deny(clippy::string_slice)]

use std::path::{Path, PathBuf};

use crate::i18n::{n_, tr};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

/// 列で済んだ移動
struct Moved {
    seq: u64,
    from: PathBuf,
    /// 動かした先（消した・ごみ箱へ移したなら None）
    to: Option<PathBuf>,
}

static MOVES: Mutex<Vec<Moved>> = Mutex::new(Vec::new());
/// 終えた仕事の数と、今行っている仕事を始めた時刻（E2E の状態に出す。進まない列を見つける）
static DONE_JOBS: AtomicU64 = AtomicU64::new(0);
static RUNNING_SINCE: Mutex<Option<std::time::Instant>> = Mutex::new(None);

/// E2E の状態に出す: 頼んで終わっていない仕事の数・終えた仕事の数・今の仕事を始めてからの時間（ms）
pub fn e2e_status() -> (usize, u64, Option<u128>) {
    let pending = *PENDING
        .0
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let running = RUNNING_SINCE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .map(|t| t.elapsed().as_millis());
    (pending, DONE_JOBS.load(Ordering::SeqCst), running)
}
static LAST_SEQ: AtomicU64 = AtomicU64::new(0);
/// 列の中で、ファイル・フォルダを動かしている・消している途中の数（moving）
static MOVING: AtomicU64 = AtomicU64::new(0);
static APPLIED: AtomicU64 = AtomicU64::new(0);
/// 覚えておく移動の数（古い物から捨てる。頼んでから書くまでに、これより多くの移動が挟まることは無い）
const KEEP_MOVES: usize = 4096;

/// 保存の仕事が、結果を返さずに終わったとき（panic など）の文（書けたとは扱わない。未保存のまま知らせる）
const GONE_TEXT: &str =
    n_("保存の仕事が途中で止まったため、書けませんでした（未保存のまま残しています）");

/// 今の言語の `GONE_TEXT`
pub fn gone_text() -> &'static str {
    tr(GONE_TEXT)
}

/// 画面のスレッドが当て終えた移動の番号（書き込みを頼む時に写し、resolve に渡す）
pub fn applied() -> u64 {
    APPLIED.load(Ordering::SeqCst)
}

/// 画面のスレッドが、番号 `seq` までの移動を、編集欄・一覧に当て終えた
pub fn note_applied(seq: u64) {
    APPLIED.fetch_max(seq, Ordering::SeqCst);
}

/// 列で動かしている途中か、ディスクの上は済ませたが画面のスレッドがまだ当てていない移動（名前の変更・移動・削除）があるか。
/// ある間に読んだフォルダの中身は、画面の知っている道より新しい（移した元の道のメモが無い）ので、loading.rs の on_loaded は、
/// 無いことを理由にした片付け（タブを閉じるなど）をしない。済ませた知らせが当てた後に読み直す（R162 の 3）
pub fn moves_unapplied() -> bool {
    MOVING.load(Ordering::SeqCst) > 0
        || LAST_SEQ.load(Ordering::SeqCst) > APPLIED.load(Ordering::SeqCst)
}

/// 列の中で、`from` を `to` へ動かす・消す（`to` が None）呼び出し `op` を行い、済んだら移動として覚える。番号を返す
/// （書き終えた知らせで note_applied に渡す）。動かしている間も moves_unapplied を真にする: OS の名前の変更・ごみ箱へ移す
/// 呼び出しは、ほかからは新しい名前が見えた後、数百 ms たってから戻ることがあり、その間に読み直しが元の道のメモを
/// 読めず（見つからない）、外で消えたとしてタブを閉じていた（R162 の 3）
pub fn moving<T, E>(
    from: &Path,
    to: Option<&Path>,
    op: impl FnOnce() -> Result<T, E>,
) -> Result<(u64, T), E> {
    struct Done;
    impl Drop for Done {
        fn drop(&mut self) {
            MOVING.fetch_sub(1, Ordering::SeqCst);
        }
    }
    MOVING.fetch_add(1, Ordering::SeqCst);
    let _done = Done;
    let r = op()?;
    Ok((record_move(from, to), r))
}

/// 列の中で、移動（`to` が None なら消した）を済ませたことを覚える。番号を返す（書き終えた知らせで note_applied に渡す）
fn record_move(from: &Path, to: Option<&Path>) -> u64 {
    let seq = LAST_SEQ.fetch_add(1, Ordering::SeqCst) + 1;
    let mut moves = MOVES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if moves.len() >= KEEP_MOVES {
        moves.remove(0);
    }
    moves.push(Moved {
        seq,
        from: from.to_path_buf(),
        to: to.map(Path::to_path_buf),
    });
    seq
}

/// `path`（頼んだ時の道。画面は番号 `since` までの移動を当て終えていた）の、今の道。それより後の移動を順に当てる。
/// 消したファイル・フォルダの中なら None（書かずに、移動・削除されたとして知らせる）
pub fn resolve(path: &Path, since: u64) -> Option<PathBuf> {
    let moves = MOVES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut now = path.to_path_buf();
    for m in moves.iter().filter(|m| m.seq > since) {
        let Some(rest) = strip_prefix_ci(&now, &m.from) else {
            continue;
        };
        now = m.to.as_ref()?.join(rest);
    }
    Some(now)
}

/// `base` の中（か同じ道）なら、残りの道（大文字・小文字は区別しない。Windows の道）
fn strip_prefix_ci(path: &Path, base: &Path) -> Option<PathBuf> {
    // 1 字ずつ小文字にする（両方を同じ規則で。str::to_lowercase は語末の Σ を ς にし、1 字ずつとは違う）
    let lower = |s: &str| s.chars().flat_map(char::to_lowercase).collect::<String>();
    let keep = path.to_string_lossy().replace('/', "\\");
    let b = lower(base.to_string_lossy().trim_end_matches(['\\', '/'])).replace('/', "\\");
    // 元の道の頭を 1 字ずつ小文字にして、b と同じになる所まで進み、残りを元の道から切る。
    // 小文字にするとバイト数が変わる字（K・Ω は短く、İ は長くなる）があるので、小文字の道の長さで元の道を切らない
    // （前は切っていて、字の途中を指して落ちる・1 バイト前から切って道を誤ることがあった。R221 の洗い出し）
    let mut low = String::new();
    let mut end = keep.len();
    for (i, c) in keep.char_indices() {
        if low.len() >= b.len() {
            end = i;
            break;
        }
        low.extend(c.to_lowercase());
        if !b.starts_with(&low) {
            return None;
        }
    }
    if low != b {
        return None;
    }
    // 大文字・小文字は元の道のまま残す
    match keep.get(end..)? {
        "" => Some(PathBuf::new()),
        rest => rest.strip_prefix('\\').map(PathBuf::from),
    }
}

/// 書き込みを頼む。`job` はこのスレッドで、頼んだ順に行う。結果は返す受け口に届く
pub fn write<T: Send + 'static>(
    job: impl FnOnce() -> T + Send + 'static,
) -> futures::channel::oneshot::Receiver<T> {
    use std::sync::{Mutex, OnceLock, mpsc};
    type Job = Box<dyn FnOnce() + Send>;
    // スレッドを作れなかったら None（そのときは、呼んだスレッドで書く）
    static WORKER: OnceLock<Option<Mutex<mpsc::Sender<Job>>>> = OnceLock::new();
    let (tx, rx) = futures::channel::oneshot::channel();
    pending_add(1);
    let job: Job = Box::new(move || {
        // 仕事が panic しても、保存のスレッドは続け（後の頼みを黙って積まない）、頼んだ数を必ず減らす（終えるときに待ち続けない）。
        //   受け口は取り消し（Canceled）になり、呼ぶ側は書けなかったとして知らせる（GONE_TEXT）。panic の中身は、panic の
        //   受け止め（errlog）が errors.log に残す（2 人目のレビューの重要）
        *RUNNING_SINCE
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(std::time::Instant::now());
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(job));
        *RUNNING_SINCE
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
        DONE_JOBS.fetch_add(1, Ordering::SeqCst);
        pending_add(-1);
        if let Ok(r) = r {
            let _ = tx.send(r);
        }
    });
    let sender = WORKER.get_or_init(|| {
        let (tx, jobs) = mpsc::channel::<Job>();
        let spawned = std::thread::Builder::new()
            .name("jade-save".into())
            .spawn(move || {
                for j in jobs {
                    j();
                }
            });
        match spawned {
            Ok(_) => Some(Mutex::new(tx)),
            Err(e) => {
                eprintln!("保存のスレッドを作れません（画面のスレッドで書きます）: {e}");
                None
            }
        }
    });
    // 送れない（スレッドが無い・終わった・錠が壊れた）ときは、ここで書く
    let job = match sender.as_ref().map(|m| m.lock()) {
        Some(Ok(s)) => match s.send(job) {
            Ok(()) => return rx,
            Err(mpsc::SendError(job)) => job,
        },
        _ => job,
    };
    job();
    rx
}

/// 頼んで、まだ終わっていない書き込みの数（終わるときに待つ。wait_idle）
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

/// 頼んだ書き込みが全部終わるまで待つ（アプリを終えるときだけ。JadeApp::wait_saves_for_exit）。
/// 画面のスレッドを塞いでよいのは、ここだけ。止まったままにならないよう 10 秒で切り、切ったら終わっていない数を返す
/// （記録は呼ぶ側が、書けていないメモの題を付けて残す）
pub fn wait_idle() -> Option<usize> {
    let guard = PENDING
        .0
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let (left, waited) = PENDING
        .1
        .wait_timeout_while(guard, std::time::Duration::from_secs(10), |n| *n > 0)
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    waited.timed_out().then_some(*left)
}

#[cfg(test)]
mod tests {
    #[test]
    fn 頼んだ順に書き_待てば全部終わっている() {
        let log = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        for i in 0..5 {
            let log = log.clone();
            drop(super::write(move || {
                std::thread::sleep(std::time::Duration::from_millis(5 - i));
                log.lock().unwrap().push(i);
            }));
        }
        super::wait_idle();
        assert_eq!(*log.lock().unwrap(), vec![0, 1, 2, 3, 4]);
    }

    #[test]
    fn 頼んだ後に済んだ移動だけを当てて今の道を引く() {
        use std::path::Path;
        let base = Path::new(r"C:\v");
        let since = super::applied();
        // フォルダの名前の変更（中のメモの道も付け替わる。大文字・小文字は区別しない）
        let s1 = super::record_move(&base.join("箱"), Some(&base.join("改箱")));
        assert_eq!(
            super::resolve(&base.join("箱").join("置き.md"), since),
            Some(base.join("改箱").join("置き.md"))
        );
        assert_eq!(
            super::resolve(&base.join("箱x").join("a.md"), since),
            Some(base.join("箱x").join("a.md"))
        );
        // 画面が当て終えた後に頼んだ道（もう新しい道）は、そのまま
        assert_eq!(
            super::resolve(&base.join("改箱").join("置き.md"), s1),
            Some(base.join("改箱").join("置き.md"))
        );
        // 続けて動かした・消した
        super::record_move(
            &base.join("改箱").join("置き.md"),
            Some(&base.join("置き.md")),
        );
        assert_eq!(
            super::resolve(&base.join("箱").join("置き.md"), since),
            Some(base.join("置き.md"))
        );
        super::record_move(&base.join("置き.md"), None);
        assert_eq!(
            super::resolve(&base.join("箱").join("置き.md"), since),
            None
        );
    }

    /// 小文字にするとバイト数が変わる字（ケルビンの記号 K は 3 バイト→ k は 1 バイト、İ は 2 バイト→ i̇ は 3 バイト）が、
    /// フォルダーより後ろにあっても、落ちず、残りの道を元の字のまま返す（R221 の洗い出し。前は小文字の長さで元の道を切って、
    /// K では字の途中を指して落ち、İ では 1 バイト前から切って「\İ.md」を返した）
    #[test]
    fn 小文字でバイト数が変わる字が後ろにあっても_落ちず_残りの道を返す() {
        use std::path::{Path, PathBuf};
        let base = Path::new(r"C:\v\箱");
        let bad: Vec<String> = [
            "\u{212A}.md",
            "\u{130}.md",
            "a\u{212A}\\\u{130}b.md",
            "\u{2126}",
        ]
        .iter()
        .filter_map(|rest| {
            let got = std::panic::catch_unwind(|| super::strip_prefix_ci(&base.join(rest), base));
            (got.as_ref().ok() != Some(&Some(PathBuf::from(rest))))
                .then(|| format!("{rest}: {got:?}"))
        })
        .collect();
        assert!(bad.is_empty(), "{bad:#?}");
        // 大文字・小文字が違う道も、同じ道として外す（今までどおり）
        assert_eq!(
            super::strip_prefix_ci(Path::new("c:\\V\\箱\\\u{212A}.md"), Path::new(r"C:\v\箱\")),
            Some(PathBuf::from("\u{212A}.md"))
        );
        // フォルダーの字が K で、道が k でも、同じ道（前と同じく、両方を小文字にして比べる）
        assert_eq!(
            super::strip_prefix_ci(Path::new(r"C:\k\a.md"), Path::new("C:\\\u{212A}")),
            Some(PathBuf::from("a.md"))
        );
        assert_eq!(
            super::strip_prefix_ci(Path::new(r"C:\v\箱x\a.md"), base),
            None
        );
        assert_eq!(super::strip_prefix_ci(base, base), Some(PathBuf::new()));
    }

    /// 動かしている途中（OS の呼び出しが戻る前）から、読み直しの結果を古いかもしれないとする。動かせなければ覚えない
    #[test]
    fn 動かしている途中も_当てていない移動があるとする() {
        use std::path::Path;
        let base = Path::new(r"C:\動かす途中");
        let since = super::applied();
        let r = super::moving(&base.join("元.md"), Some(&base.join("先.md")), || {
            assert!(
                super::moves_unapplied(),
                "動かしている途中なのに、移動が無いとした"
            );
            Ok::<_, ()>(5)
        });
        assert_eq!(r.map(|(_, v)| v), Ok(5));
        assert_eq!(
            super::resolve(&base.join("元.md"), since),
            Some(base.join("先.md"))
        );
        let failed = super::moving(&base.join("失敗.md"), None, || Err::<(), _>("動かせない"));
        assert_eq!(failed, Err("動かせない"));
        assert_eq!(
            super::resolve(&base.join("失敗.md"), since),
            Some(base.join("失敗.md")),
            "動かせなかったのに、移動として覚えた"
        );
    }

    #[test]
    fn 仕事が_panic_しても_スレッドは続き_受け口は取り消しになり_待ちは終わる() {
        let first = super::write(|| -> u32 { panic!("わざと") });
        let second = super::write(|| 7u32);
        assert!(
            futures::executor::block_on(first).is_err(),
            "panic した仕事の受け口が取り消しにならない"
        );
        assert_eq!(
            futures::executor::block_on(second),
            Ok(7),
            "panic の後の仕事が行われない"
        );
        let started = std::time::Instant::now();
        super::wait_idle();
        assert!(
            started.elapsed() < std::time::Duration::from_secs(2),
            "頼んだ数が減らず、待ちが終わらない"
        );
    }
}
