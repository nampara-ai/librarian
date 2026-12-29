//! Fonts whose letters stand for others. The file names the plain letter for them.

/// The letters of the alphabets that Unicode had before it gave the others a place.
const EARLIER: [(u32, char); 24] = [
    (0x1d455, 'ℎ'),
    (0x1d49d, 'ℬ'),
    (0x1d4a0, 'ℰ'),
    (0x1d4a1, 'ℱ'),
    (0x1d4a3, 'ℋ'),
    (0x1d4a4, 'ℐ'),
    (0x1d4a7, 'ℒ'),
    (0x1d4a8, 'ℳ'),
    (0x1d4ad, 'ℛ'),
    (0x1d4ba, 'ℯ'),
    (0x1d4bc, 'ℊ'),
    (0x1d4c4, 'ℴ'),
    (0x1d506, 'ℭ'),
    (0x1d50b, 'ℌ'),
    (0x1d50c, 'ℑ'),
    (0x1d515, 'ℜ'),
    (0x1d51d, 'ℨ'),
    (0x1d53a, 'ℂ'),
    (0x1d53f, 'ℍ'),
    (0x1d545, 'ℕ'),
    (0x1d547, 'ℙ'),
    (0x1d548, 'ℚ'),
    (0x1d549, 'ℝ'),
    (0x1d551, 'ℤ'),
];

/// Where the capital A of an alphabet of this font stands in Unicode, and whether the
/// font has its small letters.
fn alphabet(font: &str) -> Option<(u32, bool)> {
    const SCRIPT: [&str; 10] = [
        "cmsy",
        "cmbsy",
        "lmmathsymbols",
        "eusm",
        "eusb",
        "rsfs",
        "mtsy",
        "txsy",
        "pxsy",
        "texcmmathssymbols",
    ];
    const DOUBLE: [&str; 6] = ["msbm", "bbm", "bbold", "dsrom", "txsyb", "pxsyb"];
    let own = |names: &[&str]| names.iter().any(|name| font.starts_with(name));
    match () {
        () if own(&DOUBLE) => Some((0x1d538, false)),
        () if own(&SCRIPT) => Some((0x1d49c, false)),
        () if own(&["eufm"]) => Some((0x1d504, true)),
        () if own(&["eufb"]) => Some((0x1d56c, true)),
        () => None,
    }
}

/// The character that such a font draws under the code of a plain one.
pub(crate) fn drawn(font: &str, c: char) -> Option<char> {
    if !c.is_ascii_alphanumeric() {
        return None;
    }
    let font = font.rsplit('+').next().unwrap_or(font).to_ascii_lowercase();
    let (first, small) = alphabet(&font)?;
    let place = match c {
        'A'..='Z' => u32::from(c) - 0x41,
        'a'..='z' if small => u32::from(c) - 0x61 + 26,
        // The sign of an indicator function.
        '1' if font.starts_with("bb") || font.starts_with("dsrom") => return Some('𝟙'),
        _ => return None,
    };
    let code = first + place;
    let earlier = EARLIER.iter().find(|(own, _)| *own == code);
    earlier.map_or_else(|| char::from_u32(code), |(_, c)| Some(*c))
}

#[test]
fn only_fonts_of_alphabets_have_other_letters() {
    for (font, c, own) in [
        ("ABCDEF+MSBM10", 'R', Some('ℝ')),
        ("MSBM7", 'A', Some('𝔸')),
        ("CMSY10", 'L', Some('ℒ')),
        ("CMSY10", 'T', Some('𝒯')),
        ("CMSY10", 'l', None),
        ("EUFM10", 'g', Some('𝔤')),
        ("bbm12", '1', Some('𝟙')),
        ("CMR10", 'R', None),
        ("CMSS10", 'L', None),
    ] {
        assert_eq!(drawn(font, c), own, "{font} {c}");
    }
}
