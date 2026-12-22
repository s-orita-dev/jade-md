//! 「このメモの履歴」の画面の、GPUI に依存しない部分

use crate::i18n::{tf, tr};

/// 版に戻したときの知らせ。`t_ms` は版を保存した時刻（UNIX 時刻のミリ秒）、`offset_min` はローカル時刻との差
///   文は Electron 版の history.js 64 行と同じ
pub fn restored_text(t_ms: u64, offset_min: i64) -> String {
    tf!(
        "{time} の内容に戻しました（保存すると確定します。Ctrl+Z で取り消せます）",
        time = crate::clock::full_time(t_ms as f64, offset_min)
    )
}

/// 版を保存した時刻を「3 分前」のように言う（`now_ms`・`t_ms` は UNIX 時刻のミリ秒）
pub fn ago(now_ms: u64, t_ms: u64) -> String {
    let s = now_ms.saturating_sub(t_ms) / 1000;
    match s {
        0..60 => tr("たった今").into(),
        // Electron 版の history.js 17〜24 行と同じ言い方
        60..3600 => tf!("{min}分前", min = s / 60),
        3600..86_400 => tf!("{h}時間前", h = s / 3600),
        _ => tf!("{days}日前", days = s / 86_400),
    }
}

/// 今の UNIX 時刻（ミリ秒）
pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Electron 版の history.js 64 行と同じく、どの時刻の版に戻したかを書く
    #[test]
    fn restored_text_names_the_version_time() {
        // 2026-01-15 00:30:00 UTC を、日本時間（+9 時間）で書く
        let t = 1_768_437_000_000;
        assert_eq!(
            restored_text(t, 540),
            "2026/01/15 09:30:00 の内容に戻しました（保存すると確定します。Ctrl+Z で取り消せます）"
        );
    }

    #[test]
    fn relative_times() {
        let now = 10_000_000_000;
        assert_eq!(ago(now, now - 5_000), "たった今");
        // Electron 版の history.js 17〜24 行と同じ（数と単位の間に空白を入れず、か月には言い換えない）
        assert_eq!(ago(now, now - 180_000), "3分前");
        assert_eq!(ago(now, now - 2 * 3_600_000), "2時間前");
        assert_eq!(ago(now, now - 3 * 86_400_000), "3日前");
        assert_eq!(ago(now, now - 90 * 86_400_000), "90日前");
        // 未来の時刻（時計のずれ）は「たった今」
        assert_eq!(ago(now, now + 5_000), "たった今");
    }
}
