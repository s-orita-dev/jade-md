//! お知らせ（画面下のトースト）が消えるまでの時間。Electron 版 renderer/dialogs.js の notify と同じ規則:
//! - ふつう: 6 秒
//! - ボタン付き（「元に戻す」など）: 10 秒（押す余裕を少し長めに取る）
//! - エラー: 閉じるまで残す
//!
//! お知らせは `notify` で出す（ふつうの扱い）。エラーは `notify_error`、ボタン付きは `notify_button`・`set_undo` で出す。
//! `self.notice` に直に書かない（出すのも閉じるのも。この外で書くと、テストの notice_is_written_only_through_notify が止める）。
//! 後から出たお知らせは、前のお知らせを消さずに、その下に重ねて出す（最大 4 件。古いものから消す）。
//! 出す口の中で、前のお知らせの時間を数え始めてから入れ替えるので、1 回の処理の中で続けて出しても、前のお知らせは
//! 重ねて残る（出す側は順番を気にしなくてよい）。消える時間の時計は、描くときに動かす（`cx` が要るため）。

use super::*;
use crate::i18n::{tf, tr};
use std::time::Duration;

/// 前回までの起動のエラーの知らせ（Electron 版の errorlog.js の notifyPreviousErrors）。「ログを開く」を付ける
const PREVIOUS_ERRORS: &str = crate::i18n::n_("前回までの起動で、予期しないエラーが記録されました");

pub(super) fn previous_errors_text(count: usize) -> String {
    tf!(
        "{head}（{count}件）。不具合の手がかりになるので、困っていることがあれば、ログを開発者に送ってください。",
        head = tr(PREVIOUS_ERRORS),
        count = count
    )
}

const INFO_LIFETIME: Duration = Duration::from_millis(6000);
const ACTION_LIFETIME: Duration = Duration::from_millis(10000);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum NoticeKind {
    Info,
    /// ボタン付き
    Action,
    /// 閉じるまで残す
    Error,
}

impl NoticeKind {
    fn lifetime(self) -> Option<Duration> {
        match self {
            NoticeKind::Info => Some(INFO_LIFETIME),
            NoticeKind::Action => Some(ACTION_LIFETIME),
            NoticeKind::Error => None,
        }
    }
}

/// お知らせに付けるボタン（「元に戻す」のほか）。Electron 版の toast の action
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) enum NoticeButton {
    /// 閲覧専用を解く。お知らせを出したときのタブ（編集欄）を持つ。押すまでに別のメモを開いても、そのタブの鍵を
    /// 切り替える（Electron 版の lock.js 92 行の run: () => toggleLock(key)）
    Unlock(gpui::WeakEntity<Editor>),
    /// 共有モードを終える
    StopShare,
    /// 用意した新しい版で起動し直す
    RestartForUpdate,
}

impl NoticeButton {
    pub(super) fn label(&self) -> &'static str {
        match self {
            NoticeButton::Unlock(_) => tr("編集できるようにする"),
            NoticeButton::StopShare => tr("共有モードを終了"),
            NoticeButton::RestartForUpdate => tr("今すぐ再起動"),
        }
    }
}

/// 閲覧専用のタブで打とうとしたときのお知らせとボタン（Electron 版の lock.js の notifyLocked）。
/// 共有モードの間は、共有モードを終えるボタンにする。本文を編集できる設定（`edit_body`）でここに来るのは、
/// 共有前から閲覧専用にしてあったタブ（共有中は解除できない）。`editor` は打とうとしたタブ（「編集できるようにする」が鍵を外すタブ）
pub(super) fn locked_notice(
    sharing: bool,
    edit_body: bool,
    editor: gpui::WeakEntity<Editor>,
) -> (&'static str, NoticeButton) {
    if sharing && edit_body {
        (
            tr(
                "このタブは閲覧専用です（共有モード中は解除できません。F5 で共有モードを終了します）",
            ),
            NoticeButton::StopShare,
        )
    } else if sharing {
        (
            tr("共有モード中は編集できません（F5 で共有モードを終了します）"),
            NoticeButton::StopShare,
        )
    } else {
        (
            tr(
                "このタブは閲覧専用です（ペイン右上の鍵ボタンか Ctrl+Shift+E で編集できるようにします）",
            ),
            NoticeButton::Unlock(editor),
        )
    }
}

