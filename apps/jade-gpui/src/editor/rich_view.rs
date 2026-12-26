//! 図（```mermaid の囲み）・行の数式（`$$`）・文中の数式（`$…$`）・HTML ブロックの表示（Electron 版の mermaid.js・math.js・htmlblock.js）。
//! カーソルがブロックに無いとき、1 行目に画像を出し、残りの行は高さ 0 にする（畳んだ行と同じ扱い）。
//! 描けるまで・描けなかったときは、ふだんどおり文字の行を出す。
//! 画像をクリックすると、記号に戻ってカーソルを置く（図は中身の先頭、式は式の位置、HTML ブロックは先頭）。
//! HTML ブロックの画像は、リンクと `<summary>` の上だけ別に受ける（リンクは開き、`<summary>` は `<details>` を開け閉めして撮り直す）。
//! 描く仕組みは `crate::webview`。

use crate::i18n::{n_, tr};
use std::sync::Arc;

use gpui::Task;

use super::*;
use crate::doc::{BlockKind, RichBlock};
use crate::style::JadeStyled;
use crate::webview::{self, Hit, HitAction, Kind, Look, Scale, Source, View, html_width};

/// 式を描くときの、本文の文字の大きさ（CSS px）。描画のページ（page.html）は 16px の文字の中に式を置いて測る
/// （KaTeX の既定の 1.21em が、ちょうど本文に合う大きさになる）。式の画像は、行の文字の大きさに合わせてこの比で拡縮する
const MATH_BASE_PX: f32 = 16.;

/// 待っている描画があるとき、終わるのを待つ task を入れておく場所（欄に 1 つ）
pub(super) type WaitSlot = Rc<RefCell<Option<Task<()>>>>;

/// HTML ブロックを出すときに、編集欄が覚えておくもの
#[derive(Default)]
pub(super) struct HtmlState {
    /// ブロックの文字 → 開け閉めを書いたときと逆にしている `<details>` の印（下の位から、文書の中の順）。
    /// ブロックを書き換えると文字が変わるので、印も自然に外れる
    flips: HashMap<String, u32>,
    /// ブロックの文字 → 最後に描けた画像。撮り直している間（幅が変わった・`<details>` を開け閉めした）、
    /// 文字に戻さず、これを出し続ける
    last: HashMap<String, Shown>,
}

/// 出している HTML ブロックの画像
#[derive(Clone)]
struct Shown {
    image: Arc<gpui::RenderImage>,
    /// CSS px
    size: (f32, f32),
    hits: Arc<[Hit]>,
}

/// 最後に描けた画像を覚えておく数の上限（超えたら忘れる。忘れても、描き直すまで文字で出るだけ）
const HTML_LAST_CAP: usize = 64;

/// 編集欄が持つ HTML ブロックの状態
pub(super) type HtmlSlot = Rc<RefCell<HtmlState>>;

/// 本文の行の左右の余白（`style::line_container` の左右の余白の和。紙の余白は `width_px` から引いてある）
const ROW_PAD_X: f32 = style::LINE_PAD_L + style::LINE_PAD_R;

/// 図の行を描くのに要るもの（描画のたびに作る）
pub(super) struct RichCtx {
    pub blocks: Rc<Vec<RichBlock>>,
    pub lines: Rc<Vec<DocLine>>,
    pub look: Look,
    /// 画面の倍率
    pub window_scale: f32,
    /// 本文の倍率
    pub zoom: f32,
    /// この描画の頭の `webview::next_frame()` の番号
    pub epoch: u64,
    pub wait: WaitSlot,
    pub weak: WeakEntity<Editor>,
    pub focus: FocusHandle,
    /// 紙の幅（px。編集欄の幅から紙の左右の余白を引いたもの。前の描画のときの値。まだ分からなければ 0）。
    /// HTML ブロックを折り返す幅を決める
    pub width_px: f32,
    /// メモのフォルダ（実際の場所。HTML ブロックの `images/…` を読む）
    pub dir: Arc<str>,
    pub html: HtmlSlot,
    /// 書き換えられるメモか（ヘルプ・閲覧専用では「クリックで編集」を出さない）
    pub editable: bool,
}

/// いまのテーマの、図の描き方（明暗と文字色）
pub(super) fn current_look() -> Look {
    let c = theme::text();
    let byte = |v: f32| (v.clamp(0., 1.) * 255.).round() as u32;
    Look {
        dark: theme::is_dark(),
        fg: byte(c.r) << 16 | byte(c.g) << 8 | byte(c.b),
    }
}

