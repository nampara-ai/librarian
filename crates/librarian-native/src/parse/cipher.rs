//! Fonts whose text layer does not say what is drawn. Every glyph is known by
//! its exact extent, which finds it again in the font program of the file. A
//! font that contradicts the text layer is read by its own names and tables.
mod cambria;
mod order;
pub(super) mod program;
mod signs;
mod sketch;
mod witness;
mod wording;

pub use sketch::SIDE;

use super::decoding::lost;
use super::supplementary;
use super::symbols::Set;
use librarian_core::{
    layout::{Restoration, Restored},
    lexicon::recognized,
};
use pdfium_render::prelude::{PdfFontToken, PdfPageTextChar, PdfPageTextChars, ToPdfFontToken};
use program::{Cage, Program, akin, mend, sketches};
use std::{collections::HashMap, rc::Rc};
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
const PROVEN: usize = 5;
/// PDFium's mark for a hyphen at the end of a line.
const HYPHEN: char = '\u{2}';
/// A gap between words in the memory of a font.
const GAP: u32 = u32::MAX;
const LARGEST: usize = 4 << 20;
/// On so many pages the ink of a glyph is examined, in so many places on each.
const TRIES: u8 = 3;
const SPOTS: usize = 8;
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
    /// Its names cannot be right, whatever they say against the text layer.
    healthy: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Trust {
    /// The font names its glyphs well. Only what it refutes is replaced.
    Exceptions,
    /// The text layer is wrong throughout.
    Whole,
    /// Neither the text layer nor the font says what is drawn.
    Nothing,
}

/// The character that is drawn, where the text layer has another one.
pub struct Better<'a> {
    pub text: &'a str,
    pub certainty: f32,
}

impl From<Better<'_>> for Mend {
    fn from(better: Better<'_>) -> Self {
        Self {
            characters: 1,
            certainty: better.certainty,
        }
    }
}

/// The corrections made in a word, or in all words of a font.
#[derive(Clone, Copy, Default)]
pub struct Mend {
    characters: u32,
    /// The sum over the characters.
    certainty: f32,
}

impl std::ops::AddAssign for Mend {
    fn add_assign(&mut self, other: Self) {
        self.characters += other.characters;
        self.certainty += other.certainty;
    }
}

impl Mend {
    pub fn any(self) -> bool {
        self.characters > 0
    }

    pub fn report(self) -> Restored {
        Restored {
            by: Restoration::Names,
            certainty: self.certainty / self.characters.max(1) as f32,
            characters: self.characters,
        }
    }
}

#[derive(Default)]
pub struct Cipher {
    faces: Vec<Typeface>,
    known: HashMap<[u8; 32], usize>,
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

impl Typeface {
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
                certainty: 1.0,
            });
        }
        let trust = self.trusted?;
        if trust == Trust::Nothing {
            return Some(Better {
                text: UNREAD,
                certainty: 0.0,
            });
        }
        let seen = &self.sightings[id as usize];
        if seen.several {
            let shown = self.apart.get(&index);
            return Some(shown.map_or(
                Better {
                    text: UNREAD,
                    certainty: 0.0,
                },
                |text| Better {
                    text,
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
        Some(Better { text, certainty })
    }

    /// Decide on what the text layer and the font program make of the same passage.
    fn judge(&mut self, ink: Ink<'_>, others: &[Typeface]) {
        if !std::mem::take(&mut self.fresh) || self.healthy {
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
        if self.trusted.is_some() {
            if self.trusted != Some(Trust::Nothing) {
                self.confirm(ink, others);
            }
            return;
        }
        let count = |wanted: fn(&Finding) -> bool| {
            let found = self.sightings.iter().filter(|s| wanted(&s.finding));
            found.count()
        };
        let sound = count(|f| *f == Finding::Sound);
        let refuted = count(|f| matches!(f, Finding::Refuted(_) | Finding::Torn(true)));
        let wrong = refuted + count(|f| matches!(f, Finding::Doubted(_)));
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

    /// The glyph that the ink shows, among those of the same extent. Glyphs of one
    /// name need not be told apart.
    fn settle(&mut self, id: usize, ink: Ink<'_>, names: &[Option<String>]) -> Option<u16> {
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
            let same = |a: usize, b: usize| names[a] == names[b];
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
                if let (true, Some(text)) = (seen.several, &names[first]) {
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
            let place = self.settle(id, ink, &names);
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
}

impl Cipher {
    /// Look at all characters of a page and weigh what the fonts say about them.
    pub fn survey(&mut self, chars: &PdfPageTextChars<'_>, ink: impl Fn(Spot) -> Option<Vec<f32>>) {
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
            let found = (!joint).then(|| self.note(character, claim)).flatten();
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
            face.judge(&ink, &self.faces);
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

    fn face(&mut self, character: &PdfPageTextChar<'_>) -> Option<usize> {
        let object = character.text_object().ok()?;
        let font = object.font();
        self.open = self.here.get(&font.token()).copied();
        if self.open.is_some() {
            return self.open;
        }
        let mut data = font.data().unwrap_or_default();
        let name = character.font_name();
        let key = identity(&name, &data);
        let face = *self.known.entry(key).or_insert_with(|| {
            mend(&mut data);
            let program = Program::read(&data, &name);
            self.faces.push(Typeface {
                program,
                pictures: Set::of(&name),
                data: if data.len() <= LARGEST {
                    data
                } else {
                    Vec::new()
                },
                ..Typeface::default()
            });
            self.faces.len() - 1
        });
        self.here.insert(font.token(), face);
        self.open = Some(face);
        self.open
    }

    fn note(&mut self, character: &PdfPageTextChar<'_>, claim: char) -> Option<(usize, u32)> {
        let Some(at) = self.face(character) else {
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
            return None;
        }
        let face = &mut self.faces[at];
        let key = Key {
            claim,
            cage: cage.map(|v| (v * 1000.0).round() as i16),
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
        if face.heard.len() < MEMORY {
            face.heard.push(id);
            self.last = Some(at);
        }
        Some((at, id))
    }
}
