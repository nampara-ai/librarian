//! What the font program embedded in a PDF file says about its own glyphs.
use super::{
    super::{outlines::Outlines, symbols},
    cambria, signs,
    sketch::Sketch,
};
use std::{collections::HashMap, ops::Range, sync::LazyLock};
use ttf_parser::{GlyphId, OutlineBuilder};
use unicode_normalization::UnicodeNormalization;

/// Left, bottom, right and top of a glyph in parts of its type size.
pub type Cage = [f32; 4];

const REACH: f32 = 0.0026;
const MOST_GLYPHS: u16 = 12_000;
const FACES: u32 = 8;

static NAMES: LazyLock<HashMap<&str, char>> = LazyLock::new(|| {
    let lines = include_str!("names.txt").lines();
    let entry = |line: &'static str| {
        let (name, code) = line.split_once(' ')?;
        Some((name, char::from_u32(u32::from_str_radix(code, 16).ok()?)?))
    };
    lines.filter_map(entry).collect()
});

pub struct Glyph {
    /// The number of the glyph in the font.
    pub place: u16,
    pub cage: Cage,
    /// False when only the first part of the outline could be read.
    whole: bool,
    /// The readings of the font's name and character table, the preferred one first.
    pub texts: Vec<String>,
    /// The name is in no public list, so that no text layer can come from it.
    pub own: bool,
    /// The character that a program made up from the number in such a name.
    pub coined: Option<char>,
}

pub struct Program {
    pub glyphs: Vec<Glyph>,
    /// The numbers of the glyphs are known to tell their characters.
    pub known: bool,
}

fn usable(c: char) -> bool {
    !c.is_control() && !super::super::decoding::lost(c)
}

fn hexadecimal(digits: &str) -> Option<char> {
    let known = digits
        .bytes()
        .all(|b| b.is_ascii_digit() || (b'A'..=b'F').contains(&b));
    let code = known.then(|| u32::from_str_radix(digits, 16).ok())??;
    char::from_u32(code).filter(|c| usable(*c))
}

/// The text of a glyph name by the rules of the Adobe Glyph List: a suffix
/// after the first full stop is a variant, and an underscore joins parts.
pub fn spelled(name: &str) -> Option<String> {
    let base = name.split('.').next().filter(|base| !base.is_empty())?;
    let mut text = String::new();
    for part in base.split('_') {
        if let Some(c) = NAMES.get(part) {
            text.push(*c);
        } else if let Some(codes) = part.strip_prefix("uni")
            && codes.len() >= 4
            && codes.len().is_multiple_of(4)
            && codes.is_ascii()
        {
            for at in (0..codes.len()).step_by(4) {
                text.push(hexadecimal(&codes[at..at + 4])?);
            }
        } else if let Some(code) = part.strip_prefix('u')
            && (4..=6).contains(&code.len())
        {
            text.push(hexadecimal(code)?);
        } else {
            return None;
        }
    }
    (!text.is_empty()).then_some(text)
}

struct Extent(Cage);

impl Extent {
    fn new() -> Self {
        Self([f32::MAX, f32::MAX, f32::MIN, f32::MIN])
    }

    fn add(&mut self, x: f32, y: f32) {
        let [l, b, r, t] = self.0;
        self.0 = [l.min(x), b.min(y), r.max(x), t.max(y)];
    }

    fn cage(&self, em: f32) -> Option<Cage> {
        let [l, b, r, t] = self.0;
        (r > l && t > b).then(|| self.0.map(|v| v / em))
    }
}

