//! 本文の画像の表示と操作（Electron 版の images.js）。
//! - カーソルが行にあっても画像のまま見せる（矢印キー・クリックで行に入っただけで画像が消えて、
//!   見ていた位置が分からなくならないように）。記号を直すときは、右クリックの「記号を表示して編集」
//! - 右下のつまみをドラッグして幅を変える（離したときに本文の `|幅` を書き換える）
//! - ダブルクリックで拡大表示（lightbox.rs）
//! - 右クリックのメニュー（拡大して表示・幅を変える・画像をコピー・画像のあるフォルダを開く・記号を表示して編集）

use crate::i18n::{n_, tr};
use gpui::{DispatchPhase, MouseMoveEvent, MouseUpEvent};

use super::*;
use crate::image::ImageRef;

/// 幅の指定が無い画像の高さの上限（Electron 版の min(480px, 60vh) の 480px。倍率を掛ける前）
const AUTO_MAX_H: f32 = 480.;
/// つまみで狭められる幅の下限（px）
const MIN_W: f32 = 40.;
/// メニューの「幅を変える」の選択肢
const WIDTHS: [(&str, Option<u32>); 4] = [
    (n_("小（200px）"), Some(200)),
    (n_("中（400px）"), Some(400)),
    (n_("大（640px）"), Some(640)),
    (n_("元の大きさ"), None),
];

/// 画像の位置（行の番号, 行の中の画像の書き方の始まり）と、前の描画での行と画像の枠
pub(super) type ImageBounds = Rc<RefCell<HashMap<ImageKey, (Bounds<Pixels>, Bounds<Pixels>)>>>;

/// 画像の位置（行の番号, 行の中の画像の書き方の始まり）。1 行に画像が幾つあっても見分ける
pub(super) type ImageKey = (usize, usize);

/// 本文の画像 1 つ（行の番号と、行の中の画像の書き方の範囲）。画像だけの行も、文の途中の画像も
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ImageSpot {
    pub line: usize,
    pub range: Range<usize>,
}

#[derive(Default)]
pub(super) struct ImageUi {
    /// 右クリックのメニュー（出した位置, 画像）
    pub menu: Option<(Point<Pixels>, ImageSpot)>,
    /// 記号のまま見せる画像の行の先頭（カーソルがその行を離れたら、画像の表示に戻す）
    pub source: Option<usize>,
    /// つまみのドラッグ
    pub drag: Option<ImageDrag>,
    /// 前の描画での、画像の行と画像の枠（つまみのドラッグの始まりの幅を知るため）
    pub bounds: ImageBounds,
    /// 前の描画での本文の文字の幅（つまみで広げられる幅の上限）
    pub text_w: f32,
}

#[derive(Clone, Copy)]
pub(super) struct ImageDrag {
    /// ドラッグしている画像
    pub key: ImageKey,
    start_x: Pixels,
    start_w: f32,
    max_w: f32,
    /// いまの幅（画面の px。倍率を掛けた後）
    pub width: f32,
}

/// ドラッグ中の幅。始まりの幅に動いた分を足し、40px から本文の幅までに収める
fn drag_width(start_w: f32, dx: f32, max_w: f32) -> f32 {
    (start_w + dx).clamp(MIN_W, max_w.max(MIN_W)).round()
}

/// 画像を描く幅（px）。Electron 版の .cm-image-wrap と同じく、幅の指定（`|300`）が無ければ元の大きさを
/// 高さ 480px までに抑え、どちらも本文の幅（`avail`。0 なら抑えない）を超えない。
/// GPUI の画像は、幅だけを本文の幅に縮めると高さが元のまま残るので、幅を決めて高さを縦横比で決めさせる
fn fit_width(natural: (f32, f32), given: Option<f32>, avail: f32) -> f32 {
    let (nw, nh) = natural;
    let w = given.unwrap_or_else(|| {
        if nh > AUTO_MAX_H {
            nw * AUTO_MAX_H / nh
        } else {
            nw
        }
    });
    if avail > 0. { w.min(avail) } else { w }
}

thread_local! {
    /// 画像のファイルの縦横の大きさ（ファイルの頭だけを読む。読めない形式は None）
    static IMAGE_SIZES: RefCell<HashMap<PathBuf, Option<(f32, f32)>>> = RefCell::default();
}

/// 画像のファイルの縦横の大きさ（px）。大きさを読めないものは None。
/// SVG は図の大きさ（image_copy::natural_size）
fn natural_size(path: &Path) -> Option<(f32, f32)> {
    IMAGE_SIZES.with(|m| {
        *m.borrow_mut().entry(path.to_path_buf()).or_insert_with(|| {
            if super::scaled_images::is_svg(path) {
                return crate::image_copy::natural_size(path);
            }
            // EXIF の向きを当てた後の大きさ（縦の写真は縦長）
            crate::image_copy::raster_size(path)
        })
    })
}