/// 図のブロックの行の出し方
pub(super) enum RichRow {
    /// 画像（ブロックの 2 行目以降は高さ 0 の行）
    Image(gpui::AnyElement),
    /// ふだんどおり文字の行を出す。`Some` なら、その行の下に「描けませんでした」の 1 行を足す
    /// （描けなかった図の、閉じの囲みの行）
    Text(Option<String>),
}

/// 文の中に挟む式の画像（描けているもの）
pub(super) struct MathPic {
    image: Arc<gpui::RenderImage>,
    /// 表示する大きさ（px。行の文字の大きさに合わせてある）
    size: (f32, f32),
    /// 下の余白（px）。負なら、行の下へはみ出させる。式のベースラインを、行の文字のベースラインにそろえる
    margin_bottom: f32,
    /// クリックしたときにカーソルを置く本文の位置（式の `$` の次）
    target: usize,
}

/// 行の文字の大きさ（本文の倍率を掛ける前の px）。`style::line_container` の大きさと同じ
fn line_font_px(kind: &LineKind) -> f32 {
    match kind {
        LineKind::Heading(1) => 22.,
        LineKind::Heading(2) => 19.,
        LineKind::Heading(3) => 17.,
        LineKind::Heading(_) => 15.,
        _ => 14.,
    }
}

/// 文の中の式の画像の下の余白（px）。式のベースラインを、行の文字のベースラインにそろえる。
/// 行の中の画像は下端をそろえて並ぶので、画像の下端を「文字のベースラインより、式の深さ `math_depth` だけ下」に置く。
/// 文字のベースラインは、GPUI が文字の行を描く所（text_system/line.rs の paint）と同じく、
/// 行の高さの余りを上下に等分した位置（上から `(line_h - ascent - descent) / 2 + ascent`）。
/// GPUI の `TextSystem::descent` は Windows では負の値を返す（DirectWrite の正の descent を符号を変えて入れる）。
/// `TextSystem::baseline_offset` はそれを正として足し引きするので、ベースラインが descent の分だけ下になる
/// （Yu Gothic UI の 14px で 3.51px）。そこで descent は向きを問わず長さとして使う
fn math_margin_bottom(line_h: f32, ascent: f32, descent: f32, math_depth: f32) -> f32 {
    let descent = descent.abs();
    // 行の下端から、文字のベースラインまでの長さ
    let below_text = (line_h - ascent - descent) / 2. + descent;
    below_text - math_depth
}

impl RichCtx {
    /// カーソルの無い図・式のブロックを描くと、2 行目から高さ 0 になるか（row が 1 行目に画像・「図を描いています…」の箱を
    /// 出すとき）。頼まずに今の状態を見るだけなので、見えていないブロックにも使える（本文のスクロールバーが、その行を
    /// 位置に数えない。render.rs の empty_rows。R216）。
    /// 図は、描けなかったとき（文字のまま）のほかは高さ 0（まだ頼んでいなくても、見えたら「描いています」の箱になる）。
    /// 式も、描けなかったときのほかは true にする。描いている間は文字のまま出す（高さがある）が、描き終わるたびに数が
    /// 変わらないよう、描けたものとして扱う。HTML ブロックは、幅と撮り直しで決まるので false（行に数える）
    /// `any_failed` は webview::any_failed() を描くたびに 1 回引いたもの
    pub fn empty_tail(&self, block: &RichBlock, any_failed: bool) -> bool {
        empty_tail_of(block, self.look, any_failed, webview::known)
    }

