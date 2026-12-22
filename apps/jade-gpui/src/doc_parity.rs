//! 日本語と英語の 2 つの版がある Markdown の文書（F1 のヘルプ・AI 向けの書式ガイド）を、単体テストで照らし合わせる道具。
//! 訳した版が、章立て・コードブロック・表・コールアウトを落とさず、地の文に日本語の字を残していないかを見る
//! （docs/i18n.md。英語の版は、そのまま外に出す文なので、訳し漏れと崩れを機械で止める）

/// 文書の骨組みの 1 つ（地の文の言葉は見ず、形だけを比べる）
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Part {
    /// 見出し（# の数）
    Heading(usize),
    /// コードブロック（開きの後ろの言語名）。中身の行は数えない（例の言葉は訳すため）
    Fence(String),
    /// 表の行（セルの数）
    TableRow(usize),
    /// コールアウト（[!種類] と、折りたたみの - / +）
    Callout(String),
    /// 区切り線
    Rule,
}

/// コードブロックの開き（``` か ~~~ を 3 つ以上）なら、（記号, 数, 言語名）
fn fence_open(line: &str) -> Option<(char, usize, &str)> {
    let t = line.trim_start();
    let c = t.chars().next().filter(|c| *c == '`' || *c == '~')?;
    let n = t.chars().take_while(|x| *x == c).count();
    (n >= 3).then(|| (c, n, t[n..].trim()))
}

/// 文書を、コードブロックの外の行（行の番号は 0 から）と、骨組みに分ける
fn walk(md: &str) -> (Vec<(usize, &str)>, Vec<Part>) {
    let mut prose = Vec::new();
    let mut parts = Vec::new();
    let mut fence: Option<(char, usize)> = None;
    for (ix, line) in md.lines().enumerate() {
        if let Some((c, n)) = fence {
            if let Some((c2, n2, rest)) = fence_open(line)
                && c2 == c
                && n2 >= n
                && rest.is_empty()
            {
                fence = None;
            }
            continue;
        }
        if let Some((c, n, lang)) = fence_open(line) {
            fence = Some((c, n));
            parts.push(Part::Fence(lang.to_owned()));
            continue;
        }
        prose.push((ix, line));
        let t = line.trim_start();
        let hashes = t.chars().take_while(|c| *c == '#').count();
        if hashes > 0 && t[hashes..].starts_with(' ') {
            parts.push(Part::Heading(hashes));
        } else if t.starts_with('|') {
            // `\|` はセルの中の縦棒（区切りではない）
            let cells = t.replace("\\|", "").matches('|').count().saturating_sub(1);
            parts.push(Part::TableRow(cells));
        } else if let Some(rest) = t.strip_prefix("> [!") {
            let kind: String = rest.chars().take_while(|c| *c != ' ').collect();
            parts.push(Part::Callout(kind));
        } else if t == "---" {
            parts.push(Part::Rule);
        }
    }
    (prose, parts)
}

/// 骨組み（見出し・コードブロック・表の行・コールアウト・区切り線を、出てくる順に）
pub fn outline(md: &str) -> Vec<Part> {
    walk(md).1
}

/// コードブロックとインラインのコード（`…`）の外にある日本語の字を、行ごとに返す（行の番号は 1 から）。
/// かな・漢字と、英語の文に残さない全角の記号（「」（）、。・〜：など）と全角の空白を数える
pub fn japanese_in_prose(md: &str) -> Vec<(usize, String)> {
    let is_ja = |c: char| {
        matches!(c,
            '\u{3000}'..='\u{303F}'   // 全角の空白・句読点・「」
            | '\u{3040}'..='\u{30FF}' // かな
            | '\u{3400}'..='\u{4DBF}' | '\u{4E00}'..='\u{9FFF}' // 漢字
            | '\u{FF00}'..='\u{FFEF}') // 全角の英数字・記号（（）・：など）
    };
    let mut found = Vec::new();
    for (ix, p) in walk(md).0 {
        let outside = strip_inline_code(p);
        let ja: String = outside.chars().filter(|c| is_ja(*c)).collect();
        if !ja.is_empty() {
            found.push((ix + 1, ja));
        }
    }
    found
}

/// インラインのコード（`…`・``…``）を除いた行
fn strip_inline_code(line: &str) -> String {
    let mut out = String::new();
    let mut rest = line;
    while let Some(open) = rest.find('`') {
        out.push_str(&rest[..open]);
        let ticks = rest[open..].chars().take_while(|c| *c == '`').count();
        let after = &rest[open + ticks..];
        let close = "`".repeat(ticks);
        match after.find(&close) {
            Some(end) => rest = &after[end + ticks..],
            None => {
                rest = after;
                break;
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn コードの中の日本語は数えない() {
        let md = "# Title\n\nUse `「` and ``a ` b``.\n\n~~~markdown\n```sql\n日本語\n```\n~~~\n\nThe end。\n";
        assert_eq!(japanese_in_prose(md), vec![(11, "。".to_owned())]);
    }

    /// ルートの README（英語）と README.ja.md（日本語）
    #[test]
    fn 英語のreadmeは日本語と同じ骨組みで_地の文に日本語の字が無い() {
        let en = include_str!("../../../README.md");
        let ja = include_str!("../../../README.ja.md");
        assert_eq!(outline(en), outline(ja));
        // 日本語の README へのリンクの名前だけは、日本語で書く
        let prose = en.replacen("[日本語](README.ja.md)", "", 1);
        assert_eq!(japanese_in_prose(&prose), vec![]);
    }

    #[test]
    fn 骨組みは見出し_コード_表_コールアウトを順に並べる() {
        let md = "# A\n\n| a | b \\| c |\n| --- | --- |\n\n> [!NOTE]- x\n> y\n\n~~~markdown\n# not a heading\n~~~\n\n---\n## B\n";
        assert_eq!(
            outline(md),
            vec![
                Part::Heading(1),
                Part::TableRow(2),
                Part::TableRow(2),
                Part::Callout("NOTE]-".into()),
                Part::Fence("markdown".into()),
                Part::Rule,
                Part::Heading(2),
            ]
        );
    }
}