/// 同時に出すお知らせの数（古いものから消す。dialogs.js 60 行の MAX_TOASTS）
const MAX_TOASTS: usize = 4;

/// 後から出たお知らせの上に、重ねて残しているお知らせ 1 件
#[derive(Clone, Debug, PartialEq)]
pub(super) struct OlderToast {
    /// 出したときの番号（消える時間を数えている印。描く箱の名前にも使う）
    pub seq: u64,
    pub text: String,
    pub kind: NoticeKind,
}

impl OlderToast {
    /// 閉じるボタンを出すか（Electron 版と同じく、エラーとボタン付きのときだけ）
    pub(super) fn closable(&self) -> bool {
        matches!(self.kind, NoticeKind::Action | NoticeKind::Error)
    }
}

#[derive(Default)]
pub(super) struct NoticeClock {
    /// 時間を数え始めたお知らせ（これと違う文が出たら、数え直す）
    armed: Option<String>,
    /// 数え始めるたびに増やす（前のお知らせの時間で、新しいお知らせを消さないため）
    seq: u64,
    /// 種類を指定して出したお知らせ（文が変われば、もう効かない）
    marked: Option<(String, NoticeKind)>,
    /// 今出ているお知らせの種類（閉じたら None。None のときは、次のお知らせで重ねて残さない）
    current: Option<NoticeKind>,
    /// 後から出たお知らせで入れ替わった、前のお知らせ（古い順）。Electron 版の notify は、お知らせを
    /// 1 件ずつ #toast に足して下から積み、それぞれの時間で消す（dialogs.js 99〜135 行）。
    /// 今のお知らせ（`JadeApp::notice`）は、いちばん下に出る
    older: Vec<OlderToast>,
    /// 時間を数え始めたが、まだ時計を動かしていないお知らせ（番号と、消すまでの時間）。描くときに動かす
    timers: Vec<(u64, Duration)>,
}

impl NoticeClock {
    /// 今のお知らせが新しく出たものなら、その番号と消すまでの時間を返す（エラーなら None）
    fn arm(&mut self, notice: Option<&str>, has_action: bool) -> Option<(u64, Duration)> {
        if self.armed.as_deref() == notice {
            return None;
        }
        // 出ていたお知らせが、閉じる前に別のお知らせで入れ替わった: その上に重ねて残す（閉じて無くなったときは残さない）
        if let (Some(kind), Some(_)) = (self.current, notice)
            && let Some(text) = self.armed.take()
        {
            self.older.push(OlderToast {
                seq: self.seq,
                text,
                kind,
            });
        }
        if let Some(text) = notice {
            // 同じ文のお知らせは 1 つだけにする（描く箱の名前が文から決まるため）。新しく出た方を残す
            self.older.retain(|t| t.text != text);
            // 今のお知らせと合わせて MAX_TOASTS 件まで（dialogs.js 133 行）
            let over = (self.older.len() + 1).saturating_sub(MAX_TOASTS);
            self.older.drain(..over);
        }
        self.armed = notice.map(str::to_owned);
        self.seq += 1;
        self.current = notice.map(|text| match &self.marked {
            Some((t, k)) if t == text => *k,
            _ if has_action => NoticeKind::Action,
            _ => NoticeKind::Info,
        });
        self.current?.lifetime().map(|d| (self.seq, d))
    }

    /// ほかの箱（`reserved` 件。読み込みの問題の箱）と合わせて MAX_TOASTS 件を超える分を、古いものから消す
    fn trim(&mut self, reserved: usize) {
        let over = (self.older.len() + usize::from(self.current.is_some()) + reserved)
            .saturating_sub(MAX_TOASTS)
            .min(self.older.len());
        self.older.drain(..over);
    }

    /// 今のお知らせの番号（描く箱の名前に使う）
    pub(super) fn current_seq(&self) -> u64 {
        self.seq
    }

    /// 重ねて残しているお知らせ（古い順）
    pub(super) fn older(&self) -> &[OlderToast] {
        &self.older
    }

    /// 出ているお知らせの文（重ねて残しているものと、今のもの）
    fn shown(&self) -> Vec<&str> {
        let mut out: Vec<&str> = self.older.iter().map(|t| t.text.as_str()).collect();
        if self.current.is_some() {
            out.extend(self.armed.as_deref());
        }
        out
    }

