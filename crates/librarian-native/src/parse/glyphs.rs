use super::fluency::Fluency;
use pdfium_render::prelude::*;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;
use std::sync::OnceLock;
use ttf_parser::gsub::SubstitutionSubtable;
use ttf_parser::opentype_layout::Coverage;
use ttf_parser::{Face, GlyphId};
use unicode_normalization::char::is_combining_mark;

const CLEAR: f32 = 0.2;
const BETTER: f32 = 0.3;
const NOISE: f32 = 0.06;
const NESTED: usize = 4;

const OFFICE: &str = concat!(
    " !\"#$%&'()*+,-./0123456789:;<=>?@ABCDEFGHIJKLMNOPQRSTUVWXYZ[\\]^_`",
    "abcdefghijklmnopqrstuvwxyz{|}~",
    "ÄÅÇÉÑÖÜáàâäãåçéèêëíìîïñóòôöõúùûü†°¢£§•¶ß®©™´¨≠ÆØ∞±≤≥¥µ∂∑∏π∫ªºΩæø",
    "¿¡¬√ƒ≈∆«»…ÀÃÕŒœ–—“”‘’÷◊ÿŸ⁄€‹›ﬁﬂ‡·‚„‰ÂÊÁËÈÍÎÏÌÓÔÒÚÛÙıˆ˜¯˘˙˚¸˝˛ˇ",
    "ŁłŠšŽž¦ÐðÝýÞþ−×¹²³½¼¾₣ĞğİŞşĆćČčđ"
);

const LATIN: &str = concat!(
    " !\"#$%&'()*+,-./0123456789:;<=>?@ABCDEFGHIJKLMNOPQRSTUVWXYZ[\\]^_`",
    "abcdefghijklmnopqrstuvwxyz{|}~",
    "\u{a0}¡¢£¤¥¦§¨©ª«¬\u{ad}®¯°±²³´µ¶·¸¹º»¼½¾¿ÀÁÂÃÄÅÆÇÈÉÊËÌÍÎÏÐÑÒÓÔÕÖ×ØÙÚÛÜÝÞß",
    "àáâãäåæçèéêëìíîïðñòóôõö÷øùúûüýþÿ"
);

const ADOBE: &str = concat!(
    " !\"#$%&’()*+,-./0123456789:;<=>?@ABCDEFGHIJKLMNOPQRSTUVWXYZ[\\]^_‘",
    "abcdefghijklmnopqrstuvwxyz{|}~",
    "¡¢£⁄¥ƒ§¤'“«‹›ﬁﬂ–†‡·¶•‚„”»…‰¿`´ˆ˜¯˘˙¨˚¸˝˛ˇ—ÆªŁØŒºæıłøœß",
    "¹¬µ™Ð½±Þ¼÷¦°þ¾²®−ð×³©",
    "ÁÂÄÀÅÃÇÉÊËÈÍÎÏÌÑÓÔÖÒÕŠÚÛÜÙÝŸŽáâäàåãçéêëèíîïìñóôöòõšúûüùýÿž"
);

#[derive(Clone, Copy, PartialEq)]
enum Way {
    Font,
    Office,
    Latin,
    Adobe,
}

struct Key {
    way: Way,
    table: HashMap<u32, String>,
}

#[derive(Default)]
pub struct Glyphs {
    known: HashMap<(String, blake3::Hash), Option<Rc<Key>>>,
    proven: Vec<Way>,
}

struct Mark {
    index: usize,
    code: u32,
    lost: bool,
}

fn private(c: char) -> bool {
    matches!(u32::from(c), 0xe000..=0xf8ff | 0xf0000..)
}

fn covered(coverage: Coverage<'_>) -> Vec<GlyphId> {
    match coverage {
        Coverage::Format1 { glyphs } => glyphs.into_iter().collect(),
        Coverage::Format2 { records } => records
            .into_iter()
            .flat_map(|range| (range.start.0..=range.end.0).map(GlyphId))
            .collect(),
    }
}

