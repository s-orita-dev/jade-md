//! 色の計算（設定の書式の色の色選び）。HSV と RGB の行き来と、`#rrggbb` の読み書き。
//! 色は 0xRRGGBB の u32、HSV は 色相 0〜360・彩度 0〜1・明るさ 0〜1

/// 色相・彩度・明るさ
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hsv {
    pub h: f32,
    pub s: f32,
    pub v: f32,
}

/// 2 色（0xRRGGBB）の明るさの比（WCAG のコントラスト比。1〜21。Electron 版の contrast）
pub fn contrast(a: u32, b: u32) -> f32 {
    let lum = |c: u32| {
        let [_, r, g, b] = c.to_be_bytes();
        let ch = |v: u8| {
            let v = f32::from(v) / 255.0;
            if v <= 0.03928 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * ch(r) + 0.7152 * ch(g) + 0.0722 * ch(b)
    };
    let (x, y) = (lum(a), lum(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// 0xRRGGBB → HSV（灰色は色相 0）
pub fn to_hsv(rgb: u32) -> Hsv {
    let [_, r, g, b] = rgb.to_be_bytes().map(|c| f32::from(c) / 255.);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let h = if d == 0. {
        0.
    } else if max == r {
        60. * ((g - b) / d).rem_euclid(6.)
    } else if max == g {
        60. * ((b - r) / d + 2.)
    } else {
        60. * ((r - g) / d + 4.)
    };
    let s = if max == 0. { 0. } else { d / max };
    Hsv { h, s, v: max }
}

/// HSV → 0xRRGGBB（範囲の外は端に収める）
pub fn from_hsv(c: Hsv) -> u32 {
    let h = c.h.rem_euclid(360.);
    let s = c.s.clamp(0., 1.);
    let v = c.v.clamp(0., 1.);
    let k = |n: f32| {
        let k = (n + h / 60.) % 6.;
        v - v * s * k.min(4. - k).clamp(0., 1.)
    };
    let byte = |x: f32| (x * 255.).round() as u32;
    (byte(k(5.)) << 16) | (byte(k(3.)) << 8) | byte(k(1.))
}

/// `#rrggbb`（`#` は無くてもよい。前後の空白は除く）を読む。形が違えば None
pub fn parse_hex(text: &str) -> Option<u32> {
    let t = text.trim();
    let hex = t.strip_prefix('#').unwrap_or(t);
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(hex, 16).ok()
}

/// 0xRRGGBB → `#rrggbb`
pub fn to_hex(rgb: u32) -> String {
    format!("#{:06x}", rgb & 0xff_ffff)
}

/// 値の欄の形（Chromium の色選びの ⇕ で、HEX → R・G・B → H・S・L → HEX と切り替える）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Hex,
    Rgb,
    Hsl,
}

impl Format {
    /// ⇕ を押したときの次の形
    pub fn next(self) -> Format {
        match self {
            Format::Hex => Format::Rgb,
            Format::Rgb => Format::Hsl,
            Format::Hsl => Format::Hex,
        }
    }

    /// 欄の下の名前（HEX は欄 1 つ）
    pub fn labels(self) -> &'static [&'static str] {
        match self {
            Format::Hex => &["HEX"],
            Format::Rgb => &["R", "G", "B"],
            Format::Hsl => &["H", "S", "L"],
        }
    }
}

/// 色を、その形の欄の文字にする（HSL の S・L は % の数）
pub fn format_fields(format: Format, rgb: u32) -> Vec<String> {
    match format {
        Format::Hex => vec![to_hex(rgb)],
        Format::Rgb => {
            let [_, r, g, b] = rgb.to_be_bytes();
            [r, g, b].iter().map(u8::to_string).collect()
        }
        Format::Hsl => {
            let (h, s, l) = to_hsl(rgb);
            vec![
                format!("{}", h.round() as u32 % 360),
                format!("{}", (s * 100.).round()),
                format!("{}", (l * 100.).round()),
            ]
        }
    }
}

/// その形の欄の文字を読む。数でない・範囲の外の値があれば None（打っている途中は使わない）
pub fn parse_fields(format: Format, fields: &[&str]) -> Option<u32> {
    let num = |i: usize, max: f32| -> Option<f32> {
        let v: f32 = fields.get(i)?.trim().trim_end_matches('%').parse().ok()?;
        (v.is_finite() && (0. ..=max).contains(&v)).then_some(v)
    };
    match format {
        Format::Hex => parse_hex(fields.first()?),
        Format::Rgb => {
            let c = |i| num(i, 255.).map(|v| v.round() as u32);
            Some((c(0)? << 16) | (c(1)? << 8) | c(2)?)
        }
        Format::Hsl => Some(from_hsl(
            num(0, 360.)?,
            num(1, 100.)? / 100.,
            num(2, 100.)? / 100.,
        )),
    }
}

/// 0xRRGGBB → (色相 0〜360, 彩度 0〜1, 輝度 0〜1)
pub fn to_hsl(rgb: u32) -> (f32, f32, f32) {
    let Hsv { h, s, v } = to_hsv(rgb);
    let l = v * (1. - s / 2.);
    let sl = if l == 0. || l == 1. {
        0.
    } else {
        (v - l) / l.min(1. - l)
    };
    (h, sl, l)
}

/// (色相, 彩度, 輝度) → 0xRRGGBB
pub fn from_hsl(h: f32, s: f32, l: f32) -> u32 {
    let v = l + s * l.min(1. - l);
    let sv = if v == 0. { 0. } else { 2. * (1. - l / v) };
    from_hsv(Hsv { h, s: sv, v })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_round_trip() {
        for c in [0x000000, 0xffffff, 0xdb2777, 0x377dd4, 0x7f7f7f] {
            for f in [Format::Hex, Format::Rgb] {
                let t = format_fields(f, c);
                let r: Vec<&str> = t.iter().map(String::as_str).collect();
                assert_eq!(parse_fields(f, &r), Some(c), "{f:?} {c:06x}");
            }
        }
        assert_eq!(format_fields(Format::Rgb, 0x656d76), ["101", "109", "118"]);
        assert_eq!(format_fields(Format::Hsl, 0xff0000), ["0", "100", "50"]);
        assert_eq!(
            parse_fields(Format::Hsl, &["120", "100%", "50"]),
            Some(0x00ff00)
        );
        // 範囲の外・数でない・途中の値は使わない
        assert_eq!(parse_fields(Format::Rgb, &["256", "0", "0"]), None);
        assert_eq!(parse_fields(Format::Rgb, &["", "0", "0"]), None);
        assert_eq!(parse_fields(Format::Hsl, &["10", "101", "0"]), None);
        assert_eq!(Format::Hex.next().next().next(), Format::Hex);
        assert_eq!(Format::Hsl.labels(), ["H", "S", "L"]);
    }

    #[test]
    fn hsv_round_trip() {
        for c in [
            0x000000, 0xffffff, 0xff0000, 0x00ff00, 0x0000ff, 0xdb2777, 0x1f2328, 0x7f7f7f,
        ] {
            assert_eq!(from_hsv(to_hsv(c)), c, "{c:06x}");
        }
        assert_eq!(
            to_hsv(0xff0000),
            Hsv {
                h: 0.,
                s: 1.,
                v: 1.
            }
        );
        let blue = to_hsv(0x0000ff);
        assert!((blue.h - 240.).abs() < 1e-3);
        assert_eq!(
            from_hsv(Hsv {
                h: 120.,
                s: 1.,
                v: 1.
            }),
            0x00ff00
        );
        // 範囲の外は端に収める
        assert_eq!(
            from_hsv(Hsv {
                h: 360.,
                s: 2.,
                v: -1.
            }),
            0x000000
        );
    }

    #[test]
    fn hex_read_write() {
        assert_eq!(parse_hex("#DB2777"), Some(0xdb2777));
        assert_eq!(parse_hex(" db2777 "), Some(0xdb2777));
        assert_eq!(parse_hex("#abc"), None);
        assert_eq!(parse_hex("#gg0000"), None);
        assert_eq!(parse_hex(""), None);
        assert_eq!(to_hex(0x0f766e), "#0f766e");
    }
}
