const SYMBOL_LOW: &str = " !∀#∃%&∋()∗+,−./0123456789:;<=>?≅ΑΒΧΔΕΦΓΗΙϑΚΛΜΝΟΠΘΡΣΤΥςΩΞΨΖ[∴]⊥_‾αβχδεφγηιϕκλμνοπθρστυϖωξψζ{|}∼";
const SYMBOL_HIGH: &str =
    "€ϒ′≤⁄∞ƒ♣♦♥♠↔←↑→↓°±″≥×∝∂•÷≠≡≈…⏐⎯↵ℵℑℜ℘⊗⊕∅∩∪⊃⊇⊄⊂⊆∈∉∠∇®©™∏√⋅¬∧∨⇔⇐⇑⇒⇓◊⟨®©™∑⎛⎜⎝⎡⎢⎣⎧⎨⎩⎪";
const SYMBOL_TOP: &str = "⟩∫⌠⎮⌡⎞⎟⎠⎤⎥⎦⎫⎬⎭";
const WINGDINGS: &[(u32, char)] = &[
    (0x22, '✂'),
    (0x23, '✁'),
    (0x28, '☎'),
    (0x29, '✆'),
    (0x2a, '✉'),
    (0x36, '⌛'),
    (0x3e, '✇'),
    (0x3f, '✍'),
    (0x41, '✌'),
    (0x45, '☜'),
    (0x46, '☞'),
    (0x47, '☝'),
    (0x48, '☟'),
    (0x4a, '☺'),
    (0x4c, '☹'),
    (0x4e, '☠'),
    (0x51, '✈'),
    (0x52, '☼'),
    (0x54, '❄'),
    (0x56, '✞'),
    (0x58, '✠'),
    (0x59, '✡'),
    (0x5a, '☪'),
    (0x5b, '☯'),
    (0x5d, '☸'),
    (0x6c, '●'),
    (0x6d, '○'),
    (0x6e, '■'),
    (0x6f, '□'),
    (0x70, '□'),
    (0x71, '□'),
    (0x72, '□'),
    (0x73, '◆'),
    (0x74, '◆'),
    (0x75, '◆'),
    (0x76, '❖'),
    (0x77, '◆'),
    (0x78, '☒'),
    (0x7a, '⌘'),
    (0x80, '⓪'),
    (0x81, '①'),
    (0x82, '②'),
    (0x83, '③'),
    (0x84, '④'),
    (0x85, '⑤'),
    (0x86, '⑥'),
    (0x87, '⑦'),
    (0x88, '⑧'),
    (0x89, '⑨'),
    (0x8a, '⑩'),
    (0x8b, '⓿'),
    (0x8c, '❶'),
    (0x8d, '❷'),
    (0x8e, '❸'),
    (0x8f, '❹'),
    (0x90, '❺'),
    (0x91, '❻'),
    (0x92, '❼'),
    (0x93, '❽'),
    (0x94, '❾'),
    (0x95, '❿'),
    (0x9e, '·'),
    (0x9f, '•'),
    (0xa1, '○'),
    (0xa2, '○'),
    (0xa4, '●'),
    (0xa7, '▪'),
    (0xa8, '□'),
    (0xaa, '✦'),
    (0xab, '★'),
    (0xb5, '✪'),
    (0xb6, '✰'),
    (0xd5, '⌫'),
    (0xd6, '⌦'),
    (0xd8, '➢'),
    (0xdf, '←'),
    (0xe0, '→'),
    (0xe1, '↑'),
    (0xe2, '↓'),
    (0xe8, '➔'),
    (0xf0, '⇨'),
    (0xfb, '✗'),
    (0xfc, '✓'),
    (0xfd, '☒'),
    (0xfe, '☑'),
];

/// Adobe Glyph List 1.2 Corporate Use Area (U+F8EB..=U+F8FE) extensible
/// delimiter pieces emitted by legacy PostScript/Mac Symbol fonts.
const SYMBOL_PUA_EXT: &str = "⎛⎜⎝⎡⎢⎣⎧⎨⎩⎪⎮⎞⎟⎠⎤⎥⎦⎫⎬⎭";

pub(crate) fn private(c: char) -> bool {
    matches!(c, '\u{f020}'..='\u{f0ff}' | '\u{f8eb}'..='\u{f8fe}')
}

pub(crate) fn decoded(font: &str, c: char) -> Option<char> {
    if !private(c) {
        return None;
    }
    let name = font.to_ascii_lowercase();
    if ('\u{f8eb}'..='\u{f8fe}').contains(&c) {
        return name
            .contains("symbol")
            .then(|| SYMBOL_PUA_EXT.chars().nth((c as u32 - 0xf8eb) as usize))
            .flatten();
    }
    let code = c as u32 - 0xf000;
    if name.contains("wingdings") {
        return WINGDINGS
            .iter()
            .find(|(from, _)| *from == code)
            .map(|(_, to)| *to);
    }
    let (table, first) = match code {
        0x20..=0x7e => (SYMBOL_LOW, 0x20),
        0xa0..=0xef => (SYMBOL_HIGH, 0xa0),
        0xf1..=0xfe => (SYMBOL_TOP, 0xf1),
        _ => return None,
    };
    name.contains("symbol")
        .then(|| table.chars().nth((code - first) as usize))
        .flatten()
}

