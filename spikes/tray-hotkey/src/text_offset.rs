//! UTF-8 のバイト位置と UTF-16 の位置の相互変換。
//!
//! 内部の文字列は Rust の `String`（UTF-8）で持つが、IME（Windows の TSF / IMM32）は
//! UTF-16 の位置でやりとりするため、境界で変換する。

use std::ops::Range;

/// UTF-16 の位置を UTF-8 のバイト位置に変換する。文字列の長さを超える位置は末尾に丸める。
pub fn utf16_to_utf8(text: &str, utf16_offset: usize) -> usize {
    let mut utf8 = 0;
    let mut utf16 = 0;
    for ch in text.chars() {
        if utf16 >= utf16_offset {
            break;
        }
        utf16 += ch.len_utf16();
        utf8 += ch.len_utf8();
    }
    utf8
}

/// UTF-8 のバイト位置を UTF-16 の位置に変換する。文字列の長さを超える位置は末尾に丸める。
pub fn utf8_to_utf16(text: &str, utf8_offset: usize) -> usize {
    let mut utf8 = 0;
    let mut utf16 = 0;
    for ch in text.chars() {
        if utf8 >= utf8_offset {
            break;
        }
        utf8 += ch.len_utf8();
        utf16 += ch.len_utf16();
    }
    utf16
}

pub fn range_utf16_to_utf8(text: &str, range: &Range<usize>) -> Range<usize> {
    utf16_to_utf8(text, range.start)..utf16_to_utf8(text, range.end)
}

pub fn range_utf8_to_utf16(text: &str, range: &Range<usize>) -> Range<usize> {
    utf8_to_utf16(text, range.start)..utf8_to_utf16(text, range.end)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ascii_is_identity() {
        let s = "abc";
        for i in 0..=3 {
            assert_eq!(utf16_to_utf8(s, i), i);
            assert_eq!(utf8_to_utf16(s, i), i);
        }
    }

    #[test]
    fn japanese_is_3_bytes_and_1_unit() {
        // 「日本語」: UTF-8 で各 3 バイト、UTF-16 で各 1 単位
        let s = "a日本語";
        assert_eq!(utf16_to_utf8(s, 2), 4);
        assert_eq!(utf8_to_utf16(s, 4), 2);
        assert_eq!(utf16_to_utf8(s, 4), s.len());
    }

    #[test]
    fn surrogate_pair_is_4_bytes_and_2_units() {
        // 「𠮷」は UTF-16 でサロゲートペア（2 単位）、UTF-8 で 4 バイト
        let s = "𠮷野家";
        assert_eq!(utf8_to_utf16(s, 4), 2);
        assert_eq!(utf16_to_utf8(s, 2), 4);
        assert_eq!(utf16_to_utf8(s, 3), 7);
    }

    #[test]
    fn out_of_range_is_clamped_to_end() {
        let s = "あい";
        assert_eq!(utf16_to_utf8(s, 100), s.len());
        assert_eq!(utf8_to_utf16(s, 100), 2);
    }

    #[test]
    fn ranges_round_trip() {
        let s = "x𠮷あy";
        let r8 = 1..8; // 「𠮷あ」
        let r16 = range_utf8_to_utf16(s, &r8);
        assert_eq!(r16, 1..4);
        assert_eq!(range_utf16_to_utf8(s, &r16), r8);
    }
}
