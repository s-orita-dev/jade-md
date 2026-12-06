//! E2E のとき（環境変数 `JADE_E2E=1`）に、ユーザーの PC に出る操作を、ケースの一時フォルダへ向けるか、記録するだけにする口。
//! Electron 版の E2E の `KM_TEST_PICK_DIRS`・`KM_TEST_EXPORT_DIR`・`KM_TEST_OPEN_LOG` にあたる。ユーザーの PC に出る操作は、ここを通す。
//! E2E でなければ、どの関数も何もせずに `None`・`false` を返し、呼んだ側は今までどおり OS を使う。
//!
//! - ごみ箱（`delete::to_trash`）: `%APPDATA%\jade-gpui\e2e-trash` へ移す。同じ名前は「名前 (2).md」
//! - ファイル・フォルダを選ぶ画面・保存先を選ぶ画面（`file_pick`）: OS の画面を出さず、ケースが `core.pick` の命令で並べた答えを、
//!   画面を出すたびに先頭から 1 つ使う。答えが無ければ、開く画面はやめたことに、保存先の画面は `%APPDATA%\jade-gpui\e2e-export` に
//!   勧めた名前で保存したことにする。出した画面は順に覚え、状態の `picks` に出す。
//!   `JADE_E2E_SLOW_PICK`（ミリ秒）があれば、出力の保存先を選ぶ前に、その間だけ待つ（選んでいる間を延ばす。Electron 版の
//!   KM_TEST_SLOW_PICK）。待つのは呼んだ側（`slow_pick`）で、画面のスレッドを止めずに待つ
//! - 既定のアプリで開く: `JADE_E2E_SLOW_OPEN`（ミリ秒）があれば、開く前にその間だけ待つ（開いている間の印を見るため。`slow_open`）
//! - 既定のアプリ・ブラウザ・エクスプローラーで開く・印刷の画面を出す（印刷は kind が "print"、的は文書の題）: 開かずに、`%APPDATA%\jade-gpui\e2e-outside.log` に 1 行 1 つの JSON
//!   （`{"kind": "open", "target": "..."}`）で書く。ケースは `app.outside()` で読む
//!
//! E2E では APPDATA をケースごとの一時フォルダにする（tools/e2e/lib.mjs）ので、どれもユーザーのフォルダには書かない。

use std::collections::VecDeque;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

/// E2E の最中か
pub fn on() -> bool {
    crate::app::e2e::enabled()
}

/// E2E の置き場（`%APPDATA%\jade-gpui`。E2E ではケースの一時フォルダの中）
fn home() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|d| Path::new(&d).join("jade-gpui"))
}

// ---------- ごみ箱 ----------

/// ごみ箱へ移す代わりに、E2E のごみ箱へ移す。E2E でなければ None
/// E2E のときだけ: 環境変数 `var` が 1 なら、最初の 1 回だけ panic する（保存のスレッドの仕事が panic したときに、画面が
/// 「保存されたつもり」にならないことを確かめる。R162 の 3 の 2 人目のレビュー。JADE_E2E_PANIC_SAVE）
pub fn panic_once(var: &str) {
    static DONE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if on()
        && std::env::var_os(var).is_some_and(|v| v == "1")
        && !DONE.swap(true, std::sync::atomic::Ordering::SeqCst)
    {
        panic!("E2E: 保存の仕事でわざと panic した（{var}）");
    }
}

