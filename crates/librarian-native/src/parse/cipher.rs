//! Fonts whose text layer does not say what is drawn. Every glyph is known by
//! its exact extent, which finds it again in the font program of the file. A
//! font that contradicts the text layer is read by its own names and tables.
//! A font without names is read by the shapes of its glyphs, and what they say
//! is printed only where a second reading bears it out.
mod cambria;
mod decode;
mod letters;
mod order;
pub(super) mod program;
mod proof;
mod shape;
mod signs;
mod sketch;
mod twins;
mod witness;
mod wording;

pub use sketch::SIDE;

use super::decoding::lost;
use super::supplementary;
use super::symbols::Set;
use decode::Sign;
use image::RgbImage;
use librarian_core::{
    layout::{Restoration, Restored},
    lexicon::recognized,
};
use pdfium_render::prelude::{PdfFontToken, PdfPageTextChar, PdfPageTextChars, ToPdfFontToken};
use program::{Cage, Program, akin, mend, sketches};
use shape::NET;
use sketch::Sketch;
use std::{
    collections::{BTreeSet, HashMap},
    rc::Rc,
};
use twins::{round, tall};
use unicode_normalization::UnicodeNormalization;
use witness::Vouch;

/// Draws a part of the page and gives the darkness of its cells. They are turned
/// back by the quarter turns with which the glyph stands on the page.
type Ink<'a> = &'a dyn Fn(Spot) -> Option<Vec<f32>>;

/// Where a glyph is drawn.
#[derive(Clone, Copy)]
pub struct Spot {
    pub area: [f32; 4],
    /// Quarter turns, clockwise.
    pub turns: u8,
    /// The character of the page that is drawn there.
    index: usize,
}

impl Spot {
    fn grown(self) -> Self {
        Self {
            area: sketch::grown(self.area),
            ..self
        }
    }
}

const MEMORY: usize = 6000;
const REPEATED: f32 = 0.97;
const PROVEN: usize = 5;
/// PDFium's mark for a hyphen at the end of a line.
const HYPHEN: char = '\u{2}';
/// A gap between words in the memory of a font.
const GAP: u32 = u32::MAX;
const LARGEST: usize = 4 << 20;
/// On so many pages the ink of a glyph is examined, in so many places on each.
const TRIES: u8 = 3;
const SPOTS: usize = 8;
/// The likelihood, as a logarithm, below which a shape speaks against a character.
const AGAINST: f32 = -3.9;
const PLAIN: f32 = -0.36;
const SAMPLE: usize = 16;
/// Two fonts with one font file are compared by so many glyphs, which are looked for in
/// so many characters. As many must have another character to keep the fonts apart.
const SAMPLED: usize = 40;
const REACH: usize = 1500;
const DIFFERENT: usize = 3;
const FEWEST: usize = 5;
/// So many of the most frequent glyphs decide on a font.
const MOST: usize = 256;
const CERTAIN: f32 = 0.8;
/// A glyph read with less certainty stays unread.
const SURE: f32 = 0.9;
const DEAREST: f32 = 6.0;
/// Stands for a character that is not drawn.
const BLANK: u32 = u32::MAX - 1;
/// Printed for a glyph that the font does not tell from another one.
const UNREAD: &str = "\u{fffd}";

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Key {
    claim: char,
    cage: [i16; 4],
}

#[derive(Clone, PartialEq)]
enum Finding {
    /// The font program has nothing to say about the glyph.
    Silent,
    /// Several glyphs have this extent, and the font names them differently. None is
    /// the claimed character. True when that character is known to be wrong.
    Torn(bool),
    Sound,
    /// The font names the glyph otherwise and draws the claimed character differently.
    Refuted(Rc<str>),
    /// The font names the glyph otherwise. It has no glyph for the claimed character.
    Doubted(Rc<str>),
}

/// One glyph as the text layer and the font present it.
struct Sighting {
    claim: char,
    finding: Finding,
    /// The glyphs of the font with this extent.
    places: Vec<u16>,
    /// Where it stands on the open page, when the type is upright.
    spots: Vec<Spot>,
    /// On how many pages its ink was compared with the glyphs of this extent.
    tries: u8,
    /// The glyphs that the ink has shown. One is a verdict, several are a contradiction.
    shown: Vec<u16>,
    /// A lost character that can stand for several of the glyphs is read place by place.
    several: bool,
    /// The letters that the words around the glyph tell.
    told: Option<&'static str>,
    /// What else is known of the glyph, once it was asked.
    vouched: Option<Vouch>,
}

#[derive(Default)]
struct Typeface {
    program: Option<Program>,
    /// The name inside the font, where the file has a made-up one.
    title: Option<String>,
    /// The font file, as long as it may be needed.
    data: Vec<u8>,
    glyphs: HashMap<Key, u32>,
    sightings: Vec<Sighting>,
    /// The glyphs in the order of the text.
    heard: Vec<u32>,
    /// What the open page shows at the places of lost characters.
    apart: HashMap<usize, String>,
    trusted: Option<Trust>,
    /// Whether the font draws pictures under the codes of letters.
    pictures: Option<Set>,
    /// Whether a character of the file that could be right is contradicted.
    mistaken: bool,
    fresh: bool,
    healthy: bool,
    /// What the shapes say, by sighting.
    solved: Vec<Option<(Box<str>, f32)>>,
    /// The number of glyphs when the shapes were last asked, without a verdict.
    weighed: usize,
    /// What the reader of shapes made of each glyph.
    looks: HashMap<u16, Option<Vec<f32>>>,
    /// Whether the recognizer saw this character in the glyph.
    borne: HashMap<(u16, char), bool>,
}

#[derive(Clone, Copy, PartialEq)]
enum Trust {
    /// The font names its glyphs well. Only what it refutes is replaced.
    Exceptions,
    /// The text layer is wrong throughout.
    Whole,
    /// The text layer is wrong and the font has no names.
    Shapes,
    /// Neither the text layer nor the font says what is drawn.
    Nothing,
}

/// The character that is drawn, where the text layer has another one.
pub struct Better<'a> {
    pub text: &'a str,
    pub by: Restoration,
    pub certainty: f32,
}

impl From<Better<'_>> for Mend {
    fn from(better: Better<'_>) -> Self {
        Self {
            characters: 1,
            certainty: better.certainty,
            shaped: better.by == Restoration::Shapes,
        }
    }
}

/// The corrections made in a word, or in all words of a font.
#[derive(Clone, Copy, Default)]
pub struct Mend {
    characters: u32,
    /// The sum over the characters.
    certainty: f32,
    shaped: bool,
}

impl std::ops::AddAssign for Mend {
    fn add_assign(&mut self, other: Self) {
        self.characters += other.characters;
        self.certainty += other.certainty;
        self.shaped |= other.shaped;
    }
}

impl Mend {
    pub fn any(self) -> bool {
        self.characters > 0
    }