    /// E2E（app/e2e/areas/drafts.rs）が読む、今出ているエラーのお知らせ（Electron 版の .toast-item.error）。
    /// 重ねて残しているものと、今のお知らせがエラーならその文
    pub(super) fn e2e_errors(&self) -> Vec<String> {
        let mut out: Vec<String> = self
            .older
            .iter()
            .filter(|t| t.kind == NoticeKind::Error)
            .map(|t| t.text.clone())
            .collect();
        if self.current == Some(NoticeKind::Error) {
            out.extend(self.armed.clone());
        }
        out
    }

    /// 重ねて残しているお知らせを閉じた
    pub(super) fn close_older(&mut self, seq: u64) {
        self.older.retain(|t| t.seq != seq);
    }

    /// 文が `text` のお知らせを閉じる（ボタンを押したとき。今のお知らせなら、次のお知らせで重ねて残さない）
    fn dismiss(&mut self, text: &str) {
        self.older.retain(|t| t.text != text);
        if self.armed.as_deref() == Some(text) {
            self.current = None;
        }
    }

    /// 出ているお知らせの文を替える（種類と残り時間はそのまま）
    fn reword(&mut self, new: impl Fn(&str) -> String) {
        let marked = self.marked.as_mut().map(|(t, _)| t);
        let older = self.older.iter_mut().map(|t| &mut t.text);
        for text in self.armed.iter_mut().chain(marked).chain(older) {
            *text = new(text);
        }
    }

    /// 文が `pick` に合うエラーを、出ていれば閉じる（もう起きていないことを知らせ続けないため。
    /// 今のお知らせなら、次のお知らせで入れ替わったときに重ねて残さない）
    fn close_error_if(&mut self, pick: impl Fn(&str) -> bool) {
        self.older
            .retain(|t| !(t.kind == NoticeKind::Error && pick(&t.text)));
        if self.current == Some(NoticeKind::Error) && self.armed.as_deref().is_some_and(&pick) {
            self.current = None;
        }
    }

    /// 閉じるボタンを出すか（Electron 版と同じく、エラーとボタン付きのときだけ）
    fn closable(&self) -> bool {
        matches!(self.current, Some(NoticeKind::Action | NoticeKind::Error))
    }

    /// 時間が来たお知らせ（`seq`）がどこにあるか
    fn find(&self, seq: u64) -> Option<Shown> {
        if self.seq == seq && self.current.is_some() {
            Some(Shown::Current)
        } else if self.older.iter().any(|t| t.seq == seq) {
            Some(Shown::Older)
        } else {
            None
        }
    }
}

/// お知らせの在りか
#[derive(Debug, PartialEq, Clone, Copy)]
enum Shown {
    /// いちばん下の、今のお知らせ
    Current,
    /// 重ねて残しているお知らせ
    Older,
}

impl JadeApp {
    /// お知らせを出す（ふつうの扱い。お知らせは、この口か、これを呼ぶ口を通して出す）
    pub(super) fn notify(&mut self, text: String) {
        // 今のお知らせがまだ時間を数え始めていなければ（同じ処理の中で先に出したもの）、ここで数え始めてから入れ替える。
        //   描くときまで待つと、入れ替わったことが分からず、前のお知らせは重ねて残らずに消える
        self.settle_notice();
        self.notice = Some(text);
    }

    /// 種類を指定してお知らせを出す
    pub(super) fn notify_with(&mut self, text: String, kind: NoticeKind) {
        // 種類の印は 1 つしか持たないので、上書きする前に、前のお知らせを数え始めて印を効かせる
        self.settle_notice();
        self.notice_clock.marked = Some((text.clone(), kind));
        self.notice = Some(text);
    }

    /// ボタン付きのお知らせを出す（そのお知らせが出ている間だけボタンを出す）
    pub(super) fn notify_button(&mut self, text: String, button: NoticeButton) {
        self.notify(text.clone());
        self.notice_button.retain(|(t, _)| *t != text);
        self.notice_button.push((text, button));
    }

    /// 文が `text` のお知らせに付けるボタン（そのお知らせが出ている間だけ）
    pub(super) fn notice_button_for(&self, text: &str) -> Option<NoticeButton> {
        self.notice_button
            .iter()
            .find(|(t, _)| t == text)
            .map(|(_, b)| b.clone())
    }

