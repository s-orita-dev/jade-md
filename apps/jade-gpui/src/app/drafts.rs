//! 未保存の下書き（Electron 版の drafts.js）。
//! 開いているタブの未保存の本文を、入力が止まって 0.3 秒後と閉じるときに ui-state.json へ書き、
//! 終了・クラッシュしても次の起動でタブとして戻す。
//! - 元のファイルが見つからない下書き（終了中に名前を変えた・消した、フォルダが読めない など）と、UTF-8 で読めなくなったファイルの下書きも捨てず、
//!   新しいメモとして戻して、元のパスを知らせる（捨てると、次の終了で下書きからも消えて内容を失うため）
//! - 戻した下書きは自動では保存しない（保存すると確定する）。終了している間にほかのアプリで更新されていれば、
//!   下書きを書いた時点の更新日時を基準にするので、保存のときに食い違いとして知らせる
//! - 前回の下書きを戻す前（起動の途中）は、前回の下書きをそのまま書く（空の下書きで上書きしないため）
//! - 新しいメモは、テンプレートから作ったときの frontmatter と名前も覚えて戻す（本文だけ戻すと、保存したときに無くなるため）

use super::loose::LooseState;
use super::*;
use crate::i18n::{Lang, n_, tf, tr, tr_in};
use crate::ui_state::Draft;

/// 元のファイルが見つからず、新しいメモとして戻した下書き
pub(super) struct Orphan {
    editor: Entity<Editor>,
    /// 元のファイル（仮想パス）
    file: String,
    /// 下書きを書いた時点の元のファイルの更新日時（戻したあとの保存で、外での更新に気づくため）
    base_updated_ms: Option<f64>,
}

impl Orphan {
    pub(super) fn source(&self) -> &str {
        &self.file
    }

    /// 元のファイルの名前が `from` なら `to` にする（外のメモが、開いているフォルダの一覧に入ったとき）
    pub(super) fn source_renamed(&mut self, from: &str, to: &str) {
        if self.file == from {
            to.clone_into(&mut self.file);
        }
    }
}

/// 元のメモに戻せる下書き（元のファイルが見つかり、元のメモを別のタブで開いていないもの。drafts.js 133〜138 行）。
/// 同じメモの下書きが 2 件あれば、戻すのは先の 1 件だけ（同じ編集欄に順に入れると、前の本文が消える）。残りは新しいメモのまま置く
fn relinkable<'a>(
    orphans: impl IntoIterator<Item = &'a str>,
    found: impl Fn(&str) -> bool,
    open: impl Fn(&str) -> bool,
) -> Vec<usize> {
    let mut seen = std::collections::HashSet::new();
    orphans
        .into_iter()
        .enumerate()
        .filter(|(_, f)| found(f) && !open(f) && seen.insert(*f))
        .map(|(i, _)| i)
        .collect()
}

/// 下書きを元のメモに戻したときの知らせ（drafts.js 149 行）
fn relinked_text(n: usize) -> String {
    tf!(
        "元のファイルが見つかったので、未保存の編集内容を元のメモに戻しました（{n}件）",
        n = n
    )
}

/// 「元のファイルが見つからない」の知らせ（drafts.js 83〜84 行）
fn orphan_text(files: &[String]) -> String {
    tf!(
        "元のファイルが見つからない未保存の編集内容を、新しいメモとして復元しました（{n}件）。保存すると新しいファイルになります。元のファイル: {files}",
        n = files.len(),
        files = files.join(crate::i18n::list_sep())
    )
}

/// 「元のファイルが見つからない」の知らせの文か（元のメモにすべて戻せたら閉じるのに使う）
fn is_orphan_text(text: &str) -> bool {
    // 知らせが出ている間に言語を替えると、知らせは前の言語の文のまま残るので、どちらの言語の文でも見る
    //   （起動の途中で下書きを結び付けたときだけ呼ぶ。描くたびには呼ばない）
    let has = |ja: &'static str| {
        [Lang::Ja, Lang::En]
            .into_iter()
            .any(|l| text.contains(tr_in(l, ja)))
    };
    has(n_("元のファイルが見つからない未保存の編集内容"))
        // UTF-8 で読めない下書きの知らせを一緒に出しているときは、まだ知らせることが残っているので閉じない
        && !has(n_("UTF-8 で読めない"))
        // 同じメモに戻る 2 件目以降の下書きの知らせも同じ
        && !has(DUPLICATE_MARK)
}

/// 元のファイル（仮想パス）からメモの題（ファイル名から .md を除いたもの）。
/// Electron 版の下書きは既存のメモの題を必ず覚え（drafts.js 12 行）、新しいメモとして戻すときもその題にする（60 行）。
/// jade-rs の下書きは打ち替えた題しか覚えないので、打ち替えていなければファイル名から求める
fn title_of_file(file: &str) -> String {
    let name = file.rsplit('/').next().unwrap_or(file);
    name.strip_suffix(".md").unwrap_or(name).to_owned()
}