// PDFium measures the control box, which includes the points beside the curve.
impl OutlineBuilder for Extent {
    fn move_to(&mut self, x: f32, y: f32) {
        self.add(x, y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.add(x, y);
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.add(x1, y1);
        self.add(x, y);
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.add(x1, y1);
        self.add(x2, y2);
        self.add(x, y);
    }
    fn close(&mut self) {}
}

/// The characters of each glyph. The faces of a collection can share their outlines
/// and differ in the characters they give them, like Cambria and Cambria Math.
fn table(data: &[u8], face: &ttf_parser::Face<'_>) -> HashMap<u16, Vec<char>> {
    let mut found: HashMap<u16, Vec<char>> = HashMap::new();
    let outlines = |face: &ttf_parser::Face<'_>| {
        let tables = [b"glyf", b"CFF "].map(|name| {
            let table = face.raw_face().table(ttf_parser::Tag::from_bytes(name));
            table.map(<[u8]>::as_ptr)
        });
        (tables, face.number_of_glyphs())
    };
    let others = 1..ttf_parser::fonts_in_collection(data)
        .unwrap_or(1)
        .min(FACES);
    let others = others.filter_map(|at| ttf_parser::Face::parse(data, at).ok());
    let others = others.filter(|other| outlines(other) == outlines(face));
    let faces = std::iter::once(face.clone()).chain(others);
    let tables = faces.filter_map(|face| face.tables().cmap);
    let tables = tables.flat_map(|cmap| cmap.subtables.into_iter());
    for table in tables.filter(|t| t.is_unicode()) {
        table.codepoints(|code| {
            let sound = |c: &char| usable(*c) || symbols::thai(*c).is_some();
            let Some(c) = char::from_u32(code).filter(sound) else {
                return;
            };
            if let Some(GlyphId(id)) = table.glyph_index(code) {
                let known = found.entry(id).or_default();
                if !known.contains(&c) {
                    known.push(c);
                }
            }
        });
    }
    // Icons have the same private codes.
    let thai = found
        .values()
        .flatten()
        .any(|c| ('\u{e01}'..='\u{e5b}').contains(c));
    for known in found.values_mut() {
        known.retain(|c| thai || symbols::thai(*c).is_none());
        for c in known.iter_mut() {
            *c = symbols::thai(*c).unwrap_or(*c);
        }
    }
    found
}

fn readings(name: Option<&str>, codes: Option<&Vec<char>>) -> Vec<String> {
    let mut texts: Vec<String> = name.and_then(spelled).into_iter().collect();
    for c in codes.into_iter().flatten() {
        let text = c.to_string();
        if !texts.contains(&text) {
            texts.push(text);
        }
    }
    texts
}

/// The parts of an index in a CFF font, and where the index ends.
fn index(data: &[u8], at: usize) -> Option<(Vec<Range<usize>>, usize)> {
    let number = |from: usize, size: usize| {
        let bytes = data.get(from..from + size)?.iter();
        Some(bytes.fold(0, |value, byte| value << 8 | usize::from(*byte)))
    };
    let count = number(at, 2)?;
    if count == 0 {
        return Some((Vec::new(), at + 2));
    }
    let size = usize::from(*data.get(at + 2)?).min(4);
    let first = at + 2 + (count + 1) * size;
    let ends = (0..=count).map(|i| Some(first + number(at + 3 + i * size, size)?));
    let ends = ends.collect::<Option<Vec<usize>>>()?;
    let parts = ends.windows(2).map(|pair| pair[0]..pair[1]);
    Some((parts.collect(), *ends.last()?))
}

/// Where the index of the glyph programs of a CFF font begins.
fn programs(data: &[u8]) -> Option<usize> {
    let (_, at) = index(data, usize::from(*data.get(2)?))?;
    let (settings, _) = index(data, at)?;
    let settings = data.get(settings.first()?.clone())?;
    let mut value = 0;
    let mut at = 0;
    while let Some(&byte) = settings.get(at) {
        let next = |i: usize| settings.get(at + i).copied().map(usize::from);
        at += match byte {
            17 => return Some(value),
            28 => {
                value = next(1)? << 8 | next(2)?;
                3
            }
            29 => {
                value = next(1)? << 24 | next(2)? << 16 | next(3)? << 8 | next(4)?;
                5
            }
            30 => {
                2 + (1..)
                    .take_while(|i| next(*i).is_some_and(|b| b & 15 != 15))
                    .count()
            }
            32..=246 => {
                value = usize::from(byte).saturating_sub(139);
                1
            }
            247..=250 => {
                value = (usize::from(byte) - 247) * 256 + next(1)? + 108;
                2
            }
            12 | 251..=254 => 2,
            _ => 1,
        };
    }
    None
}

