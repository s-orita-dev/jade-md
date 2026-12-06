//! 設定の選択欄のキーの動き（Electron 版の `<select>` と同じ）。
//!
//! - 閉じているとき: ↑↓ で値を 1 つ前・後ろへ（開かずに。端で止まる）。Home・End で最初・最後。Space・Enter・Alt+↓ で一覧を開く
//! - 開いているとき: ↑↓・Home・End で選びを動かし、Enter・Space で決めて閉じる。Esc は閉じるだけ（値は変えない）
//! - 見出しの行（フォントの系統など）は選べないので飛ばす

/// キーを押したときにすること
#[derive(Debug, PartialEq, Eq)]
pub enum SelectAct {
    /// 値をこの選択肢にする（閉じたまま）
    Set(usize),
    /// 一覧を開く
    Open,
    /// 一覧を閉じる（値は変えない）
    Close,
    /// 開いた一覧の選びを、この選択肢に動かす
    Cursor(usize),
    /// この選択肢に決めて閉じる
    Pick(usize),
    /// 何もしない（ほかの受け手に渡す）
    Ignore,
}

/// `key` は押したキー（GPUI の名前）、`open` は一覧を開いているか、`at` は今の値（開いていれば選び）の位置、
/// `selectable` は選択肢ごとの選べるか（見出しの行は false）
pub fn select_key(key: &str, alt: bool, open: bool, at: usize, selectable: &[bool]) -> SelectAct {
    let ok = |i: &usize| selectable.get(*i).copied().unwrap_or(false);
    let next = (at + 1..selectable.len()).find(ok);
    let prev = (0..at.min(selectable.len())).rev().find(ok);
    let first = (0..selectable.len()).find(ok);
    let last = (0..selectable.len()).rev().find(ok);
    // 動く先（今と同じ所・無いなら何もしない。端で止まる）
    let target = match key {
        "down" => next,
        "up" => prev,
        "home" => first.filter(|&i| i != at),
        "end" => last.filter(|&i| i != at),
        _ => None,
    };
    match (open, key) {
        (false, "space" | "enter") => SelectAct::Open,
        (false, "down") if alt => SelectAct::Open,
        (true, "enter" | "space") => SelectAct::Pick(at),
        (true, "escape") => SelectAct::Close,
        (false, _) => target.map_or(SelectAct::Ignore, SelectAct::Set),
        (true, _) => target.map_or(SelectAct::Ignore, SelectAct::Cursor),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // 0: 見出し、1〜3: 選べる、4: 見出し、5: 選べる
    const ROWS: [bool; 6] = [false, true, true, true, false, true];

    #[test]
    fn 閉じているときは上下で値が変わり端で止まる() {
        assert_eq!(
            select_key("down", false, false, 1, &ROWS),
            SelectAct::Set(2)
        );
        // 見出しの行は飛ばす
        assert_eq!(
            select_key("down", false, false, 3, &ROWS),
            SelectAct::Set(5)
        );
        assert_eq!(select_key("up", false, false, 5, &ROWS), SelectAct::Set(3));
        // 端で止まる
        assert_eq!(
            select_key("down", false, false, 5, &ROWS),
            SelectAct::Ignore
        );
        assert_eq!(select_key("up", false, false, 1, &ROWS), SelectAct::Ignore);
        assert_eq!(
            select_key("home", false, false, 3, &ROWS),
            SelectAct::Set(1)
        );
        assert_eq!(select_key("end", false, false, 1, &ROWS), SelectAct::Set(5));
    }

    #[test]
    fn 開くキー() {
        for k in ["space", "enter"] {
            assert_eq!(
                select_key(k, false, false, 1, &ROWS),
                SelectAct::Open,
                "{k}"
            );
        }
        assert_eq!(select_key("down", true, false, 1, &ROWS), SelectAct::Open);
    }

    #[test]
    fn 開いているときは選びを動かして決める() {
        assert_eq!(
            select_key("down", false, true, 1, &ROWS),
            SelectAct::Cursor(2)
        );
        assert_eq!(
            select_key("up", false, true, 2, &ROWS),
            SelectAct::Cursor(1)
        );
        assert_eq!(select_key("down", false, true, 5, &ROWS), SelectAct::Ignore);
        assert_eq!(
            select_key("end", false, true, 1, &ROWS),
            SelectAct::Cursor(5)
        );
        assert_eq!(
            select_key("enter", false, true, 3, &ROWS),
            SelectAct::Pick(3)
        );
        assert_eq!(
            select_key("space", false, true, 3, &ROWS),
            SelectAct::Pick(3)
        );
        // Esc は閉じるだけ（値は変えない）
        assert_eq!(
            select_key("escape", false, true, 3, &ROWS),
            SelectAct::Close
        );
        // 字などは、ほかの受け手へ
        assert_eq!(select_key("a", false, true, 3, &ROWS), SelectAct::Ignore);
    }
}