/// 書き換わったファイルの大きさの覚えを忘れる（次に描くときに読み直す）
pub(super) fn forget_sizes(paths: &[PathBuf]) {
    IMAGE_SIZES.with(|m| {
        let mut m = m.borrow_mut();
        for p in paths {
            m.remove(p);
        }
    });
}

/// 画像の要素に幅を付ける。大きさを読めない画像は、前と同じく幅の指定か高さの上限だけで描く。
/// 大きさの分かる写真などは、描く大きさに縮めて読む（`scaled`。scaled_images.rs）
///   `unplaced` は、本文の幅がまだ決まっていない（開いた初めのコマ）こと。SVG はその間、幅を頼まない（図の大きさのまま
///   頼むと、同じ画像のほかの要素の幅と取り合い、解きたい幅が決まらなかった。scaled_images.rs の want）
fn sized_image(
    path: PathBuf,
    given: Option<f32>,
    avail: f32,
    unplaced: bool,
    scaled: gpui::Entity<super::scaled_images::ScaledImages>,
) -> gpui::Img {
    use gpui::StyledImage;
    // 書き換わったら解き直せるよう、描く画像を覚える（image_stamps.rs。閉じたタブの画像を忘れた後も、また描けば覚え直す）
    crate::image_stamps::remember(&path);
    let natural = natural_size(&path);
    // 読めない画像（名前は .png だが中身が壊れているなど）は、空の枠でなく「読めません」と補助の色で出す
    // （「画像が見つかりません」の行と同じ見た目。Electron 版はブラウザーの壊れた画像の印）
    let name = path
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let source: gpui::ImageSource = match natural {
        Some(n) if super::scaled_images::scalable(&path) => {
            // 描く幅（画面の画素）は、描くときの画面の倍率で決める（倍率の違う画面へ移すと、解き直す）
            let shown = fit_width(n, given, avail);
            let natural_w = n.0 as u32;
            gpui::ImageSource::Custom(std::sync::Arc::new(move |window, cx| {
                let width =
                    super::scaled_images::decode_width(shown * window.scale_factor(), natural_w);
                scaled.update(cx, |s, cx| s.load(&path, width, window, cx))
            }))
        }
        // SVG も、描く幅で画素にする（R87。scaled_images.rs）
        Some(n) if super::scaled_images::is_svg(&path) => {
            let shown = fit_width(n, given, avail);
            gpui::ImageSource::Custom(std::sync::Arc::new(move |window, cx| {
                if unplaced {
                    return scaled.read(cx).peek(&path);
                }
                let width =
                    super::scaled_images::svg_decode_width(shown * window.scale_factor(), n);
                scaled.update(cx, |s, cx| s.load(&path, width, window, cx))
            }))
        }
        _ => path.into(),
    };
    let img = gpui::img(source).max_w_full().with_fallback(move || {
        div()
            .text_color(theme::muted())
            .child(crate::i18n::tf!("画像を読めません: {name}", name = name))
            .into_any_element()
    });
    match (natural, given) {
        (Some(n), _) => {
            // 解き終えるまでも、図の縦横比の枠を取っておく（大きい図は画素にするのに数百 ms かかり、その間に高さ 0 の
            //   線になって、できた時に下の行が押し下がっていた）。解いた後は、img が画像の縦横比で決める
            let mut img = img.w(px(fit_width(n, given, avail)));
            if n.0 > 0. && n.1 > 0. {
                img.style().aspect_ratio = Some(n.0 / n.1);
            }
            img
        }
        (None, Some(w)) => img.w(px(w)),
        (None, None) => img.max_h(px(AUTO_MAX_H)),
    }
}

/// ドラッグした幅（画面の px）を、本文に書く幅にする。画像の幅は本文の倍率・文字の大きさに関係しない
/// （Electron 版の .cm-image-wrap は px の幅で、--zoom は文字の大きさだけに掛かる）
fn stored_width(display: f32) -> u32 {
    display.round().max(1.) as u32
}

/// つまみを離したときに本文に書く幅。`start` は押したときの幅、`end` は離したときの幅（画面の px）。
/// 幅が変わらなければ（押して離しただけ・ダブルクリック）書かない。Electron 版（images.js 208〜225 行）は、
/// 離せば動かさなくても今の幅を書き、幅の指定の無い画像に「|幅」が付いてメモが未保存になるので、そこは合わせない
fn released_width(start: f32, end: f32) -> Option<u32> {
    (stored_width(start) != stored_width(end)).then(|| stored_width(end))
}