/// Some converted fonts keep an operator of the Type 1 format before the dots of
/// letters. It draws nothing, but the reader of outlines stops at it. An empty
/// list of hints takes its place.
pub fn mend(data: &mut [u8]) {
    const HINT: u8 = 1;
    if data.first() != Some(&1) {
        return;
    }
    let glyphs = programs(data).and_then(|at| Some(index(data, at)?.0));
    for glyph in glyphs.unwrap_or_default() {
        let Some(code) = data.get_mut(glyph) else {
            continue;
        };
        let mut at = 0;
        while at + 1 < code.len() {
            at += match code[at] {
                12 => {
                    if code[at + 1] == 0 {
                        code[at..at + 2].fill(HINT);
                    }
                    2
                }
                28 => 3,
                247..=254 => 2,
                255 => 5,
                _ => 1,
            };
        }
    }
}

impl Program {
    pub fn read(data: &[u8], title: &str) -> Option<Self> {
        let font = Outlines::of(data)?;
        let em = font.em();
        let codes = match &font {
            Outlines::Table(face) => table(data, face),
            _ => HashMap::new(),
        };
        let known = matches!(font, Outlines::Table(_)) && cambria::numbered(title, font.len());
        let mut glyphs = Vec::new();
        for place in 0..font.len().min(MOST_GLYPHS) {
            let mut extent = Extent::new();
            let whole = font.draw(place, &mut extent).is_some();
            if let Some(cage) = extent.cage(em) {
                let own = font.name(place).and_then(|name| signs::read(name, title));
                let number = known.then(|| cambria::read(place)).flatten();
                glyphs.push(Glyph {
                    place,
                    cage,
                    whole,
                    own: own.is_some(),
                    coined: font.name(place).and_then(signs::coined),
                    texts: match own {
                        Some(text) => vec![text],
                        None => {
                            let mut texts = readings(font.name(place), codes.get(&place));
                            if let Some(c) = number {
                                texts.insert(0, c.into());
                            }
                            texts
                        }
                    },
                });
            }
        }
        (!glyphs.is_empty()).then_some(Self { glyphs, known })
    }

    /// The glyphs whose outline has the measured extent, the nearest first. An
    /// outline that was not read to its end can have any extent around its part.
    pub fn drawn(&self, seen: Cage) -> Vec<&Glyph> {
        let mut found: Vec<(f32, &Glyph)> = self
            .glyphs
            .iter()
            .filter_map(|glyph| match glyph.whole {
                true => Some((apart(seen, glyph.cage)?, glyph)),
                false => within(glyph.cage, seen).then_some((REACH, glyph)),
            })
            .collect();
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        found.into_iter().map(|(_, glyph)| glyph).collect()
    }

    pub fn glyph(&self, place: u16) -> Option<&Glyph> {
        let at = self
            .glyphs
            .binary_search_by_key(&place, |glyph| glyph.place);
        at.ok().map(|at| &self.glyphs[at])
    }

    /// The glyph that the font has for a character.
    pub fn named(&self, c: char) -> Option<&Glyph> {
        let names = |glyph: &&Glyph| glyph.texts.iter().any(|text| single(text) == Some(c));
        self.glyphs.iter().find(names)
    }
}

/// The outline of the glyph at each place, or none where it cannot be drawn.
pub fn sketches(data: &[u8], places: &[u16]) -> Vec<Option<Sketch>> {
    let font = Outlines::of(data);
    let draw = |place: &u16| {
        let font = font.as_ref()?;
        let mut sketch = Sketch::new(font.em());
        sketch.advance = font.draw(*place, &mut sketch)? / font.em();
        Some(sketch)
    };
    places.iter().map(draw).collect()
}

pub fn single(text: &str) -> Option<char> {
    let mut chars = text.chars();
    chars.next().filter(|_| chars.next().is_none())
}

fn within(part: Cage, seen: Cage) -> bool {
    let inside = |i: usize| part[i] >= seen[i] - REACH && part[i + 2] <= seen[i + 2] + REACH;
    inside(0) && inside(1)
}

// For some kinds of font PDFium reports the top one sixty-fourth higher.
pub fn apart(seen: Cage, own: Cage) -> Option<f32> {
    let top = (seen[3] - own[3])
        .abs()
        .min((seen[3] - own[3] * 65.0 / 64.0).abs());
    let far = (0..3).map(|i| (seen[i] - own[i]).abs()).fold(top, f32::max);
    (far <= REACH).then_some(far)
}

