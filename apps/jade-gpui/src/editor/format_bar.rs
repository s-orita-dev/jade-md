//! 書式ツールバー（Electron 版の format.js の buildFormatBar と、style.css・shapes.css の .e-formatbar）。
//! 設定「書式ツールバーを表示する」がオンのときだけ、本文の上に出す（既定はオフ）。
//! 文字の装飾は線のアイコンのボタン 1 つずつ、段落の形式・挿入はボタンを押すと一覧を出す。
//! 押しても本文のカーソル・選択は動かさず、その位置に書式を付ける（`/` コマンドと同じ処理）

use super::lists::LineFormat;
use super::slash::SlashAction;
use super::*;
use crate::i18n::{n_, tr};
use crate::icons::{self, Icon};
use crate::inline::Inline;
use crate::style::JadeStyled;
use crate::{image_store, shape, tooltip};

/// ボタンの高さ（.iconbtn の padding 4px＋アイコン 16px）
const BUTTON_H: f32 = 24.;
/// 帯の上下の余白（.e-formatbar の padding 3px 8px）
const PAD_Y: f32 = 3.;

/// ツールバーの高さ。ブロックの形は下の線が無い分 1px 低い
fn bar_height() -> f32 {
    BUTTON_H + PAD_Y * 2. + if shape::is_block() { 0. } else { 1. }
}

/// ボタンと一覧の項目ですること。`/` コマンドに無いもの（装飾を解除）を足す
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum BarAction {
    Slash(SlashAction),
    /// 装飾を解除（選択範囲にかかる太字・斜体・取り消し線・インラインコードの記号を外す）
    ClearInline,
}

use BarAction::Slash as S;
use SlashAction as A;

/// 文字の装飾のボタン（アイコン, 名前, キー, すること）。format.js の COMMANDS の inline と同じ並び
pub(super) const INLINE: &[(Icon, &str, &str, BarAction)] = &[
    (Icon::Bold, n_("太字"), "Ctrl+B", S(A::Wrap("**"))),
    (Icon::Italic, n_("斜体"), "Ctrl+I", S(A::Wrap("*"))),
    (Icon::BoldItalic, n_("太字＋斜体"), "", S(A::Wrap("***"))),
    (
        Icon::Strike,
        n_("取り消し線"),
        "Ctrl+Shift+X",
        S(A::Wrap("~~")),
    ),
    (
        Icon::Code,
        n_("インラインコード"),
        "Ctrl+E",
        S(A::Wrap("`")),
    ),
    (Icon::Link, n_("リンク"), "Ctrl+K", S(A::Link)),
    (
        Icon::ClearFormat,
        n_("装飾を解除"),
        "",
        BarAction::ClearInline,
    ),
];

/// 一覧を出すボタンの中身
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum BarMenu {
    /// 段落の形式
    Block,
    /// 挿入
    Insert,
}

/// 一覧を出すボタン（アイコン, 名前, 中身）。format.js の MENU_BUTTONS
const MENU_BUTTONS: [(Icon, &str, BarMenu); 2] = [
    (Icon::Heading, n_("段落の形式"), BarMenu::Block),
    (Icon::Plus, n_("挿入"), BarMenu::Insert),
];

/// 一覧の項目（アイコン, 名前とキー, すること）。format.js の COMMANDS の block・insert と同じ並び
pub(super) fn menu_items(menu: BarMenu) -> &'static [(Icon, &'static str, BarAction)] {
    match menu {
        BarMenu::Block => {
            const {
                &[
                    (
                        Icon::Heading,
                        n_("見出し1　Ctrl+Alt+1"),
                        S(A::Line(LineFormat::Heading(1))),
                    ),
                    (
                        Icon::Heading,
                        n_("見出し2　Ctrl+Alt+2"),
                        S(A::Line(LineFormat::Heading(2))),
                    ),
                    (
                        Icon::Heading,
                        n_("見出し3　Ctrl+Alt+3"),
                        S(A::Line(LineFormat::Heading(3))),
                    ),
                    (
                        Icon::Heading,
                        n_("見出し4　Ctrl+Alt+4"),
                        S(A::Line(LineFormat::Heading(4))),
                    ),
                    (
                        Icon::X,
                        n_("本文（記号を外す）　Ctrl+Alt+0"),
                        S(A::Line(LineFormat::Heading(0))),
                    ),
                    (
                        Icon::List,
                        n_("箇条書き　Ctrl+Shift+8"),
                        S(A::Line(LineFormat::Bullet)),
                    ),
                    (
                        Icon::ListOl,
                        n_("番号付きリスト　Ctrl+Shift+7"),
                        S(A::Line(LineFormat::Numbered)),
                    ),
                    (
                        Icon::CheckSquare,
                        n_("チェックリスト　Ctrl+Shift+9"),
                        S(A::Line(LineFormat::Check)),
                    ),
                    (Icon::Quote, n_("引用"), S(A::Quote)),
                    (Icon::Code, n_("コードブロック"), S(A::CodeBlock(""))),
                ]
            }
        }
        BarMenu::Insert => {
            const {
                &[
                    (Icon::File, n_("メモへのリンク [[ ]]"), S(A::WikiLink)),
                    (Icon::Paperclip, n_("ファイルへのリンク…"), S(A::FileLinks)),
                    (Icon::Table, n_("表"), S(A::Table)),
                    (Icon::Minus, n_("区切り線"), S(A::Rule)),
                    (Icon::Image, n_("画像"), S(A::Image)),
                    (Icon::Calendar, n_("今日の日付"), S(A::Date)),
                    (Icon::Braces, n_("変数 {{名前}}"), S(A::Var)),
                ]
            }
        }
    }
}

