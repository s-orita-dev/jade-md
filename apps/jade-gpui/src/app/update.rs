//! 更新の確認と入れ替え（S8・Electron 版の renderer/updates.js）の、JadeApp 側。
//! 版を比べるところは crate::update_check、インストーラーを写して起こすところは crate::self_update にある。
//! 新しい版があれば、裏でインストーラーを手元に写して、終わるときに入れ替えるようにし、「今すぐ再起動」付きで知らせる。
//! インストーラーで入れていない exe（zip を展開したもの・開発中のもの）は入れ替えず、知らせるだけにする（Electron 版の manual）

use std::path::PathBuf;

use gpui::{Context, Window};

use super::JadeApp;
use super::notice::NoticeButton;
use crate::i18n::{tf, tr};
use crate::self_update::{self, PreparedUpdate};
use crate::update_check::{self, Checked};

/// 確かめた結果（別のスレッドで作って、JadeApp に戻す）
enum Outcome {
    UpToDate,
    /// 新しい版がある（自動では入れ替えられない）
    Manual {
        latest: String,
    },
    /// 新しい版のインストーラーを手元に写した
    Ready(PreparedUpdate),
    /// 新しい版はあるが、用意できなかった
    PrepareFailed {
        latest: String,
        error: String,
    },
}

/// 設定の情報のページの、更新の状態の文。`ready` は用意した新しい版、`manual` は共有フォルダから入れ替える版（今, 新しい版）
///   文は Electron 版の updates.js 62〜71 行（renderUpdateStatus）と同じ
pub(super) fn update_status_text(ready: Option<&str>, manual: Option<(&str, &str)>) -> String {
    match (ready, manual) {
        (Some(latest), _) => {
            tf!(
                "新しい版（{latest}）を用意しました。Jade を終了したときに入れ替わります",
                latest = latest
            )
        }
        (None, Some((current, latest))) => {
            tf!(
                "新しい版（{current} → {latest}）があります。共有フォルダから入れ替えてください",
                current = current,
                latest = latest
            )
        }
        // 確認先の欄は、この文のすぐ上にある
        (None, None) => tr("Jade の起動時に、上の「更新の確認先」を確かめます").into(),
    }
}

/// 新しい版を用意できなかったときの知らせ。起動のときも、入れ替えられない人（手元に写せないときなど）に
/// Electron 版の zip の人と同じ文で新しい版を知らせる（renderer/updates.js 29〜32 行）。自分で確かめたときは、用意できなかったことと理由を出す
fn prepare_failed_notice(current: &str, latest: &str, error: &str, quiet: bool) -> String {
    if quiet {
        update_check::notice_text(current, latest)
    } else {
        // Electron 版の updates.js 39 行と同じ文
        tf!("新しい版を用意できませんでした。\n{error}", error = error)
    }
}

/// 更新の確認先を確かめ、入れ替えられるなら用意する（別のスレッドで呼ぶ）。
/// `exe` は動いている exe、`updates` は手元の置き場所（%APPDATA%\jade-gpui\updates。分からなければ None）
fn check_and_prepare(
    dir: PathBuf,
    current: &str,
    exe: Option<PathBuf>,
    updates: Option<PathBuf>,
) -> Result<Outcome, String> {
    let Checked::Newer { latest, file } = update_check::check(&dir, current)? else {
        // 入れ替え済みの版のインストーラーが残っていれば消す（消せなくても動作には関係なく、次の起動で消えるので、
        // エラーの記録には書かない。続けて 2 回の起動で消せない物だけ書く。self_update::clear_updates）
        if let Some(updates) = &updates {
            self_update::clear_updates(updates);
        }
        return Ok(Outcome::UpToDate);
    };
    // インストーラーは、確認先のフォルダの中の、決まった名前のものだけを使う（Electron 版の check と同じく、
    // 入れ替えられない人にも、版の情報が正しくなければ確かめられなかったことにする）
    let installer = self_update::installer(&dir, file.as_deref())?;
    if !exe.as_deref().is_some_and(self_update::installed) {
        return Ok(Outcome::Manual { latest });
    }
    let prepared = updates
        .ok_or_else(|| tr("手元の置き場所（%APPDATA%\\jade-gpui）が分かりません").to_owned())
        .and_then(|updates| self_update::copy_installer(&installer, &updates));
    Ok(match prepared {
        Ok(installer) => Outcome::Ready(PreparedUpdate {
            version: latest,
            installer,
        }),
        Err(error) => Outcome::PrepareFailed { latest, error },
    })
}

