//! 行単位の差分（履歴・取込・ほかのアプリでの更新の、左右 2 列の差分の画面に使う）。
//! Electron 版の renderer/diff.js の lineDiff と同じく、最長共通部分列（LCS）で求め、同じ行どうしを横に並べる

/// 左右 2 列の差分の 1 行。片側にしか無い行は、反対側が `None`（空欄）
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffRow<'a> {
    pub left: Option<&'a str>,
    pub right: Option<&'a str>,
    /// 左右が同じ行
    pub same: bool,
}

/// LCS の表の大きさの上限（行数の積）。表は u16 で持つ（積がこれ以下なら、短い側は 4000 行以下で、
/// LCS の長さも 4000 以下に収まる）ので、32 MB ほどになる
const MAX_CELLS: usize = 16_000_000;

/// `old`（左）と `new`（右）を、同じ行どうしが横に並ぶ行のリストにする（diff.js 6〜34 行の lineDiff）。
///   行は `\n` で分ける（`\r` は行の字に残り、末尾の改行の後ろは空の 1 行になる）。
///   続けて消えた行と増えた行は、上から順に対にして並べ、余った側は空欄にする
pub fn side_by_side<'a>(old: &'a str, new: &'a str) -> Vec<DiffRow<'a>> {
    let a: Vec<&str> = old.split('\n').collect();
    let b: Vec<&str> = new.split('\n').collect();
    // 先頭の同じ行は、表を作らずに先に除く。diff.js も同じ行は必ずその場で対にするので、答えは変わらない
    let head = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let (ra, rb) = (&a[head..], &b[head..]);
    // 末尾の同じ行も除くと、同点のときの選び方が diff.js と変わることがある（"x\na" と "a\ny\na" など）。
    // そのため、表が上限を超えるときだけ除く
    let tail = if ra.len().saturating_mul(rb.len()) > MAX_CELLS {
        ra.iter()
            .rev()
            .zip(rb.iter().rev())
            .take_while(|(x, y)| x == y)
            .count()
    } else {
        0
    };
    let (ma, mb) = (&ra[..ra.len() - tail], &rb[..rb.len() - tail]);
    let same = |t: &'a str| DiffRow {
        left: Some(t),
        right: Some(t),
        same: true,
    };
    let mut rows: Vec<DiffRow<'a>> = a[..head].iter().map(|t| same(t)).collect();
    let (mut dels, mut adds): (Vec<&str>, Vec<&str>) = (Vec::new(), Vec::new());
    let flush = |rows: &mut Vec<DiffRow<'a>>, dels: &mut Vec<&'a str>, adds: &mut Vec<&'a str>| {
        for k in 0..dels.len().max(adds.len()) {
            rows.push(DiffRow {
                left: dels.get(k).copied(),
                right: adds.get(k).copied(),
                same: false,
            });
        }
        dels.clear();
        adds.clear();
    };
    let (n, m) = (ma.len(), mb.len());
    if n.saturating_mul(m) > MAX_CELLS {
        // それでも大きすぎるときは、間を全部「消した行・増えた行」にする（時間と記憶を使いすぎないため）
        dels.extend_from_slice(ma);
        adds.extend_from_slice(mb);
    } else {
        // dp[i][j]: ma[i..] と mb[j..] の共通部分列の長さ
        let mut dp = vec![0u16; (n + 1) * (m + 1)];
        let at = |i: usize, j: usize| i * (m + 1) + j;
        for i in (0..n).rev() {
            for j in (0..m).rev() {
                dp[at(i, j)] = if ma[i] == mb[j] {
                    dp[at(i + 1, j + 1)] + 1
                } else {
                    dp[at(i + 1, j)].max(dp[at(i, j + 1)])
                };
            }
        }
        let (mut i, mut j) = (0, 0);
        while i < n || j < m {
            if i < n && j < m && ma[i] == mb[j] {
                flush(&mut rows, &mut dels, &mut adds);
                rows.push(same(ma[i]));
                i += 1;
                j += 1;
            } else if j >= m || (i < n && dp[at(i + 1, j)] >= dp[at(i, j + 1)]) {
                // 同点のときは消す行を先に取る（diff.js 29 行）
                dels.push(ma[i]);
                i += 1;
            } else {
                adds.push(mb[j]);
                j += 1;
            }
        }
    }
    flush(&mut rows, &mut dels, &mut adds);
    rows.extend(ra[ra.len() - tail..].iter().map(|t| same(t)));
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row<'a>(left: Option<&'a str>, right: Option<&'a str>, same: bool) -> DiffRow<'a> {
        DiffRow { left, right, same }
    }

    #[test]
    fn pairs_changed_lines_side_by_side() {
        // 書き換えた行は左右に並び、増えただけの行は左が空欄になる
        assert_eq!(
            side_by_side("a\nb\nc\nd", "a\nB\nc\nd\ne"),
            vec![
                row(Some("a"), Some("a"), true),
                row(Some("b"), Some("B"), false),
                row(Some("c"), Some("c"), true),
                row(Some("d"), Some("d"), true),
                row(None, Some("e"), false),
            ]
        );
        // 消えた行が増えた行より多いと、余った分の右が空欄になる
        assert_eq!(
            side_by_side("x\ny\nz", "X"),
            vec![
                row(Some("x"), Some("X"), false),
                row(Some("y"), None, false),
                row(Some("z"), None, false),
            ]
        );
    }

    /// 左右 2 列の差分を（左, 右, 同じ行か）の並びにする
    fn cells<'a>(old: &'a str, new: &'a str) -> Vec<(Option<&'a str>, Option<&'a str>, bool)> {
        side_by_side(old, new)
            .into_iter()
            .map(|r| (r.left, r.right, r.same))
            .collect()
    }

    // 下の 4 つの答えは、Electron 版の renderer/diff.js の lineDiff を Node で動かして得たもの

    #[test]
    fn prefers_removed_line_on_a_tie_like_electron() {
        // 同点のときは、消す行を先に取る（diff.js の dp[i + 1][j] >= dp[i][j + 1]）
        assert_eq!(
            cells("a\nb", "b\na"),
            vec![
                (Some("a"), None, false),
                (Some("b"), Some("b"), true),
                (None, Some("a"), false)
            ]
        );
        assert_eq!(
            cells("x\na", "a\ny\na"),
            vec![
                (Some("x"), None, false),
                (Some("a"), Some("a"), true),
                (None, Some("y"), false),
                (None, Some("a"), false),
            ]
        );
    }

    #[test]
    fn trailing_newline_is_an_empty_last_line() {
        // 行は \n で分ける（diff.js の split('\n')）。末尾の改行の後ろは、空の 1 行になる
        assert_eq!(
            cells("a\n", "a"),
            vec![(Some("a"), Some("a"), true), (Some(""), None, false)]
        );
    }

    #[test]
    fn carriage_return_stays_in_the_line() {
        // \r は行の字に残るので、CRLF と LF の行は違う行になる
        assert_eq!(
            cells("a\r\nb", "a\nb"),
            vec![
                (Some("a\r"), Some("a"), false),
                (Some("b"), Some("b"), true)
            ]
        );
    }

    #[test]
    fn empty_body_is_one_empty_line() {
        // 空の本文も 1 行（空の行）として比べる。左は斜線の埋めではなく、空の赤い欄になる
        assert_eq!(cells("", "a"), vec![(Some(""), Some("a"), false)]);
        assert_eq!(cells("", ""), vec![(Some(""), Some(""), true)]);
    }

    #[test]
    fn long_memo_with_far_apart_changes_keeps_the_same_lines_same() {
        // 3000 行のメモで 10 行目と 2990 行目だけを変えると、違う行は 2 行だけ
        let old: Vec<String> = (0..3000).map(|i| format!("line {i}")).collect();
        let mut new = old.clone();
        new[9] = "changed 10".into();
        new[2989] = "changed 2990".into();
        let (old, new) = (old.join("\n"), new.join("\n"));
        let rows = side_by_side(&old, &new);
        assert_eq!(rows.len(), 3000);
        assert_eq!(rows.iter().filter(|r| !r.same).count(), 2);
        assert_eq!(rows[9].left, Some("line 9"));
        assert_eq!(rows[9].right, Some("changed 10"));
    }

    // ---- 性質（Electron 版の test/renderer/properties.js の「行の差分」。docs/parity-random.md） ----

    /// 少ない種類の行から作る本文（同じ行が何度も出るようにする。対応付けが難しくなる）
    fn few_lines(r: &mut crate::seeded::Rng) -> String {
        (0..r.below(13))
            .map(|_| *r.pick(&["a", "b", "c", "", "あ"]))
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn 左の列から変更前_右の列から変更後を組み立て直せ_同じ行の印は左右が等しい行だけ() {
        crate::seeded::for_each_seed(0, 1000, |r| {
            let (old, new) = (few_lines(r), few_lines(r));
            let rows = side_by_side(&old, &new);
            let left: Vec<&str> = rows.iter().filter_map(|x| x.left).collect();
            let right: Vec<&str> = rows.iter().filter_map(|x| x.right).collect();
            let ok = left.join("\n") == old
                && right.join("\n") == new
                && rows.iter().all(|x| !x.same || x.left == x.right);
            ok.then_some(())
                .ok_or(format!("{old:?} → {new:?} が {rows:?} になった"))
        });
    }

    #[test]
    fn 同じ本文どうしでは_すべての行が同じ行になる() {
        crate::seeded::for_each_seed(0, 300, |r| {
            let t = few_lines(r);
            side_by_side(&t, &t)
                .iter()
                .all(|x| x.same)
                .then_some(())
                .ok_or(format!("{t:?} どうしで同じでない行がある"))
        });
    }
}