    pub fn report(self) -> Restored {
        Restored {
            by: if self.shaped {
                Restoration::Shapes
            } else {
                Restoration::Names
            },
            certainty: self.certainty / self.characters.max(1) as f32,
            characters: self.characters,
        }
    }
}

#[derive(Default)]
pub struct Cipher {
    faces: Vec<Typeface>,
    /// The typefaces of each font file. Two fonts of a document can share it, where one
    /// has the text and the other only the numbers of its glyphs.
    known: HashMap<[u8; 32], Vec<usize>>,
    here: HashMap<PdfFontToken, usize>,
    last: Option<usize>,
    /// The font and the glyph of each character of the page.
    page: Vec<Option<(usize, u32)>>,
    /// The characters of the page that stand in a font of pictures.
    pictures: HashMap<usize, Set>,
    /// What was found of glyphs that could be bullets.
    bullets: std::cell::RefCell<HashMap<(usize, u32), Option<char>>>,
    /// The font that was looked up last.
    open: Option<usize>,
    /// The places on the page with the number of the blank for a character.
    blanks: HashMap<usize, usize>,
}

/// The characters of the page from one on, each with its box.
type Ahead<'a, 'b> = &'a [(PdfPageTextChar<'b>, Option<[f32; 4]>)];

fn identity(name: &str, data: &[u8]) -> [u8; 32] {
    const BLOCK: usize = 4096;
    let mut hasher = blake3::Hasher::new();
    hasher.update(name.as_bytes());
    hasher.update(&data.len().to_le_bytes());
    let step = (data.len() / 64).max(BLOCK);
    for at in (0..data.len()).step_by(step) {
        hasher.update(&data[at..data.len().min(at + BLOCK)]);
    }
    *hasher.finalize().as_bytes()
}

/// The extent of the glyph in its own space, for upright, turned and slanted type.
fn measured(character: &PdfPageTextChar<'_>) -> Option<Cage> {
    let bounds = character.tight_bounds().ok()?;
    let matrix = character.matrix().ok()?;
    let (x, y) = character.origin().ok()?;
    let size = character.unscaled_font_size().value;
    let [a, b, c, d] = [matrix.a(), matrix.b(), matrix.c(), matrix.d()].map(|v| v * size);
    let [left, right] = [bounds.left(), bounds.right()].map(|v| v.value - x.value);
    let [low, high] = [bounds.bottom(), bounds.top()].map(|v| v.value - y.value);
    let ordered = |p: f32, q: f32| if p <= q { (p, q) } else { (q, p) };
    let small = 0.001 * (a.abs() + b.abs() + c.abs() + d.abs());
    let cage = if b.abs() <= small && a != 0.0 && d != 0.0 {
        let (bottom, top) = ordered(low / d, high / d);
        let (back, ahead) = ordered(c * bottom, c * top);
        let (l, r) = ordered((left - back) / a, (right - ahead) / a);
        [l, bottom, r, top]
    } else if a.abs() <= small && d.abs() <= small && b != 0.0 && c != 0.0 {
        let (bottom, top) = ordered(left / c, right / c);
        let (l, r) = ordered(low / b, high / b);
        [l, bottom, r, top]
    } else {
        return None;
    };
    cage.iter().all(|v| v.abs() < 8.0).then_some(cage)
}

/// The quarter turns, clockwise, of type with this matrix. Slanted type has none.
fn turns([a, b, c, d]: [f32; 4]) -> Option<u8> {
    let none = |v: f32| v.abs() <= 1e-4 * (a.abs() + b.abs());
    match none(b) && none(c) {
        true if a > 0.0 && d > 0.0 => Some(0),
        true if a < 0.0 && d < 0.0 => Some(2),
        false if none(a) && none(d) && b < 0.0 && c > 0.0 => Some(1),
        false if none(a) && none(d) && b > 0.0 && c < 0.0 => Some(3),
        _ => None,
    }
}

fn spot(character: &PdfPageTextChar<'_>) -> Option<Spot> {
    let m = character.matrix().ok()?;
    let turns = turns([m.a(), m.b(), m.c(), m.d()])?;
    let r = character.tight_bounds().ok()?;
    let area = [r.left(), r.bottom(), r.right(), r.top()].map(|v| v.value);
    Some(Spot {
        area,
        turns,
        index: character.index(),
    })
}

fn inked(cage: Cage) -> bool {
    cage[2] - cage[0] > 0.004 && cage[3] - cage[1] > 0.004
}

/// Whether the text layer has a code of the keyboard for a letter of a script that
/// has none of these. Greek and Cyrillic letters can look like Latin ones.
fn coded(claim: char, text: &str) -> bool {
    claim.is_ascii() && !text.is_empty() && text.chars().all(|c| c >= '\u{590}' && !lost(c))
}

fn astray(claim: char) -> bool {
    lost(claim) || (claim.is_control() && claim != HYPHEN)
}

/// The extent of a glyph as a key. Its last digit depends on the size of the type.
fn rounded(cage: Cage) -> [i16; 4] {
    cage.map(|v| (v * 1000.0).round() as i16)
}

/// How well a shape agrees with a character, whichever the case of the letter.
fn favour(likely: &[f32], claim: char) -> Option<f32> {
    let claim = if claim == HYPHEN { '-' } else { claim };
    let other = if claim.is_lowercase() {
        claim.to_uppercase().next()
    } else {
        claim.to_lowercase().next()
    };
    [Some(claim), other]
        .into_iter()
        .flatten()
        .filter_map(|c| {
            let c = program::plain(c);
            NET.classes.iter().position(|class| *class == c)
        })
        .map(|class| likely[class])
        .reduce(f32::max)
}

/// The best character of a shape, if it is clearly one.
fn clear(likely: &[f32]) -> Option<char> {
    let class = likely.iter().position(|v| *v > PLAIN)?;
    NET.classes.get(class).copied()
}

/// Whether two outlines are the same drawing, as when a font holds a digit twice.
fn repeated(outlines: &[Vec<f32>], one: usize, other: usize) -> bool {
    sketch::likeness(&outlines[one], &outlines[other]) > REPEATED
}

impl Typeface {
    /// How many of these glyphs have the same character here, and how many another one.
    fn shared(&self, sample: &[Key]) -> (usize, usize) {
        let near = |a: [i16; 4], b: [i16; 4]| (0..4).all(|i| (a[i] - b[i]).abs() <= 3);
        let (mut same, mut other) = (0, 0);
        for key in sample {
            if self.glyphs.contains_key(key) {
                same += 1;
                continue;
            }
            let drawn = |own: &&Key| near(own.cage, key.cage);
            let (mut agreed, mut met) = (false, false);
            for own in self.glyphs.keys().filter(drawn) {
                met = true;
                agreed |= akin(key.claim, own.claim.encode_utf8(&mut [0; 4]));
            }
            same += usize::from(agreed);
            other += usize::from(met && !agreed);
        }
        (same, other)
    }

