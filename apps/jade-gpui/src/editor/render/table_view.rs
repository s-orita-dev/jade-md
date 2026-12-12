//! 表示中の表の行（セルの並び）の描画と、セルの中のクリック（Electron 版の renderer/table.js の TableWidget）

use crate::i18n::tr;
use std::collections::HashMap;

use gpui::EntityId;

use super::*;

/// 右上の「Markdown で編集」の分だけ、表の右に空ける幅（style.css の --table-md-space）
const MD_SPACE: f32 = 128.;
/// 横に長い表の、下の横スクロールバーの高さ（style.css の .cm-table-hbar）
const HBAR_H: f32 = 14.;
/// 広い表（`wide`）で「Markdown で編集」を置くために、表の上に足す余白（style.css の .cm-table-view.wide）
const WIDE_TOP: f32 = 28.;

/// 編集欄ごとの、表の表示の状態（表の行は 1 行ずつ別に描くので、行をまたぐ状態をここに置く）
#[derive(Default)]
struct EditorTables {
    /// 表を置ける幅（px。前に描いたときに測ったもの。0 はまだ測っていない）
    avail: f32,
    /// 表（見出しの行の番号）ごとの横のスクロールの位置（px）
    scroll: HashMap<usize, f32>,
    /// マウスが乗っている表（見出しの行の番号。「Markdown で編集」を出す）
    hover: Option<usize>,
    /// 横スクロールバーのつまみをドラッグしている表と、押したときのマウスの x・スクロールの位置
    drag: Option<(usize, f32, f32)>,
}

thread_local! {
    static TABLES: RefCell<HashMap<EntityId, EditorTables>> = RefCell::new(HashMap::new());
}

fn with_tables<R>(id: EntityId, f: impl FnOnce(&mut EditorTables) -> R) -> R {
    TABLES.with(|t| f(t.borrow_mut().entry(id).or_default()))
}

/// 表の横のスクロールの位置を変える（変わったら描き直す）
fn set_scroll(id: EntityId, table: usize, x: f32, max: f32, window: &mut Window) {
    let x = x.clamp(0., max.max(0.));
    let changed = with_tables(id, |s| s.scroll.insert(table, x) != Some(x));
    if changed {
        window.refresh();
    }
}

/// カーソルのない表の行を、セルの並びで描く（カーソルを置くと、書いたままの文字に戻る）。
/// セルをクリックすると、そのセルに入力欄を出して編集する（Ctrl+クリックは、記号の表示に戻してそのセルから編集）。
/// セルの中の `[[メモ]]`・リンク・`#タグ`・脚注の番号は、クリックで開く・移る。右クリックで表の操作のメニュー。
/// 列の幅は Electron 版の HTML の表と同じ考え方で決め、収まらない列は折り返す。それでも欄に収まらない表は
/// 横に動かして見る（Shift+ホイール・横のホイール・下の横スクロールバー）
/// 表のセルの字の大きさ（px）。窓枠・ブロックは本文の .95em（style.css 782 行）
fn cell_em(zoom: f32) -> f32 {
    let font = if crate::shape::standard() { 0.95 } else { 1. };
    14. * font * zoom
}

/// 列ごとの、一番広い札の幅（px。札の左右の余白 TAG_GAP を含む）を、1 回の描画の中で表ごとに 1 回だけ測って覚える入れ物。
/// 札は折り返さないので、この幅が列の最小の幅になる（Electron 版の style.css 316 行 .cm-tag の white-space: nowrap）。
/// 前は字数から見積もった（全角 1em）ので、実際の札より広く見て、表が欄からはみ出した（R192 のレビュー）。
/// 同じ表の行は TableRow::tags の同じ Rc を持つので、その指す先を鍵にする。行ごとに測ると、スクロールの間、見えている行 ×
/// 札の数だけ、字の並べ直しの引き当てと文字の確保が毎フレーム走った（overlay-table-4 のレビュー。速さはユーザーの 1 番目の優先）
#[derive(Default)]
pub(super) struct TagWidths {
    /// 本文の字体（設定の docFont・docFontLatin。1 回の描画で 1 回だけ組む）
    font: Option<gpui::Font>,
    /// 表（TableRow::tags の指す先）ごとの、列ごとの札の幅
    by_table: std::collections::HashMap<usize, Rc<Vec<f32>>>,
    /// 表でない行・札の無い表に返す、空の幅（行ごとに作らない）
    empty: Rc<Vec<f32>>,
}

impl TagWidths {
    pub(super) fn of(
        &mut self,
        t: Option<&crate::table::TableRow>,
        zoom: f32,
        window: &Window,
    ) -> Rc<Vec<f32>> {
        let Some(t) = t.filter(|t| !t.tags.iter().all(Vec::is_empty)) else {
            return self.empty.clone();
        };
        let key = Rc::as_ptr(&t.tags) as usize;
        if let Some(w) = self.by_table.get(&key) {
            return w.clone();
        }
        let font = self
            .font
            .get_or_insert_with(|| {
                let pref = |k: &str| crate::prefs::str_of(k).unwrap_or_default();
                let fonts = crate::pref_items::font_stack(&pref("docFont"), &pref("docFontLatin"));
                let mut font = gpui::font(fonts[0]);
                font.fallbacks = Some(gpui::FontFallbacks::from_fonts(
                    fonts[1..].iter().map(|f| f.to_string()).collect(),
                ));
                font
            })
            .clone();
        let size = px(cell_em(zoom));
        let widths: Vec<f32> = t
            .tags
            .iter()
            .map(|tags| {
                tags.iter()
                    .map(|tag| {
                        let text = format!("{TAG_GAP}{tag}{TAG_GAP}");
                        let run = gpui::TextRun {
                            len: text.len(),
                            font: font.clone(),
                            color: gpui::black(),
                            background_color: None,
                            underline: None,
                            strikethrough: None,
                        };
                        f32::from(
                            window
                                .text_system()
                                .shape_line(text.into(), size, &[run], None)
                                .width,
                        )
                    })
                    .fold(0., f32::max)
            })
            .collect();
        let widths = Rc::new(widths);
        self.by_table.insert(key, widths.clone());
        widths
    }
}

