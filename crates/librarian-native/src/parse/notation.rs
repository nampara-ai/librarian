//! Signs of musical notation. The fonts of music programs draw notes, rests and clefs
//! under the codes of letters, so that a note reads as `œ` and a clef as `&`.
use librarian_core::layout::{DocumentInput, Exclusion, Font, PageInput, Rect};
use std::collections::BTreeSet;

/// Beginnings of the names of such fonts. More can follow, as in `Emmentaler-20`.
const FAMILIES: [&str; 28] = [
    "anastasia",
    "ash",
    "bravura",
    "broadwaycopyist",
    "capella",
    "chaconne",
    "emmentaler",
    "engraver",
    "feta",
    "fughetta",
    "goldenage",
    "gonville",
    "helsinki",
    "inkpen2",
    "jazz",
    "leland",
    "maestro",
    "mscore",
    "musicalsymbols",
    "norfolk",
    "november",
    "opus",
    "petaluma",
    "petrucci",
    "pori",
    "reprise",
    "sonata",
    "toccata",
];
/// Fonts of the same programs for words and for the names of chords.
const WRITTEN: [&str; 5] = ["text", "chord", "cord", "roman", "script"];
/// So many signs on a page make the lines around them those of staves.
const SCORE: usize = 12;

fn named(font: &Font) -> bool {
    let name = font.name.rsplit('+').next().unwrap_or_default();
    let name: String = name
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect();
    FAMILIES.iter().any(|family| name.starts_with(family))
        && !WRITTEN.iter().any(|kind| name.contains(kind))
}

/// Three letters in a row that are not the same. Signs stand alone or repeat.
fn spelled(text: &str) -> bool {
    text.split(|c: char| !c.is_alphabetic())
        .any(|run| run.chars().collect::<BTreeSet<_>>().len() > 2)
}

/// Nothing but the codes that these fonts share for notes, stems, rests and accidentals.
/// The heads of notes have the codes CF and FA, which are `œ` and `˙` in the character
/// set of the Macintosh. Some files keep them in the private-use area.
fn notes(text: &str) -> bool {
    let head = |c: char| "œ˙«»ˆŒ\u{f0cf}\u{f0fa}".contains(c);
    let other = |c: char| "wbn#&?.‰∑≈ÓJj_”“".contains(c) || ('\u{f021}'..='\u{f0ff}').contains(&c);
    text.chars().any(head) && text.chars().all(|c| head(c) || other(c))
}

/// Sets the signs of notation apart from the text, and takes the lines of the staves out
/// of the rules, from which tables are built.
pub fn separate(input: &mut DocumentInput) {
    let mut counts = vec![[0usize; 3]; input.fonts.len()];
    for word in input.pages.iter().flat_map(|page| &page.words) {
        if let Some([all, words, signs]) = counts.get_mut(word.font as usize) {
            *all += 1;
            *words += usize::from(spelled(&word.text));
            *signs += usize::from(notes(&word.text));
        }
    }
    let music = input.fonts.iter().zip(counts);
    let music = music.map(|(font, [all, words, signs])| {
        let known = named(font) && words * 10 <= all;
        known || all >= 40 && signs * 5 >= all * 2
    });
    let music: Vec<bool> = music.collect();
    if !music.contains(&true) {
        return;
    }
    for page in &mut input.pages {
        let mut signs = Vec::new();
        for word in &mut page.words {
            if word.excluded.is_none() && music.get(word.font as usize) == Some(&true) {
                word.excluded = Some(Exclusion::Notation);
                signs.push((word.bbox, 0.5 * word.size));
            }
        }
        if signs.len() >= SCORE {
            clear(page, &signs);
        }
    }
}

fn clear(page: &mut PageInput, signs: &[(Rect, f32)]) {
    page.rules.retain(|rule| {
        !signs.iter().any(|(sign, near)| {
            rule.x <= sign.right() + near
                && sign.x <= rule.right() + near
                && rule.y <= sign.bottom() + near
                && sign.y <= rule.bottom() + near
        })
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use librarian_core::layout::Word;

    #[test]
    fn notes_are_no_text_and_staves_are_no_table() {
        let font = |name: &str| Font {
            name: name.into(),
            ..Font::default()
        };
        let word = |text: &str, font, x, y| Word {
            text: text.into(),
            font,
            size: 20.0,
            bbox: Rect::new(x, y, 8.0, 8.0),
            ..Word::default()
        };
        let mut words: Vec<Word> = (0..12)
            .map(|at| word("œ", 0, 40.0 + 30.0 * at as f32, 110.0))
            .collect();
        words.push(word("Alleluia", 1, 40.0, 150.0));
        words.push(word("mezzo", 2, 40.0, 90.0));
        words.push(word("Sonata", 3, 40.0, 300.0));
        let staff = (0..5).map(|at| Rect::new(30.0, 104.0 + 5.0 * at as f32, 400.0, 0.0));
        let below = Rect::new(30.0, 320.0, 400.0, 0.0);
        let mut input = DocumentInput {
            format: "pdf".into(),
            fonts: ["ABCDEF+Maestro", "Times", "MaestroText", "Sonata-Serial"]
                .map(font)
                .to_vec(),
            pages: vec![PageInput {
                words,
                rules: staff.chain([below]).collect(),
                ..PageInput::default()
            }],
            outline: vec![],
        };
        separate(&mut input);
        let page = &input.pages[0];
        let left = page.words.iter().filter(|word| word.excluded.is_none());
        let left: Vec<&str> = left.map(|word| word.text.as_str()).collect();
        assert_eq!(left, ["Alleluia", "mezzo", "Sonata"]);
        assert_eq!(page.rules, [below]);
    }
}
