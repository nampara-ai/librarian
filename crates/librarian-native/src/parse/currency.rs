//! A generic currency scalar is not evidence of any particular currency.
//! Recover only a uniquely positioned Euro outline in a small embedded
//! TrueType subset. Neither the language nor the surrounding amount votes.
use ttf_parser::{Face, GlyphId, OutlineBuilder, Rect};

pub(super) struct Euro([f32; 4]);

fn units(b: Rect, scale: f32) -> [f32; 4] {
    [b.x_min, b.y_min, b.x_max, b.y_max].map(|v| v as f32 * scale)
}

fn near(a: [f32; 4], b: [f32; 4], delta: f32) -> bool {
    a.into_iter().zip(b).all(|(x, y)| (x - y).abs() <= delta)
}

impl Euro {
    pub(super) fn read(data: &[u8]) -> Option<Self> {
        let face = Face::parse(data, 0).ok()?;
        let count = face.number_of_glyphs();
        if !(2..=256).contains(&count)
            || face.is_variable()
            || face.tables().glyf.is_none()
            || face.glyph_index('¤').is_some()
        {
            return None;
        }
        let ids = (0..count).map(GlyphId);
        let mut euro = None;
        for id in ids.clone() {
            match face.glyph_name(id) {
                Some("Euro") if euro.is_none() => euro = Some(id),
                Some("Euro" | "currency" | "uni00A4" | "uni20AC" | "euro") => return None,
                _ => {}
            }
        }
        let id = euro?;
        if face.glyph_index('€').is_some_and(|mapped| mapped != id) {
            return None;
        }
        // Outline only the named, simple glyph. A malformed composite
        // tree must not turn a single currency check into unbounded work.
        let face_tables = face.tables();
        let glyf = face_tables.glyf?;
        let raw = face.raw_face();
        let locations = ttf_parser::loca::Table::parse(
            face_tables.maxp.number_of_glyphs,
            face_tables.head.index_to_location_format,
            raw.table(ttf_parser::Tag::from_bytes(b"loca"))?,
        )?;
        let bytes = raw
            .table(ttf_parser::Tag::from_bytes(b"glyf"))?
            .get(locations.glyph_range(id)?)?;
        if bytes.len() > 4096 || !bytes.starts_with(&3_i16.to_be_bytes()) {
            return None;
        }
        let mut shape = Shape::default();
        let bounds = face.outline_glyph(id, &mut shape)?;
        if glyf.bbox(id)? != bounds || !shape.matches(bounds) {
            return None;
        }
        let scale = 1000. / face.units_per_em() as f32;
        // The PDFium text origin is the advance origin. Some subsets
        // keep a horizontal bearing different from the outline's xMin.
        // Compare ink relative to that origin, without a fitted offset.
        let painted = |gid, b: Rect| {
            let left = face.glyph_hor_side_bearing(gid)? as f32;
            let right = left + (b.x_max as f32 - b.x_min as f32);
            Some([left, b.y_min as f32, right, b.y_max as f32].map(|x| x * scale))
        };
        let target = painted(id, bounds)?;
        // PDFium rounds the four measured edges in 1/1000 em. Reject
        // neighbors well outside that error before matching a character.
        for other in ids.filter(|&g| g != id) {
            if locations.glyph_range(other).is_none() {
                continue;
            }
            let b = glyf.bbox(other)?;
            if near(target, painted(other, b)?, 4.) || near(target, units(b, scale), 4.) {
                return None;
            }
        }
        Some(Self(target))
    }

    pub(super) fn matches(&self, bounds: [f32; 4]) -> bool {
        near(self.0, bounds, 1.1)
    }
}

// Support the construction with two separate horizontal bars and an
// open bowl. Leave joined, composite-looking or ambiguous designs alone.
#[derive(Default)]
struct Shape {
    paths: Vec<Vec<(f32, f32)>>,
    invalid: bool,
}

impl Shape {
    fn point(&mut self, x: f32, y: f32) {
        if let Some(path) = self.paths.last_mut()
            && path.len() < 192
            && x.is_finite()
            && y.is_finite()
        {
            path.push((x, y));
        } else {
            self.invalid = true;
        }
    }

    fn matches(&self, b: Rect) -> bool {
        if self.invalid || self.paths.len() != 3 {
            return false;
        }
        let w = (b.x_max as f32) - b.x_min as f32;
        let h = (b.y_max as f32) - b.y_min as f32;
        if w <= 0. || h <= 0. {
            return false;
        }
        let mut bars = Vec::new();
        let mut bowl = false;
        for path in &self.paths {
            let normalized: Vec<_> = path
                .iter()
                .map(|&(x, y)| ((x - b.x_min as f32) / w, (y - b.y_min as f32) / h))
                .collect();
            if normalized.len() == 4 {
                let mut edges = Vec::new();
                for i in 0..4 {
                    let (x, y) = normalized[i];
                    let (u, v) = normalized[(i + 1) % 4];
                    if (y - v).abs() < 0.002 && (x - u).abs() >= 0.55 && x.min(u) < 0.12 {
                        edges.push(y);
                    }
                }
                if edges.len() != 2 || !(0.02..=0.16).contains(&(edges[0] - edges[1]).abs()) {
                    return false;
                }
                bars.push((edges[0] + edges[1]) / 2.);
            } else {
                let open = normalized
                    .iter()
                    .zip(normalized.iter().cycle().skip(1))
                    .all(|(&(x, y), &(u, v))| {
                        x.max(u) < 0.55 || y.max(v) < 0.36 || y.min(v) > 0.64
                    });
                let top = normalized.iter().any(|&(x, y)| x > 0.75 && y > 0.75);
                let bottom = normalized.iter().any(|&(x, y)| x > 0.75 && y < 0.25);
                let left = normalized
                    .iter()
                    .any(|&(x, y)| x < 0.25 && (0.3..=0.7).contains(&y));
                bowl = open && top && bottom && left;
            }
        }
        bars.sort_by(f32::total_cmp);
        bowl && bars.len() == 2
            && (0.25..0.48).contains(&bars[0])
            && (0.52..0.75).contains(&bars[1])
    }
}

impl OutlineBuilder for Shape {
    fn move_to(&mut self, x: f32, y: f32) {
        if self.paths.len() >= 3 {
            self.invalid = true;
            return;
        }
        self.paths.push(Vec::new());
        self.point(x, y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.point(x, y);
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.point(x1, y1);
        self.point(x, y);
    }
    fn curve_to(&mut self, _: f32, _: f32, _: f32, _: f32, _: f32, _: f32) {
        self.invalid = true;
    }
    fn close(&mut self) {
        if let Some(path) = self.paths.last_mut()
            && path.len() > 1
            && path.first() == path.last()
        {
            path.pop();
        }
    }
}
