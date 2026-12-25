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

pub(crate) fn private(c: char) -> bool {
    matches!(c, '\u{f020}'..='\u{f0ff}')
}

pub(crate) fn decoded(font: &str, c: char) -> Option<char> {
    if !private(c) {
        return None;
    }
    let code = c as u32 - 0xf000;
    let name = font.to_ascii_lowercase();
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

#[cfg(test)]
mod tests {
    use super::{SYMBOL_HIGH, SYMBOL_LOW, SYMBOL_TOP, decoded};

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
}
