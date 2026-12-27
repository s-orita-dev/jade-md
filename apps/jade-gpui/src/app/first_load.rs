//! 起動の 1 段目: 前の起動で残した読み込みのキャッシュ（scan_cache.rs）だけで一覧を作る。
//! フォルダをたどるのを待たずに一覧を出すため（Electron 版の main/vault.js 367〜387 行の loadCached）。
//! 最新の状態は、続けて行う 2 段目（いつもの読み直し）で差し替える

use super::*;

/// キャッシュの中身だけで作った読み込みの結果。どのルートにもキャッシュが無ければ None（初めて開くときは、
/// 空の一覧を出さずに「読み込み中…」のまま 2 段目を待つ）。`caches` はルートごとのキャッシュで、2 段目の
/// 読み直しにもそのまま渡す（結果の caches は空。1 段目の後にキャッシュを書き直さない）
pub(super) fn load_cached(caches: &[ScanCache]) -> Option<Loaded> {
    if caches.iter().all(ScanCache::is_empty) {
        return None;
    }
    let started = Instant::now();
    let memos: Vec<jade_core::Memo> = caches
        .iter()
        .flat_map(|c| c.entries().map(|(_, _, m)| m.clone()))
        .collect();
    let files = cached_files(
        caches.iter(),
        &jade_core::parse_exts(&crate::prefs::tree_exts()),
    );
    let dirs = dirs_of_memos(
        memos
            .iter()
            .map(|m| m.folder.as_str())
            .chain(files.iter().map(|f| f.folder.as_str())),
    );
    Some(Loaded {
        vault: Vault::new(memos),
        errors: Vec::new(),
        elapsed: started.elapsed(),
        started,
        caches: Vec::new(),
        reread: 0,
        dirs,
        // メモ以外のファイル（画像など）も前回の一覧から出す。前回の画像のタブを、この段で開き直せるように
        //   （Electron 版は、読み直している間のルートの画像のタブを、あるものとして残す。fileviewer/index.js 114 行）
        files,
        ext_counts: Default::default(),
        from_cache: true,
    })
}

/// キャッシュにある、メモ以外のファイルのうち、今の設定の「ツリーに出す拡張子」のもの（仮想パスの順）。
/// 前の起動の後で拡張子を外していれば出さない
pub(super) fn cached_files<'a>(
    caches: impl IntoIterator<Item = &'a ScanCache>,
    exts: &[String],
) -> Vec<jade_core::FileEntry> {
    let mut files: Vec<jade_core::FileEntry> = caches
        .into_iter()
        .flat_map(ScanCache::files)
        .filter(|f| {
            f.name
                .rsplit_once('.')
                .is_some_and(|(_, e)| exts.contains(&e.to_lowercase()))
        })
        .cloned()
        .collect();
    files.sort_by(|a, b| a.file.cmp(&b.file));
    files
}

/// 確かめのため、2 段目の読み直しを遅らせる時間（環境変数 JADE_TEST_SLOW_LOAD_MS。ミリ秒。1 分まで）
pub(super) fn test_slow_ms() -> Option<Duration> {
    let ms: u64 = std::env::var("JADE_TEST_SLOW_LOAD_MS").ok()?.parse().ok()?;
    Some(Duration::from_millis(ms.min(60_000)))
}

/// E2E のときだけ、起動の後の読み直しを遅らせる時間（環境変数 JADE_E2E_SLOW_RELOAD_MS。ミリ秒。1 分まで）。
/// 書いた後、一覧（Vault）がまだ古い間の操作（「元に戻す」など）を確かめるため
pub(super) fn e2e_slow_reload_ms() -> Option<Duration> {
    if !super::e2e::enabled() {
        return None;
    }
    let ms: u64 = std::env::var("JADE_E2E_SLOW_RELOAD_MS")
        .ok()?
        .parse()
        .ok()?;
    Some(Duration::from_millis(ms.min(60_000)))
}

/// E2E のときだけ、環境変数 JADE_E2E_NO_WATCH が 1 なら、フォルダの監視をしない（変更の知らせが来ない場所を作る。
/// Box Drive が後から足したファイルなど、監視に届かない変更を、手で読み直して拾う操作を確かめるため）
pub(super) fn e2e_no_watch() -> bool {
    super::e2e::enabled() && std::env::var("JADE_E2E_NO_WATCH").is_ok_and(|v| v == "1")
}

