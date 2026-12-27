//! 読み込み・監視・検索・一覧の選択

use super::*;
use crate::i18n::tf;

/// 読み直しの後に、開いているタブの中身を開き直すファイル（None なら、開いているものをそのまま残す）。
/// 保存前の新しいメモとヘルプは Vault に無いので開き直さない（Electron 版もヘルプは別のキーで持ち、読み直しで閉じない）
/// フォルダ（ルート）を開いて読み終えたときの知らせ。`folders` は読んだメモのフォルダ（仮想パス）
///   文は Electron 版の vault.js 175 行と同じ
fn opened_root_notice(name: &str, folders: &[&str]) -> String {
    let n = folders
        .iter()
        .filter(|f| crate::vpath::is_inside(f, name))
        .count();
    tf!("「{name}」を開きました（{n}件）", name = name, n = n)
}

/// 開いたフォルダ（ルート）そのものを読めなかったときの知らせ。`roots` は（名前, 場所）
///   Electron 版の vault.js 64 行と同じ文。理由は scan.rs の「フォルダを読めませんでした: 」の後ろ（OS の理由）
pub(super) fn root_load_failures(roots: &[(&str, &Path)], errors: &[ScanError]) -> Vec<String> {
    roots
        .iter()
        .filter_map(|(name, dir)| {
            let e = errors.iter().find(|e| e.path == *dir)?;
            let why = e
                .message
                .strip_prefix("フォルダを読めませんでした: ")
                .unwrap_or(&e.message);
            Some(tf!(
                "「{name}」を読み込めませんでした: {why}",
                name = name,
                why = why
            ))
        })
        .collect()
}

fn reopen_after_reload(file: &str) -> Option<&str> {
    Some(file).filter(|f| !f.is_empty() && !help::is_help(f))
}

/// 前回のタブを、何として開き直すか
#[derive(Debug, PartialEq, Eq)]
enum Restore {
    /// Vault のメモ（番号）
    Memo(usize),
    /// メモ以外のファイル（画像のタブ）
    File,
    /// ヘルプ
    Help,
}

/// 読み込みのキャッシュの、`files`（このアプリが書いたファイル）の覚えを古いことにする（次の読み直しで必ず読む。覚えのメモは残す。R86）
fn mark_written_stale<'a>(
    caches: &mut [ScanCache],
    files: impl Iterator<Item = &'a String> + Clone,
) {
    for cache in caches {
        for f in files.clone() {
            cache.mark_stale(f);
        }
    }
}

/// 前回のタブ `file` を開き直すか（`memo` は Vault での番号、`is_file` はメモ以外のファイルの一覧にあるか）。
/// どれでもなければ、ファイルが無くなったので捨てる
fn restore_source(file: &str, memo: Option<usize>, is_file: bool) -> Option<Restore> {
    match (memo, is_file) {
        (Some(idx), _) => Some(Restore::Memo(idx)),
        (None, true) => Some(Restore::File),
        // Electron 版 nav.js 313 行と同じく、ヘルプのタブも戻す
        (None, false) if help::is_help(file) => Some(Restore::Help),
        (None, false) => None,
    }
}