/// 更新の確認が走っているか。確認を起こす口は、起動・コマンドパレットの「更新を確認」・設定の情報の「更新を確認」の 3 つ。
/// 手で続けて押す・押した直後に起動の確認が走っていると、確認が重なる（会社の PC の記録に、14 秒に 4 回。2026-12-02）。
/// 重なった確認は、新しく始めずに、走っている確認にまとめる
#[derive(Default)]
pub(super) struct UpdateCheck {
    running: bool,
    /// 走っている間に、手で確認を頼まれた（起動のときの確認でも、結果をいつも知らせる）
    loud: bool,
}

/// 確認を頼まれたときの扱い
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Request {
    /// 始める
    Start,
    /// 走っている確認にまとめた。`announce`: 手で頼まれたので、頼んだ人にすぐ知らせる（結果が出るまで何も出ないのを避ける）
    Merged { announce: bool },
}

impl UpdateCheck {
    /// 確認を頼まれた（走っている間は、始めずにまとめる。手で頼まれたことは覚える）
    fn request(&mut self, quiet: bool) -> Request {
        self.loud |= !quiet;
        if std::mem::replace(&mut self.running, true) {
            Request::Merged { announce: !quiet }
        } else {
            Request::Start
        }
    }

    /// 確認が終わった。結果をいつも知らせるなら false（起動のときの確認でも、走っている間に手で頼まれていれば知らせる）
    fn finish(&mut self, quiet: bool) -> bool {
        self.running = false;
        // 押された記録は、この確認で使い切る（quiet が false のときも、次の確認に持ち越さない）
        let loud = std::mem::take(&mut self.loud);
        quiet && !loud
    }
}

impl JadeApp {
    /// 起動の後に、設定の「更新の確認先」を裏で調べる。新しい版があれば知らせる（最新・読めないときは何も出さない）
    pub fn check_update(&mut self, cx: &mut Context<Self>) {
        self.run_update_check(true, cx);
    }

    /// 用意した新しい版を覚える。終わるときに起こすインストーラーも、これに合わせる（Electron 版の ready）
    fn set_update_ready(&mut self, ready: Option<PreparedUpdate>) {
        match &ready {
            Some(r) => self_update::launch_on_quit(&r.installer, false),
            None => self_update::forget_on_quit(),
        }
        self.update_ready = ready;
    }

    /// コマンドパレットの「更新を確認」: 結果をいつも知らせる（Electron 版の checkUpdate の quiet でないとき）
    pub fn check_update_now(&mut self, cx: &mut Context<Self>) {
        self.run_update_check(false, cx);
    }

    fn run_update_check(&mut self, quiet: bool, cx: &mut Context<Self>) {
        let Some(dir) = crate::prefs::update_dir() else {
            if !quiet {
                self.notify(
                    tr("設定 → 情報 の「更新の確認先」に、リリースを置いている共有フォルダを入れてください。")
                        .into(),
                );
                cx.notify();
            }
            return;
        };
        match self.update_check.request(quiet) {
            Request::Start => {}
            Request::Merged { announce } => {
                if announce {
                    self.notify(tr("更新を確認しています…").into());
                    cx.notify();
                }
                return;
            }
        }
        let current = env!("CARGO_PKG_VERSION");
        let exe = std::env::current_exe().ok();
        let updates =
            crate::ui_state::default_path().and_then(|p| p.parent().map(|d| d.join("updates")));
        cx.spawn(async move |this, cx| {
            let outcome = cx
                .background_executor()
                .spawn(async move { check_and_prepare(dir, current, exe, updates) })
                .await;
            let _ = this.update(cx, |this, cx| {
                let quiet = this.update_check.finish(quiet);
                this.show_update_outcome(outcome, current, quiet);
                cx.notify();
            });
        })
        .detach();
    }

    fn show_update_outcome(
        &mut self,
        outcome: Result<Outcome, String>,
        current: &str,
        quiet: bool,
    ) {
        // 設定の情報のページの更新の状態（Electron 版の setFound）。手で入れ替える版は Manual のときだけ覚える
        self.update_manual = match &outcome {
            Ok(Outcome::Manual { latest }) => Some((current.to_owned(), latest.clone())),
            Err(_) => self.update_manual.take(),
            _ => None,
        };
        match outcome {
            // 最新・読めないときは、起動のときは出さない（共有フォルダにつながっていないのは普通のことなので、errlog にも書かない）
            Ok(Outcome::UpToDate) => {
                self.set_update_ready(None);
                if !quiet {
                    self.notify(tf!("最新の版です（{current}）", current = current));
                }
            }
            Err(e) if !quiet => self.notify(tf!("更新を確認できませんでした。\n{e}", e = e)),
            Err(_) => {}
            Ok(Outcome::Manual { latest }) => {
                self.set_update_ready(None);
                self.notify(update_check::notice_text(current, &latest));
            }
            Ok(Outcome::Ready(ready)) => {
                self.notify_button(
                    tf!(
                        "新しい版（{latest}）を用意しました。Jade を終了したときに入れ替わります",
                        latest = ready.version
                    ),
                    NoticeButton::RestartForUpdate,
                );
                self.set_update_ready(Some(ready));
            }
            Ok(Outcome::PrepareFailed { latest, error }) => {
                // 用意できなかった版は覚えない（「今すぐ再起動」を出さない。終わるときにも起こさない）
                self.set_update_ready(None);
                // release 版は eprintln が見えないので、理由はエラーの記録に残す
                crate::errlog::record("error", &format!("新しい版を用意できませんでした: {error}"));
                self.notify(prepare_failed_notice(current, &latest, &error, quiet));
            }
        }
    }

