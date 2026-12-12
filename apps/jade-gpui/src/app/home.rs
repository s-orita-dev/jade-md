//! ようこそ画面とホーム画面の描画

use super::*;
use crate::i18n::{tf, tr};
use crate::icons;

impl JadeApp {
    /// ようこそ画面（Electron 版の `emptystate.js` の WELCOME と style.css 383〜389 行）。フォルダを 1 つも開いていないときに出す。
    /// ロゴ・見出し・説明・「フォルダを開く」「使い方を見る」（ヘルプ）
    pub(super) fn render_welcome(&self, cx: &mut Context<Self>) -> AnyElement {
        // ボタン（style.css 14〜19 行の button と button.primary）
        let button = |id: &'static str, label: &'static str, primary: bool| {
            div()
                .id(id)
                .px(px(12.))
                .py(px(4.))
                .rounded(crate::shape::radius())
                .border_1()
                .cursor_pointer()
                .map(|d| {
                    if primary {
                        let (fill, fg) = crate::shape::primary_colors(false);
                        d.bg(fill).border_color(fill).text_color(fg)
                    } else {
                        d.bg(theme::btn_bg())
                            .border_color(theme::border())
                            .text_color(theme::text())
                            .hover(|s| s.border_color(theme::accent()))
                    }
                })
                .child(label)
        };
        empty_screen(
            div()
                .max_w(px(440.))
                .p(px(24.))
                .flex()
                .flex_col()
                .items_center()
                .child(icons::logo(56.).opacity(0.9))
                .child(
                    div()
                        .mt(px(12.))
                        .mb(px(8.))
                        .text_size(style::fs_ui() + px(6.))
                        .font_weight(style::weight_title())
                        .text_color(theme::text())
                        .child(tr("Jade へようこそ")),
                )
                .child(
                    div()
                        .mb(px(20.))
                        .text_center()
                        .text_size(style::fs_sm() + px(0.5))
                        .line_height((style::fs_sm() + px(0.5)) * 1.8)
                        .child(tr("メモは、選んだフォルダの中に、普通の Markdown ファイル（.md）として保存されます。"))
                        .child(tr("まず、メモを置くフォルダを開いてください（メモ専用の空のフォルダを作って選ぶのがおすすめです）。")),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(10.))
                        .justify_center()
                        .child(
                            button("welcome-open-root", tr("フォルダを開く"), true).on_click(
                                cx.listener(|this, _, window, cx| this.pick_root(window, cx)),
                            ),
                        )
                        .child(
                            button("welcome-help", tr("使い方を見る"), false).on_click(
                                cx.listener(|this, _, window, cx| this.open_help(window, cx)),
                            ),
                        ),
                ),
        )
    }

    /// よく使う操作だけの画面（Electron 版の `emptystate.js` の START と style.css 390〜395 行）。
    /// 共有モード中（ほかのメモ名を画面に映さない）と、並べるメモが無い（空のフォルダ）ときに出す
    pub(super) fn render_start(&self, cx: &mut Context<Self>) -> AnyElement {
        let row = |id: &'static str, label: &'static str, key: &'static str| {
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(24.))
                .child(
                    div()
                        .id(id)
                        .py(px(4.))
                        .cursor_pointer()
                        .text_color(theme::link())
                        .hover(|s| s.underline())
                        .child(label),
                )
                .child(
                    div()
                        .text_size(style::fs_xs())
                        .text_color(theme::muted())
                        .child(key),
                )
        };
        let on = |d: gpui::Div, f: fn(&mut Self, &mut Window, &mut Context<Self>)| {
            d.on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| f(this, window, cx)),
            )
        };
        empty_screen(
            div()
                .p(px(24.))
                .flex()
                .flex_col()
                .items_center()
                .child(
                    div()
                        .text_size(style::fs_ui())
                        .child(tr("メモを開いていません")),
                )
                .child(
                    div()
                        .mt(px(12.))
                        .min_w(px(260.))
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .child(on(
                            row("start-new", tr("新規メモ"), "Ctrl+N"),
                            |this, window, cx| this.new_memo(&NewMemo, window, cx),
                        ))
                        .child(on(
                            row("start-find", tr("メモを探して開く"), "Ctrl+P"),
                            |_, window, cx| window.dispatch_action(Box::new(OpenQuick), cx),
                        ))
                        .child(on(
                            row("start-help", tr("ヘルプ"), "F1"),
                            |this, window, cx| this.open_help(window, cx),
                        )),
                ),
        )
    }

    /// ホーム画面（メモを開いていないとき。Electron 版の home.js・emptystate.js と style.css 398〜425 行）。
    /// メモのページと同じ作りで、左上に今日の日付の見出し、その下に欄ごとの一覧（進行中のメモ 8 件・更新の新しい順と、
    /// 最近開いたメモ 10 件。無ければ最近更新したメモ）、いちばん下によく使う操作を小さく並べる
    pub(super) fn render_home(&self, vault: &Rc<Vault>, cx: &mut Context<Self>) -> AnyElement {
        // 並べるメモが無い（空のフォルダ）: よく使う操作だけ
        if vault.is_empty() {
            return self.render_start(cx);
        }
        let by_updated = |a: &usize, b: &usize| {
            vault.memos()[*b]
                .updated_ms
                .total_cmp(&vault.memos()[*a].updated_ms)
        };
        // 見せてよいメモだけ（隠したフォルダの外で、共有中なら範囲の中。Electron 版の visibleMemos）
        let visible =
            |i: &usize| crate::share::visible(&vault.memos()[*i].folder, &self.hidden_folders);
        let mut active: Vec<usize> = (0..vault.len())
            .filter(visible)
            .filter(|&i| vault.status_of(i) == Some(Status::Active))
            .collect();
        active.sort_by(by_updated);
        let opened: Vec<usize> = self
            .recent
            .iter()
            .filter_map(|f| vault.find(f))
            .filter(visible)
            .collect();
        let (recent_title, recent) = if opened.is_empty() {
            let mut all: Vec<usize> = (0..vault.len()).filter(visible).collect();
            all.sort_by(by_updated);
            (tr("最近更新したメモ"), all)
        } else {
            (tr("最近開いたメモ"), opened)
        };
        let sections = [
            ("home-active", tr("進行中"), active, 8),
            ("home-recent", recent_title, recent, 10),
        ];

        // 更新した時刻を、いまからの近さで右端に出す（求められなければ出さない）
        let now = crate::clock::now_with_offset();
        let row =
            |key: &'static str,
             title: &'static str,
             i: usize,
             nth: usize,
             idx: usize,
             cx: &mut Context<Self>| {
                let m = &vault.memos()[idx];
                let status = vault.status_of(idx);
                let dim = matches!(status, Some(Status::Done | Status::Dropped));
                // 本文が見出しだけのメモは、書き出しがタイトルと同じになるので出さない（同じ言葉が 2 回並ぶため）
                let excerpt = home_excerpt(&m.body);
                let excerpt = if excerpt == m.title {
                    String::new()
                } else {
                    excerpt
                };
                div()
                    // id はパスから作る（読み直しで並びがずれても、押した行が別のメモにならない）。同じメモが 2 回並ぶとき
                    // （大文字小文字だけ違うパスで最近開いた）だけ、何回目かで分ける
                    .id((key, stable_id(&m.file).wrapping_add(nth)))
                    // E2E テストのときだけ、行の枠を欄の名前とメモで覚える（tools/e2e の home.test.mjs）
                    .relative()
                    .children(super::e2e::target(|| format!("home:{title}:{}", m.file)))
                    // 欄の中の上からの番号でも覚える（id はメモのパスから作るので、番号では引けない。shape・textsize）
                    .children(super::e2e::target(|| format!("home-row:{key}:{i}")))
                    .w_full()
                    .p(px(6.))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .rounded(crate::shape::radius())
                    .cursor_pointer()
                    .text_size(style::fs_ui() + px(0.5))
                    // 行の高さは本文の 1.6 倍（body の line-height）
                    .line_height((style::fs_ui() + px(0.5)) * 1.6)
                    .hover(|s| s.bg(theme::hover_bg()))
                    // 乗せると「フォルダ/題」を出す（home.js 105 行の title）
                    .tooltip(crate::tooltip::tip(home_tip(&m.folder, &m.title)))
                    // ふつうのタブで開く（emptystate.js 81 行の openMemo。nav.js 92 行で preview の既定は false）
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_memo_as(idx, Jump::Keep, false, cx)
                    }))
                    // 印: ステータスがあればその印、無ければファイルのアイコン（薄く）
                    .child(match status {
                        Some(s) => status_mark(s, crate::shape::Place::Panel),
                        None => icon(Icon::File, 14.)
                            .text_color(theme::muted())
                            .opacity(0.7),
                    })
                    .child(
                        div()
                            .flex_shrink()
                            .max_w(gpui::relative(0.45))
                            .truncate()
                            .when(dim, |d| d.text_color(theme::muted()))
                            .child(crate::ellipsis::ellipsis(m.title.clone())),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(style::fs_sm())
                            .text_color(theme::muted())
                            .child(crate::ellipsis::ellipsis(excerpt)),
                    )
                    .children(now.map(|(now_ms, offset)| {
                        div()
                            .flex_none()
                            .text_size(style::fs_xs())
                            .text_color(theme::muted())
                            .child(crate::clock::rel_time(m.updated_ms, now_ms, offset))
                    }))
            };

        let (date, weekday) = crate::clock::now()
            .map(|t| t.home_title())
            .unwrap_or_default();
        let mut page = div()
            .max_w(px(760.))
            .pt(px(28.))
            .px(gpui::relative(0.04))
            .pb(px(48.))
            .flex()
            .flex_col()
            // 見出し（.home-title。メモのタイトルと同じ書体・大きさ）と、横に小さく薄く曜日
            .child(
                div()
                    .mb(px(28.))
                    .px(px(6.))
                    .flex()
                    .items_baseline()
                    .child(
                        div()
                            .text_size(style::fs_title())
                            .line_height(style::fs_title() * 1.35)
                            .font_weight(FontWeight::BOLD)
                            .child(date),
                    )
                    .child(
                        div()
                            .ml(px(12.))
                            .text_size(style::fs_ui())
                            .text_color(theme::muted())
                            .child(weekday),
                    ),
            );
        let mut first = true;
        for (key, title, memos, max) in sections {
            if memos.is_empty() {
                continue;
            }
            let total = memos.len();
            let shown = total.min(max);
            let count =
                (total > shown).then(|| tf!("{shown} / {total} 件", shown = shown, total = total));
            page = page.child(
                home_section_head(title, count)
                    .when(!first, |d| d.mt(px(28.)))
                    .mb(px(6.)),
            );
            first = false;
            let memos: Vec<usize> = memos.into_iter().take(max).collect();
            for (i, &idx) in memos.iter().enumerate() {
                let nth = memos[..i].iter().filter(|&&j| j == idx).count();
                page = page.child(row(key, title, i, nth, idx, cx));
            }
        }
        // よく使う操作（.home-actions。文字のリンクとキーだけを横に並べる）
        let action = |id: &'static str, label: &'static str, key: &'static str| {
            div()
                .id(id)
                .flex()
                .items_baseline()
                .gap(px(8.))
                .py(px(2.))
                .cursor_pointer()
                .text_size(style::fs_sm())
                .line_height(style::fs_sm() * 1.6)
                .text_color(theme::link())
                .hover(|s| s.underline())
                .child(label)
                .child(
                    div()
                        .text_size(style::fs_xs())
                        .text_color(theme::muted())
                        .child(key),
                )
        };
        page = page.child(
            div()
                .mt(px(36.))
                .px(px(6.))
                .flex()
                .flex_wrap()
                .gap_x(px(20.))
                .gap_y(px(4.))
                .child(action("home-new", tr("新規メモ"), "Ctrl+N").on_click(
                    cx.listener(|this, _, window, cx| this.new_memo(&NewMemo, window, cx)),
                ))
                .child(action("home-find", tr("メモを探す"), "Ctrl+P").on_click(
                    cx.listener(|_, _, window, cx| window.dispatch_action(Box::new(OpenQuick), cx)),
                ))
                .child(
                    action("home-help", tr("ヘルプ"), "F1")
                        .on_click(cx.listener(|this, _, window, cx| this.open_help(window, cx))),
                ),
        );
        // 乗せている間だけ細いスクロールバー（scrollbar.rs）
        crate::scrollbar::scroll_y(
            "home-sb",
            div()
                .id("home")
                .flex_1()
                .h_full()
                .min_w(px(0.))
                .overflow_y_scroll()
                .child(page),
            crate::scrollbar::Base::Main,
        )
        .into_any_element()
    }
}

