//! 編集中のメモのタグ（情報パネルの「このメモ」）を、本文か frontmatter が変わったときだけ作り直す。
//! 情報パネルは画面を描くたび（打鍵のたび）に読むが、1 万行のメモでは 1 回 3 ms ほどかかるため
//! （release で計った。tags::tags_of_text）。本文の版（Buffer::version）は frontmatter の書き換えでは進まないので、
//! frontmatter の文字も合わせて比べる

use std::cell::RefCell;
use std::rc::Rc;

/// 作ったときの本文の版・frontmatter と、作ったタグ
struct Entry {
    version: u64,
    raw: Option<String>,
    tags: Rc<Vec<String>>,
}

#[derive(Default)]
pub struct TagsCache {
    last: RefCell<Option<Entry>>,
}

impl TagsCache {
    /// 本文の版が `version`・frontmatter が `raw` のときのタグ。前と同じなら覚えたものを返し、違えば `build` で作る
    pub fn get(
        &self,
        version: u64,
        raw: Option<&str>,
        build: impl FnOnce() -> Vec<String>,
    ) -> Rc<Vec<String>> {
        let mut last = self.last.borrow_mut();
        if let Some(e) = last.as_ref()
            && e.version == version
            && e.raw.as_deref() == raw
        {
            return e.tags.clone();
        }
        let tags = Rc::new(build());
        *last = Some(Entry {
            version,
            raw: raw.map(str::to_owned),
            tags: tags.clone(),
        });
        tags
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn rebuilds_only_when_body_or_frontmatter_changes() {
        let cache = TagsCache::default();
        let builds = Cell::new(0);
        let get = |version, raw| {
            cache.get(version, raw, || {
                builds.set(builds.get() + 1);
                vec!["a".to_owned()]
            })
        };
        let first = get(1, Some("tags: [a]"));
        // 本文も frontmatter も変わらなければ、作り直さない
        let again = get(1, Some("tags: [a]"));
        assert!(Rc::ptr_eq(&first, &again));
        assert_eq!(builds.get(), 1);
        // 本文が変わった
        get(2, Some("tags: [a]"));
        assert_eq!(builds.get(), 2);
        // frontmatter だけが変わった（ステータスの変更など。本文の版は進まない）
        get(2, Some("tags: [b]"));
        assert_eq!(builds.get(), 3);
        get(2, None);
        assert_eq!(builds.get(), 4);
    }
}
