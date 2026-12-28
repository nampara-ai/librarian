//! The glyphs of Cambria Math, in which Word sets formulas. The font gives most of
//! them no character: the letters of an index, the larger brackets and roots. The
//! numbers of its glyphs are the same in all its versions and tell what they are.

/// The first glyph of a row, its character and how many follow in the order of
/// Unicode.
const ROWS: [(u16, u32, u16); 22] = [
    (4, 0x41, 26),
    (131, 0x61, 26),
    (655, 0x410, 32),
    (707, 0x430, 32),
    (882, 0x30, 10),
    (1775, 0x1d400, 104),
    (1983, 0x1d6e2, 58),
    (2157, 0x1d468, 52),
    (2209, 0x1d71c, 58),
    (2719, 0x1d6a8, 58),
    (2777, 0x1d7ce, 10),
    // The two smaller sizes, for indices and for the indices of indices.
    (2868, 0x30, 10),
    (2885, 0x41, 26),
    (2911, 0x61, 26),
    (2961, 0x3b1, 25),
    (3002, 0x1d434, 52),
    (3054, 0x1d6e2, 58),
    (3116, 0x30, 10),
    (3133, 0x41, 26),
    (3159, 0x61, 26),
    (3250, 0x1d434, 52),
    (3302, 0x1d6e2, 58),
];
/// Single glyphs and short rows in an order of their own.
const OTHERS: [(u16, &str); 50] = [
    (481, ",;:."),
    (486, "‐"),
    (488, "!"),
    (491, "?"),
    (512, "/|–"),
    (820, "_"),
    (932, "⁄"),
    (936, "%"),
    (942, "∙"),
    (953, "°"),
    (955, "∞"),
    (958, "√"),
    (962, "∏∑"),
    (1191, "\u{305}"),
    (1284, "ϕ"),
    (1314, "′"),
    (1318, "\u{20d7}"),
    (1372, "→"),
    (1436, "⇒"),
    (1482, "∀"),
    (1486, "∅"),
    (1488, "∈∉"),
    (1499, "∗"),
    (1503, "∝"),
    (1514, "∩∪∫"),
    (1668, "⋅"),
    (1710, "⋯"),
    (2267, "𝒜ℬ𝒞𝒟ℰℱ𝒢ℋℐ𝒥𝒦ℒℳ𝒩𝒪𝒫𝒬ℛ𝒮𝒯𝒰𝒱𝒲𝒳𝒴𝒵"),
    (2414, "𝔸𝔹𝔻𝔼𝔽𝔾𝕀𝕁𝕂𝕃𝕄𝕆𝕊𝕋𝕌𝕍𝕎𝕏𝕐"),
    (2878, "+−="),
    (2993, "†"),
    (2996, "<>∞≠"),
    // Without their dots, for an accent.
    (3114, "𝑖𝑗"),
    (3126, "+−="),
    (3364, "\u{305}\u{305}\u{305}"),
    (3397, "+−±×·÷∕=≠≈<>≤≥¬"),
    (3415, "⁄⁄⁄⁄{{{{}}}}[[[[]]]](((())))"),
    (3451, "⟨⟨⟨⟨⟩⟩⟩⟩⌈⌈⌈⌈⌉⌉⌉⌉⌊⌊⌊⌊⌋⌋⌋⌋"),
    (3493, "√"),
    (3495, "√√√√"),
    (3504, "∫∫∫∫∬∬∬∬∭∭∭∮∮∮"),
    (3532, "∑∑∑∑∏∏∏∏"),
    (
        3548,
        "\u{302}\u{302}\u{302}\u{302}\u{302}\u{302}\u{302}\u{302}",
    ),
    (
        3556,
        "\u{303}\u{303}\u{303}\u{303}\u{303}\u{303}\u{303}\u{303}",
    ),
    (3627, "|||‖‖‖"),
    (4593, "′′″″‴‴"),
    (4632, "\u{302}"),
    (4636, "\u{304}\u{306}"),
    (4662, "\u{307}\u{308}"),
    (4666, "(){}[]()[]{}()[]{}()[]{}"),
];
/// Of these and the glyph after each, the second comes first in Unicode.
const TURNED: [u16; 6] = [2026, 2252, 2978, 3070, 3097, 3345];
/// So many glyphs has the font at least. Files keep the numbers of those that they
/// leave out, and a font with fewer was numbered anew.
const LEAST: u16 = 4500;

/// Whether a font has these numbers.
pub fn numbered(title: &str, glyphs: u16) -> bool {
    let name = title.rsplit('+').next().unwrap_or(title);
    let name: String = name.split_whitespace().collect();
    glyphs >= LEAST && name.starts_with("CambriaMath")
}

/// The character of a glyph.
pub fn read(place: u16) -> Option<char> {
    let place = match () {
        () if TURNED.contains(&place) => place + 1,
        () if place > 0 && TURNED.contains(&(place - 1)) => place - 1,
        () => place,
    };
    let after = |first: u16| place.checked_sub(first);
    let row = ROWS.iter().find_map(|(first, code, count)| {
        let at = after(*first).filter(|at| at < count)?;
        char::from_u32(code + u32::from(at))
    });
    let row = row.map(|c| if c == '\u{1d455}' { 'ℎ' } else { c });
    row.or_else(|| {
        let mut others = OTHERS.iter();
        others.find_map(|(first, text)| text.chars().nth(usize::from(after(*first)?)))
    })
}

#[test]
fn the_glyphs_of_cambria_math_are_known_by_their_numbers() {
    assert!(numbered("BCDEEE+CambriaMath", 7614));
    assert!(numbered("ABCDEE+Cambria Math", 6991));
    assert!(!numbered("BCDEEE+CambriaMath", 60));
    assert!(!numbered("ABCDEE+Cambria", 7614));
    let text: String = [
        1827, 1853, 1860, 2026, 2027, 2869, 3036, 3437, 4667, 3404, 3533,
    ]
    .into_iter()
    .filter_map(read)
    .collect();
    assert_eq!(text, "𝐴𝑎ℎ𝜎𝜍1𝑖()=∑");
    assert_eq!([0, 1, 1900, 7000].map(read), [None; 4]);
}