pub fn trash(path: &Path) -> Option<Result<(), String>> {
    if !on() {
        return None;
    }
    // 本物（trash::delete）と同じく、呼んだスレッドで COM を STA で初期化できなければ失敗する。trash 5 は、呼んだスレッドで
    //   CoInitializeEx(STA) を呼び、失敗すると panic する（trash の windows.rs 585 行。アプリが落ちる）。GPUI の裏のスレッドは
    //   MTA で初期化されていて（RPC_E_CHANGED_MODE）、そこで呼ぶと落ちた（2026-12-01、R116 の直しの途中で実機で見つけた）。
    //   名前を変えるだけの E2E のごみ箱は、それを隠すので、同じ条件をここで確かめる
    #[cfg(windows)]
    {
        use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
        // 本物と同じく、初期化できたらそのスレッドでは解かない（trash は thread_local で初期化を 1 回だけ行う）
        let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        if hr.is_err() {
            return Some(Err(format!(
                "このスレッドでは COM を STA で初期化できないので、本物のごみ箱（trash の delete）はここで panic します（{hr:?}）"
            )));
        }
    }
    // 環境変数 JADE_E2E_SLOW_TRASH_MS（ミリ秒。1 分まで）があれば、その分だけ待ってから移す。OS のごみ箱へ移す呼び出し
    //   （trash::delete。IFileOperation）は、そのプロセスで初めての 1 回が 100〜600ms、2 回目から約 20ms かかる（この PC の
    //   ローカルのディスクで測った値。共有フォルダではもっと長い）。E2E のごみ箱は名前を変えるだけで速いので、その時間を
    //   ここで見せかけ、画面のスレッドで待たないことを確かめる（tools/e2e/cases/delete-stall.test.mjs）
    if let Some(ms) = std::env::var("JADE_E2E_SLOW_TRASH_MS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
    {
        std::thread::sleep(std::time::Duration::from_millis(ms.min(60_000)));
    }
    // 環境変数 JADE_E2E_FAIL_TRASH が 1 なら、移さずに失敗する（移せなかったときに、閉じたタブが戻ることを確かめる。R116）
    if std::env::var_os("JADE_E2E_FAIL_TRASH").is_some_and(|v| v == "1") {
        return Some(Err("E2E の見せかけの失敗".into()));
    }
    Some((|| {
        let dir = home().ok_or("APPDATA がありません")?.join("e2e-trash");
        move_into(&dir, path).map(|_| ()).map_err(|e| e.to_string())
    })())
}

/// `path` を `dir` の中へ移す。同じ名前が既にあれば「名前 (2).md」のように番号を付ける。移した先を返す
fn move_into(dir: &Path, path: &Path) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let name = path
        .file_name()
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "名前の無いパス"))?;
    let mut to = dir.join(name);
    let stem = path
        .file_stem()
        .unwrap_or(name)
        .to_string_lossy()
        .into_owned();
    let ext = path
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()));
    let mut n = 2;
    while to.exists() {
        to = dir.join(format!("{stem} ({n}){}", ext.as_deref().unwrap_or("")));
        n += 1;
    }
    std::fs::rename(path, &to)?;
    Ok(to)
}

// ---------- ファイル・フォルダを選ぶ画面 ----------

/// 出した画面（何を選ばせようとしたか）
#[derive(Debug, Clone, PartialEq)]
pub enum Asked {
    /// 開く（ファイル・フォルダを選ぶ）
    Open {
        folders: bool,
        multiple: bool,
        filter: Option<String>,
        ok_label: Option<String>,
    },
    /// 保存先を選ぶ
    Save { dir: PathBuf, name: Option<String> },
}

/// 並べた答えと、出した画面
#[derive(Default)]
pub struct Book {
    /// 答え（None はやめた）
    answers: VecDeque<Option<Vec<PathBuf>>>,
    asked: Vec<Asked>,
}

impl Book {
    /// 答えを後ろに足す
    pub fn push(&mut self, answer: Option<Vec<PathBuf>>) {
        self.answers.push_back(answer);
    }

    /// 出した画面（出した順）
    pub fn asked(&self) -> &[Asked] {
        &self.asked
    }