    /// 文が `text` のお知らせを閉じる（今のお知らせでも、重ねて残しているものでも）
    pub(super) fn dismiss_notice(&mut self, text: &str) {
        self.notice_clock.dismiss(text);
        if self.notice.as_deref() == Some(text) {
            self.notice = None;
        }
    }

    /// 出ているお知らせを全部閉じる（E2E の口だけが使う。Electron 版のケースが #toast の中身を空にするのにあたる）
    pub(super) fn e2e_clear_notices(&mut self) {
        self.settle_notice();
        self.notice_clock.older.clear();
        self.notice_clock.current = None;
        self.notice = None;
    }

    /// 文が `text` のお知らせのボタンを押した。押したお知らせは閉じる（dialogs.js 113〜116 行）
    pub(super) fn run_notice_button(
        &mut self,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(button) = self.notice_button_for(text) else {
            return;
        };
        self.notice_button.retain(|(t, _)| t != text);
        self.dismiss_notice(text);
        match button {
            NoticeButton::Unlock(editor) => self.unlock_from_notice(&editor, cx),
            NoticeButton::StopShare => self.toggle_share(cx),
            NoticeButton::RestartForUpdate => self.install_update(window, cx),
        }
        cx.notify();
    }

    /// 閲覧専用のタブで打とうとした（`editor` から知らせが来た）
    pub(super) fn on_locked_input(&mut self, editor: &Entity<Editor>) {
        let sharing = crate::share::is_sharing();
        // 共有モード中は、共有モード 1 回につき 1 回だけ（タブごとではない。Electron 版と同じ）
        if sharing && !crate::share::first_locked_notice() {
            return;
        }
        let (text, button) = locked_notice(sharing, crate::share::edit_body(), editor.downgrade());
        self.notify_button(text.to_owned(), button);
    }

    /// 閉じるまで残すお知らせ（保存できなかったなど、見落とすと困るもの）
    pub(super) fn notify_error(&mut self, text: impl Into<String>) {
        self.notify_with(text.into(), NoticeKind::Error);
    }

    /// 共有モードを始めるとき: もう出ているお知らせからも、フォルダの外のメモの場所を除く（loose.rs の shareable）
    pub(super) fn hide_loose_places(&mut self) {
        self.settle_notice();
        let mut clock = std::mem::take(&mut self.notice_clock);
        clock.reword(|t| self.shareable(t.to_owned()));
        self.notice_clock = clock;
        self.notice = self.notice.take().map(|n| self.shareable(n));
    }

    /// 文が `pick` に合うエラーを、出ていれば閉じる（もう起きていないことを知らせ続けないため）。同じ処理の中で先に
    /// 出した、まだ時間を数え始めていないエラーも閉じる
    pub(super) fn close_error_if(&mut self, pick: impl Fn(&str) -> bool) {
        self.settle_notice();
        if self.notice_is_error() && self.notice.as_deref().is_some_and(&pick) {
            self.notice = None;
        }
        self.notice_clock.close_error_if(pick);
    }

    /// 前回までの起動のエラーの知らせか（「ログを開く」を付ける）
    pub(super) fn is_error_log_notice(text: &str) -> bool {
        text.starts_with(tr(PREVIOUS_ERRORS))
    }

    /// 今のお知らせにボタンがあるか（「元に戻す」・お知らせのボタン・「ログを開く」）
    pub(super) fn notice_has_action(&self, text: &str) -> bool {
        self.undo_visible_for(text)
            || self.notice_button_for(text).is_some()
            || Self::is_error_log_notice(text)
    }

    pub(super) fn notice_closable(&self) -> bool {
        self.notice_clock.closable()
    }

    pub(super) fn notice_is_error(&self) -> bool {
        self.notice_clock.current == Some(NoticeKind::Error)
    }

    /// 今のお知らせが新しく出たものなら、時間を数え始める（時計は描くときに動かす）。
    /// 入れ替わった前のお知らせは、このとき重ねて残す（NoticeClock::arm）
    fn settle_notice(&mut self) {
        let has_action = self
            .notice
            .as_deref()
            .is_some_and(|t| self.notice_has_action(t));
        // 出たお知らせを E2E のために覚えるのは、土台の見張り（app/e2e/mod.rs の start。アプリがお知らせを変えた時）
        if let Some(timer) = self.notice_clock.arm(self.notice.as_deref(), has_action) {
            self.notice_clock.timers.push(timer);
        }
    }

