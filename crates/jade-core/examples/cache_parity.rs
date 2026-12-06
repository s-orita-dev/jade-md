//! Electron 版 Jade の読み込みキャッシュ（`%APPDATA%\Jade\cache\*.json`）と、jade-core で読んだ結果を比べる。
//! 比べるもの: メモの一覧（相対パス）・タイトル・本文・frontmatter（元の文字と各項目）・文字化けの有無。
//! 食い違いは、メモの相対パスと項目名だけを出す（中身は出さない）。
//!
//! ```powershell
//! cargo run --release -p jade-core --example cache_parity -- D:\Vault
//! ```

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use jade_core::{IgnoreMatcher, Memo, scan_root};
use serde_json::Value;

const ROOT: &str = "R"; // 仮想パスの先頭（比べるときは外す）

fn main() -> ExitCode {
    let Some(dir) = std::env::args().nth(1).map(PathBuf::from) else {
        eprintln!("使い方: cache_parity <Vault のフォルダ>");
        return ExitCode::FAILURE;
    };
    let cache = match find_cache(&dir) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };

    let scanned = scan_root(&dir, ROOT, &IgnoreMatcher::default());
    let mine: BTreeMap<String, &Memo> = scanned
        .memos
        .iter()
        .map(|m| (m.file[ROOT.len() + 1..].to_owned(), m))
        .collect();

    let mut problems = 0;
    let theirs_keys: BTreeSet<&String> = cache.keys().collect();
    let mine_keys: BTreeSet<&String> = mine.keys().collect();
    for k in theirs_keys.difference(&mine_keys) {
        println!("Jade にだけある: {k}");
        problems += 1;
    }
    for k in mine_keys.difference(&theirs_keys) {
        println!("jade-core にだけある: {k}");
        problems += 1;
    }

    let mut stale = 0;
    for (rel, entry) in &cache {
        let Some(m) = mine.get(rel) else { continue };
        // キャッシュが古い（Jade が最後に読んだ後で変わった）ものは比べられない
        let stamp_ms = entry[1]
            .as_str()
            .and_then(|s| s.split(':').next())
            .and_then(|s| s.parse::<f64>().ok());
        if stamp_ms.is_none_or(|t| (t - m.updated_ms).abs() > 1.0) {
            stale += 1;
            continue;
        }
        let mut diff = Vec::new();
        if entry[2].as_str() != Some(m.title.as_str()) {
            diff.push("タイトル");
        }
        if entry[3].as_str() != Some(m.body.as_str()) {
            diff.push("本文");
        }
        if entry[6].as_i64().unwrap_or(0) != i64::from(m.broken) {
            diff.push("文字化けの有無");
        }
        let meta = entry[4].as_object();
        let raw = meta.and_then(|o| o.get("#raw")).and_then(Value::as_str);
        if raw != m.meta.raw.as_deref() {
            diff.push("frontmatter の元の文字");
        }
        let theirs_fields: BTreeMap<&str, &str> = meta
            .into_iter()
            .flatten()
            .filter(|(k, _)| *k != "#raw")
            .filter_map(|(k, v)| Some((k.as_str(), v.as_str()?)))
            .collect();
        let mine_fields: BTreeMap<&str, &str> = m
            .meta
            .fields()
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        if theirs_fields != mine_fields {
            diff.push("frontmatter の項目");
        }
        if !diff.is_empty() {
            println!("食い違い: {rel}（{}）", diff.join("・"));
            problems += 1;
        }
    }

    println!(
        "比べたメモ: {} 件 / キャッシュが古く比べなかったもの: {stale} 件 / 食い違い: {problems} 件",
        cache.len() - stale
    );
    if problems == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// Vault のフォルダのキャッシュを探す。戻り値: 相対パス → キャッシュの 1 行（配列）
fn find_cache(dir: &Path) -> Result<BTreeMap<String, Value>, String> {
    let appdata = std::env::var("APPDATA").map_err(|e| format!("APPDATA を読めません: {e}"))?;
    let cache_dir = Path::new(&appdata).join("Jade").join("cache");
    let want = std::path::absolute(dir)
        .map_err(|e| format!("フォルダの場所を求められません: {e}"))?
        .to_string_lossy()
        .to_lowercase();
    let entries = std::fs::read_dir(&cache_dir)
        .map_err(|e| format!("{} を読めません: {e}", cache_dir.display()))?;
    for entry in entries {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.extension().is_none_or(|e| e != "json") {
            continue;
        }
        let text = std::fs::read_to_string(&path)
            .map_err(|e| format!("{} を読めません: {e}", path.display()))?;
        let data: Value = serde_json::from_str(&text)
            .map_err(|e| format!("{} が JSON ではありません: {e}", path.display()))?;
        let same_dir = data["dir"].as_str().is_some_and(|d| {
            d.trim_end_matches('\\').to_lowercase() == want.trim_end_matches('\\')
        });
        if data["version"] != 2 || !same_dir {
            continue;
        }
        let rows = data["entries"].as_array().ok_or("entries がありません")?;
        return Ok(rows
            .iter()
            .filter_map(|r| Some((r[0].as_str()?.to_owned(), r.clone())))
            .collect());
    }
    Err(format!(
        "{} のキャッシュが見つかりません（Jade で一度開いてください）",
        dir.display()
    ))
}
