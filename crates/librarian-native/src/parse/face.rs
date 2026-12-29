use librarian_core::layout::Font;
use pdfium_render::prelude::PdfPageTextChar;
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

/// Whether two fonts of the same name can be parts of one typeface.
pub fn alike(one: &Option<Face>, two: &Option<Face>) -> bool {
    let (Some(one), Some(two)) = (one, two) else {
        return true;
    };
    let near = |a: f32, b: f32, part: f32| (a - b).abs() <= part * a.max(b);
    one.leaning == two.leaning
        && match (one.stem, two.stem) {
            (Some(a), Some(b)) => near(a, b, 0.12),
            _ => near(one.stroke, two.stroke, 0.2),
        }
}

/// The name that an embedded font has for itself, where the file has only a made-up one.
pub fn own_name(name: &str, data: &[u8]) -> Option<String> {
    const FULL: u16 = 4;
    const POSTSCRIPT: u16 = 6;
    if !generated(name) {
        return None;
    }
    let face = ttf_parser::Face::parse(data, 0).ok()?;
    let read = |id: u16| {
        let mut names = face.names().into_iter().filter(|own| own.name_id == id);
        names.find_map(|own| {
            let plain = || String::from_utf8(own.name.to_vec()).ok();
            let own = own.to_string().or_else(plain)?;
            let letters = own.chars().filter(|c| c.is_alphabetic()).count();
            (letters >= 3 && !generated(&own)).then_some(own)
        })
    };
    read(POSTSCRIPT).or_else(|| read(FULL))
}

/// Printer drivers and converters give names such as `F3`, `TT287t00` or none at all.
fn generated(name: &str) -> bool {
    let name = name.rsplit('+').next().unwrap_or_default();
    let digits = |rest: &str| rest.bytes().all(|b| b.is_ascii_digit());
    digits(name.strip_prefix(['F', 'T', 'R', 'C']).unwrap_or(name))
        || name
            .strip_prefix("DLF-")
            .is_some_and(|rest| rest.split('-').all(digits))
        || name.strip_prefix("TT").is_some_and(|rest| {
            rest.rsplit_once(['t', 'o']).is_some_and(|(code, part)| {
                digits(part) && code.bytes().all(|b| b.is_ascii_hexdigit())
            })
        })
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
            let heavier = match (face.stem, main.stem) {
                (Some(own), Some(body)) => own >= 1.25 * body && own >= body + 0.02,
                _ => face.stroke >= 1.25 * main.stroke,
            };
            (generated(&font.name) || shared.count() >= 5) && heavier
        });
        let heavy = !font.mono && face.stem.is_some_and(|stem| stem >= 0.125);
        font.bold |= akin || heavy;
        font.italic |= face.leaning;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_weight_of_a_font_with_a_made_up_name_is_measured() {
        let face = |stem| {
            Some(Face {
                stroke: stem,
                stem: Some(stem),
                leaning: false,
            })
        };
        let bold = |names: [&str; 2]| {
            let mut fonts = names.map(|name| Font {
                name: name.into(),
                ..Font::default()
            });
            judge(&mut fonts, &[face(0.074), face(0.111)], &[900, 40]);
            [fonts[0].bold, fonts[1].bold]
        };
        let drivers = [
            "TT288t00",
            "TTE1D2A40t00",
            "TT1C718o00",
            "DLF-1-0-1174145072",
        ];
        for heavy in drivers.into_iter().chain(["F3", "CIDFont+F2", ""]) {
            assert_eq!(bold(["TT287t00", heavy]), [false, true], "{heavy}");
        }
        // A heavier typeface of its own is not the bold face of another.
        for heavy in ["Futura-Medium", "CMR5", "TTNorms", "Trebuchet"] {
            assert_eq!(bold(["Garamond", heavy]), [false, false], "{heavy}");
        }
    }
}
