//! アプリを終わらせる道を 1 つにまとめる。裏でメモを書いている途中（タグの名前の変更など）に終わると、
//! 前の何件かだけ書き換わり、「元に戻す」の情報も書けなかった知らせも消えるので、書き終わってから終わる
//!
//! 止められない終わり方: Windows のサインアウト・シャットダウン（WM_QUERYENDSESSION・WM_ENDSESSION）は、
//! GPUI 0.2.2 の Windows の窓の処理（vendor/gpui/src/platform/windows/events.rs）が扱っていない。
//! そのため OS が終わらせるときは、書いている途中でも止められない（作り直す前の「一度に書く」形でも同じ）

use super::*;

/// 終わったときに行うこと（トレイの片付け・書き留め窓の位置の記憶など）
pub(super) type QuitAction = Box<dyn FnOnce(&mut JadeApp, &mut Context<JadeApp>)>;

/// アプリを終わらせる（ここだけが cx.quit を呼ぶ。quit_after_writes の外からは呼べない）
fn quit_app(app: &mut JadeApp, cx: &mut Context<JadeApp>) {
    // 表のセルに打った、まだ確定していない字を本文へ入れてから、下書き（未保存の中身）を覚える（窓の × の道の main.rs と
    //   同じ。前はこの道だけ呼ばず、トレイの「終了」・更新の入れ替えで終えると、打った字が下書きに残らなかった）
    app.commit_pending_cells(cx);
    // 書く予約のある読み込みのキャッシュを書き出してから終わる
    app.flush_cache_save();
    // 予約の書き込みが裏で書いている途中なら、書き終わるのを待つ（途中で終わると、その回の控えが書かれない）
    crate::scan_cache::wait_for_writes();
    // メモの保存を裏で書いている途中なら、書き終えるまで待つ（版を履歴のスレッドに頼むので、履歴を待つより先に）。
    //   書き終えた本文は下書きに残さないよう、画面の状態を書き直す（drafts_to_save の written_now）
    app.wait_saves_for_exit(cx);
    app.save_ui(cx);
    // 履歴の移し替え（名前の変更・移動）が裏で途中なら、移し終えるまで待つ
    crate::history_move::wait_idle();
    // 一番新しい画面の状態（ui-state.json。書けていない本文の下書きを含む）を、裏の書き込みを待たずに、ここで書く
    crate::ui_state::write_now_for_exit();
    cx.quit();
}

impl JadeApp {
    /// アプリを終えるとき: 保存の列が書き終えるまで待ち（上限 10 秒）、書き終えた新しいメモを書いた名前のファイルとして扱う。
    /// 上限で切ったら、書けていないメモの題（本文は入れない）と件数を記録に残す。書けていない本文は、この後に書く画面の
    /// 状態の下書きに残る（ui_state::write_now_for_exit は上限で切らない）
    pub fn wait_saves_for_exit(&mut self, cx: &mut App) {
        let left = crate::save_queue::wait_idle();
        self.adopt_written_saves(cx);
        let Some(left) = left else {
            return;
        };
        let titles: Vec<String> = self
            .editors
            .values()
            .map(|o| o.editor.read(cx))
            .filter(|e| e.is_writing())
            .map(|e| e.unsaved_label())
            .collect();
        let memos = if titles.is_empty() {
            String::new()
        } else {
            format!("書けていないメモ: {}。", titles.join("、"))
        };
        let msg = format!(
            "メモの保存を 10 秒待ちましたが、{left} 件が終わらないまま終了します。{memos}書けていない本文は、下書きとして画面の状態に書き残します（次の起動で戻ります）"
        );
        eprintln!("{msg}");
        crate::errlog::record("error", &msg);
    }

    /// アプリを終えるとき: 保存のスレッドが書き終えた新しいメモを、書いた名前のファイルとして扱う（画面の状態のタブに残す。
    /// 終えるときは画面のスレッドで保存を待つので、書き終わりの知らせが届かない。Editor::adopt_written_on_exit）
    pub fn adopt_written_saves(&mut self, cx: &mut App) {
        let editors: Vec<Entity<Editor>> =
            self.editors.values().map(|o| o.editor.clone()).collect();
        for e in editors {
            e.update(cx, |e, _| e.adopt_written_on_exit());
        }
    }

    /// アプリを終わらせる（トレイの「終了」・更新の入れ替え）。`before_quit`（トレイの片付けなど）をしてから終わる。
    /// 裏でメモを書いている途中なら、求めを覚えておき、書き終えてから行う（after_writes）
    pub fn quit_after_writes(
        &mut self,
        before_quit: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        if self.quit_gate.request() {
            before_quit(self, cx);
            quit_app(self, cx);
        } else {
            self.pending_quit = Some(Box::new(before_quit));
            cx.notify();
        }
    }