/// 画像の行を描くのに要るもの
pub(super) struct ImageLine {
    pub ix: usize,
    /// 行の先頭と末尾（本文の位置）
    pub src: usize,
    pub end: usize,
    pub image: ImageRef,
    /// 画像のファイル（見つからなければ None）
    pub path: Option<PathBuf>,
    /// 書いたままの文字（見つからないときに出す）
    pub text: String,
    /// この行のカーソルの位置
    pub carets: Vec<usize>,
    /// つまみでドラッグしている幅（この行なら）
    pub drag_width: Option<f32>,
    pub bounds: ImageBounds,
    pub zoom: f32,
    /// 本文の文字の幅（画像を収める。0 なら抑えない）
    pub text_w: f32,
    /// 描く大きさに縮めて読む入れ物（scaled_images.rs）
    pub scaled: gpui::Entity<super::scaled_images::ScaledImages>,
    pub weak: WeakEntity<Editor>,
    pub focus: FocusHandle,
}

/// 画像の行を描く（クリックで行末にカーソル・右クリックでメニュー・右下のつまみで幅）
pub(super) fn render_image_line(l: ImageLine) -> gpui::AnyElement {
    let ImageLine {
        ix,
        src,
        end,
        image,
        path,
        text,
        carets,
        drag_width,
        bounds,
        zoom,
        text_w,
        scaled,
        weak,
        focus,
    } = l;
    // 拡大表示の下に出す画像の説明
    let alt = image.alt.clone();
    // 画像の鍵（行, 書き方の始まり）。行頭の空白の後ろから
    let key: ImageKey = (ix, text.len() - text.trim_start().len());
    let row_bounds = bounds.clone();
    let row = style::line_container(&LineKind::Text, zoom)
        .py_1()
        .flex()
        .relative()
        // 画像の横のクリックは、行末にカーソルを置く
        .on_mouse_down(MouseButton::Left, {
            let (weak, focus) = (weak.clone(), focus.clone());
            move |ev, window, cx| {
                window.focus(&focus);
                let _ = weak.update(cx, |this, cx| {
                    this.mouse_down(end, ev.modifiers.shift, 1, cx)
                });
            }
        })
        .on_mouse_down(MouseButton::Right, {
            let weak = weak.clone();
            move |ev, _, cx| {
                cx.stop_propagation();
                let _ = weak.update(cx, |this, cx| this.open_image_menu(ix, ev.position, cx));
            }
        })
        // 行の枠を覚える（つまみで広げられる幅の上限）
        .child(
            canvas(
                move |b, _, _| {
                    let mut map = row_bounds.borrow_mut();
                    let img = map.get(&key).map_or(b, |(_, i)| *i);
                    map.insert(key, (b, img));
                },
                |_, _, _, _| {},
            )
            .absolute()
            .size_full(),
        );
    let Some(path) = path else {
        return row
            .text_color(theme::muted())
            .child(crate::i18n::tf!(
                "画像が見つかりません: {name}",
                name = text.trim()
            ))
            .into_any_element();
    };
    // 幅の指定が無い画像は、本文の幅と決まった高さまでに抑える（大きいスクリーンショットが画面を埋めないように）
    let width = drag_width.or(image.width.map(|w| w as f32));
    let img = sized_image(path.clone(), width, text_w, text_w <= 0., scaled);
    // カーソルは画像の左（行頭）か右に、縦の線で出す
    let caret_left = carets.iter().any(|&c| c <= src);
    let caret_right = carets.iter().any(|&c| c > src);
    let caret_bar = |left: bool| {
        div()
            .absolute()
            .top_0()
            .bottom_0()
            .w(px(2.))
            .when(left, |d| d.left(px(-4.)))
            .when(!left, |d| d.right(px(-6.)))
            .bg(theme::accent())
    };
    let img_bounds = bounds.clone();
    let grip = image_grip(key, weak.clone());
    let wrap = div()
        .group("jade-image")
        .id(("image", src))
        // images.js 196 行の title
        .tooltip(crate::tooltip::tip(tr(
            "ダブルクリック: 拡大　右クリック: メニュー　右下をドラッグ: 幅を変える",
        )))
        .relative()
        .max_w_full()
        .cursor_default()
        .border_1()
        .border_color(theme::border())
        .rounded_sm()
        .child(img)
        .child(grip)
        .when(caret_left, |d| d.child(caret_bar(true)))
        .when(caret_right, |d| d.child(caret_bar(false)))
        .child(record_image_bounds(key, img_bounds))
        // 画像の上のクリックは、カーソルを動かさない（記号が現れて画像が消えないように。Electron 版と同じ）。
        // ダブルクリックで拡大表示
        .on_mouse_down(MouseButton::Left, move |ev, window, cx| {
            cx.stop_propagation();
            window.focus(&focus);
            if ev.click_count >= 2 {
                let p = path.clone();
                let _ = weak.update(cx, |this, cx| {
                    this.open_lightbox(p, alt.clone(), window, cx)
                });
            }
        });
    row.child(wrap).into_any_element()
}

