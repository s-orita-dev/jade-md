//! フォルダの外の Markdown（サイドバーに開いていないフォルダの .md を、写さずにその場所のまま開く）。jade-rs だけの機能。
//! - 開き方: エクスプローラーから、本文・題・タブの帯・ホーム画面に落とす（Shift を押しながらなら、今までどおりリンクを入れる）
//! - 一覧（Vault）には入れない。検索・タグ・バックリンクの対象にもならない。編集欄だけを持ち、名前は絶対パス（vpath.rs の loose_key）
//! - 読むのは裏の仕事で、フォルダの読み直しとは別に、1 ファイルずつ（つながらない共有のファイルが、一覧やほかのメモを待たせない）。
//!   起動の後のタブ・下書きの復元、ほかのアプリの書き換え、ファイルが消えたことは、どれも読んだ結果（on_loose_read）で決める
//! - 保存・食い違いの確かめ・履歴は、フォルダの中のメモと同じ道（editor/input.rs の start_save）を通る

use super::*;
use crate::i18n::{tf, tr};
use crate::vpath;
use jade_core::save::{OnDisk, SaveError};

/// 読んだ結果
pub(super) enum LooseState {
    Read(OnDisk),
    /// UTF-8 として読めない（保存すると壊すので、開かない）
    Broken,
    /// ファイルが無い
    Missing,
    /// ある場所（共有フォルダ・外付けのドライブ）につながらない。ファイルが消えたとはみなさない
    Unreachable,
    /// ほかの理由で開けない（大きすぎる・フォルダだった・アクセスできない など）
    Failed(String),
}

pub(super) struct LooseRead {
    pub(super) state: LooseState,
    /// 開いているフォルダの中のファイルなら、その仮想パス（後からフォルダを開いた など。adopt_loose）
    vpath: Option<String>,
}

/// 名前（vpath::loose_key）→ 読んだ結果
pub(super) type LooseReads = HashMap<String, LooseRead>;

/// 落としたときに、リンクを入れずに開くファイルか
pub(crate) fn is_markdown(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("md"))
}

fn read(path: &Path) -> LooseState {
    match std::fs::metadata(path) {
        Err(e) => return cannot_open(path, &e),
        Ok(m) if !m.is_file() => {
            return LooseState::Failed(tr("ファイルではありません").into());
        }
        // 一覧に入れるメモと同じ上限（これより大きい本文は、編集欄が重くなる）
        Ok(m) if m.len() > jade_core::scan::MAX_SIZE => {
            return LooseState::Failed(tr("5 MB を超えるファイルは開けません").into());
        }
        Ok(_) => {}
    }
    match jade_core::save::read_on_disk(path) {
        Ok(d) => LooseState::Read(d),
        Err(SaveError::Broken) => LooseState::Broken,
        Err(e) => LooseState::Failed(e.to_string()),
    }
}

/// 開けなかった理由。Windows は、つながらない共有フォルダも「見つからない」の仲間のエラーで返すので、番号で見分ける
fn cannot_open(path: &Path, e: &std::io::Error) -> LooseState {
    const FILE_NOT_FOUND: i32 = 2;
    const PATH_NOT_FOUND: i32 = 3;
    const ACCESS_DENIED: i32 = 5;
    match e.raw_os_error() {
        Some(FILE_NOT_FOUND | PATH_NOT_FOUND) => {
            // ドライブ・共有の一番上が無ければ、外したドライブなど
            let top = path.ancestors().last().unwrap_or(path);
            if top.exists() {
                LooseState::Missing
            } else {
                LooseState::Unreachable
            }
        }
        Some(ACCESS_DENIED) | None => LooseState::Failed(e.to_string()),
        Some(_) => LooseState::Unreachable,
    }
}

/// `\\?\` を外した形（画面に出す・ほかのパスと比べるため）
fn plain(path: PathBuf) -> PathBuf {
    let s = path.to_string_lossy();
    if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{rest}"));
    }
    match s.strip_prefix(r"\\?\") {
        Some(rest) => PathBuf::from(rest),
        None => path,
    }
}

/// 大文字・小文字、`..`、ショートカットのフォルダ（リンク）の違いを除いた場所。同じファイルの編集欄を 2 つ作らないため
fn canonical(path: &Path) -> std::io::Result<PathBuf> {
    std::fs::canonicalize(path).map(plain)
}

