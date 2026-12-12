//! Jade の Vault（メモを置くフォルダ）を読み、タグ・`[[リンク]]`・検索を扱うライブラリ。
//!
//! Electron 版 Jade（`C:\projects\Jade`）の仕様に合わせている。UI には依存しない。
//! Electron 版と意図して挙動を変えた点は、各モジュールの先頭と README に書く。

pub mod check;
pub mod collate;
pub mod diff;
pub mod frontmatter;
pub mod history;
pub mod i18n;
pub mod links;
pub mod markdown;
pub mod save;
pub mod scan;
pub mod search;
pub mod seeded;
pub mod slow_io;
pub mod status;
pub mod tags;
pub mod textfile;
pub mod vault;

pub use check::{BrokenLink, VaultCheck, check};
pub use frontmatter::Frontmatter;
pub use scan::{
    FileEntry, IgnoreMatcher, ScanCache, ScanError, ScanResult, Stamp, parse_exts, scan_root,
    scan_root_cached, scan_root_progress,
};
pub use search::Query;
pub use status::Status;
pub use vault::{Backlink, HitLines, Memo, TagNode, TagSummary, Vault};
