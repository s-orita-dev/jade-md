//! 画面のスレッドの仕事の区間の記録（E2E のときだけ。R162）。止まりの計器（app/e2e/mod.rs の stall）が、一番長い止まりの
//! 間に画面のスレッドでしていた仕事（区間の名前・入れ子の深さ・時間）を出すのに使う。
//! 記録は GPUI の中にある（vendor/gpui の e2e.rs）。GPUI の中の区間（1 コマを作る・画面に送る・入力を配る）と同じ記録・
//! 同じ入れ子に入れるため。ふだん（E2E でない）は enable を呼ばないので、span は何も記録しない

pub use gpui::{e2e_enable_spans as enable, e2e_span as span, e2e_spans_between as spans_between};

#[cfg(test)]
mod tests {
    #[test]
    fn 入れ子の区間は深さと時間を残し_1ms_未満は出さない() {
        std::thread::spawn(|| {
            let from = std::time::Instant::now();
            // 始める前の区間は残らない
            drop(super::span("始める前"));
            super::enable();
            {
                let _outer = super::span("外");
                std::thread::sleep(std::time::Duration::from_millis(3));
                let _inner = super::span("中");
                std::thread::sleep(std::time::Duration::from_millis(3));
            }
            drop(super::span("短い"));
            let got: Vec<(&str, usize)> = super::spans_between(from, std::time::Instant::now())
                .iter()
                .map(|s| (s.name, s.depth))
                .collect();
            assert_eq!(got, vec![("外", 0), ("中", 1)]);
        })
        .join()
        .unwrap();
    }
}