fn substitutions(face: &Face<'_>) -> Vec<(GlyphId, Vec<GlyphId>)> {
    let mut made = Vec::new();
    let lookups = face.tables().gsub.map(|table| table.lookups);
    let tables = lookups.into_iter().flatten().flat_map(|lookup| {
        let tables = lookup.subtables;
        tables.into_iter::<SubstitutionSubtable>()
    });
    for table in tables {
        let first = covered(table.coverage());
        for (at, from) in (0u16..).zip(first) {
            match table {
                SubstitutionSubtable::Single(ref single) => match *single {
                    ttf_parser::gsub::SingleSubstitution::Format1 { delta, .. } => {
                        made.push((GlyphId(from.0.wrapping_add_signed(delta)), vec![from]));
                    }
                    ttf_parser::gsub::SingleSubstitution::Format2 { substitutes, .. } => {
                        made.extend(substitutes.get(at).map(|to| (to, vec![from])));
                    }
                },
                SubstitutionSubtable::Alternate(ref choice) => {
                    let set = choice.alternate_sets.get(at);
                    let all = set.into_iter().flat_map(|set| set.alternates);
                    made.extend(all.map(|to| (to, vec![from])));
                }
                SubstitutionSubtable::Ligature(ref ligature) => {
                    let set = ligature.ligature_sets.get(at);
                    made.extend(set.into_iter().flatten().map(|joined| {
                        let mut parts = vec![from];
                        parts.extend(joined.components);
                        (joined.glyph, parts)
                    }));
                }
                _ => {}
            }
        }
    }
    made
}

fn embedded(data: &[u8]) -> Option<HashMap<u32, String>> {
    let face = Face::parse(data, 0).ok()?;
    let mut letters: HashMap<u32, char> = HashMap::new();
    for part in face.tables().cmap?.subtables {
        if !part.is_unicode() {
            continue;
        }
        part.codepoints(|code| {
            let Some(c) = char::from_u32(code).filter(|c| !private(*c) && !c.is_control()) else {
                return;
            };
            if let Some(GlyphId(glyph)) = part.glyph_index(code) {
                let held = letters.entry(u32::from(glyph)).or_insert(c);
                *held = c.min(*held);
            }
        });
    }
    if letters.is_empty() {
        return None;
    }
    let mut table: HashMap<u32, String> = letters.into_iter().map(|(g, c)| (g, c.into())).collect();
    let made = substitutions(&face);
    for _ in 0..NESTED {
        let before = table.len();
        for (to, from) in &made {
            let to = u32::from(to.0);
            if !table.contains_key(&to) {
                let parts = from.iter().map(|g| table.get(&u32::from(g.0)));
                if let Some(text) = parts.map(|part| part.map(String::as_str)).collect() {
                    table.insert(to, text);
                }
            }
        }
        if table.len() == before {
            break;
        }
    }
    Some(table)
}

fn ordered(letters: &str, from: u32) -> HashMap<u32, String> {
    (from..).zip(letters.chars().map(String::from)).collect()
}

impl Key {
    fn covers(&self, marks: &[Mark]) -> f32 {
        let lost = marks.iter().filter(|m| m.lost);
        let known = lost.clone().filter(|m| self.table.contains_key(&m.code));
        known.count() as f32 / lost.count().max(1) as f32
    }

    fn noise(&self, marks: &[Mark]) -> f32 {
        let read = || {
            let lost = marks.iter().filter(|m| m.lost);
            lost.flat_map(|m| self.read(m).chars())
                .filter(|c| !c.is_whitespace())
        };
        let common = |c: &char| {
            c.is_alphanumeric()
                || is_combining_mark(*c)
                || ".,:;-()/%'\"’‘“”„–—•…?!§€\u{200c}\u{200d}".contains(*c)
        };
        let odd = read().filter(|c| !common(c)).count();
        odd as f32 / read().count().max(1) as f32
    }

    fn read(&self, mark: &Mark) -> &str {
        self.table.get(&mark.code).map_or("\u{fffd}", |text| text)
    }
}

static SOUND: OnceLock<Option<bool>> = OnceLock::new();

pub fn learn(page: &PdfPage<'_>) {
    SOUND.get_or_init(|| {
        let text = page.text().ok()?;
        let first = text.chars().get(0).ok()?;
        first.has_unicode_map_error().ok()
    });
}

fn lost(character: &PdfPageTextChar<'_>) -> bool {
    let sound = SOUND.get().copied().flatten();
    character
        .has_unicode_map_error()
        .is_ok_and(|flag| sound.is_some_and(|sound| flag != sound))
}