const ALIKE: [&str; 15] = [
    "-‐‑‒–—―−\u{ad}\u{2}",
    "'‘’‚‛′`´ʹʼˈ,",
    "\"“”„‟″",
    "·•∙⋅‧.․●",
    "∆Δ",
    "ˆ^",
    "˜~∼",
    "|ǀ∣¦",
    "°º˚ᵒ",
    "/⁄∕",
    "ÐĐ",
    "×✕xX",
    "ß\u{3b2}",
    "øØ⌀∅",
    "∙⦁◦○oOОоΟο0",
];
const FOREIGN: &str = "ΑΒΕΖΗΙΚΜΝΟΡΤΥΧοναρυхАВЕКМНОРСТХаеорсухЅѕІіЈј";
const NATIVE: &str = "ABEZHIKMNOPTYXovapuxABEKMHOPCTXaeopcyxSsIiJj";

pub fn plain(c: char) -> char {
    let at = FOREIGN.chars().position(|foreign| foreign == c);
    at.and_then(|at| NATIVE.chars().nth(at)).unwrap_or(c)
}

/// PDFium turns brackets around in text that runs from right to left.
const BRACKETS: [&str; 8] = ["()", "[]", "{}", "<>", "≤≥", "≪≫", "«»", "‹›"];

/// The sign that stands for a comparison in a line that runs the other way.
pub fn mirrored(sign: char) -> Option<char> {
    const PAIRS: [(char, char); 3] = [('<', '>'), ('≤', '≥'), ('≪', '≫')];
    PAIRS.iter().find_map(|(one, other)| match sign {
        _ if sign == *one => Some(*other),
        _ if sign == *other => Some(*one),
        _ => None,
    })
}

/// Whether a claimed character is a fair transcription of the glyph's text.
pub fn akin(claim: char, text: &str) -> bool {
    let base = |c: char| {
        let first = plain(c.nfkd().next().unwrap_or(c));
        first.to_lowercase().next().unwrap_or(first)
    };
    let marked = |c: char| c.nfkd().count() > 1;
    let near = |c: char| {
        c == claim
            || ALIKE
                .iter()
                .chain(&BRACKETS)
                .any(|set| set.contains(c) && set.contains(claim))
            || (base(c) == base(claim) && (marked(claim) || !marked(c)))
    };
    text.chars().any(near)
        || text
            .nfkc()
            .any(|c| near(c) || claim.nfkc().any(|part| part == c))
}

#[cfg(test)]
mod tests {
    use super::{akin, mend, sketches, spelled};

    #[test]
    fn glyph_names_follow_the_adobe_rules() {
        for (name, text) in [
            ("two.tnum", Some("2")),
            ("five.tf", Some("5")),
            ("f_f_i", Some("ffi")),
            ("uni092A094D0930", Some("प्र")),
            ("u1F600", Some("😀")),
            ("Euro", Some("€")),
            (".notdef", None),
            ("g23", None),
            ("uniE001", None),
            ("unicorn1", None),
        ] {
            assert_eq!(spelled(name).as_deref(), text, "{name}");
        }
        assert!(akin('f', "ﬁ") && akin('–', "-") && akin('A', "a") && akin('Т', "T"));
        assert!(akin(')', "(") && !akin(')', "]"));
        assert!(!akin('(', "2") && !akin('I', "T") && !akin('¤', "€"));
    }

    #[test]
    fn a_font_that_cannot_be_drawn_still_answers_for_each_glyph() {
        assert_eq!(sketches(b"not a font", &[1, 2]).len(), 2);
    }

    #[test]
    fn only_operators_are_replaced_in_glyph_programs() {
        // A header, a name, settings that point to byte 25, and two empty indexes.
        let head = [
            1, 0, 4, 1, 0, 1, 1, 1, 2, b'A', 0, 1, 1, 1, 7, 29, 0, 0, 0, 25, 17, 0, 0, 0, 0,
        ];
        let glyphs = [0, 2, 1, 1, 4, 8, 12, 0, 14, 28, 12, 0, 14];
        let mut font = [&head[..], &glyphs].concat();
        mend(&mut font);
        assert_eq!(font[..head.len()], head);
        assert_eq!(font[head.len() + 6..], [1, 1, 14, 28, 12, 0, 14]);
    }
}