/// E2E のときだけ、起動の後の読み直しで、読み終えた結果を当てるのを遅らせる時間（環境変数 JADE_E2E_SLOW_APPLY_MS。ミリ秒。
/// 1 分まで）。読んだ後に行った操作より古い結果が当たるときを確かめるため（R103）
pub(super) fn e2e_slow_apply_ms() -> Option<Duration> {
    if !super::e2e::enabled() {
        return None;
    }
    let ms: u64 = std::env::var("JADE_E2E_SLOW_APPLY_MS").ok()?.parse().ok()?;
    Some(Duration::from_millis(ms.min(60_000)))
}

/// E2E のときだけ、フォルダの外のメモ（loose.rs）を読む前に待つ時間（環境変数 JADE_E2E_SLOW_LOOSE_MS。ミリ秒。1 分まで）
pub(super) fn e2e_slow_loose_ms() -> Option<Duration> {
    if !super::e2e::enabled() {
        return None;
    }
    let ms: u64 = std::env::var("JADE_E2E_SLOW_LOOSE_MS").ok()?.parse().ok()?;
    Some(Duration::from_millis(ms.min(60_000)))
}

/// E2E のときだけ、環境変数 JADE_E2E_LOOSE_OFF のファイルがある間は、フォルダの外のメモのある場所につながらないことにする
pub(super) fn e2e_loose_off() -> bool {
    super::e2e::enabled()
        && std::env::var_os("JADE_E2E_LOOSE_OFF").is_some_and(|p| std::path::Path::new(&p).exists())
}

