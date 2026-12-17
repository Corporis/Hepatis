//! A colour written as hex, for the swatch beside such a row: `#RGB`,
//! `#RGBA`, `#RRGGBB` or `#RRGGBBAA`, the `#` optional, nothing around it.

/// The colour `text` names, as red, green, blue and alpha.
pub fn hex(text: &str) -> Option<[u8; 4]> {
    let digits = text.strip_prefix('#').unwrap_or(text);
    if !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let value = |at: usize, len: usize| {
        let v = u8::from_str_radix(&digits[at..at + len], 16).ok()?;
        Some(if len == 1 { v * 17 } else { v })
    };
    let (len, count) = match digits.len() {
        3 => (1, 3),
        4 => (1, 4),
        6 => (2, 3),
        8 => (2, 4),
        _ => return None,
    };
    let mut rgba = [255; 4];
    for (i, slot) in rgba.iter_mut().take(count).enumerate() {
        *slot = value(i * len, len)?;
    }
    Some(rgba)
}

#[cfg(test)]
mod tests {
    use super::hex;

    #[test]
    fn every_length_reads() {
        assert_eq!(hex("#ff8000"), Some([255, 128, 0, 255]));
        assert_eq!(hex("FF800080"), Some([255, 128, 0, 128]));
        assert_eq!(hex("#f80"), Some([255, 136, 0, 255]));
        assert_eq!(hex("#f808"), Some([255, 136, 0, 136]));
    }

    #[test]
    fn anything_else_is_no_colour() {
        for text in ["", "#", "#ff", "#ff800", "#ff80001", "#gg0000", " #fff", "#fff ", "red"] {
            assert_eq!(hex(text), None, "{text:?}");
        }
    }
}
