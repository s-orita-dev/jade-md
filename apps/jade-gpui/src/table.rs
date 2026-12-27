//! Markdown の表（`| a | b |` の行と、2 行目の `| --- | --- |`）の判定とセルの分割（GPUI に依存しない部分）

use std::ops::Range;

/// 表の 1 行の情報
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableRow {
    /// 2 行目の区切りの行（`| --- |`）
    pub separator: bool,
    /// 1 行目（見出しの行）
    pub header: bool,
    /// 見出しと区切りの行のセルの数が違う、作りかけの表（描くときだけ付ける。table_edit.rs の lines_with_loose_tables）。
    /// 罫線付きの表にはせず、いつも記号のまま描く
    pub loose: bool,
    /// 列ごとの、幅を決めるための文字の長さ
    pub cols: Vec<ColInfo>,
    /// 列ごとの寄せ方（区切りの行の `:---`・`:---:`・`---:`）
    pub aligns: Vec<ColAlign>,
    /// セルごとの、秘密の値（パスワード等）か（データの行だけ。見出し・区切りの行は空）
    pub secret: Vec<bool>,
    /// 列ごとの、セルにある札（`#タグ`）の字（同じ物は 1 つ）。札は折り返さないので、描くときに実際の字体で幅を測り、
    /// 列の最小の幅に入れる（col_bounds の `tag_px`。字数から見積もると、実際の札より広く見て、表が欄からはみ出した）
    pub tags: std::rc::Rc<Vec<Vec<String>>>,
}

/// 列の幅を決めるための、列の中の文字の長さ（幅は `text_width` の見積もり。em の 10 分の 1）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ColInfo {
    /// 一番長いセル（区切りの行は除く）の幅
    pub width: usize,
    /// 見出しのセルの幅（見出しは折り返さない）
    pub head: usize,
    /// 長い文の列（Electron 版の table.js の LONG_CELL = 16 文字以上のセルがある）
    pub long: bool,
    /// 値のコピーボタンを付ける列（2 列目より後ろで、空でないデータのセルがある）
    pub copy: bool,
}

/// 列の幅を決めた結果
#[derive(Debug, Clone, PartialEq)]
pub struct ColumnLayout {
    /// 列ごとの幅（px。セルの左右の余白を含む）
    pub widths: Vec<f32>,
    /// 右の「Markdown で編集」の分を空けると収まらない表（空けずに欄の幅いっぱいを使い、ボタンは表の上に置く）
    pub wide: bool,
}

impl ColumnLayout {
    pub fn total(&self) -> f32 {
        self.widths.iter().sum()
    }
}

/// 列の幅を決める（Electron 版の表は HTML の table の自動の幅。ここでは同じ考え方で決める）。
/// `natural` は折り返さないときの幅、`min` はそれより狭くしない幅（どちらも列ごと、px）。
/// 欄の幅 `avail` から右のボタンの分 `space` を引いた幅に収まれば、収まらない分を
/// 各列の (natural - min) の割合で詰めて折り返す。最小でも収まらなければ `space` を空けずに
/// 欄の幅いっぱいで同じことをし、それでも収まらない分は横にスクロールして見る
pub fn fit_columns(natural: &[f32], min: &[f32], avail: f32, space: f32) -> ColumnLayout {
    let min_total: f32 = min.iter().sum();
    let wide = space > 0. && min_total > avail - space;
    let room = if wide { avail } else { avail - space };
    let nat_total: f32 = natural.iter().sum();
    let widths = if nat_total <= room {
        natural.to_vec()
    } else if min_total >= room {
        min.to_vec()
    } else {
        let k = (room - min_total) / (nat_total - min_total);
        natural
            .iter()
            .zip(min)
            .map(|(n, m)| m + (n - m) * k)
            .collect()
    };
    ColumnLayout { widths, wide }
}

/// コピーボタンのある列（長い文の列を除く）の、セルの右の余白（px）。ボタンの幅 24px と、右の空き 6px・字との間 6px。
/// Electron 版の 64px（style.css の .cm-copy-col）は「コピー」の字のボタンの場所で、印だけのボタンには広すぎ、短い列が間延びした
const COPY_PAD: f32 = 36.;

