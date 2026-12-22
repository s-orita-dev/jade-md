//! Box Drive のファイル・フォルダの、Box.com（Web）の URL を引く（Electron 版の main/box.js。GPUI に依存しない部分）。
//! - Box の場所: Box Drive が `data\shell\sync_root_folder.txt` に書いている同期フォルダ（例: `C:\Users\名前\Box`）
//! - Box 上の ID: Box Drive の `data\sync.db` にある対応表で引く
//!   `local_item`（ローカルのフォルダ・ファイルの木。ルートは local_id 0）
//!   → `item_mapping_between_fs`（local_id → box_id。box_item_type 0: ファイル / 1: フォルダ）
//! - sync.db は Box Drive が開いたまま固定しているので、直接は読めない。`%APPDATA%\jade-gpui\cache\box` へ
//!   （書きかけの sync.db-wal と一緒に）コピーしてから読む。元が変わっていなければ、前にコピーしたものを使う
//! - いずれも Box Drive の内部の形式なので、Box Drive の更新で変わったら、見つからない旨を知らせるだけにする

use crate::i18n::{tf, tr};
use std::path::{Component, Path, PathBuf};
use std::sync::{Condvar, Mutex};
use std::time::{Instant, SystemTime};

const WEB: &str = "https://app.box.com";
const DB_FILES: [&str; 2] = ["sync.db", "sync.db-wal"];

/// Box Drive のデータの場所（テストでは環境変数 JADE_TEST_BOX_DATA の偽のデータを使う）
pub fn data_dir() -> Option<PathBuf> {
    if let Some(d) = std::env::var_os("JADE_TEST_BOX_DATA") {
        return Some(PathBuf::from(d));
    }
    std::env::var_os("LOCALAPPDATA").map(|d| Path::new(&d).join("Box").join("Box").join("data"))
}

/// コピーした sync.db の置き場所
fn cache_dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|d| Path::new(&d).join("jade-gpui").join("cache").join("box"))
}

/// ファイルが変わったかを見る印（更新時刻と大きさ。無ければ None）
type Stamp = Option<(SystemTime, u64)>;
fn stamp(p: &Path) -> Stamp {
    let m = std::fs::metadata(p).ok()?;
    Some((m.modified().ok()?, m.len()))
}

/// 前に読んだ同期フォルダ（読んだファイル・その印・中身）
type RootCache = Option<(PathBuf, Stamp, Option<PathBuf>)>;

/// Box の同期フォルダ（Box Drive が無ければ None）。ファイルが変わっていなければ、前に読んだ値を使う
pub fn box_root(data: &Path) -> Option<PathBuf> {
    static CACHE: Mutex<RootCache> = Mutex::new(None);
    let file = data.join("shell").join("sync_root_folder.txt");
    // E2E のときだけ、遅いディスクを見せかける（box-stall.test.mjs。R175）
    jade_core::slow_io::pause();
    let st = stamp(&file)?; // Box Drive が入っていない
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((f, s, root)) = cache.as_ref()
        && *f == file
        && *s == Some(st)
    {
        return root.clone();
    }
    let text = std::fs::read_to_string(&file).ok()?;
    let text = text.trim_start_matches('\u{feff}').trim();
    let root = (!text.is_empty()).then(|| PathBuf::from(text));
    *cache = Some((file, Some(st), root.clone()));
    root
}

/// パスの区切りごとの名前
fn parts(p: &Path) -> Vec<String> {
    p.components()
        .filter(|c| !matches!(c, Component::CurDir))
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect()
}

/// `full` の、Box の同期フォルダ `root` からの相対の名前の並び（外なら None。大文字・小文字は区別しない）
pub fn rel_to_box(root: &Path, full: &Path) -> Option<Vec<String>> {
    let (r, f) = (parts(root), parts(full));
    if f.len() < r.len() || f.iter().any(|s| s == "..") {
        return None;
    }
    let same = r
        .iter()
        .zip(&f)
        .all(|(a, b)| a.to_lowercase() == b.to_lowercase());
    same.then(|| f[r.len()..].to_vec())
}

/// 裏で読んで覚えた Box の同期フォルダ（読んだ時刻・中身。まだ読んでいなければ None）
static KNOWN: Mutex<Option<(Instant, Option<PathBuf>)>> = Mutex::new(None);
/// 読み直しを頼まれているか（裏のスレッドが待つ）
static WANTED: (Mutex<bool>, Condvar) = (Mutex::new(false), Condvar::new());
/// 覚えた値をこれより古くしない（右クリックのメニュー・パレットを開くたびに、これより古ければ裏で読み直す）
const FRESH_MS: u128 = 1000;