/// 画像の右下の幅のつまみ（マウスを乗せると出る。style.css の .cm-image-resize）。画像だけの行と文の途中の画像で同じ
fn image_grip(key: ImageKey, weak: WeakEntity<Editor>) -> gpui::Div {
    div()
        .absolute()
        .right(px(-4.))
        .bottom_0()
        .size(px(14.))
        .border_r_3()
        .border_b_3()
        .border_color(theme::accent())
        .rounded_br_sm()
        .cursor_nwse_resize()
        .opacity(0.)
        .group_hover("jade-image", |s| s.opacity(1.))
        .on_mouse_down(MouseButton::Left, {
            let weak = weak.clone();
            move |ev, _, cx| {
                cx.stop_propagation();
                let _ = weak.update(cx, |this, cx| this.start_image_drag(key, ev.position.x, cx));
            }
        })
        // つまみの上で離したときも終える。ドラッグの間の受け口（render_image_drag）は次の描画で付くので、
        // 押してすぐ離す（ダブルクリックの 2 回目など）と離したのを取りこぼし、ドラッグが残ったままになる。
        // 残ると、次に本文のどこかで離したときに、その位置までの幅を書いてしまっていた（画面で確かめた）
        .on_mouse_up(MouseButton::Left, move |_, _, cx| {
            let _ = weak.update(cx, |this, cx| this.finish_image_drag(cx));
        })
}

/// 画像の枠を覚える（つまみのドラッグの始まりの幅）
fn record_image_bounds(key: ImageKey, bounds: ImageBounds) -> impl IntoElement {
    canvas(
        move |b, _, _| {
            let mut map = bounds.borrow_mut();
            let row = map.get(&key).map_or(b, |(r, _)| *r);
            map.insert(key, (row, b));
        },
        |_, _, _, _| {},
    )
    .absolute()
    .size_full()
}

/// 文の途中の画像の、つまみに要るもの（表のセルの画像には無い）
pub(super) struct InlineGrip {
    pub spot: ImageSpot,
    /// つまみでドラッグしている幅（この画像なら）
    pub drag_width: Option<f32>,
    pub bounds: ImageBounds,
    /// 本文の文字の幅（画像を収める。0 なら抑えない）
    pub text_w: f32,
}

/// 文の途中の画像を描く（ダブルクリックで拡大表示、右クリックで画像のメニュー、右下のつまみで幅。クリックは行に任せる）
pub(super) fn render_inline_image(
    path: Option<PathBuf>,
    image: &ImageRef,
    grip: Option<InlineGrip>,
    scaled: gpui::Entity<super::scaled_images::ScaledImages>,
    weak: WeakEntity<Editor>,
    focus: FocusHandle,
) -> gpui::AnyElement {
    // 拡大表示の下に出す画像の説明
    let alt = image.alt.clone();
    let spot = grip.as_ref().map(|g| g.spot.clone());
    // 右クリック: Electron 版と同じ画像のメニュー（画像だけの行と同じ）
    let menu = {
        let weak = weak.clone();
        let focus = focus.clone();
        move |ev: &gpui::MouseDownEvent, window: &mut Window, cx: &mut App| {
            let Some(spot) = spot.clone() else {
                return;
            };
            cx.stop_propagation();
            window.focus(&focus);
            let _ = weak.update(cx, |this, cx| this.open_spot_menu(spot, ev.position, cx));
        }
    };
    let Some(path) = path else {
        return div()
            .text_color(theme::muted())
            .child(tr("（画像が見つかりません）"))
            .on_mouse_down(MouseButton::Right, menu)
            .into_any_element();
    };
    // ドラッグしている間は、その幅で描く（離すと本文の「|幅」を書き換える）
    let width = grip
        .as_ref()
        .and_then(|g| g.drag_width)
        .or(image.width.map(|w| w as f32));
    let avail = grip.as_ref().map_or(0., |g| g.text_w);
    let img = sized_image(path.clone(), width, avail, false, scaled);
    div()
        .group("jade-image")
        .relative()
        .max_w_full()
        .mx_1()
        .border_1()
        .border_color(theme::border())
        .rounded_sm()
        .child(img)
        .when_some(grip, |d, g| {
            let key = (g.spot.line, g.spot.range.start);
            d.child(image_grip(key, weak.clone()))
                .child(record_image_bounds(key, g.bounds))
        })
        .on_mouse_down(MouseButton::Left, move |ev, window, cx| {
            if ev.click_count < 2 {
                return;
            }
            cx.stop_propagation();
            window.focus(&focus);
            let p = path.clone();
            let _ = weak.update(cx, |this, cx| {
                this.open_lightbox(p, alt.clone(), window, cx)
            });
        })
        .on_mouse_down(MouseButton::Right, menu)
        .into_any_element()
}