/// 選択範囲（空ならカーソルの位置）にかかる装飾の記号の位置（本文の中のバイト。前から順）。
/// 装飾の範囲（開きの記号の頭〜閉じの記号の尻）が選択範囲と端で接しているだけなら外さない（Electron 版の clearInline と同じ）
fn inline_marks(lines: &[DocLine], sel: Range<usize>) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    for line in lines {
        let marker = |pick: &dyn Fn(&Range<usize>) -> bool| {
            line.inline
                .iter()
                .find(|(r, s)| *s == Inline::Marker && pick(r))
                .map(|(r, _)| r.start + line.src..r.end + line.src)
        };
        for (inner, style) in &line.inline {
            if !matches!(
                style,
                Inline::Bold | Inline::Italic | Inline::Strike | Inline::Code
            ) {
                continue;
            }
            // 中身の直前で終わる記号と、直後から始まる記号の組
            let (Some(open), Some(close)) = (
                marker(&|r| r.end == inner.start),
                marker(&|r| r.start == inner.end),
            ) else {
                continue;
            };
            if close.end <= sel.start || open.start >= sel.end {
                continue;
            }
            out.extend([open, close]);
        }
    }
    out.sort_by_key(|r| r.start);
    out.dedup();
    out
}

/// `marks`（前から順で重ならない）を消した後の、位置 `p` の行き先
fn after_removal(marks: &[Range<usize>], p: usize) -> usize {
    marks
        .iter()
        .map(|m| p.clamp(m.start, m.end) - m.start)
        .fold(p, |p, gone| p - gone)
}

/// 名前にキーを添える（ボタンの説明は「太字 (Ctrl+B)」、右クリックの項目は「太字　Ctrl+B」。format.js と同じ）
pub(super) fn with_key(label: &str, key: &str, open: &str, close: &str) -> String {
    if key.is_empty() {
        label.to_owned()
    } else {
        format!("{label}{open}{key}{close}")
    }
}

impl Editor {
    pub(super) fn run_bar(
        &mut self,
        action: BarAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.format_menu = None;
        window.focus(&self.focus_handle);
        if self.readonly || self.locked {
            return;
        }
        match action {
            S(action) => self.run_slash(action, cx),
            BarAction::ClearInline => self.clear_inline(cx),
        }
    }

    /// 装飾を解除。すべてのカーソルの選択範囲で外し、まとめて 1 回の取り消しで戻るようにする（Electron 版と同じ）
    fn clear_inline(&mut self, cx: &mut Context<Self>) {
        self.edit_all(EditKind::Other, cx, |e, sel| {
            let marks = inline_marks(&e.lines, sel.range());
            let (first, last) = (marks.first()?, marks.last()?);
            let span = first.start..last.end;
            let text = e.buffer.text();
            let mut kept = String::new();
            let mut at = span.start;
            for m in &marks {
                kept.push_str(&text[at..m.start]);
                at = m.end;
            }
            let after = Selection {
                anchor: after_removal(&marks, sel.anchor),
                head: after_removal(&marks, sel.head),
            };
            Some((span, kept, after))
        });
    }