/// 読み直して、元のファイルがあると確かめられたか。読めなかったルートのメモは、前の一覧の控えのまま一覧に残す
/// （mod.rs の load_roots）ので、一覧にあっても、ファイルがあるとは分からない（drafts.js 116〜121 行の failed）
fn verified(file: &str, listed: bool, failed_roots: &[&str]) -> bool {
    let root = file.split('/').next().unwrap_or(file);
    listed && !failed_roots.contains(&root)
}

/// 入力が止まってから下書きを書くまでの間
const DRAFT_DELAY: Duration = Duration::from_millis(300);

/// 下書きに覚える題。新しいメモはテンプレートの名前、既存のメモは打って変えた題（保存していないもの）
fn draft_title(is_new: bool, preset: Option<&str>, typed: Option<&str>) -> Option<String> {
    if is_new { preset } else { typed }.map(str::to_owned)
}

/// 下書きを戻す先
#[derive(Debug, Clone, Copy, PartialEq)]
enum DraftHome {
    /// 元のメモ（一覧の番号）
    Memo(usize),
    /// フォルダの外の元のメモ（app/loose.rs）
    Loose,
    /// 新しいメモの下書き
    New,
    /// 元のファイルが見つからないので、新しいメモとして戻す
    Missing,
    /// 元のファイルが UTF-8 で読めないので、新しいメモとして戻す
    Unreadable,
    /// 同じ元のメモにもう下書きを戻したので、新しいメモとして戻す（何件目か。2 から）
    Duplicate(usize),
}

/// 同じ元のメモに戻る 2 件目以降の下書きか（`claimed` は、この起動でもう同じ元のメモに戻した下書きの数）。
/// 同じ編集欄に戻すと後の方が前の本文を上書きして消すので、新しいメモにする。Electron 版の drafts.js 51〜59 行は
/// state.edits[m.id] に後勝ちで入れて片方を消すが、データを失うので、jade-rs はどちらも残す
fn claim_home(home: DraftHome, claimed: usize) -> DraftHome {
    match home {
        DraftHome::Memo(_) | DraftHome::Loose if claimed > 0 => DraftHome::Duplicate(claimed + 1),
        _ => home,
    }
}

/// 2 件目以降の下書きを戻す新しいメモの題（元の題に「（下書き 2）」を付けて、元のメモと見分けられるようにする）
fn duplicate_title(title: Option<&str>, file: &str, n: usize) -> String {
    let base = title
        .map(str::to_owned)
        .unwrap_or_else(|| title_of_file(file));
    tf!("{base}（下書き {n}）", base = base, n = n)
}

/// 2 件目以降の下書きの知らせの印（「元のファイルが見つからない」の知らせと一緒に閉じないため。is_orphan_text）
const DUPLICATE_MARK: &str = n_("同じメモに戻る未保存の編集内容が");

/// 2 件目以降の下書きを新しいメモで戻したときの知らせ（元のファイル, 新しいメモの題）
fn duplicate_text(items: &[(String, String)]) -> String {
    let list: Vec<String> = items.iter().map(|(f, t)| format!("{f} → {t}")).collect();
    tf!(
        "{mark}複数あったため、上書きせずに新しいメモとして復元しました（{n}件）。保存すると新しいファイルになります。{list}",
        mark = tr(DUPLICATE_MARK),
        n = items.len(),
        list = list.join(crate::i18n::list_sep())
    )
}

/// 戻す順に並べる: 既存のメモの下書き（file の下書き）を先にする。同じメモに戻る下書きが 2 件あるとき、
/// 元のメモに戻すのは file の下書きの方にする（そのファイルの後の編集で、基準の更新日時もそのファイルのもの。
/// orphan の下書きは、名前を変える前の別のファイルを基準にしている）。並べ替えは安定なので、ほかの並びは変えない
fn restore_order(drafts: &mut [Draft]) {
    drafts.sort_by_key(|d| d.file.is_none());
}

/// 下書きの戻し先を決める。`find` は元のファイル（仮想パス）から（一覧の番号, UTF-8 で読めないか）を探す
fn draft_home(file: Option<&str>, find: impl Fn(&str) -> Option<(usize, bool)>) -> DraftHome {
    let Some(file) = file else {
        return DraftHome::New;
    };
    match find(file) {
        // 読めないファイルは保存できず、下書きも戻せない（restore_draft が戻さない）ので、新しいメモにする
        Some((_, true)) => DraftHome::Unreadable,
        Some((idx, false)) => DraftHome::Memo(idx),
        None => DraftHome::Missing,
    }
}

impl JadeApp {
    /// どの編集欄でも、表のセルに打ったまだ確定していない字を本文へ入れる（窓を閉じる前。下書きに入れて、起動し直したときに戻すため）
    pub fn commit_pending_cells(&mut self, cx: &mut Context<Self>) {
        let editors: Vec<_> = self.editors.values().map(|o| o.editor.clone()).collect();
        for e in editors {
            e.update(cx, |e, cx| e.commit_cell_edit_now(cx));
        }
    }

