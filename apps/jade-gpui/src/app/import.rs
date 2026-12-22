//! 取込の画面（Electron 版の importer.js の importPaths・renderPlan・applyPlan と、サイドバーへのドロップ）。
//! - コマンドパレットの「ファイルを取り込む」でファイルを選ぶ。サイドバーへファイル・フォルダをドロップしても取り込む
//!   （フォルダの行の上ならそのフォルダへ、それ以外は最初のフォルダへ）
//! - 手元のメモと突き合わせた一覧（新規・差分あり・同一）を出し、1 件ずつ取り込み方を選んでから取り込む。
//!   選んだ行は、手元と取込側の本文の違いを下に出す
//! - 取り込んだメモは、前の版を履歴に残して書く。本文が参照する画像も、取り込み先の images にコピーする

use std::path::PathBuf;

use super::*;
use crate::i18n::{tf, tr};
use crate::import_plan::{self, Action, Existing, Kind, PlanItem};
use crate::style::JadeStyled as _;

pub(super) struct ImportBox {
    items: Vec<PlanItem>,
    errors: Vec<String>,
    /// 同一のメモも一覧に出す
    show_same: bool,
    /// 違いを出している行と、その本文の差分（選んだときに 1 回だけ求める。history.rs の pane_rows）
    selected: Option<(usize, Vec<super::history::PaneRow>)>,
}

impl JadeApp {
    /// 取り込むファイルを選ぶ（複数可。.md・.txt）。`target` は取り込み先のフォルダ（無ければ最初のフォルダ）
    pub(super) fn pick_import(&mut self, target: Option<String>, cx: &mut Context<Self>) {
        // 窓は file_pick.rs で開く（持ち主は Jade のウィンドウ、.md・.txt に絞る）。
        //   OS の窓は画面のスレッドで開く（GPUI と同じ）ので、今の描画が終わってから開く
        cx.spawn(async move |this, cx| {
            let opts = crate::file_pick::Open {
                filter: import_plan::IMPORT_FILTER.map(|(name, spec)| (tr(name), spec)),
                multiple: true,
                ..Default::default()
            };
            let paths = match crate::file_pick::pick_open(opts) {
                Ok(Some(paths)) => paths,
                Ok(None) => return,
                Err(e) => {
                    let _ = this.update(cx, |this, cx| {
                        this.notify_error(tf!(
                            "ファイルを選ぶ画面を開けませんでした。\n{e}",
                            e = e
                        ));
                        cx.notify();
                    });
                    return;
                }
            };
            let _ = this.update(cx, |this, cx| this.start_import(paths, target, cx));
        })
        .detach();
    }

    /// ファイル・フォルダを読み込んで、確認の画面を出す。`target` は取り込み先のフォルダ（無ければ最初のフォルダ）
    pub(super) fn start_import(
        &mut self,
        paths: Vec<PathBuf>,
        target: Option<String>,
        cx: &mut Context<Self>,
    ) {
        if paths.is_empty() {
            return;
        }
        let Some(target) = target.or_else(|| self.roots.first().map(|r| r.name.clone())) else {
            // Electron 版の importer.js 51 行と同じ文。Electron 版は alert なので、閉じるまで残す
            self.notify_error(
                tr("取り込み先のフォルダがありません。先に「フォルダを開く」で、メモを置くフォルダを開いてください。"),
            );
            cx.notify();
            return;
        };
        // 読み込む間は処理中の箱を出す（importer.js 52 行の withBusy）
        self.begin_busy(tr("ファイルを読み込んでいます…"), cx);
        cx.notify();
        cx.spawn(async move |this, cx| {
            let (files, errors) = cx
                .background_executor()
                .spawn(async move { import_plan::read_paths(&paths) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.end_busy(cx);
                this.show_import(files, errors, &target, cx)
            });
        })
        .detach();
    }