    /// ファイルを選ぶ窓を出し、選んだファイルを入れる。`images` なら画像として、でなければファイルへのリンクとして。
    /// GPUI の窓は拡張子で絞れないので、画像のときは画像でないファイルを除く（Electron 版は窓で画像だけに絞る）
    pub(super) fn pick_files(&mut self, images: bool, cx: &mut Context<Self>) {
        // 共有モード中（本文を編集できる設定）は、ファイルを選ぶ画面を開かない。OS のファイル選択の画面には、
        // 共有範囲の外のフォルダ名・ファイル名が映るため（Electron 版 format.js 155〜160 行の blockedWhileSharing）
        if let Some(why) = crate::share::file_pick_blocked() {
            cx.emit(EditorEvent::Notice(why.into()));
            return;
        }
        // 窓は file_pick.rs で開く（持ち主は Jade のウィンドウ）
        // deferred-lint: 窓を出している間は本体を押せず打てない（file_pick の jade_owner）。入れるのは答えた時の選択の位置
        cx.spawn(async move |this, cx| {
            let opts = crate::file_pick::Open {
                multiple: true,
                ok_label: Some(if images {
                    tr("入れる画像を選ぶ")
                } else {
                    tr("リンクするファイルを選ぶ")
                }),
                ..Default::default()
            };
            let Ok(Some(paths)) = crate::file_pick::pick_open(opts) else {
                return;
            };
            let _ = this.update(cx, |this, cx| {
                if images {
                    let picked: Vec<PathBuf> = paths
                        .into_iter()
                        .filter(|p| image_store::is_image_path(p))
                        .collect();
                    if picked.is_empty() {
                        return cx.emit(EditorEvent::SaveFailed(
                            tr("画像のファイル（PNG・JPEG・GIF など）を選んでください").into(),
                        ));
                    }
                    this.drop_files(&picked, None, cx);
                } else {
                    let text: Vec<String> = paths
                        .iter()
                        .map(|p| link::file_link_text(&p.to_string_lossy()))
                        .collect();
                    if !text.is_empty() {
                        this.insert(&text.join("\n"), EditKind::Other, cx);
                    }
                }
            });
        })
        .detach();
    }

    /// ペインが題の上（タブの真下）に置く（Electron 版の section.edit の先頭の .e-formatbar）
    pub fn render_format_bar(&self, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        // 共有モード中は出さない（Electron 版 style.css 284 行の body.sharing .e-formatbar）
        if !preview::format_bar() || crate::share::is_sharing() {
            return None;
        }
        let block = shape::is_block();
        // 閲覧専用・鍵の間は、薄くして押せなくする（Electron 版の .pane.locked .e-formatbar button）
        let off = self.readonly || self.locked;
        // .e-formatbar .iconbtn: padding 4px 6px・角は --radius・文字の色は --sub（乗せると --text と --hover の地）
        let button = |id: (&'static str, usize), tip: String| {
            div()
                .id(id)
                .h(px(BUTTON_H))
                .px(px(6.))
                .flex()
                .flex_none()
                .items_center()
                .gap(px(1.))
                .rounded(shape::radius())
                .text_color(theme::muted())
                .when(off, |d| d.opacity(0.4))
                .when(!off, |d| {
                    d.cursor_pointer()
                        .hover(|s| s.bg(theme::hover_bg()).text_color(theme::text()))
                })
                .tooltip(tooltip::tip(tip))
        };
        let mut bar = div()
            .flex_none()
            .h(px(bar_height()))
            .px(px(8.))
            .flex()
            .items_center()
            .gap(px(2.))
            .overflow_hidden()
            // ブロックは下の線が無く、帯の地（shapes.css の data-shape="block"）。
            // ほかは地を塗らず、枠の地（本文の地。すりガラスの間は半透明）を見せる（窓枠・すりガラスは transparent）
            .when(block, |d| d.bg(theme::bar_bg()))
            .when(!block, |d| d.border_b_1().border_color(theme::border()));
        for (i, (icon, label, key, action)) in INLINE.iter().enumerate() {
            let action = *action;
            bar =
                bar.child(
                    button(("fmt-bar", i), with_key(tr(label), key, " (", ")"))
                        .child(icons::icon(*icon, 16.))
                        .when(!off, |d| {
                            d.on_click(cx.listener(move |this, _, window, cx| {
                                this.run_bar(action, window, cx)
                            }))
                        }),
                );
        }
        // .fb-sep: 1px × 16px・左右 4px。ブロックは 3px の面の色
        bar = bar.child(
            div()
                .flex_none()
                .w(px(if block { 3. } else { 1. }))
                .h(px(16.))
                .mx(px(4.))
                .bg(if block { shape::blk() } else { theme::border() }),
        );
        for (i, (icon, tip, menu)) in MENU_BUTTONS.into_iter().enumerate() {
            let open = self.format_menu == Some(menu);
            bar = bar.child(
                button(("fmt-bar-menu", i), tr(tip).to_owned())
                    .relative()
                    .child(icons::icon(icon, 16.))
                    .child(icons::icon(Icon::ChevronDown, 12.))
                    .when(!off, |d| {
                        d.on_click(cx.listener(move |this, _, _, cx| {
                            this.format_menu = Some(menu);
                            cx.notify();
                        }))
                    })
                    // 一覧はボタンの左下から 2px 下に出す（Electron 版の r.left, r.bottom + 2）
                    .when(open, |d| {
                        d.child(
                            div()
                                .absolute()
                                .left_0()
                                .top(px(BUTTON_H + 2.))
                                .child(self.render_format_menu(menu, cx)),
                        )
                    }),
            );
        }
        Some(bar.into_any_element())
    }