/// 列の幅に足す余裕（px）。全角だけのセルは、見積もりが実際の幅とちょうど同じになり、小数の丸めで足りなくなって折れる
/// （「歯医 / 者」。2026-12-22。cases/table-fit.test.mjs）
const ROUND_SLACK: f32 = 1.;

/// セルの右の余白（px）。`pad` は左右のふだんの余白
pub fn pad_right(col: &ColInfo, pad: f32) -> f32 {
    if col.copy && !col.long {
        COPY_PAD.max(pad)
    } else {
        pad
    }
}

/// 列ごとの、折り返さないときの幅と、それより狭くしない幅（px。セルの左右の余白を含む）。
/// `em` は表の文字の大きさ、`pad` はセルの左右の余白。どちらの幅にも、丸めの余裕（ROUND_SLACK）を足す。
/// 狭くしない幅は Electron 版の style.css と同じ: どのセルも 3em、長い文の列は 12em、見出しは折り返さない。
/// 加えて、札の幅（`tag_px`。列ごとに、描くときに実際の字体で測った
/// 一番広い札の幅。左右の余白を含む。px。Electron 版の style.css 316 行 .cm-tag の white-space: nowrap で、札の幅が
/// 列の最小の幅になる）
pub fn col_bounds(cols: &[ColInfo], em: f32, pad: f32, tag_px: &[f32]) -> (Vec<f32>, Vec<f32>) {
    let unit = em / 10.;
    cols.iter()
        .enumerate()
        .map(|(i, c)| {
            let pads = pad + pad_right(c, pad) + ROUND_SLACK;
            let min = [
                3. * em,
                if c.long { 12. * em } else { 0. },
                c.head as f32 * unit,
                tag_px.get(i).copied().unwrap_or(0.),
            ]
            .into_iter()
            .fold(0., f32::max)
                + pads;
            ((c.width as f32 * unit + pads).max(min), min)
        })
        .unzip()
}

/// この文字数以上のセルがある列を「長い文の列」とし、最低の幅を持たせる（Electron 版の table.js と同じ）
const LONG_CELL: usize = 16;

/// 1 文字の幅の見積もり（em の 10 分の 1）。全角と、全角の幅で描く記号（→・…・① など）は 1em、絵文字は 1.4em、半角は .6em。
/// 半角は字形で幅が違うので、多めに見積もる（少なく見積もると、収まるはずのセルが折り返してしまう）。
/// 大文字・= などは .8em、幅の広い W・M・m・@・% は 1em（一律 .6em では「WWW MMM」「HUD OGQ」が折れた。2026-12-22）
fn char_width(c: char) -> usize {
    match c {
        '\u{1f000}'.. => 14,
        '\u{1100}'.. => 10,
        'W' | 'M' | 'm' | '@' | '%' => 10,
        'I' | 'J' => 6,
        'A'..='Z' | 'w' | '=' | '+' | '<' | '>' | '~' | '&' => 8,
        _ => 6,
    }
}

/// 文字の幅の見積もり（em の 10 分の 1）
pub fn text_width(s: &str) -> usize {
    s.chars().map(char_width).sum()
}

/// タグの札の左右の余白の幅（em の 10 分の 1。本文と同じ en space 2 つ = 1em。render.rs の TAG_GAP）
const TAG_PAD: usize = 10;

/// セルを描いたときの字の幅の見積もり（em の 10 分の 1）。タグの札の左右の余白の分を足す
/// <br> で改行するセルは、一番長い段の幅（`` ` `` のあるセルは、<br> がコードの中かもしれないので分けない）
fn shown_width(s: &str) -> usize {
    let one = |s: &str| text_width(s) + jade_core::tags::tag_ranges(s).len() * TAG_PAD;
    if s.contains('`') {
        return one(s);
    }
    let mut widest = 0;
    let mut from = 0;
    for b in line_breaks(s) {
        widest = widest.max(one(&s[from..b.start]));
        from = b.end;
    }
    widest.max(one(&s[from..]))
}

