//! Vault の点検（`jade_core::check`）を走らせ、見つかった件数と時間を出す（メモの中身・名前は出さない）。
//!
//! ```powershell
//! cargo run --release -p jade-core --example vault_check -- D:\Vault 10
//! ```
//!
//! 2 つ目の引数は点検を繰り返す回数（既定 10）。最小・中央値・最大を出す。

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use jade_core::{IgnoreMatcher, Vault, check, scan_root};

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let Some(dir) = args.next().map(PathBuf::from) else {
        eprintln!("使い方: vault_check <フォルダ> [回数]");
        return ExitCode::FAILURE;
    };
    let runs: usize = match args.next().map(|s| s.parse()) {
        None => 10,
        Some(Ok(n)) if n > 0 => n,
        Some(_) => {
            eprintln!("回数は 1 以上の整数で渡してください");
            return ExitCode::FAILURE;
        }
    };
    let name = dir
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("Vault")
        .to_owned();

    let t = Instant::now();
    let scanned = scan_root(&dir, &name, &IgnoreMatcher::default());
    let scan_time = t.elapsed();
    let t = Instant::now();
    let vault = Vault::new(scanned.memos);
    let index_time = t.elapsed();
    let links: usize = (0..vault.len()).map(|i| vault.links_of(i).len()).sum();

    let mut times: Vec<Duration> = Vec::with_capacity(runs);
    let mut result = None;
    for _ in 0..runs {
        let t = Instant::now();
        let r = check(&vault);
        times.push(t.elapsed());
        result = Some(r);
    }
    times.sort();
    let Some(r) = result else {
        return ExitCode::FAILURE;
    };

    let in_groups: usize = r.same_titles.iter().map(Vec::len).sum();
    println!(
        "メモ: {} 件 / [[リンク]]: {links} / 走査と読み込み: {scan_time:.2?} / 索引: {index_time:.2?}",
        vault.len()
    );
    println!("切れたリンク: {}", r.broken.len());
    println!(
        "どこからもリンクされないメモ: {}（うち、リンクも書いていないもの: {}）",
        r.orphans.len(),
        r.orphans
            .iter()
            .filter(|&&i| vault.links_of(i).is_empty())
            .count()
    );
    println!("同じ名前のメモ: {} 組 {in_groups} 件", r.same_titles.len());
    println!(
        "点検 {runs} 回: 最小 {:.2?} / 中央値 {:.2?} / 最大 {:.2?}",
        times[0],
        times[runs / 2],
        times[runs - 1]
    );
    ExitCode::SUCCESS
}
