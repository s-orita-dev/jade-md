//! 性能を測るためのテスト用の Vault を作る（docs/PERF.md・tools/bench-startup.ps1）。
//! 中身は決まった種から作る作り話で、実 Vault の中身は使わない。同じ件数と種なら、毎回同じファイルができる。
//!
//! ```powershell
//! cargo run --release -p jade-core --example gen_vault -- <空のフォルダ> [件数 20000] [種 1]
//! cargo test -p jade-core --example gen_vault
//! ```
//!
//! - フォルダは 8 つの分類 × 5 つの下のフォルダ。メモはそこへ順に振り分ける。
//! - 本文は 0.5 KB から 24 KB（多くは 1〜3 KB）。見出し・段落・箇条書き・タグ・`[[リンク]]`・コードブロックを混ぜる。
//! - 番号を 100 で割った余りが 7 のメモにだけ [`SEARCH_WORD`] を入れる。全文検索 1 回の時間はこの語で測る。

use std::fs;
use std::io;
use std::path::Path;
use std::process::ExitCode;

// 決まった種から同じ列を出す乱数（SplitMix64。外部の crate を足さないために jade-core に自前で持つ）
use jade_core::seeded::Rng;

/// 全文検索で測る語。生成するほかの文には現れない（テストで確かめる）
const SEARCH_WORD: &str = "測定用キーワード";

const CATEGORIES: [&str; 8] = [
    "仕事", "日記", "技術", "読書", "会議", "旅行", "料理", "趣味",
];
const SUBFOLDERS: [&str; 5] = ["2023", "2024", "2025", "資料", "下書き"];
const NOUNS: [&str; 24] = [
    "設計",
    "見直し",
    "手順",
    "障害",
    "対応",
    "計画",
    "予算",
    "会議",
    "資料",
    "記録",
    "検討",
    "課題",
    "改善",
    "移行",
    "構成",
    "運用",
    "監視",
    "試験",
    "報告",
    "準備",
    "整理",
    "調査",
    "共有",
    "確認",
];
const PHRASES: [&str; 16] = [
    "まず現状を整理してから方針を決める。",
    "前回の打ち合わせで出た論点を、もう一度確かめた。",
    "数字を並べると、思っていたより差が小さかった。",
    "手順を書き出しておけば、次は迷わずに済む。",
    "急ぎではないが、月末までには片付けたい。",
    "関係する人に声をかけて、意見を集めることにした。",
    "原因はまだ分からないので、記録だけ残しておく。",
    "似た事例を探したところ、二件ほど見つかった。",
    "The quick brown fox jumps over the lazy dog.",
    "設定を変えたあとは、必ず再起動して確かめる。",
    "古い資料と新しい資料で、書き方が違っている。",
    "午後に時間を取って、まとめて読むつもりだ。",
    "図にすると流れが分かりやすくなった。",
    "結論は保留にして、来週もう一度話し合う。",
    "小さく試してから、全体に広げる方がよい。",
    "Latency and throughput were both within the budget.",
];
const TAGS: [&str; 12] = [
    "作業中",
    "完了",
    "重要",
    "あとで読む",
    "アイデア",
    "質問",
    "infra",
    "design",
    "review",
    "memo",
    "todo",
    "ref",
];

/// i 番目のメモの題。ファイル名にもなる。番号を付けるので重ならない
fn title(i: usize) -> String {
    let a = NOUNS[i % NOUNS.len()];
    let b = NOUNS[(i / NOUNS.len() + 7) % NOUNS.len()];
    format!("{a}の{b} {i:05}")
}

/// i 番目のメモを置くフォルダ（Vault からの相対パス）
fn folder(i: usize) -> String {
    let c = CATEGORIES[i % CATEGORIES.len()];
    let s = SUBFOLDERS[(i / CATEGORIES.len()) % SUBFOLDERS.len()];
    format!("{c}/{s}")
}

/// 本文の大きさの目安（バイト）。多くは 1〜3 KB、少しだけ大きいメモを混ぜる
fn target_size(rng: &mut Rng) -> usize {
    match rng.below(100) {
        0..=19 => 500 + rng.below(500),
        20..=84 => 1_000 + rng.below(2_000),
        85..=96 => 3_000 + rng.below(5_000),
        _ => 8_000 + rng.below(16_000),
    }
}

fn has_search_word(i: usize) -> bool {
    i % 100 == 7
}

fn body(i: usize, rng: &mut Rng) -> String {
    let mut s = String::new();
    // 5 件に 1 件は frontmatter でタグを持つ
    if rng.below(5) == 0 {
        s.push_str(&format!(
            "---\ntags: [{}, {}]\n---\n",
            rng.pick(&TAGS),
            rng.pick(&TAGS)
        ));
    }
    s.push_str(&format!("# {}\n\n", title(i)));
    if has_search_word(i) {
        s.push_str(&format!("この記録は{SEARCH_WORD}を含む。\n\n"));
    }
    let size = target_size(rng);
    while s.len() < size {
        match rng.below(10) {
            0 => s.push_str(&format!("## {}\n\n", rng.pick(&NOUNS))),
            1 | 2 => {
                for _ in 0..1 + rng.below(4) {
                    s.push_str(&format!("- {}\n", rng.pick(&PHRASES)));
                }
                s.push('\n');
            }
            3 => s.push_str(&format!("#{} #{}\n\n", rng.pick(&TAGS), rng.pick(&TAGS))),
            4 if i > 0 => s.push_str(&format!("関連: [[{}]]\n\n", title(rng.below(i)))),
            5 => s.push_str("```rust\nfn main() {\n    println!(\"hello\");\n}\n```\n\n"),
            _ => {
                for _ in 0..2 + rng.below(4) {
                    s.push_str(rng.pick(&PHRASES));
                }
                s.push_str("\n\n");
            }
        }
    }
    s
}