    /// この行の出し方を決める。画像にするのは、図・式のブロックの行で、カーソルが無く、描けているとき。
    /// 文字のまま出すのは、ブロックの外・カーソルがある・描いている最中・描けなかったとき。
    /// `revealed` は、そのブロックの行のどれかにカーソルがあるか
    pub fn row(
        &self,
        ix: usize,
        revealed: impl Fn(&Range<usize>) -> bool,
        cx: &mut App,
    ) -> RichRow {
        let Some(block) = self.block_at(ix) else {
            return RichRow::Text(None);
        };
        if revealed(&block.lines) {
            return RichRow::Text(None);
        }
        let target = self
            .lines
            .get(block.content_line())
            .map_or(0, |l| l.start + block.content_col());
        // 式の画像は、文字の大きさに合わせて拡縮する（図は等倍）
        let (kind, k) = match block.kind {
            BlockKind::Mermaid => (Kind::Mermaid, 1.),
            BlockKind::Math => (
                Kind::Math { display: true },
                line_font_px(&LineKind::Text) / MATH_BASE_PX,
            ),
            BlockKind::Html => return self.html_row(block, ix, target, cx),
        };
        // 空の式は描くものが無い。Electron 版と同じ「（空の数式）」を出す
        if block.kind == BlockKind::Math && block.text.is_empty() {
            return RichRow::Image(if ix == block.lines.start {
                self.placeholder_row(tr("（空の数式）"), target, MATH_TIP)
            } else {
                div().h(px(0.)).into_any_element()
            });
        }
        let source = Source::new(kind, block.text.as_str(), self.look);
        let scale = Scale::from_factor(self.window_scale * self.zoom * k);
        match webview::lookup(&source, scale, cx) {
            View::Ready {
                image, size, exact, ..
            } => {
                // 倍率を変えた直後は、前の倍率の画像を出しながら描き直しを待つ
                if !exact {
                    self.watch(cx);
                }
                RichRow::Image(if ix == block.lines.start {
                    self.image_row(image, size.0 * k, target, block_tip(block.kind))
                } else {
                    div().h(px(0.)).into_any_element()
                })
            }
            View::Pending => {
                self.watch(cx);
                // 図は、描き終わるまで「図を描いています…」の箱を出す（Electron 版の mermaid.js 81 行）
                if block.kind == BlockKind::Mermaid {
                    RichRow::Image(if ix == block.lines.start {
                        self.placeholder_row(tr("図を描いています…"), target, MERMAID_TIP)
                    } else {
                        div().h(px(0.)).into_any_element()
                    })
                } else {
                    RichRow::Text(None)
                }
            }
            // 描けなかった。文字のまま出す。図は、閉じの囲みの下に理由を出す
            // （式は、書き間違いなら KaTeX が赤字で描くので、ここへ来るのは描く仕組みが動かないときだけ）
            View::Failed(why) => RichRow::Text(
                (block.kind == BlockKind::Mermaid && ix + 1 == block.lines.end)
                    .then(|| webview::failure_note(&why)),
            ),
        }
    }

    /// HTML ブロックの行。カーソルが無く、撮れていれば画像（残りの行は高さ 0）。
    /// 撮り直している間は、前に撮れた画像を出し続ける（文字に戻って、ちらつかないように）。
    /// 編集欄の幅がまだ分からないとき・撮れなかったときは、文字のまま出す
    fn html_row(&self, block: &RichBlock, ix: usize, target: usize, cx: &mut App) -> RichRow {
        if self.width_px <= 0. {
            return RichRow::Text(None);
        }
        let width = html_width((self.width_px - ROW_PAD_X) / self.zoom);
        let flips = self
            .html
            .borrow()
            .flips
            .get(&block.text)
            .copied()
            .unwrap_or(0);
        let source = Source::new(
            Kind::Html {
                width,
                flips,
                dir: self.dir.clone(),
            },
            block.text.as_str(),
            self.look,
        );
        let scale = Scale::from_factor(self.window_scale * self.zoom);
        let shown = match webview::lookup(&source, scale, cx) {
            View::Ready {
                image,
                size,
                hits,
                exact,
                ..
            } => {
                if !exact {
                    self.watch(cx);
                }
                let shown = Shown { image, size, hits };
                if ix == block.lines.start {
                    let mut state = self.html.borrow_mut();
                    if state.last.len() >= HTML_LAST_CAP && !state.last.contains_key(&block.text) {
                        state.last.clear();
                    }
                    state.last.insert(block.text.clone(), shown.clone());
                }
                Some(shown)
            }
            View::Pending => {
                self.watch(cx);
                self.html.borrow().last.get(&block.text).cloned()
            }
            View::Failed(_) => None,
        };
        let Some(shown) = shown else {
            return RichRow::Text(None);
        };
        RichRow::Image(if ix == block.lines.start {
            self.html_image_row(shown, &block.text, target)
        } else {
            div().h(px(0.)).into_any_element()
        })
    }

