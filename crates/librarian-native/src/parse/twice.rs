//! Words painted twice in one place. Some programs draw a heading once more beside
//! itself, to thicken its strokes or to give it a shadow, and some files hold the whole
//! text of a page twice. A reader sees one text.
use librarian_core::layout::{DocumentInput, Exclusion, Font, Origin, Word};
use std::collections::HashMap;

/// The edges of two copies are nearer to each other than this share of the type size.
const NEAR: f32 = 0.1;
/// A copy at this distance thickens the strokes. A nearer one is not seen, and a
/// farther one is a shadow.
const THICK: std::ops::Range<f32> = 0.005..0.05;

/// The distance of two copies, in units of the type size.
fn apart(one: &Word, two: &Word) -> Option<f32> {
    let size = one.size.max(two.size).max(1.0);
    let edges = |word: &Word| {
        let place = word.bbox;
        [place.x, place.right(), place.y, place.bottom()]
    };
    let pairs = edges(one).into_iter().zip(edges(two));
    let far = pairs.map(|(a, b)| (a - b).abs()).fold(0.0, f32::max) / size;
    let alike = one.text == two.text && (one.size - two.size).abs() <= NEAR * size;
    (alike && far < NEAR).then_some(far)
}

/// Sets the lower one of two copies apart from the text.
pub fn separate(input: &mut DocumentInput) {
    let mut heavy: HashMap<u32, u32> = HashMap::new();
    for page in &mut input.pages {
        let words = &mut page.words;
        let seen = |word: &Word| {
            word.origin == Origin::Native
                && word.excluded.is_none()
                && !word.hidden
                && word.text.contains(char::is_alphanumeric)
        };
        let mut order: Vec<usize> = (0..words.len()).filter(|at| seen(&words[*at])).collect();
        order.sort_by(|a, b| {
            let (a, b) = (&words[*a], &words[*b]);
            let line = a.bbox.y.total_cmp(&b.bbox.y);
            a.text.cmp(&b.text).then(line)
        });
        let mut copies: Vec<(usize, usize, f32)> = Vec::new();
        for (at, one) in order.iter().enumerate() {
            let own = &words[*one];
            let beside = order[at + 1..].iter().take_while(|two| {
                let other = &words[**two];
                other.text == own.text
                    && other.bbox.y - own.bbox.y < NEAR * own.size.max(other.size).max(1.0)
            });
            copies.extend(beside.filter_map(|two| {
                let far = apart(own, &words[*two])?;
                Some((*one.min(two), *one.max(two), far))
            }));
        }
        for (lower, upper, _) in &copies {
            words[*lower].excluded = Some(Exclusion::Repeated);
            words[*upper].tag = words[*upper].tag.or(words[*lower].tag);
        }
        for (_, upper, far) in copies {
            let word = &mut words[upper];
            let font = input.fonts.get(word.font as usize);
            let plain = font.filter(|font| !font.bold && word.excluded.is_none());
            let Some(plain) = plain.filter(|_| THICK.contains(&far)).cloned() else {
                continue;
            };
            word.font = *heavy.entry(word.font).or_insert_with(|| {
                input.fonts.push(Font {
                    bold: true,
                    ..plain
                });
                input.fonts.len() as u32 - 1
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use librarian_core::layout::{PageInput, Rect};

    #[test]
    fn a_word_painted_twice_is_read_once() {
        let word = |text: &str, x, y| Word {
            text: text.into(),
            size: 10.0,
            bbox: Rect::new(x, y, 20.0, 7.0),
            ..Word::default()
        };
        let words = vec![
            word("shadow", 40.9, 20.0),
            word("shadow", 40.0, 20.0),
            word("bold", 80.0, 20.0),
            word("bold", 80.2, 20.0),
            word("bold", 80.2, 20.2),
            word("again", 40.0, 40.0),
            word("that", 40.0, 60.0),
            word("that", 63.0, 60.0),
            word("0", 40.0, 80.0),
            word("0", 40.0, 81.5),
            word("again", 40.0, 40.0),
        ];
        let mut input = DocumentInput {
            format: "pdf".into(),
            fonts: vec![Font::default()],
            pages: vec![PageInput {
                words,
                ..PageInput::default()
            }],
            outline: vec![],
        };
        separate(&mut input);
        let left = input.pages[0].words.iter().enumerate();
        let left = left.filter(|(_, word)| word.excluded.is_none());
        let left: Vec<_> = left
            .map(|(at, word)| (at, input.fonts[word.font as usize].bold))
            .collect();
        let plain = |at| (at, false);
        let rest = [6, 7, 8, 9, 10].map(plain);
        assert_eq!(left[..2], [(1, false), (4, true)]);
        assert_eq!(left[2..], rest);
    }
}
