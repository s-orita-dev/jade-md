//! 今のローカル時刻。標準ライブラリに求める仕組みが無いので、Windows の API で求める

use std::fmt;

use crate::i18n::{n_, tf, tr};

/// 曜日の名前（日曜日から）。英語は表で Sunday など
const WEEKDAYS: [&str; 7] = [
    n_("日曜日"),
    n_("月曜日"),
    n_("火曜日"),
    n_("水曜日"),
    n_("木曜日"),
    n_("金曜日"),
    n_("土曜日"),
];

/// 日付の文（`{m}月{d}日`）の月。日本語は数、英語は月の名前（`long` は December、でなければ Dec）。
/// 値として渡すので、日本語は今までの format! と同じく、文字列を別に作らない（一覧の行を描くたびに組むため）
struct Month {
    m: u16,
    long: bool,
}

impl fmt::Display for Month {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        const NAMES: [&str; 12] = [
            "January",
            "February",
            "March",
            "April",
            "May",
            "June",
            "July",
            "August",
            "September",
            "October",
            "November",
            "December",
        ];
        match NAMES.get(usize::from(self.m).wrapping_sub(1)) {
            Some(name) if !jade_core::i18n::is_ja() => {
                // 短い形は頭の 3 字（May は 3 字のまま）
                f.write_str(if self.long { name } else { &name[..3] })
            }
            _ => write!(f, "{}", self.m),
        }
    }
}

/// ローカル時刻（必要な所だけ）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalTime {
    pub year: u16,
    pub month: u16,
    pub day: u16,
    pub hour: u16,
    pub minute: u16,
}

