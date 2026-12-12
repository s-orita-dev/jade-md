//! 処理中の箱（Electron 版の util.js の withBusy・setProgress と、index.html 317〜321 行の #busy-dialog）。
//! 時間のかかる処理（取込の読み込み・フォルダの書き出し）の間、見出しと進み具合の帯を出し、その間の操作を止める。
//! すぐ終わる処理では出さない（150ms たってから出す）

use std::time::Duration;

use gpui::{Animation, AnimationExt, relative};

use super::*;
use crate::i18n::tf;

/// 出すまでの間（util.js の withBusy の setTimeout 150ms）
const SHOW_DELAY: Duration = Duration::from_millis(150);

/// 処理中の箱の中身
pub(super) struct Busy {
    label: &'static str,
    done: usize,
    total: usize,
    /// 出してよいか（始めてから SHOW_DELAY たった）
    shown: bool,
    /// 何回目の処理か（前の処理の遅れて届いた「出す」で、次の処理の箱を早く出さないため）
    seq: u64,
    /// 書き終えた後に待つ読み直しの番号（書いている間は None。reload_to_wait）
    wait_load: Option<u64>,
}

impl Busy {
    /// 箱の文（E2E の状態の出口。app/e2e/areas/export.rs）
    pub(super) fn e2e_label(&self) -> &'static str {
        self.label
    }
}

/// 次の処理の番号（アプリを通して増やすだけ）。前は「今の箱の番号 + 1（箱が無ければ 1）」だったので、箱を閉じた後に
/// 始めた箱が前の番号と重なり、遅れて届いた前の処理の「出す」「終わり」が、次の処理の箱に効くことがあった
pub(super) fn next_busy_seq(last: &mut u64) -> u64 {
    *last += 1;
    *last
}

/// 番号 `seq` の処理が、今の箱（番号 `current`）を閉じてよいか（自分の箱のときだけ）
pub(super) fn owns_busy(current: Option<u64>, seq: u64) -> bool {
    current == Some(seq)
}

/// 書き終えた後に待つ読み直しの番号。`before`・`was_reloading` は書き終える前の「始めた読み直しの数」と「読み直し中か」、
/// `after` は start_loading を呼んだ後の数。読み直し中だったときは、書いた中身はその次の読み直しで読まれる（reload_again）
pub(super) fn reload_to_wait(before: u64, was_reloading: bool, after: u64) -> u64 {
    if was_reloading { before + 1 } else { after }
}

/// 書き終えた箱を閉じてよいか（待つ読み直し `wait` が、終わった読み直し `done` まで来たか）。書いている間（None）は閉じない
pub(super) fn reload_finished(wait: Option<u64>, done: u64) -> bool {
    wait.is_some_and(|w| done >= w)
}

/// 帯を塗る割合（0〜1）。件数が分からない間（`total` が 0）は None で、帯が流れる表示にする（util.js の setProgress）
pub(super) fn busy_fill(done: usize, total: usize) -> Option<f32> {
    // 割合は % に丸める（Math.round((done / total) * 100)）
    (total > 0).then(|| (done as f32 / total as f32 * 100.).round() / 100.)
}

/// 右下の件数（#busy-count）。件数が分からない間は空
pub(super) fn busy_count(done: usize, total: usize) -> String {
    if total > 0 {
        tf!("{done} / {total} 件", done = done, total = total)
    } else {
        String::new()
    }
}

