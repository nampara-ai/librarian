//! Zero and the letter O, and one and two letters, have the same shape in many
//! typefaces. The shape alone does not decide between them.

/// The largest difference between two equal widths, in parts of the type size.
const EVEN: f32 = 0.002;
const FIGURES: usize = 3;
/// So many more letters than digits beside it speak against a well drawn digit.
const AGAINST: u32 = 3;
/// Digits stand among digits, and letters among letters: so many to one is a witness.
const AMONG: u32 = 4;

#[derive(Clone, Copy)]
pub struct Sign {
    pub read: char,
    pub sure: bool,
    /// Whether the shape alone is unmistakable for one of the two.
    pub clear: bool,
    pub advance: f32,
    /// How often a digit and how often a letter stands beside it.
    pub digits: u32,
    pub letters: u32,
}

/// Characters that are one upright stroke in many typefaces.
pub fn tall(c: char) -> bool {
    matches!(c, '1' | 'l' | 'I' | '|')
}

pub fn round(c: char) -> bool {
    matches!(c, '0' | 'o' | 'O')
}

/// Whether one of two characters is a digit and the other can pass for it.
pub fn alike(one: char, other: char) -> bool {
    (round(one) && round(other)) || (tall(one) && tall(other))
}

/// The width that all digits of the font have, if its letters have others.
pub fn figure(signs: &[Sign]) -> Option<f32> {
    let sure = signs
        .iter()
        .filter(|s| s.sure && !tall(s.read) && !round(s.read));
    let widths = |digit: bool| {
        sure.clone()
            .filter(move |s| s.read.is_ascii_digit() == digit && s.read.is_alphanumeric())
            .map(|s| s.advance)
    };
    let shared = |width: f32, digit| {
        let same = widths(digit).filter(|other| (other - width).abs() < EVEN);
        (same.count(), widths(digit).count())
    };
    let width = widths(true).max_by_key(|width| shared(*width, true).0)?;
    let (digits, all) = shared(width, true);
    let (letters, others) = shared(width, false);
    (digits >= FIGURES && 4 * digits >= 3 * all && 4 * letters < 3 * others.max(1)).then_some(width)
}

/// What a sign is that was read as one of these characters, if more than its
/// shape says so. Only a digit can be drawn so that its shape is enough: many
/// typefaces draw digits as letters, and few draw a letter as such a digit.
pub fn told(sign: Sign, figure: Option<f32>) -> Option<char> {
    let fits = figure.map(|width| (sign.advance - width).abs() < EVEN);
    let digit = if round(sign.read) { '0' } else { '1' };
    let (numeric, literal) = (sign.digits > sign.letters, sign.letters > sign.digits);
    let (most, least) = (sign.digits.max(sign.letters), sign.digits.min(sign.letters));
    let enough = most - least >= if sign.clear { 1 } else { 2 } && most >= AMONG * least;
    if sign.read.is_ascii_digit() {
        let against = literal && (!sign.clear || sign.letters - sign.digits >= AGAINST);
        let known = sign.clear || fits == Some(true) || (numeric && enough);
        return (known && !against && fits != Some(false)).then_some(digit);
    }
    match fits {
        Some(false) => (!numeric).then_some(sign.read),
        _ if !enough => None,
        _ => Some(if numeric { digit } else { sign.read }),
    }
}

#[cfg(test)]
mod tests {
    use super::{Sign, figure, told};

    fn sign(read: char, advance: f32, digits: u32, letters: u32) -> Sign {
        Sign {
            read,
            sure: true,
            clear: false,
            advance,
            digits,
            letters,
        }
    }

    #[test]
    fn a_shape_that_two_characters_share_needs_another_witness() {
        let mut font: Vec<Sign> = "2345".chars().map(|c| sign(c, 0.5, 0, 0)).collect();
        font.extend(
            "abcm"
                .chars()
                .zip([0.44, 0.5, 0.4, 0.8])
                .map(|(c, w)| sign(c, w, 0, 0)),
        );
        let width = figure(&font);
        assert_eq!(width, Some(0.5));
        let even: Vec<Sign> = "2345abcm".chars().map(|c| sign(c, 0.6, 0, 0)).collect();
        assert_eq!(figure(&even), None);
        for (read, advance, digits, letters, figure, told_as) in [
            ('0', 0.6, 1, 0, None, None),
            ('0', 0.6, 2, 0, None, Some('0')),
            ('0', 0.5, 0, 0, width, Some('0')),
            ('0', 0.7, 0, 0, width, None),
            ('0', 0.6, 0, 0, None, None),
            ('o', 0.5, 0, 0, width, None),
            ('o', 0.5, 9, 1, width, Some('0')),
            ('o', 0.5, 0, 9, width, Some('o')),
            ('O', 0.7, 0, 0, width, Some('O')),
            ('O', 0.7, 9, 0, width, None),
            ('l', 0.6, 5, 0, None, Some('1')),
            ('1', 0.6, 0, 5, None, None),
            ('l', 0.6, 0, 1, None, None),
            ('O', 0.6, 5, 3, None, None),
            ('O', 0.6, 3, 5, None, None),
            ('l', 0.6, 0, 2, None, Some('l')),
        ] {
            let sign = sign(read, advance, digits, letters);
            assert_eq!(
                told(sign, figure),
                told_as,
                "{read} {advance} {digits} {letters}"
            );
        }
        let drawn = |sign| Sign {
            clear: true,
            ..sign
        };
        assert_eq!(told(drawn(sign('1', 0.6, 0, 2)), None), Some('1'));
        assert_eq!(told(drawn(sign('1', 0.6, 0, 9)), None), None);
        assert_eq!(told(drawn(sign('o', 0.6, 0, 0)), None), None);
    }
}
