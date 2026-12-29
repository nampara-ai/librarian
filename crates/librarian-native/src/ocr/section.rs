//! The sign of a section. It is rare in what a recognizer learns from, so that a poor
//! print of it is read as a letter or as an amount, with the sign as a lesser choice.

/// The least share of the sign that counts as seen.
const SEEN: f32 = 1e-3;

fn alike(c: char) -> bool {
    matches!(c, '§' | 'S' | 's' | '$' | '&' | '8' | '5' | '3' | '6')
}

/// Whether the text ends with the name of the United States Code or of the Code of
/// Federal Regulations.
fn code(text: &[char]) -> bool {
    let mut letters = text.iter().rev().filter(|c| !matches!(c, '.' | ' '));
    let last: Vec<char> = letters.by_ref().take(4).copied().collect();
    let parted = |after: usize| !last.get(after).is_some_and(|c| c.is_alphabetic());
    match last.as_slice() {
        ['C', 'S', 'U', ..] | ['R', 'F', 'C', ..] => parted(3),
        ['A' | 'S', 'C', 'S', 'U'] => !letters.next().is_some_and(|c| c.is_alphabetic()),
        _ => false,
    }
}

/// The places of a line where a citation has the sign of a section, though they were
/// read as something else. `line` has the letters with the share of the sign at their places.
pub fn signs(line: &[(char, f32)]) -> Vec<usize> {
    let mut text: Vec<char> = line.iter().map(|(c, _)| *c).collect();
    let mut found = Vec::new();
    for at in 0..line.len() {
        let (read, share) = line[at];
        if read == '§' || !alike(read) || share < SEEN {
            continue;
        }
        let mut after = text[at + 1..].iter().copied().filter(|c| *c != ' ');
        let next = after.next();
        let numbered = |c: Option<char>| c.is_some_and(|c| c.is_ascii_digit());
        // Of two signs, the second stands before the number.
        let number = numbered(next) || next.is_some_and(alike) && numbered(after.next());
        // A digit that touches the next one belongs to the number.
        let whole = read.is_ascii_digit() && text.get(at + 1) != Some(&' ');
        let before = match &text[..at] {
            [before @ .., '§'] => before,
            before => before,
        };
        let apart = text[..at].last().is_some_and(|c| !c.is_alphabetic());
        if number && apart && !whole && code(before) {
            text[at] = '§';
            found.push(at);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(line: &str, share: f32) -> String {
        let mut text: Vec<char> = line.chars().collect();
        let line: Vec<_> = text.iter().map(|c| (*c, share)).collect();
        for at in signs(&line) {
            text[at] = '§';
        }
        text.into_iter().collect()
    }

    #[test]
    fn a_citation_has_the_sign_of_a_section_and_an_amount_has_not() {
        assert_eq!(read("18 U.S.C. S 371 (a)", 0.01), "18 U.S.C. § 371 (a)");
        assert_eq!(read("18 U.S.C. $ 1341", 0.01), "18 U.S.C. § 1341");
        assert_eq!(read("18 U.S.C. 8 1341", 0.01), "18 U.S.C. § 1341");
        assert_eq!(read("17 C.F.R. SS 210, 229", 0.01), "17 C.F.R. §§ 210, 229");
        // What the recognizer did not see is not written.
        assert_eq!(read("18 U.S.C. S 371", 0.0), "18 U.S.C. S 371");
        for text in [
            "18 U.S.C. 8341",
            "a sum of $ 1341",
            "Penal Law S 131",
            "18 USCS 12",
        ] {
            assert_eq!(read(text, 0.01), text);
        }
    }
}