/// ホーム画面の欄の見出し（.hs-head）。窓枠は名前の後ろに線を引き（shapes.css 392・393 行）、
/// ブロックは名前を斜めに切った札にする（704・705 行）
fn home_section_head(title: &'static str, count: Option<String>) -> gpui::Div {
    let count = count.map(|n| div().font_weight(FontWeight::NORMAL).child(n));
    let head = div()
        .flex()
        .gap(px(8.))
        .text_size(style::fs_xs())
        .line_height(style::fs_xs() * 1.6)
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme::muted());
    if crate::shape::is_block() {
        let fill = crate::shape::tag();
        return head
            .items_center()
            .child(
                div()
                    .flex()
                    .child(
                        div()
                            // id は E2E が札の色を測るため（tools/e2e。Electron 版の .hs-head > :first-child）
                            .id("hs-head")
                            .pl(px(10.))
                            .pr(px(6.))
                            .bg(fill)
                            .line_height(style::fs_xs() * 1.8)
                            .font_weight(FontWeight::BOLD)
                            .text_color(theme::text_strong())
                            .child(title),
                    )
                    .child(crate::shape::cut_end(fill)),
            )
            .children(count);
    }
    let head = head.px(px(6.)).child(title).children(count);
    if crate::shape::is_frame() {
        head.items_center()
            .child(div().flex_1().h(px(1.)).bg(theme::border()))
    } else {
        // 帳面は下に点の帯（themes.css 360 行）
        crate::ledger::band_under(head.items_baseline(), 11., 6.)
    }
}