    /// 裏で書き始めた（書き終えたら after_writes を 1 回呼ぶ）
    pub(super) fn begin_writes(&mut self) {
        self.quit_gate.begin();
    }

    /// 裏の書き込みが終わったとき: 終わる求めを覚えていて、書いている途中が無くなれば、ここで終わる
    pub(super) fn after_writes(&mut self, cx: &mut Context<Self>) {
        if self.quit_gate.end()
            && let Some(before_quit) = self.pending_quit.take()
        {
            before_quit(self, cx);
            quit_app(self, cx);
        }
    }

    /// 裏でメモを書いている途中か（終わるまでウィンドウを閉じない。main.rs）
    pub fn is_writing(&self) -> bool {
        self.quit_gate.busy()
    }
}

/// 書いている途中の数と、覚えている終わる求め（画面に依存しない判断）
#[derive(Default, Debug, PartialEq)]
pub(super) struct QuitGate {
    writing: usize,
    pending: bool,
}

impl QuitGate {
    /// 書き始めた
    pub(super) fn begin(&mut self) {
        self.writing += 1;
    }
    /// 書き終えた。終わる求めを覚えていて、書いている途中が無くなったら true（1 回だけ）
    pub(super) fn end(&mut self) -> bool {
        self.writing = self.writing.saturating_sub(1);
        if self.writing == 0 && self.pending {
            self.pending = false;
            return true;
        }
        false
    }
    /// 終わる求め。今すぐ終わってよければ true、書いている途中なら覚えて false
    pub(super) fn request(&mut self) -> bool {
        if self.writing > 0 {
            self.pending = true;
            false
        } else {
            true
        }
    }
    /// 書いている途中か
    pub(super) fn busy(&self) -> bool {
        self.writing > 0
    }
}

#[cfg(test)]
mod tests {
    use super::QuitGate;

    /// 書いている途中なら終わる求めを覚え、書いている途中が 0 になったときに 1 回だけ終わる
    #[test]
    fn quit_waits_for_writes() {
        let mut g = QuitGate::default();
        assert!(g.request(), "書いていなければすぐ終わる");
        let mut g = QuitGate::default();
        g.begin();
        g.begin();
        assert!(g.busy());
        assert!(!g.request(), "書いている途中は終わらない");
        assert!(!g.end(), "まだ 1 つ書いている");
        assert!(g.end(), "書き終えたら終わる");
        assert!(!g.busy());
        assert!(!g.end(), "終わるのは 1 回だけ");
        // 求めが無ければ、書き終えても終わらない
        let mut g = QuitGate::default();
        g.begin();
        assert!(!g.end());
    }

    /// `cx.quit()` を直接呼ぶのは、この quit.rs と、本体の窓が閉じた後（main.rs の on_window_closed。窓の × は
    /// 書いている途中は閉じない）だけ。ほかの所で終わらせるときは JadeApp::quit_after_writes を通す
    #[test]
    fn quit_goes_through_one_place() {
        // このテスト自身の行に当たらないよう、つないで作る
        let pat = ["cx", ".quit()"].concat();
        let mut found = Vec::new();
        let mut dirs = vec![std::path::PathBuf::from(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src"
        ))];
        while let Some(dir) = dirs.pop() {
            for entry in std::fs::read_dir(&dir).expect("src を読める") {
                let path = entry.expect("項目を読める").path();
                if path.is_dir() {
                    dirs.push(path);
                } else if path.extension().is_some_and(|e| e == "rs") {
                    let text = std::fs::read_to_string(&path).expect("読める");
                    for (i, line) in text.lines().enumerate() {
                        let code = line.split("//").next().unwrap_or("");
                        // 窓が閉じた後の終わり（main.rs の on_window_closed）は、行の終わりの注で許す
                        if code.contains(&pat) && !line.contains("窓が閉じた後") {
                            found.push(format!(
                                "{}:{}",
                                path.file_name().unwrap().to_string_lossy(),
                                i + 1
                            ));
                        }
                    }
                }
            }
        }
        found.sort();
        let allowed: Vec<String> = found
            .iter()
            .filter(|f| f.starts_with("quit.rs:"))
            .cloned()
            .collect();
        let others: Vec<&String> = found.iter().filter(|f| !allowed.contains(f)).collect();
        assert!(
            others.is_empty(),
            "終わらせるときは JadeApp::quit_after_writes を通す: {others:#?}"
        );
    }
}
