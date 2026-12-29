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

/// The word without the signs around it, such as quotation marks.
fn core(word: &Word) -> &str {
    word.text.trim_matches(|c: char| !c.is_alphanumeric())
}

/// The distance of two copies, in units of the type size. One copy may lack the
/// signs that the other has before or behind the word.
fn apart(one: &Word, two: &Word) -> Option<f32> {
    let size = one.size.max(two.size).max(1.0);
    let (own, other) = (one.bbox, two.bbox);
    let signs = |word: &Word| {
        let at = word.text.find(core(word)).unwrap_or(0);
        (at, word.text.len() - at - core(word).len())
    };
    let (first, second) = (signs(one), signs(two));
    let edge = |length: (usize, usize), step: f32| match length.0.cmp(&length.1) {
        std::cmp::Ordering::Equal => step.abs(),
        // The edge of the word with more signs lies farther out.
        std::cmp::Ordering::Greater => step.max(0.0),
        std::cmp::Ordering::Less => (-step).max(0.0),
    };
    let far = [
        edge((first.0, second.0), own.x - other.x),
        edge((first.1, second.1), other.right() - own.right()),
    ];
    let level = match one.text == two.text {
        true => (own.y - other.y)
            .abs()
            .max((own.bottom() - other.bottom()).abs()),
        false => (one.baseline - two.baseline).abs(),
    };
    let far = far.into_iter().fold(level, f32::max) / size;
    let rightward = |word: &Word| {
        let leftward = |c: char| librarian_core::layout::bidi::kind(c).right_to_left();
        !word.rotated && !word.text.contains(leftward)
    };
    // Signs on different sides leave both edges open.
    let covers = own.overlap_x(&other) >= 0.5 * own.w.min(other.w);
    let alike = core(one) == core(two)
        && covers
        && (one.text == two.text || rightward(one))
        && (one.size - two.size).abs() <= NEAR * size;
    (alike && far < NEAR).then_some(far)
}

/// Sets the lower one of two copies apart from the text.
pub fn separate(input: &mut DocumentInput) {
    let mut heavy = HashMap::new();
    for page in &mut input.pages {
        copies(&mut page.words, &mut input.fonts, &mut heavy);
    }
}

/// The same for the words of one page. `heavy` keeps the bold twin of each font.
pub fn copies(words: &mut [Word], fonts: &mut Vec<Font>, heavy: &mut HashMap<u32, u32>) {
    let seen = |word: &Word| {
        word.origin == Origin::Native
            && word.excluded.is_none()
            && !word.hidden
            && word.text.contains(char::is_alphanumeric)
    };
    let mut order: Vec<usize> = (0..words.len()).filter(|at| seen(&words[*at])).collect();
    order.sort_by(|a, b| {
        let (a, b) = (&words[*a], &words[*b]);
        let line = a.baseline.total_cmp(&b.baseline);
        core(a).cmp(core(b)).then(line)
    });
    let mut copies: Vec<(usize, usize, f32)> = Vec::new();
    for (at, one) in order.iter().enumerate() {
        let own = &words[*one];
        let beside = order[at + 1..].iter().take_while(|two| {
            let other = &words[**two];
            core(other) == core(own)
                && other.baseline - own.baseline < NEAR * own.size.max(other.size).max(1.0)
        });
        copies.extend(beside.filter_map(|two| {
            let far = apart(own, &words[*two])?;
            let order = |at: &usize| (words[*at].text.len(), *at);
            let (lower, upper) = match order(one) < order(two) {
                true => (*one, *two),
                false => (*two, *one),
            };
            Some((lower, upper, far))
        }));
    }
    for (lower, upper, _) in &copies {
        words[*lower].excluded = Some(Exclusion::Repeated);
        words[*upper].tag = words[*upper].tag.or(words[*lower].tag);
    }
    for (_, upper, far) in copies {
        let word = &mut words[upper];
        let font = fonts.get(word.font as usize);
        let plain = font.filter(|font| !font.bold && word.excluded.is_none());
        let Some(plain) = plain.filter(|_| THICK.contains(&far)).cloned() else {
            continue;
        };
        word.font = *heavy.entry(word.font).or_insert_with(|| {
            fonts.push(Font {
                bold: true,
                ..plain
            });
            fonts.len() as u32 - 1
        });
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
            baseline: y + 7.0,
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
            word("(term", 40.0, 70.0),
            word("term,", 90.0, 70.0),
            word("0", 40.0, 80.0),
            word("0", 40.0, 81.5),
            word("again", 40.0, 40.0),
            word("\u{201e}title", 40.0, 95.0),
            word("title", 40.9, 95.0),
            word("(3)", 40.0, 99.0),
            word("3", 70.0, 99.0),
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
        let rest = [6, 7, 8, 9, 10, 11, 12, 13, 15, 16].map(plain);
        assert_eq!(left[..2], [(1, false), (4, true)]);
        assert_eq!(left[2..], rest);
    }
}
