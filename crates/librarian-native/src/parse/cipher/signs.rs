//! Names of glyphs that are in no public list. The file cannot know them, so its
//! text has the bare code for them, such as `X` for the sum of a TeX document.
use super::program::{single, spelled};
use std::{collections::HashMap, sync::LazyLock};

static NAMES: LazyLock<HashMap<&str, &str>> = LazyLock::new(|| {
    let lines = include_str!("signs.txt").lines();
    lines.filter_map(|line| line.split_once(' ')).collect()
});
/// The two symbol fonts of the American Mathematical Society, `MSAM` and `MSBM`. Each
/// name has the letter of its font before it, because some have two meanings.
static SOCIETY: LazyLock<HashMap<&str, &str>> = LazyLock::new(|| {
    let lines = include_str!("ams.txt").lines();
    lines.filter_map(|line| line.split_once(' ')).collect()
});
/// TeX's codes for symbols, from 0 on.
const SYMBOLS: &str = "−·×∗÷⋄±∓⊕⊖⊗⊘⊙○◦•≍≡⊆⊇≤≥≼≽∼≈⊂⊃≪≫≺≻←→↑↓↔↗↘≃⇐⇒⇑⇓⇔↖↙∝′∞∈∋△▽\u{338}↦∀∃¬∅ℜℑ⊤⊥ℵABCDEFGHIJKLMNOPQRSTUVWXYZ∪∩⊎∧∨⊢⊣⌊⌋⌈⌉{}⟨⟩|‖↕⇕\\≀√∐∇∫⊔⊓⊑⊒§†‡¶♣♦♥♠";
/// TeX's codes for signs that grow with a formula, from 0 on.
const LARGE: &str = "()[]⌊⌋⌈⌉{}⟨⟩|‖/\\()()[]⌊⌋⌈⌉{}⟨⟩/\\()[]⌊⌋⌈⌉{}⟨⟩/\\/\\⎛⎞⎡⎤⎣⎦⎢⎥⎧⎫⎩⎭⎨⎬⎪⏐⎝⎠⎜⎟⟨⟩⊔⊔∮∮⊙⊙⊕⊕⊗⊗∑∏∫∪∩⊎∧∨∑∏∫∪∩⊎∧∨∐∐^^^~~~[]⌊⌋⌈⌉{}√√√√⎷⏐⏐‖↑↓    ⇑⇓";
/// What the symbol font of a large publisher adds to them.
const ADDED: [(&str, &str); 7] = [
    ("onequarter", "="),
    ("thorn", "+"),
    ("eth", "("),
    ("Thorn", ")"),
    ("onehalf", "["),
    ("C138", "]"),
    ("ffi", "≅"),
];
/// Signs of the Mathematical Pi fonts by the numbers that are their names.
const NUMBERED: [(u32, char); 16] = [
    (11001, '+'),
    (11002, '−'),
    (11003, '×'),
    (11005, '='),
    (11006, '±'),
    (11011, '∼'),
    (11021, '<'),
    (11022, '>'),
    (11032, '′'),
    (11034, '°'),
    (11349, '≤'),
    (11350, '≥'),
    (20849, '('),
    (20850, ')'),
    (20851, '['),
    (20852, ']'),
];

fn numbered(name: &str) -> Option<char> {
    let number: u32 = name.strip_prefix('H')?.parse().ok()?;
    let code = match number {
        // Unicode leaves a place free among the capitals.
        9001..=9017 => 0x391 + number - 9001,
        9018..=9024 => 0x3a3 + number - 9018,
        9268 => 0x3c3,
        9269 => 0x3c2,
        9251..=9275 => 0x3b1 + number - 9251,
        _ => {
            let sign = NUMBERED.iter().find(|(own, _)| *own == number);
            return sign.map(|(_, c)| *c);
        }
    };
    char::from_u32(code)
}

