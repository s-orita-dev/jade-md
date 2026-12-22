//! 右の情報パネル（アウトライン・バックリンク・タグ・リンク）の描画。
//! Electron 版の infopanel.js と style.css 277〜314 行、shapes.css 116〜124・506〜520 行。
//! 節は名前の乗った箱（shape::named_box）で、見出しを押すと畳む

use super::*;
use crate::i18n::{tf, tr, trc};
use crate::shape::{self, Place};

/// 節の中の 1 行（.ip-item。ブロックは角丸なしで左右 12px）。`hover` は乗せたときの地の色。
///   GPUI の hover は 1 つの要素に 1 回しか付けられないので、色はここで 1 回だけ決める
fn ip_item(id: impl Into<gpui::ElementId>, hover: gpui::Rgba) -> gpui::Stateful<gpui::Div> {
    let id = id.into();
    let key = id.to_string();
    div()
        .id(id)
        .py(px(3.))
        .px(px(IP_ITEM_PAD))
        .rounded(shape::radius())
        .cursor_pointer()
        .truncate()
        .text_color(theme::text())
        // 乗せたときの色は 0.09 秒かけて移す（設定「動き」。motion.css の --mo-colors）
        .map(|d| crate::motion::hover_bg(d, key, hover))
}

/// 項目の左右の余白（style.css 300 行）
const IP_ITEM_PAD: f32 = 8.;

/// バックリンクの抜粋の、項目の余白に足す字下げ。Electron 版の抜粋は別の .ip-item で、左の余白は .ip-bl-line の 28px
/// （style.css 309 行）
const BACKLINK_LINE_PAD: f32 = 28. - IP_ITEM_PAD;

/// アウトラインの 1 行（`pl` は左の余白）。マウスは薄い地（.ip-h:hover）、今いる見出しは選択の地（.ip-h.cur。style.css 304 行）
fn outline_item(i: usize, pl: f32, cur: bool) -> gpui::Stateful<gpui::Div> {
    ip_item(("outline", i), theme::hover_bg())
        .pl(px(pl))
        .when(cur, |d| d.bg(theme::selected_bg()))
}

/// 中身が無いときの文（.ip-none）
fn ip_none(text: &'static str) -> gpui::Div {
    div()
        .py(px(3.))
        .px(px(8.))
        .text_size(style::fs_xs())
        .text_color(theme::muted())
        .child(text)
}

/// タグの節の小見出し（.ip-sub）
fn ip_sub(text: &'static str) -> gpui::Div {
    div()
        .pt(px(4.))
        .px(px(8.))
        .pb(px(2.))
        .text_size(style::fs_xs())
        .text_color(theme::muted())
        .child(text)
}

/// 情報パネルの幅（clamp(200px, 22vw, 260px)。開け閉めの動きでも使う）
pub(super) fn panel_width(window: &Window) -> f32 {
    (f32::from(window.viewport_size().width) * 0.22).clamp(200., 260.)
}