fn fluency(marks: &[Mark], key: Option<&Key>) -> Option<f32> {
    let mut fluency = Fluency::default();
    let mut word = String::new();
    let mut last = 0;
    for mark in marks {
        if mark.index > last + 1 {
            fluency.add(&std::mem::take(&mut word));
        }
        last = mark.index;
        match key {
            Some(key) if mark.lost => word.push_str(key.read(mark)),
            _ => word.extend(char::from_u32(mark.code)),
        }
        if word.ends_with(|c: char| c.is_whitespace() || c.is_control()) {
            word.pop();
            fluency.add(&std::mem::take(&mut word));
        }
    }
    fluency.add(&word);
    fluency.margin()
}

impl Glyphs {
    pub fn survey(&mut self, chars: &PdfPageTextChars<'_>) -> HashMap<usize, String> {
        let telling = |c: &PdfPageTextChar<'_>| matches!(c.unicode_value(), 1 | 3..=8 | 11 | 12 | 14..=31 | 0x100..=0x24f);
        if !chars.iter().any(|c| telling(&c) && lost(&c)) {
            return HashMap::new();
        }
        let mut fonts: BTreeMap<String, Vec<Mark>> = BTreeMap::new();
        for character in chars.iter() {
            fonts.entry(character.font_name()).or_default().push(Mark {
                index: character.index(),
                code: character.unicode_value(),
                lost: lost(&character),
            });
        }
        let mut fonts: Vec<(String, Vec<Mark>)> = fonts
            .into_iter()
            .filter(|(_, marks)| marks.iter().any(|m| m.lost))
            .collect();
        fonts.sort_by_key(|(_, marks)| std::cmp::Reverse(marks.len()));
        let mut read = HashMap::new();
        for (name, marks) in fonts {
            if let Some(key) = self.key(name, &marks, chars) {
                let lost = marks.iter().filter(|m| m.lost);
                read.extend(lost.map(|m| (m.index, key.read(m).to_owned())));
            }
        }
        read
    }

    fn key(
        &mut self,
        name: String,
        marks: &[Mark],
        chars: &PdfPageTextChars<'_>,
    ) -> Option<Rc<Key>> {
        let data = marks
            .iter()
            .filter(|m| m.lost)
            .find_map(|m| {
                let character = chars.get(m.index).ok()?;
                let object = character.text_object().ok()?;
                object.font().data().ok()
            })
            .unwrap_or_default();
        let known = (name, blake3::hash(&data));
        if let Some(Some(key)) = self.known.get(&known) {
            return Some(key.clone());
        }
        let raw = fluency(marks, None);
        let lost = marks.iter().filter(|m| m.lost).count() as f32 / marks.len() as f32;
        let better = BETTER * (3.0 * lost).min(1.0);
        let unprinted = marks.iter().filter(|m| m.lost && m.code < 0x20).count();
        let blank = unprinted * 5 >= marks.len();
        let ways = [
            embedded(&data).map(|table| (Way::Font, table)),
            Some((Way::Office, ordered(OFFICE, 3))),
            Some((Way::Latin, ordered(LATIN, 3))),
            Some((Way::Adobe, ordered(ADOBE, 1))),
        ];
        let mut best: Option<(f32, Key)> = None;
        for (way, table) in ways.into_iter().flatten() {
            let key = Key { way, table };
            let noise = key.noise(marks);
            let covers = key.covers(marks);
            let clear = if way == Way::Font { CLEAR } else { 2.5 * CLEAR };
            let margin = match fluency(marks, Some(&key)) {
                Some(margin)
                    if covers >= 0.9
                        && noise <= NOISE
                        && margin >= clear
                        && raw.map_or(blank, |raw| margin >= raw + better) =>
                {
                    margin - 5.0 * noise
                }
                None if covers == 1.0
                    && self.proven.contains(&way)
                    && raw.map_or(blank, |raw| raw < 0.0) =>
                {
                    0.0
                }
                _ => continue,
            };
            if best.as_ref().is_none_or(|(held, _)| margin > *held) {
                best = Some((margin, key));
            }
            if way == Way::Font {
                break;
            }
        }
        let key = best.map(|(margin, key)| {
            if margin > 0.0 && !self.proven.contains(&key.way) {
                self.proven.push(key.way);
            }
            Rc::new(key)
        });
        self.known.insert(known, key.clone());
        key
    }
}