/// メモのあるフォルダ（とその親）の仮想パス。ルート自身は含めない（scan_root の dirs と同じ形。
/// Electron 版の vault.js 390〜397 行の dirsOfMemos）
pub(super) fn dirs_of_memos<'a>(folders: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut set = std::collections::BTreeSet::new();
    for folder in folders {
        // 「ルート/a/b」なら「ルート/a」と「ルート/a/b」
        let mut ends = folder.match_indices('/').map(|(i, _)| i).skip(1);
        set.extend(ends.by_ref().map(|i| folder[..i].to_owned()));
        if folder.contains('/') {
            set.insert(folder.to_owned());
        }
    }
    set.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use jade_core::{Frontmatter, Memo, Stamp};

    fn memo(file: &str) -> Memo {
        let (folder, name) = file.rsplit_once('/').unwrap();
        Memo {
            file: file.to_owned(),
            folder: folder.to_owned(),
            title: name.trim_end_matches(".md").to_owned(),
            body: "#タグ".to_owned(),
            meta: Frontmatter::default(),
            updated_ms: 0.0,
            broken: false,
        }
    }

    fn cache(files: &[&str]) -> ScanCache {
        ScanCache::from_entries(files.iter().map(|f| {
            (
                Stamp {
                    updated_ms: 0.0,
                    size: 1,
                },
                memo(f),
            )
        }))
    }

    #[test]
    fn builds_list_from_cache_of_every_root() {
        let loaded = load_cached(&[
            cache(&["仕事/a.md", "仕事/会議/2026/b.md"]),
            ScanCache::default(), // キャッシュの無いルートは、2 段目で読む
            cache(&["私用/c.md"]),
        ])
        .expect("キャッシュのあるルートがある");
        let files: Vec<_> = loaded
            .vault
            .memos()
            .iter()
            .map(|m| m.file.as_str())
            .collect();
        assert_eq!(files, ["仕事/a.md", "仕事/会議/2026/b.md", "私用/c.md"]);
        assert_eq!(loaded.dirs, ["仕事/会議", "仕事/会議/2026"]);
        assert!(loaded.from_cache);
    }

    /// 1 段目の一覧で覚えたメモ（開いているメモ・右クリックのメニュー）は、2 段目で差し替えた後も同じメモを指す。
    /// 1 段目から 2 段目への差し替えも読み直しなので、番号はずれる（MemoRef で持つ。memo_ref.rs）
    #[test]
    fn memos_kept_from_the_first_stage_point_to_the_same_memo() {
        let first = load_cached(&[cache(&["V/a.md", "V/b.md", "V/c.md"])])
            .unwrap()
            .vault;
        let c = crate::memo_ref::MemoRef::of(&first, 2).unwrap();
        let b = crate::memo_ref::MemoRef::of(&first, 1).unwrap();
        // 2 段目: キャッシュの後に b が消え、a2 が足された
        let second = Vault::new(["V/a.md", "V/a2.md", "V/c.md"].map(memo).to_vec());
        assert_eq!(
            second.memos()[1].file,
            "V/a2.md",
            "番号のままだと別のメモを指す"
        );
        assert_eq!(
            c.resolve(&second).map(|i| second.memos()[i].file.as_str()),
            Some("V/c.md")
        );
        assert_eq!(b.resolve(&second), None);
    }

    #[test]
    fn stale_cache_is_replaced_by_the_scan() {
        // キャッシュを作った後に、外でメモを 1 つ消し、1 つ足し、1 つ名前を変えた
        let dir = std::env::temp_dir().join(format!("jade-first-load-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for f in ["a.md", "b.md", "c.md"] {
            std::fs::write(dir.join(f), "#タグ").unwrap();
        }
        let ignore = jade_core::IgnoreMatcher::default();
        let progress = std::sync::atomic::AtomicUsize::new(0);
        let scan = |cache: &ScanCache| {
            jade_core::scan_root_progress(&dir, "R", &ignore, cache, &[], &progress)
        };
        let (_, cache) = scan(&ScanCache::default());
        std::fs::remove_file(dir.join("a.md")).unwrap();
        std::fs::write(dir.join("d.md"), "新しい").unwrap();
        std::fs::rename(dir.join("b.md"), dir.join("b2.md")).unwrap();
        let files =
            |v: &Vault| -> Vec<String> { v.memos().iter().map(|m| m.file.clone()).collect() };

        // 1 段目: 前の一覧のまま（消したメモも出る。開いても、中身はキャッシュの文字）
        let first = load_cached(std::slice::from_ref(&cache)).unwrap();
        assert_eq!(files(&first.vault), ["R/a.md", "R/b.md", "R/c.md"]);
        assert!(first.vault.find("R/a.md").is_some());
        // 2 段目: 同じキャッシュで読み直すと、今のフォルダの中身になる（消したメモの番号は残らない）
        let (second, _) = scan(&cache);
        let second = Vault::new(second.memos);
        assert_eq!(files(&second), ["R/b2.md", "R/c.md", "R/d.md"]);
        assert!(second.find("R/a.md").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// メモ以外のファイル（画像など）も、キャッシュから出す。今の「ツリーに出す拡張子」に無いものは出さない
    #[test]
    fn cached_files_follow_the_current_extensions() {
        let file = |f: &str| {
            let (folder, name) = f.rsplit_once('/').unwrap();
            jade_core::FileEntry {
                file: f.to_owned(),
                folder: folder.to_owned(),
                name: name.to_owned(),
                updated_ms: 0.0,
            }
        };
        let a = cache(&["V/a.md"]).with_files(vec![file("V/図/flow.SVG"), file("V/表.xlsx")]);
        let b = ScanCache::default().with_files(vec![file("W/b.svg")]);
        let got = cached_files([&b, &a], &jade_core::parse_exts("svg"));
        let got: Vec<&str> = got.iter().map(|f| f.file.as_str()).collect();
        assert_eq!(got, ["V/図/flow.SVG", "W/b.svg"]);
        // メモが無く、ファイルだけのルートも、キャッシュがあるものとして 1 段目を出す
        assert!(!b.is_empty());
    }

    #[test]
    fn no_cache_waits_for_the_scan() {
        assert!(load_cached(&[ScanCache::default(), ScanCache::default()]).is_none());
        assert!(load_cached(&[]).is_none());
    }

    #[test]
    fn dirs_include_parents_but_not_roots() {
        assert_eq!(
            dirs_of_memos(["R", "R/a/b", "R/a", "S/x"]),
            ["R/a", "R/a/b", "S/x"]
        );
    }
}
