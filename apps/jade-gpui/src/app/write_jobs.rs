//! 複数のメモを 1 件ずつ書く（タグの名前の変更・その取り消し・リンクの書き換え）。画面の外（裏）で動かし、
//! 書いた件数を `progress` に足していく（処理中の箱の「n / m 件」。Electron 版の tagrename.js の writeAll と setProgress）。
//! 1 件書けなくても止めずに続け、書けなかったものを最後にまとめて返す（今までの rewrite_memos と同じ扱い）

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;
use crate::i18n::tf;

/// 書く 1 件
pub(super) struct WriteJob {
    /// 仮想パス（知らせに使う）
    pub file: String,
    /// 実際のファイル
    pub path: PathBuf,
    pub raw: Option<String>,
    pub body: String,
    /// 読み込んだときの更新日時。他のアプリで更新されていて中身も違えば書かない（保存と同じ確かめ）
    pub base_ms: f64,
    /// 書く直前のディスクの中身が、これ（frontmatter, 本文）のときだけ書く（元に戻すとき。一覧ではなくディスクで、書き換えた後に
    /// 変わっていないかを見る。基準の更新日時は、そのとき読んだもの）。違えば「書き換えた後に変更されています」
    pub expect: Option<(Option<String>, String)>,
}

/// 書いた結果
#[derive(Debug, PartialEq)]
pub(super) struct WriteResult {
    /// 書けた `jobs` の位置（並びは jobs と同じ）
    pub done: Vec<usize>,
    /// 書けなかったもの（jobs の位置と「仮想パス（理由）」の知らせ）
    pub failed: Vec<(usize, String)>,
}

/// 1 件書く。書けたら書いた後の更新日時、書けなければ「仮想パス（理由）」。書く中で止まった（panic）ときも知らせにして返す（握りつぶさない）
fn write_one(j: &WriteJob, history: Option<&Path>) -> Result<f64, String> {
    let label = || super::rename::memo_label(&j.file);
    let base = match &j.expect {
        None => j.base_ms,
        Some((raw, body)) => match jade_core::save::read_on_disk(&j.path) {
            Ok(d) if d.raw == *raw && d.body == *body => d.updated_ms,
            _ => {
                return Err(tf!(
                    "{label}（書き換えた後に変更されています）",
                    label = label()
                ));
            }
        },
    };
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        // 前の版は履歴のスレッドに頼む（保存の版と同じ順に並べる。残せなければ history_move が errors.log に残す）
        crate::history_move::save_memo_in(
            history,
            &j.path,
            j.raw.as_deref(),
            &j.body,
            Some(base),
            false,
            false,
        )
    }));
    match r {
        Ok(Ok((saved, _kept))) => Ok(saved.updated_ms),
        // 書けなかった理由の書き方は Electron 版の tagrename.js 113 行と同じ（フォルダ/題（他のアプリで更新されています））
        Ok(Err(jade_core::save::SaveError::Conflict)) => Err(tf!(
            "{label}（他のアプリで更新されています）",
            label = super::rename::memo_label(&j.file)
        )),
        Ok(Err(e)) => Err(tf!(
            "{label}（{e}）",
            label = super::rename::memo_label(&j.file),
            e = e
        )),
        Err(_) => Err(tf!(
            "{label}（書く途中で止まりました）",
            label = super::rename::memo_label(&j.file)
        )),
    }
}

/// `jobs` を順に書く。前の版は `history` に残す。1 件書くたびに `progress` を 1 足す
pub(super) fn write_jobs(
    jobs: &[WriteJob],
    history: Option<&Path>,
    progress: &AtomicUsize,
) -> WriteResult {
    let mut result = WriteResult {
        done: Vec::new(),
        failed: Vec::new(),
    };
    for (i, j) in jobs.iter().enumerate() {
        match write_one(j, history) {
            Ok(_) => result.done.push(i),
            Err(msg) => result.failed.push((i, msg)),
        }
        progress.fetch_add(1, Ordering::Relaxed);
    }
    result
}

