use librarian_core::layout::Font;
use pdfium_render::prelude::{PdfFontToken, PdfPageTextChar, ToPdfFontToken};
use ttf_parser::{GlyphId, OutlineBuilder, cff};

type Point = (f32, f32);

#[derive(Clone, Copy, Debug)]
pub struct Face {
    stroke: f32,
    stem: Option<f32>,
    leaning: bool,
}

const STEMMED: &str = "lIhnHLFTPEirdb1tpkmuBDR";
const SAMPLE: u16 = 160;

#[derive(Default)]
struct Outline {
    edges: Vec<(Point, Point)>,
    start: Point,
    at: Point,
}

impl Outline {
    fn curve(&mut self, blend: impl Fn(f32) -> Point) {
        for step in 1..=5 {
            let next = blend(step as f32 / 5.0);
            self.edges.push((self.at, next));
            self.at = next;
        }
    }
}

impl OutlineBuilder for Outline {
    fn move_to(&mut self, x: f32, y: f32) {
        self.start = (x, y);
        self.at = self.start;
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.edges.push((self.at, (x, y)));
        self.at = (x, y);
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let from = self.at;
        self.curve(|t| {
            let u = 1.0 - t;
            let mix = |a: f32, b: f32, c: f32| u * u * a + 2.0 * u * t * b + t * t * c;
            (mix(from.0, x1, x), mix(from.1, y1, y))
        });
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let from = self.at;
        self.curve(|t| {
            let u = 1.0 - t;
            let mix = |a: f32, b: f32, c: f32, d: f32| {
                u * u * u * a + 3.0 * u * u * t * b + 3.0 * u * t * t * c + t * t * t * d
            };
            (mix(from.0, x1, x2, x), mix(from.1, y1, y2, y))
        });
    }

    fn close(&mut self) {
        self.edges.push((self.at, self.start));
        self.at = self.start;
    }
}

impl Outline {
    fn stem(&self) -> Option<f32> {
        let heights = self.edges.iter().flat_map(|(a, b)| [a.1, b.1]);
        let (low, high) = heights.fold((f32::MAX, f32::MIN), |(l, h), y| (l.min(y), h.max(y)));
        let width = |level: f32| -> Option<f32> {
            let y = low + level * (high - low);
            let mut hits: Vec<f32> = self
                .edges
                .iter()
                .filter(|(a, b)| (a.1 <= y) != (b.1 <= y))
                .map(|(a, b)| a.0 + (y - a.1) * (b.0 - a.0) / (b.1 - a.1))
                .collect();
            hits.sort_by(f32::total_cmp);
            Some(*hits.get(1)? - *hits.first()?)
        };
        let (below, above) = (width(0.22)?, width(0.4)?);
        ((below - above).abs() <= 0.15 * below.max(above)).then_some((below + above) / 2.0)
    }
}

fn read(
    glyphs: u16,
    em: f32,
    find: impl Fn(char) -> Option<GlyphId>,
    draw: impl Fn(GlyphId, &mut Outline) -> bool,
) -> Option<Face> {
    let (mut area, mut length) = (0.0, 0.0);
    let (mut upright, mut right, mut left) = (0.0, 0.0, 0.0);
    let step = (glyphs / SAMPLE).max(1);
    for id in (1..glyphs).step_by(usize::from(step)) {
        let mut outline = Outline::default();
        if !draw(GlyphId(id), &mut outline) {
            continue;
        }
        let mut signed = 0.0;
        for (a, b) in &outline.edges {
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let size = dx.hypot(dy);
            length += size;
            signed += a.0 * b.1 - b.0 * a.1;
            if dy.abs() >= 0.12 * em {
                let slope = dx / dy;
                if slope.abs() <= 0.04 {
                    upright += size;
                } else if (0.12..=0.45).contains(&slope) {
                    right += size;
                } else if (-0.45..=-0.12).contains(&slope) {
                    left += size;
                }
            }
        }
        area += f32::abs(signed) / 2.0;
    }
    if length < em {
        return None;
    }
    let stem = STEMMED.chars().find_map(|letter| {
        let mut outline = Outline::default();
        draw(find(letter)?, &mut outline).then(|| outline.stem())?
    });
    Some(Face {
        stroke: 2.0 * area / length / em,
        stem: stem.map(|s| s / em),
        leaning: right >= 2.0 * em && right > 3.0 * upright && right > 3.0 * left,
    })
}

pub fn measure(character: &PdfPageTextChar<'_>) -> Option<Face> {
    let object = character.text_object().ok()?;
    let data = object.font().data().ok()?;
    if let Ok(face) = ttf_parser::Face::parse(&data, 0) {
        return read(
            face.number_of_glyphs(),
            f32::from(face.units_per_em()),
            |letter| face.glyph_index(letter),
            |id, outline| face.outline_glyph(id, outline).is_some(),
        );
    }
    let table = cff::Table::parse(&data)?;
    let em = 1.0 / table.matrix().sx.abs().max(1e-6);
    read(
        table.number_of_glyphs(),
        em,
        |letter| {
            let mut name = [0; 4];
            let named = if letter == '1' {
                "one"
            } else {
                letter.encode_utf8(&mut name)
            };
            table.glyph_index_by_name(named)
        },
        |id, outline| table.outline(id, outline).is_ok(),
    )
}

impl Face {
    fn heavier_than(self, other: Self) -> bool {
        match (self.stem, other.stem) {
            (Some(own), Some(body)) => own >= 1.25 * body && own >= body + 0.02,
            _ => self.stroke >= 1.25 * other.stroke,
        }
    }

    /// Preserve groups of like subsets. A different PDF resource alone
    /// does not show a change of weight.
    pub(super) fn contrast(self, first: Self) -> i8 {
        if self.heavier_than(first) {
            1
        } else if first.heavier_than(self) {
            -1
        } else {
            0
        }
    }
}

// Some embedded subsets share even the internal font name, with no
// family or weight. Cache handles only while their PDF page is open.
#[derive(Default)]
pub(super) struct Unlabelled(std::collections::HashMap<PdfFontToken, Option<Face>>);

impl Unlabelled {
    pub(super) fn get(&mut self, ch: &PdfPageTextChar<'_>) -> Option<Face> {
        let object = ch.text_object().ok()?;
        let font = object.font();
        let token = font.token();
        if self.0.len() >= 64 && !self.0.contains_key(&token) {
            return None;
        }
        *self.0.entry(token).or_insert_with(|| {
            if font.is_embedded().ok()? && font.family().is_empty() {
                measure(ch)
            } else {
                None
            }
        })
    }
}

pub fn judge(fonts: &mut [Font], faces: &[Option<Face>], usage: &[usize]) {
    let main = (0..fonts.len())
        .filter(|i| faces[*i].is_some() && !fonts[*i].mono)
        .max_by_key(|i| usage[*i])
        .and_then(|i| faces[i].map(|face| (face, fonts[i].name.clone())));
    for (font, face) in fonts.iter_mut().zip(faces) {
        let Some(face) = face else {
            continue;
        };
        let akin = main.as_ref().is_some_and(|(main, name)| {
            let shared = font
                .name
                .bytes()
                .zip(name.bytes())
                .take_while(|(a, b)| a == b);
            shared.count() >= 5 && face.heavier_than(*main)
        });
        let heavy = !font.mono && face.stem.is_some_and(|stem| stem >= 0.125);
        font.bold |= akin || heavy;
        font.italic |= face.leaning;
    }
}