pub(super) fn render_table_row(
    ix: usize,
    line: &DocLine,
    t: &crate::table::TableRow,
    mut ctx: LineCtx,
) -> gpui::AnyElement {
    let src = line.src;
    // セルのクリック: 押した所がリンクなどなら開き、それ以外は入力欄を出す
    // （Ctrl・Shift を押していれば、記号の表示に戻してカーソルを置く）
    let on_cell = |c: usize, offset: usize, hit: Option<Rc<CellHit>>, raw: Rc<str>| {
        let (weak, focus) = (ctx.weak.clone(), ctx.focus.clone());
        move |ev: &gpui::MouseDownEvent, window: &mut Window, cx: &mut App| {
            cx.stop_propagation();
            if ev.modifiers.control || ev.modifiers.shift {
                window.focus(&focus);
                let _ = weak.update(cx, |this, cx| {
                    this.mouse_down(offset, ev.modifiers.shift, 1, cx)
                });
                return;
            }
            let target = hit.as_ref().and_then(|h| h.target_at(ev.position));
            let _ = weak.update(cx, |this, cx| {
                if let Some(target) = target {
                    // 別のセルを編集していれば、確定してから開く
                    this.finish_cell_edit(true, cell_edit::After::Done, window, cx);
                    match target {
                        CellTarget::Span(kind) => cx.emit(EditorEvent::OpenSpan(kind)),
                        CellTarget::Footnote(label) => {
                            window.focus(&focus);
                            this.jump_to_footnote(&label, cx);
                        }
                    }
                    return;
                }
                // 閲覧専用などで編集できないときは、押した文字の位置にカーソルを置く。表の見た目のまま、
                // ドラッグでセルの文字を選べる（閲覧専用では記号の表示に戻さない。table.js 341 行・reveal.js 39 行）
                // 押した字の所（セルの文字の中の位置）にカーソルを置いて開く。位置を取れないセルは末尾
                let caret = hit.as_ref().map(|h| h.col_at(ev.position));
                this.start_cell_edit(ix, c, caret, window, cx);
                if this.cell_edit.is_none() {
                    window.focus(&focus);
                    let at = hit
                        .as_ref()
                        .map_or(offset, |h| offset + raw_col(&raw, h.col_at(ev.position)));
                    this.mouse_down(at, false, ev.click_count, cx);
                    this.cell_select_from = Some(this.selection.anchor);
                }
            });
        }
    };
    let on_menu = |offset: usize| {
        let weak = ctx.weak.clone();
        move |ev: &gpui::MouseDownEvent, _: &mut Window, cx: &mut App| {
            cx.stop_propagation();
            let _ = weak.update(cx, |this, cx| this.open_table_menu(offset, ev.position, cx));
        }
    };
    let on_click = |offset: usize| {
        let (weak, focus) = (ctx.weak.clone(), ctx.focus.clone());
        move |ev: &gpui::MouseDownEvent, window: &mut Window, cx: &mut App| {
            window.focus(&focus);
            let _ = weak.update(cx, |this, cx| {
                this.mouse_down(offset, ev.modifiers.shift, 1, cx)
            });
        }
    };
    let (pos, last) = ctx.table_pos.unwrap_or((0, false));
    let table = ix - pos;
    let id = ctx.weak.entity_id();
    // 窓枠・ブロックは shapes.css の表（窓枠: 外枠と見出しの下の線だけ。ブロック: 線を引かず、見出しと 1 行おきを塗る）。
    // 帳面はこれまでどおりの格子
    let frame = crate::shape::standard() && !crate::shape::is_block();
    let block = crate::shape::is_block();
    let grid_line = if frame {
        crate::shape::fr_rest()
    } else {
        theme::border()
    };
    // 文字の幅（半角 1 文字）から、列の幅を決める。窓枠・ブロックは .95em の文字に左右 12px の余白（style.css 782〜783 行）
    let standard = crate::shape::standard();
    let font = if standard { 0.95 } else { 1. };
    let em = cell_em(ctx.zoom);
    let pad_x = if standard { 12. } else { 8. };
    let (natural, min) = crate::table::col_bounds(&t.cols, em, pad_x, ctx.table_tag_px.as_slice());
    let space = if ctx.editable { MD_SPACE } else { 0. };
    let (avail, scroll, hovered) = with_tables(id, |s| {
        (
            s.avail,
            s.scroll.get(&table).copied().unwrap_or(0.),
            s.hover == Some(table),
        )
    });
    // 左右の枠の線（2px）の分を除いて列に配る。まだ測っていなければ、折り返さない幅
    let cols = if avail > 0. {
        crate::table::fit_columns(&natural, &min, avail - 2., space)
    } else {
        crate::table::ColumnLayout {
            widths: natural,
            wide: false,
        }
    };
    let table_w = cols.total() + 2.;
    let max_scroll = if avail > 0. { table_w - avail } else { 0. };
    let x = scroll.clamp(0., max_scroll.max(0.));
    // 表の上 4px・下 8px の余白（style.css 748 行 .cm-table-view）。広い表は、上に「Markdown で編集」の分を足す
    let top_pad = if standard { 4. } else { 0. } + if cols.wide { WIDE_TOP } else { 0. };
    let rec = ctx.table_rows.clone();
    let row = style::line_container(&LineKind::Text, ctx.zoom)
        // 本文の行の上下 1px の余白は付けない（上下の行の枠の線が途切れ、区切りの行の線が消えるため）
        .py_0()
        // 描いた行の枠（上下の余白を含む）を覚える（table_block が、表の上半分か下半分かを読む）
        .relative()
        .child(
            canvas(
                move |b, _, _| _ = rec.borrow_mut().insert(ix, b),
                |_, _, _, _| {},
            )
            .absolute()
            .size_full(),
        )
        .id(("jade-table-row", ix))
        .when(pos == 0, |d| d.pt(px(top_pad)))
        .when(standard && last, |d| d.pb(px(8.)))
        // マウスが乗っている表に「Markdown で編集」を出す（行ごとに描くので、どの行に乗っても同じ表とみなす）
        .on_mouse_move(move |_, window, _| {
            if with_tables(id, |s| s.hover.replace(table) != Some(table)) {
                window.refresh();
            }
        })
        .on_hover(move |inside, window, _| {
            if !*inside && with_tables(id, |s| s.hover.take_if(|h| *h == table).is_some()) {
                window.refresh();
            }
        })
        // 横のホイール・Shift+ホイールで、横に長い表を動かす（縦のホイールは本文のスクロールに任せる）
        .on_scroll_wheel(move |ev, window, cx| {
            let d = ev.delta.pixel_delta(px(20.));
            let dx = if ev.modifiers.shift && d.x == px(0.) {
                d.y
            } else {
                d.x
            };
            if dx == px(0.) || max_scroll <= 0. {
                return;
            }
            cx.stop_propagation();
            set_scroll(id, table, x - f32::from(dx), max_scroll, window);
        });
    // 表を置ける幅を測る（次に描くときに、列の幅を決めるのに使う）
    let measure = canvas(
        move |bounds, window, _| {
            let w = f32::from(bounds.size.width);
            let changed = with_tables(id, |s| {
                let changed = (s.avail - w).abs() > 0.5;
                if changed {
                    s.avail = w;
                }
                changed
            });
            if changed {
                // 描いている最中の refresh は効かないので、描き終えてから描き直す
                window.on_next_frame(|window, _| window.refresh());
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full();
    // 「Markdown で編集」（表の見出しの行に置く。閲覧専用では出さない）
    let md_button = (pos == 0 && ctx.editable).then(|| {
        let (weak, focus) = (ctx.weak.clone(), ctx.focus.clone());
        div()
            .id(("jade-table-md", table))
            .absolute()
            .map(|d| {
                if cols.wide {
                    // 広い表: 表の上の右端（style.css の .cm-table-view.wide .cm-table-md）
                    d.right_0().top(px(2. - top_pad))
                } else {
                    // 表の右上の角のすぐ外
                    d.left(px(table_w + 8.)).top_0()
                }
            })
            .whitespace_nowrap()
            .px(px(8.))
            .py(px(1.))
            .text_size(style::fs_xs())
            .font_weight(gpui::FontWeight::NORMAL)
            .text_color(theme::muted())
            .bg(theme::bg())
            .border_1()
            .border_color(theme::border())
            .rounded(crate::shape::radius())
            .cursor_pointer()
            .when(!hovered, |d| d.opacity(0.))
            .hover(|s| s.text_color(theme::text()).border_color(theme::accent()))
            .tooltip(crate::tooltip::tip(
                tr("表全体を Markdown の記号で編集（Ctrl+クリックでも、そのセルの位置から編集できます）"),
            ))
            .child(tr("Markdown で編集"))
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                cx.stop_propagation();
                window.focus(&focus);
                let _ = weak.update(cx, |this, cx| {
                    // 編集中のセルは先に確定する。確定で表を書き直しても、行の番号は変わらない
                    this.finish_cell_edit(true, cell_edit::After::Done, window, cx);
                    let Some(head) = this.lines.get(table) else {
                        return;
                    };
                    let first = crate::table::split_cells(&head.text)
                        .first()
                        .map_or(0, |r| r.start);
                    this.mouse_down(head.src + first, false, 1, cx);
                });
            })
    });
    let bar = HBar {
        id,
        table,
        total: table_w,
        avail,
        x,
    };
    let wrap = |grid: gpui::Div| {
        // 行の高さいっぱいに表の枠を引く（上下の行の枠の線を途切れさせない）
        div()
            .relative()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .child(measure)
            .child(
                div()
                    .flex_1()
                    .flex()
                    .overflow_hidden()
                    // flex-margin-lint: 包む欄は行の決まった幅（flex_1）で組むので、中身の幅を計る道を通らない
                    .child(grid.flex_none().ml(px(-x))),
            )
            .children(md_button)
            .when(last && max_scroll > 0., |d| d.child(scroll_bar(bar)))
            // セルの後ろに置く（バーの上のクリックを、下のセルより先に受けるため）
            .when(max_scroll > 0., |d| d.child(floating_bar(bar, last)))
    };
    if t.separator {
        // 区切りの行は、窓枠だけ見出しの下の線（表の幅）にする。ブロックは線を引かず、帳面は見出しのセルの
        // 下の罫がその線になる（ここで引くと、Electron 版に無い 2 本目の線になる）
        // 編集できる本文では、区切りの行（見出しの下の線）も表の一部: 押しても選ばず（Electron 版の表の罫線の上と同じ）、
        // 押したまま通れば表の頭か尻に置く（R167 のレビュー）。閲覧専用では、押すとこれまでどおり行の頭にカーソルを置き、
        // 押したまま通るときは編集できるときと同じく表の頭か尻（Electron 版の top:line。前は表の前の行の尻で止まった）。
        // ただし、閲覧専用でセルの上で押して始めた選択（セルの文字を選んでいる）は、区切りの行では動かさない
        let editable = ctx.editable;
        let row = if editable {
            row.on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        } else {
            row.on_mouse_down(MouseButton::Left, on_click(src))
        };
        let weak = ctx.weak.clone();
        let row = row.on_mouse_move(move |ev, _, cx| {
            if ev.pressed_button != Some(MouseButton::Left) {
                return;
            }
            let _ = weak.update(cx, |this, cx| {
                if !editable && this.selecting_cells() {
                    return;
                }
                let (from, to, lower) = table_block(this, table, ix, ev.position.y);
                this.mouse_drag(if lower { to } else { from }, cx)
            });
        });
        return row
            .h(px(if frame { 1. } else { 0. }))
            .flex()
            .child(wrap(
                div().when(frame, |d| d.h(px(1.)).w(px(table_w)).bg(grid_line)),
            ))
            .into_any_element();
    }
    let cells = crate::table::split_cells(&line.text);
    // 行の文字の中の式を、セルごとに分ける（セルをまたぐものは描かない）
    let mut maths = std::mem::take(&mut ctx.maths);
    let r = px(FRAME_BOX_RADIUS);
    let mut grid = div()
        .flex()
        .border_color(grid_line)
        .map(|d| {
            if frame {
                d.border_l_1()
                    .border_r_1()
                    .when(t.header, |d| d.border_t_1().rounded_t(r))
                    .when(last, |d| d.border_b_1().rounded_b(r))
            } else if block {
                // 本文の行は 1 行おきに薄く塗る（見出しの後の 2 つ目・4 つ目…。shapes.css 637 行）
                let odd = pos >= 2 && (pos - 2) % 2 == 1;
                d.when(t.header, |d| d.bg(crate::shape::blk()))
                    .when(odd, |d| d.bg(theme::tint(theme::text(), 4.)))
            } else {
                d.border_l_1()
            }
        })
        // 表全体を選んでいる間は、表の全体を選択の色にする（style.css 551〜556 行の .cm-table-view.cm-sel。
        // セルの文字には選択の色を付けない: line_highlights に選択を渡していない）
        .when(ctx.table_selected, |d| d.bg(theme::selection()));

    // 窓枠の角の 4 つのセルは、線の内側の角丸（角丸 − 線 1px）。角のセルに色が付いたとき（乗せる・検索の一致・編集）、
    //   四角い角が角丸の線にかぶらないように（shapes.css 286〜293 行。編集中のセルの線も、この角丸に沿う）
    let ncols = cols.widths.len();
    let inner_r = px(FRAME_BOX_RADIUS - 1.);
    for (c, (w, info)) in cols.widths.iter().zip(&t.cols).enumerate() {
        let (first_col, last_col) = (c == 0, c + 1 == ncols);
        let (raw, start) = match cells.get(c) {
            Some(r) => (&line.text[r.clone()], r.start),
            None => ("", line.text.len()),
        };
        let cell_maths: Vec<(Range<usize>, rich_view::MathPic)> = maths
            .extract_if(.., |(m, _)| start <= m.start && m.end <= start + raw.len())
            .map(|(m, pic)| (m.start - start..m.end - start, pic))
            .collect();
        let text = raw.replace("\\|", "|");
        // 文書内検索の一致があるセル。表の中は文字に色を付けず、セルを塗る（Electron 版の .cm-find-cell）
        let mark = cell_find(
            &ctx.found,
            ctx.found_current.as_ref(),
            src + start..src + start + raw.len(),
        );
        let align = t.aligns.get(c).copied().unwrap_or_default();
        let cell = div()
            // E2E が押すセルを見分ける（行の id の子なので、`#jade-table-row-{行}/jade-table-cell-{列}`）
            .id(("jade-table-cell", c))
            .flex_none()
            .w(px(*w))
            .when(frame && t.header && first_col, |d| d.rounded_tl(inner_r))
            .when(frame && t.header && last_col, |d| d.rounded_tr(inner_r))
            .when(frame && last && first_col, |d| d.rounded_bl(inner_r))
            .when(frame && last && last_col, |d| d.rounded_br(inner_r))
            .pl(px(pad_x))
            .pr(px(crate::table::pad_right(info, pad_x)))
            .map(|d| {
                if standard {
                    d.py(px(4.))
                        .text_size(px(em))
                        .line_height(gpui::relative(1.6))
                        .when(t.header, |d| d.font_weight(style::weight_title()))
                } else {
                    d.border_r_1()
                        .border_b_1()
                        .border_color(grid_line)
                        .when(t.header, |d| {
                            d.border_t_1()
                                .font_weight(gpui::FontWeight::BOLD)
                                .bg(theme::code_bg())
                                .when(ctx.table_selected, |d| d.bg(theme::selection()))
                        })
                }
            })
            // 見出しは折り返さない（style.css の .cm-table-view th）
            .when(t.header, |d| d.whitespace_nowrap())
            .map(|d| match mark {
                CellFind::None => d,
                CellFind::Hit => d.bg(theme::found()).text_color(theme::mark_text()),
                CellFind::Current => d
                    .bg(theme::found_current())
                    .text_color(theme::found_current_text()),
            })
            .on_mouse_down(MouseButton::Right, on_menu(src + start));
        let cell = match &ctx.editing {
            // 編集しているセルは入力欄（Tab・Esc などは CellEdit の割り当て）
            // 地は入力欄の地（style.css 767〜770 行の .cm-cell-input の background: var(--input-bg, var(--bg))）。
            //   入力欄そのものは枠も地も持たない（cell_edit.rs の set_bare）
            //   枠の線は、中身の上に重ねて描く（セルの線で中身を狭めない）。狭めると、入力欄の折り返しの幅が表示のときより
            //   4px 狭くなり、編集に入っただけで字の位置と行の数が変わった（2026-12-03。cases/cell-wrap.test.mjs）
            Some((col, input)) if *col == c => cell
                .key_context("CellEdit")
                .relative()
                .bg(theme::input_bg())
                // 帳面のセル自身の格子の線（右・下、見出しは上も）も枠の色にする。線は中身の後に描くので（gpui の Style::paint）、
                //   重ねた枠の上に黒い線が乗る
                .when(!standard, |d| d.border_color(theme::accent()))
                .child(input.clone())
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        // 帳面のセルは、右・下（見出しは上も）に自分の格子の線（1px）を持つ。重ねた枠は線の内側の箱に置かれるので、
                        //   線の上まで 1px 広げ、線と合わせて 2px にする（main の .border_2() は線を置き換えた。前は黒い線が緑の枠の外に
                        //   残って二重に見えた。2026-12-03。cases/cell-wrap.test.mjs）
                        .when(!standard, |d| {
                            d.right(px(-1.))
                                .bottom(px(-1.))
                                .when(t.header, |d| d.top(px(-1.)))
                        })
                        .border_2()
                        .border_color(theme::accent())
                        .when(frame && t.header && first_col, |d| d.rounded_tl(inner_r))
                        .when(frame && t.header && last_col, |d| d.rounded_tr(inner_r))
                        .when(frame && last && first_col, |d| d.rounded_bl(inner_r))
                        .when(frame && last && last_col, |d| d.rounded_br(inner_r)),
                ),

            _ => {
                let secret = t.secret.get(c).copied().unwrap_or(false);
                // データの行の 2 列目より後ろの、空でないセルには、コピーボタンを付ける（マウスを乗せると出す。Electron 版と同じ）
                let copyable = !t.header && c > 0 && !text.is_empty();
                let value = crate::secrets::plain_value(&text).to_owned();
                // 秘密の値は伏せる（クリックすると、伏せたまま編集できる。リンクなどとしては読まない）
                let (content, hit) = if secret {
                    (secret_cell(align, &value).into_any_element(), None)
                } else {
                    cell_text(raw, src + start, cell_maths, font, align, &ctx)
                };
                let raw_rc: Rc<str> = raw.into();
                // 閲覧専用では、ボタンを押したまま動かすと、セルの文字を選ぶ（Electron 版は表の文字をそのまま選べる）
                let drag = (!ctx.editable).then(|| {
                    let (weak, hit, raw) = (ctx.weak.clone(), hit.clone(), raw_rc.clone());
                    let cell_start = src + start;
                    move |ev: &gpui::MouseMoveEvent, _: &mut Window, cx: &mut App| {
                        if ev.pressed_button != Some(MouseButton::Left) {
                            return;
                        }
                        let at = hit.as_ref().map_or(cell_start, |h| {
                            cell_start + raw_col(&raw, h.col_at(ev.position))
                        });
                        // セル・罫線の上で押して始めたドラッグ（selecting_cells）だけ、セルの文字に当てる。表の外から始めた
                        //   ドラッグは、行の受け口（表の上半分なら頭、下半分なら尻）に任せる（Electron 版は、表の外で押すと
                        //   CodeMirror が選ぶ。R167 のレビュー）。選択の位置では分けない（端の「|」の無い表では、セルの頭・尻が
                        //   行の頭・尻・表の頭・尻と重なる。R167 の追いレビュー）
                        let in_cells = weak
                            .update(cx, |this, cx| {
                                let inside = this.selecting_cells();
                                if inside {
                                    this.mouse_drag(at, cx);
                                }
                                inside
                            })
                            .unwrap_or(false);
                        // 行の受け口（セルの外の余白の分）には渡さない
                        if in_cells {
                            cx.stop_propagation();
                        }
                    }
                });
                cell.relative()
                    .group("jade-cell")
                    .on_mouse_down(MouseButton::Left, on_cell(c, src + start, hit, raw_rc))
                    .when_some(drag, |d, f| d.on_mouse_move(f))
                    .child(content)
                    // E2E のときだけ、セルの枠を覚える（tools/e2e がセルを押す。editor/e2e.rs）
                    .children(super::super::e2e::e2e_cell_probe(ix, c))
                    .when(copyable, |d| {
                        let weak = ctx.weak.clone();
                        let vars = crate::vars::has_vars(&value);
                        let done = ctx.cell_copy_done == Some(c);
                        // 長い文の列は右に場所を取らないので、字の上に重ねる
                        let long = info.long;
                        // セルの右の端、縦の真ん中に、コードブロックと同じコピーのアイコン（字は出さない）。乗せると出す
                        //   （style.css 795・796 行の .cm-cellcopy: right 6px・縦の真ん中・padding 3px 5px。
                        //   場所は table::pad_right の 64px が取ってあるので、字に重ならない）。
                        //   長い文の列は右上（上から 4px）に、浮く物の地・線・影を付けて出す（style.css 802 行の td.cm-col-long .cm-cellcopy）
                        d.child(
                            div()
                                .absolute()
                                .top_0()
                                .right(px(6.))
                                .flex()
                                .map(|d| {
                                    if long {
                                        d.pt(px(4.))
                                    } else {
                                        d.bottom_0().items_center()
                                    }
                                })
                                .child(
                                    div()
                                        .id(gpui::ElementId::Name(
                                            format!("cell-copy-{ix}-{c}").into(),
                                        ))
                                        .flex()
                                        .items_center()
                                        .px(px(5.))
                                        .py(px(3.))
                                        // 角は形の --radius（窓枠 4px・ブロックと帳面 0）
                                        .rounded(crate::shape::radius())
                                        .when(long, |d| {
                                            d.bg(theme::panel())
                                                .border_1()
                                                .border_color(theme::border())
                                                .float_shadow()
                                        })
                                        .cursor_pointer()
                                        .text_color(theme::muted())
                                        // 押した直後（done）は、乗せても強調色の ✓ のまま（コードブロックと同じ）
                                        .when(!done, |d| d.hover(|s| s.text_color(theme::text())))
                                        .when(!done, |d| {
                                            d.opacity(0.)
                                                .group_hover("jade-cell", |s| s.opacity(1.))
                                        })
                                        .map(|d| super::copy_icon(d, vars, done))
                                        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                                            // セルの編集にはしない
                                            cx.stop_propagation();
                                            let v = value.clone();
                                            let _ = weak.update(cx, |this, cx| {
                                                this.copy_cell(ix, c, v, window, cx)
                                            });
                                        }),
                                ),
                        )
                    })
            }
        };
        grid = grid.child(cell);
    }
    // 描いた形の表の上を押す・押したまま通るとき（R167。ユーザーの指摘・レビュー）。
    // Electron 版の CodeMirror は、表を 1 つの部品（block の置き換え）として描き、部品の上の点を、部品の上半分なら頭
    // （block.from＝表の最初の行の頭）、下半分なら尻（block.to＝表の最後の行の尻）と読む（@codemirror/view の posAtCoords）。
    // 突き合わせの道具（tools/cm-parity/table-points.mjs。--locked・--dbl も）で、Electron 版に同じ点の操作を流して確かめた:
    //   ・押したまま表の行の上を通る（余白・セル・罫線のどこでも）: 上半分なら表の頭、下半分なら表の尻
    //   ・右の空きで押す: 同じく上半分なら頭、下半分なら尻。左の余白で押す: 上下に関わらず表の前の行の尻
    //   ・左の余白のダブルクリック: 表の前の改行を選ぶ
    //   ・セルの上で押す: セルの編集に入る（on_cell が止める）。罫線の上（セルの間）で押す: 何もしない（その後に引いても選ばない）
    //   ・閲覧専用（閲覧専用のタブ・ヘルプ）でも、表の外の点は同じ決まり。ただし、セル・罫線の上で押すと、ブラウザが表の
    //     見た目のままセルの文字を選ぶ（table.js 341 行）ので、そこから始めたドラッグは、行の頭か終わりのセルの端に当てる
    //     （行を左端から右端まで引くと、その行のセルの文字を全部選べる）
    let grid_bounds: Rc<std::cell::Cell<Option<Bounds<Pixels>>>> = Rc::default();
    let gb = grid_bounds.clone();
    grid = grid.relative().child(
        canvas(move |b, _, _| gb.set(Some(b)), |_, _, _, _| {})
            .absolute()
            .size_full(),
    );
    let editable = ctx.editable;
    let row_start = src + cells.first().map_or(0, |r| r.start);
    let row_end = src + cells.last().map_or(line.text.len(), |r| r.end);
    let gb = grid_bounds.clone();
    // 閲覧専用で、セル・罫線の上から始めたドラッグの先（行の頭か終わりのセルの端）
    let cell_edge = move |x: Pixels| match gb.get() {
        Some(b) if x < b.left() => row_start,
        _ => row_end,
    };
    let cell_edge2 = cell_edge.clone();
    let (weak, focus) = (ctx.weak.clone(), ctx.focus.clone());
    let weak2 = weak.clone();
    row.on_mouse_down(MouseButton::Left, move |ev, window, cx| {
        // 本文の右の余白を押したときの受け口（親の要素）に、表の中の位置で上書きさせない
        cx.stop_propagation();
        let x = ev.position.x;
        let side = match grid_bounds.get() {
            Some(b) if x < b.left() => Some(true),
            Some(b) if x > b.right() => Some(false),
            // 罫線の上（セルの間）
            Some(_) => None,
            None => Some(false),
        };
        if side.is_none() && editable {
            return;
        }
        window.focus(&focus);
        let _ = weak.update(cx, |this, cx| {
            let (from, to, lower) = table_block(this, table, ix, ev.position.y);
            let at = match side {
                None => cell_edge(x),
                Some(true) => from.saturating_sub(1),
                Some(false) if lower => to,
                Some(false) => from,
            };
            if side == Some(true) && ev.click_count == 2 && from > 0 {
                // 左の余白のダブルクリック: 表の前の改行を選ぶ（Electron 版で測った値）
                this.mouse_down(at, false, 1, cx);
                return this.mouse_drag(from, cx);
            }
            this.mouse_down(at, ev.modifiers.shift, ev.click_count, cx);
            // 閲覧専用で罫線の上（セルの間）を押したら、セルの文字を選び始める（セルの上で押したのと同じ）
            if side.is_none() {
                this.cell_select_from = Some(this.selection.anchor);
            }
        });
    })
    .on_mouse_move(move |ev, _, cx| {
        if ev.pressed_button != Some(MouseButton::Left) {
            return;
        }
        let _ = weak2.update(cx, |this, cx| {
            let (from, to, lower) = table_block(this, table, ix, ev.position.y);
            let at = if !editable && this.selecting_cells() {
                cell_edge2(ev.position.x)
            } else if lower {
                to
            } else {
                from
            };
            this.mouse_drag(at, cx)
        });
    })
    .flex()
    .child(wrap(grid))
    .into_any_element()
}