/// The character that some programs write into the text layer for such a name:
/// `ϭ`, which has the number 1005, for the equals sign `H11005`.
pub fn coined(name: &str) -> Option<char> {
    // Ghostscript has written this for TeX's narrow epsilon.
    if name == "epsilon1" {
        return Some('ǫ');
    }
    numbered(name)?;
    let number: u32 = name.strip_prefix('H')?.parse().ok()?;
    char::from_u32(number % 10_000)
}

/// The fonts in which a name is only TeX's code, as a number or as a character.
fn coded(name: &str, font: &str) -> Option<String> {
    let (table, whole) = match () {
        () if font.contains("TeXCMMathsSymbols") => (SYMBOLS, true),
        () if font.contains("AdvP4C4E74") => (SYMBOLS, false),
        () if font.contains("TeXCMMathsExtension") => (LARGE, true),
        () => return None,
    };
    let added = ADDED.iter().find(|(own, _)| *own == name);
    if let (SYMBOLS, true, Some((_, text))) = (table, whole, added) {
        return Some((*text).into());
    }
    let number = name.strip_prefix('C').and_then(|n| n.parse().ok());
    let code = number.or_else(|| match single(&spelled(name)?)? {
        '’' if whole => Some(0x27),
        '‘' if whole => Some(0x60),
        c => (whole && c.is_ascii()).then_some(c as usize),
    })?;
    table.chars().nth(code).map(String::from)
}

/// The text of a glyph whose name only a few fonts have.
pub fn read(name: &str, font: &str) -> Option<String> {
    const SIZES: [&str; 6] = ["bigg", "Bigg", "big", "Big", "display", "text"];
    let name = name.split('.').next()?;
    if let Some(text) = coded(name, font).or_else(|| numbered(name).map(String::from)) {
        return Some(text);
    }
    let society = ["MSAM", "MSBM"].iter().position(|own| font.contains(own));
    if let Some(at) = society {
        let name = format!("{}{name}", ["A", "B"][at]);
        if let Some(text) = SOCIETY.get(name.as_str()) {
            return Some((*text).to_owned());
        }
    }
    let known = |name: &str| NAMES.get(name).map(|text| (*text).to_owned());
    known(name).or_else(|| {
        let base = SIZES.iter().find_map(|size| name.strip_suffix(size))?;
        let own = spelled(name).is_none();
        own.then(|| known(base).or_else(|| spelled(base)))?
    })
}

#[test]
fn names_outside_the_public_lists_are_read() {
    for (font, name, text) in [
        ("CMEX10", "summationdisplay", Some("∑")),
        ("CMEX10", "parenleftbigg", Some("(")),
        ("RMTMI", "Delta1", Some("Δ")),
        ("MSAM10", "lessorequalslant", Some("⩽")),
        ("MathematicalPi-One", "H11002", Some("−")),
        ("MathematicalPi-One", "H9268", Some("σ")),
        ("MathematicalPi-One", "H9024", Some("Ω")),
        ("EEKVNO+TeXCMMathsSymbols", "C0", Some("−")),
        ("EEKVNO+TeXCMMathsSymbols", "exclam", Some("→")),
        ("EEKVNO+TeXCMMathsExtension", "X", Some("∑")),
        ("AdvP4C4E74", "C6", Some("±")),
        ("AdvP4C4E74", "exclam", None),
        ("Times-Roman", "C0", None),
        ("Times-Roman", "exclam", None),
        ("Times-Roman", "Hbar", None),
    ] {
        assert_eq!(read(name, font).as_deref(), text, "{font} {name}");
    }
    assert_eq!(coined("H11005"), Some('ϭ'));
    assert_eq!(coined("epsilon1"), Some('ǫ'));
    for (name, font, sign) in [
        ("lessorsimilar", "VQSSNW+MSAM10", "≲"),
        ("precedesorequal", "MSAM10", "≾"),
        ("precedesorequal", "MSBM10", "⪷"),
        ("epsilon1", "CMMI8", "ϵ"),
    ] {
        assert_eq!(read(name, font).as_deref(), Some(sign));
    }
    assert_eq!(read("lessorsimilar", "Times"), None);
    assert_eq!(coined("H9268"), Some('␴'));
}