/// セルの中の改行の書き方（`<br>`・`<br/>`・`<br />`。大文字も）の位置
pub fn line_breaks(s: &str) -> Vec<std::ops::Range<usize>> {
    s.match_indices('<')
        // `\<br>` は、文字の <br>（`\\<br>` は、文字の `\` と改行）
        .filter(|(at, _)| !crate::inline::escaped(s.as_bytes(), *at))
        .filter_map(|(at, _)| {
            let len = s[at..].find('>')? + 1;
            let tag = s[at + 1..at + len - 1].trim_end();
            let name = tag.strip_suffix('/').unwrap_or(tag).trim_end();
            name.eq_ignore_ascii_case("br").then_some(at..at + len)
        })
        .collect()
}

/// 列の寄せ方
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ColAlign {
    /// 指定なし（左に寄せて見せる）
    #[default]
    None,
    Left,
    Center,
    Right,
}

/// 区切りの行の、列ごとの寄せ方（Electron 版の table.js の alignOf と同じ）
pub fn aligns_of(separator: &str) -> Vec<ColAlign> {
    split_cells(separator)
        .into_iter()
        .map(|r| {
            let c = separator[r].trim();
            match (c.starts_with(':'), c.ends_with(':') && c.len() > 1) {
                (true, true) => ColAlign::Center,
                (false, true) => ColAlign::Right,
                (true, false) => ColAlign::Left,
                (false, false) => ColAlign::None,
            }
        })
        .collect()
}

/// 行の中のセルの範囲（前後の空白を除く）。先頭・末尾の `|` は区切りとみなし、`\|` は区切らない。
/// セルの中のコードの `\|` は、GFM どおり `|` として出す（Electron 版は `\|` と \ も出すが、合わせない。2026-11-29 の撮り比べ）
pub fn split_cells(line: &str) -> Vec<Range<usize>> {
    let t_start = line.len() - line.trim_start().len();
    let t_end = line.trim_end().len();
    let mut body = t_start..t_end;
    if line[body.clone()].starts_with('|') {
        body.start += 1;
    }
    if body.end > body.start
        && line[body.clone()].ends_with('|')
        && !line[body.clone()].ends_with("\\|")
    {
        body.end -= 1;
    }
    let mut cells = Vec::new();
    let mut cell_start = body.start;
    let bytes = line.as_bytes();
    let mut i = body.start;
    while i < body.end {
        match bytes[i] {
            b'\\' => i += 2,
            b'|' => {
                cells.push(trim_range(line, cell_start..i));
                cell_start = i + 1;
                i += 1;
            }
            _ => i += 1,
        }
    }
    cells.push(trim_range(line, cell_start..body.end.min(line.len())));
    cells
}

fn trim_range(line: &str, r: Range<usize>) -> Range<usize> {
    let s = &line[r.clone()];
    let lead = s.len() - s.trim_start().len();
    let trail = s.len() - s.trim_end().len();
    r.start + lead..(r.end - trail).max(r.start + lead)
}

/// 区切りの行（各セルが `:?-+:?`）か
pub fn is_separator(line: &str) -> bool {
    let t = line.trim();
    // `|` を含まない `---` は区切り線（表ではない）
    if !t.contains('-') || !t.contains('|') {
        return false;
    }
    let cells = split_cells(line);
    !cells.is_empty()
        && cells.iter().all(|r| {
            let c = line[r.clone()].trim_matches(':');
            !c.is_empty() && c.bytes().all(|b| b == b'-')
        })
}

/// 表の行らしいか（`|` を含む。GFM の表は行頭と行末の `|` を省いてよい。空行と `|` の無い行で表が終わる）。
/// Electron 版は、行頭に `|` の無い表で 1 列目を落とす（「名前 | 値」が「値」だけの表になる。2026-11-29 に撮り比べで確かめた）。
/// GFM の決まりどおりの GPUI 版のほうが正しいので、合わせない
pub fn looks_like_row(line: &str) -> bool {
    line.contains('|')
}

/// 表示の幅（全角は 2）
pub fn display_width(s: &str) -> usize {
    s.chars()
        .map(|c| if (c as u32) >= 0x1100 { 2 } else { 1 })
        .sum()
}