    fn examine(&self, claim: char, cage: Cage) -> Sighting {
        let drawn = self.program.as_ref().map(|program| program.drawn(cage));
        let drawn = drawn.unwrap_or_default();
        Sighting {
            claim,
            finding: self.compare(claim, &drawn),
            places: drawn.iter().map(|glyph| glyph.place).collect(),
            spots: Vec::new(),
            tries: 0,
            shown: Vec::new(),
            several: false,
            told: None,
            vouched: None,
        }
    }

    fn compare(&self, claim: char, drawn: &[&program::Glyph]) -> Finding {
        let mut texts = drawn.iter().flat_map(|glyph| &glyph.texts);
        if texts.any(|text| akin(claim, text)) {
            return Finding::Sound;
        }
        // What is no bare code comes from someone who knew the glyph.
        let bare = u32::from(claim) < 0x100
            || matches!(claim, '\u{fb00}'..='\u{fb06}')
            || astray(claim)
            || drawn.iter().any(|glyph| glyph.coined == Some(claim));
        if !bare && !drawn.is_empty() && drawn.iter().all(|glyph| glyph.own) {
            return Finding::Sound;
        }
        let places: Vec<u16> = drawn.iter().map(|glyph| glyph.place).collect();
        let names = self.names(&places);
        let mut named = names.iter().flatten();
        let Some(text) = named.next() else {
            return Finding::Silent;
        };
        // The one without a name can be another form of the claimed character.
        if names.contains(&None) {
            return Finding::Torn(astray(claim));
        }
        let same = |other: &String| program::single(text).is_some_and(|c| akin(c, other));
        let owned = self
            .program
            .as_ref()
            .is_some_and(|p| p.named(claim).is_some());
        // Blanks also stand for the dots that lead to a page number.
        let hidden = claim == ' ' && text.contains(char::is_alphanumeric);
        let own = drawn.iter().any(|glyph| glyph.own) || self.known();
        let refuted =
            own || owned || astray(claim) || claim == HYPHEN || hidden || coded(claim, text);
        if named.any(|other| !same(other)) {
            return Finding::Torn(refuted);
        }
        if refuted {
            Finding::Refuted(text.as_str().into())
        } else {
            Finding::Doubted(text.as_str().into())
        }
    }

    /// What the font calls its glyphs. One without a name takes that of the same
    /// drawing under a name.
    fn names(&self, places: &[u16]) -> Vec<Option<String>> {
        const SAME: f32 = 0.995;
        let glyph = |place: &u16| self.program.as_ref()?.glyph(*place);
        let mut names: Vec<Option<String>> = places
            .iter()
            .map(|place| glyph(place)?.texts.first().cloned())
            .collect();
        let named: Vec<usize> = (0..names.len()).filter(|at| names[*at].is_some()).collect();
        // In formulas, a Greek capital that looks like a Latin one is the Latin one.
        let latin = |name: &Option<String>| {
            let name = name.as_ref().filter(|_| self.known());
            name.is_some_and(|name| name.nfkc().all(|c| c.is_ascii_alphabetic()))
        };
        let twins = names.iter().any(latin) && !names.iter().all(latin);
        if named.is_empty() || named.len() == names.len() && !twins {
            return names;
        }
        let area = places.first().and_then(glyph);
        let area = area.map_or([0.0; 4], |glyph| sketch::grown(glyph.cage));
        let drawings = sketches(&self.data, places).into_iter();
        let drawings: Vec<Vec<f32>> = drawings
            .flatten()
            .map(|sketch| sketch.raster(area))
            .collect();
        if drawings.len() == names.len() {
            for at in 0..names.len() {
                let same =
                    |other: &&usize| sketch::likeness(&drawings[at], &drawings[**other]) > SAME;
                if names[at].is_none() {
                    names[at] = named.iter().find(same).and_then(|at| names[*at].clone());
                } else if twins && !latin(&names[at]) {
                    let twin = named.iter().filter(|at| latin(&names[**at])).find(same);
                    if let Some(twin) = twin {
                        names[at] = names[*twin].clone();
                    }
                }
            }
        }
        names
    }

