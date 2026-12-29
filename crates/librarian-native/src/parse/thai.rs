//! Thai and Lao set vowels and tone marks over and under a letter. Many files, above
//! all those of Word, store such a mark behind a later letter than the one it stands
//! over, and the gap to the next letter then reads as a blank.
use librarian_core::layout::Rect;
use std::collections::HashMap;

/// So many characters away a mark is stored from its letter.
const REACH: usize = 8;

/// A character of the page as it was read.
pub struct Glyph {
    pub index: usize,
    pub text: char,
    pub bounds: Option<Rect>,
    /// The height of the line on which it is set.
    pub level: f32,
}

/// The place in the table of its script. The two tables have the same order.
fn place(c: char) -> Option<u32> {
    let code = u32::from(c);
    (0xe00..0xf00).contains(&code).then_some(code % 0x80)
}

pub fn mark(c: char) -> bool {
    place(c).is_some_and(|at| matches!(at, 0x31 | 0x34..=0x3c | 0x47..=0x4e))
}

fn consonant(c: char) -> bool {
    place(c).is_some_and(|at| matches!(at, 0x01..=0x2e))
}

fn tone(c: char) -> bool {
    place(c).is_some_and(|at| matches!(at, 0x48..=0x4c))
}

/// The ring of the vowel am, which is a letter of its own with the long a behind it.
fn ring(c: char) -> bool {
    place(c) == Some(0x4d)
}

/// The vowel am in place of the long a.
fn am(c: char) -> Option<char> {
    let long = place(c) == Some(0x32);
    long.then(|| char::from_u32(u32::from(c) + 1))?
}

/// The long a in place of the vowel am, when the glyph has no ring over its stroke.
/// Word sets that vowel as two glyphs, and some of its files give the second, which is
/// the long a, the code of the whole vowel wherever it stands.
fn stroke(glyphs: &[Glyph], at: usize) -> Option<char> {
    let glyph = &glyphs[at];
    let own = glyph.bounds.filter(|_| place(glyph.text) == Some(0x33))?;
    let near = &glyphs[at.saturating_sub(REACH)..glyphs.len().min(at + REACH + 1)];
    let beside = near.iter().filter(|other| consonant(other.text));
    let beside = beside.filter(|other| (other.level - glyph.level).abs() < 0.5 * own.h);
    // Some consonants have a tail that rises as high as the ring.
    let top = beside.filter_map(|other| other.bounds).map(|r| r.y);
    let top = top.max_by(f32::total_cmp)?;
    (own.y > top - 0.15 * own.h).then(|| char::from_u32(u32::from(glyph.text) - 1))?
}

/// The glyphs of a page that read otherwise when every mark follows its letter.
pub fn spoken(glyphs: impl Iterator<Item = Glyph>) -> HashMap<usize, String> {
    let mut glyphs: Vec<Glyph> = glyphs.collect();
    let stored: Vec<char> = glyphs.iter().map(|glyph| glyph.text).collect();
    for at in 0..glyphs.len() {
        if let Some(long) = stroke(&glyphs, at) {
            glyphs[at].text = long;
        }
    }
    let blank = |at: usize| glyphs[at].text.is_whitespace();
    let ink = |at: usize| glyphs[at].bounds.filter(|r| r.w > 0.0 && r.h > 0.0);
    let letter = |at: usize| !blank(at) && !mark(glyphs[at].text);
    let near = |at: usize| at.saturating_sub(REACH)..glyphs.len().min(at + REACH + 1);
    let before = |at: usize| {
        near(at)
            .take_while(|own| *own < at)
            .filter(|at| letter(*at))
            .last()
    };
    let after = |at: usize| near(at).skip_while(|own| *own <= at).find(|at| letter(*at));
    // The box is wider for a letter that the mark follows already, above all to the
    // right, where a slanting type sets the marks.
    let carries = |at: usize, mark: usize, (left, right): (f32, f32)| {
        let (Some(own), Some(set)) = (ink(at), ink(mark)) else {
            return false;
        };
        consonant(glyphs[at].text)
            && (glyphs[at].level - glyphs[mark].level).abs() < 0.5 * own.h
            && (own.x - left * own.h..=own.right() + right * own.h).contains(&set.cx())
    };
    let mut texts: Vec<String> = glyphs.iter().map(|glyph| glyph.text.into()).collect();
    let mut carried: HashMap<usize, Vec<usize>> = HashMap::new();
    for at in (0..glyphs.len()).filter(|at| mark(glyphs[*at].text)) {
        let own = before(at).filter(|own| carries(*own, at, (0.15, 0.3)));
        let own = own.or_else(|| {
            let end = ink(at)?.right();
            let far = |own: usize| ink(own).map_or(f32::MAX, |r| (r.right() - end).abs());
            let others = near(at).filter(|own| carries(*own, at, (0.05, 0.05)));
            others.min_by(|a, b| far(*a).total_cmp(&far(*b)))
        });
        if let Some(own) = own {
            carried.entry(own).or_default().push(at);
        }
    }
    for (own, mut marks) in carried {
        marks.sort_by_key(|at| tone(glyphs[*at].text));
        // Together with the long a behind it, the ring is another vowel.
        let next = marks.last().and_then(|last| after(own.max(*last)));
        let vowel = next.and_then(|next| Some((next, am(glyphs[next].text)?)));
        let vowel = vowel.filter(|_| marks.iter().any(|at| ring(glyphs[*at].text)));
        let mut places = marks.iter().zip(own + 1..);
        if vowel.is_none() && places.all(|(at, place)| *at == place) {
            continue;
        }
        for at in &marks {
            texts[*at].clear();
        }
        if let Some((next, vowel)) = vowel {
            marks.retain(|at| !ring(glyphs[*at].text));
            texts[next] = vowel.into();
        }
        texts[own].extend(marks.iter().map(|at| glyphs[*at].text));
    }
    for at in (0..glyphs.len()).filter(|at| blank(*at)) {
        let (Some(last), Some(next)) = (before(at), after(at)) else {
            continue;
        };
        let (Some(left), Some(right)) = (ink(last), ink(next)) else {
            continue;
        };
        let ours = |at: usize| place(glyphs[at].text).is_some();
        let level = (glyphs[last].level - glyphs[next].level).abs() < 0.5 * left.h;
        if !level || !ours(last) || !ours(next) || right.x < left.x {
            continue;
        }
        if let Some(drawn) = ink(at) {
            // Some fonts have the ring under the code of the blank.
            let small = drawn.w.max(drawn.h) < 0.6 * left.h && drawn.w.min(drawn.h) > 0.1 * left.h;
            if let (true, true, Some(vowel)) = (small, next == at + 1, am(glyphs[next].text))
                && consonant(glyphs[last].text)
                && drawn.bottom() < left.y + 0.2 * left.h
            {
                texts[at].clear();
                texts[next] = vowel.into();
            }
            continue;
        }
        let beside = [at.checked_sub(1), Some(at + 1)].into_iter().flatten();
        let beside = beside.filter_map(|at| glyphs.get(at));
        if { beside }.any(|glyph| mark(glyph.text)) && right.x - left.right() < 0.3 * left.h {
            texts[at].clear();
        }
    }
    let read = glyphs.iter().zip(stored).zip(texts);
    let changed = read.filter(|((_, stored), text)| !text.chars().eq([*stored]));
    changed
        .map(|((glyph, _), text)| (glyph.index, text))
        .collect()
}