    /// 書く下書き。前回の下書きを戻す前（起動の途中・フォルダを 1 つも開いていない間）は、前回の下書きと、その間に打った字を
    /// 一緒に書く（前回の分だけを書くと、起動の途中に打って閉じた字が消える）
    pub(super) fn drafts_to_save(&self, cx: &App) -> Vec<Draft> {
        let mut out: Vec<Draft> = self
            .editors
            .iter()
            // 今の本文を保存のスレッドが書き終えていれば、下書きに残さない（アプリを終えるときは、書き終わりの知らせが届く前に
            //   ここを通る。R162 の 3）
            .filter(|(_, o)| {
                let e = o.editor.read(cx);
                e.is_dirty() && !e.written_now()
            })
            .map(|(key, o)| {
                let e = o.editor.read(cx);
                // 元のファイルが見つからず新しいメモとして戻した下書きは、元のパスと基準を持ち越す（保存してファイルが
                //   できたら、もう要らない。drafts.js 15〜17 行。misc の係）
                let orphan = self
                    .orphan_drafts
                    .iter()
                    .find(|x| x.editor == o.editor)
                    .filter(|_| e.is_new);
                // 外で消されたメモの未保存のタブで、同じ名前の新しいメモを保存したもの（「（消されたメモ n）」に付け替えた。
                //   open.rs の rekey_saved_editor）は、元のファイルが別のメモになったので、新しいメモの下書きとして覚える
                //   （元のファイルの名前で覚えると、起動し直したときに、新しいメモの上へ未保存の変更として載る。share の係）
                let rekeyed = !e.is_new && *key != e.file;
                Draft {
                    file: (!e.is_new && !rekeyed).then(|| e.file.clone()),
                    folder: e.folder.clone(),
                    body: e.body_text().to_owned(),
                    base_updated_ms: match orphan {
                        Some(x) => x.base_updated_ms,
                        None => e.base_updated_ms(),
                    },
                    title: if rekeyed {
                        // 題は、元のメモの名前（打ち直していれば、その題）
                        e.typed_title().map(str::to_owned).or_else(|| {
                            std::path::Path::new(&e.file)
                                .file_stem()
                                .map(|s| s.to_string_lossy().into_owned())
                        })
                    } else {
                        draft_title(e.is_new, e.preset_title(), e.typed_title())
                    },
                    // 既存のメモの frontmatter も覚える（元のファイルが見つからず、新しいメモとして戻すときに無くさないため）
                    raw_frontmatter: e.raw_frontmatter().map(str::to_owned),
                    orphan: orphan.map(|x| x.file.clone()),
                }
            })
            .collect();
        // 置く場所が無く、前回から持ち越した下書き
        out.extend(self.carried_drafts.iter().cloned());
        out.extend(self.pending_drafts.iter().flatten().cloned());
        out.extend(self.loose_drafts.iter().cloned());
        // 書くたびに並びが変わらないように
        out.sort_by(|a, b| a.file.cmp(&b.file).then_with(|| a.body.cmp(&b.body)));
        out
    }