/// 書く前に外したもの（Err: 知らせ）と書いたもの（Ok: jobs の位置）を書く順に並べた `order` と、書いた結果から、
/// 書けたものの位置（書く順）と、知らせの並び（外したもの・書けなかったものを書く順に混ぜる）を作る
pub(super) fn merge_order(
    order: Vec<Result<usize, String>>,
    r: &WriteResult,
) -> (Vec<usize>, Vec<String>) {
    let mut done = Vec::new();
    let mut failed = Vec::new();
    for o in order {
        match o {
            Err(msg) => failed.push(msg),
            Ok(i) => match r.failed.iter().find(|(f, _)| *f == i) {
                Some((_, msg)) => failed.push(msg.clone()),
                None if r.done.contains(&i) => done.push(i),
                None => {}
            },
        }
    }
    (done, failed)
}

impl JadeApp {
    /// `jobs` を 1 件ずつ書き、その間は処理中の箱（`label`・「n / m 件」）を出す。書き終えたら `finish` を呼ぶ。
    /// 1 件ごとに、画面の側で未保存の変更が無いかを確かめ直してから（あれば `file` + `dirty_msg` を知らせにして飛ばす）、
    /// 裏で書く（Electron 版の tagrename.js 104 行の isKeyDirty）。書いている間は、箱が操作とキーを止め（フォーカスも箱の側。
    /// busy.rs）、ウィンドウは閉じず、アプリを終わらせる求めは書き終えてから行う（quit.rs）
    pub(super) fn write_in_background(
        &mut self,
        label: &'static str,
        jobs: Vec<WriteJob>,
        dirty_msg: &'static str,
        finish: impl FnOnce(&mut Self, &[WriteJob], WriteResult, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        let history = jade_core::history::default_root();
        if jobs.is_empty() {
            let r = write_jobs(&jobs, history.as_deref(), &AtomicUsize::new(0));
            return finish(self, &jobs, r, cx);
        }
        self.begin_writes();
        let progress = self.begin_busy_counted(label, jobs.len(), cx);
        let jobs = std::sync::Arc::new(jobs);
        cx.spawn(async move |this, cx| {
            let mut r = WriteResult {
                done: Vec::new(),
                failed: Vec::new(),
            };
            // 書けたメモと、書いた後の更新日時（meta_written に覚える）
            let mut written: Vec<(String, f64)> = Vec::new();
            for i in 0..jobs.len() {
                let file = jobs[i].file.clone();
                // アプリが無くなっていれば（閉じた）、書かない
                let dirty = this
                    .update(cx, |this, cx| this.file_is_dirty(&file, cx))
                    .unwrap_or(true);
                if dirty {
                    r.failed.push((
                        i,
                        format!("{}{dirty_msg}", super::rename::memo_label(&file)),
                    ));
                } else {
                    // 1 件ずつ保存の列に入れる（R162 の 3）。1 件書き終えてから次を頼むので、その間に頼まれた保存は、残りの
                    //   一括の書き込みを待たずに書ける（一括で書くメモに未保存の変更があれば、上で飛ばす。書いた後に変わっていれば
                    //   write_one が断る）
                    let (j, h) = (jobs.clone(), history.clone());
                    let one = crate::save_queue::write(move || write_one(&j[i], h.as_deref()))
                        .await
                        .unwrap_or_else(|_| Err(crate::save_queue::gone_text().to_owned()));
                    match one {
                        Ok(ms) => {
                            r.done.push(i);
                            written.push((file, ms));
                        }
                        Err(msg) => r.failed.push((i, msg)),
                    }
                }
                progress.fetch_add(1, Ordering::Relaxed);
            }
            let _ = this.update(cx, |this, cx| {
                // 箱は、書いた中身を読み直し終えるまで出したまま（finish が start_loading を呼ぶ）
                let (before, was) = (this.load_seq, this.reloading);
                // 一覧の読み直しの前に続けて変えるとき、書いた中身を元にする（meta_fresh・fresh_memos。R86）
                for (file, ms) in written {
                    this.note_written(file, ms);
                }
                finish(this, &jobs, r, cx);
                this.end_busy_after_reload(before, was, cx);
                this.after_writes(cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// 編集欄に未保存の変更があるメモか
    pub(super) fn file_is_dirty(&self, file: &str, cx: &App) -> bool {
        self.editors
            .get(file)
            .is_some_and(|e| e.editor.read(cx).is_dirty())
    }

    /// 書き換えられなかったメモを、閉じるまで残るエラーのお知らせで知らせる（Electron 版の tagrename.js 121〜126 行の
    /// reportFailed。その alert は、エラーのトーストになる。util.js 16 行）。先に出したお知らせ（「…に変えました」など）の
    /// 後に呼ぶと、そのお知らせの下に重ねて出す
    pub(super) fn report_failed(&mut self, lines: &[String]) {
        if lines.is_empty() {
            return;
        }
        self.notify_error(super::rename::rewrite_failed_text(lines));
    }

    /// 描くたびに: 書けなかった知らせが待っていれば、確認の窓で出す
    /// （処理中の箱の間のフォーカスは、上に出る画面に共通の決まり。app/focus.rs の modal_focus_frame）
    pub(super) fn busy_frame(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy.is_none()
            && let Some(text) = self.pending_report.take()
        {
            cx.defer_in(window, move |this, window, cx| {
                // 答えは使わない（知らせるだけ）。受け手を捨てても、答えるときに止まらない（ask.rs の answer）
                drop(this.ask(text, &["OK"], false, window, cx));
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn mtime_ms(p: &Path) -> f64 {
        fs::metadata(p)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0., |d| d.as_secs_f64() * 1000.)
    }

    /// 外したもの・書けなかったもの・書けたものが混ざったとき: 書けたものは書く順の位置、知らせは書く順に混ぜる
    #[test]
    fn merge_order_keeps_write_order() {
        let order = vec![
            Ok(0),
            Err("V/a（未保存の編集があります）".to_owned()),
            Ok(1),
            Ok(2),
            Err("V/b（未保存の編集があります）".to_owned()),
        ];
        let r = WriteResult {
            done: vec![0, 2],
            failed: vec![(1, "V/c.md（理由）".to_owned())],
        };
        assert_eq!(
            merge_order(order, &r),
            (
                vec![0, 2],
                vec![
                    "V/a（未保存の編集があります）".to_owned(),
                    "V/c.md（理由）".to_owned(),
                    "V/b（未保存の編集があります）".to_owned(),
                ]
            )
        );
    }

    /// 元に戻す（expect あり）: 書く直前のディスクの中身が書き換えた後のままなら、一覧の基準が古くても書く。
    /// 変わっていれば書かずに「書き換えた後に変更されています」（R86。一覧ではなくディスクで見る）
    #[test]
    fn undo_checks_the_disk_not_the_vault() {
        let dir = std::env::temp_dir().join(format!("jade-write-jobs-x-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let (a, b) = (dir.join("a.md"), dir.join("b.md"));
        fs::write(&a, "---\nstatus: done\n---\n#new a\n").unwrap();
        fs::write(&b, "---\nstatus: done\n---\n#new b\n").unwrap();
        let job = |file: &str, path: &Path, after: &str| WriteJob {
            file: file.into(),
            path: path.to_path_buf(),
            raw: Some("status: done".into()),
            body: "#old\n".into(),
            // 一覧の古い基準（書き換える前に読んだもの）
            base_ms: mtime_ms(path) - 60_000.,
            expect: Some((Some("status: done".into()), after.into())),
        };
        let jobs = [
            job("V/a.md", &a, "#new a\n"),
            job("V/b.md", &b, "#別の本文\n"),
        ];
        let r = write_jobs(&jobs, None, &AtomicUsize::new(0));
        assert_eq!(
            r,
            WriteResult {
                done: vec![0],
                failed: vec![(1, "V/b（書き換えた後に変更されています）".into())],
            }
        );
        assert_eq!(
            fs::read_to_string(&a).unwrap(),
            "---\nstatus: done\n---\n#old\n"
        );
        assert_eq!(
            fs::read_to_string(&b).unwrap(),
            "---\nstatus: done\n---\n#new b\n"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    /// 前の版を履歴に残す（history を渡したとき）
    #[test]
    fn keeps_history_when_given() {
        let dir = std::env::temp_dir().join(format!("jade-write-jobs-h-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let (a, hist) = (dir.join("a.md"), dir.join("hist"));
        fs::write(&a, "#old").unwrap();
        let jobs = [WriteJob {
            file: "V/a.md".into(),
            path: a.clone(),
            raw: None,
            body: "#new".into(),
            base_ms: mtime_ms(&a),
            expect: None,
        }];
        let r = write_jobs(&jobs, Some(&hist), &AtomicUsize::new(0));
        // 版は履歴のスレッドで書く（R162 の 3）
        crate::history_move::wait_idle();
        assert_eq!(r.done, vec![0]);
        let kept: Vec<_> = walk(&hist);
        assert!(
            kept.iter()
                .any(|p| fs::read_to_string(p).is_ok_and(|t| t == "#old")),
            "履歴に前の版が無い: {kept:?}"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    /// 保存の版（履歴のスレッドに並んでいる）の後に、一括で書いた版が並ぶ（版の順が入れ替わって見えない。R162 の 3 のレビュー）。
    /// 履歴のスレッドを遅いディスクで混ませ、その間に一括で書く
    #[test]
    fn 一括で書く版は保存の版の後に並ぶ() {
        let dir = std::env::temp_dir().join(format!("jade-write-jobs-q-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let (a, hist) = (dir.join("a.md"), dir.join("hist"));
        fs::write(&a, "#最初").unwrap();
        jade_core::slow_io::set_delay_ms(60);
        for i in 0..3 {
            drop(crate::history_move::queue_snapshot(
                hist.clone(),
                a.clone(),
                format!("#保存{i}"),
            ));
        }
        let jobs = [WriteJob {
            file: "V/a.md".into(),
            path: a.clone(),
            raw: None,
            body: "#一括".into(),
            base_ms: mtime_ms(&a),
            expect: None,
        }];
        let r = write_jobs(&jobs, Some(&hist), &AtomicUsize::new(0));
        jade_core::slow_io::set_delay_ms(0);
        crate::history_move::wait_idle();
        assert_eq!(r.done, vec![0]);
        // 新しい順。一番新しい版は、一括で書く前の中身
        let versions = jade_core::history::list(&hist, &a);
        let newest = jade_core::history::read(&hist, &a, &versions[0]).unwrap();
        assert_eq!(newest, "#最初", "版の順が入れ替わった: {versions:?}");
        let _ = fs::remove_dir_all(&dir);
    }

    fn walk(dir: &Path) -> Vec<PathBuf> {
        let mut out = Vec::new();
        for e in fs::read_dir(dir).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                out.extend(walk(&p));
            } else {
                out.push(p);
            }
        }
        out
    }

    /// 一時フォルダの 2 件: 1 件目は読み込んだときのまま（書く）、2 件目は他のアプリで更新された（書かずに知らせ、続ける）
    #[test]
    fn writes_one_by_one_and_reports_conflicts() {
        let dir = std::env::temp_dir().join(format!("jade-write-jobs-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let (a, b) = (dir.join("a.md"), dir.join("b.md"));
        fs::write(&a, "#old a").unwrap();
        fs::write(&b, "#old b").unwrap();
        let jobs = [
            WriteJob {
                file: "V/a.md".into(),
                path: a.clone(),
                raw: None,
                body: "#new a".into(),
                base_ms: mtime_ms(&a),
                expect: None,
            },
            WriteJob {
                file: "V/b.md".into(),
                path: b.clone(),
                raw: None,
                body: "#new b".into(),
                // 読み込んだ後に更新された
                base_ms: mtime_ms(&b) - 60_000.,
                expect: None,
            },
        ];
        let progress = AtomicUsize::new(0);
        let r = write_jobs(&jobs, None, &progress);
        assert_eq!(
            r,
            WriteResult {
                done: vec![0],
                failed: vec![(1, "V/b（他のアプリで更新されています）".into())],
            }
        );
        assert_eq!(fs::read_to_string(&a).unwrap(), "#new a");
        assert_eq!(fs::read_to_string(&b).unwrap(), "#old b");
        assert_eq!(progress.load(Ordering::Relaxed), 2);
        let _ = fs::remove_dir_all(&dir);
    }
}