    /// 描くたびに呼ぶ: 新しく出たお知らせに、消えるまでの時間を数え始め、時計を動かす
    pub(super) fn arm_notice_timer(&mut self, cx: &mut Context<Self>) {
        self.settle_notice();
        // 読み込みの問題の箱も、4 件の数に入れる（Electron 版には無い箱。お知らせと合わせて、dialogs.js 60 行の MAX_TOASTS まで）
        let reserved = usize::from(self.problems_toast().is_some());
        self.notice_clock.trim(reserved);
        // 消えたお知らせのボタンは、もう押せない
        let shown: Vec<String> = self
            .notice_clock
            .shown()
            .into_iter()
            .map(str::to_owned)
            .collect();
        let shown: Vec<&str> = shown.iter().map(String::as_str).collect();
        self.undo.retain(|u| shown.contains(&u.notice()));
        self.notice_button
            .retain(|(t, _)| shown.contains(&t.as_str()));
        for (seq, after) in std::mem::take(&mut self.notice_clock.timers) {
            Self::start_notice_timer(seq, after, cx);
        }
    }

    /// 番号 `seq` のお知らせを、`after` たったら消す（確認の窓が出ている間は待つ）
    fn start_notice_timer(seq: u64, after: Duration, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(after).await;
                let next = this.update(cx, |this, cx| {
                    let at = this.notice_clock.find(seq);
                    let next = notice_expiry(at.is_some(), this.modal_shown());
                    if next == Expiry::Clear {
                        match at {
                            Some(Shown::Current) => this.notice = None,
                            _ => this.notice_clock.close_older(seq),
                        }
                        cx.notify();
                    }
                    next
                });
                if next.unwrap_or(Expiry::Stop) != Expiry::Wait {
                    break;
                }
            }
        })
        .detach();
    }
}

/// お知らせの時間が来たとき
#[derive(Debug, PartialEq, Clone, Copy)]
enum Expiry {
    /// 消す
    Clear,
    /// 確認の窓などが出ているので、閉じるまで待つ（もう一度同じ時間を数える）
    Wait,
    /// もう閉じていたので、何もしない
    Stop,
}