/// Box の同期フォルダを、裏のスレッドで読み直して覚える（起動・窓に戻ったとき・覚えた値が古いとき）。
/// 画面のスレッドでは読まない: 場所のファイルの更新時刻を見るだけでも、ディスクが混んでいる（保存を裏で書いている）と
/// 50〜360ms 待ち、右クリックのメニュー・パレットが遅れて出た（R175）。読んでいる間に頼まれた分は、1 回の読み直しにまとめる
pub fn refresh() {
    static WORKER: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let started = *WORKER.get_or_init(|| {
        std::thread::Builder::new()
            .name("jade-box-root".into())
            .spawn(|| {
                loop {
                    {
                        let mut w = WANTED.0.lock().unwrap_or_else(|e| e.into_inner());
                        while !*w {
                            w = WANTED.1.wait(w).unwrap_or_else(|e| e.into_inner());
                        }
                        *w = false;
                    }
                    let root = data_dir().and_then(|d| box_root(&d));
                    *KNOWN.lock().unwrap_or_else(|e| e.into_inner()) = Some((Instant::now(), root));
                }
            })
            .map_err(|e| {
                eprintln!(
                    "Box Drive の場所を読むスレッドを作れません（Box の項目は出しません）: {e}"
                )
            })
            .is_ok()
    });
    if started {
        *WANTED.0.lock().unwrap_or_else(|e| e.into_inner()) = true;
        WANTED.1.notify_one();
    }
}

/// Box Drive のフォルダの中か（右クリックのメニュー・パレットに Box の項目を出すか）。裏で読んで覚えた値で決め、ディスクには
/// 触らない。覚えた値が古ければ裏で読み直す（Box Drive を後から入れた・同期フォルダを変えた・外したときは、次に開いたときから合う）
pub fn is_in_box(full: &Path) -> bool {
    let known = KNOWN.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if known
        .as_ref()
        .is_none_or(|(at, _)| at.elapsed().as_millis() > FRESH_MS)
    {
        refresh();
    }
    known
        .and_then(|(_, root)| root)
        .is_some_and(|root| rel_to_box(&root, full).is_some())
}

/// 前にコピーしたもの（置き場所・元の印）
static COPIED: Mutex<Option<(PathBuf, Vec<Stamp>)>> = Mutex::new(None);

/// sync.db（と sync.db-wal）を `dest` へコピーする。元が変わっていなければコピーしない。
/// 裏で 2 つ同時に動いても、後のものは前のコピーを待つ。戻り値: コピーした sync.db
fn copy_db(src: &Path, dest: &Path) -> Result<PathBuf, String> {
    let mut copied = COPIED.lock().unwrap_or_else(|e| e.into_inner());
    let stamps: Vec<Stamp> = DB_FILES.iter().map(|f| stamp(&src.join(f))).collect();
    if stamps[0].is_none() {
        return Err(tr("Box Drive の情報（sync.db）が見つかりません").into());
    }
    let db = dest.join(DB_FILES[0]);
    if copied.as_ref() == Some(&(dest.to_path_buf(), stamps.clone())) && db.is_file() {
        return Ok(db);
    }
    *copied = None;
    // コピーし直す前に、前のものを消す（古い -wal・-shm が残ると、読み違える）
    let _ = std::fs::remove_dir_all(dest);
    std::fs::create_dir_all(dest).map_err(|e| e.to_string())?;
    for (f, s) in DB_FILES.iter().zip(&stamps) {
        if s.is_some() {
            std::fs::copy(src.join(f), dest.join(f)).map_err(|e| e.to_string())?;
        }
    }
    *copied = Some((dest.to_path_buf(), stamps));
    Ok(db)
}

/// ルートからたどって、相対の名前の並びのフォルダ・ファイルの Box 上の ID と種類（"file" / "folder"）を引く
pub fn lookup(db: &Path, rel: &[String]) -> rusqlite::Result<Option<(String, &'static str)>> {
    use rusqlite::{OptionalExtension, types::Value};
    let conn = rusqlite::Connection::open(db)?;
    // 名前は大文字・小文字を区別しない（列の定義が COLLATE NOCASE。Windows のファイル名と同じ）
    let mut child =
        conn.prepare("select local_id from local_item where parent_item_id = ?1 and name = ?2")?;
    let mut id: i64 = 0; // ルート（Box の同期フォルダ）
    for name in rel {
        match child
            .query_row(rusqlite::params![id, name], |r| r.get(0))
            .optional()?
        {
            Some(next) => id = next,
            None => return Ok(None),
        }
    }
    let hit: Option<(Value, i64)> = conn
        .query_row(
            "select box_id, box_item_type from item_mapping_between_fs where local_id = ?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let Some((box_id, kind)) = hit else {
        return Ok(None);
    };
    let kind = match kind {
        0 => "file",
        1 => "folder",
        _ => return Ok(None),
    };
    let box_id = match box_id {
        Value::Integer(n) => n.to_string(),
        Value::Text(s) => s,
        _ => return Ok(None),
    };
    Ok(Some((box_id, kind)))
}