/// 開いているフォルダの中のファイルなら、その仮想パス。`roots` の場所は canonical にしたもの
fn vpath_in(roots: &[(String, PathBuf)], path: &Path) -> Option<String> {
    let (name, rest) = roots
        .iter()
        .filter_map(|(name, dir)| Some((name, path.strip_prefix(dir).ok()?)))
        .min_by_key(|(_, rest)| rest.components().count())?;
    let mut out = name.clone();
    for c in rest.components() {
        out.push('/');
        out.push_str(&c.as_os_str().to_string_lossy());
    }
    Some(out)
}

fn canonical_roots(roots: &[Root]) -> Vec<(String, PathBuf)> {
    roots
        .iter()
        .filter_map(|r| Some((r.name.clone(), canonical(&r.dir).ok()?)))
        .collect()
}

/// 前回のタブのうち、まだ読めていない外のメモ（読めたら restore_loose が戻す。それまでは、忘れないように今の並びに足して書く）
pub(super) struct WaitingTab {
    pub(super) file: String,
    /// 右のペインのタブか
    pub(super) right: bool,
    pub(super) pinned: bool,
    /// 前回の並びで、このタブより後ろにあったタブ。この中の、今ある最初のタブの前に戻す
    after: Vec<String>,
    /// 読めたら前に出すか。待つ間にそのペインに出しているタブ（無ければ何も出していない）が、中の値のままのときだけ
    show: Option<Option<gpui::EntityId>>,
    /// つながらないことを、もう知らせたか
    told: bool,
    /// 前回のタブを戻す前に、もう落として開いたか（戻さない。その間に終えたときのために、並びだけ覚えておく）
    opened: bool,
}

/// 並び `list` に、待っているタブを前回の場所で足す
fn with_waiting<'a>(
    mut list: Vec<String>,
    waiting: impl DoubleEndedIterator<Item = &'a WaitingTab>,
) -> Vec<String> {
    // 後ろの物から足す（待っているタブどうしの並びも、前回のままにする）
    for t in waiting.rev() {
        if !list.contains(&t.file) {
            let at = t
                .after
                .iter()
                .find_map(|f| list.iter().position(|x| x == f));
            list.insert(at.unwrap_or(list.len()), t.file.clone());
        }
    }
    list
}

/// 共有モードで出す名前: 外のメモ（とそのフォルダ）なら、場所を除いた最後の名前だけ。仮想パスはそのまま
pub(super) fn folder_name(file: &str) -> &str {
    if vpath::is_loose(file) {
        file.rsplit('/').next().unwrap_or(file)
    } else {
        file
    }
}

/// 下書きの元のファイル
fn source(d: &crate::ui_state::Draft) -> Option<&String> {
    d.file.as_ref().or(d.orphan.as_ref())
}

/// 外のメモのフォルダ `dir` からの相対パスの場所。相対パスでないものは None
/// （`%5C%5Cサーバー%5C…` のように、相対パスのふりをしてよその共有フォルダを開かせるリンクを通さない）
pub(super) fn beside(dir: &Path, rel: &str) -> Option<PathBuf> {
    if rel.starts_with('/') || rel.contains(':') {
        return None;
    }
    let mut path = dir.to_path_buf();
    for part in rel.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                if !path.pop() {
                    return None;
                }
            }
            name => path.push(name),
        }
    }
    Some(path)
}

impl JadeApp {
    /// 起動のとき: 前回のタブと下書きから、外のメモの分を分けて持つ（フォルダの中の分を、外のファイルを読むまで待たせない）
    pub(super) fn hold_loose(&mut self) {
        for right in [false, true] {
            let list = if right {
                &mut self.restore_right_tabs
            } else {
                &mut self.restore_tabs
            };
            let (loose, listed): (Vec<_>, Vec<_>) = std::mem::take(list)
                .into_iter()
                .enumerate()
                .partition(|(_, f)| vpath::is_loose(f));
            let all: Vec<String> = {
                let mut all: Vec<_> = loose.iter().chain(&listed).collect();
                all.sort_by_key(|(i, _)| *i);
                all.into_iter().map(|(_, f)| f.clone()).collect()
            };
            *list = listed.into_iter().map(|(_, f)| f).collect();
            for (i, file) in loose {
                self.loose_tabs.push(WaitingTab {
                    right,
                    pinned: self.restore_pinned.contains(&file),
                    after: all[i + 1..].to_vec(),
                    show: None,
                    told: false,
                    opened: false,
                    file,
                });
            }
        }
        self.restore_pinned.retain(|f| !vpath::is_loose(f));
        if let Some(drafts) = self.pending_drafts.take() {
            let (loose, listed) = drafts
                .into_iter()
                .partition(|d| source(d).is_some_and(|f| vpath::is_loose(f)));
            self.loose_drafts = loose;
            self.pending_drafts = Some(listed);
        }
        if self.roots.is_empty() {
            if crate::prefs::startup_welcome() {
                self.loose_tabs.clear();
            }
            if let Some(f) = self.marks.recent().first().cloned() {
                self.show_loose_when_read(&f, None);
            }
        }
    }