/// 行の中で、書き方が `start` から始まる画像の範囲（画像だけの行の画像か、文の途中の画像）。
/// つまみのドラッグを離したとき、どの画像の幅を書き換えるかを決めるのに使う
fn image_range_at(line: &DocLine, start: usize) -> Option<Range<usize>> {
    if let Some(r) = crate::image::image_line_range(&line.text) {
        return (r.start == start).then_some(r);
    }
    inline_image_spans(line)
        .into_iter()
        .map(|(r, _)| r)
        .find(|r| r.start == start)
}

/// 行の中の、画像として描く文の途中の画像（行の中の範囲と画像）。表・コードの行と、インラインコードの中は除く。
/// 描くとき（render.rs）と、画像を 1 文字として扱うとき（input.rs）で同じものを使う
pub(super) fn inline_image_spans(line: &DocLine) -> Vec<(Range<usize>, ImageRef)> {
    if line.table.is_some() || matches!(line.kind, LineKind::Code | LineKind::Fence) {
        return Vec::new();
    }
    crate::image::inline_images(&line.text)
        .into_iter()
        // インラインコードの中の画像の書き方は、文字のまま
        .filter(|(r, _)| {
            !line.inline.iter().any(|(c, k)| {
                *k == crate::inline::Inline::Code && c.start < r.end && r.start < c.end
            })
        })
        .collect()
}

/// 文の途中の画像で分けた行で、本文の位置 `col` のカーソルを描く塊の番号。
/// `src_starts` は塊ごとの本文の始まり（最初は 0、次からは画像の終わり）。画像の始まりは前の塊の終わり、
/// 画像の終わりは次の塊の始まりに描く（画像の前と後ろのカーソルを見分けるため）
pub(super) fn piece_of(src_starts: &[usize], col: usize) -> usize {
    src_starts.iter().rposition(|&s| s <= col).unwrap_or(0)
}

impl Editor {
    /// 描く前に、記号のまま見せる画像の行を確かめる（カーソルがその行を離れたら、画像の表示に戻す）。
    /// 戻り値: 記号のまま見せる行の番号
    pub(super) fn image_source_line(&mut self) -> Option<usize> {
        let p = self.image_ui.source?.min(self.buffer.len());
        let line = self.buffer.line_of(p);
        if self.readonly || self.buffer.line_of(self.selection.head) != line {
            self.image_ui.source = None;
            return None;
        }
        Some(line)
    }

    fn open_image_menu(&mut self, line: usize, pos: Point<Pixels>, cx: &mut Context<Self>) {
        if let Some(spot) = self.line_spot(line) {
            self.open_spot_menu(spot, pos, cx);
        }
    }

    /// 画像の右クリックのメニューを出す（文の途中の画像も、Electron 版と同じメニュー）
    pub(super) fn open_spot_menu(
        &mut self,
        spot: ImageSpot,
        pos: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        self.table_menu = None;
        self.image_ui.menu = Some((pos, spot));
        cx.notify();
    }

    /// 鍵（行, 書き方の始まり）の画像。画像だけの行の画像か、文の途中の画像
    fn spot_at(&self, (line, start): ImageKey) -> Option<ImageSpot> {
        let range = image_range_at(self.lines.get(line)?, start)?;
        Some(ImageSpot { line, range })
    }

    /// 画像だけの行の画像
    fn line_spot(&self, line: usize) -> Option<ImageSpot> {
        if line >= self.buffer.line_count() {
            return None;
        }
        let range =
            crate::image::image_line_range(&self.buffer.text()[self.buffer.line_range(line)])?;
        Some(ImageSpot { line, range })
    }

    /// 画像の書き方（本文の始まりの位置, 書き方）。書き換わって画像でなくなっていれば None
    fn spot_markup(&self, spot: &ImageSpot) -> Option<(usize, &str)> {
        if spot.line >= self.buffer.line_count() {
            return None;
        }
        let r = self.buffer.line_range(spot.line);
        if spot.range.end > r.len() {
            return None;
        }
        let start = r.start + spot.range.start;
        let markup = self.buffer.text().get(start..r.start + spot.range.end)?;
        crate::image::image_line(markup).map(|_| (start, markup))
    }

    fn start_image_drag(&mut self, key: ImageKey, x: Pixels, cx: &mut Context<Self>) {
        if self.readonly || self.locked {
            return;
        }
        let Some((row, img)) = self.image_ui.bounds.borrow().get(&key).copied() else {
            return;
        };
        let start_w = f32::from(img.size.width);
        self.image_ui.drag = Some(ImageDrag {
            key,
            start_x: x,
            start_w,
            // 広げられるのは本文の幅まで（Electron 版の contentDOM の幅。画像の位置によらない）。
            // 本文の幅がまだ分からなければ、画像の行の幅まで
            max_w: if self.image_ui.text_w > 0. {
                self.image_ui.text_w
            } else {
                f32::from(row.size.width)
            },
            width: start_w,
        });
        cx.notify();
    }