/// 表の行（見出し・区切り・データの行の順）ごとの情報。列の数は見出しの行で決める
pub fn table_rows(lines: &[&str]) -> Vec<TableRow> {
    let cols = split_cells(lines[0]).len();
    let aligns = aligns_of(lines[1]);
    let mut infos = vec![ColInfo::default(); cols];
    let mut tags: Vec<Vec<String>> = vec![Vec::new(); cols];
    for (k, line) in lines.iter().enumerate() {
        if k == 1 {
            continue;
        }
        for (c, r) in split_cells(line).iter().enumerate().take(cols) {
            let text = &line[r.clone()];
            let info = &mut infos[c];
            let w = shown_width(text);
            info.width = info.width.max(w);
            for t in jade_core::tags::tag_ranges(text) {
                let name = &text[t.start..t.end];
                if !tags[c].iter().any(|s| s == name) {
                    tags[c].push(name.to_owned());
                }
            }
            info.long |= text.chars().count() >= LONG_CELL;
            if k == 0 {
                info.head = w;
            } else {
                info.copy |= c > 0 && !text.is_empty();
            }
        }
    }
    let header: Vec<&str> = split_cells(lines[0])
        .into_iter()
        .map(|r| &lines[0][r])
        .collect();
    let tags = std::rc::Rc::new(tags);
    (0..lines.len())
        .map(|k| {
            let secret = if k >= 2 {
                let line = lines[k];
                let cells: Vec<&str> = split_cells(line).into_iter().map(|r| &line[r]).collect();
                crate::secrets::secret_cells(&header, &cells)
            } else {
                Vec::new()
            };
            TableRow {
                separator: k == 1,
                header: k == 0,
                loose: false,
                cols: infos.clone(),
                aligns: aligns.clone(),
                secret,
                tags: tags.clone(),
            }
        })
        .collect()
}