impl LocalTime {
    /// `2026-11-06` の形（Electron 版の「今日の日付」と同じ）
    pub fn date(&self) -> String {
        format!("{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }

    /// ホーム画面の見出しにする日付と曜日（Electron 版の home.js の todayTitle）: (`11月28日`, `土曜日`)
    pub fn home_title(&self) -> (String, String) {
        let days = days_from_civil(self.year.into(), self.month.into(), self.day.into());
        // 1970-01-01 は木曜日
        let wd = WEEKDAYS[(days + 4).rem_euclid(7) as usize];
        let m = Month {
            m: self.month,
            long: true,
        };
        (tf!("{m}月{d}日", m = m, d = self.day), tr(wd).to_owned())
    }

    /// `14:32` の形
    pub fn hm(&self) -> String {
        format!("{:02}:{:02}", self.hour, self.minute)
    }

    /// 新規メモの初期タイトル（設定の `newMemoTitle`）。`date` は `2026-01-15`、`datetime` は `2026-01-15 0930`
    /// （ファイル名に「:」は使えないので、時刻は 0930 の形）。ほかは None（空欄）
    pub fn memo_title(&self, kind: &str) -> Option<String> {
        match kind {
            "date" => Some(self.date()),
            "datetime" => Some(format!(
                "{} {:02}{:02}",
                self.date(),
                self.hour,
                self.minute
            )),
            _ => None,
        }
    }
}

/// 今のローカル時刻（Windows 以外では求めない）
pub fn now() -> Option<LocalTime> {
    #[cfg(windows)]
    {
        #[repr(C)]
        #[derive(Default)]
        struct SystemTime {
            year: u16,
            month: u16,
            day_of_week: u16,
            day: u16,
            hour: u16,
            minute: u16,
            second: u16,
            milliseconds: u16,
        }
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetLocalTime(st: *mut SystemTime);
        }
        let mut st = SystemTime::default();
        // SAFETY: GetLocalTime は渡した構造体に書き込むだけで、失敗しない
        unsafe { GetLocalTime(&mut st) };
        Some(LocalTime {
            year: st.year,
            month: st.month,
            day: st.day,
            hour: st.hour,
            minute: st.minute,
        })
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// 1970-01-01 からの日数（暦の年月日から。Howard Hinnant の days_from_civil）
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

/// 1970-01-01 からの日数を、暦の (年, 月, 日) にする（days_from_civil の逆）
fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (
        if m <= 2 {
            yoe + era * 400 + 1
        } else {
            yoe + era * 400
        },
        m,
        d,
    )
}

/// 今の UTC のミリ秒と、ローカル時刻との差（分）。求められなければ None
pub fn now_with_offset() -> Option<(f64, i64)> {
    let local = now()?;
    let utc_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_millis() as f64;
    let local_min = days_from_civil(local.year.into(), local.month.into(), local.day.into()) * 1440
        + i64::from(local.hour) * 60
        + i64::from(local.minute);
    let utc_min = (utc_ms / 60000.).floor() as i64;
    // 秒の切り捨ての分だけずれるので、15 分単位に丸める（時差は 15 分の倍数）
    let offset = ((local_min - utc_min) as f64 / 15.).round() as i64 * 15;
    Some((utc_ms, offset))
}

/// UTC のミリ秒を `2026-11-29T01:02:03.456Z` の形で書く（JavaScript の toISOString と同じ形。
/// Electron 版の main/errorlog.js が記録の時刻 t に使う）
pub fn iso_utc(ms: f64) -> String {
    let ms = ms.max(0.) as i64;
    let (y, mo, d) = civil_from_days(ms.div_euclid(86_400_000));
    let in_day = ms.rem_euclid(86_400_000);
    format!(
        "{y:04}-{mo:02}-{d:02}T{:02}:{:02}:{:02}.{:03}Z",
        in_day / 3_600_000,
        in_day / 60_000 % 60,
        in_day / 1000 % 60,
        in_day % 1000
    )
}

/// 日時を `2026/01/15 09:30:00` の形で書く（Electron 版の history.js の fmtTime。toLocaleString('ja-JP') の 2 桁の形）。
/// `ms` は UTC のミリ秒、`offset_min` はローカル時刻との差
pub fn full_time(ms: f64, offset_min: i64) -> String {
    let local_min = (ms / 60000.).floor() as i64 + offset_min;
    let (y, mo, d) = civil_from_days(local_min.div_euclid(1440));
    let in_day = local_min.rem_euclid(1440);
    let sec = ((ms / 1000.).floor() as i64).rem_euclid(60);
    format!(
        "{y:04}/{mo:02}/{d:02} {:02}:{:02}:{sec:02}",
        in_day / 60,
        in_day % 60
    )
}

/// 更新した時刻を、いまからの近さで書く（Electron 版の `home.js` の relTime と同じ）。
/// たった今・5 分前・3 時間前・昨日・4 日前・11月3日・2025年11月3日。
/// `ms`・`now_ms` は UTC のミリ秒、`offset_min` はローカル時刻との差（暦の日を決めるのに使う）
pub fn rel_time(ms: f64, now_ms: f64, offset_min: i64) -> String {
    if !ms.is_finite() {
        return String::new();
    }
    let min = ((now_ms - ms) / 60000.).floor() as i64;
    if min < 1 {
        return tr("たった今").into();
    }
    if min < 60 {
        return tf!("{min} 分前", min = min);
    }
    if min < 60 * 24 {
        return tf!("{h} 時間前", h = min / 60);
    }
    // 暦の日の差（夜中をまたいだら「昨日」）
    let day = |t: f64| ((t / 60000.).floor() as i64 + offset_min).div_euclid(1440);
    let days = day(now_ms) - day(ms);
    if days <= 1 {
        return tr("昨日").into();
    }
    if days < 7 {
        return tf!("{days} 日前", days = days);
    }
    let (y, m, d) = civil_from_days(day(ms));
    let (now_y, _, _) = civil_from_days(day(now_ms));
    let m = Month {
        m: u16::try_from(m).unwrap_or(0),
        long: false,
    };
    if y == now_y {
        tf!("{m}月{d}日", m = m, d = d)
    } else {
        tf!("{y}年{m}月{d}日", y = y, m = m, d = d)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iso_utc_is_the_same_form_as_to_iso_string() {
        // 期待値は node の new Date(ms).toISOString() で求めたもの
        assert_eq!(iso_utc(0.), "1970-01-01T00:00:00.000Z");
        assert_eq!(iso_utc(1_764_374_400_123.), "2025-11-29T00:00:00.123Z");
        assert_eq!(iso_utc(951_782_400_000.), "2000-02-29T00:00:00.000Z");
    }

    #[test]
    fn 履歴の行の日時() {
        // 2026-01-15 00:30:00 UTC。日本（+540 分）では 09:30:00
        let ms = (days_from_civil(2026, 1, 15) * 86_400_000 + 30 * 60_000) as f64;
        assert_eq!(full_time(ms, 540), "2026/01/15 09:30:00");
        assert_eq!(full_time(ms + 59_999., 0), "2026/01/15 00:30:59");
        // 時差で日付が前の日になる
        assert_eq!(full_time(ms, -60), "2026/01/14 23:30:00");
    }

    #[test]
    fn 暦と日数の行き来() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(days_from_civil(2026, 11, 27), 20784);
        assert_eq!(civil_from_days(20784), (2026, 11, 27));
        assert_eq!(civil_from_days(days_from_civil(2024, 2, 29)), (2024, 2, 29));
    }

    #[test]
    fn ホームの見出しは日付と曜日() {
        let t = |year, month, day| LocalTime {
            year,
            month,
            day,
            hour: 9,
            minute: 0,
        };
        assert_eq!(
            t(2026, 11, 28).home_title(),
            ("11月28日".into(), "土曜日".into())
        );
        assert_eq!(t(2026, 1, 4).home_title().1, "日曜日");
        assert_eq!(t(2024, 2, 29).home_title().1, "木曜日");
    }

    #[test]
    fn 更新した時刻の近さ() {
        // 2026-11-27 12:00（日本時間。UTC+9 = 540 分）
        let jst = 540;
        let at = |y: i64, m: i64, d: i64, h: i64, min: i64| {
            ((days_from_civil(y, m, d) * 1440 + h * 60 + min - jst) * 60000) as f64
        };
        let now = at(2026, 11, 27, 12, 0);
        assert_eq!(rel_time(now - 30_000., now, jst), "たった今");
        assert_eq!(rel_time(at(2026, 11, 27, 11, 55), now, jst), "5 分前");
        assert_eq!(rel_time(at(2026, 11, 27, 9, 0), now, jst), "3 時間前");
        // 24 時間より前で、暦の日が 1 日前
        assert_eq!(rel_time(at(2026, 11, 26, 11, 0), now, jst), "昨日");
        assert_eq!(rel_time(at(2026, 11, 23, 12, 0), now, jst), "4 日前");
        assert_eq!(rel_time(at(2026, 11, 3, 12, 0), now, jst), "11月3日");
        assert_eq!(rel_time(at(2025, 11, 3, 12, 0), now, jst), "2025年11月3日");
        assert_eq!(rel_time(f64::NAN, now, jst), "");
    }

    #[test]
    fn formats() {
        let t = LocalTime {
            year: 2026,
            month: 1,
            day: 5,
            hour: 9,
            minute: 3,
        };
        assert_eq!(t.date(), "2026-01-05");
        assert_eq!(t.hm(), "09:03");
        assert_eq!(t.memo_title("date").as_deref(), Some("2026-01-05"));
        assert_eq!(t.memo_title("datetime").as_deref(), Some("2026-01-05 0903"));
        assert_eq!(t.memo_title(""), None);
    }
}