/// 表（`first` 行目から始まる）の頭と尻（本文の位置）と、画面の高さ `y` が表の上下の真ん中より下か（R167）。
/// Electron 版の posAtCoords は、block の置き換えの部品の上の点を、上半分なら block.from、下半分なら block.to と読む
fn table_block(this: &Editor, first: usize, ix: usize, y: Pixels) -> (usize, usize, bool) {
    let mut last = first;
    while this.lines.get(last + 1).is_some_and(|l| l.table.is_some()) {
        last += 1;
    }
    let from = this.buffer.line_range(first).start;
    let to = this.buffer.line_range(last).end;
    // 描いた行の枠で見る（list_state.bounds_for_item は、一覧の上の余白の分ずれ、見出しだけの表では見出しの真ん中が下半分になった。
    //   R167 の追いレビュー）。Electron 版の部品の枠と同じく、表の上 4px・下 8px の余白を含む
    let rows = this.table_rows.borrow();
    let lower = match (rows.get(&first), rows.get(&last)) {
        (Some(a), Some(b)) => y >= (a.top() + b.bottom()) / 2.,
        // 表の頭か尻の行を描いていなければ、押した行が表の後ろ半分か
        _ => (ix - first) * 2 > last - first,
    };
    (from, to, lower)
}

/// 横に長い表の、横スクロールバーが動かすもの
#[derive(Clone, Copy)]
struct HBar {
    id: EntityId,
    table: usize,
    /// 表の幅と、表を置ける幅（px）
    total: f32,
    avail: f32,
    /// いまの横のスクロールの位置
    x: f32,
}

