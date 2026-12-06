//! 実際のフォルダを作って、Vault の走査を確かめる

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use jade_core::{
    IgnoreMatcher, Query, ScanCache, Vault, parse_exts, scan_root, scan_root_cached,
    scan_root_progress,
};

/// テストごとの作業フォルダ（前回の残りは消してから作る）
fn workdir(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    match fs::remove_dir_all(&dir) {
        Ok(()) => {}
        Err(e) if e.kind() == ErrorKind::NotFound => {} // 初回は無い
        Err(e) => panic!("前回の作業フォルダを消せません: {e}"),
    }
    fs::create_dir_all(&dir).expect("作業フォルダを作れること");
    dir
}

fn write(dir: &Path, rel: &str, bytes: &[u8]) {
    let path = dir.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

#[test]
fn scans_memos_with_jade_rules() {
    let dir = workdir("scan_rules");
    write(&dir, "a.md", "---\ntags: [x]\n---\n本文 [[b]]".as_bytes());
    write(&dir, "sub/b.MD", "\u{feff}# B\r\n#tag\r\n".as_bytes());
    write(&dir, "sub/deep/c.md", b"c");
    write(&dir, "sub/images/skip.md", b"images folder");
    write(&dir, ".git/skip.md", b"dot folder");
    write(&dir, ".hidden.md", b"dot file");
    write(&dir, "node_modules/x/skip.md", b"ignored");
    write(&dir, "note.txt", b"not a memo");
    write(&dir, "sjis.md", &[b'a', 0x82, 0xA0]);
    // 5MB を超えるものは読まない
    write(&dir, "big.md", &vec![b'a'; 5 * 1024 * 1024 + 1]);

    let r = scan_root(&dir, "Vault", &IgnoreMatcher::default());
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    let files: Vec<_> = r.memos.iter().map(|m| m.file.as_str()).collect();
    assert_eq!(
        files,
        [
            "Vault/a.md",
            "Vault/sjis.md",
            "Vault/sub/b.MD",
            "Vault/sub/deep/c.md"
        ]
    );
    assert_eq!(r.dirs, ["Vault/sub", "Vault/sub/deep"]);

    let b = &r.memos[2];
    assert_eq!((b.folder.as_str(), b.title.as_str()), ("Vault/sub", "b"));
    assert_eq!(b.body, "# B\n#tag\n");
    assert!(r.memos[1].broken);
    assert!(r.memos[0].updated_ms > 0.0);

    let v = Vault::new(r.memos);
    let a = v.find("vault/A.md").unwrap();
    let b = v.find("Vault/sub/b.MD").unwrap();
    assert_eq!(v.backlinks(b).len(), 1);
    assert_eq!(v.backlinks(b)[0].source, a);
    assert_eq!(v.search(&Query::parse("tag:tag")), [b]);
}

#[test]
fn custom_ignore_and_missing_root() {
    let dir = workdir("scan_ignore");
    write(&dir, "keep.md", b"k");
    write(&dir, "Archive/old.md", b"o");
    write(&dir, "tmp1/t.md", b"t");
    let r = scan_root(&dir, "V", &IgnoreMatcher::from_text("archive\ntmp?"));
    assert_eq!(r.memos.len(), 1);

    let missing = scan_root(&dir.join("nothing"), "V", &IgnoreMatcher::default());
    assert!(missing.memos.is_empty());
    assert_eq!(missing.errors.len(), 1);
}

#[test]
fn rescan_reads_only_changed_files() {
    let dir = workdir("scan_cached");
    write(&dir, "a.md", b"a");
    write(&dir, "b.md", b"b");
    write(&dir, "c.md", b"c");
    let ignore = IgnoreMatcher::default();

    let (first, cache) = scan_root_cached(&dir, "V", &ignore, &ScanCache::default());
    assert_eq!((first.memos.len(), first.reread, cache.len()), (3, 3, 3));

    // 何も変えなければ、1 件も読まない
    let (same, cache) = scan_root_cached(&dir, "V", &ignore, &cache);
    assert_eq!((same.memos.len(), same.reread), (3, 0));
    assert_eq!(same.memos, first.memos);

    // 中身を変えた（大きさが変わる）・消した・増えたものだけが変わる
    write(&dir, "a.md", b"changed a");
    fs::remove_file(dir.join("b.md")).unwrap();
    write(&dir, "d.md", b"d");
    let (next, cache) = scan_root_cached(&dir, "V", &ignore, &cache);
    let files: Vec<_> = next.memos.iter().map(|m| m.file.as_str()).collect();
    assert_eq!(files, ["V/a.md", "V/c.md", "V/d.md"]);
    assert_eq!(next.reread, 2);
    assert_eq!(next.memos[0].body, "changed a");
    assert_eq!(cache.len(), 3);
}

/// Electron 版の vault.js の extCounts: ツリーに出していないファイルの拡張子を、小文字で数える。
/// メモ・ツリーに出すもの・images の中・「.」で始まるもの・拡張子の形でないもの（長すぎる・記号）は数えない
#[test]
fn counts_extensions_of_files_not_in_the_tree() {
    let dir = workdir("scan_ext_counts");
    write(&dir, "a.md", b"a");
    write(&dir, "fig.svg", b"<svg/>");
    write(&dir, "r1.pdf", b"%PDF");
    write(&dir, "sub/r2.PDF", b"%PDF");
    write(&dir, "sub/data.xlsx", b"x");
    write(&dir, "images/pasted.png", b"png");
    write(&dir, ".hidden.pdf", b"x");
    write(&dir, "noext", b"x");
    write(&dir, "long.abcdefghijklmnopq", b"x");
    write(&dir, "odd.p+f", b"x");
    let (r, _) = scan_root_progress(
        &dir,
        "V",
        &IgnoreMatcher::default(),
        &ScanCache::default(),
        &parse_exts("svg"),
        &std::sync::atomic::AtomicUsize::new(0),
    );
    let counts: Vec<(&str, usize)> = r.ext_counts.iter().map(|(e, n)| (e.as_str(), *n)).collect();
    assert_eq!(counts, [("pdf", 2), ("xlsx", 1)]);
}

#[test]
fn collects_extra_files_without_reading() {
    let dir = workdir("scan_extra");
    write(&dir, "a.md", b"a");
    write(&dir, "fig.SVG", b"<svg/>");
    write(&dir, "sub/report.pdf", b"%PDF");
    write(&dir, "sub/data.xlsx", b"x");
    write(&dir, "images/pasted.png", b"png");
    let exts = parse_exts("svg, *.pdf .Png md 不正!");
    assert_eq!(exts, ["svg", "pdf", "png"]);
    let (r, cache) = scan_root_progress(
        &dir,
        "V",
        &IgnoreMatcher::default(),
        &ScanCache::default(),
        &exts,
        &std::sync::atomic::AtomicUsize::new(0),
    );
    let files: Vec<&str> = r.files.iter().map(|f| f.file.as_str()).collect();
    // 指定した拡張子だけ。images の中（貼り付けた画像）は出さない。メモは files に入れない
    assert_eq!(files, ["V/fig.SVG", "V/sub/report.pdf"]);
    assert_eq!(r.files[1].folder, "V/sub");
    assert_eq!(r.files[1].name, "report.pdf");
    assert_eq!(r.memos.len(), 1);
    // 次の起動のキャッシュにも持たせる（起動の 1 段目・届かないルートの一覧に出すため）
    assert_eq!(cache.files(), &r.files[..]);
    // 指定しなければ集めない
    assert!(
        scan_root(&dir, "V", &IgnoreMatcher::default())
            .files
            .is_empty()
    );
}