    /// `list`（左か右のペインのタブのファイル）に、まだ読めていない外のメモのタブを足す
    pub(super) fn with_loose_tabs(&self, list: Vec<String>, right: bool) -> Vec<String> {
        with_waiting(list, self.loose_tabs.iter().filter(|t| t.right == right))
    }

    /// 前回最後に見ていた外のメモを、読めたときに前に出す（待つ間に出しているタブ `shown` から、ユーザーが移っていなければ）
    pub(super) fn show_loose_when_read(&mut self, file: &str, shown: Option<&Entity<Editor>>) {
        if let Some(t) = self.loose_tabs.iter_mut().find(|t| t.file == file) {
            t.show = Some(shown.map(Entity::entity_id));
        }
    }

    /// 前に出すはずの外のメモがすぐに読めなければ、代わりに、並んでいるタブのうち最後に見ていた物を出しておく
    /// （つながらない共有だと 20 秒ほど、本文の無い画面のままになる）。読めたら、操作を始めていない限り入れ替える
    pub(super) fn stand_in_for_loose(&mut self, cx: &mut Context<Self>) {
        const PATIENCE: std::time::Duration = std::time::Duration::from_millis(700);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PATIENCE).await;
            let _ = this.update(cx, |this, cx| {
                // 待っているのは、今のペイン（分割しているときは左）に出す物だけ
                let waits = |t: &WaitingTab| !t.right && t.show == Some(None);
                if this.doc.is_some() || !this.loose_tabs.iter().any(waits) {
                    return;
                }
                let tabs = this.tabs.items().iter();
                let files: Vec<_> = tabs.map(|t| t.id.read(cx).file.clone()).collect();
                let recent = this.most_recent_of(&files);
                let mut tabs = this.tabs.items().iter().map(|t| &t.id);
                let Some(editor) = tabs
                    .find(|e| Some(&e.read(cx).file) == recent.as_ref())
                    .or(this.tabs.items().last().map(|t| &t.id))
                    .cloned()
                else {
                    return;
                };
                // 出しただけなので、最後に見ていた物の覚えは変えない
                let (seen, focus) = (this.marks.clone(), this.focus_doc);
                this.activate_tab(editor.clone(), cx);
                this.marks = seen;
                if this.user_acted {
                    this.focus_doc = focus;
                }
                for t in this.loose_tabs.iter_mut().filter(|t| waits(t)) {
                    t.show = Some(Some(editor.entity_id()));
                }
            });
        })
        .detach();
    }

    /// 共有モードの間に出す文から、外のメモの場所（ユーザー名などが入る）を除いて、ファイルの名前だけにする
    pub(super) fn shareable(&self, text: String) -> String {
        if !crate::share::is_sharing() {
            return text;
        }
        // 長い物から替える（ほかの場所の頭と同じ場所があっても、途中で切らない）
        let mut keys: Vec<&String> = self.loose_reads.keys().collect();
        keys.sort_by_key(|k| std::cmp::Reverse(k.len()));
        keys.into_iter()
            .fold(text, |text, k| text.replace(k.as_str(), folder_name(k)))
    }

    /// 外のメモを読み直す（開いている編集欄・まだ戻していない前回のタブと下書き・元のファイルを探している下書き）
    pub(super) fn start_loose_reads(&mut self, cx: &mut Context<Self>) {
        let mut keys: Vec<String> = self
            .editors
            .keys()
            .map(String::as_str)
            .chain(self.loose_tabs.iter().map(|t| t.file.as_str()))
            .chain(
                self.loose_drafts
                    .iter()
                    .filter_map(|d| Some(source(d)?.as_str())),
            )
            .chain(self.orphan_drafts.iter().map(drafts::Orphan::source))
            .filter(|f| vpath::is_loose(f))
            .map(str::to_owned)
            .collect();
        keys.sort();
        keys.dedup();
        for key in keys {
            self.read_loose(key, cx);
        }
    }

    /// 外のメモを 1 つ、裏で読む。読んでいる途中なら、読み終えてからもう一度読む（重ねて待たせない）
    fn read_loose(&mut self, key: String, cx: &mut Context<Self>) {
        if let Some(again) = self.loose_reading.get_mut(&key) {
            *again = true;
            return;
        }
        let Some(path) = vpath::loose_path(&key) else {
            return;
        };
        self.loose_reading.insert(key.clone(), false);
        let roots = self.roots.clone();
        let started = Instant::now();
        cx.spawn(async move |this, cx| {
            if let Some(wait) = first_load::e2e_slow_loose_ms() {
                cx.background_executor().timer(wait).await;
            }
            let found = cx
                .background_executor()
                .spawn(async move {
                    let state = if first_load::e2e_loose_off() {
                        LooseState::Unreachable
                    } else {
                        read(&path)
                    };
                    // つながらないと分かった場所を、もう一度見に行かない
                    let vpath = matches!(state, LooseState::Read(_))
                        .then(|| vpath_in(&canonical_roots(&roots), &path))
                        .flatten();
                    LooseRead { state, vpath }
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                let again = this.loose_reading.remove(&key).unwrap_or(false);
                this.on_loose_read(key.clone(), found, started, cx);
                if again {
                    this.read_loose(key, cx);
                }
            });
        })
        .detach();
    }

    /// 外のメモを 1 つ読み終えた
    fn on_loose_read(
        &mut self,
        key: String,
        found: LooseRead,
        started: Instant,
        cx: &mut Context<Self>,
    ) {
        let missing = |r: &LooseRead| matches!(r.state, LooseState::Missing);
        let was_there = !self.loose_reads.get(&key).is_some_and(missing);
        let gone = missing(&found);
        self.loose_reads.insert(key.clone(), found);
        let vault = self.vault.clone().unwrap_or_default();
        for (_, to) in self.adopt_loose(&vault, cx) {
            // 出していたら、いつものメモとして出し直す
            if self
                .doc
                .as_ref()
                .is_some_and(|d| d.editor.read(cx).file == to)
                && let Some(idx) = vault.find(&to)
            {
                self.open_memo(idx, Jump::Keep, cx);
            }
            self.refresh_other_pane(cx);
        }
        if let Some(editor) = self.editors.get(&key).map(|o| o.editor.clone()) {
            let newly_outdated = self.refresh_loose(&key, &editor, started, cx);
            let e = editor.read(cx);
            let dirty = e.is_dirty();
            let keep = dirty || e.has_pending_input(cx);
            let label = tab_prune::tab_label(&key, &e.folder);
            let notices = tab_prune::reload_notices(&[tab_prune::ReloadedTab {
                label: &label,
                dirty,
                was_listed: was_there,
                listed: !gone,
                loose: true,
                newly_outdated,
                active: self.doc.as_ref().is_some_and(|d| d.editor == editor),
            }]);
            if !notices.is_empty() {
                self.notify(notices.join("\n"));
            }
            if gone && !keep {
                self.discard_gone(&[editor], cx);
            }
        }
        self.restore_loose(cx);
        self.relink_orphans(&vault, cx);
        cx.notify();
    }

    /// 前回のタブと下書きのうち、読み終えた外のメモの分を戻す。フォルダの中の分を戻した後に呼ぶ（戻す前なら何もしない）
    pub(super) fn restore_loose(&mut self, cx: &mut Context<Self>) {
        if !self.tabs_restored && !self.roots.is_empty() {
            return;
        }
        let ready = |this: &Self, f: &str| !vpath::is_loose(f) || this.loose_reads.contains_key(f);
        let away = |this: &Self, f: &str| {
            let r = this.loose_reads.get(f);
            r.is_some_and(|r| matches!(r.state, LooseState::Unreachable))
        };
        // 新しいメモにして戻すフォルダが無い間は、つながらないメモの下書きも、つながるまで待つ
        let no_place = self.roots.is_empty();
        let (mut now, later): (Vec<_>, Vec<_>) = std::mem::take(&mut self.loose_tabs)
            .into_iter()
            .partition(|t| ready(self, &t.file));
        self.loose_tabs = later;
        let vault = self.vault.clone().unwrap_or_default();
        let restored = !now.is_empty();
        // 後ろの物から戻す（with_waiting と同じ）
        while let Some(mut t) = now.pop() {
            if t.opened {
                continue;
            }
            let drafted = self.loose_drafts.iter().any(|d| source(d) == Some(&t.file));
            if away(self, &t.file) && (!drafted || no_place) {
                // つながらないだけなら、タブを忘れずに待つ（窓に戻ったときに、また読む）
                if !std::mem::replace(&mut t.told, true) && !crate::share::is_sharing() {
                    self.notify(tf!(
                        "「{name}」のある場所につながりません。つながったら開きます",
                        name = tab_prune::tab_label(&t.file, "").trim_matches(['「', '」'])
                    ));
                }
                self.loose_tabs.insert(0, t);
                continue;
            }
            // 右のペインを作った物は、最後に見ていた物が読めるまでの代わり
            if let Some(made) = self.restore_loose_tab(&t, &vault, cx) {
                let rest = now.iter_mut().chain(&mut self.loose_tabs);
                for t in rest.filter(|t| t.right && t.show == Some(None)) {
                    t.show = Some(Some(made));
                }
            }
        }
        let (now, later): (Vec<_>, Vec<_>) = std::mem::take(&mut self.loose_drafts)
            .into_iter()
            .partition(|d| {
                source(d).is_none_or(|f| ready(self, f) && !(no_place && away(self, f)))
            });
        self.loose_drafts = later;
        if !now.is_empty() {
            self.restore_draft_list(now, &vault, &[], false, cx);
        } else if restored {
            self.save_ui(cx);
        }
    }

    /// 待っていたタブを 1 つ戻す。そのために右のペインを作ったら、出した編集欄を返す
    fn restore_loose_tab(
        &mut self,
        t: &WaitingTab,
        vault: &Rc<Vault>,
        cx: &mut Context<Self>,
    ) -> Option<gpui::EntityId> {
        if self.pane_of_file(&t.file, cx).is_some() {
            return None;
        }
        let editor = match vault.find(&t.file) {
            Some(idx) => self.editor_for(vault, idx, cx),
            // 消えた・読めない物は戻さない（未保存の本文があれば、下書きとして別に戻る）
            None => self.loose_editor(&t.file, cx)?,
        };
        // もう操作を始めていれば、操作しているペインとカーソルの場所を変えない（打っている字の続きが、別のメモに入る）
        //   音声入力・絵文字パネルのように、キーを伴わずに字が入ることもある
        let typed = |d: &OpenDoc| d.editor.read(cx).got_text();
        let acted = self.user_acted || self.doc.as_ref().is_some_and(typed);
        let focus = self.focus_doc;
        // 右のペインのタブが外のメモだけだったなら、ペインから作り直す
        let made = t.right && self.other.is_none();
        if made {
            self.other = Some(Pane {
                doc: None,
                tabs: Default::default(),
            });
        }
        let switch = self.other.is_some() && t.right == self.active_left;
        if switch {
            self.switch_pane(cx);
        }
        let before = t.after.iter().find_map(|f| {
            let tabs = self.tabs.items().iter();
            tabs.map(|x| &x.id).find(|e| &e.read(cx).file == f).cloned()
        });
        self.tabs
            .put_back(editor.clone(), t.pinned, before.as_ref());
        let shown = self.doc.as_ref().map(|d| d.editor.clone());
        // 何か出しているペインでは、操作を始めた後や未保存の間（題だけを打ったときも）は、出している物も変えない
        let free = shown
            .as_ref()
            .is_none_or(|e| !acted && !e.read(cx).is_dirty());
        if made || (free && t.show == Some(shown.map(|e| e.entity_id()))) {
            self.activate_tab(editor.clone(), cx);
        }
        if switch && !(made && self.restore_active_right && !acted) {
            self.switch_pane(cx);
        }
        if acted {
            self.focus_doc = focus;
        }
        made.then(|| editor.entity_id())
    }

    /// 元のファイルを探している下書きの、フォルダの外の元のファイルが読めたか（drafts.rs の relink_orphans）
    pub(super) fn loose_readable(&self, file: &str) -> bool {
        self.loose_reads
            .get(file)
            .is_some_and(|r| matches!(r.state, LooseState::Read(_)))
    }

    /// 外のメモのうち、開いているフォルダの一覧に入ったもの（後からそのフォルダを開いた など）を、いつものメモにする。
    /// 同じファイルの編集欄が 2 つになって、互いの保存を食い違いにしないため。付け替えた（前の名前, 新しい名前）を返す
    pub(super) fn adopt_loose(
        &mut self,
        vault: &Vault,
        cx: &mut Context<Self>,
    ) -> Vec<(String, String)> {
        // 名前は一覧のものにそろえる（一覧は大文字・小文字を区別しない）
        let mut found: Vec<(bool, String, usize)> = self
            .loose_reads
            .iter()
            .filter_map(|(key, r)| {
                let idx = r.vpath.as_ref().and_then(|v| vault.find(v))?;
                let clean = |o: &OpenEditor| !o.editor.read(cx).is_dirty();
                Some((self.editors.get(key).is_none_or(clean), key.clone(), idx))
            })
            .collect();
        // 同じファイルを指す外のメモがいくつもあれば（大文字・小文字だけ違う名前で開いた）、未保存のものを先に付け替える
        found.sort();
        let mut moved = Vec::new();
        for (_, key, idx) in found {
            let v = vault.memos()[idx].file.clone();
            let key = &key;
            // もう両方を開いているときは、勝手に混ぜない。1 つ付け替えるたびに見る（先にまとめて見ると、同じメモになる 2 つ目が、
            //   付け替えたばかりの 1 つ目の編集欄を上書きして、未保存の本文が消える）
            if self.editors.contains_key(key) && self.editor_of(vault, idx, cx).is_some() {
                continue;
            }
            let v = &v;
            if let Some(path) = self.real_path(v)
                && let Some(open) = self.editors.remove(key)
            {
                let folder = v.rsplit_once('/').map_or("", |(d, _)| d).to_owned();
                open.editor.update(cx, |e, cx| {
                    e.moved(v.clone(), path, folder);
                    e.follow_title(&vault.memos()[idx].title, cx);
                });
                self.editors.insert(v.clone(), open);
            }
            for t in self.loose_tabs.iter_mut().filter(|t| &t.file == key) {
                t.file.clone_from(v);
            }
            for d in &mut self.loose_drafts {
                for f in [&mut d.file, &mut d.orphan].into_iter().flatten() {
                    if f == key {
                        f.clone_from(v);
                    }
                }
            }
            for o in &mut self.orphan_drafts {
                o.source_renamed(key, v);
            }
            self.marks.renamed(key, v);
            self.loose_reads.remove(key);
            moved.push((key.clone(), v.clone()));
        }
        moved
    }

    /// 読み直しで読めた外のメモの編集欄（開いていればそれを、無ければ作る）。読めなければ None
    pub(super) fn loose_editor(
        &mut self,
        key: &str,
        cx: &mut Context<Self>,
    ) -> Option<Entity<Editor>> {
        if !vpath::is_loose(key) {
            return None;
        }
        if let Some(open) = self.editors.get(key) {
            return Some(open.editor.clone());
        }
        let LooseState::Read(d) = &self.loose_reads.get(key)?.state else {
            return None;
        };
        let folder = key.rsplit_once('/').map_or("", |(d, _)| d).to_owned();
        let init = EditorInit {
            file: key.to_owned(),
            path: vpath::loose_path(key)?,
            folder: folder.clone(),
            is_new: false,
            body: d.body.clone(),
            raw_frontmatter: d.raw.clone(),
            updated_ms: d.updated_ms,
            readonly: false,
            link_exists: self.loose_link_checker(&folder),
            heading_source: Rc::new(|_: &str| Vec::new()),
            zoom: self.cur_zoom(),
        };
        let editor = cx.new(|cx| Editor::new(init, cx));
        self.register_editor(key.to_owned(), &editor, cx);
        Some(editor)
    }

    /// 外のメモの [[リンク]] の先があるか（開いているフォルダのメモを探す）
    pub(super) fn loose_link_checker(&self, folder: &str) -> Rc<dyn Fn(&str) -> bool> {
        match &self.vault {
            Some(v) => Self::link_checker(v, folder),
            None => Rc::new(|_: &str| false),
        }
    }

    /// 読み直しの後: 開いている外のメモの編集欄に、ファイルの新しい中身を知らせる（外での更新の帯を新しく出したら true）
    pub(super) fn refresh_loose(
        &self,
        file: &str,
        editor: &Entity<Editor>,
        read_started: Instant,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(LooseState::Read(d)) = self.loose_reads.get(file).map(|r| &r.state) else {
            return false;
        };
        editor.update(cx, |e, cx| {
            e.reload_from_disk(&d.body, d.raw.clone(), d.updated_ms, read_started, cx)
        })
    }

    /// エクスプローラーから落とした物のうち、.md を開く（本文の外に落としたとき。ほかのファイルは、今までどおり何もしない）
    pub(super) fn open_dropped(&mut self, paths: &gpui::ExternalPaths, cx: &mut Context<Self>) {
        let docs: Vec<PathBuf> = paths
            .paths()
            .iter()
            .filter(|p| is_markdown(p))
            .cloned()
            .collect();
        self.open_docs(docs, String::new(), cx);
    }

    /// .md のファイルをタブで開く。開いているフォルダの中のものは、いつものメモとして開く。`heading` があれば、その見出しへ移る
    pub(super) fn open_docs(
        &mut self,
        paths: Vec<PathBuf>,
        heading: String,
        cx: &mut Context<Self>,
    ) {
        if paths.is_empty() {
            return;
        }
        self.user_acted = true;
        let roots = self.roots.clone();
        cx.spawn(async move |this, cx| {
            let found = cx
                .background_executor()
                .spawn(async move {
                    let roots = canonical_roots(&roots);
                    paths
                        .into_iter()
                        .map(|p| {
                            // 無いファイルは canonical にできないので、落とした道のまま「無い」と知らせる
                            let p = canonical(&p).unwrap_or(p);
                            let read = LooseRead {
                                state: read(&p),
                                vpath: vpath_in(&roots, &p),
                            };
                            (p, read)
                        })
                        .collect::<Vec<_>>()
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                let mut failed = Vec::new();
                for (path, r) in found {
                    if let Err(e) = this.show_doc(&path, r, &heading, cx) {
                        failed.push(e);
                    }
                }
                if !failed.is_empty() {
                    this.notify_error(failed.join("\n"));
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn show_doc(
        &mut self,
        path: &Path,
        r: LooseRead,
        heading: &str,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let jump = if heading.is_empty() {
            Jump::Keep
        } else {
            Jump::Heading(heading.to_owned())
        };
        let listed = r.vpath.as_ref().and_then(|v| self.vault.as_ref()?.find(v));
        if let Some(idx) = listed {
            self.open_memo_as(idx, jump, false, cx);
            self.focus_doc = true;
            return Ok(());
        }
        let why = match &r.state {
            LooseState::Read(_) => None,
            LooseState::Broken => Some(tr("UTF-8 として読めません").to_owned()),
            LooseState::Missing => Some(tr("ファイルが見つかりません").to_owned()),
            LooseState::Unreachable => Some(tr("ファイルのある場所につながりません").to_owned()),
            LooseState::Failed(e) => Some(e.clone()),
        };
        if let Some(why) = why {
            return Err(tf!(
                "「{name}」を開けませんでした: {why}",
                name = path.file_name().unwrap_or_default().to_string_lossy(),
                why = why
            ));
        }
        let key = vpath::loose_key(path);
        let was_open = self.editors.contains_key(&key);
        self.loose_reads.insert(key.clone(), r);
        let Some(editor) = self.loose_editor(&key, cx) else {
            return Ok(());
        };
        // 前回のタブとして待っていた物なら、これで戻った（閉じた後に、読み終わってまた開かないようにする）
        for t in self.loose_tabs.iter_mut().filter(|t| t.file == key) {
            t.opened = true;
        }
        if was_open {
            // 開いたままだったタブには、今読んだ中身を当てる（未保存なら、外での更新の帯が出る）
            self.read_loose(key.clone(), cx);
        }
        self.note_jump_from_here(&key, cx);
        self.activate_tab(editor.clone(), cx);
        // 待っていた下書きも、ここで戻す
        self.restore_loose(cx);
        if !heading.is_empty() {
            let found = editor.update(cx, |e, cx| e.scroll_to_heading(heading, cx));
            if !found {
                self.notify(tf!("見出し「{h}」が見つかりませんでした", h = heading));
            }
        }
        self.save_ui(cx);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 待っているタブは_前回の並びの場所で書く() {
        let wait = |file: &str, after: &[&str]| WaitingTab {
            file: file.into(),
            right: false,
            pinned: false,
            after: after.iter().map(|s| (*s).to_owned()).collect(),
            show: None,
            told: false,
            opened: false,
        };
        // 前回の並び: D:/x.md, V/a.md, D:/y.md, D:/z.md, V/b.md
        let tabs = [
            wait("D:/x.md", &["V/a.md", "D:/y.md", "D:/z.md", "V/b.md"]),
            wait("D:/y.md", &["D:/z.md", "V/b.md"]),
            wait("D:/z.md", &["V/b.md"]),
        ];
        let put = |list: &[&str]| {
            with_waiting(list.iter().map(|s| (*s).to_owned()).collect(), tabs.iter()).join(" ")
        };
        assert_eq!(
            put(&["V/a.md", "V/b.md"]),
            "D:/x.md V/a.md D:/y.md D:/z.md V/b.md"
        );
        // 隣が無くなっていても忘れず、もうある物は足さない
        assert_eq!(put(&["D:/y.md"]), "D:/x.md D:/y.md D:/z.md");
    }

    #[test]
    fn 外したドライブは_消えたとみなさない() {
        let not_found = std::io::Error::from_raw_os_error(3);
        let drive = ('D'..='Z')
            .rev()
            .map(|c| format!(r"{c}:\"))
            .find(|d| !Path::new(d).exists())
            .expect("空いているドライブの文字");
        let at = |p: &str, e: &std::io::Error| cannot_open(Path::new(p), e);
        assert!(matches!(
            at(&format!("{drive}a.md"), &not_found),
            LooseState::Unreachable
        ));
        let here = std::env::temp_dir().join("無い").join("a.md");
        assert!(matches!(
            cannot_open(&here, &not_found),
            LooseState::Missing
        ));
        // つながらない共有フォルダ（ERROR_BAD_NETPATH）
        let net = std::io::Error::from_raw_os_error(53);
        assert!(matches!(
            at(r"\\srv\share\a.md", &net),
            LooseState::Unreachable
        ));
    }

    #[test]
    fn 長いパスの印を外す() {
        assert_eq!(plain(r"\\?\D:\a\b.md".into()), PathBuf::from(r"D:\a\b.md"));
        assert_eq!(
            plain(r"\\?\UNC\srv\share\b.md".into()),
            PathBuf::from(r"\\srv\share\b.md")
        );
        assert_eq!(plain(r"D:\a\b.md".into()), PathBuf::from(r"D:\a\b.md"));
    }

    #[test]
    fn 開いているフォルダの中なら_いちばん内側のフォルダの仮想パス() {
        let roots = [
            ("外側".to_owned(), PathBuf::from(r"D:\v")),
            ("内側".to_owned(), PathBuf::from(r"D:\v\in")),
        ];
        let at = |p: &str| vpath_in(&roots, Path::new(p));
        assert_eq!(at(r"D:\v\a\b.md").as_deref(), Some("外側/a/b.md"));
        assert_eq!(at(r"D:\v\in\b.md").as_deref(), Some("内側/b.md"));
        // 名前の頭が同じだけの、別のフォルダ
        assert_eq!(at(r"D:\v2\b.md"), None);
    }

    #[test]
    fn 隣のメモは相対パスだけ() {
        let dir = Path::new(r"D:\仕事\メモ");
        assert_eq!(beside(dir, "b.md"), Some(r"D:\仕事\メモ\b.md".into()));
        assert_eq!(beside(dir, "../図/b.md"), Some(r"D:\仕事\図\b.md".into()));
        assert_eq!(beside(dir, "//srv/share/b.md"), None);
        assert_eq!(beside(dir, "/b.md"), None);
        assert_eq!(beside(dir, "C:/b.md"), None);
        assert_eq!(beside(dir, "../../../b.md"), None);
    }

    #[test]
    fn 読めない物は_開かずに理由を返す() {
        let dir = tempfile::tempdir().unwrap();
        let file = |name: &str, bytes: &[u8]| {
            let p = dir.path().join(name);
            std::fs::write(&p, bytes).unwrap();
            p
        };
        let ok = file("a.md", "---\ntags: [x]\n---\n本文\n".as_bytes());
        match read(&ok) {
            LooseState::Read(d) => {
                assert_eq!(d.body, "本文\n");
                assert!(d.raw.is_some(), "frontmatter を無くさない");
            }
            _ => panic!("読めるはず"),
        }
        // Shift_JIS の「日本」
        let sjis = file("b.md", &[0x93, 0xfa, 0x96, 0x7b]);
        assert!(matches!(read(&sjis), LooseState::Broken));
        assert!(matches!(
            read(&dir.path().join("無い.md")),
            LooseState::Missing
        ));
        assert!(matches!(read(dir.path()), LooseState::Failed(_)));
        let big = file(
            "big.md",
            &vec![b'a'; jade_core::scan::MAX_SIZE as usize + 1],
        );
        assert!(matches!(read(&big), LooseState::Failed(_)));
    }

    #[test]
    fn 開くのは_md_だけ() {
        assert!(is_markdown(Path::new(r"D:\a.md")));
        assert!(is_markdown(Path::new(r"D:\README.MD")));
        assert!(!is_markdown(Path::new(r"D:\a.txt")));
        assert!(!is_markdown(Path::new(r"D:\md")));
    }
}
