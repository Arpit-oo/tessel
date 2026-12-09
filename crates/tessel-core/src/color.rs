//! Colour maths on `#rrggbb` strings: WCAG luminance and contrast, mixing. Mirrors the client's
//! lib/theme.ts helpers (`parseHex`, `luminance`, `contrast`, `mixHex`).

/// `#rgb`, `#rrggbb` or `#rrggbbaa` (alpha ignored) as RGB; `None` for anything else.
pub fn parse_hex(c: &str) -> Option<[u8; 3]> {
    let h = c.strip_prefix('#')?;
    if !h.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let full: String = match h.len() {
        3 | 4 => h[..3].chars().flat_map(|c| [c, c]).collect(),
        6 | 8 => h[..6].to_string(),
        _ => return None,
    };
    let byte = |i: usize| u8::from_str_radix(&full[i..i + 2], 16).ok();
    Some([byte(0)?, byte(2)?, byte(4)?])
}

/// Lower-case `#rrggbb`.
pub fn to_hex([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// A colour normalised to lower-case `#rrggbb` (alpha dropped), or `None` if unparseable.
pub fn normalize(c: &str) -> Option<String> {
    parse_hex(c).map(to_hex)
}

/// WCAG relative luminance (0..1); unparseable colours count as black.
pub fn luminance(c: &str) -> f64 {
    let Some(rgb) = parse_hex(c) else { return 0.0 };
    let lin = |v: u8| {
        let c = v as f64 / 255.0;
        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * lin(rgb[0]) + 0.7152 * lin(rgb[1]) + 0.0722 * lin(rgb[2])
}

/// WCAG contrast ratio between two colours (1..21).
pub fn contrast(a: &str, b: &str) -> f64 {
    let (x, y) = (luminance(a), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// Mix `a` towards `b` by `t` (0 = `a`, 1 = `b`).
pub fn mix(a: &str, b: &str, t: f64) -> String {
    let x = parse_hex(a).unwrap_or([0, 0, 0]);
    let y = parse_hex(b).unwrap_or([0, 0, 0]);
    let t = t.clamp(0.0, 1.0);
    let ch = |i: usize| (x[i] as f64 + (y[i] as f64 - x[i] as f64) * t).round() as u8;
    to_hex([ch(0), ch(1), ch(2)])
}

/// Light enough to carry dark text (the client's `isLightColor`: luminance > 0.4).
pub fn is_light(c: &str) -> bool {
    luminance(c) > 0.4
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_normalises() {
        assert_eq!(normalize("#ABC"), Some("#aabbcc".into()));
        assert_eq!(normalize("#7AA2F7"), Some("#7aa2f7".into()));
        assert_eq!(normalize("#7aa2f7cc"), Some("#7aa2f7".into()));
        assert_eq!(normalize("rgba(0,0,0,1)"), None);
        assert_eq!(normalize("#12345"), None);
    }

    #[test]
    fn contrast_matches_wcag() {
        assert!((contrast("#000000", "#ffffff") - 21.0).abs() < 1e-9);
        assert!((contrast("#777777", "#777777") - 1.0).abs() < 1e-9);
        assert_eq!(mix("#000000", "#ffffff", 0.5), "#808080");
        assert!(is_light("#ffffff") && !is_light("#1a1b26"));
    }
}
