//! 編集欄の保存を、画面のスレッドの外で書く間の印（R162 の 3）。
//!
//! - 書いている版（writing）: 書き終えたとき、この版と今の版が同じときだけ保存済みにする（書いている間に打った字は未保存のまま）
//! - 止めている（held）: ステータス・タグの書き込みが、同じメモのファイルを書いている間は、保存を始めない
//!   （その書き込みで基準の更新日時が変わるので、終わってから新しい基準で書く。食い違いと取り違えないため）
//! - 保存待ち（again）: 書いている・止めている間に頼まれた保存。最後の 1 つにまとめ、書き終えた後に、最新の本文で 1 回書く
//! - 待つ人（waiters）: タブを閉じる・書き留め窓など、書き終えてから続きを行う人。書くのも止めるのも保存待ちも無くなったら知らせる

/// 保存の頼み
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Req {
    /// ほかのアプリでの更新があっても上書きする（Ctrl+Shift+S・食い違いの「上書きする」）
    pub force: bool,
    /// 自動保存（知らせの文を「自動保存しました」にする）
    pub auto: bool,
}

impl Req {
    /// 2 つの頼みを 1 つにまとめる。上書きはどちらかが頼めば上書き、手での保存が 1 つでもあれば手での保存
    fn merge(self, later: Req) -> Req {
        Req {
            force: self.force || later.force,
            auto: self.auto && later.auto,
        }
    }
}

/// 保存のスレッドが書き終えたもの
#[derive(Clone, Debug)]
pub struct Written {
    /// 書いたファイルの道（新しいメモは、書く時に決めた名前）
    pub path: std::path::PathBuf,
    /// 書いた本文
    pub text: String,
}

/// 頼んだ保存を、今始めるか、後に回したか
#[derive(Debug, PartialEq, Eq)]
pub enum Start {
    Now(Req),
    Queued,
}

#[derive(Default)]
pub struct SaveState {
    writing: Option<u64>,
    held: bool,
    again: Option<Req>,
    /// 今の・最後に始めた保存が自動保存か
    auto: bool,
    waiters: Vec<futures::channel::oneshot::Sender<()>>,
    /// 保存のスレッドが最後に書き終えたもの（版・道・本文）。画面のスレッドが書き終わりを受け取る前に、アプリを終えるときに読む
    /// （終えるときは画面のスレッドで保存を待つので、書き終わりの知らせ（finish_save）が届かない。下書き・タブに使う）
    written: std::sync::Arc<std::sync::Mutex<Option<Written>>>,
    /// 書いている間の読み直しを、当てずに捨てたか（書き終えた後に読み直す）
    missed_reload: bool,
    /// 書いている・止めている印が付いた時刻（印が全部落ちたら None。E2E の状態で、いつまでも落ちない印を見つける）
    busy_since: Option<std::time::Instant>,
}

impl SaveState {
    /// 保存を頼む。書いている・止めている間なら保存待ちにまとめる
    pub fn request(&mut self, req: Req) -> Start {
        if self.busy() {
            self.again = Some(self.again.map_or(req, |a| a.merge(req)));
            Start::Queued
        } else {
            Start::Now(req)
        }
    }

    /// 書き始めた（`version` は写した本文の版）
    pub fn begin(&mut self, version: u64, req: Req) {
        self.writing = Some(version);
        self.auto = req.auto;
        self.busy_since.get_or_insert_with(std::time::Instant::now);
    }

    /// 書かずに終わった保存（読めないファイルなど）の、知らせの種類だけを覚える
    pub fn note_kind(&mut self, req: Req) {
        self.auto = req.auto;
    }

    /// 書き終えた。書いていた版と、続けて書く保存待ち（止めている間は返さない）
    pub fn finish(&mut self) -> (Option<u64>, Option<Req>) {
        let version = self.writing.take();
        let again = if self.held { None } else { self.again.take() };
        (version, again)
    }

    /// ほかの書き込みが終わるまで、保存を始めない
    pub fn hold(&mut self) {
        self.held = true;
        self.busy_since.get_or_insert_with(std::time::Instant::now);
    }