    /// 入力のたびに呼ぶ: 少し待ってから下書きを書く（続けて入力している間は待つ）
    pub(super) fn schedule_draft_save(&mut self, cx: &mut Context<Self>) {
        self.draft_seq += 1;
        let seq = self.draft_seq;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(DRAFT_DELAY).await;
            let _ = this.update(cx, |this, cx| {
                if this.draft_seq == seq {
                    this.save_ui(cx);
                }
            });
        })
        .detach();
    }

    /// 前回の未保存の下書きを、タブとして戻す（最初の読み込みの後に 1 回）
    /// `right` は、前回右のペインに開いていたタブ（ファイル）。そのメモの下書きは、ここではタブを開かず、右のペインを開き直す
    /// ときに、同じ編集欄（未保存の本文を戻したもの）を右へ開く（ここで今のペイン＝左に開くと、右のペインを開き直すときに
    /// 「もう開いている」として飛ばされ、右のタブが全部未保存なら分割ごと消えた。R123）
    pub(super) fn restore_drafts(
        &mut self,
        vault: &Rc<Vault>,
        right: &[String],
        cx: &mut Context<Self>,
    ) {
        let Some(drafts) = self.pending_drafts.take() else {
            return;
        };
        // 1 段目（前回の一覧の控え）で探しているか。控えは古いことがあるので、元のメモに結び付けた下書きは、
        //   2 段目の読み直しでファイルがあると分かるまで覚えておく（drafts.js 67〜68 行）
        self.restore_draft_list(drafts, vault, right, self.reloading, cx);
    }

    /// restore_drafts の本体。フォルダの外のメモの下書きは、そのファイルを読めたときに、ここで戻す（loose.rs の restore_loose）
    pub(super) fn restore_draft_list(
        &mut self,
        mut drafts: Vec<Draft>,
        vault: &Rc<Vault>,
        right: &[String],
        from_cache: bool,
        cx: &mut Context<Self>,
    ) {
        let _span = crate::jank::span("読み直し: 下書きを戻す");
        restore_order(&mut drafts);
        // 戻す前に、もう打った字のあるメモ（起動の途中に開いて打った）と、その本文。下書きで置き換えない
        let typed: Vec<(String, String)> = self
            .editors
            .values()
            .map(|o| o.editor.read(cx))
            .filter(|e| !e.is_new && e.is_dirty())
            // 名前は一覧のものにそろえる（下の source と比べる。大文字・小文字だけ違うと、打った字に下書きを重ねる）
            .map(|e| {
                let file = vault
                    .find(&e.file)
                    .map_or(&e.file, |i| &vault.memos()[i].file);
                (file.clone(), e.body_text().to_owned())
            })
            .collect();
        let mut carried: Vec<Draft> = Vec::new();
        self.restoring_drafts = true;
        let mut restored = 0;
        let mut orphans: Vec<String> = Vec::new();
        let mut unreadable: Vec<String> = Vec::new();
        // この起動で下書きを戻した元のメモ（claim_home）と、2 件目以降を新しいメモで戻した下書き（元のファイル, 題）
        let mut claimed: Vec<String> = typed.iter().map(|(f, _)| f.clone()).collect();
        let mut duplicates: Vec<(String, String)> = Vec::new();
        for mut d in drafts {
            // 前回の起動で元のファイルが見つからなかった下書きも、元のファイルが読めるようになっていれば元のメモに戻す（drafts.js 50〜51 行）
            //   （置く場所が無く持ち越すときに元のパスを失わないよう、d.orphan は残す）
            let src = d.file.clone().or_else(|| d.orphan.clone());
            let first_home = match src.as_deref().filter(|f| crate::vpath::is_loose(f)) {
                Some(f) => match self.loose_reads.get(f).map(|r| &r.state) {
                    Some(LooseState::Read(_)) => DraftHome::Loose,
                    Some(LooseState::Broken) => DraftHome::Unreadable,
                    _ => DraftHome::Missing,
                },
                None => draft_home(src.as_deref(), |f| {
                    vault.find(f).map(|i| (i, vault.memos()[i].broken))
                }),
            };
            // 元のメモの名前（一覧にあるメモは、一覧の名前にそろえてから比べる）
            let source = match first_home {
                DraftHome::Memo(idx) => Some(vault.memos()[idx].file.clone()),
                DraftHome::Loose => src.clone(),
                _ => None,
            };
            // 打った字が下書きと同じなら、もう戻っている
            if d.title.is_none()
                && typed
                    .iter()
                    .any(|(f, body)| Some(f) == source.as_ref() && *body == d.body)
            {
                continue;
            }
            let taken = claimed
                .iter()
                .filter(|c| Some(*c) == source.as_ref())
                .count();
            let home = claim_home(first_home, taken);
            // 新しいメモとして戻すときも、元のメモの題にする（打ち替えていなければファイル名。title_of_file）
            if home == DraftHome::Missing && d.title.is_none() {
                d.title = src.as_deref().map(title_of_file);
            }
            // 2 件目以降は、元のメモと見分けの付く題にする（持ち越すときに題が重ならないよう、d.title は変えない）
            let title = match (home, &src) {
                (DraftHome::Duplicate(n), Some(f)) => {
                    Some(duplicate_title(d.title.as_deref(), f, n))
                }
                _ => d.title.clone(),
            };
            let found = match home {
                DraftHome::Memo(idx) => Some(idx),
                _ => None,
            };
            let loose = match (home, &src) {
                (DraftHome::Loose, Some(f)) => self.loose_editor(f, cx),
                _ => None,
            };
            let editor = match (found, loose) {
                (Some(idx), _) => Some(self.editor_for(vault, idx, cx)),
                (None, Some(editor)) => Some(editor),
                (None, None) => {
                    // 新しいメモ・元のファイルが見つからない・読めない下書きは、新しいメモとして戻す。
                    // フォルダが無くなっていれば、最初のフォルダに置く
                    // 外のメモの下書きは、外のフォルダには新しく作らず、最初のフォルダに置く
                    let folder = Some(d.folder.clone())
                        .filter(|f| !crate::vpath::is_loose(f) && self.real_path(f).is_some())
                        .or_else(|| self.roots.first().map(|r| r.name.clone()));
                    folder.and_then(|f| self.create_new_editor(f, cx))
                }
            };
            let Some(editor) = editor else {
                // 置ける場所が無い: 下書きは捨てずに次の起動へ持ち越す
                carried.push(d);
                continue;
            };
            let base = d
                .base_updated_ms
                .filter(|_| matches!(home, DraftHome::Memo(_) | DraftHome::Loose));
            editor.update(cx, |e, cx| {
                if e.is_new {
                    // 既存のメモの frontmatter は、ファイルの今の中身を使う（新しいメモとして戻すときだけ、覚えたものを付ける）
                    e.start_from_template(&d.body, d.raw_frontmatter.clone(), title.clone(), cx)
                } else {
                    e.restore_draft(&d.body, base, cx);
                    // 打ち替えた題（保存していないもの）も戻す（drafts.js 60 行）
                    if let Some(t) = &d.title {
                        e.restore_typed_title(t, cx);
                    }
                }
            });
            let in_right = right.contains(&editor.read(cx).file);
            let other = self.other.iter().flat_map(|p| p.tabs.items());
            let open = self
                .tabs
                .items()
                .iter()
                .chain(other)
                .any(|t| t.id == editor);
            if !in_right && !open {
                if self.doc.is_none() {
                    self.tabs.open(editor.clone(), false);
                } else {
                    self.tabs.put_back(editor.clone(), false, None);
                }
            }
            // ファイルと同じ中身だった下書き（未保存の変更にならなかったもの）は数えない
            if !editor.read(cx).is_dirty() {
                continue;
            }
            // 元のメモに未保存の本文を戻した（次に同じメモに来た下書きは、上書きせず新しいメモにする）
            claimed.extend(source);
            match (&src, home) {
                (Some(f), DraftHome::Duplicate(_)) => {
                    duplicates.push((f.clone(), title.clone().unwrap_or_default()))
                }
                (_, DraftHome::Memo(_)) if from_cache => {
                    self.unverified_drafts.push(editor.clone());
                    restored += 1
                }
                (Some(f), DraftHome::Missing) => {
                    // 読み直して元のファイルが見つかったら、元のメモに戻す（relink_orphans）
                    self.orphan_drafts.push(Orphan {
                        editor: editor.clone(),
                        file: f.clone(),
                        base_updated_ms: d.base_updated_ms,
                    });
                    orphans.push(f.clone())
                }
                (Some(f), DraftHome::Unreadable) => unreadable.push(f.clone()),
                _ => restored += 1,
            }
        }
        self.restoring_drafts = false;
        // 持ち越した下書きがあれば、それと今の未保存の内容を一緒に書く
        let mut notes = Vec::new();
        if restored > 0 {
            notes.push(tf!(
                "前回の未保存の編集内容を復元しました（{restored}件。保存すると確定します）",
                restored = restored
            ));
        }
        if !orphans.is_empty() {
            notes.push(orphan_text(&orphans));
        }
        if !unreadable.is_empty() {
            notes.push(tf!(
                "元のファイルが UTF-8 で読めないため、未保存の編集内容を新しいメモとして復元しました（{n} 件。元のファイル: {files}）",
                n = unreadable.len(),
                files = unreadable.join(crate::i18n::list_sep())
            ));
        }
        if !duplicates.is_empty() {
            notes.push(duplicate_text(&duplicates));
        }
        if !carried.is_empty() {
            notes.push(tf!(
                "置くフォルダが無いため、{n} 件の下書きを次の起動まで残しました",
                n = carried.len()
            ));
            self.carried_drafts.extend(carried);
        }
        // 元のファイルが無いことは見落とすと困るので、Electron 版と同じく閉じるまで残す。
        //   同じメモに戻る 2 件目以降を新しいメモにしたことも、見落とすと元のメモと別に残ったことに気づけないので、閉じるまで残す
        if !orphans.is_empty() || !unreadable.is_empty() || !duplicates.is_empty() {
            self.notify_error(self.shareable(notes.join(crate::i18n::sentence_sep())));
        } else if !notes.is_empty() {
            self.notify(notes.join(crate::i18n::sentence_sep()));
        }
        self.save_ui(cx);
    }

    /// 最後の読み直しで、ルートそのものを読めなかったルートの名前（loading.rs の root_load_failures と同じ見方）
    fn failed_roots(&self) -> Vec<String> {
        self.roots
            .iter()
            .filter(|r| self.scan_errors.iter().any(|e| e.path == r.dir))
            .map(|r| r.name.clone())
            .collect()
    }

    /// 新しいメモとして戻した下書きのうち、読み直して元のファイルが見つかったものを、元のメモに戻す
    /// （Electron 版の drafts.js 129〜155 行の relinkOrphans。フォルダを読み直すたびに呼ぶ）。
    /// 元のメモを別のタブで開いているときは、勝手に混ぜない（新しいメモのタブのまま残す）
    pub(super) fn relink_orphans(&mut self, vault: &Rc<Vault>, cx: &mut Context<Self>) {
        let _span = crate::jank::span("読み直し: 下書きを付け直す");
        let in_pane = |tabs: &crate::tabs::Tabs<Entity<Editor>>, editor: &Entity<Editor>| {
            tabs.items().iter().any(|t| &t.id == editor)
        };
        // 閉じた・保存した（もう新しいメモでない）・中身を消した下書きは、もう戻さない。
        //   タブは両方のペインで探す（出していない方のペインにあるだけで外すと、元のパスを失う）
        self.orphan_drafts.retain(|o| {
            let e = o.editor.read(cx);
            e.is_new
                && e.is_dirty()
                && (in_pane(&self.tabs, &o.editor)
                    || self
                        .other
                        .as_ref()
                        .is_some_and(|p| in_pane(&p.tabs, &o.editor)))
        });
        let failed = self.failed_roots();
        let failed: Vec<&str> = failed.iter().map(String::as_str).collect();
        // 一覧にあるメモは、一覧の名前にそろえてから比べる（一覧は大文字・小文字を区別しないので、そろえないと、もう開いている
        //   メモを別のメモとみなして、打った字に重ねる）。UTF-8 で読めないメモには戻せない（restore_draft が何も入れない）ので、
        //   新しいメモのまま置く。どちらも restore_draft_list と同じ
        let memo = |f: &str| vault.find(f).map(|i| &vault.memos()[i]);
        let mut picked = relinkable(
            self.orphan_drafts
                .iter()
                .map(|o| memo(&o.file).map_or(o.file.as_str(), |m| m.file.as_str())),
            |f| self.loose_readable(f) || verified(f, memo(f).is_some_and(|m| !m.broken), &failed),
            |f| {
                self.editors.contains_key(f)
                    || vault
                        .find(f)
                        .is_some_and(|i| self.editor_of(vault, i, cx).is_some())
            },
        );
        // 元のメモのタブに置き換えるのは、今のペインのタブだけ（下の insert_before・close は今のペインを触る）。
        //   出していない方のペインの下書きは、元のパスを覚えたまま、今のペインに来てからの読み直しで戻す
        picked.retain(|&i| in_pane(&self.tabs, &self.orphan_drafts[i].editor));
        if picked.is_empty() {
            return;
        }
        let mut moved = 0;
        for i in picked.into_iter().rev() {
            let o = self.orphan_drafts.remove(i);
            let body = o.editor.read(cx).body_text().to_owned();
            let editor = match vault.find(&o.file) {
                Some(idx) => self.editor_for(vault, idx, cx),
                None => match self.loose_editor(&o.file, cx) {
                    Some(e) => e,
                    None => continue,
                },
            };
            // 終了中・読めない間に外で更新されていても気づけるよう、下書きを書いた時点の更新日時を基準にする
            let base = o.base_updated_ms.or(editor.read(cx).base_updated_ms());
            editor.update(cx, |e, cx| e.restore_draft(&body, base, cx));
            // 新しいメモのタブの場所に、元のメモのタブを置く
            let pinned = self.tabs.is_pinned(&o.editor);
            let was_current = self.doc.as_ref().is_some_and(|d| d.editor == o.editor);
            self.tabs
                .insert_before(editor.clone(), pinned, Some(&o.editor));
            self.tabs.close(&o.editor);
            self.editors.retain(|_, e| e.editor != o.editor);
            if was_current {
                self.doc = None;
                self.activate_tab(editor, cx);
            }
            moved += 1;
        }
        if moved > 0 {
            // すべて元のメモに戻せたら、「元のファイルが見つからない」の知らせを閉じる（もう起きていないことを知らせ続けない。
            //   drafts.js 150〜153 行）。閉じてから出すので、次のお知らせの下に重ねて残らない
            if self.orphan_drafts.is_empty() {
                self.close_error_if(is_orphan_text);
            }
            self.notify(relinked_text(moved));
            self.schedule_draft_save(cx);
            cx.notify();
        }
    }

    /// 起動の 2 段目の読み直しを終えたら呼ぶ: 1 段目（前回の一覧の控え）で元のメモに結び付けた下書きのうち、
    /// 読み直すと元のファイルが無かったもの（終了中に名前を変えた・消した、フォルダが読めない）を、新しいメモにする。
    /// 控えが無かったときと同じく、閉じるまで消えない知らせで元のパスを出す（控えの有無で扱いを変えない。
    /// Electron 版の drafts.js 94〜128 行の orphanIfUnverified・settleRestored）。
    /// 新しいメモにした下書きの、元のファイル（仮想パス）を返す
    pub(super) fn orphan_unverified(
        &mut self,
        vault: &Rc<Vault>,
        cx: &mut Context<Self>,
    ) -> Vec<String> {
        let _span = crate::jank::span("読み直し: 元の場所の無い下書き");
        let mut files = Vec::new();
        let failed = self.failed_roots();
        let failed: Vec<&str> = failed.iter().map(String::as_str).collect();
        for old in std::mem::take(&mut self.unverified_drafts) {
            let e = old.read(cx);
            // 読み直して、ファイルがあると分かった。保存した・中身を消した・閉じた下書きは、もう扱わない
            //   （未保存でない下書きのタブは、prune_gone_tabs が外す）。
            //   読めなかったルートの下書きも、新しいメモにする（控えが無ければ、見つからずに新しいメモで戻るため。drafts.js 116 行）
            if e.is_new
                || verified(&e.file, vault.find(&e.file).is_some(), &failed)
                || !e.is_dirty()
                || !self.tabs.items().iter().any(|t| t.id == old)
            {
                continue;
            }
            let file = e.file.clone();
            let body = e.body_text().to_owned();
            let raw = e.raw_frontmatter().map(str::to_owned);
            let base = e.base_updated_ms();
            // 題は今の題の欄（打ち替えた題か、元のメモの題）
            let title = Some(e.title_input().read(cx).text().to_owned())
                .filter(|t| !t.trim().is_empty())
                .unwrap_or_else(|| title_of_file(&file));
            // restore_drafts と同じく、フォルダが無くなっていれば最初のフォルダに置く
            let folder = Some(e.folder.clone())
                .filter(|f| !crate::vpath::is_loose(f) && self.real_path(f).is_some())
                .or_else(|| self.roots.first().map(|r| r.name.clone()));
            let Some(editor) = folder.and_then(|f| self.create_new_editor(f, cx)) else {
                // 置く場所が無い: 元のメモのタブのまま残す（保存すればファイルを作り直す）
                continue;
            };
            self.restoring_drafts = true;
            editor.update(cx, |e, cx| {
                e.start_from_template(&body, raw, Some(title), cx)
            });
            self.restoring_drafts = false;
            // 元のメモのタブの場所に、新しいメモのタブを置く（relink_orphans の逆）
            let pinned = self.tabs.is_pinned(&old);
            let was_current = self.doc.as_ref().is_some_and(|d| d.editor == old);
            self.tabs.insert_before(editor.clone(), pinned, Some(&old));
            self.tabs.close(&old);
            self.editors.retain(|_, x| x.editor != old);
            if was_current {
                self.doc = None;
                self.activate_tab(editor.clone(), cx);
            }
            self.orphan_drafts.push(Orphan {
                editor,
                file: file.clone(),
                base_updated_ms: base,
            });
            files.push(file);
        }
        if !files.is_empty() {
            self.notify_error(self.shareable(orphan_text(&files)));
            self.save_ui(cx);
            cx.notify();
        }
        files
    }
}