    fn reading(&self, id: u32, index: usize) -> Option<Better<'_>> {
        if let Some(text) = self.sightings.get(id as usize).and_then(|seen| seen.told) {
            return Some(Better {
                text,
                by: Restoration::Names,
                certainty: 1.0,
            });
        }
        let trust = self.trusted?;
        if trust == Trust::Shapes {
            let (text, certainty) = if id == BLANK {
                (" ", 1.0)
            } else {
                let (text, certainty) = self.solved.get(id as usize)?.as_ref()?;
                (&**text, *certainty)
            };
            return Some(Better {
                text,
                by: Restoration::Shapes,
                certainty,
            });
        }
        if trust == Trust::Nothing {
            return Some(Better {
                text: UNREAD,
                by: Restoration::Names,
                certainty: 0.0,
            });
        }
        let seen = self.sightings.get(id as usize)?;
        if seen.several {
            let shown = self.apart.get(&index);
            return Some(shown.map_or(
                Better {
                    text: UNREAD,
                    by: Restoration::Names,
                    certainty: 0.0,
                },
                |text| Better {
                    text,
                    by: Restoration::Names,
                    certainty: 1.0,
                },
            ));
        }
        let (text, certainty): (&str, f32) = match (&seen.finding, trust) {
            (Finding::Refuted(text), _) | (Finding::Doubted(text), Trust::Whole) => (text, 1.0),
            (Finding::Torn(true), _) => (UNREAD, 0.0),
            (Finding::Torn(_) | Finding::Silent, Trust::Whole)
                if self.mistaken || astray(seen.claim) =>
            {
                (UNREAD, 0.0)
            }
            _ => return None,
        };
        Some(Better {
            text,
            by: Restoration::Names,
            certainty,
        })
    }

    /// Decide on what the text layer and the font program make of the same passage.
    fn judge(&mut self, ink: Ink<'_>, reader: proof::Reader<'_>, others: &[Typeface]) {
        if !std::mem::take(&mut self.fresh) || self.healthy {
            return;
        }
        if self.trusted == Some(Trust::Shapes) {
            self.solve(ink, reader, others);
            return;
        }
        if self.known() {
            let trusted = self.program.as_ref().is_some_and(|program| {
                let places = self
                    .sightings
                    .iter()
                    .filter_map(|seen| match seen.places[..] {
                        [place] => Some(place),
                        _ => None,
                    });
                let seen = self.formed(program, &places.collect::<Vec<_>>());
                order::borne(&seen, |number| cambria::read(u16::try_from(number).ok()?))
            });
            self.trusted = trusted.then_some(Trust::Whole);
            self.untie(ink);
            return;
        }
        if self.numbered() && self.nameless() {
            self.count();
        }
        if self.trusted == Some(Trust::Nothing) {
            // The shapes of the glyphs may still tell.
            self.trusted = None;
            self.solve(ink, reader, others);
            if self.trusted.is_none() && !self.healthy {
                self.trusted = Some(Trust::Nothing);
            }
            return;
        }
        if self.trusted.is_some() {
            self.confirm(ink, others);
            return;
        }
        let count = |wanted: fn(&Finding) -> bool| {
            let found = self.sightings.iter().filter(|s| wanted(&s.finding));
            found.count()
        };
        let sound = count(|f| *f == Finding::Sound);
        let refuted = count(|f| matches!(f, Finding::Refuted(_) | Finding::Torn(true)));
        let wrong = refuted + count(|f| matches!(f, Finding::Doubted(_)));
        let silent = self.sightings.len() - sound - wrong;
        // Codes for letters are no evidence against the names.
        let coded = self.sightings.iter().filter(|seen| match &seen.finding {
            Finding::Refuted(text) => coded(seen.claim, text),
            _ => false,
        });
        let against = wrong - coded.count();
        let named = |seen: &&Sighting| {
            let replaced = matches!(seen.finding, Finding::Refuted(_) | Finding::Torn(true));
            replaced && self.own(seen)
        };
        let blind = wrong > 0 && self.sightings.iter().filter(named).count() == wrong;
        if refuted > 0 && sound >= PROVEN.max(2 * against) {
            self.trusted = Some(Trust::Exceptions);
        } else if blind {
            self.trusted = Some(match sound {
                0 => Trust::Whole,
                _ => Trust::Exceptions,
            });
        } else if wrong > 0 && wrong >= 2 * sound && self.improved() {
            self.trusted = Some(Trust::Whole);
        } else if silent > sound + wrong {
            self.solve(ink, reader, others);
            return;
        }
        self.confirm(ink, others);
    }

    /// The names of the font replace the text layer only where other evidence bears
    /// them out. A font that they contradict is left alone from then on.
    fn confirm(&mut self, ink: Ink<'_>, others: &[Typeface]) {
        self.untie(ink);
        if self.trusted.is_none() {
            return;
        }
        let vouch = self.attested(ink, others);
        if vouch != Vouch::For {
            self.trusted = None;
        }
        self.healthy |= vouch == Vouch::Against;
        self.mistaken = self.sightings.iter().any(|seen| {
            let replaced = matches!(seen.finding, Finding::Refuted(_) | Finding::Doubted(_));
            replaced && !astray(seen.claim)
        });
    }

    /// Whether the name of a glyph is one that the file cannot know.
    fn own(&self, seen: &Sighting) -> bool {
        let program = self.program.as_ref();
        let mut glyphs = seen.places.iter().filter_map(|at| program?.glyph(*at));
        glyphs.any(|glyph| glyph.own)
    }

    /// Whether the text layer has the numbers of the glyphs for characters.
    fn numbered(&self) -> bool {
        let own = |seen: &&Sighting| {
            let number = u16::try_from(u32::from(seen.claim));
            number.is_ok_and(|number| seen.places.contains(&number))
        };
        let count = self.sightings.iter().filter(own).count();
        count >= PROVEN && count * 10 >= self.sightings.len() * 9
    }

    /// Whether the numbers of its glyphs tell the characters of the font.
    fn known(&self) -> bool {
        self.program.as_ref().is_some_and(|program| program.known)
    }

    /// The drawings of glyphs.
    fn formed(&self, program: &Program, places: &[u16]) -> Vec<order::Numbered> {
        let sketches = sketches(&self.data, places);
        let seen = places.iter().zip(sketches).filter_map(|(place, sketch)| {
            let cage = program.glyph(*place)?.cage;
            Some(order::Numbered {
                number: u32::from(*place),
                form: sketch?.form(cage),
                cage,
            })
        });
        seen.collect()
    }

    fn nameless(&self) -> bool {
        let glyphs = self.program.iter().flat_map(|program| &program.glyphs);
        glyphs.map(|glyph| &glyph.texts).all(Vec::is_empty)
    }

    /// Read a font that has no names by the order of its glyphs.
    fn count(&mut self) {
        let Some(program) = &self.program else {
            return;
        };
        let number = |seen: &Sighting| {
            let own = u16::try_from(u32::from(seen.claim)).ok()?;
            seen.places.contains(&own).then_some(own)
        };
        let places: Vec<u16> = self.sightings.iter().filter_map(number).collect();
        let seen = self.formed(program, &places);
        self.trusted = None;
        if !order::garbled(&seen) {
            return;
        }
        let orders = order::fitting(&seen);
        self.trusted = Some(match orders.is_empty() {
            true => Trust::Nothing,
            false => Trust::Whole,
        });
        for seen in &mut self.sightings {
            let text = order::read(&orders, u32::from(seen.claim));
            if let (Some(own), Some(text)) = (number(seen), text) {
                seen.finding = Finding::Refuted(text.to_string().into());
                seen.places = vec![own];
            }
        }
    }

    // Signs or codes that the font itself calls digits and letters. Where both readings
    // are written in letters, the font program alone does not decide.
    fn improved(&self) -> bool {
        let (mut signs, mut spelled, mut total) = (0, 0, 0);
        for id in self.heard.iter().filter(|id| **id != GAP) {
            let seen = &self.sightings[*id as usize];
            let text: &str = match &seen.finding {
                Finding::Refuted(text) | Finding::Doubted(text) => text,
                _ => continue,
            };
            total += 1;
            signs += usize::from(!seen.claim.is_alphanumeric());
            spelled += usize::from(text.chars().all(char::is_alphanumeric));
        }
        // Control codes for a fifth of the glyphs show that the file has only the
        // numbers of the glyphs, some of which are the codes of digits.
        let wrong = self
            .sightings
            .iter()
            .filter(|s| s.finding != Finding::Sound);
        let coded = wrong.clone().filter(|s| astray(s.claim)).count();
        let numbered = coded >= 3 && coded * 5 >= wrong.count();
        if total > 0 && self.numbered() {
            return true;
        }
        total > 0 && (numbered || signs * 10 >= total * 9) && spelled * 10 >= total * 9
    }

    /// The glyph that the ink shows, among those of the same extent. Glyphs of one name,
    /// or without names of one drawing, need not be told apart.
    fn settle(&mut self, id: usize, ink: Ink<'_>, names: Option<&[Option<String>]>) -> Option<u16> {
        let seen = &mut self.sightings[id];
        // They stay for the second opinion, which looks at the same places.
        let spots = seen.spots.clone();
        if seen.tries < TRIES || seen.several {
            let glyph = self.program.as_ref()?.glyph(seen.places[0])?;
            let area = sketch::grown(glyph.cage);
            let outlines = sketches(&self.data, &seen.places).into_iter();
            let outlines: Vec<Vec<f32>> = outlines
                .map(|sketch| Some(sketch?.raster(area)))
                .collect::<Option<_>>()?;
            let same = |a: usize, b: usize| {
                names.map_or_else(|| repeated(&outlines, a, b), |names| names[a] == names[b])
            };
            if (1..outlines.len()).all(|other| same(0, other)) {
                return Some(seen.places[0]);
            }
            seen.tries = seen.tries.saturating_add(u8::from(!spots.is_empty()));
            for spot in spots {
                let Some(drawn) = ink(spot.grown()) else {
                    continue;
                };
                let shown = sketch::shown(&outlines, &drawn, same);
                let Some((best, _)) = shown.filter(|(_, fit)| *fit >= sketch::SURE) else {
                    continue;
                };
                let first = (0..best).find(|other| same(best, *other)).unwrap_or(best);
                let name = names.and_then(|names| names[first].as_ref());
                if let (true, Some(text)) = (seen.several, name) {
                    self.apart.insert(spot.index, text.clone());
                }
                if !seen.shown.contains(&seen.places[first]) {
                    seen.shown.push(seen.places[first]);
                }
            }
        }
        match seen.shown.as_slice() {
            [place] => Some(*place),
            _ => None,
        }
    }

    /// Settle the glyphs with several names in a font that is read by its names.
    fn untie(&mut self, ink: Ink<'_>) {
        for id in 0..self.sightings.len() {
            let seen = &self.sightings[id];
            let (Some(trust), false) = (self.trusted, seen.spots.is_empty()) else {
                continue;
            };
            // In a font that is wrong throughout, a name may agree by chance.
            let open = matches!(seen.finding, Finding::Torn(_))
                || !seen.shown.is_empty()
                || trust == Trust::Whole;
            if seen.places.len() < 2 || !open {
                continue;
            }
            let names = self.names(&seen.places);
            let places = seen.places.clone();
            self.sightings[id].several = astray(seen.claim) && names.iter().any(|n| *n != names[0]);
            let place = self.settle(id, ink, Some(&names));
            let at = place.and_then(|place| places.iter().position(|p| *p == place));
            let text = at.and_then(|at| names[at].clone());
            let named = names.iter().all(Option::is_some);
            let seen = &mut self.sightings[id];
            seen.vouched = None;
            seen.finding = match text {
                Some(text) if akin(seen.claim, &text) => Finding::Sound,
                Some(text) => Finding::Refuted(text.into()),
                None if seen.shown.is_empty() => continue,
                None => Finding::Torn(named || astray(seen.claim)),
            };
        }
    }

    /// Glyphs of the same extent are told apart by the order of their codes.
    fn placed(&self) -> Vec<Vec<u16>> {
        let mut groups: HashMap<&[u16], BTreeSet<char>> = HashMap::new();
        let mut shifts: HashMap<i64, usize> = HashMap::new();
        for seen in &self.sightings {
            match seen.places.as_slice() {
                [] => {}
                [place] => {
                    let shift = i64::from(u32::from(seen.claim)) - i64::from(*place);
                    *shifts.entry(shift).or_default() += 1;
                }
                places => {
                    groups.entry(places).or_default().insert(seen.claim);
                }
            }
        }
        let shift = shifts
            .iter()
            .max_by_key(|(shift, count)| (**count, **shift));
        let shift = shift.map_or(0, |(shift, _)| *shift);
        let sightings = self.sightings.iter().map(|seen| {
            let Some(claims) = groups.get(seen.places.as_slice()) else {
                return seen.places.clone();
            };
            let mut places = seen.places.clone();
            places.sort_unstable();
            if claims.len() == places.len() {
                let rank = claims.iter().position(|claim| *claim == seen.claim);
                return vec![places[rank.unwrap_or(0)]];
            }
            let due = i64::from(u32::from(seen.claim)) - shift;
            match places.iter().find(|place| i64::from(**place) == due) {
                Some(place) => vec![*place],
                None => places,
            }
        });
        sightings.collect()
    }

    /// The likelihood of each character for each glyph.
    fn look(&mut self, ids: &[usize], places: &[Vec<u16>]) -> Vec<Option<Vec<f32>>> {
        let new = ids.iter().flat_map(|id| &places[*id]).copied();
        let new: BTreeSet<u16> = new.filter(|p| !self.looks.contains_key(p)).collect();
        let new: Vec<u16> = new.into_iter().collect();
        let drawn = sketches(&self.data, &new).into_iter();
        let read = drawn.map(|sketch| sketch.and_then(|sketch| NET.read(&sketch)));
        self.looks.extend(new.into_iter().zip(read));
        let each = ids.iter().map(|id| {
            let likely = places[*id].iter().filter_map(|p| self.looks[p].clone());
            likely.reduce(|a, b| a.iter().zip(b).map(|(a, b)| a.max(b)).collect())
        });
        each.collect()
    }

    fn supported(&self, id: usize, likely: &[f32]) -> Option<bool> {
        let claim = self.sightings[id].claim;
        let favour = favour(likely, claim).filter(|_| !astray(claim))?;
        Some(favour > AGAINST)
    }

    /// How many glyphs look like their character, how many do not, and how
    /// many have none.
    fn agreement(&self, ids: &[usize], likely: &[Option<Vec<f32>>]) -> (usize, usize, usize) {
        let (mut with, mut against, mut missing) = (0, 0, 0);
        for (id, likely) in ids.iter().zip(likely) {
            let Some(likely) = likely else { continue };
            match self.supported(*id, likely) {
                Some(true) => with += 1,
                _ if clear(likely).is_none() => {}
                Some(false) => against += 1,
                None => missing += usize::from(astray(self.sightings[*id].claim)),
            }
        }
        (with, against, missing)
    }

    /// Read the font by its shapes, when they speak against the text layer.
    fn solve(&mut self, ink: Ink<'_>, reader: proof::Reader<'_>, others: &[Typeface]) {
        if self.trusted.is_none() && 4 * self.sightings.len() < 5 * self.weighed {
            return;
        }
        self.weighed = self.sightings.len();
        let mut uses = vec![0_u32; self.sightings.len()];
        for id in self.heard.iter().filter(|id| **id != GAP) {
            uses[*id as usize] += 1;
        }
        let mut places = self.placed();
        let mut ranked: Vec<usize> = (0..uses.len())
            .filter(|id| uses[*id] > 0 && !places[*id].is_empty())
            .collect();
        ranked.sort_by_key(|id| std::cmp::Reverse(uses[*id]));
        if self.trusted.is_none() {
            let first = &ranked[..ranked.len().min(SAMPLE)];
            let likely = self.look(first, &places);
            let (with, against, missing) = self.agreement(first, &likely);
            let odd = ranked.iter().any(|id| astray(self.sightings[*id].claim));
            if against + missing == 0 && with >= SAMPLE / 2 && !odd {
                self.healthy = true;
                self.data = Vec::new();
                self.looks = HashMap::new();
                return;
            }
        }
        let most = &ranked[..ranked.len().min(MOST)];
        let likely = self.look(most, &places);
        let (with, against, missing) = self.agreement(most, &likely);
        // The text layer is wrong throughout, or it has lost some characters of
        // a font that is otherwise read as it is written.
        let whole = against >= FEWEST && against + missing >= with;
        let patch = !whole && missing > 0 && with >= 2 * PROVEN;
        if !(patch || whole) && self.trusted.is_none() {
            return;
        }
        let mut likely = self.look(&ranked, &places);
        let mut torn = vec![false; self.sightings.len()];
        for (id, likely) in ranked.iter().zip(&mut likely) {
            if self.sightings[*id].places.len() < 2 {
                continue;
            }
            if let Some(place) = self.settle(*id, ink, None) {
                places[*id] = vec![place];
                *likely = self.look(&[*id], &places).remove(0);
            } else {
                torn[*id] = true;
            }
        }
        let mut order: Vec<usize> = (0..ranked.len()).filter(|i| likely[*i].is_some()).collect();
        order.sort_by_key(|i| (places[ranked[*i]][0], self.sightings[ranked[*i]].claim));
        let signs: Vec<Sign> = order
            .iter()
            .map(|i| Sign {
                likely: likely[*i].clone().unwrap(),
                known: Some(self.sightings[ranked[*i]].claim).filter(|claim| {
                    let likely = likely[*i].as_ref().unwrap();
                    let against = self.supported(ranked[*i], likely) == Some(false);
                    patch && !astray(*claim) && !(against && clear(likely).is_some())
                }),
            })
            .collect();
        let index: HashMap<u32, usize> = order
            .iter()
            .enumerate()
            .map(|(at, i)| (ranked[*i] as u32, at))
            .collect();
        let mut words: HashMap<Vec<usize>, u32> = HashMap::new();
        for word in self.heard.split(|id| *id == GAP) {
            let word: Vec<usize> = word
                .iter()
                .filter_map(|id| index.get(id).copied())
                .collect();
            if !word.is_empty() {
                *words.entry(word).or_default() += 1;
            }
        }
        let mut words: Vec<(Vec<usize>, u32)> = words.into_iter().collect();
        words.sort();
        let Some(reading) = decode::decode(&signs, &words) else {
            return;
        };
        let weight = |at: usize| uses[ranked[order[at]]] as f32;
        let total: f32 = (0..signs.len()).map(weight).sum();
        let sure: f32 = reading
            .signs
            .iter()
            .enumerate()
            .map(|(at, s)| s.1 * weight(at))
            .sum();
        if sure < CERTAIN * total || reading.cost > DEAREST {
            return;
        }
        // Zero and the letter O look alike, and so do one and two letters.
        // The signs beside them and their width tell them apart.
        let mut beside = vec![(0_u32, 0_u32); signs.len()];
        let read = |at: usize| reading.signs[at].0;
        for (word, count) in &words {
            for pair in word.windows(2).filter(|pair| pair[0] != pair[1]) {
                for (at, other) in [(pair[0], read(pair[1])), (pair[1], read(pair[0]))] {
                    if other.is_ascii_digit() {
                        beside[at].0 += count;
                    } else if other.is_alphabetic() && !tall(other) && !round(other) {
                        beside[at].1 += count;
                    }
                }
            }
        }
        let owned = |digit: char| reading.signs.iter().any(|(c, _)| *c == digit);
        let place = |at: usize| places[ranked[order[at]]][0];
        let drawn: Vec<u16> = (0..signs.len()).map(place).collect();
        let drawn = sketches(&self.data, &drawn).into_iter().enumerate();
        let twins: Vec<twins::Sign> = drawn
            .map(|(at, sketch)| twins::Sign {
                read: read(at),
                sure: reading.signs[at].1 >= SURE,
                clear: clear(&signs[at].likely) == Some(read(at)),
                advance: sketch.map_or(0.0, |sketch| sketch.advance),
                digits: beside[at].0,
                letters: beside[at].1,
            })
            .collect();
        let figure = twins::figure(&twins);
        let said: Vec<Option<(char, f32)>> = (0..signs.len())
            .map(|at| {
                let (c, certainty) = reading.signs[at];
                if signs[at].known.is_some() {
                    return Some((c, certainty));
                }
                let told = match tall(c) || round(c) {
                    true => twins::told(twins[at], figure)?,
                    false => c,
                };
                let twice = told != c && owned(told);
                let certainty = match told.is_ascii_digit() {
                    true => reading.alike[at],
                    false => certainty,
                };
                let sure = certainty >= SURE && !torn[ranked[order[at]]] && !twice;
                sure.then_some((told, certainty))
            })
            .collect();
        let mut asked: Vec<(u16, char)> = (0..signs.len())
            .filter(|at| signs[*at].known.is_none())
            .filter_map(|at| Some((place(at), said[at]?.0)))
            .filter(|pair| !self.borne.contains_key(pair))
            .collect();
        asked.sort_unstable();
        asked.dedup();
        let drawn: Vec<u16> = asked.iter().map(|(place, _)| *place).collect();
        let drawn = sketches(&self.data, &drawn);
        let glyphs: Vec<(char, &Sketch)> = asked
            .iter()
            .zip(&drawn)
            .filter_map(|((_, c), sketch)| Some((*c, sketch.as_ref()?)))
            .collect();
        if glyphs.len() == asked.len() && !asked.is_empty() {
            // Without a recognizer nothing confirms a digit.
            let borne = proof::confirmed(&glyphs, reader).unwrap_or_else(|| {
                let letters = glyphs.iter().map(|(c, _)| !c.is_ascii_digit());
                letters.collect()
            });
            let (mut fit, mut odd) = (0, 0);
            for ((pair, (c, sketch)), borne) in asked.into_iter().zip(&glyphs).zip(borne) {
                let Some(cage) = sketch.cage() else {
                    continue;
                };
                // A sound font of the document has this drawing for another character.
                let cells = sketch.raster(sketch::grown(cage));
                if witness::borne(others, cage, &cells, *c) == Some(false) {
                    self.trusted = None;
                    self.healthy = true;
                    return;
                }
                let formed = witness::formed(*c, sketch.form(cage));
                fit += usize::from(formed == Some(true));
                odd += usize::from(formed == Some(false));
                self.borne.insert(pair, borne && formed != Some(false));
            }
            if odd > fit {
                return;
            }
        }
        let firm: Vec<bool> = (0..signs.len())
            .map(|at| {
                let borne = said[at].and_then(|(c, _)| self.borne.get(&(place(at), c)));
                borne.copied().unwrap_or(false)
            })
            .collect();
        // In a font that is wrong throughout, a glyph without an outline stays unread.
        let unread = whole.then(|| (UNREAD.into(), 0.0));
        self.solved = vec![unread; self.sightings.len()];
        for (at, i) in order.iter().enumerate() {
            let id = ranked[*i];
            let claim = self.sightings[id].claim;
            self.solved[id] = None;
            if signs[at].known.is_some() {
                continue;
            }
            let Some((c, certainty)) = said[at].filter(|_| firm[at]) else {
                self.solved[id] = Some((UNREAD.into(), 0.0));
                continue;
            };
            if claim != c && !(claim == HYPHEN && akin('-', &c.to_string())) {
                self.solved[id] = Some((c.to_string().into(), certainty));
            }
        }
        self.trusted = Some(Trust::Shapes);
    }
}