    /// 画面を出したことにして、答えを返す。答えが並んでいなければ、開く画面はやめたことに、
    /// 保存先の画面は `export` のフォルダに勧めた名前で保存したことにする（Electron 版の KM_TEST_EXPORT_DIR と同じ）
    pub fn answer(&mut self, asked: Asked, export: Option<&Path>) -> Option<Vec<PathBuf>> {
        let fallback = match (&asked, export) {
            (Asked::Save { name, .. }, Some(dir)) => {
                Some(vec![dir.join(name.as_deref().unwrap_or("無題"))])
            }
            _ => None,
        };
        self.asked.push(asked);
        self.answers.pop_front().unwrap_or(fallback)
    }
}

static BOOK: Mutex<Book> = Mutex::new(Book {
    answers: VecDeque::new(),
    asked: Vec::new(),
});

/// このプロセスの答えの帳面（命令 `core.pick` が答えを足し、状態の `picks` が出した画面を読む）
pub fn book() -> MutexGuard<'static, Book> {
    BOOK.lock().unwrap_or_else(|e| e.into_inner())
}

/// ファイル・フォルダを選ぶ画面の代わり。E2E でなければ None
pub fn pick_open(opts: &crate::file_pick::Open) -> Option<Option<Vec<PathBuf>>> {
    if !on() {
        return None;
    }
    let asked = Asked::Open {
        folders: opts.folders,
        multiple: opts.multiple,
        filter: opts.filter.map(|(_, spec)| spec.to_owned()),
        ok_label: opts.ok_label.map(str::to_owned),
    };
    Some(book().answer(asked, None))
}

/// 保存先を選ぶ画面の代わり。E2E でなければ None
pub fn pick_save(dir: &Path, name: Option<&str>) -> Option<Result<Option<PathBuf>, String>> {
    if !on() {
        return None;
    }
    Some((|| {
        let export = home().ok_or("APPDATA がありません")?.join("e2e-export");
        std::fs::create_dir_all(&export).map_err(|e| e.to_string())?;
        let asked = Asked::Save {
            dir: dir.to_owned(),
            name: name.map(str::to_owned),
        };
        let picked = book().answer(asked, Some(&export));
        Ok(picked.and_then(|p| p.into_iter().next()))
    })())
}

/// 既定のアプリで開くのにかかる時間として待つ時間（E2E で `JADE_E2E_SLOW_OPEN` があるときだけ）。E2E は開かずに
/// 記録するだけなのですぐ終わり、開いている間の印（一覧の行のくるくる回る印）を見られないため
pub fn slow_open() -> Option<std::time::Duration> {
    if !on() {
        return None;
    }
    let ms = std::env::var("JADE_E2E_SLOW_OPEN")
        .ok()?
        .parse::<u64>()
        .ok()?;
    Some(std::time::Duration::from_millis(ms))
}

/// 保存先を選んでいる間として待つ時間（E2E で `JADE_E2E_SLOW_PICK` があるときだけ）
pub fn slow_pick() -> Option<std::time::Duration> {
    if !on() {
        return None;
    }
    let ms = std::env::var("JADE_E2E_SLOW_PICK")
        .ok()?
        .parse::<u64>()
        .ok()?;
    Some(std::time::Duration::from_millis(ms))
}

// ---------- 外で開く ----------