    fn show_import(
        &mut self,
        files: Vec<import_plan::ImportFile>,
        errors: Vec<String>,
        target: &str,
        cx: &mut Context<Self>,
    ) {
        let Some(vault) = self.vault.clone() else {
            return;
        };
        // 同じメモは「同じフォルダに同じタイトル」（書き出しで使えない文字を全角にしたタイトルも同じとみなす）
        let find = |folder: &str, title: &str| {
            vault
                .memos()
                .iter()
                .find(|m| {
                    m.folder == folder
                        && (import_plan::same_title(&m.title, title)
                            || import_plan::same_title(
                                &crate::folder_export::safe_name(&m.title),
                                title,
                            ))
                })
                .map(|m| Existing {
                    file: m.file.clone(),
                    body: m.body.clone(),
                    raw_frontmatter: m.meta.raw.clone(),
                    updated_ms: m.updated_ms,
                })
        };
        let items = import_plan::plan(files, target, find);
        if items.is_empty() {
            // Electron 版の importer.js 55 行と同じ文（読めなかったファイルは 1 行に 1 つ）
            let mut msg =
                tr("取り込めるメモがありませんでした。\n（.md / .txt が対象です）").to_owned();
            if !errors.is_empty() {
                msg.push_str(&format!("\n\n{}", errors.join("\n")));
            }
            // Electron 版は alert なので、閉じるまで残す（読めなかった理由を読み終える前に消えないように）
            self.notify_error(msg);
            cx.notify();
            return;
        }
        self.import = Some(ImportBox {
            items,
            errors,
            show_same: false,
            selected: None,
        });
        cx.notify();
    }