impl Cipher {
    /// Look at all characters of a page and weigh what the fonts say about them.
    pub fn survey(
        &mut self,
        chars: &PdfPageTextChars<'_>,
        ink: impl Fn(Spot) -> Option<Vec<f32>>,
        mut reader: impl FnMut(&[RgbImage]) -> Option<Vec<Vec<char>>>,
    ) {
        // Fonts are known by their handle only as long as a page holds them.
        self.here.clear();
        self.page.clear();
        self.pictures.clear();
        self.blanks.clear();
        self.pause();
        let drawn: Vec<_> = chars
            .iter()
            .map(|character| {
                let bounds = character.tight_bounds().ok();
                let bounds = bounds.map(|r| [r.left(), r.bottom(), r.right(), r.top()]);
                let bounds = bounds.map(|r| r.map(|v| v.value));
                (character, bounds.filter(|r| r[2] > r[0] && r[3] > r[1]))
            })
            .collect();
        let unit = |at: usize| {
            drawn
                .get(at)
                .map(|(character, _)| character.unicode_value())
        };
        for (at, (character, bounds)) in drawn.iter().enumerate() {
            // Letters of formulas take two units, and some files have them twice.
            let halves = |at: usize| supplementary::pair(unit(at)?, unit(at + 1)?);
            let half = drawn.get(at + 1).is_some_and(|(_, next)| next == bounds);
            let whole = halves(at).filter(|_| half);
            let claim = whole.or(character.unicode_char()).unwrap_or('\0');
            let after = match whole {
                Some(_) if halves(at + 2) == whole => at + 4,
                Some(_) => at + 2,
                None => at + 1,
            };
            let beside = [at.checked_sub(1), Some(after)].into_iter().flatten();
            let mut beside = beside.filter_map(|at| drawn.get(at)?.1);
            // One glyph can stand for several characters, each of them a part of its
            // text. A blank alone replaces the text of a drawing.
            let joint = match claim {
                // TeX has its largest opening bracket at this code.
                ' ' => beside.next().is_none() && !super::symbols::large(&character.font_name()),
                _ => beside.any(|other| Some(other) == *bounds),
            };
            let found = (!joint).then(|| self.note(&drawn[at..], claim)).flatten();
            if let Some(set) = self.open.take().and_then(|face| self.faces[face].pictures) {
                self.pictures.insert(character.index(), set);
            }
            self.page.resize(character.index(), None);
            self.page.push(found);
        }
        self.pause();
        for at in 0..self.faces.len() {
            let mut face = std::mem::take(&mut self.faces[at]);
            face.apart.clear();
            face.judge(&ink, &mut reader, &self.faces);
            face.sightings.iter_mut().for_each(|s| s.spots.clear());
            self.faces[at] = face;
        }
        let lost = |glyph: &Option<(usize, u32)>| glyph.is_some_and(|glyph| self.lost(glyph));
        if self.page.iter().any(lost) {
            self.spell(chars);
        }
    }

