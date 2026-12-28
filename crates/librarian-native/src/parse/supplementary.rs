//! A PDFium text page can expose one non-BMP glyph as two consecutive
//! UTF-16 units. Its text indices still count both units.
use pdfium_render::prelude::{PdfPageTextChar, PdfPageTextChars};

fn pair(high: u32, low: u32) -> Option<char> {
    if !(0xd800..=0xdbff).contains(&high) || !(0xdc00..=0xdfff).contains(&low) {
        return None;
    }
    char::from_u32(0x10000 + ((high - 0xd800) << 10) + (low - 0xdc00))
}

pub(super) fn same_glyph(
    chars: &PdfPageTextChars<'_>,
    first: &PdfPageTextChar<'_>,
    high: u32,
) -> Option<char> {
    if !(0xd800..=0xdbff).contains(&high) {
        return None;
    }
    let second = chars.get(first.index() + 1).ok()?;
    let scalar = pair(high, second.unicode_value())?;
    let bounds = first.tight_bounds().ok()?;
    let font = first.font_name();
    if first.is_generated().ok()?
        || second.is_generated().ok()?
        || bounds != second.tight_bounds().ok()?
        || bounds.width().value <= 0.0
        || bounds.height().value <= 0.0
        || !bounds.width().value.is_finite()
        || !bounds.height().value.is_finite()
        || font.is_empty()
        || font != second.font_name()
        || first.render_mode().ok()? != second.render_mode().ok()?
    {
        return None;
    }
    Some(scalar)
}

#[cfg(test)]
mod tests {
    use super::pair;

    #[test]
    fn every_supplementary_scalar_round_trips() {
        for code in 0x10000..=0x10ffff {
            let scalar = char::from_u32(code).unwrap();
            let mut buf = [0; 2];
            scalar.encode_utf16(&mut buf);
            assert_eq!(pair(u32::from(buf[0]), u32::from(buf[1])), Some(scalar));
        }
    }

    #[test]
    fn malformed_or_independent_values_do_not_pair() {
        for units in [
            (0xd800, 0x41),
            (0x42, 0xdc00),
            (0xdfff, 0xd800),
            (0xd800, 0xd800),
            (0xdc00, 0xdc00),
            (0xd800, 0x1dc00),
            (0x1d800, 0xdc00),
            (0xd800, 0xe000),
            (0, 0),
        ] {
            assert_eq!(pair(units.0, units.1), None);
        }
    }
}