/// 行に乗せたときの吹き出し（home.js 105 行）: フォルダの仮想パスと題を「/」でつなぐ。フォルダが無ければ題だけ
pub(super) fn home_tip(folder: &str, title: &str) -> String {
    if folder.is_empty() {
        title.to_owned()
    } else {
        format!("{folder}/{title}")
    }
}

/// 本文の書き出し（Electron 版の home.js の excerptOf）。Markdown の記号を外したふつうの文にする。
/// 見出しは飛ばし（タイトルと同じことが多いため）、文が無ければ最初の見出しを使う。コードブロックの中は使わない。120 字まで
pub(super) fn home_excerpt(body: &str) -> String {
    use std::sync::LazyLock;
    static RULE: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"^\|?\s*:?-{3,}|^(-{3,}|\*{3,}|_{3,})$").unwrap());
    static CALLOUT_ONLY: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"^>\s*\[!\w+\][+-]?\s*$").unwrap());
    static HEADING: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"^#{1,6}\s+(.*)$").unwrap());
    let mut fence = false;
    let mut heading = String::new();
    for raw in body.split('\n') {
        let line = raw.trim();
        if line.starts_with("```") || line.starts_with("~~~") {
            fence = !fence;
            continue;
        }
        if fence || line.is_empty() || RULE.is_match(line) || CALLOUT_ONLY.is_match(line) {
            continue;
        }
        if let Some(h) = HEADING.captures(line) {
            if heading.is_empty() {
                heading = plain_line(&h[1]);
            }
            continue;
        }
        let text = plain_line(line);
        if !text.is_empty() {
            return clip_excerpt(text);
        }
    }
    clip_excerpt(heading)
}