    /// HTML ブロックの画像の行。左に寄せ、リンクと `<summary>` の上だけ別に受ける。
    /// 押せる所の位置は画像の大きさに対する割合で置く（欄が狭くて画像を縮めても、ずれない）
    fn html_image_row(&self, shown: Shown, key: &str, target: usize) -> gpui::AnyElement {
        let (w, h) = (shown.size.0.max(1.), shown.size.1.max(1.));
        let mut pic = div()
            .relative()
            .w(px(w * self.zoom))
            .max_w_full()
            .child(gpui::img(shown.image).w_full());
        for (i, hit) in shown.hits.iter().enumerate() {
            pic = pic.child(self.hit_area(i, hit, (w, h), key));
        }
        // 本文の幅を抑えるのは、行を置く所（editor/render.rs の on_page）
        self.block_row(pic.into_any_element(), target, false, HTML_TIP)
    }

    /// 画像の上の、押せる所 1 つ（リンク・`<summary>`）。押しても記号には戻さない。
    /// id は E2E が押す所を見分けるため（ブロックの枠の子なので `#rich-block-{target}/html-hit-{i}`。i は画像の中の順）
    fn hit_area(&self, i: usize, hit: &Hit, (w, h): (f32, f32), key: &str) -> gpui::AnyElement {
        let weak = self.weak.clone();
        let action = hit.action.clone();
        let key = key.to_owned();
        div()
            .id(("html-hit", i))
            .absolute()
            .left(gpui::relative(hit.x / w))
            .top(gpui::relative(hit.y / h))
            .w(gpui::relative(hit.w / w))
            .h(gpui::relative(hit.h / h))
            .cursor_pointer()
            .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                cx.stop_propagation();
                let action = action.clone();
                let key = key.clone();
                let _ = weak.update(cx, |this, cx| match action {
                    HitAction::Link(href) => cx.emit(EditorEvent::OpenSpan(SpanKind::Url(href))),
                    HitAction::Toggle(n) => this.toggle_html_details(&key, n, cx),
                });
            })
            .into_any_element()
    }

    pub fn block_at(&self, ix: usize) -> Option<&RichBlock> {
        let at = self.blocks.partition_point(|b| b.lines.end <= ix);
        self.blocks.get(at).filter(|b| b.lines.contains(&ix))
    }

    /// 文の中の式（`$…$`）のうち、描けているものを返す（範囲は行の文字の中の位置）。
    /// 描いている最中・描けなかったものは返さず、文字のまま出す。
    /// 画像の高さは、式のベースラインを行の文字のベースラインにそろえる（`math_margin_bottom`）
    pub fn inline_maths(
        &self,
        ix: usize,
        line: &DocLine,
        window: &Window,
        cx: &mut App,
    ) -> Vec<(Range<usize>, MathPic)> {
        let found = crate::inline::inline_math(&line.text);
        // 行の数式のブロックの中の行は、ブロックが描けるまで文字のまま（ブロックの中の `$…$` を別に描かない）
        if found.is_empty() || self.block_at(ix).is_some() {
            return Vec::new();
        }
        let font_px = line_font_px(&line.kind) * self.zoom;
        let k = font_px / MATH_BASE_PX;
        let line_h = (style::text_prefs().line_height * font_px).round();
        let text_system = window.text_system();
        let font_id = text_system.resolve_font(&gpui::font(theme::UI_FONT));
        let ascent = f32::from(text_system.ascent(font_id, px(font_px)));
        let descent = f32::from(text_system.descent(font_id, px(font_px)));
        let scale = Scale::from_factor(self.window_scale * k);
        let mut out = Vec::new();
        for r in found {
            let tex = &line.text[r.start + 1..r.end - 1];
            let source = Source::new(Kind::Math { display: false }, tex, self.look);
            match webview::lookup(&source, scale, cx) {
                View::Ready {
                    image,
                    size,
                    baseline,
                    hits: _,
                    exact,
                } => {
                    if !exact {
                        self.watch(cx);
                    }
                    out.push((
                        r.clone(),
                        MathPic {
                            image,
                            size: (size.0 * k, size.1 * k),
                            margin_bottom: math_margin_bottom(
                                line_h,
                                ascent,
                                descent,
                                (size.1 - baseline) * k,
                            ),
                            target: line.src + r.start + 1,
                        },
                    ));
                }
                View::Pending => self.watch(cx),
                View::Failed(_) => {}
            }
        }
        out
    }

    /// 描けなかった図の下に出す 1 行（.9em の赤。style.css 625 行の .cm-mermaid.error）
    pub fn failure_row(&self, note: String) -> gpui::AnyElement {
        style::line_container(&LineKind::Text, self.zoom)
            .text_size(px(14. * 0.9 * self.zoom))
            .text_color(theme::error())
            .child(note)
            .into_any_element()
    }

    /// 描き終わったら、この欄を描き直す（待つ task は欄に 1 つ。描画のたびに作り直すので、番号は最新になる）
    fn watch(&self, cx: &mut App) {
        if self.wait.borrow().is_some() {
            return;
        }
        let changed = webview::changed(self.epoch);
        let weak = self.weak.clone();
        let task = cx.spawn(async move |cx| {
            if changed.await.is_ok() {
                let _ = weak.update(cx, |_, cx| cx.notify());
            }
        });
        *self.wait.borrow_mut() = Some(task);
    }

    /// ブロックの行。中央に寄せ、押すと `target`（本文の位置）にカーソルを置く。
    /// `width` は、本文の倍率を掛ける前の表示の幅（px）
    fn image_row(
        &self,
        image: Arc<gpui::RenderImage>,
        width: f32,
        target: usize,
        tip: &'static str,
    ) -> gpui::AnyElement {
        self.block_row(
            gpui::img(image)
                .w(px(width * self.zoom))
                .max_w_full()
                .into_any_element(),
            target,
            true,
            tip,
        )
    }

    /// 描くものが無いブロックの代わりの 1 行（空の式）
    fn placeholder_row(
        &self,
        text: &'static str,
        target: usize,
        tip: &'static str,
    ) -> gpui::AnyElement {
        self.block_row(
            div()
                .font_mono()
                .text_size(px(12.6 * self.zoom))
                .text_color(theme::muted())
                .child(text)
                .into_any_element(),
            target,
            true,
            tip,
        )
    }

    /// ブロックの行。`center` なら中央に、でなければ左に寄せる
    /// `tip` はマウスを乗せたときの説明
    fn block_row(
        &self,
        child: gpui::AnyElement,
        target: usize,
        center: bool,
        tip: &'static str,
    ) -> gpui::AnyElement {
        let (weak, focus) = (self.weak.clone(), self.focus.clone());
        style::line_container(&LineKind::Text, self.zoom)
            .py_2()
            .flex()
            .when(center, |d| d.justify_center())
            .child(
                rich_block_frame(weak.entity_id(), target)
                    .tooltip(crate::tooltip::tip(tip))
                    .group("rich-block")
                    .relative()
                    .max_w_full()
                    .rounded_sm()
                    .border_1()
                    .cursor_pointer()
                    .child(child)
                    // 乗せると右上に「クリックで編集」（style.css 649〜651 行。ヘルプ・閲覧専用は出さない）
                    .when(self.editable, |d| {
                        d.child(
                            div()
                                .absolute()
                                .top(px(4.))
                                .right(px(6.))
                                .px(px(6.))
                                .rounded(crate::shape::radius())
                                .bg(theme::bg())
                                .font_ui()
                                .text_size(style::fs_xs())
                                .text_color(theme::muted())
                                .invisible()
                                .group_hover("rich-block", |s| s.visible())
                                .child(tr("クリックで編集")),
                        )
                    })
                    // 左クリックで、記号に戻ってカーソルを置く（行のクリックにはしない）
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                        cx.stop_propagation();
                        window.focus(&focus);
                        let _ = weak.update(cx, |this, cx| this.open_rich_block(target, cx));
                    }),
            )
            .into_any_element()
    }
}

