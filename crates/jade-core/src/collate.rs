//! 日本語の読み順の並び。
//!
//! Electron 版の `new Intl.Collator('ja', { numeric: true })` と同じく、ICU の日本語の規則で比べ、
//! 数字の並びは数として比べる（`2` は `10` より前）。

use std::cmp::Ordering;
use std::sync::OnceLock;

use icu_collator::options::{CollatorOptions, Strength};
use icu_collator::preferences::CollationNumericOrdering;
use icu_collator::{Collator, CollatorBorrowed, CollatorPreferences};
use icu_locale_core::locale;

fn collator() -> &'static CollatorBorrowed<'static> {
    static C: OnceLock<CollatorBorrowed<'static>> = OnceLock::new();
    C.get_or_init(|| {
        let mut prefs = CollatorPreferences::from(&locale!("ja"));
        prefs.numeric_ordering = Some(CollationNumericOrdering::True);
        Collator::try_new(prefs, Default::default())
            .expect("日本語の照合の規則はライブラリに含まれている")
    })
}

/// 日本語の読み順で比べる
pub fn compare(a: &str, b: &str) -> Ordering {
    collator().compare(a, b)
}

/// 日本語の読み順で比べる。数は文字として比べる（`10` は `2` より前）。Electron 版の `a.localeCompare(b, 'ja')`
/// （情報パネルの「すべてのタグ」。tags.js 134 行）と同じ
pub fn compare_text(a: &str, b: &str) -> Ordering {
    static C: OnceLock<CollatorBorrowed<'static>> = OnceLock::new();
    C.get_or_init(|| {
        Collator::try_new(
            CollatorPreferences::from(&locale!("ja")),
            Default::default(),
        )
        .expect("日本語の照合の規則はライブラリに含まれている")
    })
    .compare(a, b)
}

/// 基の字だけで比べる（大文字・小文字、全角・半角、ひらがな・カタカナ、濁点の有無の違いは同じとみなす）。
/// Electron 版の `new Intl.Collator('ja', { numeric: true, sensitivity: 'base' })`（タグ欄の tags.js 154 行）と同じ。
/// 同じとみなしたものの並びは、呼び出し側で決める（JS の sort は元の順を保つ）
pub fn compare_base(a: &str, b: &str) -> Ordering {
    static C: OnceLock<CollatorBorrowed<'static>> = OnceLock::new();
    C.get_or_init(|| {
        let mut prefs = CollatorPreferences::from(&locale!("ja"));
        prefs.numeric_ordering = Some(CollationNumericOrdering::True);
        let mut options = CollatorOptions::default();
        options.strength = Some(Strength::Primary);
        Collator::try_new(prefs, options).expect("日本語の照合の規則はライブラリに含まれている")
    })
    .compare(a, b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sorted(items: &[&str]) -> Vec<String> {
        let mut v: Vec<String> = items.iter().map(|s| s.to_string()).collect();
        v.sort_by(|a, b| compare(a, b));
        v
    }

    #[test]
    fn numbers_compare_as_numbers() {
        assert_eq!(sorted(&["a10", "a2", "a1"]), ["a1", "a2", "a10"]);
    }

    #[test]
    fn kana_and_case() {
        // ひらがなとカタカナは同じ音なら隣り合い、あ行はか行より前
        assert_eq!(sorted(&["か", "ア", "あ"])[2], "か");
        // 英字は大文字・小文字を区別せずに並べる
        assert_eq!(sorted(&["b", "A", "a"])[2], "b");
    }
}