    /// 段落の形式・挿入の一覧（Electron 版の右クリックメニュー #ctxmenu と .ctx-item）
    fn render_format_menu(&self, menu: BarMenu, cx: &mut Context<Self>) -> impl IntoElement {
        let block = shape::is_block();
        // 枠の線: 窓枠は --fr-rest、ブロックは引かずに面と影で浮かせる（shapes.css 303・642）。ブロックは余白も 0
        let line = if block {
            gpui::transparent_black().into()
        } else if shape::standard() {
            shape::fr_rest()
        } else {
            theme::border()
        };
        let mut list = div()
            .min_w(px(200.))
            .occlude()
            .when(!block, |d| d.p(px(4.)))
            .rounded(shape::radius_lg())
            .border_1()
            .border_color(line)
            .bg(theme::panel())
            .float_shadow()
            .text_size(style::fs_sm())
            .line_height(gpui::relative(1.6))
            .text_color(theme::text())
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.format_menu = None;
                cx.notify();
            }));
        for (i, (icon, label, action)) in menu_items(menu).iter().enumerate() {
            let action = *action;
            list = list.child(
                div()
                    .id(("fmt-menu", i))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .px(px(if block { 12. } else { 10. }))
                    .py(px(if block { 6. } else { 5. }))
                    .rounded(shape::radius())
                    .cursor_pointer()
                    .whitespace_nowrap()
                    .hover(move |s| {
                        s.bg(if block {
                            shape::blk()
                        } else {
                            theme::hover_bg()
                        })
                    })
                    .child(
                        div()
                            .text_color(theme::muted())
                            .child(icons::icon(*icon, 16.)),
                    )
                    .child(tr(label))
                    .on_click(
                        cx.listener(move |this, _, window, cx| this.run_bar(action, window, cx)),
                    ),
            );
        }
        deferred(anchored().child(list))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 本文の `sel` で装飾を解除した後の本文
    fn cleared(body: &str, sel: Range<usize>) -> String {
        let marks = inline_marks(&doc::layout(body), sel);
        let mut out = body.to_owned();
        for m in marks.iter().rev() {
            out.replace_range(m.clone(), "");
        }
        out
    }

    #[test]
    fn 選んだ範囲の装飾を外す() {
        let body = "前 **太字** と *斜体* と ~~線~~ と `コード` 後";
        assert_eq!(
            cleared(body, 0..body.len()),
            "前 太字 と 斜体 と 線 と コード 後"
        );
    }

    #[test]
    fn カーソルが中にある装飾だけ外す() {
        let body = "**a** *b*";
        assert_eq!(cleared(body, 2..2), "a *b*");
    }

    #[test]
    fn 端で接しているだけの装飾は外さない() {
        let body = "**a** b";
        // 選択が装飾の尻から始まる
        assert_eq!(cleared(body, 5..7), body);
        // カーソルが装飾の頭にある
        assert_eq!(cleared(body, 0..0), body);
    }

    #[test]
    fn 選択の位置は消した記号の分だけ前へ() {
        let marks = vec![0..2, 3..5];
        // 「**a** b」の b の前（6）→「a b」の 2
        assert_eq!(after_removal(&marks, 6), 2);
        // 記号の中は記号の頭へ
        assert_eq!(after_removal(&marks, 1), 0);
        assert_eq!(after_removal(&marks, 4), 1);
    }
}
