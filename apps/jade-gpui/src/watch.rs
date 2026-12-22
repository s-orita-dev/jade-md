//! ルートのフォルダの変更を監視する。
//!
//! 変更があったら `dirty` を立てるだけにし、読み直しは画面側が少し待ってからまとめて行う
//! （保存中の連続した変更を 1 回の読み直しにまとめるため。Electron 版も 400ms 待つ）。
//! 監視を始められなかったルート（ネットワークドライブがまだつながっていない など）は `missing` に残し、
//! 画面側が間を置いて `watch_root` で始め直す（Electron 版の main/vault.js 452 行の retryWatch）。

use crate::i18n::tf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};

use crate::roots::Root;

pub struct RootWatcher {
    /// 監視を続けるために持っておく（drop すると監視が止まる）
    watchers: Vec<RecommendedWatcher>,
    /// 前回の読み直しの後に変更があったか
    pub dirty: Arc<AtomicBool>,
    /// 監視を始められなかったルートと理由（ネットワークドライブが切断されているなど）
    missing: Vec<(Root, String)>,
}

impl RootWatcher {
    /// 監視を始められなかったルートの理由（お知らせに出す）
    pub fn errors(&self) -> impl Iterator<Item = &str> {
        self.missing.iter().map(|(_, e)| e.as_str())
    }

    /// 監視を始められなかったルート（始め直す元）
    pub fn missing_roots(&self) -> Vec<Root> {
        self.missing.iter().map(|(r, _)| r.clone()).collect()
    }

    /// 始め直せた監視を受け取り、そのルートを監視できなかったものから外す
    pub fn adopt(&mut self, root: &Root, watcher: RecommendedWatcher) {
        self.missing.retain(|(r, _)| r.dir != root.dir);
        self.watchers.push(watcher);
    }
}

/// 変更として扱うイベントか（読み取りだけのものは除く）
fn is_change(event: &Event) -> bool {
    !matches!(event.kind, EventKind::Access(_))
}

/// 1 つのルートの監視を始める。変更があれば `dirty` を立てる。始められなければ理由
pub fn watch_root(root: &Root, dirty: Arc<AtomicBool>) -> Result<RecommendedWatcher, String> {
    let name = root.name.clone();
    let handler = move |res: notify::Result<Event>| match res {
        Ok(event) if is_change(&event) => dirty.store(true, Ordering::Relaxed),
        Ok(_) => {}
        // 監視中のエラー（変更が多すぎて取りこぼした など）は、念のため読み直す
        Err(e) => {
            eprintln!("{name} の監視でエラーが起きました: {e}");
            crate::errlog::record("error", &format!("{name} の監視でエラーが起きました: {e}"));
            dirty.store(true, Ordering::Relaxed);
        }
    };
    let fail = |e: notify::Error| tf!("{name} を監視できません: {e}", name = root.name, e = e);
    let mut w = notify::recommended_watcher(handler).map_err(fail)?;
    w.watch(&root.dir, RecursiveMode::Recursive).map_err(fail)?;
    Ok(w)
}

/// ルートの監視を始める。始められなかったルートは `missing` に理由と残し、ほかのルートは監視する
pub fn watch(roots: &[Root]) -> RootWatcher {
    let dirty = Arc::new(AtomicBool::new(false));
    let mut watchers = Vec::new();
    let mut missing = Vec::new();
    for root in roots {
        match watch_root(root, dirty.clone()) {
            Ok(w) => watchers.push(w),
            Err(e) => missing.push((root.clone(), e)),
        }
    }
    RootWatcher {
        watchers,
        dirty,
        missing,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn detects_file_change() {
        let dir = std::env::temp_dir().join(format!("jade-gpui-watch-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let w = watch(&[Root {
            name: "W".into(),
            dir: dir.clone(),
        }]);
        assert_eq!(w.errors().count(), 0);
        std::fs::write(dir.join("a.md"), "x").unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while !w.dirty.load(Ordering::Relaxed) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        let detected = w.dirty.load(Ordering::Relaxed);
        drop(w);
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(detected, "5 秒以内に変更を検知できませんでした");
    }

    #[test]
    fn missing_root_is_reported() {
        let w = watch(&[Root {
            name: "無い".into(),
            dir: std::path::PathBuf::from(r"C:\この名前のフォルダは無い\x"),
        }]);
        assert_eq!(w.errors().count(), 1);
    }

    /// 起動時に無かったルートが現れたら、始め直した監視を受け取り、変更を拾う。理由のお知らせも消える
    #[test]
    fn missing_root_is_watched_once_it_appears() {
        let dir = std::env::temp_dir().join(format!("jade-gpui-watch-late-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let root = Root {
            name: "後から".into(),
            dir: dir.clone(),
        };
        let mut w = watch(std::slice::from_ref(&root));
        assert_eq!(w.missing_roots(), vec![root.clone()]);
        std::fs::create_dir_all(&dir).unwrap();
        let late = watch_root(&root, w.dirty.clone()).unwrap();
        w.adopt(&root, late);
        assert_eq!(w.errors().count(), 0);
        assert!(w.missing_roots().is_empty());
        std::fs::write(dir.join("a.md"), "x").unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while !w.dirty.load(Ordering::Relaxed) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        let detected = w.dirty.load(Ordering::Relaxed);
        drop(w);
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(
            detected,
            "始め直した監視が、5 秒以内に変更を検知できませんでした"
        );
    }
}