impl Orphan {
    /// E2E（app/e2e/areas/drafts.rs）が読む、元のファイル（仮想パス）と、新しいメモとして戻した編集欄
    pub(super) fn e2e_view(&self) -> (&str, &Entity<Editor>) {
        (&self.file, &self.editor)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 元のファイルが見つかった下書きだけを_元のメモに戻す() {
        let orphans = ["V/a.md", "V/b.md", "V/c.md"];
        // b は見つからない、c は元のメモを別のタブで開いている
        let picked = relinkable(orphans, |f| f != "V/b.md", |f| f == "V/c.md");
        assert_eq!(picked, [0]);
        // 同じメモの下書きが 2 件あれば、戻すのは 1 件だけ（2 件とも戻すと、片方の本文がもう片方で消える）
        let twice = ["V/a.md", "V/b.md", "V/a.md"];
        assert_eq!(relinkable(twice, |_| true, |_| false), [0, 1]);
        // drafts.js 149 行
        assert_eq!(
            relinked_text(2),
            "元のファイルが見つかったので、未保存の編集内容を元のメモに戻しました（2件）"
        );
    }

    /// 元のファイルが見つからない下書きは、新しいメモとして戻しても元のメモの題にする（drafts.js 12・60 行）。
    /// 知らせは元のパスを並べ、元のメモにすべて戻せたら閉じる（83〜84・150〜153 行）
    #[test]
    fn listed_memo_of_unreadable_root_is_not_verified() {
        assert!(verified("vault/a.md", true, &[]));
        assert!(!verified("vault/a.md", false, &[]));
        // 読めなかったルートは、控えのまま一覧に残るが、ファイルがあるとは分からない
        assert!(!verified("vault/a.md", true, &["vault"]));
        assert!(verified("vault/a.md", true, &["vault2"]));
    }

    #[test]
    fn orphan_keeps_title_and_its_notice_can_be_closed() {
        assert_eq!(title_of_file("vault/sub/改名.md"), "改名");
        assert_eq!(title_of_file("vault/a.b.md"), "a.b");
        let text = orphan_text(&["vault/a.md".into(), "vault/b.md".into()]);
        assert_eq!(
            text,
            "元のファイルが見つからない未保存の編集内容を、新しいメモとして復元しました（2件）。保存すると新しいファイルになります。元のファイル: vault/a.md、vault/b.md"
        );
        assert!(is_orphan_text(&format!(
            "前回の未保存の編集内容を復元しました（1件。保存すると確定します）　{text}"
        )));
        // UTF-8 で読めない下書きの知らせも一緒なら、閉じない
        assert!(!is_orphan_text(&format!(
            "{text}　元のファイルが UTF-8 で読めないため、…"
        )));
    }

    /// 知らせが出ている間に言語を替えても、元のメモにすべて戻せたら閉じる（前の言語で作った知らせの文でも見分ける）。
    /// 言語は大域の値でテストの間で替えられないので、今の言語（日本語）のまま、英語で作った知らせの文を渡す
    #[test]
    fn orphan_notice_made_in_other_language_can_be_closed() {
        use crate::i18n::{Lang, tr_in};
        let en = |ja| tr_in(Lang::En, ja);
        let text = format!(
            "{} were restored as new notes (1). Original files: vault/a.md",
            en("元のファイルが見つからない未保存の編集内容")
        );
        assert!(is_orphan_text(&text));
        assert!(!is_orphan_text(&format!(
            "{text} The original file {}",
            en("UTF-8 で読めない")
        )));
        assert!(!is_orphan_text(&format!("{text} {}", en(DUPLICATE_MARK))));
    }

    /// 既存のメモの題だけを打ち替えて終了しても、次の起動で戻せるよう、下書きに題を覚える
    /// （Electron 版の drafts.js 12〜17 行は既存のメモでも title を覚え、60 行で戻す）
    #[test]
    fn draft_keeps_typed_title_of_existing_memo() {
        assert_eq!(
            draft_title(false, None, Some("新しい題")).as_deref(),
            Some("新しい題")
        );
        assert_eq!(draft_title(false, None, None), None);
        assert_eq!(
            draft_title(true, Some("日報"), None).as_deref(),
            Some("日報")
        );
    }

    /// 同じ元のメモに戻る下書きが 2 件あると、後の方が前の本文を上書きして消していた（689d949）。
    /// 2 件目からは上書きせず、見分けの付く題の新しいメモとして戻す（Electron 版の drafts.js 51〜59 行は後勝ちで消す）
    #[test]
    fn second_draft_of_same_memo_becomes_new_memo() {
        use DraftHome::*;
        let mut claimed = Vec::new();
        let got: Vec<DraftHome> = [Memo(0), Memo(0), Memo(1), Memo(0), New, Missing]
            .into_iter()
            .map(|h| {
                let n = claimed.iter().filter(|&&c| Memo(c) == h).count();
                let r = claim_home(h, n);
                if let Memo(i) = h {
                    claimed.push(i);
                }
                r
            })
            .collect();
        assert_eq!(
            got,
            [Memo(0), Duplicate(2), Memo(1), Duplicate(3), New, Missing]
        );
        // フォルダの外のメモも同じ
        assert_eq!(claim_home(Loose, 0), Loose);
        assert_eq!(claim_home(Loose, 1), Duplicate(2));
        assert_eq!(duplicate_title(None, "vault/sub/a.md", 2), "a（下書き 2）");
        assert_eq!(
            duplicate_title(Some("打ち替えた題"), "vault/a.md", 3),
            "打ち替えた題（下書き 3）"
        );
        let text = duplicate_text(&[("vault/a.md".into(), "a（下書き 2）".into())]);
        assert!(
            text.contains("vault/a.md") && text.contains("a（下書き 2）"),
            "{text}"
        );
        // 「元のファイルが見つからない」の知らせと一緒に出しても、元のメモに戻せたときに一緒に閉じない
        assert!(!is_orphan_text(&format!(
            "{}　{text}",
            orphan_text(&["vault/b.md".into()])
        )));
    }

    /// 元のメモには、そのメモの下書き（file の下書き）を先に戻す。新しいメモで戻した下書き（orphan）は後
    /// （file の下書きの方が、そのファイルの後の編集で、基準の更新日時もそのファイルのものなので）
    #[test]
    fn drafts_of_existing_memo_are_restored_before_orphans() {
        let d = |file: Option<&str>, orphan: Option<&str>, body: &str| Draft {
            file: file.map(str::to_owned),
            folder: "vault".into(),
            body: body.into(),
            base_updated_ms: None,
            title: None,
            raw_frontmatter: None,
            orphan: orphan.map(str::to_owned),
        };
        let mut drafts = vec![
            d(None, Some("vault/a.md"), "A"),
            d(None, None, "新"),
            d(Some("vault/a.md"), None, "B"),
        ];
        restore_order(&mut drafts);
        let bodies: Vec<&str> = drafts.iter().map(|d| d.body.as_str()).collect();
        assert_eq!(bodies, ["B", "A", "新"]);
    }

    /// 元のファイルが閉じている間に UTF-8 で読めなくなっていても、下書きは捨てずに新しいメモとして戻す
    /// （読めないファイルには戻せず、戻さないと次の終了で下書きから消える）
    #[test]
    fn draft_for_unreadable_file_becomes_new_memo() {
        let find = |f: &str| match f {
            "Vault/読める.md" => Some((0, false)),
            "Vault/化けた.md" => Some((1, true)),
            _ => None,
        };
        assert_eq!(
            draft_home(Some("Vault/読める.md"), find),
            DraftHome::Memo(0)
        );
        assert_eq!(
            draft_home(Some("Vault/化けた.md"), find),
            DraftHome::Unreadable
        );
        assert_eq!(
            draft_home(Some("Vault/消えた.md"), find),
            DraftHome::Missing
        );
        assert_eq!(draft_home(None, find), DraftHome::New);
    }
}
