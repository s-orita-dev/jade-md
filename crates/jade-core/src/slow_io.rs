//! E2E のときだけ、ディスクの読み書きを遅く見せかける（R162）。遅いディスク・混んだ PC で、画面のスレッドがディスクを
//! 待っている所を、待たずに見つけるため。アプリは E2E のときだけ set_delay_ms・set_delay_range_ms を呼ぶ（ふだんは 0 で、何もしない）

use std::sync::atomic::{AtomicU64, Ordering};

/// 待つ時間の下と上（ミリ秒）。同じなら毎回その時間
static MIN_MS: AtomicU64 = AtomicU64::new(0);
static MAX_MS: AtomicU64 = AtomicU64::new(0);
/// ばらつきの元（xorshift。E2E の見せかけなので、乱数の質は要らない）
static SEED: AtomicU64 = AtomicU64::new(0x9E37_79B9_7F4A_7C15);

/// 読み書きのたびに待つ時間（ミリ秒。0 なら待たない）
pub fn set_delay_ms(ms: u64) {
    set_delay_range_ms(ms, ms);
}

/// 読み書きのたびに、`min`〜`max` ミリ秒のどれかを待つ（ばらつく遅れ。順が入れ替わる所を起こすため）
pub fn set_delay_range_ms(min: u64, max: u64) {
    let (min, max) = (min.min(60_000), max.min(60_000));
    MIN_MS.store(min.min(max), Ordering::Relaxed);
    MAX_MS.store(max.max(min), Ordering::Relaxed);
}

/// 環境変数の値（"300" か "0-500"）を読む。読めなければ None
pub fn parse_spec(spec: &str) -> Option<(u64, u64)> {
    match spec.split_once('-') {
        Some((a, b)) => Some((a.trim().parse().ok()?, b.trim().parse().ok()?)),
        None => spec.trim().parse().ok().map(|ms| (ms, ms)),
    }
}

/// 画面の状態（ui-state.json）を書くときだけの遅れ（ミリ秒）。u64::MAX なら、ほかの読み書きと同じ（MIN_MS・MAX_MS）
static UI_STATE_MIN_MS: AtomicU64 = AtomicU64::new(u64::MAX);
static UI_STATE_MAX_MS: AtomicU64 = AtomicU64::new(u64::MAX);

/// 画面の状態を書くときだけ、遅れを別にする（JADE_E2E_SLOW_UI_STATE_MS）。メモの保存だけを終了の待ちより遅くし、
/// 下書きを書く画面の状態は遅くしない、のように、どちらの遅れで起きたかを分けて確かめるため
pub fn set_ui_state_delay_range_ms(min: u64, max: u64) {
    let (min, max) = (min.min(60_000), max.min(60_000));
    UI_STATE_MIN_MS.store(min.min(max), Ordering::Relaxed);
    UI_STATE_MAX_MS.store(max.max(min), Ordering::Relaxed);
}

/// 画面の状態を書く前に呼ぶ。別の遅れを決めていなければ、pause と同じ
pub fn pause_ui_state() {
    let max = UI_STATE_MAX_MS.load(Ordering::Relaxed);
    if max == u64::MAX {
        pause();
    } else {
        sleep_between(UI_STATE_MIN_MS.load(Ordering::Relaxed), max);
    }
}

/// 画面の状態を置き換える（rename）直前だけの遅れ（ミリ秒。0 なら待たない）
static UI_STATE_RENAME_MS: AtomicU64 = AtomicU64::new(0);

/// 画面の状態の置き換え（rename）の直前に待つ長さを決める（JADE_E2E_SLOW_UI_STATE_RENAME_MS）。置き換えが遅いときに、
/// 画面のスレッドが巻き込まれて止まらないかを確かめるため（tmp を書く前の遅れ pause_ui_state では、置き換えの所が見えない）
pub fn set_ui_state_rename_delay_ms(ms: u64) {
    UI_STATE_RENAME_MS.store(ms.min(60_000), Ordering::Relaxed);
}

/// 画面の状態を置き換える直前に呼ぶ
pub fn pause_ui_state_rename() {
    let ms = UI_STATE_RENAME_MS.load(Ordering::Relaxed);
    sleep_between(ms, ms);
}

/// ディスクの読み書きの前に呼ぶ。見せかけの遅れがあれば、その分だけ待つ
pub fn pause() {
    sleep_between(
        MIN_MS.load(Ordering::Relaxed),
        MAX_MS.load(Ordering::Relaxed),
    );
}

fn sleep_between(min: u64, max: u64) {
    if max == 0 {
        return;
    }
    let ms = if max > min {
        let mut x = SEED.load(Ordering::Relaxed);
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        SEED.store(x, Ordering::Relaxed);
        min + x % (max - min + 1)
    } else {
        min
    };
    if ms > 0 {
        std::thread::sleep(std::time::Duration::from_millis(ms));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn 遅れの指定を読む() {
        assert_eq!(super::parse_spec("300"), Some((300, 300)));
        assert_eq!(super::parse_spec("0-500"), Some((0, 500)));
        assert_eq!(super::parse_spec("x"), None);
    }
}