/// `out` に `count` 件のメモを書く。`out` は無いか空でなければならない（ほかのフォルダを上書きしない）
fn generate(out: &Path, count: usize, seed: u64) -> io::Result<()> {
    if out.exists() && fs::read_dir(out)?.next().is_some() {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            format!("空でないフォルダには作りません: {}", out.display()),
        ));
    }
    let mut rng = Rng::new(seed);
    for i in 0..count {
        let dir = out.join(folder(i));
        fs::create_dir_all(&dir)?;
        fs::write(dir.join(format!("{}.md", title(i))), body(i, &mut rng))?;
    }
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(out) = args.first() else {
        eprintln!("使い方: gen_vault <空のフォルダ> [件数 20000] [種 1]");
        return ExitCode::FAILURE;
    };
    let count = match args.get(1).map(|a| a.parse::<usize>()).transpose() {
        Ok(n) => n.unwrap_or(20_000),
        Err(e) => {
            eprintln!("件数が数ではありません: {e}");
            return ExitCode::FAILURE;
        }
    };
    let seed = match args.get(2).map(|a| a.parse::<u64>()).transpose() {
        Ok(n) => n.unwrap_or(1),
        Err(e) => {
            eprintln!("種が数ではありません: {e}");
            return ExitCode::FAILURE;
        }
    };
    if let Err(e) = generate(Path::new(out), count, seed) {
        eprintln!("作れませんでした: {e}");
        return ExitCode::FAILURE;
    }
    let hits = (0..count).filter(|&i| has_search_word(i)).count();
    println!("{count} 件を作りました: {out}（検索の語「{SEARCH_WORD}」は {hits} 件）");
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;
    use jade_core::{IgnoreMatcher, Query, Vault, scan_root};
    use std::path::PathBuf;

    /// テストごとの空のフォルダ。終わったら消す
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let p =
                std::env::temp_dir().join(format!("jade-gen-vault-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&p);
            Self(p)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// フォルダの中の全ファイルを（相対パス, 中身）で、パス順に並べる
    fn read_all(root: &Path) -> Vec<(PathBuf, Vec<u8>)> {
        let mut out = Vec::new();
        let mut stack = vec![root.to_path_buf()];
        while let Some(dir) = stack.pop() {
            for e in fs::read_dir(&dir).unwrap() {
                let p = e.unwrap().path();
                if p.is_dir() {
                    stack.push(p);
                } else {
                    out.push((
                        p.strip_prefix(root).unwrap().to_path_buf(),
                        fs::read(&p).unwrap(),
                    ));
                }
            }
        }
        out.sort();
        out
    }

    #[test]
    fn jade_core_reads_every_memo_and_finds_the_search_word() {
        let dir = TempDir::new("scan");
        generate(&dir.0, 500, 1).unwrap();

        let scanned = scan_root(&dir.0, "Vault", &IgnoreMatcher::default());
        assert!(scanned.errors.is_empty(), "{:?}", scanned.errors.len());
        assert_eq!(scanned.memos.len(), 500);
        assert_eq!(
            scanned.dirs.len(),
            CATEGORIES.len() * (1 + SUBFOLDERS.len())
        );

        let vault = Vault::new(scanned.memos);
        let hits = vault.search(&Query::parse(SEARCH_WORD));
        // 7, 107, 207, 307, 407 の 5 件だけ
        assert_eq!(hits.len(), 5);
    }

    #[test]
    fn same_count_and_seed_make_the_same_files() {
        let a = TempDir::new("same-a");
        let b = TempDir::new("same-b");
        generate(&a.0, 200, 42).unwrap();
        generate(&b.0, 200, 42).unwrap();
        assert_eq!(read_all(&a.0), read_all(&b.0));

        let c = TempDir::new("same-c");
        generate(&c.0, 200, 43).unwrap();
        assert_ne!(read_all(&a.0), read_all(&c.0));
    }

    #[test]
    fn sizes_spread_from_half_a_kilobyte_upward() {
        let dir = TempDir::new("sizes");
        generate(&dir.0, 1_000, 1).unwrap();
        let sizes: Vec<usize> = read_all(&dir.0).iter().map(|(_, b)| b.len()).collect();
        let mean = sizes.iter().sum::<usize>() / sizes.len();
        assert!(sizes.iter().all(|&n| n >= 500), "0.5 KB 未満のメモがある");
        assert!((1_500..=4_000).contains(&mean), "平均 {mean} バイト");
        assert!(sizes.iter().any(|&n| n >= 8_000), "大きいメモが無い");
    }

    #[test]
    fn refuses_a_folder_that_already_has_files() {
        let dir = TempDir::new("refuse");
        fs::create_dir_all(&dir.0).unwrap();
        fs::write(dir.0.join("既存.md"), "消さない").unwrap();
        let err = generate(&dir.0, 10, 1).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(
            fs::read_to_string(dir.0.join("既存.md")).unwrap(),
            "消さない"
        );
    }
}