/// 表のセルの中の式の画像。`k` はセルの文字の大きさの、本文の文字に対する倍率。
/// クリックはセルに任せる（Electron 版と同じく、セルの編集になる）
pub(super) fn render_cell_math(pic: MathPic, k: f32) -> gpui::AnyElement {
    div()
        .flex_none()
        .mx(px(1.))
        .mb(px(pic.margin_bottom * k))
        .w(px(pic.size.0 * k))
        .h(px(pic.size.1 * k))
        .child(gpui::img(pic.image).size_full())
        .into_any_element()
}

/// 図・式・HTML のブロックの枠（style.css 647 行）: ふだんは透明で、乗せると線の色に移す（transition: outline-color）。
/// `editor` は編集欄（分割で同じメモを 2 つ出しても、乗せた方だけが動くように名前を分ける）。
/// GPUI の hover は 1 つの要素に 1 回だけなので、hover_fade の上に hover を足さない
fn rich_block_frame(editor: gpui::EntityId, target: usize) -> gpui::Stateful<gpui::Div> {
    crate::motion::hover_fade(
        div().id(("rich-block", target)),
        format!("rich-block-{editor}-{target}"),
        crate::motion::Fade::Border {
            rest: gpui::transparent_black().into(),
            hover: theme::border(),
        },
        |s| s,
    )
}