/// 横に長い表の下の、横スクロールバー（Electron 版の table.js の addScrollBar）。表の最後の行の下に置く
fn scroll_bar(bar: HBar) -> gpui::AnyElement {
    canvas(
        move |bounds, window, _| window.insert_hitbox(bounds, gpui::HitboxBehavior::Normal),
        move |bounds, hitbox, window, _| paint_bar(bar, bounds, hitbox, window),
    )
    .w_full()
    .h(px(HBAR_H))
    .into_any_element()
}

/// 表の行の、編集欄の下端に付いてくる横スクロールバー（style.css の .cm-table-hbar の position: sticky）。
/// 表の最後の行の下のバーが編集欄の下端より下にあるとき、編集欄の下端にかかる行が、そこにバーを描く。
/// 縦に長い表でも、表の最後まで行かずに横に動かせる
fn floating_bar(bar: HBar, last: bool) -> gpui::AnyElement {
    canvas(
        move |bounds, window, _| {
            let view_bottom = f32::from(window.content_mask().bounds.bottom());
            let top = float_bar_top(
                f32::from(bounds.top()),
                f32::from(bounds.bottom()),
                view_bottom,
                last,
            )?;
            let track = Bounds::new(
                point(bounds.left(), px(top)),
                size(bounds.size.width, px(HBAR_H)),
            );
            // 下の行の文字やセルのクリックに渡さない
            Some((
                track,
                window.insert_hitbox(track, gpui::HitboxBehavior::BlockMouse),
            ))
        },
        move |_, found, window, _| {
            if let Some((track, hitbox)) = found {
                paint_bar(bar, track, hitbox, window);
            }
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
    .into_any_element()
}

/// 編集欄の下端に付いてくるバーを、この行（上端 `top`・下端 `bottom`）が描くなら、その上端の位置。
/// バーの上端は編集欄の下端から HBAR_H 上。表の最後の行は、行の下のバー（本来の位置）より上にあるときだけ描く
fn float_bar_top(top: f32, bottom: f32, view_bottom: f32, last: bool) -> Option<f32> {
    let y = view_bottom - HBAR_H;
    let limit = if last { bottom - HBAR_H } else { bottom };
    (top <= y && y < limit).then_some(y)
}

/// 横スクロールバーを `track` に描き、つまみのドラッグ・つまみの外のクリックを受ける。
/// つまみはマウスが乗っている間とドラッグの間だけ見せる（style.css の scrollbar-color と同じ）。
/// つまみの外を押すと、その向きに 1 画面分動かす
fn paint_bar(bar: HBar, track: Bounds<Pixels>, hitbox: gpui::Hitbox, window: &mut Window) {
    let HBar {
        id,
        table,
        total,
        avail,
        x,
    } = bar;
    let max = total - avail;
    let track_w = f32::from(track.size.width);
    // つまみは最小 24px。溝がそれより狭いとき（狭い窓）は、溝の幅にする。下の限りが上の限りを超えると、
    // clamp が panic する（R113）
    let thumb_w = (track_w * avail / total).clamp(24f32.min(track_w), track_w);
    let thumb_x = x / max * (track_w - thumb_w);
    let thumb = Bounds::new(
        point(track.left() + px(thumb_x), track.top() + px(4.)),
        size(px(thumb_w), px(HBAR_H - 8.)),
    );
    window.paint_quad(gpui::fill(track, theme::bg()));
    let dragging = with_tables(id, |s| s.drag.is_some_and(|d| d.0 == table));
    let hovered = hitbox.is_hovered(window);
    if hovered || dragging {
        window.paint_quad(gpui::fill(thumb, theme::tint(theme::text(), 30.)).corner_radii(px(3.)));
    }
    let hover_box = hitbox.clone();
    window.on_mouse_event(move |e: &gpui::MouseDownEvent, phase, window, cx| {
        if !phase.bubble() || e.button != MouseButton::Left || !hitbox.is_hovered(window) {
            return;
        }
        cx.stop_propagation();
        if thumb.contains(&e.position) {
            with_tables(id, |s| s.drag = Some((table, f32::from(e.position.x), x)));
            window.refresh();
        } else {
            let dir = if e.position.x < thumb.left() { -1. } else { 1. };
            set_scroll(id, table, x + dir * avail * 0.9, max, window);
        }
    });
    window.on_mouse_event(move |e: &gpui::MouseMoveEvent, _, window, _| {
        // マウスが乗った・外れたら、つまみを出す・消すために描き直す
        if hover_box.is_hovered(window) != hovered {
            window.refresh();
        }
        let Some((_, from, start)) = with_tables(id, |s| s.drag.filter(|d| d.0 == table)) else {
            return;
        };
        if e.pressed_button != Some(MouseButton::Left) {
            with_tables(id, |s| s.drag = None);
            window.refresh();
            return;
        }
        let per_px = max / (track_w - thumb_w).max(1.);
        set_scroll(
            id,
            table,
            start + (f32::from(e.position.x) - from) * per_px,
            max,
            window,
        );
    });
    window.on_mouse_event(move |_: &gpui::MouseUpEvent, _, window, _| {
        if with_tables(id, |s| s.drag.take_if(|d| d.0 == table).is_some()) {
            window.refresh();
        }
    });
}

/// セルにかかる文書内検索の一致
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CellFind {
    None,
    /// 一致がある（--mark-bg）
    Hit,
    /// いま選んでいる一致がある（--mark-cur-bg）
    Current,
}

/// 本文の範囲 `cell` のセルにかかる一致。`current` はいま選んでいる一致
fn cell_find(
    found: &[Range<usize>],
    current: Option<&Range<usize>>,
    cell: Range<usize>,
) -> CellFind {
    let overlaps = |r: &Range<usize>| r.start < cell.end && cell.start < r.end;
    if current.is_some_and(overlaps) {
        CellFind::Current
    } else if found.iter().any(overlaps) {
        CellFind::Hit
    } else {
        CellFind::None
    }
}

/// セルの中で、クリックで開く・移るもの
#[derive(Debug, Clone, PartialEq, Eq)]
enum CellTarget {
    /// `[[メモ]]`・リンク・`#タグ`
    Span(SpanKind),
    /// 脚注の番号（`[^名前]` の名前）
    Footnote(String),
}

/// セルの文字の、押した所を読むためのもの
struct CellHit {
    /// セルの文字を 1 行として読んだもの（位置はセルの文字の中）
    line: DocLine,
    conceal: Option<Rc<preview::Concealed>>,
    /// 画像・式で分けた文字の塊ごとの配置と、表示の位置の始まり
    segs: Vec<(TextLayout, usize)>,
}

impl CellHit {
    /// 画面の位置にいちばん近い、セルの文字（`\|` を `|` にしたもの）の中の位置。文字の外なら、近い方の端
    fn col_at(&self, pos: Point<Pixels>) -> usize {
        // 画像・式で分けた塊は、左端が押した所より左にある最後の塊で見る
        let Some((l, start)) = self
            .segs
            .iter()
            .rev()
            .find(|(l, _)| l.bounds().left() <= pos.x)
            .or(self.segs.first())
        else {
            return 0;
        };
        let ix = start
            + l.closest_index_for_position(pos)
                .unwrap_or_else(|nearest| nearest);
        self.conceal.as_ref().map_or(ix, |c| c.to_src(ix))
    }

    /// 画面の位置にあるもの（文字の上でなければ None）
    fn target_at(&self, pos: Point<Pixels>) -> Option<CellTarget> {
        let ix = self
            .segs
            .iter()
            .find_map(|(l, start)| l.index_for_position(pos).ok().map(|i| start + i))?;
        let col = self.conceal.as_ref().map_or(ix, |c| c.to_src(ix));
        target_in(&self.line, col)
    }
}

/// セルの文字の `col` の位置にある、クリックで開く・移るもの
fn target_in(line: &DocLine, col: usize) -> Option<CellTarget> {
    // 脚注は、名前の前の [^ と後ろの ] の上も同じ脚注とみなす（本文の footnote_at と同じ）
    let footnote = line.inline.iter().find_map(|(r, k)| match k {
        crate::inline::Inline::Footnote(label)
            if r.start.saturating_sub(2) <= col && col <= r.end + 1 =>
        {
            Some(CellTarget::Footnote(label.clone()))
        }
        _ => None,
    });
    footnote.or_else(|| {
        line.spans
            .iter()
            .find(|s| s.range.start <= col && col < s.range.end)
            .map(|s| CellTarget::Span(s.kind.clone()))
    })
}

/// セルの文字（`\|` を `|` にしたもの）を 1 行として読む。Electron 版のセル（table.js の inlineHtml）と同じく、
/// 行の書き方（`# 見出し`・`- 項目`・`> 引用`）は読まず、文字のまま見せる（中の太字などの書式は付ける）
fn cell_line(text: &str) -> Option<DocLine> {
    let mut line = doc::layout_with(text, false).into_iter().next()?;
    match line.kind {
        // ``` で始まるセルなどは、書式を付けずにそのまま
        LineKind::Code | LineKind::Fence => None,
        _ => {
            line.kind = LineKind::Text;
            Some(line)
        }
    }
}

/// セルの中に挟む画像・式
enum CellPic {
    Image(crate::image::ImageRef),
    Math(rich_view::MathPic),
}

/// 伏せ字のセル（style.css 803 行 .cm-cell-secret）: 値の 1 文字を「•」1 つにして、インラインコードと同じ地（--code-inline-veil）・角丸 --radius・
/// 左右 4px の札にして、列の寄せ方に合わせて置く。押すと伏せたまま編集できるので、指の形のカーソル
fn secret_cell(align: crate::table::ColAlign, value: &str) -> gpui::Div {
    let row = div().flex();
    let row = match align {
        crate::table::ColAlign::Center => row.justify_center(),
        crate::table::ColAlign::Right => row.justify_end(),
        _ => row,
    };
    row.child(
        div()
            .px(px(4.))
            .rounded(crate::shape::radius())
            .bg(theme::code_veil())
            .text_color(theme::muted())
            .cursor_pointer()
            .child(crate::secrets::mask(value)),
    )
}

/// セルの文字（`\|` を `|` にしたもの）の中の位置を、書いたままの文字（`raw`）の中の位置にする
fn raw_col(raw: &str, text_col: usize) -> usize {
    let (mut i, mut seen) = (0, 0);
    while i < raw.len() && seen < text_col {
        if raw[i..].starts_with("\\|") {
            i += 2;
            seen += 1;
        } else {
            let n = raw[i..].chars().next().map_or(1, char::len_utf8);
            i += n;
            seen += n;
        }
    }
    i
}

/// セルの文字の記号（太字の `**`・リンクの括弧など）と、画像・式（`pics`）を隠した表示の文字。押した所の位置は、
/// この表示の位置から `to_src` でセルの文字の中の位置に戻す（CellHit::col_at）
fn cell_conceal(line: &DocLine, pics: &[Range<usize>]) -> Option<preview::Concealed> {
    let mut hidden = preview::hidden_ranges(line);
    // タグの札の左右の余白の分、タグの前後に空白を足す（本文の行と同じ）
    for s in line
        .spans
        .iter()
        .filter(|s| matches!(s.kind, SpanKind::Tag(_)))
    {
        hidden.push((s.range.start..s.range.start, TAG_GAP));
        hidden.push((s.range.end..s.range.end, TAG_GAP));
    }
    hidden.extend(pics.iter().map(|r| (r.clone(), "")));
    preview::conceal(&line.text, &hidden).filter(|c| !c.text.is_empty() || !pics.is_empty())
}

/// 表示中の表のセルの中身。本文と同じ書式（太字・コード・リンク・`[[メモ]]`・`#タグ`・脚注の番号）で、
/// 記号を隠して描く（Electron 版と同じ。記号を常に表示する設定なら、記号を薄く見せる）。
/// 画像と描けた式（`raw` の中の位置の `maths`）は、文字の間に描く。`font` は本文に対するセルの文字の大きさ
fn cell_text(
    raw: &str,
    doc_start: usize,
    maths: Vec<(Range<usize>, rich_view::MathPic)>,
    font: f32,
    align: crate::table::ColAlign,
    ctx: &LineCtx,
) -> (gpui::AnyElement, Option<Rc<CellHit>>) {
    // 列の寄せ方（区切りの行の :---: など。Electron 版と同じ）
    let aligned = |d: gpui::Div| match align {
        crate::table::ColAlign::Center => d.text_center().justify_center(),
        crate::table::ColAlign::Right => d.text_right().justify_end(),
        _ => d,
    };
    let text = raw.replace("\\|", "|");
    let Some(line) = cell_line(&text) else {
        return (aligned(div().w_full()).child(text).into_any_element(), None);
    };
    // `raw` の中の位置 → `text` の中の位置（前にある `\|` の `\` の分だけ詰める）
    let unescaped = |p: usize| p - raw[..p].matches("\\|").count();
    // セルの中は、記号を常に見せる設定でも記号を隠して描く（Electron 版は表示の表のまま。table.js の inlineHtml）
    let mut pics: Vec<(Range<usize>, CellPic)> = crate::image::inline_images(&line.text)
        .into_iter()
        // インラインコードの中の画像の書き方は、文字のまま
        .filter(|(r, _)| {
            !line.inline.iter().any(|(c, k)| {
                *k == crate::inline::Inline::Code && c.start < r.end && r.start < c.end
            })
        })
        .map(|(r, i)| (r, CellPic::Image(i)))
        .collect();
    let image_ranges: Vec<Range<usize>> = pics.iter().map(|(r, _)| r.clone()).collect();
    for (r, m) in maths {
        let r = unescaped(r.start)..unescaped(r.end);
        if !image_ranges
            .iter()
            .any(|i| i.start < r.end && r.start < i.end)
        {
            pics.push((r, CellPic::Math(m)));
        }
    }
    pics.sort_by_key(|(r, _)| r.start);
    // 選んでいる所（閲覧専用で、表の見た目のままドラッグで選んだ文字）を塗る。本文の位置 → セルの文字の中の位置。
    // 表全体を選んでいるときは、表の全体を選択の色にするので、セルの文字には重ねない（render_table_row の table_selected）
    let selected: Vec<Range<usize>> = ctx
        .selections
        .iter()
        .filter(|_| !ctx.table_selected)
        .filter_map(|s| {
            let a = s.start.max(doc_start);
            let b = s.end.min(doc_start + raw.len());
            (a < b).then(|| unescaped(a - doc_start)..unescaped(b - doc_start))
        })
        .collect();
    let mut highlights = style::cell_highlights(&line, &*ctx.link_exists, &selected);
    let pic_ranges: Vec<Range<usize>> = pics.iter().map(|(r, _)| r.clone()).collect();
    let conceal = cell_conceal(&line, &pic_ranges).map(Rc::new);
    let shown = match &conceal {
        Some(c) => {
            highlights = highlights
                .into_iter()
                .map(|(r, s)| (c.range_to_display(&r), s))
                .filter(|(r, _)| !r.is_empty())
                .collect();
            c.text.clone()
        }
        None => line.text.clone(),
    };
    let cuts: Vec<usize> = conceal.as_ref().map_or_else(Vec::new, |c| {
        pics.iter().map(|(r, _)| c.to_display(r.start)).collect()
    });
    let mut segs = Vec::new();
    let mut texts = Vec::new();
    for (start, piece, hl) in preview::split_display(&shown, &highlights, &cuts) {
        let styled = StyledText::new(piece).with_highlights(hl);
        segs.push((styled.layout().clone(), start));
        texts.push(styled.into_any_element());
    }
    let el = if cuts.is_empty() {
        // `#タグ`・インラインコードの札（本文と同じく、文字の後ろに地を塗る。コードの地は本文と同じ --code-inline-veil。
        //   style.css 789 行 .cm-table-view code）
        // セルの中は記号を隠して描くので、「項目: 値」の形の値はいつも伏せている（これまでと同じ）
        let masked = conceal.is_some();
        let pills = pills_canvas(
            &line,
            conceal.as_deref(),
            masked,
            &segs[0].0,
            ctx.zoom,
            true,
            &[],
        );
        aligned(div().w_full().relative())
            .children(pills)
            .child(texts.pop().expect("1 つはある"))
            .into_any_element()
    } else {
        let mut texts = texts.into_iter();
        let mut flow =
            aligned(div().w_full().flex().flex_wrap().items_end()).children(texts.next());
        for ((_, pic), t) in pics.into_iter().zip(texts) {
            let el = match pic {
                CellPic::Image(r) => image_view::render_inline_image(
                    (ctx.image_path)(&r),
                    &r,
                    // セルの中の画像は、行の中の位置で指せないので、右クリックのメニューは出さない（前と同じ）
                    None,
                    ctx.scaled.clone(),
                    ctx.weak.clone(),
                    ctx.focus.clone(),
                ),
                CellPic::Math(m) => rich_view::render_cell_math(m, font),
            };
            flow = flow.child(el).child(t);
        }
        flow.into_any_element()
    };
    (
        el,
        Some(Rc::new(CellHit {
            line,
            conceal,
            segs,
        })),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(cell: &str, col: usize) -> Option<CellTarget> {
        target_in(&cell_line(cell).expect("書式を読むセル"), col)
    }

    /// 書いたままのセル `raw` を表のとおりに描いたとき、表示の字 `ch` を押した位置（col_at が返す、セルの文字の中の位置）。
    /// 入力欄の値（table_edit::edit_text）のその位置から後ろが `ch` で始まるかを見るため、値も返す
    fn pressed(raw: &str, ch: &str) -> (usize, String) {
        let text = raw.replace("\\|", "|");
        let line = cell_line(&text).expect("書式を読むセル");
        let conceal = cell_conceal(&line, &[]);
        let shown = conceal.as_ref().map_or(text.clone(), |c| c.text.clone());
        let d = shown.find(ch).expect("表示に字がある");
        let at = conceal.as_ref().map_or(d, |c| c.to_src(d));
        (at, super::super::super::table_edit::edit_text(raw))
    }

    #[test]
    fn pressed_glyph_maps_to_the_same_place_in_the_cell_input() {
        // 隠した記号（太字・リンク・コード・タグ）と \| の分をずらさず、全角と半角の混ざりでも字の境目に当たる
        for (raw, ch) in [
            ("**太**字\\|縦の後", "縦"),
            ("**太**字\\|縦の後", "太"),
            ("[[手順書]]の後", "の"),
            ("[[手順書\\|見る]]の後", "の"),
            ("[説明](https://example.com)と後", "と"),
            ("`code`後", "後"),
            ("前 #タグ 後", "後"),
            ("abcあいdef", "d"),
            ("abcあいdef", "い"),
            ("a\\|b\\|c", "c"),
        ] {
            let (at, value) = pressed(raw, ch);
            assert!(
                value.is_char_boundary(at) && value[at..].starts_with(ch),
                "{raw} の「{ch}」を押すと、値 {value} の {at} に置く（{:?}）",
                value.get(at..)
            );
        }
    }

    #[test]
    fn finds_links_and_footnotes_in_a_cell() {
        // [[メモ]] の上はリンク、外は何も無い
        let at = "前 [[手順書]] 後".find("手順").unwrap();
        assert!(matches!(
            target("前 [[手順書]] 後", at),
            Some(CellTarget::Span(SpanKind::Wiki(_)))
        ));
        assert_eq!(target("前 [[手順書]] 後", 0), None);
        // 表示名付き（セルでは \| を | にしてから読む）
        assert!(matches!(
            target("[[手順書|見る]]", 3),
            Some(CellTarget::Span(SpanKind::Wiki(_)))
        ));
        // 脚注の番号は、[^ と ] の上も同じ脚注
        assert_eq!(
            target("値[^1]", "値".len()),
            Some(CellTarget::Footnote("1".into()))
        );
        assert_eq!(
            target("値[^1]", "値[^1".len()),
            Some(CellTarget::Footnote("1".into()))
        );
        assert!(matches!(
            target("[文書](https://example.com)", 1),
            Some(CellTarget::Span(SpanKind::Url(_)))
        ));
        assert!(matches!(
            target("#仕事", 1),
            Some(CellTarget::Span(SpanKind::Tag(_)))
        ));
    }

    #[test]
    fn scroll_bar_follows_the_bottom_edge() {
        // 編集欄の下端（500）が表の途中の行（480〜520）にかかる: その行が、下端から 14px 上にバーを描く
        assert_eq!(float_bar_top(480., 520., 500., false), Some(486.));
        // 下端にかからない行は描かない
        assert_eq!(float_bar_top(400., 440., 500., false), None);
        assert_eq!(float_bar_top(490., 530., 500., false), None);
        // 最後の行の下のバー（本来の位置 506〜520）が見えているなら、付いてこない
        assert_eq!(float_bar_top(470., 520., 530., true), None);
        // 最後の行のバーが下端より下に隠れているなら、下端に描く
        assert_eq!(float_bar_top(470., 520., 510., true), Some(496.));
    }

    #[test]
    fn find_marks_cells() {
        let found = [3..5, 20..22];
        // いま選んでいる一致のセルは --mark-cur-bg、ほかの一致のセルは --mark-bg
        assert_eq!(
            cell_find(&found, Some(&(20..22)), 18..25),
            CellFind::Current
        );
        assert_eq!(cell_find(&found, Some(&(20..22)), 0..6), CellFind::Hit);
        assert_eq!(cell_find(&found, None, 6..18), CellFind::None);
        // セルの端に接するだけの一致は、そのセルのものではない
        assert_eq!(cell_find(&found, None, 5..20), CellFind::None);
    }

    #[test]
    fn line_syntax_in_a_cell_stays_as_text() {
        // Electron 版のセルと同じく、行の書き方は読まない（中の書式は読む）
        for cell in ["# 見出し **太字**", "- 項目 **太字**", "> 引用 **太字**"] {
            let line = cell_line(cell).unwrap();
            assert_eq!(line.kind, LineKind::Text, "{cell}");
            assert_eq!(line.text, cell);
            assert!(
                line.inline
                    .iter()
                    .any(|(_, k)| *k == crate::inline::Inline::Bold),
                "{cell}"
            );
        }
        // ``` で始まるセルは書式を付けない
        assert!(cell_line("```js").is_none());
    }
}
