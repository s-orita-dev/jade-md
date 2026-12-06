//! `[[リンク]]` のプレビュー（マウスを乗せたときの小さな窓）の中身（GPUI に依存しない部分）。
//! Electron 版の linkpreview.js の sectionOf と同じく、`[[メモ#見出し]]` はその見出しの節だけを出す。
//! 中身は小窓の中の読むだけの編集欄が本文と同じ見た目で描く（伏せ字はカーソルが無いので外れない）

/// 見出しの行なら、その深さと文字
fn heading(line: &str) -> Option<(usize, &str)> {
    let hashes = line.len() - line.trim_start_matches('#').len();
    ((1..=6).contains(&hashes) && line[hashes..].starts_with([' ', '\t']))
        .then(|| (hashes, line[hashes..].trim()))
}

/// コードブロックの囲みの行なら、その記号（```・~~~ の並び）
fn fence(line: &str) -> Option<&str> {
    let indent = line.len() - line.trim_start_matches(' ').len();
    if indent > 3 {
        return None;
    }
    let rest = &line[indent..];
    let ch = rest.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let n = rest.len() - rest.trim_start_matches(ch).len();
    (n >= 3).then(|| &rest[..n])
}

/// 本文から、見出し `wanted` の節（その見出しの行から、次の同じ深さ以上の見出しの手前まで。末尾の空白は除く）を切り出す。
/// コードブロックの中の `# ` は見出しとして扱わない。見出しの指定が無い・見つからなければ本文全体。
/// 戻り値: （出す文字, 見出しが見つかったか（指定が無ければ true））
pub fn section_of(body: &str, wanted: &str) -> (String, bool) {
    if wanted.trim().is_empty() {
        return (body.to_owned(), true);
    }
    let lines: Vec<&str> = body.split('\n').collect();
    let mut open_fence: Option<&str> = None;
    let mut start = None;
    let mut level = 0;
    let mut end = lines.len();
    for (i, l) in lines.iter().enumerate() {
        let f = fence(l);
        if let Some(open) = open_fence {
            // 同じ記号で、同じか長い並びだけの行で閉じる
            if let Some(close) = f
                && close.starts_with(&open[..1])
                && close.len() >= open.len()
                && l.trim_start()[close.len()..].trim().is_empty()
            {
                open_fence = None;
            }
            continue;
        }
        if f.is_some() {
            open_fence = f;
            continue;
        }
        let Some((depth, text)) = heading(l) else {
            continue;
        };
        match start {
            None if jade_core::links::heading_matches(text, wanted) => {
                start = Some(i);
                level = depth;
            }
            Some(_) if depth <= level => {
                end = i;
                break;
            }
            _ => {}
        }
    }
    match start {
        Some(s) => (lines[s..end].join("\n").trim_end().to_owned(), true),
        None => (body.to_owned(), false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whole_memo_or_section() {
        let body = "\n# 手順\n準備する\n## 確認\n見る\n# 片付け\n消す";
        assert_eq!(section_of(body, ""), (body.to_owned(), true));
        assert_eq!(section_of(body, "確認"), ("## 確認\n見る".to_owned(), true));
        assert_eq!(
            section_of(body, "手順").0,
            "# 手順\n準備する\n## 確認\n見る"
        );
        // GitHub の目印の形でも、その節
        assert_eq!(
            section_of("# 手順 1\n準備する\n# 手順 2\n見る", "手順-2").0,
            "# 手順 2\n見る"
        );
        // 無い見出しなら、メモ全体と「見つからない」
        assert_eq!(section_of(body, "無い"), (body.to_owned(), false));
    }

    #[test]
    fn hashes_in_code_blocks_are_not_headings() {
        let body = "# 手順\n```sh\n# 確認\n```\n続き\n# 片付け";
        assert_eq!(
            section_of(body, "手順").0,
            "# 手順\n```sh\n# 確認\n```\n続き"
        );
        assert!(!section_of(body, "確認").1);
    }
}
