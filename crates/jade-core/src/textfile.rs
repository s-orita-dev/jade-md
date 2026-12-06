//! メモのファイルの文字の形（文字コード・改行コード・BOM）。
//!
//! Electron 版の `main/textfile.js` と同じ扱いにする。
//! - 読んだ文字列は LF・BOM なしにそろえ、元の形（BOM の有無、CRLF か）を覚えておく
//! - 改行コードが混在していれば多いほうに合わせる（同数なら LF）。単独の CR も改行として LF にする
//! - UTF-8 として読めないファイルは `broken` にする（文字化けしたまま上書きしないため）
//!
//! Electron 版は「置換文字 U+FFFD の数」で読めないバイトを見分けているが、
//! Rust では UTF-8 として正しいかを直接確かめられるので、そちらを使う（結果は同じ）。

use std::borrow::Cow;

/// 読み込んだメモの文字列と、元のファイルの形
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedText {
    /// LF・BOM なしにそろえた文字列
    pub text: String,
    /// 元のファイルに BOM があったか
    pub bom: bool,
    /// 元のファイルの改行が CRLF だったか（混在時は多いほう）
    pub crlf: bool,
    /// UTF-8 として読めない部分があったか（読めない部分は U+FFFD に置き換わっている）
    pub broken: bool,
}

/// ファイルの中身を、画面で扱う形（LF・BOM なし）にする
pub fn decode(bytes: &[u8]) -> DecodedText {
    let (raw, broken): (Cow<'_, str>, bool) = match std::str::from_utf8(bytes) {
        Ok(s) => (Cow::Borrowed(s), false),
        Err(_) => (String::from_utf8_lossy(bytes), true),
    };
    let (bom, rest) = match raw.strip_prefix('\u{feff}') {
        Some(rest) => (true, rest),
        None => (false, &raw[..]),
    };
    // 単独の CR は多数決に数えない（Electron 版と同じ）
    let crlf = rest.matches("\r\n").count();
    let lf = rest.matches('\n').count() - crlf;
    DecodedText {
        text: normalize_newlines(rest),
        bom,
        crlf: crlf > lf,
        broken,
    }
}

/// CRLF と単独の CR を LF にする
pub fn normalize_newlines(s: &str) -> String {
    if !s.contains('\r') {
        return s.to_owned();
    }
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\r' {
            if chars.peek() == Some(&'\n') {
                chars.next();
            }
            out.push('\n');
        } else {
            out.push(c);
        }
    }
    out
}

