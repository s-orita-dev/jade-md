//! 戻る・進む（Alt+← / Alt+→）の履歴（GPUI に依存しない部分）。Electron 版の navhist.js と同じ決まり:
//! - 記録するのは、メモを切り替えたときと、同じメモの中で離れた位置へ飛んだとき（アウトライン・検索の結果・脚注など）
//! - 位置は文字の位置で持つ。その後の編集でずれても、使う側で本文の長さに収める

/// 履歴の 1 か所（メモの仮想パスと、本文の位置（バイト））
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Loc {
    pub file: String,
    pub pos: usize,
}

/// 見た場所の履歴（新しいものが末尾）
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct NavHistory {
    back: Vec<Loc>,
    forward: Vec<Loc>,
}

/// 覚えておく数
const MAX: usize = 50;
/// 同じメモで、これより近い行への移動は記録しない
const NEAR_LINES: usize = 10;

impl NavHistory {
    /// 移動する直前に呼ぶ: `from`（今の場所）を戻る先として覚える。進む履歴は消す。
    /// `to`（移動先）が同じメモの近い位置なら記録しない。
    /// `line` は、今開いているメモの中の場所ならその行の番号を返す（ほかのメモなら None）
    pub fn record(&mut self, from: Loc, to: Option<&Loc>, line: impl Fn(&Loc) -> Option<usize>) {
        let near = |a: &Loc, b: &Loc| {
            a.file == b.file
                && match (line(a), line(b)) {
                    (Some(x), Some(y)) => x.abs_diff(y) < NEAR_LINES,
                    // 開いていないメモの中どうしは、行を比べられないので近いとみなす（Electron 版と同じ）
                    _ => true,
                }
        };
        if from.file.is_empty() || to.is_some_and(|t| near(&from, t)) {
            return;
        }
        // 同じ場所が続かないように、新しい方で置き換える
        if self.back.last().is_some_and(|l| near(l, &from)) {
            self.back.pop();
        }
        self.back.push(from);
        if self.back.len() > MAX {
            self.back.remove(0);
        }
        self.forward.clear();
    }

    /// 戻る（`back`）・進む。`here` は今の場所。行き先は `alive`（まだ開けるか）なものまで飛ばす。
    /// 行き先が無ければ何もしない
    pub fn step(
        &mut self,
        back: bool,
        here: Option<Loc>,
        alive: impl Fn(&Loc) -> bool,
    ) -> Option<Loc> {
        let (from, to) = if back {
            (&mut self.back, &mut self.forward)
        } else {
            (&mut self.forward, &mut self.back)
        };
        loop {
            let loc = from.pop()?;
            if alive(&loc) {
                to.extend(here.filter(|h| !h.file.is_empty()));
                return Some(loc);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(file: &str, pos: usize) -> Loc {
        Loc {
            file: file.into(),
            pos,
        }
    }

    /// 1 行 10 バイトのメモ `a` を開いているとして、行の番号を返す
    fn lines_of_a(l: &Loc) -> Option<usize> {
        (l.file == "a").then_some(l.pos / 10)
    }

    #[test]
    fn back_and_forward_keep_the_position() {
        let mut h = NavHistory::default();
        h.record(at("a", 35), Some(&at("b", 0)), lines_of_a);
        h.record(at("b", 7), Some(&at("c", 0)), lines_of_a);
        let all = |_: &Loc| true;
        assert_eq!(h.step(true, Some(at("c", 3)), all), Some(at("b", 7)));
        assert_eq!(h.step(true, Some(at("b", 7)), all), Some(at("a", 35)));
        assert_eq!(h.step(true, Some(at("a", 35)), all), None);
        assert_eq!(h.step(false, Some(at("a", 35)), all), Some(at("b", 7)));
        assert_eq!(h.step(false, Some(at("b", 7)), all), Some(at("c", 3)));
        // 別の所へ移ると、進む履歴は消える
        h.step(true, Some(at("c", 3)), all);
        h.record(at("b", 7), Some(&at("d", 0)), lines_of_a);
        assert_eq!(h.step(false, Some(at("d", 0)), all), None);
    }

    #[test]
    fn far_jumps_in_the_same_memo_are_recorded() {
        let mut h = NavHistory::default();
        // 10 行以上離れた所へ（アウトライン・脚注など）
        h.record(at("a", 5), Some(&at("a", 250)), lines_of_a);
        // 近い所へは記録しない
        h.record(at("a", 250), Some(&at("a", 300)), lines_of_a);
        let all = |_: &Loc| true;
        assert_eq!(h.step(true, Some(at("a", 300)), all), Some(at("a", 5)));
        assert_eq!(h.step(true, Some(at("a", 5)), all), None);
    }

    #[test]
    fn same_place_is_not_stacked_and_dead_places_are_skipped() {
        let mut h = NavHistory::default();
        h.record(at("x", 0), Some(&at("a", 0)), lines_of_a);
        h.record(at("a", 12), Some(&at("b", 0)), lines_of_a);
        // 同じメモの近い所が続けば、新しい方だけ残す
        h.record(at("a", 30), Some(&at("c", 0)), lines_of_a);
        h.record(at("", 0), Some(&at("d", 0)), lines_of_a);
        // 消えたメモ（x 以外）は飛ばす
        let alive = |l: &Loc| l.file != "a";
        assert_eq!(h.step(true, Some(at("c", 0)), alive), Some(at("x", 0)));
        assert_eq!(h.step(true, None, alive), None);
    }
}