/// 時間が来たお知らせを消すか。確認の窓（書けなかったメモの知らせなど）が出ている間は消さない。
/// Electron 版は alert の間は画面の時計が止まるので、「元に戻す」付きのお知らせは窓を閉じてから数え始める
fn notice_expiry(still_shown: bool, modal_shown: bool) -> Expiry {
    match (still_shown, modal_shown) {
        (false, _) => Expiry::Stop,
        (true, true) => Expiry::Wait,
        (true, false) => Expiry::Clear,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 重ねて残している、いちばん古いエラー
    fn held(c: &NoticeClock) -> Option<&str> {
        c.older()
            .iter()
            .find(|t| t.kind == NoticeKind::Error)
            .map(|t| t.text.as_str())
    }

    fn older_texts(c: &NoticeClock) -> Vec<&str> {
        c.older().iter().map(|t| t.text.as_str()).collect()
    }

    /// 後から出たお知らせは、前のお知らせを消さずに重ねて出す。それぞれ自分の時間で消える（dialogs.js 99〜135 行）
    #[test]
    fn later_notice_stacks_under_the_earlier_one() {
        let mut c = NoticeClock::default();
        let (first, _) = c.arm(Some("削除しました"), true).unwrap();
        let (second, _) = c.arm(Some("保存しました"), false).unwrap();
        assert_eq!(older_texts(&c), ["削除しました"]);
        assert_eq!(c.older()[0].kind, NoticeKind::Action);
        assert!(c.older()[0].closable());
        // 前のお知らせの時間が来たら、前のお知らせだけが消える
        assert_eq!(c.find(first), Some(Shown::Older));
        assert_eq!(c.find(second), Some(Shown::Current));
        c.close_older(first);
        assert!(c.older().is_empty());
        assert_eq!(c.find(first), None);
        // 今のお知らせを閉じても、重ねて残しているものは消えない
        c.arm(Some("3 件目"), false);
        c.arm(None, false);
        assert_eq!(older_texts(&c), ["保存しました"]);
        assert_eq!(c.find(second), Some(Shown::Older));
    }

    /// 同時に出すのは 4 件まで。古いものから消す（dialogs.js 60・133 行）
    #[test]
    fn at_most_four_notices_are_shown() {
        let mut c = NoticeClock::default();
        for t in ["1", "2", "3", "4", "5"] {
            c.arm(Some(t), false);
        }
        assert_eq!(older_texts(&c), ["2", "3", "4"]);
        assert_eq!(c.shown(), ["2", "3", "4", "5"]);
    }

    /// 読み込みの問題の箱（toast-problems）も、4 件の数に入れる。後から箱が出たときも、古いお知らせから消す
    #[test]
    fn problems_box_counts_toward_the_four() {
        let mut c = NoticeClock::default();
        for t in ["1", "2", "3", "4"] {
            c.arm(Some(t), false);
        }
        c.trim(1);
        assert_eq!(c.shown(), ["2", "3", "4"]);
        c.arm(Some("5"), false);
        c.trim(1);
        assert_eq!(c.shown(), ["3", "4", "5"]);
        // 箱が無ければ、4 件まで
        c.arm(Some("6"), false);
        c.trim(0);
        assert_eq!(c.shown(), ["3", "4", "5", "6"]);
    }

    /// ボタンを押したお知らせは閉じ、次のお知らせの上に残らない
    #[test]
    fn dismissed_notice_is_not_kept() {
        let mut c = NoticeClock::default();
        c.arm(Some("削除しました"), true);
        c.dismiss("削除しました");
        c.arm(Some("元に戻しました"), false);
        assert!(c.older().is_empty());
        // 重ねて残しているものも閉じられる
        c.arm(Some("次"), false);
        c.dismiss("元に戻しました");
        assert!(c.older().is_empty());
    }

    /// 確認の窓が出ている間は、お知らせ（「元に戻す」付きなど）を時間で消さない
    #[test]
    fn notice_waits_while_a_dialog_is_shown() {
        assert_eq!(notice_expiry(true, true), Expiry::Wait);
        assert_eq!(notice_expiry(true, false), Expiry::Clear);
        assert_eq!(notice_expiry(false, true), Expiry::Stop);
    }

    // Electron 版の lock.js の notifyLocked と同じ文言とボタン
    #[test]
    fn locked_tab_notice_offers_to_unlock_or_stop_sharing() {
        let (text, button) = locked_notice(false, false, gpui::WeakEntity::new_invalid());
        assert_eq!(
            text,
            "このタブは閲覧専用です（ペイン右上の鍵ボタンか Ctrl+Shift+E で編集できるようにします）"
        );
        assert_eq!(button.label(), "編集できるようにする");
        let (text, button) = locked_notice(true, false, gpui::WeakEntity::new_invalid());
        assert_eq!(
            text,
            "共有モード中は編集できません（F5 で共有モードを終了します）"
        );
        assert_eq!(button.label(), "共有モードを終了");
        // 本文を編集できる設定で、共有前から閲覧専用にしてあったタブ
        let (text, button) = locked_notice(true, true, gpui::WeakEntity::new_invalid());
        assert_eq!(
            text,
            "このタブは閲覧専用です（共有モード中は解除できません。F5 で共有モードを終了します）"
        );
        assert_eq!(button.label(), "共有モードを終了");
    }

    /// もう起きていないエラーは閉じられる。今出ているものも、重ねて残しているものも（drafts.js 150〜153 行。
    /// 下書きを元のメモにすべて戻せたら、「元のファイルが見つからない」を閉じる）
    #[test]
    fn error_that_no_longer_applies_can_be_closed() {
        let err = |t: &str| t.starts_with("元のファイル");
        // 今出ているエラー: 閉じてから別のお知らせを出すと、重ねて残らない
        let mut c = NoticeClock {
            marked: Some(("元のファイルが無い".into(), NoticeKind::Error)),
            ..Default::default()
        };
        c.arm(Some("元のファイルが無い"), false);
        c.close_error_if(err);
        c.arm(Some("元のメモに戻しました"), false);
        assert_eq!(held(&c), None);
        assert!(c.e2e_errors().is_empty());
        // 重ねて残しているエラー。合わないエラーは閉じない
        let mut c = NoticeClock {
            marked: Some(("元のファイルが無い".into(), NoticeKind::Error)),
            ..Default::default()
        };
        c.arm(Some("元のファイルが無い"), false);
        c.arm(Some("保存しました"), false);
        c.close_error_if(|t| t.starts_with("保存"));
        assert_eq!(held(&c), Some("元のファイルが無い"));
        c.close_error_if(err);
        assert_eq!(held(&c), None);
    }

    /// 保存のエラーの直後に別のお知らせが出ても、エラーは閉じるまで残す（レビュー 7 の 8）
    #[test]
    fn error_is_kept_when_another_notice_replaces_it() {
        let mut c = NoticeClock {
            marked: Some(("保存できませんでした".into(), NoticeKind::Error)),
            ..Default::default()
        };
        c.arm(Some("保存できませんでした"), false);
        // 別のタブの自動保存のお知らせで入れ替わる
        assert!(c.arm(Some("自動保存しました"), false).is_some());
        assert_eq!(held(&c), Some("保存できませんでした"));
        // 入れ替わったお知らせが消えても、残す
        c.arm(None, false);
        assert_eq!(held(&c), Some("保存できませんでした"));
        let seq = c.older()[0].seq;
        c.close_older(seq);
        assert_eq!(held(&c), None);
        // エラーを × で閉じた（お知らせが無くなった）ときは残さない
        let mut c = NoticeClock {
            marked: Some(("保存できませんでした".into(), NoticeKind::Error)),
            ..Default::default()
        };
        c.arm(Some("保存できませんでした"), false);
        c.arm(None, false);
        assert_eq!(held(&c), None);
    }

    /// お知らせは出す口（notify など）を通す。`.notice = Some(..)` と直に書くと、同じ処理の中で続けて出したとき、
    /// 前のお知らせが重ねて残らずに消える（2026-11-29 のレビュー。rename.rs の rewrite_memos）。
    /// `= None` と直に閉じるのも止める。メモを開くたびに閉じていて、「元に戻す」が消えた（Electron 版はメモを開いても
    /// お知らせを閉じない）。閉じるのは、時間・ボタン・閉じるボタン（dismiss_notice）と close_error_if だけ
    #[test]
    fn notice_is_written_only_through_notify() {
        let src = std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/src"));
        let pat = [".notice", " = "].concat();
        let mut direct = Vec::new();
        let mut dirs = vec![src];
        while let Some(dir) = dirs.pop() {
            for entry in std::fs::read_dir(&dir).expect("src を読める") {
                let path = entry.expect("項目を読める").path();
                if path.is_dir() {
                    dirs.push(path);
                    continue;
                }
                if path.extension().is_none_or(|e| e != "rs") || path.ends_with("app/notice.rs") {
                    continue;
                }
                let text = std::fs::read_to_string(&path).expect("読める");
                for (n, line) in text.lines().enumerate() {
                    if line.contains(&pat) {
                        direct.push(format!("{}:{}", path.display(), n + 1));
                    }
                }
            }
        }
        assert!(
            direct.is_empty(),
            "お知らせを self.notice に直に書いています。出すときは notify・notify_error・notify_button・set_undo、閉じるときは dismiss_notice・close_error_if を使ってください: {direct:?}"
        );
    }

    #[test]
    fn info_notice_expires_after_six_seconds() {
        let mut c = NoticeClock::default();
        assert_eq!(c.arm(Some("保存しました"), false), Some((1, INFO_LIFETIME)));
        assert!(!c.closable());
    }

    #[test]
    fn notice_with_action_stays_longer() {
        let mut c = NoticeClock::default();
        assert_eq!(
            c.arm(Some("削除しました"), true),
            Some((1, ACTION_LIFETIME))
        );
    }

    #[test]
    fn error_notice_is_never_timed() {
        let mut c = NoticeClock {
            marked: Some(("保存できませんでした".into(), NoticeKind::Error)),
            ..Default::default()
        };
        assert_eq!(c.arm(Some("保存できませんでした"), false), None);
        assert!(c.closable());
        // 種類を指定していない次のお知らせは、ふつうに消える
        assert_eq!(c.arm(Some("開きました"), false), Some((2, INFO_LIFETIME)));
    }

    #[test]
    fn same_notice_is_not_rearmed_but_a_new_one_supersedes_the_old_timer() {
        let mut c = NoticeClock::default();
        let first = c.arm(Some("a"), false).unwrap().0;
        assert_eq!(c.arm(Some("a"), false), None);
        let second = c.arm(Some("b"), false).unwrap().0;
        assert_ne!(first, second);
        // 閉じた後に同じ文がまた出たら、数え直す
        assert_eq!(c.arm(None, false), None);
        assert!(c.arm(Some("b"), false).is_some());
    }
}