/// 1 行の Markdown を、記号を外したふつうの文にする（home.js の plain）
fn plain_line(line: &str) -> String {
    use std::sync::LazyLock;
    // (正規表現, 置き換え)。home.js の plain と同じ順に当てる
    static RULES: LazyLock<Vec<(regex::Regex, &str)>> = LazyLock::new(|| {
        [
            (r"^(>\s*)+", ""),                             // 引用
            (r"^\[!\w+\][+-]?\s*", ""),                    // コールアウトの種類（題は残す）
            (r"^([-*+]|\d+[.)])\s+(\[[ xX]\]\s+)?", ""),   // 箇条書き・番号・チェックボックス
            (r"!\[[^\]]*\]\([^)]*\)", ""),                 // 画像
            (r"!\[\[[^\]]*\]\]", ""),                      // 埋め込み
            (r"\[\[([^\]|]+)\|([^\]]+)\]\]", "$2"),        // [[メモ|表示名]]
            (r"\[\[([^\]]+)\]\]", "$1"),                   // [[メモ]]
            (r"\[([^\]]*)\]\([^)]*\)", "$1"),              // [文字](URL)
            (r"<[^>]+>", ""),                              // HTML のタグ
            (r"(\*\*|__|~~|==|`)", ""),                    // 太字・取り消し・強調・コード
            (r"\*([^*\s\n](?:[^*\n]*[^*\s\n])?)\*", "$1"), // 斜体（* は単語の途中でも）
            (r"\s*\|\s*", " "),                            // 表の区切り
            (r"\s+", " "),
        ]
        .into_iter()
        .map(|(re, to)| (regex::Regex::new(re).unwrap(), to))
        .collect()
    });
    // _ の斜体は英単語の途中では斜体にしない（snake_case の _ を消さないように）。regex に後読みが無いので、前後の文字を自分で見る
    static UNDERSCORE: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"_([^_\s\n](?:[^_\n]*[^_\s\n])?)_").unwrap());
    let mut s = line.to_owned();
    for (i, (re, to)) in RULES.iter().enumerate() {
        s = re.replace_all(&s, *to).into_owned();
        // 斜体の * の次に、_ の斜体を外す（home.js と同じ順）
        if i == 10 {
            let word = |c: Option<char>| c.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
            let mut out = String::new();
            let mut last = 0;
            for m in UNDERSCORE.captures_iter(&s) {
                let all = m.get(0).unwrap();
                if word(s[..all.start()].chars().next_back()) || word(s[all.end()..].chars().next())
                {
                    continue;
                }
                out.push_str(&s[last..all.start()]);
                out.push_str(&m[1]);
                last = all.end();
            }
            out.push_str(&s[last..]);
            s = out;
        }
    }
    s.trim().to_owned()
}

