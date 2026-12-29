//! The glyphs of an embedded font, whatever its format.
use super::type1::Type1;
use ttf_parser::{Face, GlyphId, OutlineBuilder, cff};

pub enum Outlines<'a> {
    Table(Box<Face<'a>>),
    Compact(Box<cff::Table<'a>>),
    First(Type1),
}

impl<'a> Outlines<'a> {
    pub fn of(data: &'a [u8]) -> Option<Self> {
        if let Ok(face) = Face::parse(data, 0) {
            return Some(Self::Table(Box::new(face)));
        }
        let compact = cff::Table::parse(data).map(|font| Self::Compact(Box::new(font)));
        compact.or_else(|| Type1::parse(data).map(Self::First))
    }

    pub fn len(&self) -> u16 {
        match self {
            Self::Table(face) => face.number_of_glyphs(),
            Self::Compact(font) => font.number_of_glyphs(),
            Self::First(font) => u16::try_from(font.len()).unwrap_or(u16::MAX),
        }
    }

    /// The size of the letters in the units of the font.
    pub fn em(&self) -> f32 {
        match self {
            Self::Table(face) => f32::from(face.units_per_em()),
            Self::Compact(font) => 1.0 / font.matrix().sx.abs().max(1e-6),
            Self::First(font) => font.em,
        }
    }

    pub fn name(&self, place: u16) -> Option<&str> {
        match self {
            Self::Table(face) => face.glyph_name(GlyphId(place)),
            Self::Compact(font) => font.glyph_name(GlyphId(place)),
            Self::First(font) => font.name(usize::from(place)),
        }
    }

    /// The distance to the next glyph, when the outline was drawn to its end.
    pub fn draw(&self, place: u16, pen: &mut dyn OutlineBuilder) -> Option<f32> {
        let id = GlyphId(place);
        let advance = match self {
            Self::Table(face) => {
                face.outline_glyph(id, pen)?;
                face.glyph_hor_advance(id)
            }
            Self::Compact(font) => {
                font.outline(id, pen).ok()?;
                font.glyph_width(id)
            }
            Self::First(font) => return font.outline(usize::from(place), pen),
        };
        Some(f32::from(advance.unwrap_or_default()))
    }
}