/// 文の中に挟む式の画像。押すと式の中にカーソルを置く（記号に戻る）
pub(super) fn render_inline_math(
    pic: MathPic,
    weak: WeakEntity<Editor>,
    focus: FocusHandle,
) -> gpui::AnyElement {
    let target = pic.target;
    div()
        .flex_none()
        .mx(px(1.))
        .mb(px(pic.margin_bottom))
        .w(px(pic.size.0))
        .h(px(pic.size.1))
        .rounded_sm()
        .cursor_pointer()
        .hover(|s| s.bg(theme::hover_bg()))
        .child(gpui::img(pic.image).size_full())
        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
            cx.stop_propagation();
            window.focus(&focus);
            let _ = weak.update(cx, |this, cx| this.open_rich_block(target, cx));
        })
        .into_any_element()
}

impl Editor {
    /// HTML ブロックの `<summary>` を押したとき、`n` 番目の `<details>` の開け閉めを逆にする（撮り直す）
    pub(super) fn toggle_html_details(&mut self, key: &str, n: u32, cx: &mut Context<Self>) {
        if n >= 32 {
            return;
        }
        *self
            .html
            .borrow_mut()
            .flips
            .entry(key.to_owned())
            .or_insert(0) ^= 1 << n;
        cx.notify();
    }

    /// 図・式の画像をクリックしたとき、本文の位置 `offset` にカーソルを置く
    pub(super) fn open_rich_block(&mut self, offset: usize, cx: &mut Context<Self>) {
        self.goal_col = None;
        self.goal_x = None;
        self.table_pick = None;
        self.table_menu = None;
        self.image_ui.menu = None;
        self.format_menu = None;
        self.move_to(offset.min(self.buffer.len()), false, cx);
    }
}

/// 図・式・HTML のブロックの吹き出し（Electron 版の mermaid.js 80 行・math.js 179 行・htmlblock.js 54 行と同じ）
const MERMAID_TIP: &str = n_("クリックでコードを編集");
const MATH_TIP: &str = n_("クリックで式を編集");
const HTML_TIP: &str = n_("クリックで HTML を編集");

fn block_tip(kind: BlockKind) -> &'static str {
    match kind {
        BlockKind::Mermaid => tr(MERMAID_TIP),
        BlockKind::Math => tr(MATH_TIP),
        BlockKind::Html => tr(HTML_TIP),
    }
}