/// 既定のアプリ・ブラウザ・エクスプローラーで開く代わりに、記録する。E2E なら true（呼んだ側は開かない）
pub fn opened(kind: &str, target: &str) -> bool {
    if !on() {
        return false;
    }
    let line = serde_json::json!({ "kind": kind, "target": target }).to_string();
    let written = home()
        .map(|d| d.join("e2e-outside.log"))
        .ok_or_else(|| "APPDATA がありません".to_owned())
        .and_then(|file| {
            std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(file)
                .and_then(|mut f| writeln!(f, "{line}"))
                .map_err(|e| e.to_string())
        });
    // 書けなくても、開かないことは変わらない（ケースが記録を読めずに落ちる）
    if let Err(e) = written {
        eprintln!("E2E: 外で開く操作を記録できませんでした: {e}");
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "jade-gpui-e2e-outside-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn ごみ箱の中で同じ名前には番号を付ける() {
        let dir = temp_dir("move-into");
        let trash = dir.join("trash");
        for (i, text) in ["一つ目", "二つ目", "三つ目"].iter().enumerate() {
            let path = dir.join("vault").join("メモ.md");
            crate::delete::restore(&path, text.as_bytes()).unwrap();
            let to = move_into(&trash, &path).unwrap();
            let want = ["メモ.md", "メモ (2).md", "メモ (3).md"][i];
            assert_eq!(to, trash.join(want));
            assert!(!path.exists(), "元の場所に残っている");
            assert_eq!(std::fs::read(&to).unwrap(), text.as_bytes());
        }
        // フォルダは中身ごと移る
        let sub = dir.join("vault").join("フォルダ");
        crate::delete::restore(&sub.join("中.md"), b"x").unwrap();
        let to = move_into(&trash, &sub).unwrap();
        assert_eq!(std::fs::read(to.join("中.md")).unwrap(), b"x");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// 既定のアプリ・ブラウザ・エクスプローラーで開く所と、印刷の画面を出す所は、すぐ前で opened を通す
    /// （E2E のとき、ユーザーの画面に出さないため）
    #[test]
    fn 外で開く所は記録の口を通す() {
        const OPENERS: [&str; 4] = [
            "Command::new(\"explorer\")",
            ".open_url(",
            "ShellExecuteW(",
            ".show_print_ui()",
        ];
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut found = Vec::new();
        let mut stack = vec![src];
        while let Some(dir) = stack.pop() {
            for e in std::fs::read_dir(&dir).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    stack.push(p);
                } else if p.extension().is_some_and(|x| x == "rs")
                    // このファイル（口そのものと、このテストの OPENERS の文字）は数えない
                    && !p.ends_with("e2e_outside.rs")
                {
                    let text = std::fs::read_to_string(&p).unwrap();
                    let lines: Vec<&str> = text.lines().collect();
                    for (i, line) in lines.iter().enumerate() {
                        let code = line.split("//").next().unwrap_or("");
                        // アプリの open_url（中で口を通す）は数えない
                        if code.contains("fn open_url") || code.contains("self.open_url(") {
                            continue;
                        }
                        let guarded = lines[i.saturating_sub(15)..i]
                            .iter()
                            .any(|l| l.contains("e2e_outside::opened"));
                        if OPENERS.iter().any(|o| code.contains(o)) && !guarded {
                            found.push(format!("{}:{}", p.display(), i + 1));
                        }
                    }
                }
            }
        }
        assert!(
            found.is_empty(),
            "外で開く前に e2e_outside::opened を通す: {found:#?}"
        );
    }

    // E2E の答え: 並べた順に使い、出した画面を覚える。並んでいなければ、開くはやめた・保存は書き出しのフォルダへ
    #[test]
    fn e2e_answers_in_order_and_records_what_was_asked() {
        let mut book = Book::default();
        let open = Asked::Open {
            folders: true,
            multiple: false,
            filter: None,
            ok_label: Some("選ぶ".into()),
        };
        book.push(Some(vec![PathBuf::from("C:/x")]));
        book.push(None);
        assert_eq!(
            book.answer(open.clone(), None),
            Some(vec![PathBuf::from("C:/x")])
        );
        assert_eq!(book.answer(open.clone(), None), None, "None の答えはやめた");
        assert_eq!(
            book.answer(open.clone(), None),
            None,
            "答えが無ければやめた"
        );
        let save = Asked::Save {
            dir: PathBuf::from("C:/vault"),
            name: Some("メモ.html".into()),
        };
        let export = Path::new("C:/tmp/e2e-export");
        assert_eq!(
            book.answer(save.clone(), Some(export)),
            Some(vec![export.join("メモ.html")])
        );
        assert_eq!(book.asked(), &[open.clone(), open.clone(), open, save]);
    }
}