    /// Whether the glyph is a letter by its height that nothing has named so far.
    fn lost(&self, (face, id): (usize, u32)) -> bool {
        let face = &self.faces[face];
        let Some(seen) = face.sightings.get(id as usize) else {
            return false;
        };
        let glyph = seen.places.first();
        let glyph = glyph.and_then(|place| face.program.as_ref()?.glyph(*place));
        astray(seen.claim)
            && seen.places.len() == 1
            && matches!(seen.finding, Finding::Silent)
            && face.trusted != Some(Trust::Nothing)
            && glyph.is_some_and(|glyph| glyph.cage[1].abs() < 0.3 && glyph.cage[3] > 0.55)
    }

    /// Read lost letters by the words of the page in which they stand.
    fn spell(&mut self, chars: &PdfPageTextChars<'_>) {
        let mut words = wording::Words::default();
        for character in chars.iter() {
            let index = character.index();
            let claim = character.unicode_char().unwrap_or('\0');
            let glyph = self.page.get(index).copied().flatten();
            match self.at(index) {
                Some(better) => words.add(better.text),
                None if glyph.is_some_and(|glyph| self.lost(glyph)) => words.lose(glyph),
                None if astray(claim) || claim == HYPHEN => words.lose(None),
                None => words.add(claim.encode_utf8(&mut [0; 4])),
            }
        }
        words.end();
        for ((face, id), open) in &words.open {
            let face = &mut self.faces[*face];
            let seen = &mut face.sightings[*id as usize];
            let cage = face.program.as_ref().and_then(|p| p.glyph(seen.places[0]));
            let sketch = sketches(&face.data, &seen.places).pop().flatten();
            let (Some(cage), Some(sketch)) = (cage.map(|glyph| glyph.cage), sketch) else {
                continue;
            };
            let known = |word: &str| words.whole.contains(word) || recognized(word);
            seen.told = wording::told(open, sketch.strokes(cage), known);
        }
    }