impl JadeApp {
    pub(super) fn render_panel(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let w = panel_width(window);
        let mut panel = div()
            .id("side-panel")
            .w(px(w))
            .flex_none()
            .h_full()
            .overflow_y_scroll()
            .bg(theme::bar_bg())
            .text_size(style::fs_sm())
            // #infopanel-body の余白
            .pt(px(6.))
            .pb(px(24.))
            .flex()
            .flex_col();
        let doc = self.doc.as_ref();

        // 節: 見出しを押すと畳む。`body` は畳んでいないときの中身
        let section = |panel: gpui::Stateful<gpui::Div>,
                       key: &'static str,
                       name: &'static str,
                       count: Option<usize>,
                       body: &dyn Fn(&mut Context<Self>) -> AnyElement,
                       cx: &mut Context<Self>| {
            let folded = self.info_folded.contains(key);
            let label = div()
                .id(("ip-head", stable_id(key)))
                .cursor_pointer()
                .child(shape::head_label(!folded, None, name))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if !this.info_folded.remove(key) {
                        this.info_folded.insert(key);
                    }
                    cx.notify();
                }));
            // 中身の余白（.ip-list。窓枠は線の箱の中で 6px 6px 8px、ブロックは下 8px だけ）
            let body = (!folded).then(|| {
                div()
                    .flex()
                    .flex_col()
                    .px(px(6.))
                    .pb(px(8.))
                    .child(body(cx))
                    .into_any_element()
            });
            // 節は中身の高さのまま並べ、パネルごとスクロールする（#infopanel-body の overflow-y: auto）。
            // named_box は、サイドバーの欄のために縮められる作り（min_h_0）なので、ここでは縮めない。
            // 縮むと、中身が節の箱からはみ出して、下の節に重なる
            panel.child(
                shape::named_box(
                    Place::Panel,
                    label,
                    count.filter(|n| *n > 0).map(|n| n.to_string().into()),
                    body,
                )
                .flex_none(),
            )
        };
        // メモを開いていなければ、節ごとに案内を出す（infopanel.js 139 行）
        let Some(doc) = doc else {
            for (key, name) in [
                ("outline", tr("アウトライン")),
                ("backlinks", tr("バックリンク")),
                ("tags", tr("タグ")),
            ] {
                panel = section(
                    panel,
                    key,
                    name,
                    None,
                    &|_| ip_none(tr("メモを開いてください")).into_any_element(),
                    cx,
                );
            }
            return crate::scrollbar::scroll_y(
                "side-panel-sb",
                panel,
                crate::scrollbar::Base::Main,
            );
        };

        // アウトライン（見出しの一覧。編集中の中身から作るので、打った見出しもすぐ出る）
        let headings = doc.editor.read(cx).headings();
        let caret = doc.editor.read(cx).caret();
        let editor = doc.editor.clone();
        // アウトラインからの移動も、戻る（Alt+←）で戻れるように覚える（JadeApp::jump_in_doc）
        let app = cx.weak_entity();
        panel = section(
            panel,
            "outline",
            tr("アウトライン"),
            None,
            &|_| {
                if headings.is_empty() {
                    return ip_none(tr("見出しがありません")).into_any_element();
                }
                let min_level = headings.iter().map(|h| h.0).min().unwrap_or(1);
                let pad = IP_ITEM_PAD;
                let cur = current_heading(&headings, caret);
                let mut list = div().flex().flex_col();
                for (i, (level, text, start)) in headings.iter().cloned().enumerate() {
                    let editor = editor.clone();
                    let app = app.clone();
                    list = list.child(
                        outline_item(i, pad + 14. * f32::from(level - min_level), cur == Some(i))
                            .on_click(move |_, window, cx| {
                                window.focus(&editor.focus_handle(cx));
                                let _ = app.update(cx, |this, cx| this.jump_in_doc(start, cx));
                            })
                            .child(crate::ellipsis::ellipsis(text)),
                    );
                }
                list.into_any_element()
            },
            cx,
        );

        // バックリンク（ファイルのアイコンと太字の題、その下に行の抜粋）
        let saved = doc.memo.is_some();
        let backlinks = &doc.backlinks;
        panel = section(
            panel,
            "backlinks",
            tr("バックリンク"),
            Some(backlinks.len()),
            &|cx| {
                // まだ保存していない新しいメモは、保存すると出る（infopanel.js 113 行）
                if !saved {
                    return ip_none(tr("保存すると表示されます")).into_any_element();
                }
                if backlinks.is_empty() {
                    return ip_none(tr("このメモへのリンクはありません")).into_any_element();
                }
                let mut list = div().flex().flex_col().gap(px(6.));
                for (i, b) in backlinks.iter().enumerate() {
                    let (source, line_start) = (b.source.clone(), b.line_start);
                    list = list.child(
                        ip_item(("backlink", i), theme::hover_bg())
                            .flex()
                            .flex_col()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.open_ref(&source, Jump::Offset(line_start), cx)
                            }))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(icon(Icon::File, 14.).text_color(theme::muted()))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .child(crate::ellipsis::ellipsis(b.title.clone())),
                                    ),
                            )
                            // 行の抜粋（.ip-bl-line）: 左 28px（ブロックは題と同じ）、折り返して 2 行まで（3 行目からは「…」で切る）
                            .child(
                                div()
                                    .pl(px(BACKLINK_LINE_PAD))
                                    .text_size(style::fs_xs())
                                    .text_color(theme::muted())
                                    .child(crate::ellipsis::ellipsis(b.snippet.clone()).lines(2)),
                            ),
                    );
                }
                list.into_any_element()
            },
            cx,
        );

        // タグ（このメモのタグと、すべてのタグ。札を横に詰める。tags.js の tagsHtml）
        // すべてのタグは、見せてよいメモだけで数える（infopanel.js 99 行・tags.js 128 行の visibleMemos）
        let all_tags = self.all_tags.clone();
        // このメモのタグは、編集中の本文から作る（打った #タグ がすぐ出る。保存していない新しいメモも。Electron 版の
        // infopanel.js 142 行の tagsHtml(view.state.doc.toString())）
        let mine: Vec<(String, Option<(usize, usize)>)> = {
            // 本文か frontmatter が変わったときだけ作り直す（打鍵のたびに描くため。editor/tags_cache.rs）
            let tags = doc.editor.read(cx).memo_tags();
            tags.iter().map(|t| (t.clone(), None)).collect()
        };
        panel = section(
            panel,
            "tags",
            tr("タグ"),
            None,
            &|cx| {
                // 札: 押すとそのタグで絞り込み、右クリックでタグのメニュー、乗せると件数の吹き出し（tags.js の chip）
                let chips = |group: &'static str, tags: Vec<(String, Option<(usize, usize)>)>| {
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(4.))
                        .px(px(6.))
                        .pt(px(2.))
                        .pb(px(6.))
                        .children(tags.into_iter().map(|(t, counts)| {
                            let (q, m) = (t.clone(), t.clone());
                            // 数字（メモの数）は名前と分けて、--sub の色（style.css 314 行の .tag-chip .n）。
                            //   名前との間は札の gap（4px。style.css 312 行）
                            chip(ChipKind::Tag, format!("#{t}"))
                                .when_some(counts, |d, (memos, _)| {
                                    d.child(
                                        div()
                                            .flex_none()
                                            .text_color(theme::muted())
                                            .child(memos.to_string()),
                                    )
                                })
                                .id((group, stable_id(&t)))
                                .cursor_pointer()
                                .tooltip(crate::tooltip::tip(tag_chip_tip(&t, counts)))
                                .on_click(
                                    cx.listener(move |this, _, _, cx| this.search_tag(&q, cx)),
                                )
                                .on_mouse_down(
                                    MouseButton::Right,
                                    cx.listener(move |this, e: &gpui::MouseDownEvent, _, cx| {
                                        this.tag_menu = Some((e.position, m.clone()));
                                        cx.notify();
                                    }),
                                )
                        }))
                };
                let mine = mine.clone();
                // 読み込みのときに作ったもの（描くたびに数え直さない。choices::shown）
                let all: Vec<_> = all_tags.to_vec();
                let mine = (!mine.is_empty()).then(|| chips("ip-tag-mine", mine));
                let all = (!all.is_empty()).then(|| chips("ip-tag-all", all));
                div()
                    .flex()
                    .flex_col()
                    .child(ip_sub(tr("このメモ")))
                    .child(match mine {
                        Some(c) => c.into_any_element(),
                        None => ip_none(tr("本文に #タグ と書くと付きます")).into_any_element(),
                    })
                    .child(ip_sub(tr("すべてのタグ（数字はメモの数）")))
                    .child(match all {
                        Some(c) => c.into_any_element(),
                        None => ip_none(tr("ありません")).into_any_element(),
                    })
                    .into_any_element()
            },
            cx,
        );

        // リンク（このメモから出ていくリンク。Electron 版には無い、jade-rs の追加）
        let links = &doc.links;
        panel = section(
            panel,
            "links",
            // 並んだリンクの一覧の題なので、英語は Links（/ の一覧・書式の「リンク」は操作なので Link）
            trc!("リンク", "情報パネルの見出し"),
            Some(links.len()),
            &|cx| {
                if links.is_empty() {
                    return ip_none(tr("ありません")).into_any_element();
                }
                let mut list = div().flex().flex_col();
                for (i, l) in links.iter().enumerate() {
                    let row = ip_item(("link", i), theme::hover_bg())
                        .child(crate::ellipsis::ellipsis(l.label.clone()));
                    list =
                        list.child(match l.target.clone() {
                            Some(target) => row.text_color(theme::link()).on_click(cx.listener(
                                move |this, _, _, cx| this.open_ref(&target, Jump::Top, cx),
                            )),
                            None => row.text_color(theme::link_missing()).cursor_default(),
                        });
                }
                list.into_any_element()
            },
            cx,
        );
        // 乗せている間だけ細いスクロールバー（scrollbar.rs）
        crate::scrollbar::scroll_y("side-panel-sb", panel, crate::scrollbar::Base::Main)
    }
}