#[test]
fn a_mark_follows_the_letter_that_it_stands_over() {
    // Each letter is ten wide. A mark is drawn over the letter with its number.
    let read = |stored: &[(char, f32)]| {
        let glyphs = || {
            stored.iter().enumerate().map(|(index, &(text, at))| Glyph {
                index,
                text,
                bounds: Some(match text {
                    _ if mark(text) => Rect::new(10.0 * at + 2.0, -5.0, 6.0, 4.0),
                    ' ' if at < 0.0 => Rect::new(10.0 * -at + 7.0, -4.0, 3.0, 3.0),
                    ' ' => Rect::new(10.0 * at, 0.0, 0.0, 0.0),
                    'ำ' if at < 0.0 => Rect::new(-10.0 * at, -5.0, 9.0, 15.0),
                    _ => Rect::new(10.0 * at, 0.0, 9.0, 10.0),
                }),
                level: 10.0,
            })
        };
        let better = spoken(glyphs());
        let sound = stored.iter().map(|(c, _)| *c).eq("ที่น".chars());
        assert!(!sound || better.is_empty());
        let texts = glyphs().map(|g| better.get(&g.index).cloned().unwrap_or(g.text.into()));
        texts.collect::<String>()
    };
    let life = [('ช', 0.0), ('ว', 1.0), ('ี', 0.0), ('ต', 2.0), ('ิ', 1.0)];
    assert_eq!(read(&life), "ชีวิต");
    let such = [('ย', 0.0), ('า', 1.0), ('่', 0.0), (' ', 2.0), ('ง', 2.0)];
    assert_eq!(read(&such), "ย่าง");
    let apart = [('ท', 0.0), ('ี', 0.0), ('่', 0.0), (' ', 1.0), ('น', 1.8)];
    assert_eq!(read(&apart), "ที่ น");
    let water = [('น', 0.0), ('ํ', 0.0), ('้', 0.0), ('า', 1.0)];
    assert_eq!(read(&water), "น้ำ");
    let word = [('ค', 0.0), (' ', -0.1), ('า', 1.0)];
    assert_eq!(read(&word), "คำ");
    let stroke = [
        ('ก', 0.0),
        ('ำ', 1.0),
        ('ร', 2.0),
        ('ค', 3.0),
        (' ', -3.1),
        ('ำ', 4.0),
    ];
    assert_eq!(read(&stroke), "การคำ");
    assert_eq!(read(&[('ค', 0.0), ('ำ', -1.0)]), "คำ");
    let lao = [('ກ', 0.0), ('ນ', 1.0), ('ິ', 0.0)];
    assert_eq!(read(&lao), "ກິນ");
    // The mark of a slanting type stands beside its letter.
    for lean in [0.0, 0.6] {
        let sound = [('ท', 0.0), ('ี', 0.0), ('่', lean), ('น', 1.0)];
        assert_eq!(read(&sound), "ที่น");
    }
}