    /// The embedded font of a character. Fonts can share a name.
    pub fn face_at(&self, index: usize) -> Option<usize> {
        Some((*self.page.get(index)?)?.0)
    }

    /// The name of the font of a character.
    pub fn title(&self, character: &PdfPageTextChar<'_>) -> String {
        let face = self.face_at(character.index());
        let own = face.and_then(|face| self.faces[face].title.clone());
        own.unwrap_or_else(|| character.font_name())
    }

    /// The sign that the font has for a glyph, if it looks the other way in a line
    /// that runs from right to left. The character of the page may be the turned one.
    pub fn sign(&self, index: usize, c: char) -> Option<char> {
        let (face, id) = (*self.page.get(index)?)?;
        let face = &self.faces[face];
        let [place] = face.sightings.get(id as usize)?.places[..] else {
            return None;
        };
        let sign = program::single(face.program.as_ref()?.glyph(place)?.texts.first()?)?;
        let turned = program::mirrored(sign)?;
        (c == sign || c == turned).then_some(sign)
    }

    /// The picture or the Greek letter that a font such as Wingdings draws for a
    /// character of the file.
    pub fn picture(&self, index: usize, c: char) -> Option<char> {
        let read = self.pictures.get(&index).and_then(|set| set.read(c));
        let unknown = read.unwrap_or(c);
        let bullet =
            (astray(unknown) || super::symbols::private(unknown)).then(|| self.bullet(index));
        bullet.flatten().or(read)
    }