    /// 「今すぐ再起動」・コマンドパレットの「新しい版（…）に入れ替えて再起動」: 確かめてから、終わって新しい版を入れる
    pub(super) fn install_update(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.update_ready.is_none() {
            return;
        }
        let answer = self.ask(
            tr("Jade を再起動して、新しい版にします。\n保存していない変更は、起動し直したときに戻ります。"),
            &[tr("再起動する"), tr("キャンセル")],
            false,
            window,
            cx,
        );
        cx.spawn(async move |this, cx| {
            if let Ok(0) = answer.await {
                let _ = this.update(cx, |this, cx| this.restart_into_update(cx));
            }
        })
        .detach();
    }

    /// 終わるときに起こすインストーラーに --force-run を付け（入れ終わると、インストーラーが Jade を起こす）、
    /// 画面の状態を書いてから終わる。Electron 版の install はインストーラーを先に起こしてから終わるが、ここでは終わるときに起こす:
    /// 裏でメモを書いている途中に起こすと、インストーラーの「動いている Jade を止める」（数秒後）が書いている途中で止めるため。
    /// 書き終えるまで待ってから終わり（quit.rs）、終わった後に main.rs（application.run から戻った所）が起こす
    fn restart_into_update(&mut self, cx: &mut Context<Self>) {
        let Some(installer) = self.update_ready.as_ref().map(|r| r.installer.clone()) else {
            return;
        };
        // 終わってから起こせないと、Jade が終わったまま起き直さない。手元のインストーラーが消えていれば終わらずに知らせる
        // （Electron 版の renderer/updates.js 57 行と同じ文）
        if !installer.is_file() {
            self.notify(tf!(
                "新しい版に入れ替えられませんでした。\n{path} が見つかりません",
                path = installer.display()
            ));
            cx.notify();
            return;
        }
        self_update::launch_on_quit(&installer, true);
        self.save_ui(cx);
        self.quit_after_writes(|this, _| this.quit_resident(), cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Electron 版の updates.js 62〜71 行（renderUpdateStatus）と同じ文
    #[test]
    fn update_status_text_follows_electron() {
        assert_eq!(
            update_status_text(None, None),
            "Jade の起動時に、上の「更新の確認先」を確かめます"
        );
        assert_eq!(
            update_status_text(Some("0.2.0"), None),
            "新しい版（0.2.0）を用意しました。Jade を終了したときに入れ替わります"
        );
        assert_eq!(
            update_status_text(None, Some(("0.1.0", "0.2.0"))),
            "新しい版（0.1.0 → 0.2.0）があります。共有フォルダから入れ替えてください"
        );
    }

    /// 一時フォルダ（使い終わると消える）
    struct Dir(PathBuf);

    impl Dir {
        fn new(name: &str) -> Self {
            let d = std::env::temp_dir().join(format!(
                "jade-gpui-app-update-{name}-{}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&d);
            for sub in ["share", "Programs\\JadeTest", "updates"] {
                std::fs::create_dir_all(d.join(sub)).expect("一時フォルダを作れる");
            }
            Self(d)
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn インストーラーで入れたものだけが_新しい版を手元に写す() {
        let d = Dir::new("prepare");
        let share = d.0.join("share");
        std::fs::write(
            share.join(update_check::LATEST),
            r#"{"version":"9.9.9","file":"JadeTest-Setup-9.9.9.exe"}"#,
        )
        .unwrap();
        std::fs::write(share.join("JadeTest-Setup-9.9.9.exe"), b"installer").unwrap();
        let exe = d.0.join("Programs\\JadeTest\\JadeTest.exe");
        std::fs::write(&exe, b"app").unwrap();
        let updates = d.0.join("updates");
        let run = || {
            check_and_prepare(
                share.clone(),
                "0.1.0",
                Some(exe.clone()),
                Some(updates.clone()),
            )
        };
        // 隣にアンインストーラーが無い（zip を展開した・開発中）: 知らせるだけで、写さない
        assert!(matches!(run(), Ok(Outcome::Manual { latest }) if latest == "9.9.9"));
        assert!(!updates.join("JadeTest-Setup-9.9.9.exe").exists());
        // インストーラーで入れたもの: 手元に写す
        std::fs::write(d.0.join("Programs\\JadeTest\\Uninstall JadeTest.exe"), b"x").unwrap();
        let Ok(Outcome::Ready(ready)) = run() else {
            panic!("用意できない");
        };
        assert_eq!(
            ready,
            PreparedUpdate {
                version: "9.9.9".into(),
                installer: updates.join("JadeTest-Setup-9.9.9.exe"),
            }
        );
        assert_eq!(std::fs::read(&ready.installer).unwrap(), b"installer");
        // 版の情報のファイル名が正しくなければ、確かめられなかったことにする（Electron 版と同じ文）
        std::fs::write(
            share.join(update_check::LATEST),
            r#"{"version":"9.9.9","file":"jade-gpui-9.9.9-win.zip"}"#,
        )
        .unwrap();
        assert_eq!(
            run().err().as_deref(),
            Some("Jade-latest.json のファイル名が正しくありません: jade-gpui-9.9.9-win.zip")
        );
        // 最新なら、手元に残ったインストーラーを消す
        std::fs::write(share.join(update_check::LATEST), r#"{"version":"0.1.0"}"#).unwrap();
        assert!(matches!(run(), Ok(Outcome::UpToDate)));
        assert!(!updates.exists());
    }

    #[test]
    fn 更新の確認が走っている間は_次の確認を始めずにまとめる() {
        let starts = |c: &mut UpdateCheck, quiet| c.request(quiet) == Request::Start;
        let mut c = UpdateCheck::default();
        assert!(starts(&mut c, true), "最初の確認は始める");
        assert!(
            !starts(&mut c, true),
            "起動の確認が走っているのに、もう 1 つ始めた"
        );
        assert!(
            !starts(&mut c, false),
            "手で押した確認も、走っている間は始めない"
        );
        // 終わったら、次の確認は始められる
        c.finish(true);
        assert!(starts(&mut c, false));
        assert!(!starts(&mut c, false), "手で続けて押しても、重ねない");
        c.finish(false);
        assert!(starts(&mut c, true));
    }

    #[test]
    fn 走っている間に手で押されたら_起動の確認の結果もいつも知らせる() {
        let starts = |c: &mut UpdateCheck, quiet| c.request(quiet) == Request::Start;
        // 起動の確認が走っている間に「更新を確認」を押した人は、結果を待っている（押したのに何も出ない、にしない）
        let mut c = UpdateCheck::default();
        assert!(starts(&mut c, true));
        assert!(!starts(&mut c, false));
        assert!(!c.finish(true), "手で押されたのに、結果を知らせなかった");
        // 押されなければ、起動の確認は静かなまま
        assert!(starts(&mut c, true));
        assert!(!starts(&mut c, true));
        assert!(c.finish(true));
        // 押された記録は、次の確認に持ち越さない（手で押した確認の後も、起動の確認は静かなまま）
        assert!(starts(&mut c, true));
        assert!(c.finish(true));
        assert!(starts(&mut c, false));
        assert!(!c.finish(false));
        assert!(starts(&mut c, true));
        assert!(c.finish(true), "前に手で押した記録が残った");
    }

    #[test]
    fn まとめた確認が手で押された物なら_すぐ知らせる() {
        // 共有フォルダが応えない間・大きなインストーラーを写している間は、確認が長い。押した人に、何も出ないままにしない
        let mut c = UpdateCheck::default();
        assert_eq!(c.request(true), Request::Start);
        assert_eq!(c.request(false), Request::Merged { announce: true });
        assert_eq!(
            c.request(true),
            Request::Merged { announce: false },
            "手で押していないのに知らせた"
        );
        c.finish(true);
        // 手で押した確認が走っている間に、また押したときも知らせる
        assert_eq!(c.request(false), Request::Start);
        assert_eq!(c.request(false), Request::Merged { announce: true });
    }

    #[test]
    fn 入れ替えを用意できなくても_起動のときに新しい版を知らせる() {
        // 書き込めない場所の exe など。Electron 版の zip で使う人と同じ文を出す（renderer/updates.js 29〜32 行）
        assert_eq!(
            prepare_failed_notice("0.1.0", "0.2.0", "アクセスが拒否されました", true),
            "新しい版があります（0.1.0 → 0.2.0）。共有フォルダから入れ替えてください"
        );
        // 自分で確かめたときは、Electron 版の updates.js 39 行と同じく用意できなかったことと理由を出す
        assert_eq!(
            prepare_failed_notice("0.1.0", "0.2.0", "アクセスが拒否されました", false),
            "新しい版を用意できませんでした。\nアクセスが拒否されました"
        );
    }
}
