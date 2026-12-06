//! 読み込みのキャッシュをファイルに残す（Electron 版の main/memocache.js）。
//! 前回読んだメモ（本文・frontmatter）を、ファイルの更新日時・大きさと一緒に保存しておき、
//! 次の起動では、更新日時・大きさが前回と同じファイルを読まずに済ませる（大きいフォルダの起動を速くする）。
//! - 置き場所: `%APPDATA%\jade-gpui\cache\<フォルダの場所から作った名前>.json`（Electron 版のキャッシュとは分ける）。
//!   メモのフォルダには何も置かない
//! - ルート名（仮想パスの先頭）は開き直すと変わることがあるので、ルートからの相対パスで保存し、読むときに付け直す
//! - 形式が古い・壊れている・別のフォルダのもの、のどれかなら使わない（全件を読み直すだけで、困ることはない）

use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use jade_core::{Frontmatter, Memo, ScanCache, Stamp};
use serde_json::{Value, json};

use crate::roots::Root;

/// 保存する形式を変えたら上げる（古い形式のキャッシュは使わない）
const VERSION: u64 = 1;

fn cache_dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|d| Path::new(&d).join("jade-gpui").join("cache"))
}

/// フォルダの場所を小文字にした SHA-1 の先頭 20 文字（Electron 版と同じ作り方）
fn file_name(dir: &Path) -> String {
    let full = std::path::absolute(dir).unwrap_or_else(|_| dir.to_path_buf());
    let key = full.to_string_lossy().to_lowercase();
    let hex = sha1_smol::Sha1::from(key.as_bytes()).digest().to_string();
    format!("{}.json", &hex[..20])
}

fn same_dir(a: &str, b: &Path) -> bool {
    let b = std::path::absolute(b).unwrap_or_else(|_| b.to_path_buf());
    a.to_lowercase() == b.to_string_lossy().to_lowercase()
}

/// 保存する中身（項目名を省いた配列にする。2 万件で数十 MB になるため）
pub fn serialize(root: &Root, cache: &ScanCache) -> String {
    let skip = root.name.len() + 1;
    let full = std::path::absolute(&root.dir).unwrap_or_else(|_| root.dir.clone());
    let rows: Vec<Value> = cache
        .entries()
        .filter(|(file, _, _)| file.len() > skip)
        .map(|(file, stamp, m)| {
            let fields: Vec<Value> = m.meta.fields().iter().map(|(k, v)| json!([k, v])).collect();
            json!([
                &file[skip..],
                stamp.updated_ms,
                stamp.size,
                m.title,
                m.body,
                m.meta.raw,
                fields,
                m.updated_ms,
                m.broken
            ])
        })
        .collect();
    // メモ以外のファイル（画像など）は、ルートからの相対パスと更新日時だけ。形式は変えずに足した項目なので、
    // これの無い前のキャッシュも読める（ファイルが 2 段目まで出ないだけ）
    let files: Vec<Value> = cache
        .files()
        .iter()
        .filter(|f| f.file.len() > skip)
        .map(|f| json!([&f.file[skip..], f.updated_ms]))
        .collect();
    json!({ "version": VERSION, "dir": full.to_string_lossy(), "entries": rows, "files": files })
        .to_string()
}