/// 書き出しを 120 字までにする（越えたら 119 字と …）
fn clip_excerpt(s: String) -> String {
    const EXCERPT_LEN: usize = 120;
    if s.chars().count() > EXCERPT_LEN {
        s.chars().take(EXCERPT_LEN - 1).chain(['…']).collect()
    } else {
        s
    }
}

/// メモを開いていないときの画面の入れ物（style.css 383 行の .empty: 真ん中に置き、字は補助の色）
fn empty_screen(content: gpui::Div) -> AnyElement {
    div()
        .flex_1()
        .h_full()
        .flex()
        .items_center()
        .justify_center()
        .text_color(theme::muted())
        .child(content)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 書き出しは記号を外した最初の文() {
        let body = "# サンプル\n\n本文の段落。**太字**・*斜体*・~~取り消し~~・`コード`・[リンク](https://example.com)・[[別のメモ]] #タグ";
        assert_eq!(
            home_excerpt(body),
            "本文の段落。太字・斜体・取り消し・コード・リンク・別のメモ #タグ"
        );
    }

    #[test]
    fn 書き出しは見出しとコードと区切りを飛ばす() {
        assert_eq!(
            home_excerpt("# 題\n```\ncode\n```\n---\n- [ ] やること"),
            "やること"
        );
        assert_eq!(home_excerpt("# 題だけ"), "題だけ");
        assert_eq!(home_excerpt("> [!NOTE]\n> 注意の文"), "注意の文");
        assert_eq!(
            home_excerpt("[[メモ|表示名]] と snake_case と _斜体_"),
            "表示名 と snake_case と 斜体"
        );
        assert_eq!(home_excerpt("| a | b |\n|---|---|"), "a b");
    }

    #[test]
    fn 書き出しは120字まで() {
        let long = "あ".repeat(130);
        let got = home_excerpt(&long);
        assert_eq!(got.chars().count(), 120);
        assert!(got.ends_with('…'));
    }
}
