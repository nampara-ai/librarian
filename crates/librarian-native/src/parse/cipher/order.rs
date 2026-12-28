//! Files that have only the numbers of the glyphs for a text. Many fonts put the
//! first glyphs in the same order, which then tells the characters.
use super::{PROVEN, program::Cage, sketch::Form, witness::formed};
use unicode_normalization::UnicodeNormalization;

/// The first glyph with a character, which is the blank.
const FIRST: u32 = 3;
pub const BLANK: char = '\u{3}';
/// What follows the keyboard in the fonts of Microsoft and Apple.
const MACINTOSH: &str = "ÄÅÇÉÑÖÜáàâäãåçéèêëíìîïñóòôöõúùûü†°¢£§•¶ß®©™´¨≠ÆØ∞±≤≥¥µ∂∑∏π∫ªºΩæø¿¡¬√ƒ≈∆«»…\u{a0}ÀÃÕŒœ–—“”‘’÷◊ÿŸ⁄¤‹›ﬁﬂ‡·‚„‰ÂÊÁËÈÍÎÏÌÓÔ\u{f8ff}ÒÚÛÙıˆ˜¯˘˙˚¸˝˛ˇŁłŠšŽž¦ÐðÝýÞþ−×¹²³½¼¾₣ĞğİŞşĆćČčđ";

/// How the glyphs after the keyboard are ordered.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Order {
    Macintosh,
    Latin,
    /// Latin without the blank and the soft hyphen.
    Printed,
}

impl Order {
    fn read(self, number: u32) -> Option<char> {
        let at = number.checked_sub(FIRST)?;
        let Some(more) = at.checked_sub(95) else {
            return char::from_u32(0x20 + at);
        };
        match self {
            Self::Macintosh => MACINTOSH.chars().nth(more as usize),
            Self::Latin => (more < 0x60).then(|| char::from_u32(0xa0 + more))?,
            Self::Printed => {
                (more < 0x5e).then(|| char::from_u32(0xa1 + more + u32::from(more > 11)))?
            }
        }
    }
}

/// A glyph of which the file has only the number.
pub struct Numbered {
    pub number: u32,
    pub form: Form,
    pub cage: Cage,
}

/// Whether a letter reaches below the line as it does in nearly every typeface.
fn placed(c: char, [_, low, _, _]: Cage) -> Option<bool> {
    match c {
        'g' | 'j' | 'p' | 'q' | 'y' => Some(low < -0.1),
        'a'..='e' | 'i' | 'l'..='o' | 'r'..='x' | 'A'..='I' | 'K'..='P' | 'R'..='Z' => {
            Some(low > -0.1)
        }
        _ => None,
    }
}

/// How many of the glyphs can be checked against a reading, and how many are not
/// what it says.
fn weigh(seen: &[Numbered], read: impl Fn(u32) -> Option<char>) -> (usize, usize) {
    let verdicts = seen.iter().filter_map(|glyph| {
        let c = read(glyph.number)?;
        let known = [formed(c, glyph.form), placed(c, glyph.cage)];
        let known = known.into_iter().flatten();
        known.reduce(|a, b| a && b)
    });
    verdicts.fold((0, 0), |(asked, wrong), good| {
        (asked + 1, wrong + usize::from(!good))
    })
}

/// Whether the drawings are those of the characters that a font has for them.
pub fn borne(seen: &[Numbered], read: impl Fn(u32) -> Option<char>) -> bool {
    let (asked, wrong) = weigh(seen, |number| read(number)?.to_string().nfkc().next());
    wrong * 5 <= asked
}

/// Whether the numbers themselves are no characters of the text.
pub fn garbled(seen: &[Numbered]) -> bool {
    let (asked, wrong) = weigh(seen, char::from_u32);
    asked >= PROVEN && wrong * 3 >= asked
}

/// The orders that every glyph fits.
pub fn fitting(seen: &[Numbered]) -> Vec<Order> {
    let mut orders = vec![Order::Macintosh, Order::Latin, Order::Printed];
    orders.retain(|order| {
        let (asked, wrong) = weigh(seen, |number| order.read(number));
        asked >= PROVEN && wrong == 0
    });
    orders
}

/// The character of a glyph, if all these orders have the same.
pub fn read(orders: &[Order], number: u32) -> Option<char> {
    let (first, others) = orders.split_first()?;
    let c = first.read(number)?;
    let same = others.iter().all(|other| other.read(number) == Some(c));
    (same && !super::lost(c)).then_some(c)
}

#[test]
fn the_order_of_glyphs_tells_their_characters() {
    let glyph = |number, parts, holes, low| Numbered {
        number,
        form: Form { parts, holes },
        cage: [0.0, low, 0.5, 0.5],
    };
    // "provides", as glyphs 83, 85, 82, 89, 76, 71, 72 and 86.
    let mut seen = vec![
        glyph(83, 1, 1, -0.2),
        glyph(85, 1, 0, 0.0),
        glyph(82, 1, 1, 0.0),
        glyph(89, 1, 0, 0.0),
        glyph(76, 2, 0, 0.0),
        glyph(71, 1, 1, 0.0),
        glyph(72, 1, 1, 0.0),
        glyph(86, 1, 0, 0.0),
    ];
    assert!(garbled(&seen));
    let text = |orders: &[Order], numbers: &[u32]| -> String {
        let read = numbers.iter().map(|n| read(orders, *n));
        read.map(|c| c.unwrap_or('?')).collect()
    };
    let orders = fitting(&seen);
    assert_eq!(text(&orders, &[83, 72, 85, 129]), "per?");
    // The next letter has a body and two dots, as only one of the orders says.
    seen.push(glyph(129, 3, 0, 0.0));
    assert_eq!(fitting(&seen), [Order::Macintosh]);
    assert_eq!(text(&fitting(&seen), &[129]), "ü");
    seen.push(glyph(91, 2, 1, 0.0));
    assert!(fitting(&seen).is_empty());
}