/// 保存した中身を読む（形式が違う・別のフォルダなら空）
pub fn deserialize(root: &Root, text: &str) -> ScanCache {
    let Ok(v) = serde_json::from_str::<Value>(text) else {
        return ScanCache::default();
    };
    if v["version"].as_u64() != Some(VERSION)
        || !v["dir"].as_str().is_some_and(|d| same_dir(d, &root.dir))
    {
        return ScanCache::default();
    }
    let rows = v["entries"].as_array().cloned().unwrap_or_default();
    let files = v["files"]
        .as_array()
        .map(|rows| {
            rows.iter()
                .filter_map(|r| {
                    let file = format!("{}/{}", root.name, r[0].as_str()?);
                    let (folder, name) = file.rsplit_once('/')?;
                    Some(jade_core::FileEntry {
                        folder: folder.to_owned(),
                        name: name.to_owned(),
                        updated_ms: r[1].as_f64()?,
                        file: file.clone(),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    ScanCache::from_entries(rows.iter().filter_map(|r| {
        let rel = r[0].as_str()?;
        let file = format!("{}/{rel}", root.name);
        let (folder, name) = file.rsplit_once('/')?;
        let fields = r[6]
            .as_array()?
            .iter()
            .filter_map(|kv| Some((kv[0].as_str()?.to_owned(), kv[1].as_str()?.to_owned())));
        let memo = Memo {
            folder: folder.to_owned(),
            title: r[3].as_str().unwrap_or(name).to_owned(),
            body: r[4].as_str()?.to_owned(),
            meta: Frontmatter::from_parts(r[5].as_str().map(str::to_owned), fields),
            updated_ms: r[7].as_f64()?,
            broken: r[8].as_bool().unwrap_or(false),
            file: file.clone(),
        };
        let stamp = Stamp {
            updated_ms: r[1].as_f64()?,
            size: r[2].as_u64()?,
        };
        Some((stamp, memo))
    }))
    .with_files(files)
}

/// 前回の起動のキャッシュを読む（無ければ空）
pub fn load(root: &Root) -> ScanCache {
    match cache_dir() {
        Some(dir) => load_in(&dir, root),
        None => ScanCache::default(),
    }
}

/// `dir` に置いたキャッシュを読む（load の本体。単体テストは一時フォルダで呼ぶ）
fn load_in(dir: &Path, root: &Root) -> ScanCache {
    remove_stale_tmp(dir, root);
    match std::fs::read_to_string(dir.join(file_name(&root.dir))) {
        Ok(text) => deserialize(root, &text),
        Err(_) => ScanCache::default(), // 無い（初めて開いたフォルダ）
    }
}

/// キャッシュを書く（一時ファイルに書いてから置き換える。書けなくても、次の起動で全件を読むだけ）
pub fn save(root: &Root, cache: &ScanCache) {
    if let Some(dir) = cache_dir() {
        save_in(&dir, root, cache);
    }
}

/// `dir` にキャッシュを書く（save の本体。単体テストは一時フォルダで呼ぶ）
fn save_in(dir: &Path, root: &Root, cache: &ScanCache) {
    write_cache(&dir.join(file_name(&root.dir)), || serialize(root, cache));
}

/// 控えを書いている間に持つ鍵。予約の書き込み（裏のスレッド）と、終わるときの書き出し（flush_cache_save。画面のスレッド）が
/// 重なると、同じ一時ファイル（名前はプロセスの id で決まる）に 2 か所が同時に書いて中身が混ざるので、1 つずつ書く。
/// 中身を作る所（serialize）も鍵の中に入れる: 先に作った古い中身が、後から作った新しい中身の後に書かれないように
static WRITING: Mutex<()> = Mutex::new(());

/// 控えの `path` に、`text` の作る中身を書く（一時ファイルに書いてから置き換える）
fn write_cache(path: &Path, text: impl FnOnce() -> String) {
    let _writing = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    let r = path
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|_| std::fs::write(&tmp, text()))
        .and_then(|_| std::fs::rename(&tmp, path));
    if let Err(e) = r {
        eprintln!(
            "読み込みのキャッシュを書けませんでした: {} ({e})",
            path.display()
        );
        let _ = std::fs::remove_file(&tmp);
    }
}

/// 裏で書いている控えがあれば、書き終わるまで待つ（終わる直前に呼ぶ。途中で終わると、その回の控えが書かれず、一時ファイルが残る）
pub fn wait_for_writes() {
    drop(WRITING.lock().unwrap_or_else(PoisonError::into_inner));
}

/// 前のプロセスが書いている途中で終わって残した、`root` の控えの一時ファイル（<名前>.<プロセスの id>.tmp）を消す。
/// 今のプロセスのものは、書いている途中かもしれないので消さない
fn remove_stale_tmp(dir: &Path, root: &Root) {
    let name = file_name(&root.dir);
    let stem = name.trim_end_matches(".json");
    let mine = format!("{}.tmp", std::process::id());
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let file = entry.file_name();
        let Some(file) = file.to_str() else {
            continue;
        };
        let stale = file
            .strip_prefix(stem)
            .and_then(|rest| rest.strip_prefix('.'))
            .is_some_and(|rest| rest.ends_with(".tmp") && rest != mine);
        if stale && let Err(e) = std::fs::remove_file(entry.path()) {
            eprintln!("読み込みのキャッシュの一時ファイルを消せませんでした: {file} ({e})");
        }
    }
}

/// サイドバーから外したフォルダのキャッシュを消す（開き直したら全件を読む）
pub fn remove(root: &Root) {
    if let Some(dir) = cache_dir() {
        let _ = std::fs::remove_file(dir.join(file_name(&root.dir)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("jade-gpui-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// このアプリが書いたファイル（mark_stale した覚え）も控えに残り、次の起動の 1 段目に出て、2 段目では読み直す（R86。
    /// 書いた直後に控えを書いて終わると、そのメモが 1 段目に無く、タブが開き直されなかった）
    #[test]
    fn stale_entry_stays_for_the_first_stage_and_is_reread() {
        let dir = temp("cache-forget");
        std::fs::write(dir.join("a.md"), "本文\n").unwrap();
        let root = Root {
            name: "V".into(),
            dir: dir.clone(),
        };
        let ignore = jade_core::IgnoreMatcher::default();
        let (_, mut cache) = jade_core::scan_root_cached(&dir, "V", &ignore, &ScanCache::default());
        cache.mark_stale("V/a.md");
        let back = deserialize(&root, &serialize(&root, &cache));
        assert!(
            back.entries().any(|(f, _, _)| f == "V/a.md"),
            "書いたメモが控えから抜けた（次の起動の 1 段目に出ず、タブが開き直されない）"
        );
        let (again, _) = jade_core::scan_root_cached(&dir, "V", &ignore, &back);
        assert_eq!(
            again.reread, 1,
            "書いたメモを、次の起動の 2 段目で読み直していない"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn round_trip_with_new_root_name() {
        let dir = temp("cache-rt");
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(
            dir.join("a.md"),
            "---\ntags: [x]\nstatus: done\n---\n本文 #y\n",
        )
        .unwrap();
        std::fs::write(dir.join("sub").join("b.md"), "b").unwrap();
        let root = Root {
            name: "V".into(),
            dir: dir.clone(),
        };
        let (first, cache) = jade_core::scan_root_cached(
            &dir,
            "V",
            &jade_core::IgnoreMatcher::default(),
            &ScanCache::default(),
        );
        assert_eq!(first.reread, 2);
        let text = serialize(&root, &cache);

        // 名前を変えて開き直しても使える（相対パスで保存している）
        let renamed = Root {
            name: "W".into(),
            dir: dir.clone(),
        };
        let back = deserialize(&renamed, &text);
        assert_eq!(back.len(), 2);
        let (again, _) =
            jade_core::scan_root_cached(&dir, "W", &jade_core::IgnoreMatcher::default(), &back);
        assert_eq!(again.reread, 0, "変わっていないファイルは読まない");
        let a = again.memos.iter().find(|m| m.file == "W/a.md").unwrap();
        assert_eq!(a.meta.get("status"), Some("done"));
        assert_eq!(a.meta.raw.as_deref(), Some("tags: [x]\nstatus: done"));
        assert_eq!(a.body, "本文 #y\n");
        assert!(
            again
                .memos
                .iter()
                .any(|m| m.file == "W/sub/b.md" && m.folder == "W/sub")
        );

        // 別のフォルダ・古い形式のものは使わない
        let other = Root {
            name: "V".into(),
            dir: dir.join("sub"),
        };
        assert!(deserialize(&other, &text).is_empty());
        assert!(deserialize(&root, r#"{"version":0,"dir":"x","entries":[]}"#).is_empty());
        assert!(deserialize(&root, "壊れた").is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// メモ以外のファイルも残す（起動の 1 段目で、前回の画像のタブを開き直すため）。前の形のキャッシュ（files の無いもの）も読める
    #[test]
    fn keeps_non_memo_files() {
        let dir = temp("cache-files");
        std::fs::create_dir_all(dir.join("図")).unwrap();
        std::fs::write(dir.join("a.md"), "a").unwrap();
        std::fs::write(dir.join("図").join("flow.svg"), "<svg/>").unwrap();
        let root = Root {
            name: "V".into(),
            dir: dir.clone(),
        };
        let (_, cache) = jade_core::scan_root_progress(
            &dir,
            "V",
            &jade_core::IgnoreMatcher::default(),
            &ScanCache::default(),
            &jade_core::parse_exts("svg"),
            &std::sync::atomic::AtomicUsize::new(0),
        );
        let text = serialize(&root, &cache);
        let renamed = Root {
            name: "W".into(),
            dir: dir.clone(),
        };
        let back = deserialize(&renamed, &text);
        let files: Vec<(&str, &str, &str)> = back
            .files()
            .iter()
            .map(|f| (f.file.as_str(), f.folder.as_str(), f.name.as_str()))
            .collect();
        assert_eq!(files, [("W/図/flow.svg", "W/図", "flow.svg")]);
        assert_eq!(back.files()[0].updated_ms, cache.files()[0].updated_ms);

        let mut old: Value = serde_json::from_str(&text).unwrap();
        old.as_object_mut().unwrap().remove("files");
        let old = old.to_string();
        let back = deserialize(&root, &old);
        assert_eq!(back.len(), 1);
        assert!(back.files().is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// 2 か所が同時に書いても、控えは書いたどちらかのまま（混ざらない）で、一時ファイルも残らない。
    /// 予約の書き込み（裏のスレッド）の途中で、終わるときの書き出し（flush_cache_save。画面のスレッド）が同じ控えを書くことがある。
    /// 中身を作る時間（serialize）のばらつきで重なりが外れないよう、作った後の中身を渡して、書く所を重ねる
    #[test]
    fn concurrent_saves_do_not_mix() {
        let dir = temp("cache-race");
        let path = dir.join("0123456789abcdef0123.json");
        // 長さの違う 2 つ（同じ長さだと、混ざっても見分けられない）
        let texts = ["a".repeat(3_000_000), "b".repeat(2_900_000)];
        for round in 0..200 {
            let start = std::sync::Barrier::new(2);
            std::thread::scope(|s| {
                for text in &texts {
                    let (start, path) = (&start, &path);
                    s.spawn(move || {
                        start.wait();
                        write_cache(path, || text.clone());
                    });
                }
            });
            let got = std::fs::read_to_string(&path).unwrap_or_default();
            assert!(
                texts.contains(&got),
                "{round} 回目: 控えが、書いたどちらとも違う（{} バイト）",
                got.len()
            );
            let left: Vec<_> = std::fs::read_dir(&dir)
                .unwrap()
                .filter_map(|e| e.ok())
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|n| n.ends_with(".tmp"))
                .collect();
            assert!(
                left.is_empty(),
                "{round} 回目: 一時ファイルが残った: {left:?}"
            );
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// 性質（docs/parity-random.md）: ファイルを無作為に足す・書き換える・消すのを繰り返し、そのたびに、
    /// 控え（保存して読み戻したもの）を使って読んだ一覧が、控えなしで全部読んだ一覧と同じになる
    #[test]
    fn 控えを使って読んだ一覧は_いつも全部読み直した一覧と同じ() {
        use std::time::{Duration, SystemTime};
        const NAMES: &[&str] = &["a.md", "b.md", "箱/c.md", "箱/奥/d.md", "e.MD", "f.txt"];
        const BODIES: &[&str] = &[
            "本文\n",
            "---\nstatus: done\ntags: [x, y]\n---\n本文 #t\n",
            "---\ntags:\n  - 一\n  - 二\n---\n",
            "",
            "\u{feff}BOM つき\r\n2 行目\r\n",
            "# 見出し\n[[a]]\n",
        ];
        let project = |r: &jade_core::ScanResult| {
            let mut v: Vec<String> = r
                .memos
                .iter()
                .map(|m| {
                    format!(
                        "{}|{}|{}|{}|{:?}|{:?}|{}",
                        m.file,
                        m.folder,
                        m.title,
                        m.body,
                        m.meta.raw,
                        m.meta.fields(),
                        m.broken
                    )
                })
                .collect();
            v.sort();
            v
        };
        let dir = temp("cache-random");
        let root = Root {
            name: "V".into(),
            dir: dir.clone(),
        };
        let ignore = jade_core::IgnoreMatcher::default();
        // ファイルの更新日時を、書くたびに 1 秒ずつ進める（同じ大きさ・同じミリ秒の書き換えは、控えでは見分けない決まり。Electron 版と同じ）
        let mut clock = SystemTime::now() - Duration::from_secs(100_000);
        jade_core::seeded::for_each_seed(0, 40, |r| {
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let mut cache_text = serialize(&root, &ScanCache::default());
            let mut log = Vec::new();
            for _ in 0..12 {
                let name = *r.pick(NAMES);
                let path = dir.join(name);
                if r.one_in(4) {
                    log.push(format!("消す {name}"));
                    let _ = std::fs::remove_file(&path);
                } else {
                    let body = *r.pick(BODIES);
                    log.push(format!("書く {name} {body:?}"));
                    std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
                    std::fs::write(&path, body).map_err(|e| e.to_string())?;
                    clock += Duration::from_secs(1);
                    std::fs::File::options()
                        .write(true)
                        .open(&path)
                        .and_then(|f| f.set_modified(clock))
                        .map_err(|e| e.to_string())?;
                }
                let cached = deserialize(&root, &cache_text);
                let (with_cache, next) = jade_core::scan_root_cached(&dir, "V", &ignore, &cached);
                let fresh = jade_core::scan_root(&dir, "V", &ignore);
                if project(&with_cache) != project(&fresh) {
                    return Err(format!(
                        "控えを使った一覧が、全部読んだ一覧と違う\n控え: {:?}\n全部: {:?}\n{}",
                        project(&with_cache),
                        project(&fresh),
                        log.join("\n")
                    ));
                }
                cache_text = serialize(&root, &next);
            }
            Ok(())
        });
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// 書いている途中で終わった（落ちた）ときに残った一時ファイルは、次に読むときに片付ける。今のプロセスのものは消さない
    #[test]
    fn load_removes_stale_tmp() {
        let vault = temp("cache-stale-vault");
        let root = Root {
            name: "V".into(),
            dir: vault.clone(),
        };
        let dir = temp("cache-stale");
        let path = dir.join(file_name(&root.dir));
        let stale = path.with_extension("4294967295.tmp");
        std::fs::write(&stale, "途中").unwrap();
        // ほかのフォルダの控えの一時ファイルには触らない
        let other = dir.join("0123456789abcdef0123.4294967295.tmp");
        std::fs::write(&other, "途中").unwrap();
        let _ = load_in(&dir, &root);
        assert!(!stale.exists(), "前のプロセスの一時ファイルが残った");
        assert!(other.exists(), "ほかのフォルダの控えの一時ファイルを消した");
        std::fs::remove_dir_all(&vault).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