    /// The bullet that a glyph is by its outline.
    fn bullet(&self, index: usize) -> Option<char> {
        let (face, id) = (*self.page.get(index)?)?;
        let mut known = self.bullets.borrow_mut();
        *known.entry((face, id)).or_insert_with(|| {
            let face = &self.faces[face];
            let [place] = face.sightings.get(id as usize)?.places[..] else {
                return None;
            };
            let cage = face.program.as_ref()?.glyph(place)?.cage;
            sketches(&face.data, &[place]).pop()??.bullet(cage)
        })
    }

    /// The text of a drawn character, where the font is known to say better.
    pub fn at(&self, index: usize) -> Option<Better<'_>> {
        let (face, id) = (*self.page.get(index)?)?;
        self.faces[face].reading(id, index)
    }

    /// Whether the file has a blank here by the number of its glyph.
    pub fn blank(&self, index: usize) -> bool {
        let face = self.blanks.get(&index).map(|face| &self.faces[*face]);
        face.is_some_and(|face| face.trusted == Some(Trust::Whole) && face.nameless())
    }

    /// Whether a blank is drawn as large as a letter or as a stroke at the height of
    /// a minus sign, and the font does not say as what. Other small ink can be a dot
    /// that leads to a page number.
    pub fn hides(&self, index: usize) -> bool {
        let Some(Some((face, id))) = self.page.get(index) else {
            return false;
        };
        let face = &self.faces[*face];
        let seen = &face.sightings[*id as usize];
        let place = seen.places.first();
        let glyph = place.and_then(|place| face.program.as_ref()?.glyph(*place));
        !matches!(seen.finding, Finding::Sound)
            && glyph.is_some_and(|glyph| {
                let [left, low, right, high] = glyph.cage;
                let letter = high - low >= 0.3 && right - left >= 0.05;
                let dash = high - low >= 0.02 && right - left >= 0.25;
                letter || (dash && low >= 0.12 && high <= 0.5)
            })
    }

    fn pause(&mut self) {
        if let Some(face) = self.last.take() {
            let heard = &mut self.faces[face].heard;
            if heard.last().is_some_and(|id| *id != GAP) {
                heard.push(GAP);
            }
        }
    }

    /// The typeface among those of one font file that has the characters of this font
    /// for the same glyphs. None if each of them has others.
    fn kindred(
        &self,
        family: &[usize],
        token: PdfFontToken,
        ahead: Ahead<'_, '_>,
    ) -> Option<usize> {
        let mut sample: Vec<Key> = Vec::new();
        for (character, _) in ahead.iter().take(REACH) {
            let claim = character.unicode_char().unwrap_or('\0');
            if astray(claim) || claim.is_whitespace() || sample.iter().any(|k| k.claim == claim) {
                continue;
            }
            let object = character.text_object();
            if !object.is_ok_and(|object| object.font().token() == token) {
                continue;
            }
            if let Some(cage) = measured(character).filter(|cage| inked(*cage)) {
                let cage = rounded(cage);
                sample.push(Key { claim, cage });
            }
            if sample.len() == SAMPLED {
                break;
            }
        }
        let fits = family.iter().filter_map(|at| {
            let (same, other) = self.faces[*at].shared(&sample);
            let apart = other >= DIFFERENT && other > same;
            (!apart).then_some((same, *at))
        });
        // The first one, unless another one agrees better.
        fits.rev().max_by_key(|(same, _)| *same).map(|(_, at)| at)
    }

    fn face(&mut self, character: &PdfPageTextChar<'_>, ahead: Ahead<'_, '_>) -> Option<usize> {
        let object = character.text_object().ok()?;
        let font = object.font();
        let token = font.token();
        self.open = self.here.get(&token).copied();
        if self.open.is_some() {
            return self.open;
        }
        let mut data = font.data().unwrap_or_default();
        let name = character.font_name();
        let key = identity(&name, &data);
        let family = self.known.get(&key).map_or(&[][..], Vec::as_slice);
        // Usually there is one, and no other font of the page has it.
        let rival = family.len() > 1 || self.here.values().any(|face| family.contains(face));
        let known = match rival {
            true => self.kindred(family, token, ahead),
            false => family.first().copied(),
        };
        let face = known.unwrap_or_else(|| {
            mend(&mut data);
            let title = super::face::own_name(&name, &data);
            let name = title.as_deref().unwrap_or(&name);
            let program = Program::read(&data, name);
            let pictures = Set::of(name);
            self.faces.push(Typeface {
                program,
                pictures,
                title,
                data: if data.len() <= LARGEST {
                    data
                } else {
                    Vec::new()
                },
                ..Typeface::default()
            });
            let face = self.faces.len() - 1;
            self.known.entry(key).or_default().push(face);
            face
        });
        self.here.insert(token, face);
        self.open = Some(face);
        self.open
    }

    fn note(&mut self, ahead: Ahead<'_, '_>, claim: char) -> Option<(usize, u32)> {
        let character = &ahead.first()?.0;
        let Some(at) = self.face(character, ahead) else {
            self.pause();
            return None;
        };
        if self.last != Some(at) {
            self.pause();
        }
        let program = self.faces[at].program.as_ref()?;
        if claim > '\u{ffff}' && !program.known {
            return None;
        }
        if claim == order::BLANK {
            self.blanks.insert(character.index(), at);
        }
        let cage = measured(character)?;
        if !inked(cage) {
            self.pause();
            return (!claim.is_whitespace()).then_some((at, BLANK));
        }
        let face = &mut self.faces[at];
        let key = Key {
            claim,
            cage: rounded(cage),
        };
        let id = match face.glyphs.get(&key) {
            Some(id) => {
                let seen = &mut face.sightings[*id as usize];
                // A mark for lost characters says nothing about the next place.
                let each = astray(claim) && seen.places.len() > 1;
                let asked = seen.places.len() > 1 && seen.tries < TRIES
                    || seen.finding != Finding::Sound && seen.vouched.is_none();
                if each || asked && seen.spots.len() < SPOTS {
                    seen.spots.extend(spot(character));
                    face.fresh |= face.trusted.is_some();
                }
                *id
            }
            None => {
                let mut seen = face.examine(claim, cage);
                seen.spots.extend(spot(character));
                if seen.finding != Finding::Sound && super::unpainted(character) {
                    return None;
                }
                face.fresh |= seen.finding != Finding::Sound;
                let id = face.sightings.len() as u32;
                face.sightings.push(seen);
                face.glyphs.insert(key, id);
                id
            }
        };
        if !face.healthy && face.heard.len() < MEMORY {
            face.heard.push(id);
            self.last = Some(at);
        }
        Some((at, id))
    }
}