/// 画面で扱う形（LF）の文字列を、ファイルに書く形にする
pub fn encode(text: &str, bom: bool, crlf: bool) -> String {
    let body: Cow<'_, str> = if crlf {
        Cow::Owned(normalize_newlines(text).replace('\n', "\r\n"))
    } else {
        Cow::Borrowed(text)
    };
    if bom {
        format!("\u{feff}{body}")
    } else {
        body.into_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lf_file_is_kept() {
        let d = decode(b"a\nb\n");
        assert_eq!(d.text, "a\nb\n");
        assert!(!d.bom && !d.crlf && !d.broken);
    }

    #[test]
    fn crlf_and_bom_are_detected_and_removed() {
        let d = decode("\u{feff}a\r\nb\r\n".as_bytes());
        assert_eq!(d.text, "a\nb\n");
        assert!(d.bom && d.crlf && !d.broken);
    }

    #[test]
    fn mixed_newlines_follow_majority_and_tie_is_lf() {
        assert!(decode(b"a\r\nb\r\nc\n").crlf);
        assert!(!decode(b"a\r\nb\n").crlf);
    }

    #[test]
    fn lone_cr_becomes_newline_and_is_not_counted() {
        // "\r\r\n" は改行 2 つ。\r\n だけを置き換えると 1 つ消える（Electron 版のコメントにある不具合）
        let d = decode(b"a\r\r\nb");
        assert_eq!(d.text, "a\n\nb");
        assert!(d.crlf); // CRLF 1 つ、LF 0 つ
    }

    #[test]
    fn invalid_utf8_is_broken() {
        // Shift_JIS の「あ」(0x82 0xA0)
        let d = decode(&[b'a', 0x82, 0xA0]);
        assert!(d.broken);
        assert!(d.text.contains('\u{fffd}'));
    }

    #[test]
    fn real_replacement_char_is_not_broken() {
        let d = decode("a\u{fffd}b".as_bytes());
        assert!(!d.broken);
    }

    #[test]
    fn encode_restores_style() {
        assert_eq!(encode("a\nb", true, true), "\u{feff}a\r\nb");
        assert_eq!(encode("a\nb", false, false), "a\nb");
        // 既に CRLF の文字が混ざっていても \r\r\n にしない
        assert_eq!(encode("a\r\nb", false, true), "a\r\nb");
    }

    // ---- 性質（Electron 版の test/unit/textfile.property.test.js。docs/parity-random.md） ----
    use crate::seeded::{Rng, for_each_seed};

    /// 改行・BOM・置換文字・サロゲートペア・結合文字を多めに混ぜた文字列（extra は足す部品）
    fn text_with(r: &mut Rng, extra: &[&str]) -> String {
        const BASE: &[&str] = &[
            "a", "Z", "あ", "漢", "𠮷", "🇯🇵", "e\u{301}", " ", "\t", "#", "\u{fffd}",
        ];
        (0..r.below(24))
            .map(|_| {
                if !extra.is_empty() && r.one_in(4) {
                    *r.pick(extra)
                } else {
                    *r.pick(BASE)
                }
            })
            .collect()
    }

    /// 画面で扱う形（LF のみ。\r を含まない）の本文。先頭の U+FEFF は除く
    /// （ファイルの先頭の U+FEFF は BOM とみなす決まりなので、本文の先頭に置いても読み直すと BOM として外れる）
    fn editor_text(r: &mut Rng) -> String {
        text_with(r, &["\n", "\n\n", "\u{feff}"])
            .trim_start_matches('\u{feff}')
            .to_owned()
    }

    #[test]
    fn 画面の本文は_どの形で書いても_読み直すと同じ本文に戻る() {
        for_each_seed(0, 500, |r| {
            let (text, bom, crlf) = (editor_text(r), r.one_in(2), r.one_in(2));
            let back = decode(encode(&text, bom, crlf).as_bytes()).text;
            (back == text).then_some(()).ok_or(format!(
                "{text:?}（bom {bom}・crlf {crlf}）が {back:?} になった"
            ))
        });
    }

    #[test]
    fn 改行がある本文は_書いた形も読み直すと同じになる() {
        for_each_seed(0, 500, |r| {
            let mut text = editor_text(r);
            text.push('\n');
            let (bom, crlf) = (r.one_in(2), r.one_in(2));
            let d = decode(encode(&text, bom, crlf).as_bytes());
            (d.bom == bom && d.crlf == crlf)
                .then_some(())
                .ok_or(format!(
                    "{text:?}（bom {bom}・crlf {crlf}）の形が bom {}・crlf {} になった",
                    d.bom, d.crlf
                ))
        });
    }

    #[test]
    fn 改行コードがそろったファイルは_読んで書き戻すと1バイトも変わらない() {
        for_each_seed(0, 500, |r| {
            let (text, bom, crlf) = (editor_text(r), r.one_in(2), r.one_in(2));
            let raw = format!(
                "{}{}",
                if bom { "\u{feff}" } else { "" },
                if crlf {
                    text.replace('\n', "\r\n")
                } else {
                    text
                }
            );
            let d = decode(raw.as_bytes());
            let again = encode(&d.text, d.bom, d.crlf);
            (again == raw)
                .then_some(())
                .ok_or(format!("{raw:?} が {again:?} になった"))
        });
    }

    // 編集欄は \r\n・\r・\n のどれも改行 1 つとみなす。読んだ本文に \r が残ると、編集欄で改行の数が変わる
    #[test]
    fn 読んだ本文には_cr_が残らず_改行の数はファイルと同じ() {
        let breaks = |s: &str| {
            s.replace("\r\n", "\n")
                .chars()
                .filter(|&c| c == '\n' || c == '\r')
                .count()
        };
        for_each_seed(0, 500, |r| {
            let raw = text_with(r, &["\n", "\r\n", "\r"]);
            let text = decode(raw.as_bytes()).text;
            (!text.contains('\r') && breaks(&text) == breaks(&raw))
                .then_some(())
                .ok_or(format!("{raw:?} が {text:?} になった"))
        });
    }

    #[test]
    fn 正しい_utf8_は_置換文字を含んでいても読めないとしない() {
        for_each_seed(0, 300, |r| {
            let text = text_with(r, &["\n", "\u{fffd}"]);
            (!decode(text.as_bytes()).broken)
                .then_some(())
                .ok_or(format!("{text:?} を読めないとした"))
        });
    }

    #[test]
    fn utf8_として読めないバイトが混ざれば読めないとする() {
        for_each_seed(0, 300, |r| {
            let text = text_with(r, &["\n", "\u{fffd}"]);
            let mut bytes = text.into_bytes();
            // 0xFF は UTF-8 のどこにも現れないバイト
            let at = r.below(bytes.len() + 1);
            bytes.insert(at, 0xff);
            decode(&bytes)
                .broken
                .then_some(())
                .ok_or(format!("{bytes:?} を読めるとした"))
        });
    }
}
