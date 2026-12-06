//! 実際の Vault を読み、件数と所要時間を出す（中身は出さない）。
//!
//! ```powershell
//! cargo run --release -p jade-core --example vault_stats -- D:\Vault "tag:infra"
//! ```

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

use jade_core::{IgnoreMatcher, Query, Vault, scan_root};

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let Some(dir) = args.next().map(PathBuf::from) else {
        eprintln!("使い方: vault_stats <フォルダ> [検索の語...]");
        return ExitCode::FAILURE;
    };
    let query = args.collect::<Vec<_>>().join(" ");
    let name = dir
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("Vault")
        .to_owned();

    let t = Instant::now();
    let scanned = scan_root(&dir, &name, &IgnoreMatcher::default());
    let scan_time = t.elapsed();
    let errors = scanned.errors.len();
    for e in &scanned.errors {
        eprintln!("読めませんでした: {} ({})", e.path.display(), e.message);
    }
    let dirs = scanned.dirs.len();
    let bytes: usize = scanned.memos.iter().map(|m| m.body.len()).sum();

    let t = Instant::now();
    let vault = Vault::new(scanned.memos);
    let index_time = t.elapsed();

    let links: usize = (0..vault.len()).map(|i| vault.links_of(i).len()).sum();
    let tags = vault.tag_summary();
    let t = Instant::now();
    let with_backlinks = (0..vault.len())
        .filter(|&i| !vault.backlinks(i).is_empty())
        .count();
    let backlink_time = t.elapsed();

    println!(
        "メモ: {} 件 / フォルダ: {dirs} / 本文: {:.1} MB / 読めなかったもの: {errors}",
        vault.len(),
        bytes as f64 / 1e6
    );
    println!("走査と読み込み: {scan_time:.2?} / 索引: {index_time:.2?}");
    println!(
        "[[リンク]]: {links} / バックリンクのあるメモ: {with_backlinks}（全件で {backlink_time:.2?}）"
    );
    println!("タグの種類: {}", tags.len());

    if !query.is_empty() {
        let q = Query::parse(&query);
        for e in &q.errors {
            eprintln!("{}: {}", e.text, e.detail);
        }
        let t = Instant::now();
        let hits = vault.search(&q);
        println!("検索 {query:?}: {} 件（{:.2?}）", hits.len(), t.elapsed());
    }
    ExitCode::SUCCESS
}