    /// 選んだとおりに取り込む（1 件ずつファイルに書く。書けなかったものは最後にまとめて知らせる）
    fn apply_import(&mut self, cx: &mut Context<Self>) {
        let Some(b) = self.import.take() else {
            return;
        };
        let Some(vault) = self.vault.clone() else {
            return;
        };
        use super::import_apply::{ImportJob, Target};
        // 書く前の判断（上書きの相手・未保存の変更・場所）は、今の Vault と編集欄で、ここで済ませる。
        // 書くのは裏で 1 件ずつ（新しいメモの名前は前の件を書いた後のフォルダで決まるので、順に書く）
        let mut jobs = Vec::new();
        for it in b.items {
            let label = format!("{}/{}", it.folder, it.file.title);
            let target = match (it.action, &it.existing) {
                (Action::Skip, _) => continue,
                (Action::Overwrite, Some(e)) => {
                    let Some(m) = vault.find(&e.file).map(|i| &vault.memos()[i]) else {
                        jobs.push(ImportJob::Fail(tf!(
                            "{label}（手元のメモが無くなりました）",
                            label = label
                        )));
                        continue;
                    };
                    // 開いているメモに未保存の変更があれば、ぶつかるので上書きしない
                    if self
                        .editors
                        .get(&m.file)
                        .is_some_and(|o| o.editor.read(cx).is_dirty())
                    {
                        jobs.push(ImportJob::Fail(tf!(
                            "{label}（未保存の変更があります）",
                            label = label
                        )));
                        continue;
                    }
                    match self.real_path(&m.file) {
                        Some(p) => Target::Existing {
                            file: m.file.clone(),
                            path: p,
                            base_ms: m.updated_ms,
                        },
                        None => {
                            jobs.push(ImportJob::Fail(tf!(
                                "{label}（場所が分かりません）",
                                label = label
                            )));
                            continue;
                        }
                    }
                }
                _ => {
                    let Some(dir) = self.real_path(&it.folder) else {
                        jobs.push(ImportJob::Fail(tf!(
                            "{label}（フォルダの場所が分かりません）",
                            label = label
                        )));
                        continue;
                    };
                    Target::New {
                        dir,
                        stem: crate::folder_export::safe_name(&it.file.title),
                    }
                }
            };
            // 上書きでは本文だけを替え、手元の frontmatter を残す。追加では取り込む側のものを書く
            let raw = match (&target, &it.existing) {
                (Target::Existing { .. }, Some(e)) => {
                    crate::import_plan::overwrite_frontmatter(e.raw_frontmatter.as_deref())
                        .map(str::to_owned)
                }
                _ => it.file.raw_frontmatter.clone(),
            };
            jobs.push(ImportJob::Write {
                label,
                target,
                raw,
                body: it.file.body,
                images: it.file.images,
            });
        }
        // 書いている間は処理中の箱「取り込んでいます…」を出す（importer.js 193 行の withBusy。applyPlan は件数を出さない）。
        // 書き終えるまでウィンドウを閉じない
        let history = jade_core::history::default_root();
        self.begin_writes();
        self.begin_busy(tr("取り込んでいます…"), cx);
        let jobs = std::sync::Arc::new(jobs);
        cx.spawn(async move |this, cx| {
            let mut r = super::import_apply::ApplyResult::default();
            for i in 0..jobs.len() {
                // 上書きの相手は、書く直前に画面の側で未保存の変更を確かめ直す（箱の間は打てないが、念のため。
                // Electron 版の tagrename.js の isKeyDirty と同じ考え）。アプリが無くなっていれば書かない
                if let super::import_apply::ImportJob::Write {
                    label,
                    target: super::import_apply::Target::Existing { file, .. },
                    ..
                } = &jobs[i]
                {
                    let dirty = this
                        .update(cx, |this, cx| this.file_is_dirty(file, cx))
                        .unwrap_or(true);
                    if dirty {
                        r.failed
                            .push(tf!("{label}（未保存の変更があります）", label = label));
                        continue;
                    }
                }
                // 1 件ずつ保存の列に入れる（R162 の 3。一括の書き込みと同じ）。1 件書き終えてから次を頼むので、その間に頼まれた
                //   保存は、残りの取り込みを待たずに書ける
                let (j, h) = (jobs.clone(), history.clone());
                let one = crate::save_queue::write(move || {
                    let mut one = super::import_apply::ApplyResult::default();
                    super::import_apply::apply_one(&j[i], h.as_deref(), &mut one);
                    one
                })
                .await
                .unwrap_or_else(|_| super::import_apply::ApplyResult {
                    failed: vec![crate::save_queue::gone_text().to_owned()],
                    ..Default::default()
                });
                r.added += one.added;
                r.overwritten += one.overwritten;
                r.failed.extend(one.failed);
                r.reread.extend(one.reread);
            }
            let _ = this.update(cx, |this, cx| {
                // 上書きしたメモは、下の読み直しで必ず読む（目盛りの粗いドライブで一覧が古いまま残らないよう。R94）
                for f in &r.reread {
                    this.mark_reread(f);
                }
                // 箱は、取り込んだ中身を読み直し終えるまで出したまま（下の start_loading）
                let (before, was) = (this.load_seq, this.reloading);
                // 取り込めた数はお知らせで、取り込めなかったものは確認の窓で（importer.js 132・133 行の toast と alert。同じ文）
                this.notify(tf!(
                    "取り込みました（追加 {added}件 / 上書き {overwritten}件）",
                    added = r.added,
                    overwritten = r.overwritten
                ));
                this.pending_report = super::import_apply::failed_report(&r.failed);
                this.start_loading(cx);
                this.end_busy_after_reload(before, was, cx);
                // 書いている途中に終わる求めがあれば、ここで終わる（quit.rs）
                this.after_writes(cx);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn render_import(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let b = self.import.as_ref()?;
        let count = |k: Kind| b.items.iter().filter(|i| i.kind == k).count();
        let mut summary = tf!(
            "新規 {new}件 / 差分あり {diff}件 / 同一 {same}件",
            new = count(Kind::New),
            diff = count(Kind::Diff),
            same = count(Kind::Same)
        );
        if !b.errors.is_empty() {
            summary.push_str(&tf!(" / 読めなかったファイル {n}件", n = b.errors.len()));
        }
        let n = b.items.iter().filter(|i| i.action != Action::Skip).count();
        let (sel_bg, hover_bg) = row_colors();
        let sel_text: Option<gpui::Rgba> = None;
        let rows: Vec<_> =
            b.items
                .iter()
                .enumerate()
                .filter(|(_, it)| it.kind != Kind::Same || b.show_same)
                .map(|(i, it)| {
                    let choices = it.kind.choices().iter().map(|&a| {
                        let on = it.action == a;
                        div()
                            .id(("imp-act", i * 4 + a as usize))
                            .px_2()
                            .rounded_sm()
                            .cursor_pointer()
                            .border_1()
                            .border_color(if on { theme::accent() } else { theme::border() })
                            // 選んだ札（Electron 版の行の <select>）は、自分の不透明な地と本文の字の色。行の字の色（帳面の選んだ行は白）を
                            //   継がない（themes.css 601 行の .imp-row.sel select { color: var(--text) }。前は強調色の字に
                            //   強調色の薄い面で、どの形・テーマでも 4.5:1 に届かなかった）
                            // 選んだ札は太字にして、選んでいない札と見分ける（地と字の色だけでは差が小さい。
                            //   札を並べるのは jade-rs の作りで、Electron 版の <select> は今の値だけを見せる）
                            .when(on, |d| {
                                d.text_color(theme::text())
                                    .bg(theme::bg())
                                    .font_weight(gpui::FontWeight::BOLD)
                            })
                            .child(a.label())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                if let Some(b) = &mut this.import {
                                    b.items[i].action = a;
                                }
                                cx.notify();
                            }))
                    });
                    let (badge_bg, badge_fg) = badge_colors(it.kind);
                    // .imp-row（style.css 943 行）: 下に罫、上下 5px・左右 10px、すき間 10px
                    div()
                        .id(("imp-row", i))
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .px(px(10.))
                        .py(px(5.))
                        .border_b_1()
                        .border_color(theme::border())
                        .text_size(style::fs_sm())
                        .cursor_pointer()
                        .when(b.selected.as_ref().is_some_and(|s| s.0 == i), |d| {
                            d.bg(sel_bg).when_some(sel_text, |d, c| d.text_color(c))
                        })
                        // 乗せた色は、選んでいない行にだけ（themes.css 602 行の :hover:not(.sel)。選んだ行にも付けると、
                        //   帳面では乗せている間、薄い地に白い字になって読めなかった）
                        .when(b.selected.as_ref().is_none_or(|s| s.0 != i), |d| {
                            d.hover(|s| s.bg(hover_bg))
                        })
                        .child(
                            div()
                                .flex_none()
                                .w(px(64.))
                                .flex()
                                .justify_center()
                                .py(px(1.))
                                .rounded(shape::radius_chip())
                                .when_some(badge_bg, |d, c| d.bg(c))
                                .text_color(badge_fg)
                                .text_size(style::fs_xs())
                                .child(it.kind.label()),
                        )
                        // 名前の右に補足（.imp-row .t small。左 10px・補助の色・--fs-xs）。収まらなければ名前を … で切る
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.))
                                .flex()
                                .items_baseline()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .child(div().min_w(px(0.)).truncate().child(
                                    crate::ellipsis::ellipsis(format!(
                                        "{}/{}",
                                        it.folder, it.file.title
                                    )),
                                ))
                                .when(!it.note.is_empty(), |d| {
                                    // 帳面の選んだ行では、補足も行の字の色（白。themes.css 598 行の .imp-row.sel .t small）
                                    let sel = b.selected.as_ref().is_some_and(|s| s.0 == i);
                                    d.child(
                                        div()
                                            .flex_none()
                                            .ml(px(10.))
                                            .text_size(style::fs_xs())
                                            .when(!(sel && sel_text.is_some()), |d| {
                                                d.text_color(theme::muted())
                                            })
                                            .child(it.note.clone()),
                                    )
                                }),
                        )
                        .child(div().flex().gap_1().text_xs().children(choices))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(b) = &mut this.import
                                && let Some(it) = b.items.get(i)
                            {
                                // 選んでいる行をもう一度押すと、選択を外す（importer.js 185 行）
                                if b.selected.as_ref().is_some_and(|(s, _)| *s == i) {
                                    b.selected = None;
                                } else {
                                    // 手元と取込側の違い（frontmatter も含める。新規なら取込側だけ）
                                    let (old, new) = it.diff_texts();
                                    b.selected = Some((i, super::history::pane_rows(&old, &new)));
                                }
                            }
                            cx.notify();
                        }))
                })
                .collect();
        // 選んだ行の、手元と取込側の本文の違い
        let preview = b
            .selected
            .as_ref()
            .and_then(|(i, rows)| Some((b.items.get(*i)?, rows)))
            .map(|(it, rows)| {
                // 列の見出しは「手元：パス」「取込：パス」（importer.js 99 行。パスはフォルダ/タイトル）
                let path_of = |folder: &str, title: &str| {
                    if folder.is_empty() {
                        title.to_owned()
                    } else {
                        format!("{folder}/{title}")
                    }
                };
                let local = it
                    .existing
                    .as_ref()
                    .and_then(|e| {
                        let v = self.vault.as_ref()?;
                        v.memos().get(v.find(&e.file)?)
                    })
                    .map_or(tr("手元（なし）").to_owned(), |m| {
                        tf!("手元：{path}", path = path_of(&m.folder, &m.title))
                    });
                let incoming = tf!("取込：{path}", path = path_of(&it.folder, &it.file.title));
                (
                    super::history::diff_head(local, incoming),
                    super::history::diff_pane("imp-diff", rows).max_h(px(200.)),
                )
            });
        let card = div()
            // #import-dialog: 幅 min(1000px, 94vw)・高さ 90vh まで（style.css 936 行）
            .w(gpui::relative(0.94))
            .max_w(px(1000.))
            .max_h(gpui::relative(0.9))
            .occlude()
            .p_3()
            .flex()
            .flex_col()
            .gap_2()
            .bg(theme::panel())
            .border_1()
            .border_color(theme::border())
            .rounded(shape::radius_lg())
            .float_shadow()
            .text_size(px(13.))
            .child(
                div()
                    .font_weight(FontWeight::BOLD)
                    .child(tr("ファイルを取り込む")),
            )
            // .imp-top（style.css 938・939 行）: 件数と「同一のメモも表示」を 1 行に、すき間 16px・--fs-sm
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(16.))
                    .text_size(style::fs_sm())
                    .child(div().min_w(px(0.)).child(summary))
                    .child(
                        div()
                            .id("imp-same")
                            .flex()
                            .items_center()
                            .gap(px(4.))
                            .text_color(theme::muted())
                            .cursor_pointer()
                            .child(super::settings::checkbox(b.show_same))
                            .child(tr("同一のメモも表示"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(b) = &mut this.import {
                                    b.show_same = !b.show_same;
                                }
                                cx.notify();
                            })),
                    ),
            )
            // #imp-errors（style.css 940 行）: 赤の地（--danger-bg）と赤の枠の箱
            .when(!b.errors.is_empty(), |d| {
                d.child(
                    div()
                        .px(px(10.))
                        .py(px(6.))
                        .rounded(shape::radius())
                        .border_1()
                        .border_color(theme::error())
                        .bg(theme::danger_bg())
                        .text_size(style::fs_xs())
                        .child(tf!("読めなかったファイル: {files}", files = b.errors.join(crate::i18n::list_sep()))),
                )
            })
            .child(crate::scrollbar::scroll_y(
                "imp-list-sb",
                div()
                    .id("imp-list")
                    .max_h(px(320.))
                    .min_h(px(60.))
                    .overflow_y_scroll()
                    .border_1()
                    .border_color(theme::border())
                    .rounded(shape::radius())
                    .when(rows.is_empty(), |d| {
                        // #imp-list .none（style.css 942 行）
                        d.child(
                            div()
                                .p(px(12.))
                                .text_size(style::fs_sm())
                                .text_color(theme::muted())
                                .child(tr("取り込むものはありません")),
                        )
                    })
                    .children(rows),
                crate::scrollbar::Base::Main,
            ))
            // 乗せている間だけ細いスクロールバー（scrollbar.rs）
            .children(preview.map(|(head, pane)| {
                div().flex().flex_col().child(head).child(crate::scrollbar::scroll_y(
                    "imp-diff-sb",
                    pane,
                    crate::scrollbar::Base::Main,
                ))
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    // 行を押すと差分が出ることと、赤と緑の意味（index.html の取込のダイアログの .hint）
                    .child(
                        div()
                            .flex_1()
                            .text_size(style::fs_xs())
                            .text_color(theme::muted())
                            .child(tr("行をクリックすると本文の差分を表示します（赤: 手元にあって消える行 / 緑: 取込で増える行）")),
                    )
                    .child(
                        super::settings::button("imp-cancel", tr("やめる")).on_click(cx.listener(
                            |this, _, _, cx| {
                                this.import = None;
                                cx.notify();
                            },
                        )),
                    )
                    .child(
                        super::settings::primary_button("imp-apply", tf!("取り込む（{n}件）", n = n), false)
                            .when(n == 0, |d| d.opacity(0.5).cursor_default())
                            .on_click(
                            cx.listener(move |this, _, _, cx| {
                                if n > 0 {
                                    this.apply_import(cx);
                                }
                            }),
                        ),
                    ),
            );
        Some(
            div()
                .absolute()
                .size_full()
                .flex()
                .justify_center()
                .pt(px(50.))
                .bg(theme::backdrop())
                .child(card)
                .into_any_element(),
        )
    }
}
/// 種類の札の地と字の色（style.css 946〜948 行の .imp-row .badge）
fn badge_colors(kind: Kind) -> (Option<gpui::Rgba>, gpui::Rgba) {
    let bg = match kind {
        Kind::New => theme::diff_added(),
        Kind::Diff => theme::diff_removed(),
        Kind::Same => theme::chip(),
    };
    (Some(bg), theme::text())
}

/// 行の地: 選んだ行と、乗せた行（style.css 944・945 行）
fn row_colors() -> (gpui::Rgba, gpui::Rgba) {
    (
        theme::tint(theme::accent(), 16.),
        theme::tint(theme::accent(), 7.),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Electron 版の取込の一覧: 種類は角丸の地の札（新規は --add-bg、差分ありは --del-bg、同一は --chip-bg）で、字は本文の色。
    /// 選んだ行は強調色の 16%、乗せた行は 7%（履歴・設定のメニューと同じ）
    #[test]
    fn import_rows_follow_electron() {
        assert_eq!(
            badge_colors(Kind::New),
            (Some(theme::diff_added()), theme::text())
        );
        assert_eq!(
            badge_colors(Kind::Diff),
            (Some(theme::diff_removed()), theme::text())
        );
        assert_eq!(
            badge_colors(Kind::Same),
            (Some(theme::chip()), theme::text())
        );
        assert_eq!(
            row_colors(),
            (
                theme::tint(theme::accent(), 16.),
                theme::tint(theme::accent(), 7.)
            )
        );
    }
}