impl JadeApp {
    /// フォルダの読み込み（初回と読み直し）。画面を止めないようバックグラウンドで行う
    pub(super) fn start_loading(&mut self, cx: &mut Context<Self>) {
        let _span = crate::jank::span("読み直しを始める");
        // フォルダの外のメモは、別に読む（つながらない共有のファイルが 1 つあっても、一覧を待たせない）
        self.start_loose_reads(cx);
        if self.reloading {
            self.reload_again = true;
            return;
        }
        self.reloading = true;
        // 読み直しの番号（書き終えた箱は、書いた中身を読む番号の読み直しが終わるまで出す。busy.rs）
        self.load_seq += 1;
        let load_id = self.load_seq;
        let roots = self.roots.clone();
        let mut caches = std::mem::take(&mut self.caches);
        // このアプリが書いたファイルは、更新日時と大きさが前と同じでも読み直す（目盛りの粗いドライブで、同じ目盛りの中で
        //   同じ大きさに書くと、キャッシュの古いメモを使い、一覧が古いまま残るため。open.rs の note_written。R86）
        mark_written_stale(&mut caches, std::mem::take(&mut self.reread_files).iter());
        self.load_progress.store(0, Ordering::Relaxed);
        let progress = self.load_progress.clone();
        // 初めての読み込みの間は、見つけたメモの数を出し続ける（大きいフォルダで、止まっていないと分かるように）
        if self.vault.is_none() {
            cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(PROGRESS_INTERVAL).await;
                    let loading = this.update(cx, |this, cx| {
                        let loading = matches!(this.load, Load::Loading);
                        if loading {
                            cx.notify();
                        }
                        loading
                    });
                    if !loading.unwrap_or(false) {
                        break;
                    }
                }
            })
            .detach();
        }
        // 起動のときは 2 段で読む。1 段目は前の起動のキャッシュだけで一覧を作って先に出し（フォルダをたどるのを
        // 待たない。Electron 版の vault.js 367〜387 行の loadCached）、2 段目でフォルダを読み直して差し替える
        let two_stage = self.vault.is_none() && caches.is_empty();
        cx.spawn(async move |this, cx| {
            let mut caches = caches;
            if two_stage {
                let roots = roots.clone();
                let (cached, loaded) = cx
                    .background_executor()
                    .spawn(async move {
                        let cached: Vec<ScanCache> =
                            roots.iter().map(crate::scan_cache::load).collect();
                        let loaded = first_load::load_cached(&cached);
                        (cached, loaded)
                    })
                    .await;
                caches = cached;
                if let Some(loaded) = loaded {
                    let _ = this.update(cx, |this, cx| this.on_loaded(loaded, cx));
                }
                // 確かめのため: 環境変数 JADE_TEST_SLOW_LOAD_MS があれば、2 段目をその分だけ遅らせる（1 段目だけが
                // 出ている間を画面で見る。Electron 版の vault.js 400〜405 行の KM_TEST_SLOW_ROOT と同じ使い方）
                if let Some(ms) = first_load::test_slow_ms() {
                    cx.background_executor().timer(ms).await;
                }
            } else if let Some(ms) = first_load::e2e_slow_reload_ms() {
                // E2E のときだけ: 起動の後の読み直しを遅らせる（書いた後、一覧が古いままの間の操作を確かめる）
                cx.background_executor().timer(ms).await;
            }
            let loaded = cx
                .background_executor()
                .spawn(async move { load_all(&roots, caches, &progress) })
                .await;
            if !two_stage && let Some(ms) = first_load::e2e_slow_apply_ms() {
                // E2E のときだけ: 読み終えた結果を当てるのを遅らせる（読んだ後に名前を変えた・消したなど、結果がその間の操作より
                //   古いときの片付けを確かめる。R103）
                cx.background_executor().timer(ms).await;
            }
            // 読み終わる前にウィンドウが閉じられていれば、更新先が無いので結果は捨てる（失敗ではない）
            let _ = this.update(cx, |this, cx| {
                this.on_loaded(loaded, cx);
                this.reload_done(load_id, cx);
                this.notify_reloaded(load_id);
            });
        })
        .detach();
    }

    /// 「再読み込み」を押した後に始まった読み直し（`id`）が終わったら、読み直したと知らせる
    fn notify_reloaded(&mut self, id: u64) {
        if let Some((_, name)) = self.reload_notice.take_if(|(wait, _)| id >= *wait) {
            self.notify(tf!("「{name}」を読み直しました", name = name));
        }
    }

    pub(super) fn on_loaded(&mut self, loaded: Loaded, cx: &mut Context<Self>) {
        let _span = crate::jank::span("読み直しを当てる");
        // 読み直すきっかけ（監視が拾った変更・ウィンドウに戻った）で、描いた画像の書き換わりも見る
        self.refresh_images(cx);
        for e in &loaded.errors {
            eprintln!("読めませんでした: {} ({})", e.path.display(), e.message);
        }
        let first = self.vault.is_none();
        // この読み直しの最中に、別の読み直しの求め（このアプリでの名前の変更・移動・削除・作成、監視が拾った変更）があった。
        //   この結果は、その変更より前にフォルダを読んだものかもしれない（古い）。名前を変えたメモは古い結果に無いので、
        //   「消えた」として出しているメモを外し、タブを閉じていた（R103）。古いかもしれない間は、無いことを理由にした片付け
        //   （タブを閉じる・出しているメモを外す・下書きを新しいメモにする）をせず、すぐ続く読み直しに任せる。
        //   読み直しの最中に毎回別の求めが来る間（OneDrive・Box Drive の同期など）は、外で消えたメモのタブを閉じる片付けも
        //   求めが止むまで回らない（消しはしないので、求めが止めば片付く）。出しているメモは仮想パス（MemoRef）で持つので、
        //   古い結果の間に並びがずれても、別のメモを指さない
        //   列が移した・消したファイルを、画面がまだ当てていない間に読んだ結果も、同じく古い道のメモが無いだけかもしれない。
        //   ステータスを変えた直後にプレビューのタブのメモを移すと、ステータスが起こした読み直しが、移し終えてから当てるまでの
        //   間に終わり、タブを閉じていた（R162 の 3）。移動を当てた後に、移動の知らせが読み直す（move_memo.rs など）
        let stale = self.reload_again || crate::save_queue::moves_unapplied();
        eprintln!(
            "{}: メモ {} 件（{} 件を読んだ）{:.0} ms",
            if loaded.from_cache {
                "キャッシュから"
            } else if first {
                "読み込み"
            } else {
                "読み直し"
            },
            loaded.vault.len(),
            loaded.reread,
            loaded.elapsed.as_secs_f64() * 1000.0
        );
        // 開いているメモを覚えておく（編集欄は残るので、表示位置・カーソル・未保存の変更もそのまま）
        let mut keep = match (&self.vault, &self.doc) {
            // 新しいメモは、保存してファイルができていれば、その名前で開き直す
            (Some(_), Some(d)) => reopen_after_reload(&d.editor.read(cx).file).map(str::to_owned),
            // フォルダを 1 つも開いていない間に出していた、フォルダの外のメモ（下の adopt_loose で、いつものメモになることがある）
            (None, Some(d)) => {
                Some(d.editor.read(cx).file.clone()).filter(|f| crate::vpath::is_loose(f))
            }
            _ => None,
        };
        let quick = self.quick_before_reload(cx);
        let selected_file = self
            .results
            .get(self.cursor)
            .and_then(|&i| self.vault.as_ref().map(|v| v.memos()[i].file.clone()));

        // 読み直しの前の一覧にあった、開いているメモ（外のアプリで消えたことを知らせるため）
        let was_listed: HashSet<String> = self
            .vault
            .as_ref()
            .map(|v| {
                self.editors
                    .keys()
                    .filter(|f| v.find(f).is_some())
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        let vault = Rc::new(loaded.vault);
        self.vault = Some(vault.clone());
        // 名前の大文字・小文字だけが外で変わったメモの編集欄を、一覧の名前に付け替える。結果が古いかもしれない間（stale）は、
        //   このアプリで変えた名前を前の名前に戻してしまうので、続く読み直しに任せる
        if !loaded.from_cache && !stale {
            for (from, to) in self.follow_case_renames(&vault, cx) {
                if keep.as_ref() == Some(&from) {
                    keep = Some(to);
                }
            }
        }
        // フォルダの外のメモのうち、一覧に入ったもの（後からそのフォルダを開いた など）は、いつものメモにする
        if !loaded.from_cache {
            for (from, to) in self.adopt_loose(&vault, cx) {
                if keep.as_ref() == Some(&from) {
                    keep = Some(to);
                }
            }
        }
        // 起動の経過（JADE_STARTUP_TRACE）に、一覧を当てた時を残す（tools/perf/run.mjs の「起動して一覧が出るまで」）
        crate::trace_startup(if loaded.from_cache {
            "list_cached"
        } else {
            "list_ready"
        });
        // 前の Vault の見出しの候補は使わない（持ったままだと、前の Vault を放せない）
        self.heading_cache = None;
        // 入力候補・タグ欄・ステータス欄は、見せてよいメモだけから作る
        self.rebuild_shown(cx);
        self.tag_names = Rc::new(
            vault
                .tag_summary()
                .into_iter()
                .map(|t| (t.tag, t.memos))
                .collect(),
        );
        // 開いたフォルダそのものを読めなかったら知らせる（1 段目のキャッシュでは読んでいないので、2 段目だけ）
        if !loaded.from_cache {
            let roots: Vec<(&str, &Path)> = self
                .roots
                .iter()
                .map(|r| (r.name.as_str(), r.dir.as_path()))
                .collect();
            // 前の読み直しから読めないままのフォルダは、読み直すたびに知らせ直さない
            let before = root_load_failures(&roots, &self.scan_errors);
            let failures: Vec<String> = root_load_failures(&roots, &loaded.errors)
                .into_iter()
                .filter(|f| !before.contains(f))
                .collect();
            // 開いたばかりのフォルダは、読み終えたら中のメモの数を知らせる（読めなかったときは上の知らせだけ）
            if let Some(name) = self.opened_root.take()
                && !roots
                    .iter()
                    .any(|(n, d)| *n == name && loaded.errors.iter().any(|e| e.path == *d))
            {
                let folders: Vec<&str> = vault.memos().iter().map(|m| m.folder.as_str()).collect();
                self.notify(opened_root_notice(&name, &folders));
            }
            if !failures.is_empty() {
                self.notify(failures.join("\n"));
            }
        }
        self.scan_errors = loaded.errors;
        // 1 段目（キャッシュだけの一覧）では、キャッシュを書き直さない。2 段目が読み直した結果を書く
        if !loaded.from_cache {
            self.last_reread = loaded.reread;
            self.caches = loaded.caches;
            // この読み直しの間に書いたファイル（次の読み直しで読む）は、書き出す控え（scan_cache.rs）でも古いことにする
            mark_written_stale(&mut self.caches, self.reread_files.iter());
            // 拡張子の件数は 2 段目（フォルダを読み直した結果）で決める（1 段目のキャッシュには無い）
            self.ext_counts = Rc::new(loaded.ext_counts);
            self.schedule_cache_save(cx);
        }
        self.dirs = loaded.dirs;
        self.files = Rc::new(loaded.files);
        // 右クリックのメニューのメモ・ファイルが無くなっていれば閉じる（出したままだと、見えないメニューが残る）。
        //   結果が古いかもしれないときは閉じない（stale。下のタブの片付けの keep・prune_gone_tabs と同じ）。消した直後に「元に戻す」で戻したメモを
        //   右クリックすると、戻す前に読んだ古い結果が当たってメニューが閉じ、続く読み直しでメモが一覧に戻っても、メニューは
        //   消えたままだった（stale-reload.test.mjs）。古い結果の間は、メニューは描かない（render_memo_menu などは、
        //   メモが無ければ出さない）だけで、続く読み直しでメモがあれば出し直し、無ければここで閉じる。描いていない間に
        //   押した・Esc を押したときは、そこで閉じる（ctx_menu.rs の close_hidden_menus）
        if !stale {
            self.close_hidden_menus();
        }
        self.load = Load::Ready;
        // 1 段目の後も、2 段目の読み直しが続いている（その間の読み直しの求めは、2 段目の後に回す）
        self.reloading = loaded.from_cache;

        let text = self.search.read(cx).text().to_owned();
        if first {
            self.apply_search(&text, cx);
        } else {
            self.update_results(&text, cx);
        }
        // 一覧で選んでいたメモを、読み直しの後も選んだままにする
        if let Some(pos) = selected_file
            .and_then(|f| vault.find(&f))
            .and_then(|idx| self.results.iter().position(|&i| i == idx))
        {
            self.cursor = pos;
        }
        // 起動の 1 段目（控え）で元のメモに結び付けた下書きのうち、2 段目で元のファイルが無かったものを、新しいメモにする
        //   （drafts.rs の orphan_unverified）。外での削除の知らせ（notify_reloaded_tabs）より先に、編集欄の一覧から外す。
        //   出していたメモを新しいメモに切り替えたら、下の keep で出しているものを消さない
        if !loaded.from_cache && !stale {
            let orphaned = self.orphan_unverified(&vault, cx);
            if keep.as_ref().is_some_and(|f| orphaned.contains(f)) {
                keep = None;
            }
        }
        // 開いたことのある編集欄に、ファイルの新しい中身を知らせる（未保存の変更があるものは、そのまま残る）
        let outdated = self.refresh_editors(&vault, loaded.started, cx);
        self.notify_reloaded_tabs(&vault, &was_listed, &outdated, cx);
        self.refresh_other_pane(cx);
        if let Some(kept) = quick {
            self.quick_after_reload(kept, cx);
        }
        if let Some(f) = self.pending_open.take() {
            match vault.find(&f) {
                Some(idx) => {
                    self.open_memo(idx, Jump::Top, cx);
                    // 作ったメモの本文へフォーカスを移す（Electron 版の createMemo → openMemo と同じ）
                    self.focus_doc = true;
                    // 開いたメモを前に出したままにする（読み直しの前に出していたメモを、下で開き直さない。
                    //   削除を元に戻したとき、隣のタブへ戻っていた。R95）
                    keep = None;
                }
                // まだ読めていない（監視の読み直しを待つ）
                None => self.pending_open = Some(f),
            }
        }
        if let Some(file) = keep {
            match vault.find(&file) {
                // 同じ名前の別の編集欄があるとき（外で消されたメモの、未保存の変更があるタブ）は、そちらへ入れ替えない（activate_tab と同じ）
                Some(idx)
                    if self.doc.as_ref().is_some_and(|d| {
                        self.editor_of(&vault, idx, cx).as_ref() != Some(&d.editor)
                    }) =>
                {
                    if let Some(d) = &mut self.doc {
                        d.memo = None;
                    }
                }
                Some(idx) => self.open_memo(idx, Jump::Keep, cx),
                // 画像のファイルのタブは、メモの一覧には無いので、ファイルがある限りそのまま
                None if self.files.iter().any(|f| f.file == file) => {}
                // フォルダの外のメモの片付けは、そのファイルを読んだとき（loose.rs の on_loose_read）
                None if crate::vpath::is_loose(&file) => {}
                None => {
                    // 編集中のものは残す（保存すれば作り直せる）。知らせは notify_reloaded_tabs が出す
                    //   （未保存でなければ、Electron 版と同じくタブを外すだけで知らせない）
                    // 表のセルに打った、まだ確定していない字も、編集中とみなす（タブを外すと打った字が消えた）
                    let dirty = self.editors.get(&file).is_some_and(|e| {
                        let ed = e.editor.read(cx);
                        ed.is_dirty() || ed.has_pending_input(cx)
                    });
                    // 結果が古いかもしれないときは外さない（stale。名前を変えた直後など）
                    if !dirty && !stale {
                        self.doc = None;
                    }
                }
            }
        }

        // 前に新しいメモとして戻した下書きの、元のファイルが読み直しで見つかれば、元のメモに戻す（最初の読み込みでは空）
        self.relink_orphans(&vault, cx);
        if first {
            self.start_watching(cx);
        }
        // 前回開いていたタブを開き直すのは、ふつうは起動の 1 段目（控えだけの一覧）。ただ、控えに無いメモのタブがあれば
        //   （作ったばかりで、控えに書く前に終わったメモ）、1 段目では「無くなった」として捨ててしまうので、2 段目（フォルダを
        //   読み直した一覧）まで待つ（R107。分割した右のペインでは、ペインごと閉じていた）。待つ間は、前回の並びを覚えたまま
        //   （tabs_restored が false の間は、ui-state.json にも前回の並びを書く）
        let restore_now = if first {
            let wait = loaded.from_cache && self.restore_needs_full_list(&vault);
            self.restore_waiting = wait;
            !wait
        } else {
            !loaded.from_cache && std::mem::take(&mut self.restore_waiting)
        };
        if restore_now {
            // 前回開いていたタブを開き直す（設定の「最初に開くもの」がようこそ画面なら開かない。下書きは戻す）
            let welcome = crate::prefs::startup_welcome();
            let left = std::mem::take(&mut self.restore_tabs);
            let right = std::mem::take(&mut self.restore_right_tabs);
            self.tabs_restored = true;
            let (left, right) = if welcome {
                (Vec::new(), Vec::new())
            } else {
                (left, right)
            };
            self.restore_tab_list(&vault, &left, cx);
            // 前回の未保存の下書きを、タブとして戻す
            self.restore_drafts(&vault, &right, cx);
            // 前回最後に開いていたメモを開く（分割していたときは、左のペインのタブのうち最後に開いていたもの）
            if welcome {
                self.loose_tabs.clear();
            }
            let last = if right.is_empty() && !self.loose_tabs.iter().any(|t| t.right) {
                self.marks.recent().first().cloned()
            } else {
                self.most_recent_of(&self.with_loose_tabs(left.clone(), false))
            };
            if self.doc.is_none()
                && !welcome
                && let Some(f) = last
            {
                match vault.find(&f) {
                    Some(idx) => self.open_memo(idx, Jump::Top, cx),
                    // フォルダの外のメモなら、読めたときに出す
                    None => {
                        self.show_loose_when_read(&f, None);
                        self.stand_in_for_loose(cx);
                    }
                }
            }
            if !right.is_empty() {
                self.restore_right_pane(&vault, &right, cx);
            } else if let Some(f) = self.most_recent_of(&self.with_loose_tabs(Vec::new(), true)) {
                // 右のタブがフォルダの外のメモだけなら、ペインも読めたときに作る
                self.show_loose_when_read(&f, None);
            }
        }
        // 前回のタブと下書きのうち、もう読めているフォルダの外のメモの分（まだの物は、読めたときに戻す）
        self.restore_loose(cx);
        // ファイルが無くなったメモのタブを外す（起動の 2 段目で、キャッシュには有ったが実際には無かったメモも。tab_prune.rs）
        //   結果が古いかもしれないときは、すぐ続く読み直しに任せる（stale）
        if !stale {
            self.prune_gone_tabs(&vault, cx);
        }
        if !self.reloading && std::mem::take(&mut self.reload_again) {
            self.start_loading(cx);
        }
        cx.notify();
    }

    /// 前回のタブを、今のペインに開き直す（中身は開かない。ピン留めも戻す）
    fn restore_tab_list(&mut self, vault: &Rc<Vault>, files: &[String], cx: &mut Context<Self>) {
        let _span = crate::jank::span("読み直し: タブを戻す");
        for f in files {
            let file = self.files.iter().find(|x| &x.file == f).cloned();
            let editor = match restore_source(f, vault.find(f), file.is_some()) {
                Some(Restore::Memo(idx)) => Some(self.editor_for(vault, idx, cx)),
                Some(Restore::File) => file.and_then(|file| self.image_editor_for(&file, cx)),
                Some(Restore::Help) => Some(self.help_editor(cx)),
                None => None,
            };
            if let Some(editor) = editor {
                self.tabs.open(editor.clone(), false);
                if self.restore_pinned.contains(f) {
                    self.tabs.toggle_pin(&editor);
                }
            }
        }
    }

    /// 前回のタブ（左右のペイン）に、`vault`（起動の 1 段目の控えだけの一覧）では開き直せないものがあるか（R107）
    fn restore_needs_full_list(&self, vault: &Vault) -> bool {
        self.restore_tabs
            .iter()
            .chain(&self.restore_right_tabs)
            .any(|f| {
                restore_source(f, vault.find(f), self.files.iter().any(|x| &x.file == f)).is_none()
            })
    }

    /// `files` のうち、最後に開いたメモ（最近開いたメモの順で一番前のもの）
    pub(super) fn most_recent_of(&self, files: &[String]) -> Option<String> {
        self.marks
            .recent()
            .iter()
            .find(|f| files.contains(f))
            .cloned()
    }

    /// 前回分割していたときの、右のペインを作り直す。左のペインに開いたメモは入れない
    fn restore_right_pane(&mut self, vault: &Rc<Vault>, files: &[String], cx: &mut Context<Self>) {
        let _span = crate::jank::span("読み直し: 右のペインを戻す");
        let files: Vec<String> = files
            .iter()
            .filter(|f| self.pane_of_file(f, cx).is_none())
            .cloned()
            .collect();
        if files.is_empty() {
            return;
        }
        self.other = Some(Pane {
            doc: None,
            tabs: Default::default(),
        });
        self.switch_pane(cx);
        self.restore_tab_list(vault, &files, cx);
        let recent = self.most_recent_of(&self.with_loose_tabs(files, true));
        let show = recent
            .as_ref()
            .and_then(|f| self.tabs.items().iter().find(|t| &t.id.read(cx).file == f))
            .or(self.tabs.items().last())
            .map(|t| t.id.clone());
        // 最後に見ていたのがフォルダの外のメモなら、読めたときに、下で出すタブと入れ替える
        if let Some(f) = recent {
            self.show_loose_when_read(&f, show.as_ref());
        }
        match show {
            Some(editor) => {
                self.activate_tab(editor, cx);
                if !self.restore_active_right {
                    self.switch_pane(cx);
                }
            }
            None => self.close_empty_pane(cx),
        }
    }

    /// 書く予約のある読み込みのキャッシュを、今すぐ書く（終わるとき。予約の時間を待たずに終わると、次の起動の 1 段目が
    /// 前の一覧で始まり、終了中に名前を変えたメモなどが 2 段目まで消えて見える。Electron 版の memocache.js 64〜78 行の flush）。
    /// 読み直しの最中（caches を読み直しに渡している間）は、書くものが無いので何もしない
    pub fn flush_cache_save(&mut self) {
        // 書いた後の読み直しを始める前に終わるときも書く（書いたファイルの覚えの古い印を控えに残し、次の起動の 2 段目で
        //   読み直させる。mark_reread。R86）
        let pending = std::mem::take(&mut self.cache_save_pending);
        if !pending && self.reread_files.is_empty() {
            return;
        }
        // 予約の方は、もう書かない
        self.cache_save_seq += 1;
        for (root, cache) in self.roots.iter().zip(&self.caches) {
            crate::scan_cache::save(root, cache);
        }
    }

    /// 読み込みのキャッシュを、少し待ってからファイルに書く（続けて読み直したときに、何度も書かないように）
    fn schedule_cache_save(&mut self, cx: &mut Context<Self>) {
        let _span = crate::jank::span("読み込みの控えを予約する");
        self.cache_save_seq += 1;
        self.cache_save_pending = true;
        let seq = self.cache_save_seq;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(CACHE_SAVE_DELAY).await;
            let Ok(Some((roots, caches))) = this.update(cx, |this, _| {
                (this.cache_save_seq == seq).then(|| {
                    this.cache_save_pending = false;
                    (this.roots.clone(), this.caches.clone())
                })
            }) else {
                return;
            };
            cx.background_executor()
                .spawn(async move {
                    for (root, cache) in roots.iter().zip(&caches) {
                        crate::scan_cache::save(root, cache);
                    }
                })
                .await;
        })
        .detach();
    }

    /// ウィンドウに戻ったら読み直す（監視が効かない共有フォルダなどの変更も拾う。Electron 版の vault.js の
    /// focus → rescan と同じ）。読み直しは変わったファイルだけを読む
    pub fn rescan_on_activate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.observe_window_activation(window, |this, window, cx| {
            this.window_active = window.is_window_active();
            if !window.is_window_active() {
                // ほかの窓へ移ったら、リンクのプレビューを閉じる（Electron 版の linkpreview.js の blur と同じ）
                if let Some(doc) = &this.doc {
                    doc.editor.update(cx, |e, cx| e.close_preview(cx));
                }
                // 既定のアプリが前に出たら、開いている間の印を消す（Electron 版の fileviewer/index.js 40〜46 行の waitForBlur）
                let before = this.opening.len();
                this.opening.retain(|_, launched| !*launched);
                if this.opening.len() != before {
                    cx.notify();
                }
                // 右クリックのメニューも閉じる（Electron 版の ctxmenu.js 41 行の blur）
                if this.close_menus() {
                    cx.notify();
                }
                this.close_editor_menus(cx);
            } else {
                // ほかのアプリで Box Drive を入れた・同期フォルダを変えた・外したかもしれないので、場所を裏で読み直す（R175）
                crate::box_link::refresh();
                if this.vault.is_some() {
                    this.start_loading(cx);
                } else {
                    this.start_loose_reads(cx);
                }
            }
        })
        .detach();
    }

    /// フォルダの監視を始め、変更があれば読み直す
    pub(super) fn start_watching(&mut self, cx: &mut Context<Self>) {
        let _span = crate::jank::span("監視を始める");
        let roots = if first_load::e2e_no_watch() {
            &[]
        } else {
            self.roots.as_slice()
        };
        let watcher = watch::watch(roots);
        let dirty = watcher.dirty.clone();
        let retry = dirty.clone();
        self.watcher = Some(watcher);
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(RESCAN_INTERVAL).await;
                // フォルダを変えて監視を始め直したら、古い監視の見張りはやめる
                let current = this.update(cx, |this, _| {
                    this.watcher
                        .as_ref()
                        .is_some_and(|w| std::sync::Arc::ptr_eq(&w.dirty, &dirty))
                });
                if !current.unwrap_or(false) {
                    break;
                }
                if !dirty.swap(false, Ordering::Relaxed) {
                    continue;
                }
                // 画面が閉じられたら（更新先が無くなったら）監視をやめる
                if this.update(cx, |this, cx| this.start_loading(cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
        self.retry_watching(retry, cx);
    }

    /// 描いた画像のファイルの更新日時を読み直し、ほかのアプリで書き換わったものを、開いている編集欄に解き直させる
    ///   （Electron 版は、作り直した図を描き直す。image_stamps.rs）。ファイルを読むのは、画面のスレッドの外で行う
    ///   見比べるのは、開いている編集欄が描いた画像だけ（閉じたタブの画像は覚えから外す）。見比べている途中なら
    ///   重ねて走らせず、終わったときに、その間に読み直しがあったら、もう 1 回だけ走る
    fn refresh_images(&mut self, cx: &mut Context<Self>) {
        let _span = crate::jank::span("読み直し: 画像の更新を確かめる");
        if self.image_check != ImageCheck::Idle {
            self.image_check = ImageCheck::Again;
            return;
        }
        let open: std::collections::HashSet<PathBuf> = self
            .editors
            .values()
            .flat_map(|o| o.editor.read(cx).image_files())
            .collect();
        let seen = crate::image_stamps::keep_only(&open);
        if seen.is_empty() {
            return;
        }
        self.image_check = ImageCheck::Running;
        cx.spawn(async move |this, cx| {
            let fresh = cx
                .background_executor()
                .spawn(async move {
                    seen.into_iter()
                        .map(|p| {
                            let s = crate::image_stamps::stamp(&p);
                            (p, s)
                        })
                        .collect::<Vec<_>>()
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                let again = this.image_check == ImageCheck::Again;
                this.image_check = ImageCheck::Idle;
                let changed = crate::image_stamps::take_changed(fresh);
                if !changed.is_empty() {
                    crate::editor::forget_image_files(&changed);
                    for open in this.editors.values() {
                        open.editor
                            .update(cx, |e, cx| e.images_changed(&changed, cx));
                    }
                }
                if again {
                    this.refresh_images(cx);
                }
            });
        })
        .detach();
    }

    /// 監視を始められなかったルートを、WATCH_RETRY ごとに始め直す（Electron 版の main/vault.js 452 行の retryWatch）。
    ///   始め直せたら、監視していなかった間の変更を拾うために読み直す。届くかの確かめ（reach::probe。
    ///   届かなければ 2 秒待つ）と監視の始め直しは、画面のスレッドでは待たない
    fn retry_watching(
        &self,
        dirty: std::sync::Arc<std::sync::atomic::AtomicBool>,
        cx: &mut Context<Self>,
    ) {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(WATCH_RETRY).await;
                // 監視を始め直した（フォルダを変えた）・画面が閉じた・全部監視できたら、やめる
                let missing = this.update(cx, |this, _| {
                    this.watcher
                        .as_ref()
                        .filter(|w| std::sync::Arc::ptr_eq(&w.dirty, &dirty))
                        .map(|w| w.missing_roots())
                });
                let Ok(Some(missing)) = missing else { break };
                if missing.is_empty() {
                    break;
                }
                let flag = dirty.clone();
                let found = cx
                    .background_executor()
                    .spawn(async move {
                        missing
                            .into_iter()
                            .filter(|r| reach::probe(&r.dir, reach::PROBE_TIMEOUT).is_ok())
                            .filter_map(|r| {
                                watch::watch_root(&r, flag.clone()).ok().map(|w| (r, w))
                            })
                            .collect::<Vec<_>>()
                    })
                    .await;
                if found.is_empty() {
                    continue;
                }
                let adopted = this.update(cx, |this, cx| {
                    let Some(w) = this
                        .watcher
                        .as_mut()
                        .filter(|w| std::sync::Arc::ptr_eq(&w.dirty, &dirty))
                    else {
                        return false;
                    };
                    for (root, watcher) in found {
                        w.adopt(&root, watcher);
                    }
                    this.start_loading(cx);
                    cx.notify();
                    true
                });
                if !adopted.unwrap_or(false) {
                    break;
                }
            }
        })
        .detach();
    }

    /// 検索欄の文字が変わった: 一覧を絞り込み、先頭へ戻す
    pub(super) fn apply_search(&mut self, text: &str, cx: &mut Context<Self>) {
        let _span = crate::jank::span("読み直し: 検索を当てる");
        self.update_results(text, cx);
        self.cursor = 0;
        // タグ・ステータスの行を押したのなら、その行を同じ高さに残す。字を打ったのなら、先頭へ戻す
        match self.side_pressed.take() {
            Some(pressed) => self.keep_pressed_row(&pressed, cx),
            None => self.side_list_to_top(),
        }
        cx.notify();
    }

    /// 一覧を絞り込み直す（読み直しの後は、一覧の表示位置を動かさない）
    pub(super) fn update_results(&mut self, text: &str, cx: &mut Context<Self>) {
        let _span = crate::jank::span("一覧を絞り直す");
        let Some(vault) = &self.vault else {
            return;
        };
        let q = Query::parse(text);
        self.query_errors = q.errors.clone();
        if q.is_empty() {
            // 検索していないときはフォルダのツリー。上下キーは、ツリーに見えているメモを順にたどる
            let vault = vault.clone();
            self.search_rows = Rc::new(Vec::new());
            self.rebuild_tree(&vault);
        } else {
            self.tree_rows = Rc::new(Vec::new());
            // 検索の結果も、見せてよいメモだけを（share::visible）、選んだ並び順に並べる（Electron 版と同じ）
            let mut hits: Vec<usize> = vault
                .search(&q)
                .into_iter()
                .filter(|&i| crate::share::visible(&vault.memos()[i].folder, &self.hidden_folders))
                .collect();
            // 一致したメモを、そのフォルダの下に並べる（list.js 462〜486 行の buildRows）。フォルダはすべて開き、
            // 一致の無いフォルダは出さない。フォルダの中のメモは、選んだ並び順
            let memos = vault.memos();
            // メモ以外のファイルは、名前だけで探す（Electron 版の list.js 269〜273 行の filteredFiles）
            let files: Vec<usize> = (0..self.files.len())
                .filter(|&i| {
                    let f = &self.files[i];
                    crate::share::visible(&f.folder, &self.hidden_folders)
                        && q.matches_file_name(&f.name)
                })
                .collect();
            let roots: Vec<String> = self.roots.iter().map(|r| r.name.clone()).collect();
            // 一致したメモとファイルを、そのフォルダの下に並べる（list.js 640 行の buildRows(buildTree(filtered, …, filteredFiles))）
            let rows = tree::only_with_hits(tree::build_rows(
                &roots,
                hits.iter().map(|&i| {
                    let m = &memos[i];
                    (i, m.folder.as_str(), m.title.as_str(), m.updated_ms)
                }),
                files.iter().map(|&i| {
                    let f = &self.files[i];
                    (i, f.folder.as_str(), f.name.as_str(), f.updated_ms)
                }),
                &[],
                &HashSet::new(),
                &self.hidden_folders,
                self.sort_key,
            ));
            // 上下キーでたどる順は、一覧の上からのメモの順
            hits = rows
                .iter()
                .filter_map(|r| match r {
                    TreeRow::Memo { idx, .. } => Some(*idx),
                    _ => None,
                })
                .collect();
            self.search_rows = Rc::new(rows);
            self.results = Rc::new(hits);
            self.query = Rc::new(q);
        }
        self.cursor = self.cursor.min(self.results.len().saturating_sub(1));
        cx.notify();
    }

    pub(super) fn rebuild_tree(&mut self, vault: &Vault) {
        let _span = crate::jank::span("一覧のツリーを作る");
        let roots: Vec<String> = self.roots.iter().map(|r| r.name.clone()).collect();
        let mut rows = tree::build_rows(
            &roots,
            vault
                .memos()
                .iter()
                .enumerate()
                .map(|(i, m)| (i, m.folder.as_str(), m.title.as_str(), m.updated_ms)),
            self.files
                .iter()
                .enumerate()
                .map(|(i, f)| (i, f.folder.as_str(), f.name.as_str(), f.updated_ms)),
            &self.dirs,
            &self.collapsed,
            &self.hidden_folders,
            self.sort_key,
        );
        // 新しいメモ・フォルダの名前の欄（app/folder_ops.rs）
        if let Some(t) = &self.tree_input {
            tree::insert_input(&mut rows, &t.parent, t.rename.as_deref(), t.folder);
        }
        self.results = Rc::new(
            rows.iter()
                .filter_map(|r| match r {
                    TreeRow::Memo { idx, .. } => Some(*idx),
                    TreeRow::Dir { .. } | TreeRow::File { .. } | TreeRow::Input { .. } => None,
                })
                .collect(),
        );
        self.tree_rows = Rc::new(rows);
    }

    /// ツリーのフォルダを開く・閉じる
    pub(super) fn toggle_dir(&mut self, path: String, cx: &mut Context<Self>) {
        if !self.collapsed.remove(&path) {
            self.collapsed.insert(path);
        }
        self.save_ui(cx);
        let selected = self.results.get(self.cursor).copied();
        if let Some(vault) = self.vault.clone() {
            self.rebuild_tree(&vault);
        }
        self.cursor = selected
            .and_then(|idx| self.results.iter().position(|&i| i == idx))
            .unwrap_or(0);
        cx.notify();
    }

    /// 選んでいるメモの、一覧（ツリーか検索の結果）の中の行の番号。フォルダの行も数える
    pub(super) fn row_of_cursor(&self) -> usize {
        let Some(&idx) = self.results.get(self.cursor) else {
            return 0;
        };
        let rows = if self.searching() {
            &self.search_rows
        } else {
            &self.tree_rows
        };
        rows.iter()
            .position(|r| matches!(r, TreeRow::Memo { idx: i, .. } if *i == idx))
            .unwrap_or(0)
    }

    pub(super) fn open_cursor(&mut self, cx: &mut Context<Self>) {
        if let Some(&idx) = self.results.get(self.cursor) {
            // タブで開いているメモなら、そのタブのカーソル・選択のまま（初めてなら先頭。nav.js の gotoMemo）
            self.open_memo(idx, Jump::Keep, cx);
        }
    }

    pub(super) fn move_cursor(&mut self, delta: isize, cx: &mut Context<Self>) {
        if self.results.is_empty() {
            return;
        }
        let last = self.results.len() - 1;
        self.cursor = self.cursor.saturating_add_signed(delta).min(last);
        self.reveal_tree_row(self.row_of_cursor(), cx);
        self.open_cursor(cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// フォルダを開いたら、読み終えてから中のメモの数を添えて知らせる（Electron 版の vault.js 175 行）
    #[test]
    fn opened_root_notice_counts_its_memos() {
        let folders = ["議事", "議事/2026", "議事録", "Vault"];
        assert_eq!(
            opened_root_notice("議事", &folders),
            "「議事」を開きました（2件）"
        );
    }

    /// 開いたフォルダそのものを読めなかったら「「名前」を読み込めませんでした: 理由」と知らせる（Electron 版の vault.js 64 行）。
    /// 中のファイル・フォルダを読めなかっただけなら知らせない（件数は一覧の下に出す）
    #[test]
    fn root_load_failures_name_the_folder() {
        let roots = [
            ("Vault", Path::new(r"C:\v")),
            ("共有", Path::new(r"\\srv\share")),
        ];
        let errors = [
            ScanError {
                path: r"\\srv\share".into(),
                message: "フォルダを読めませんでした: ネットワーク パスが見つかりません。".into(),
            },
            ScanError {
                path: r"C:\v\sub".into(),
                message: "フォルダを読めませんでした: アクセスが拒否されました。".into(),
            },
        ];
        assert_eq!(
            root_load_failures(&roots, &errors),
            vec!["「共有」を読み込めませんでした: ネットワーク パスが見つかりません。".to_owned()]
        );
    }

    #[test]
    fn 前回のヘルプのタブを開き直す() {
        // ヘルプは Vault にもファイルの一覧にも無いので、捨てていた（レビュー 6 の 10。Electron 版 nav.js 313 行は戻す）
        assert_eq!(
            restore_source(crate::editor::HELP_KEY, None, false),
            Some(Restore::Help)
        );
        assert_eq!(
            restore_source("V/a.md", Some(3), false),
            Some(Restore::Memo(3))
        );
        assert_eq!(restore_source("V/図.png", None, true), Some(Restore::File));
        assert_eq!(restore_source("V/消えた.md", None, false), None);
    }

    #[test]
    fn 読み直しでヘルプを開き直さない() {
        // ヘルプは Vault に無いので、開き直すと「ファイルが無くなりました」になって閉じる（レビュー 6 の 2）
        assert_eq!(reopen_after_reload(crate::editor::HELP_KEY), None);
        // 保存前の新しいメモも開き直さない。保存したメモは開き直す
        assert_eq!(reopen_after_reload(""), None);
        assert_eq!(reopen_after_reload("V/a.md"), Some("V/a.md"));
    }
}
