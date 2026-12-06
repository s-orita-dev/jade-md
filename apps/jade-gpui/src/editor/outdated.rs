//! ほかのアプリでの更新の知らせ（編集欄の上の帯）の判定。出典は Electron 版の `outdated.js`
//!
//! 未保存の編集があるメモのファイルが外部で更新されたら、帯を出す。
//! 帯を「このまま編集」で閉じたら、その更新では二度と出さない（別の更新があれば、また出す）

/// ファイルの最新の中身（帯の「差分を見る」「読み直す」で使う）
#[derive(Clone, Debug, PartialEq)]
pub struct DiskCopy {
    pub body: String,
    pub raw_frontmatter: Option<String>,
    pub updated_ms: f64,
}

/// 更新日時が同じとみなす幅（ミリ秒）。Electron 版の drafts.js と同じく、1 ms までの差は丸めの違いとして無視する
const SAME_MS: f64 = 1.0;

pub fn differs(a: f64, b: f64) -> bool {
    (a - b).abs() > SAME_MS
}

/// 帯を出すか。`base` は編集を始めた時点の更新日時、`dismissed` は「このまま編集」で閉じた更新の日時、
/// `disk` はファイルの今の更新日時。新しいメモ（`base` が無い）には出さない
pub fn should_mark(base: Option<f64>, dismissed: Option<f64>, disk: f64) -> bool {
    match base {
        Some(base) => differs(base, disk) && dismissed.is_none_or(|d| differs(d, disk)),
        None => false,
    }
}

/// この読み直しの中身を当てないか: 読み直しを始めたのが、編集欄の最後の保存より前なら当てない（保存する前のファイルを
/// 読んだかもしれないため。次の読み直しで今の中身が届く）。保存より後に始めた読み直しは、ファイルの更新日時が基準より
/// 古くても当てる（外で古い写しに置き換えられた・前の版に戻された、と見る）。`saved_at` は最後に保存した時刻、
/// `read_started` は読み直しを始めた時刻（レビュー 1-data の未確認の疑い 1）
pub fn read_before_save(
    saved_at: Option<std::time::Instant>,
    read_started: std::time::Instant,
) -> bool {
    saved_at.is_some_and(|s| read_started < s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 保存より前に始めた読み直しは当てない() {
        let t0 = std::time::Instant::now();
        let saved = t0 + std::time::Duration::from_millis(50);
        // (a) 保存より前に始めた読み直し
        assert!(read_before_save(Some(saved), t0));
        // (b) 保存より後に始めた読み直しは、ファイルの更新日時が古くても当てる（外で古い写しに戻された）
        assert!(!read_before_save(
            Some(saved),
            saved + std::time::Duration::from_millis(1)
        ));
        // 保存していない編集欄は、いつ始めた読み直しでも当てる
        assert!(!read_before_save(None, t0));
    }

    #[test]
    fn 更新日時が変わったら出す() {
        assert!(should_mark(Some(1000.0), None, 2000.0));
    }

    #[test]
    fn 同じ更新日時なら出さない() {
        assert!(!should_mark(Some(1000.0), None, 1000.0));
        assert!(!should_mark(Some(1000.0), None, 1000.6));
    }

    #[test]
    fn 新しいメモには出さない() {
        assert!(!should_mark(None, None, 2000.0));
    }

    #[test]
    fn 閉じた更新では出さず_次の更新でまた出す() {
        assert!(!should_mark(Some(1000.0), Some(2000.0), 2000.0));
        assert!(should_mark(Some(1000.0), Some(2000.0), 3000.0));
    }
}
