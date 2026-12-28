//! The scripts of India draw some vowel signs before the consonant that they follow
//! in speech, and an r before a consonant above the letter after it. Files should
//! store the order of speech. Some store the order of drawing.
use librarian_core::layout::Rect;
use std::collections::HashMap;

/// A character of the page as it was read, and the box of its glyph.
pub struct Glyph {
    pub index: usize,
    pub text: String,
    pub bounds: Option<Rect>,
}

/// The place in the table of its script. The tables have the same order.
fn place(c: char) -> Option<u32> {
    let code = u32::from(c);
    (0x900..0xd80).contains(&code).then_some(code % 0x80)
}

/// A vowel sign that is drawn before its consonant.
pub fn leads(c: char) -> bool {
    matches!(
        c,
        '\u{93f}' | '\u{9bf}' | '\u{9c7}' | '\u{9c8}' | '\u{a3f}' | '\u{abf}' | '\u{b47}'
            | '\u{bc6}'..='\u{bc8}' | '\u{d46}'..='\u{d48}'
    )
}

fn consonant(c: char) -> bool {
    c == char::REPLACEMENT_CHARACTER
        || place(c).is_some_and(|at| matches!(at, 0x15..=0x39 | 0x58..=0x5f))
}

fn halved(c: char) -> bool {
    place(c) == Some(0x4d)
}

fn dotted(c: char) -> bool {
    place(c) == Some(0x3c)
}

/// The glyphs of a page that read otherwise in the order of speech. A page is in the
/// order of drawing when most of these signs stand where no syllable can have them.
pub fn spoken(glyphs: impl Iterator<Item = Glyph>) -> HashMap<usize, String> {
    let glyphs: Vec<Glyph> = glyphs.collect();
    let first = |at: usize| glyphs.get(at)?.text.chars().next();
    let last = |at: usize| glyphs.get(at)?.text.chars().next_back();
    let boxed = |at: usize| glyphs.get(at)?.bounds.as_ref();
    let own = |at: usize| {
        let same = |a: &Rect, b: &Rect| (a.x, a.y, a.w, a.h) == (b.x, b.y, b.w, b.h);
        let beside = [at.checked_sub(1), Some(at + 1)].into_iter().flatten();
        boxed(at).is_some_and(|b| !beside.filter_map(boxed).any(|other| same(b, other)))
    };
    let signs: Vec<usize> = (0..glyphs.len())
        .filter(|at| first(*at).is_some_and(leads) && glyphs[*at].text.chars().count() == 1)
        .filter(|at| own(*at))
        .collect();
    let fits = |at: &&usize| {
        let before = at.checked_sub(1).and_then(last);
        before.is_some_and(|c| consonant(c) || dotted(c))
    };
    let fitting = signs.iter().filter(fits).count();
    if signs.len() - fitting < 5.max(fitting + 1) {
        return HashMap::new();
    }
    let mut texts: Vec<String> = glyphs.iter().map(|glyph| glyph.text.clone()).collect();
    for at in 0..glyphs.len() {
        // A glyph for an r without its vowel stands over the syllable before it.
        let raised = glyphs[at].text.chars().map(place);
        if raised.eq([Some(0x30), Some(0x4d)]) && own(at) {
            let mut start = at;
            while start > 0
                && last(start - 1)
                    .and_then(place)
                    .is_some_and(|c| c >= 0x3c && c != 0x4d)
            {
                start -= 1;
            }
            while start > 0 && last(start - 1).is_some_and(consonant) {
                start -= 1;
                if !(start > 0 && last(start - 1).is_some_and(halved)) {
                    break;
                }
                start -= 1;
            }
            if start < at && first(start).is_some_and(consonant) {
                texts[start].insert_str(0, &glyphs[at].text);
                texts[at].clear();
            }
        }
    }
    for at in signs {
        let mut end = at + 1;
        if !first(end).is_some_and(consonant) {
            continue;
        }
        while first(end + 1).is_some_and(|c| {
            dotted(c) || halved(c) || (consonant(c) && last(end).is_some_and(halved))
        }) {
            end += 1;
        }
        if last(end).is_some_and(|c| consonant(c) || dotted(c)) {
            texts[end].push_str(&glyphs[at].text);
            texts[at].clear();
        }
    }
    let changed = glyphs
        .iter()
        .zip(texts)
        .filter(|(glyph, text)| glyph.text != *text);
    changed.map(|(glyph, text)| (glyph.index, text)).collect()
}

#[test]
fn signs_stored_as_drawn_go_behind_their_consonant() {
    let read = |stored: &str| {
        let glyphs = || {
            let parts = stored.split('|').enumerate();
            parts.map(|(index, text)| Glyph {
                index,
                text: text.into(),
                bounds: Some(Rect::new(index as f32, 0.0, 1.0, 1.0)),
            })
        };
        let better = spoken(glyphs());
        let texts = glyphs().map(|g| better.get(&g.index).cloned().unwrap_or(g.text));
        texts.collect::<String>()
    };
    let drawn = "ि|क|य|ा| |ि|न|म|्|न| |ि|ज|न| |ि|ब|ज|ल|ी| |ि|स्|थ|त| |मि|त्र| |क|त|ा|र्";
    assert_eq!(read(drawn), "किया निम्न जिन बिजली स्थित मित्र कर्ता");
    let spoken = "क|ि|य|ा| |न|ि|म|्|न";
    assert_eq!(read(spoken), "किया निम्न");
}