/// 情報パネルのタグの札に乗せたときの吹き出し（Electron 版 tags.js の chip の title）。
/// すべてのタグの札は、件数（メモの数・書いた数）も添える
fn tag_chip_tip(tag: &str, counts: Option<(usize, usize)>) -> String {
    match counts {
        Some((memos, uses)) => tf!(
            "tag:{tag} で一覧を絞り込む（{memos} メモ・{uses} か所）",
            tag = tag,
            memos = memos,
            uses = uses
        ),
        None => tf!("tag:{tag} で一覧を絞り込む", tag = tag),
    }
}

#[cfg(test)]
mod tag_tip_tests {
    use super::*;

    #[test]
    fn タグの札の吹き出しは件数も添える() {
        assert_eq!(
            tag_chip_tip("案件A", Some((3, 7))),
            "tag:案件A で一覧を絞り込む（3 メモ・7 か所）"
        );
        // このメモの札は件数なし
        assert_eq!(tag_chip_tip("会議", None), "tag:会議 で一覧を絞り込む");
    }
}

/// カーソルのある節の見出し（カーソルより前で最後の見出し。Electron 版 infopanel.js の curHeadIndex）
fn current_heading(headings: &[(u8, String, usize)], caret: usize) -> Option<usize> {
    headings.iter().rposition(|(_, _, start)| *start <= caret)
}

#[cfg(test)]
mod outline_tests {
    use super::*;

    /// アウトラインの行を作っても落ちない（GPUI の hover は 1 つの要素に 2 回付けると debug 版で止まる。div.rs 670〜675 行）
    #[cfg(debug_assertions)]
    #[test]
    fn outline_item_builds_in_debug() {
        for cur in [false, true] {
            let _ = outline_item(0, 8., cur);
        }
    }

    #[test]
    fn カーソルのある節の見出し() {
        let hs = vec![(1, "a".into(), 0), (2, "b".into(), 10), (2, "c".into(), 20)];
        assert_eq!(current_heading(&hs, 0), Some(0));
        assert_eq!(current_heading(&hs, 15), Some(1));
        assert_eq!(current_heading(&hs, 20), Some(2));
        assert_eq!(current_heading(&hs, 99), Some(2));
        // 最初の見出しより前は、どれでもない
        let hs = vec![(1, "a".into(), 5)];
        assert_eq!(current_heading(&hs, 2), None);
    }
}