impl JadeApp {
    /// 処理中の箱を始める（util.js の withBusy）。出すのは SHOW_DELAY たってから。終わったら end_busy
    /// 返すのは処理の番号（end_busy_of に渡すと、自分の箱だけを閉じる）
    pub(super) fn begin_busy(&mut self, label: &'static str, cx: &mut Context<Self>) -> u64 {
        let seq = next_busy_seq(&mut self.busy_seq);
        self.busy = Some(Busy {
            label,
            done: 0,
            total: 0,
            shown: false,
            seq,
            wait_load: None,
        });
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SHOW_DELAY).await;
            let _ = this.update(cx, |this, cx| {
                if let Some(b) = &mut this.busy
                    && b.seq == seq
                {
                    b.shown = true;
                    cx.notify();
                }
            });
        })
        .detach();
        seq
    }

    /// 件数の分かる処理の箱。裏の処理が書いた件数を足していく数を返す（0.1 秒ごとに箱へ映す。util.js の setProgress）
    pub(super) fn begin_busy_counted(
        &mut self,
        label: &'static str,
        total: usize,
        cx: &mut Context<Self>,
    ) -> std::sync::Arc<std::sync::atomic::AtomicUsize> {
        self.begin_busy(label, cx);
        let counter = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let Some(b) = &mut self.busy else {
            return counter;
        };
        b.total = total;
        let seq = b.seq;
        let c = counter.clone();
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(100))
                    .await;
                let alive = this
                    .update(cx, |this, cx| match &mut this.busy {
                        Some(b) if b.seq == seq => {
                            b.done = c.load(std::sync::atomic::Ordering::Relaxed);
                            cx.notify();
                            true
                        }
                        _ => false,
                    })
                    .unwrap_or(false);
                if !alive {
                    break;
                }
            }
        })
        .detach();
        counter
    }

    /// 書き終えた箱を、書いた中身の読み直しが終わるまで出したままにする（開いているタブが新しい中身になる前に打たせない。
    /// 「元に戻す」も読み直しの後でないと戻せない）。`before`・`was_reloading` は、書き終えて start_loading を呼ぶ前の
    /// 読み直しの番号と、読み直し中だったか
    pub(super) fn end_busy_after_reload(
        &mut self,
        before: u64,
        was_reloading: bool,
        cx: &mut Context<Self>,
    ) {
        let wait = reload_to_wait(before, was_reloading, self.load_seq);
        match &mut self.busy {
            Some(b) => b.wait_load = Some(wait),
            None => return,
        }
        if reload_finished(Some(wait), self.load_done) {
            self.end_busy(cx);
        }
    }

    /// 読み直し `id` が終わった（loading.rs）。書き終えた箱がそれを待っていれば閉じる
    pub(super) fn reload_done(&mut self, id: u64, cx: &mut Context<Self>) {
        self.load_done = self.load_done.max(id);
        // 書いた後に始めた読み直しが終わったメモは、一覧が追いついたので覚えておかない（open.rs の note_written）
        self.meta_written.retain(|_, (_, seq)| *seq >= id);
        if reload_finished(self.busy.as_ref().and_then(|b| b.wait_load), self.load_done) {
            self.end_busy(cx);
        }
    }

    /// 処理中の箱を閉じる（箱の間に移したフォーカスを本文へ戻す）
    /// 番号 `seq` の処理の箱を閉じる（今の箱が別の処理のものなら閉じない。印刷から戻ったときなど、export_ops.rs）
    pub(super) fn end_busy_of(&mut self, seq: u64, cx: &mut Context<Self>) {
        if owns_busy(self.busy.as_ref().map(|b| b.seq), seq) {
            self.end_busy(cx);
        }
    }

    pub(super) fn end_busy(&mut self, cx: &mut Context<Self>) {
        if self.busy.take().is_some() {
            self.focus_doc = true;
            cx.notify();
        }
    }

    /// 処理中の箱（#busy-dialog。style.css 902〜918 行）: 幅 min(420px, 90vw)、見出し（--fs-ui・下 10px）、
    /// 高さ 6px の帯（地は罫の色・塗りは強調色）、右下の件数（--fs-xs・補助の色）。件数が分からない間は帯の 35% が流れる
    pub(super) fn render_busy(&self) -> Option<AnyElement> {
        let b = self.busy.as_ref()?;
        if !b.shown {
            // 出すまでの 150ms も、押した位置を後ろへ通さない（書いている途中のメモを触らせない）。キーは modals が止める
            return Some(
                div()
                    .id("busy-guard")
                    .absolute()
                    .size_full()
                    .occlude()
                    .into_any_element(),
            );
        }
        let fill = div().absolute().top_0().bottom_0().bg(theme::accent());
        let fill: AnyElement = match busy_fill(b.done, b.total) {
            Some(f) => fill.left_0().w(relative(f)).into_any_element(),
            // translateX(-100%) から 290% まで（帯の幅の 35% の箱を、帯の -35% から 101.5% まで送る）を 1.1 秒で繰り返す
            None => fill
                .w(relative(0.35))
                .with_animation(
                    "busy-flow",
                    Animation::new(Duration::from_millis(1100))
                        .repeat()
                        .with_easing(gpui::ease_in_out),
                    |el, t| el.left(relative(-0.35 + 1.365 * t)),
                )
                .into_any_element(),
        };
        let card = div()
            .occlude()
            .w(relative(0.9))
            .max_w(px(420.))
            .p(px(16.))
            .bg(theme::bg())
            .border_1()
            .border_color(theme::border())
            .rounded(crate::shape::radius_lg())
            .shadow_lg()
            .text_color(theme::text())
            .child(div().mb(px(10.)).text_size(style::fs_ui()).child(b.label))
            .child(
                div()
                    .relative()
                    .h(px(6.))
                    .rounded(crate::shape::radius().min(px(3.)))
                    .bg(theme::border())
                    .overflow_hidden()
                    .child(fill),
            )
            .child(
                div()
                    .mt(px(6.))
                    .min_h(style::fs_xs() * 1.4)
                    .flex()
                    .justify_end()
                    .text_size(style::fs_xs())
                    .text_color(theme::muted())
                    .child(busy_count(b.done, b.total)),
            );
        // 処理の間の操作は止める（モーダルの dialog と同じく、後ろを押せないよう全体を覆う）
        Some(
            div()
                .id("busy-backdrop")
                .absolute()
                .size_full()
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .bg(theme::backdrop())
                .child(card)
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 印刷は、印刷の画面を出す前に箱を閉じ、戻ったときにもう一度閉じる（export_ops.rs）。印刷の画面の間に始まった
    /// 別の処理（取り込み・タグの名前の変更）の箱を、戻ったときの終わりで閉じない（レビューの疑い）
    #[test]
    fn 古い処理の終わりは新しい処理の箱を閉じない() {
        let mut last = 0;
        let print = next_busy_seq(&mut last);
        // 印刷の箱は閉じた（今の箱は無い）。印刷の画面の間に、取り込みの箱が始まる。番号は前の箱と重ならない
        let import = next_busy_seq(&mut last);
        assert_ne!(print, import);
        // 印刷から戻ったときの終わりは、取り込みの箱を閉じない
        assert!(!owns_busy(Some(import), print));
        assert!(owns_busy(Some(import), import));
        assert!(!owns_busy(None, print));
    }

    /// util.js の setProgress: 件数が分かれば「done / total 件」と、その割合まで塗った帯（四捨五入した %）
    /// 書き終えても、その中身を読み直し終えるまで箱を出したままにする（開いているタブが新しい中身になる前に打たせない。
    /// 「元に戻す」も読み直しの後でないと戻せない）
    #[test]
    fn busy_stays_until_reloaded() {
        // 読み直していなかった: 書き終えて始めた読み直し（3 番）を待つ
        assert_eq!(reload_to_wait(2, false, 3), 3);
        // 読み直し中だった（2 番）: 書いた中身はその次（3 番）で読まれる
        assert_eq!(reload_to_wait(2, true, 2), 3);
        // 書いている間は閉じない
        assert!(!reload_finished(None, 5));
        // 待つ読み直しが終わるまで閉じない
        assert!(!reload_finished(Some(3), 2));
        assert!(reload_finished(Some(3), 3));
    }

    #[test]
    fn progress_follows_electron() {
        assert_eq!(busy_fill(3, 10), Some(0.3));
        assert_eq!(busy_fill(2, 3), Some(0.67));
        assert_eq!(busy_count(3, 10), "3 / 10 件");
        assert_eq!(busy_fill(0, 0), None);
        assert_eq!(busy_count(0, 0), "");
    }
}