    /// ほかの書き込みが終わった。続けて書く保存待ち（書いている間は返さない）
    pub fn release(&mut self) -> Option<Req> {
        self.held = false;
        if self.writing.is_some() {
            None
        } else {
            self.again.take()
        }
    }

    /// 書いているか・止めているか
    pub fn busy(&self) -> bool {
        self.writing.is_some() || self.held
    }

    /// E2E の状態に出す: 書いているか・止めているか・保存待ちがあるか・印が付いてからの時間（ms）
    pub fn e2e(&self) -> (bool, bool, bool, Option<u128>) {
        (
            self.writing.is_some(),
            self.held,
            self.again.is_some(),
            self.busy_since.map(|t| t.elapsed().as_millis()),
        )
    }

    /// 今の・最後に始めた保存が自動保存か
    pub fn auto(&self) -> bool {
        self.auto
    }

    /// 保存のスレッドが、書き終えたものを書き込む先
    pub fn written_flag(&self) -> std::sync::Arc<std::sync::Mutex<Option<Written>>> {
        self.written.clone()
    }

    /// 書いている間の読み直しを、当てずに捨てた
    pub fn miss_reload(&mut self) {
        self.missed_reload = true;
    }

    /// 捨てた読み直しがあったか（あれば忘れる）
    pub fn take_missed_reload(&mut self) -> bool {
        std::mem::take(&mut self.missed_reload)
    }

    /// 保存のスレッドが最後に書き終えたもの
    pub fn written(&self) -> Option<Written> {
        self.written
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// 書き終えるのを待つ（書いていなければ None）
    pub fn wait(&mut self) -> Option<futures::channel::oneshot::Receiver<()>> {
        if !self.busy() {
            return None;
        }
        let (tx, rx) = futures::channel::oneshot::channel();
        self.waiters.push(tx);
        Some(rx)
    }

    /// 書くのも止めるのも無くなっていたら、待つ人に知らせる。知らせたら true
    pub fn settle(&mut self) -> bool {
        if self.busy() {
            return false;
        }
        self.busy_since = None;
        for w in self.waiters.drain(..) {
            let _ = w.send(());
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HAND: Req = Req {
        force: false,
        auto: false,
    };
    const AUTO: Req = Req {
        force: false,
        auto: true,
    };

    #[test]
    fn 書いている間の保存は_1_つにまとめ_書き終えたら返す() {
        let mut s = SaveState::default();
        assert_eq!(s.request(AUTO), Start::Now(AUTO));
        s.begin(3, AUTO);
        assert_eq!(s.request(AUTO), Start::Queued);
        assert_eq!(s.request(HAND), Start::Queued);
        assert_eq!(s.request(AUTO), Start::Queued);
        // 手での保存が 1 つでもあれば手での保存
        assert_eq!(s.finish(), (Some(3), Some(HAND)));
        assert_eq!(s.finish(), (None, None));
    }

    #[test]
    fn 止めている間は始めず_放したら返す() {
        let mut s = SaveState::default();
        s.hold();
        assert_eq!(s.request(HAND), Start::Queued);
        assert!(s.busy());
        assert_eq!(s.release(), Some(HAND));
        assert!(!s.busy());
    }

    #[test]
    fn 書いている間に止めて放しても_保存待ちは書き終えるまで返さない() {
        let mut s = SaveState::default();
        s.begin(1, HAND);
        s.hold();
        assert_eq!(s.request(HAND), Start::Queued);
        assert_eq!(s.release(), None);
        assert_eq!(s.finish(), (Some(1), Some(HAND)));
    }

    #[test]
    fn 待つ人には_何も無くなってから知らせる() {
        let mut s = SaveState::default();
        assert!(s.wait().is_none());
        s.begin(1, HAND);
        let mut rx = s.wait().unwrap();
        assert!(!s.settle());
        assert!(rx.try_recv().unwrap().is_none());
        s.finish();
        assert!(s.settle());
        assert_eq!(rx.try_recv().unwrap(), Some(()));
    }
}