    /// つまみのドラッグの間、ウィンドウのどこでマウスを動かし・離しても受ける
    pub(super) fn render_image_drag(&self, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        self.image_ui.drag?;
        let weak = cx.weak_entity();
        Some(
            canvas(
                |_, _, _| (),
                move |_, _, window, _| {
                    let w = weak.clone();
                    window.on_mouse_event(move |ev: &MouseMoveEvent, phase, _, cx| {
                        if phase != DispatchPhase::Bubble {
                            return;
                        }
                        let _ = w.update(cx, |this, cx| {
                            // ボタンを押していない動きが来たら、離したことが届かなかった（ほかの窓が前に出て、マウスの
                            // つかみが外れた）ので、ここで離したことにする。運んでいる途中のまま残すと、次に本文のどこかで
                            // 離したときに、その位置までの幅を書いてしまう
                            if ev.pressed_button != Some(MouseButton::Left) {
                                this.finish_image_drag(cx);
                                return;
                            }
                            if let Some(d) = &mut this.image_ui.drag {
                                let dx = f32::from(ev.position.x - d.start_x);
                                d.width = drag_width(d.start_w, dx, d.max_w);
                                cx.notify();
                            }
                        });
                    });
                    let w = weak.clone();
                    window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                        if phase != DispatchPhase::Bubble {
                            return;
                        }
                        let _ = w.update(cx, |this, cx| this.finish_image_drag(cx));
                    });
                },
            )
            .absolute()
            .size_0()
            .into_any_element(),
        )
    }

    fn finish_image_drag(&mut self, cx: &mut Context<Self>) {
        let Some(d) = self.image_ui.drag.take() else {
            return;
        };
        // 幅が変わったときだけ書く（None を渡すと「元の大きさ」に書き換えてしまうので、渡さない）
        if let (Some(spot), Some(w)) = (self.spot_at(d.key), released_width(d.start_w, d.width)) {
            self.set_image_width(&spot, Some(w), cx);
        }
        cx.notify();
    }

    /// 画像の幅を書き換える（`None` で元の大きさ）
    fn set_image_width(&mut self, spot: &ImageSpot, width: Option<u32>, cx: &mut Context<Self>) {
        if self.readonly || self.locked {
            return;
        }
        let Some((start, markup)) = self.spot_markup(spot) else {
            return;
        };
        let len = markup.len();
        let Some(new) = crate::image::with_width(markup, width) else {
            return;
        };
        if new != markup {
            self.edit(start..start + len, &new, EditKind::Other, cx);
        }
    }

    /// 画像（書き換わって画像でなくなっていれば None）
    fn image_of(&self, spot: &ImageSpot) -> Option<ImageRef> {
        crate::image::image_line(self.spot_markup(spot)?.1)
    }

    /// 画像をクリップボードへコピーする（PNG にするのに時間がかかるので、裏で行う）
    pub(super) fn copy_image(
        &mut self,
        path: PathBuf,
        crop: Option<crate::image_copy::Crop>,
        cx: &mut Context<Self>,
    ) {
        cx.spawn(async move |this, cx| {
            let r = cx
                .background_executor()
                .spawn(async move { crate::image_copy::copy_file(&path, crop) })
                .await;
            let msg = match (r, crop) {
                (Ok(()), None) => tr("画像をコピーしました").to_owned(),
                (Ok(()), Some(_)) => tr("見えている範囲をコピーしました").to_owned(),
                // Electron 版の imagecopy.js 50 行と同じく、理由は記録にだけ残して文には出さない
                (Err(e), _) => {
                    crate::errlog::record("error", &format!("画像のコピー: {e}"));
                    tr("画像をコピーできませんでした").to_owned()
                }
            };
            let _ = this.update(cx, |_, cx| cx.emit(EditorEvent::Notice(msg)));
        })
        .detach();
    }

    /// 画像のファイル（見つからなければ None）
    fn image_file_of(&self, spot: &ImageSpot) -> Option<PathBuf> {
        self.image_of(spot).and_then(|r| self.image_resolver()(&r))
    }

    /// 画像のファイルのあるフォルダを、エクスプローラーで開く（ファイルを選んだ状態で）
    fn reveal_image(&mut self, spot: &ImageSpot, cx: &mut Context<Self>) {
        let Some(path) = self.image_file_of(spot) else {
            cx.emit(EditorEvent::Notice(tr("画像が見つかりません").into()));
            return;
        };
        if let Err(e) = crate::reveal::show_in_folder(&path) {
            cx.emit(EditorEvent::Notice(crate::i18n::tf!(
                "フォルダを開けませんでした: {e}",
                e = e
            )));
        }
    }

    /// 画像のある行を、記号のまま見せて編集する（カーソルを画像の先頭へ）
    fn show_image_source(&mut self, spot: &ImageSpot, window: &mut Window, cx: &mut Context<Self>) {
        let Some((start, _)) = self.spot_markup(spot) else {
            return;
        };
        self.image_ui.source = Some(self.buffer.line_range(spot.line).start);
        self.move_to(start, false, cx);
        window.focus(&self.focus_handle);
    }

    pub(super) fn render_image_menu(&self, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        let (pos, spot) = self.image_ui.menu.clone()?;
        let spot = Rc::new(spot);
        let current = self.image_of(&spot)?.width;
        let editable = !self.readonly && !self.locked;
        let item = |id: usize, label: String| {
            div()
                .id(("image-menu", id))
                .px_3()
                .py_1()
                .rounded_sm()
                .cursor_pointer()
                .hover(|s| s.bg(theme::hover_bg()))
                .child(label)
        };
        let close = |this: &mut Self| this.image_ui.menu = None;
        let mut menu = div()
            .min_w(px(220.))
            .occlude()
            .p_1()
            .rounded_md()
            .border_1()
            .border_color(theme::border())
            .bg(theme::bg())
            .shadow_md()
            .text_size(px(13.))
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.image_ui.menu = None;
                cx.notify();
            }));
        let s = spot.clone();
        menu = menu.child(item(8, tr("拡大して表示").into()).on_click(cx.listener(
            move |this, _, window, cx| {
                close(this);
                match this.image_file_of(&s) {
                    Some(path) => {
                        let alt = this.image_of(&s).map(|r| r.alt).unwrap_or_default();
                        this.open_lightbox(path, alt, window, cx)
                    }
                    None => cx.emit(EditorEvent::Notice(tr("画像が見つかりません").into())),
                }
            },
        )));
        if editable {
            for (i, (label, width)) in WIDTHS.iter().enumerate() {
                let mark = if current == *width { "✓ " } else { "　 " };
                let width = *width;
                let s = spot.clone();
                menu = menu.child(
                    item(
                        i,
                        crate::i18n::tf!("{mark}幅: {label}", mark = mark, label = tr(label)),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        close(this);
                        this.set_image_width(&s, width, cx);
                        window.focus(&this.focus_handle);
                    })),
                );
            }
            menu = menu.child(div().my_1().h(px(1.)).bg(theme::border()));
        }
        let s = spot.clone();
        menu = menu.child(item(9, tr("画像をコピー").into()).on_click(cx.listener(
            move |this, _, _, cx| {
                close(this);
                match this.image_file_of(&s) {
                    Some(path) => this.copy_image(path, None, cx),
                    None => cx.emit(EditorEvent::Notice(
                        tr("画像が見つからないため、コピーできませんでした").into(),
                    )),
                }
                cx.notify();
            },
        )));
        let s = spot.clone();
        menu = menu.child(
            item(10, tr("画像のあるフォルダを開く").into()).on_click(cx.listener(
                move |this, _, _, cx| {
                    close(this);
                    this.reveal_image(&s, cx);
                    cx.notify();
                },
            )),
        );
        if editable {
            let s = spot.clone();
            menu = menu.child(
                item(11, tr("記号を表示して編集").into()).on_click(cx.listener(
                    move |this, _, window, cx| {
                        close(this);
                        this.show_image_source(&s, window, cx);
                    },
                )),
            );
        }
        Some(deferred(anchored().position(pos).child(menu)).into_any_element())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// ファイルの画像（gpui::img）は、編集欄（editor/）の中でだけ描く。編集欄の画像の入れ物（render.rs の Render）の外で
    /// 描くと、gpui の既定の読み込みに入り、アプリが終わるまで捨てられない（レビュー 3 の重要 4）。
    /// アプリの印（icons.rs）は、埋め込みの小さい画像 1 つなので除く
    #[test]
    fn ファイルの画像は編集欄の中でだけ描く() {
        let src = std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/src"));
        let editor = src.join("editor");
        let pat = ["img", "("].concat();
        let mut found = Vec::new();
        let mut dirs = vec![src.clone()];
        while let Some(dir) = dirs.pop() {
            for entry in std::fs::read_dir(&dir).expect("src を読める") {
                let path = entry.expect("項目を読める").path();
                if path.is_dir() {
                    dirs.push(path);
                } else if path.extension().is_some_and(|e| e == "rs")
                    && !path.starts_with(&editor)
                    && path.file_name().is_some_and(|n| n != "icons.rs")
                {
                    let text = std::fs::read_to_string(&path).expect("読める");
                    for (i, line) in text.lines().enumerate() {
                        let code = line.split("//").next().unwrap_or("");
                        let hit = code.match_indices(&pat).any(|(at, _)| {
                            !code[..at]
                                .chars()
                                .next_back()
                                .is_some_and(|c| c.is_alphanumeric() || c == '_')
                        });
                        if hit {
                            found.push(format!("{}:{}", path.display(), i + 1));
                        }
                    }
                }
            }
        }
        assert!(
            found.is_empty(),
            "編集欄の外で画像を描いている（画像の入れ物に入れる）: {found:#?}"
        );
    }

    // Electron 版は、文の途中の画像もカーソルのある行で画像のまま描く。画像の前と後ろのカーソルを見分ける
    #[test]
    fn caret_piece_around_inline_images() {
        // 塊の本文の始まり: 0、1 つ目の画像の終わり（21）、2 つ目の画像の終わり（45）
        let starts = [0, 21, 45];
        assert_eq!(piece_of(&starts, 0), 0);
        // 画像の前は前の塊の終わり、画像の後ろは次の塊の始まり
        assert_eq!(piece_of(&starts, 2), 0);
        assert_eq!(piece_of(&starts, 21), 1);
        assert_eq!(piece_of(&starts, 26), 1);
        assert_eq!(piece_of(&starts, 45), 2);
    }

    // Electron 版は文の途中の画像にも幅のつまみがある。1 行に 2 つあっても、ドラッグした方だけを書き換える
    #[test]
    fn grip_drag_finds_the_dragged_image() {
        let line = &crate::doc::layout("文 ![a](images/a.png) 間 ![b](images/b.png)")[0];
        // 2 つ目の画像は 27 バイト目から
        assert_eq!(image_range_at(line, 27), Some(27..45));
        assert_eq!(image_range_at(line, 4), Some(4..22));
        assert_eq!(image_range_at(line, 5), None);
        // 画像だけの行は、行頭の空白の後ろから
        let only = &crate::doc::layout("  ![a](images/a.png)")[0];
        assert_eq!(image_range_at(only, 2), Some(2..20));
    }

    // Electron 版の .cm-image-wrap: 幅の指定が無ければ元の大きさで高さ 480px まで、どちらも本文の幅まで
    #[test]
    fn image_width_fits_like_electron() {
        // 横に長い画像（3000×200）は本文の幅まで縮める（高さは縦横比で決まる）
        assert_eq!(fit_width((3000., 200.), None, 700.), 700.);
        // 縦に長い画像（200×3000）は高さ 480px まで縮める
        assert_eq!(fit_width((200., 3000.), None, 700.), 32.);
        // 小さい画像は元の大きさ
        assert_eq!(fit_width((160., 100.), None, 700.), 160.);
        // 幅の指定は、そのまま（本文の幅を超えれば本文の幅まで）
        assert_eq!(fit_width((400., 240.), Some(150.), 700.), 150.);
        assert_eq!(fit_width((400., 240.), Some(900.), 700.), 700.);
        // 本文の幅がまだ分からなければ抑えない
        assert_eq!(fit_width((3000., 200.), None, 0.), 3000.);
    }

    #[test]
    fn inline_images_in_code_and_tables_stay_text() {
        let spans = |src: &str| -> Vec<Range<usize>> {
            let lines = crate::doc::layout(src);
            inline_image_spans(&lines[0])
                .into_iter()
                .map(|(r, _)| r)
                .collect()
        };
        assert_eq!(spans("文 ![a](images/a.png) 後"), vec![4..22]);
        assert!(spans("`![a](images/a.png)`").is_empty());
        assert!(spans("| ![a](images/a.png) |\n| --- |").is_empty());
    }

    #[test]
    fn drag_width_is_clamped() {
        assert_eq!(drag_width(300., 50.4, 800.), 350.);
        assert_eq!(drag_width(300., -400., 800.), MIN_W);
        assert_eq!(drag_width(300., 900., 800.), 800.);
        // 本文が狭くても、下限より小さくはしない
        assert_eq!(drag_width(30., 0., 10.), MIN_W);
    }

    #[test]
    // Electron 版は、本文を拡大しても画像の幅（|300）は px のまま。ドラッグした幅をそのまま書く
    fn press_without_drag_keeps_the_text() {
        // 押して離しただけ・ダブルクリック（幅が変わらない）では、本文を書き換えない（メモが未保存にならない）
        assert_eq!(released_width(300., 300.), None);
        assert_eq!(released_width(300.2, 300.4), None);
        // 動かして幅が変わったら書く
        assert_eq!(released_width(300., 350.), Some(350));
    }

    #[test]
    fn stored_width_is_the_dragged_width() {
        assert_eq!(stored_width(300.4), 300);
        assert_eq!(stored_width(0.2), 1);
    }
}