/// フォルダ・ファイル（実際のパス）の Box.com の URL。見つからなければ、理由を書いたエラーにする
pub fn box_url(full: &Path) -> Result<String, String> {
    let data = data_dir().ok_or(tr("Box Drive が見つかりません"))?;
    let rel = box_root(&data)
        .and_then(|root| rel_to_box(&root, full))
        .ok_or(tr("Box Drive のフォルダの外にあります"))?;
    let cache = cache_dir().ok_or(tr("キャッシュの場所が分かりません"))?;
    let hit = copy_db(&data, &cache)
        .and_then(|db| lookup(&db, &rel).map_err(|e| e.to_string()))
        .map_err(|e| {
            // コピーが途中の内容だったかもしれないので、次は取り直す
            *COPIED.lock().unwrap_or_else(|e| e.into_inner()) = None;
            tf!("Box Drive の情報を読めませんでした（{e}）", e = e)
        })?;
    let (id, kind) = hit.ok_or(
        tr("Box 上の場所が見つかりません。作ったばかりで、まだ Box に上がっていない可能性があります（少し待ってから試してください）"),
    )?;
    // ルートは「すべてのファイル」の画面（ID は 0）
    Ok(format!("{WEB}/{kind}/{id}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relative_to_box() {
        let root = Path::new(r"C:\Users\a\Box");
        assert_eq!(
            rel_to_box(root, Path::new(r"c:\users\A\box\メモ\x.md")),
            Some(vec!["メモ".into(), "x.md".into()])
        );
        assert_eq!(rel_to_box(root, root), Some(vec![]));
        assert_eq!(rel_to_box(root, Path::new(r"C:\Users\a\Box2\x")), None);
        assert_eq!(rel_to_box(root, Path::new(r"C:\Users\a")), None);
        // 名前が .. で始まるだけのものは中
        assert_eq!(
            rel_to_box(root, Path::new(r"C:\Users\a\Box\..old")),
            Some(vec!["..old".into()])
        );
    }

    #[test]
    fn looks_up_box_ids() {
        let d = std::env::temp_dir().join(format!("jade-gpui-box-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (data, cache) = (d.join("data"), d.join("cache"));
        std::fs::create_dir_all(data.join("shell")).unwrap();
        std::fs::write(
            data.join("shell").join("sync_root_folder.txt"),
            "\u{feff}C:\\Users\\a\\Box\r\n",
        )
        .unwrap();
        assert_eq!(box_root(&data), Some(PathBuf::from(r"C:\Users\a\Box")));
        {
            let c = rusqlite::Connection::open(data.join("sync.db")).unwrap();
            c.execute_batch(
                "create table local_item (local_id integer, parent_item_id integer, name text collate nocase);
                 create table item_mapping_between_fs (local_id integer, box_id integer, box_item_type integer);
                 insert into local_item values (1, 0, 'メモ'), (2, 1, 'X.md');
                 insert into item_mapping_between_fs values (0, 0, 1), (1, 111, 1), (2, 222, 0);",
            )
            .unwrap();
        }
        let db = copy_db(&data, &cache).unwrap();
        let rel = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(
            lookup(&db, &rel(&["メモ"])).unwrap(),
            Some(("111".into(), "folder"))
        );
        // 大文字・小文字は区別しない
        assert_eq!(
            lookup(&db, &rel(&["メモ", "x.md"])).unwrap(),
            Some(("222".into(), "file"))
        );
        assert_eq!(
            lookup(&db, &rel(&[])).unwrap(),
            Some(("0".into(), "folder"))
        );
        assert_eq!(lookup(&db, &rel(&["無い"])).unwrap(), None);
        // 2 回目は元が変わっていないので、コピーし直さない
        assert_eq!(copy_db(&data, &cache).unwrap(), db);
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// 実際の Box Drive で引けるか（環境変数 JADE_BOX_CHECK に Box Drive の中のパスを書いたときだけ）
    #[test]
    fn real_box_drive() {
        let Ok(p) = std::env::var("JADE_BOX_CHECK") else {
            return;
        };
        let url = box_url(Path::new(&p)).unwrap();
        println!("{url}");
        assert!(url.starts_with("https://app.box.com/"));
    }
}