/// 行の並びから表を探し、表の行ごとの情報を返す（表でない行は None）。
/// `skip(i)` が true の行（コードの中など）は表にしない
pub fn find_tables(lines: &[&str], skip: impl Fn(usize) -> bool) -> Vec<Option<TableRow>> {
    let mut out = vec![None; lines.len()];
    let mut i = 0;
    while i + 1 < lines.len() {
        let ok_head = !skip(i) && looks_like_row(lines[i]);
        // 見出しと区切りの行のセルの数が違えば表にしない（Electron 版の lezer の GFM と同じ）
        if !(ok_head
            && !skip(i + 1)
            && is_separator(lines[i + 1])
            && split_cells(lines[i]).len() == split_cells(lines[i + 1]).len())
        {
            i += 1;
            continue;
        }
        let mut end = i + 2;
        while end < lines.len() && !skip(end) && looks_like_row(lines[end]) {
            end += 1;
        }
        for (row, info) in out[i..end].iter_mut().zip(table_rows(&lines[i..end])) {
            *row = Some(info);
        }
        i = end;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    // レビュー 3 の疑い 5: lezer の GFM（Electron 版）は、見出しと区切りの行のセルの数が違えば表にしない
    #[test]
    fn 見出しと区切りのセルの数が違えば表にしない() {
        let rows = find_tables(&["| a |", "| --- | --- |", "| 1 | 2 |"], |_| false);
        assert!(rows.iter().all(Option::is_none));
        let rows = find_tables(&["| a | b |", "| --- | --- |"], |_| false);
        assert!(rows.iter().all(Option::is_some));
    }

    fn cells(line: &str) -> Vec<&str> {
        split_cells(line).into_iter().map(|r| &line[r]).collect()
    }

    #[test]
    fn splits_cells() {
        assert_eq!(cells("| a | bb |"), vec!["a", "bb"]);
        assert_eq!(cells("a | b"), vec!["a", "b"]);
        assert_eq!(cells("| a \\| b | c |"), vec!["a \\| b", "c"]);
        assert_eq!(cells("|  | x |"), vec!["", "x"]);
    }

    #[test]
    fn column_info() {
        let lines = [
            "| 項目 | 説明 |",
            "| --- | --- |",
            "| a | これはとても長いセルの文で、折り返して見せる文です |",
            "| b | https://example.com/x |",
        ];
        let t = find_tables(&lines, |_| false);
        let cols = &t[0].as_ref().unwrap().cols;
        assert_eq!(cols[0].head, 20);
        assert!(!cols[0].long && !cols[0].copy);
        assert!(cols[1].long && cols[1].copy);
    }

    /// タグの札は折り返さない一続き（Electron 版の style.css 316 行 .cm-tag の white-space: nowrap と padding: 0 .45em）。
    /// 列の幅に札の幅（左右の余白を含む）を入れないと、コピーボタンの余白を引いた字の幅に札が入らず、札が途中で割れて、
    /// 行の高さが 2 行分になった
    #[test]
    fn タグの札の幅は列の最小の幅に入る() {
        let lines = [
            "| 名前 | 値 |",
            "| --- | --- |",
            "| とても長い文 | #表タグ |",
        ];
        let t = find_tables(&lines, |_| false);
        let row = t[0].as_ref().unwrap();
        // 札の字は、列ごとに集めて、描くときに実際の字体で幅を測る（字数から見積もると、実際の札より広く見て、
        // 長いタグのある表が欄からはみ出した。R192 のレビュー）。見積もりの「折り返さない続き」には札を数えない
        assert_eq!(row.tags[1], vec!["#表タグ".to_owned()]);
        // 文の途中の # はタグではない
        let t = find_tables(
            &["| a | b |", "| --- | --- |", "| ああ#いい | x |"],
            |_| false,
        );
        assert!(t[2].as_ref().unwrap().tags[0].is_empty());
        assert!(row.tags[0].is_empty());
        // 測った札の幅（px）が、列の最小の幅になる
        let (_, min) = col_bounds(&row.cols, 10., 12., &[0., 150.]);
        assert!(
            min[1] >= 150. + 12. + pad_right(&row.cols[1], 12.),
            "{min:?}"
        );
        // 折り返さないときの幅にも、札の左右の余白を入れる（入れないと、表に余裕があっても「字と / #後ろタグ」と折り返した）
        let lines = ["| 名前 | 値 |", "| --- | --- |", "| 字 | 字と #後ろタグ |"];
        let t = find_tables(&lines, |_| false);
        let cols = &t[0].as_ref().unwrap().cols;
        assert_eq!(cols[1].width, text_width("字と #後ろタグ") + 10);
    }

    #[test]
    fn fits_columns_like_the_html_table() {
        // 収まれば、折り返さない幅のまま
        let l = fit_columns(&[100., 200.], &[50., 60.], 1000., 128.);
        assert_eq!(l.widths, vec![100., 200.]);
        assert!(!l.wide);
        // 収まらなければ、(natural - min) の割合で詰める（右のボタンの分を空ける）
        let l = fit_columns(&[100., 600.], &[50., 100.], 400., 128.);
        assert!(!l.wide);
        assert!((l.total() - 272.).abs() < 0.01);
        let k = (272. - 150.) / (700. - 150.);
        assert!((l.widths[1] - (100. + 500. * k)).abs() < 0.01);
        // 最小でもボタンの分を空けると収まらない: 欄の幅いっぱいを使う
        let l = fit_columns(&[300., 300.], &[150., 150.], 400., 128.);
        assert!(l.wide);
        assert!((l.total() - 400.).abs() < 0.01);
        // 欄の幅いっぱいでも収まらない: 最小の幅（はみ出た分は横に動かして見る）
        let l = fit_columns(&[300., 300.], &[250., 250.], 400., 128.);
        assert!(l.wide);
        assert_eq!(l.widths, vec![250., 250.]);
        // ボタンの無い表（閲覧専用）は、空けない
        let l = fit_columns(&[300., 300.], &[150., 150.], 400., 0.);
        assert!(!l.wide);
        assert!((l.total() - 400.).abs() < 0.01);
    }

    #[test]
    fn finds_line_breaks() {
        assert_eq!(line_breaks("a<br>b<BR />c<br/>d"), [1..5, 6..12, 13..18]);
        assert!(line_breaks(r"a\<br>b").is_empty(), "\\ で文字にした <br>");
        // `\\` は文字の `\`。続く <br> は改行のまま
        assert_eq!(line_breaks(r"a\\<br>b").first(), Some(&(3..7)));
        assert!(line_breaks("a < b、<b>、<break>、<br").is_empty());
        assert_eq!(shown_width("ああ<br>い"), 20);
        assert_eq!(shown_width("ああ<br>いいい"), 30);
    }

    #[test]
    fn column_bounds() {
        // 幅は em の 10 分の 1。em = 10px にして、1 が 1px になるようにする
        let short = ColInfo {
            width: 20,
            head: 20,
            long: false,
            copy: false,
        };
        let long_copy = ColInfo {
            width: 600,
            head: 40,
            long: true,
            copy: true,
        };
        let url = ColInfo {
            width: 400,
            head: 20,
            long: true,
            copy: true,
        };
        let short_copy = ColInfo {
            copy: true,
            ..short
        };
        let (nat, min) = col_bounds(&[short, long_copy, url, short_copy], 10., 12., &[]);
        // 短い列も 3em は取る
        assert_eq!(min[0], 30. + 24. + ROUND_SLACK);
        assert_eq!(nat[0], min[0]);
        // 長い文の列は 12em まで詰められる。コピーボタンの余白は取らない
        assert_eq!(min[1], 120. + 24. + ROUND_SLACK);
        assert_eq!(nat[1], 600. + 24. + ROUND_SLACK);
        // URL などの英数字の続きも、途中で折り返すので詰める（Electron 版のセルの overflow-wrap: anywhere。R189）。
        //   長い文の列なので 12em まで
        assert_eq!(min[2], 120. + 24. + ROUND_SLACK);
        // コピーボタンのある短い列は、右にボタンの分を空ける
        assert_eq!(min[3], 30. + 12. + COPY_PAD + ROUND_SLACK);
    }

    #[test]
    fn estimates_text_width() {
        // 全角は 1em、半角は .6em（少なく見積もって、収まるセルを折り返さないように）
        assert_eq!(text_width("名前"), 20);
        assert_eq!(text_width("abcdefghijklnop10"), 102);
        // 幅の広い半角と、全角の幅で描く記号・絵文字
        assert_eq!(text_width("WM@"), 30);
        assert_eq!(text_width("HUD="), 32);
        assert_eq!(text_width("→①"), 20);
        assert_eq!(text_width("😀"), 14);
        assert_eq!(text_width("a 名"), 22);
    }

    #[test]
    fn separators() {
        assert!(is_separator("| --- | :---: |"));
        assert!(is_separator("|---|---|"));
        assert!(!is_separator("| a | b |"));
        assert!(!is_separator("---"));
    }

    #[test]
    fn column_aligns() {
        use ColAlign::*;
        assert_eq!(
            aligns_of("| --- | :--- | :---: | ---: | : |"),
            vec![None, Left, Center, Right, Left]
        );
    }

    #[test]
    fn finds_table_blocks() {
        let lines = [
            "前",
            "| 名前 | 値 |",
            "| --- | --- |",
            "| a | 12345 |",
            "後",
        ];
        let t = find_tables(&lines, |_| false);
        assert!(t[0].is_none() && t[4].is_none());
        let head = t[1].as_ref().unwrap();
        assert!(head.header && !head.separator);
        assert!(t[2].as_ref().unwrap().separator);
        let widths: Vec<usize> = head.cols.iter().map(|c| c.width).collect();
        assert_eq!(widths, vec![20, 30]);
        // 区切りの行が無ければ表にしない
        assert!(
            find_tables(&["| a |", "| b |"], |_| false)
                .iter()
                .all(Option::is_none)
        );
        // コードの中は表にしない
        assert!(find_tables(&lines, |i| i == 2).iter().all(Option::is_none));
    }

    /// GFM の表は、行頭と行末の | を省いてよい（Electron 版は lezer の GFM の Table の節で表にする。table.js 460〜479 行）
    #[test]
    fn 行頭に縦線の無い表も表にする() {
        let lines = ["前", "名前 | 値", "--- | ---", "host | db01", "後"];
        let t = find_tables(&lines, |_| false);
        assert!(t[0].is_none() && t[4].is_none(), "{t:?}");
        assert!(t[1].as_ref().is_some_and(|r| r.header));
        assert!(t[2].as_ref().is_some_and(|r| r.separator));
        assert!(t[3].is_some());
        assert_eq!(t[1].as_ref().unwrap().cols.len(), 2);
    }
}