/// RichCtx::empty_tail の中身。`any_failed` は、描けなかったものが 1 つでもあるか（描くたびに 1 回だけ引く）。
/// `known` は、ブロックの状態を引く（webview::known）
pub(super) fn empty_tail_of(
    block: &RichBlock,
    look: Look,
    any_failed: bool,
    known: impl FnOnce(&Source) -> webview::Known,
) -> bool {
    // 描けないのは、図・式がどれも「描けなかった」ときだけ。1 つも無ければ引かずに決まる。引くには本文を写して
    // ハッシュを取るので、描くたびに全部のブロックで引くと、図 1,000 個（1.9MB）のメモで打つ 1 コマが 2.8ms 遅れた
    if !any_failed {
        return block.kind != BlockKind::Html;
    }
    match block.kind {
        BlockKind::Mermaid => {
            let source = Source::new(Kind::Mermaid, block.text.as_str(), look);
            known(&source) != webview::Known::Failed
        }
        BlockKind::Math => {
            // 描いている最中は文字のまま出す（高さがある）が、行には数えない。描き終わった時に数が変わると、
            // 初めてつまみを動かす間に式が次々と描けて全体の行の数が減り、離した瞬間につまみが 161px 跳んだ
            // （式 100 個のメモ、溝の 3/4。描き終わるまで数える形で測った）
            if block.text.is_empty() {
                return true;
            }
            let source = Source::new(Kind::Math { display: true }, block.text.as_str(), look);
            known(&source) != webview::Known::Failed
        }
        BlockKind::Html => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blocks(n: usize) -> Vec<RichBlock> {
        (0..n)
            .flat_map(|i| {
                let at = i * 10;
                [
                    RichBlock {
                        kind: BlockKind::Mermaid,
                        lines: at..at + 4,
                        text: format!(
                            "graph TD
  A{i} --> B{i}"
                        ),
                    },
                    RichBlock {
                        kind: BlockKind::Math,
                        lines: at + 5..at + 8,
                        text: format!("x_{i} = {i}"),
                    },
                ]
            })
            .collect()
    }

    const LOOK: Look = Look { dark: false, fg: 0 };

    /// 描くたびに全部のブロックで求めるので、描けなかったものが無いときは、ブロックの本文を写して状態を引かない
    /// （図 1,000 個・1.9MB のメモで、打つ 1 コマが 9.3〜10.1ms → 12.1〜12.3ms に遅れた。R216）
    #[test]
    fn empty_tail_looks_nothing_up_when_nothing_failed() {
        let blocks = blocks(1_000);
        let looked = std::cell::Cell::new(0);
        let all = blocks.iter().all(|b| {
            empty_tail_of(b, LOOK, false, |_| {
                looked.set(looked.get() + 1);
                webview::Known::Ready
            })
        });
        assert!(all);
        assert_eq!(
            looked.get(),
            0,
            "描けなかったものが無いのに、ブロックの状態を引いた"
        );
    }

    /// 描けなかったものがあれば、ブロックごとに引き、描けなかったブロックだけ行に数える（文字のまま出す）
    #[test]
    fn empty_tail_counts_failed_blocks() {
        let blocks = blocks(3);
        let failed = |s: &Source| {
            if s.text.contains("A1 ") {
                webview::Known::Failed
            } else {
                webview::Known::Pending
            }
        };
        let got: Vec<bool> = blocks
            .iter()
            .map(|b| empty_tail_of(b, LOOK, true, failed))
            .collect();
        assert_eq!(got, [true, true, false, true, true, true]);
        // 中身の空の式は「（空の数式）」を出すので、描けなくても高さ 0
        let empty = RichBlock {
            kind: BlockKind::Math,
            lines: 0..2,
            text: String::new(),
        };
        assert!(empty_tail_of(&empty, LOOK, true, |_| {
            webview::Known::Failed
        }));
        let html = RichBlock {
            kind: BlockKind::Html,
            lines: 0..2,
            text: "<div>x</div>".into(),
        };
        assert!(!empty_tail_of(&html, LOOK, false, |_| {
            webview::Known::Ready
        }));
    }

    /// ブロックの枠を作っても落ちない（hover を 2 回付けると debug 版で止まる）
    #[cfg(debug_assertions)]
    #[test]
    fn rich_block_frame_builds_in_debug() {
        let _ = rich_block_frame(gpui::EntityId::from(1u64), 3)
            .tooltip(crate::tooltip::tip("t"))
            .group("rich-block");
    }

    /// Yu Gothic UI の 14px（DirectWrite の値: ascent 2210・descent 514、1em = 2048）。行の高さは 1.8 倍を丸めた 25px
    const LINE_H: f32 = 25.;
    const ASCENT: f32 = 2210. / 2048. * 14.;
    const DESCENT: f32 = 514. / 2048. * 14.;

    /// 式のベースラインの、行の下端からの高さ（画像の下端 = 余白の上 + 式の深さ）
    fn math_baseline_from_bottom(descent: f32, depth: f32) -> f32 {
        math_margin_bottom(LINE_H, ASCENT, descent, depth) + depth
    }

    #[test]
    fn inline_math_baseline_meets_text_baseline() {
        // GPUI が描く文字のベースライン: 上から (25 - 15.107 - 3.514) / 2 + 15.107 = 18.297、下から 6.703
        let text_from_bottom = LINE_H - ((LINE_H - ASCENT - DESCENT) / 2. + ASCENT);
        for depth in [0., 2.5, 9.] {
            let got = math_baseline_from_bottom(DESCENT, depth);
            assert!((got - text_from_bottom).abs() < 1e-4, "深さ {depth}: {got}");
        }
        assert!((text_from_bottom - 6.703).abs() < 1e-3);
    }

    #[test]
    fn descent_sign_does_not_move_baseline() {
        // GPUI の TextSystem::descent は Windows で負を返す。正でも負でも同じ位置になる
        assert_eq!(
            math_baseline_from_bottom(-DESCENT, 2.),
            math_baseline_from_bottom(DESCENT, 2.)
        );
    }
}