/// True for TeX math-extension fonts (OMX encoding: CMEX10, LMMathExtension, etc.).
pub(crate) fn is_math_ext_font(font: &str) -> bool {
    let base = font
        .rsplit_once('+')
        .map_or(font, |(_, rest)| rest)
        .to_ascii_lowercase();
    base.starts_with("cmex")
        || base.starts_with("lmmathextension")
        || base.starts_with("euex")
        || base.starts_with("txex")
        || base.starts_with("pxex")
}

/// Decode legacy TeX OMX math-extension codepoints into Unicode math operators,
/// radicals, and tall delimiters. Already-Unicode symbols pass through unchanged.
pub(crate) fn math_ext(font: &str, c: char) -> Option<char> {
    if !is_math_ext_font(font) {
        return None;
    }
    let mapped = match c as u32 {
        // Tall delimiters (\big, \Big, \bigg, \Bigg)
        0x00 | 0x10 | 0x12 | 0x20 => '(',
        0x01 | 0x11 | 0x13 | 0x21 => ')',
        0x02 | 0x14 | 0x22 | 0x68 => '[',
        0x03 | 0x15 | 0x23 | 0x69 => ']',
        0x04 | 0x16 | 0x24 => '⌊',
        0x05 | 0x17 | 0x25 => '⌋',
        0x06 | 0x18 | 0x26 => '⌈',
        0x07 | 0x19 | 0x27 => '⌉',
        0x08 | 0x1a | 0x28 => '{',
        0x09 | 0x1b | 0x29 => '}',
        0x0a | 0x1c | 0x2a => '⟨',
        0x0b | 0x1d | 0x2b => '⟩',
        0x0c | 0x0d => '|',
        0x0e | 0x1e | 0x2c => '/',
        0x0f | 0x1f | 0x2d => '\\',
        // TeX OMX (CMEX10). The first five text/display pairs are adjacent.
        // From the sum through logical OR the display slots are eight higher.
        0x46 | 0x47 => '⨆',
        0x48 | 0x49 => '∮',
        0x4a | 0x4b => '⨀',
        0x4c | 0x4d => '⨁',
        0x4e | 0x4f => '⨂',
        0x50 | 0x58 => '∑',
        0x51 | 0x59 => '∏',
        0x52 | 0x5a => '∫',
        0x53 | 0x5b => '⋃',
        0x54 | 0x5c => '⋂',
        0x55 | 0x5d => '⨄',
        0x56 | 0x5e => '⋀',
        0x57 | 0x5f => '⋁',
        0x60 | 0x61 => '∐',
        // Radical signs (increasing sizes)
        0x70..=0x74 => '√',
        // Horizontal brace tips (cmex10: 0x7a/0x7b down tips, 0x7c/0x7d up tips)
        0x7a | 0x7b => '⏟',
        0x7c | 0x7d => '⏞',
        _ => return None,
    };
    Some(mapped)
}

#[cfg(test)]
mod tests {
    use super::{SYMBOL_HIGH, SYMBOL_LOW, SYMBOL_TOP, decoded, math_ext};

    #[test]
    fn symbol_positions_follow_the_adobe_encoding() {
        assert_eq!(SYMBOL_LOW.chars().count(), 0x7f - 0x20);
        assert_eq!(SYMBOL_HIGH.chars().count(), 0xf0 - 0xa0);
        assert_eq!(SYMBOL_TOP.chars().count(), 0xff - 0xf1);
        for (code, expected) in [
            (0xf057, 'Ω'),
            (0xf06d, 'μ'),
            (0xf0b0, '°'),
            (0xf0b3, '≥'),
            (0xf0e5, '∑'),
            (0xf0fe, '⎭'),
        ] {
            assert_eq!(
                decoded("ABCDEF+SymbolMT", char::from_u32(code).unwrap()),
                Some(expected)
            );
        }
        assert_eq!(decoded("ArialMT", '\u{f057}'), None);
    }

    #[test]
    fn math_extension_fonts_decode_operators_radicals_and_tall_fences() {
        for (font, raw, expected) in [
            ("ABCDEF+CMEX10", 'X', '∑'),
            ("CMEX10", 'Z', '∫'),
            ("CMEX10", 'L', '⨁'),
            ("CMEX10", 'O', '⨂'),
            ("CMEX10", 'V', '⋀'),
            ("CMEX10", 'W', '⋁'),
            ("CMEX10", '^', '⋀'),
            ("CMEX10", '_', '⋁'),
            ("LMMathExtension10-Regular", 'Y', '∏'),
            ("CMEX10", 'p', '√'),
            ("CMEX10", 'r', '√'),
            ("CMEX10", '\u{12}', '('),
            ("CMEX10", '\u{13}', ')'),
            ("CMEX10", '"', '['),
            ("CMEX10", '#', ']'),
            ("CMEX10", 'z', '⏟'),
            ("CMEX10", '{', '⏟'),
            ("CMEX10", '|', '⏞'),
            ("CMEX10", '}', '⏞'),
        ] {
            assert_eq!(math_ext(font, raw), Some(expected));
        }
        assert_eq!(math_ext("CMR10", 'X'), None);
        assert_eq!(math_ext("CMEX10", '∑'), None);
    }
}
