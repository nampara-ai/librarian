//! Closed, unambiguous color swatches in displayed page coordinates.
//! This supplements the page art. It never participates in cover exclusion.
use super::{Display, PdfColor, PdfPage, PdfRenderConfig, Rect, Word};
use librarian_core::layout::ColorBox;
use std::collections::BTreeMap;

const LIMIT: usize = 512;

#[derive(Default)]
pub(super) struct Paint {
    squares: Vec<ColorBox>,
    neutral: Vec<ColorBox>,
    neutral_full: bool,
    full: bool,
}

#[derive(Default)]
pub(super) struct Path {
    vertices: [(f32, f32); 5],
    count: usize,
    complete: Vec<Rect>,
    invalid: bool,
}

impl Path {
    pub(super) fn push(&mut self, p: (f32, f32), start: bool, close: bool) {
        if self.invalid {
            return;
        }
        if !p.0.is_finite()
            || !p.1.is_finite()
            || start != (self.count == 0)
            || close != (self.count == 4)
        {
            self.invalid = true;
            return;
        }
        self.vertices[self.count] = p;
        self.count += 1;
        if !close {
            return;
        }
        self.count = 0;
        let [a, b, c, d, end] = self.vertices;
        let horizontal =
            |a: (f32, f32), b: (f32, f32)| (a.1 - b.1).abs() <= 0.05 && (a.0 - b.0).abs() >= 1.;
        let vertical = |a: (f32, f32), b: (f32, f32)| horizontal((a.1, a.0), (b.1, b.0));
        if a != end
            || !(horizontal(a, b) && vertical(b, c) && horizontal(c, d) && vertical(d, a)
                || vertical(a, b) && horizontal(b, c) && vertical(c, d) && horizontal(d, a))
        {
            self.invalid = true;
            return;
        }
        self.complete.push(Rect::new(
            a.0.min(c.0),
            a.1.min(c.1),
            (a.0 - c.0).abs(),
            (a.1 - c.1).abs(),
        ));
    }
}

impl Paint {
    pub(super) fn accept(&mut self, path: Path, outer: Rect, color: &PdfColor) {
        if self.full || path.invalid || path.count != 0 || color.alpha() != 255 {
            return;
        }
        let rgb = [color.red(), color.green(), color.blue()];
        let neutral = rgb.iter().max().unwrap() - rgb.iter().min().unwrap() < 22;
        let Some(span) = path.complete.iter().copied().reduce(|a, b| a.union(&b)) else {
            return;
        };
        if !span.finite()
            || !outer.finite()
            || [
                span.x - outer.x,
                span.y - outer.y,
                span.right() - outer.right(),
                span.bottom() - outer.bottom(),
            ]
            .iter()
            .any(|d| d.abs() > 0.25)
        {
            return;
        }
        if neutral {
            if !self.neutral_full && rgb.iter().any(|&c| (8..246).contains(&c)) {
                if self.neutral.len() + path.complete.len() > LIMIT {
                    self.neutral_full = true;
                    self.neutral.clear();
                } else {
                    self.neutral
                        .extend(path.complete.into_iter().map(|bbox| ColorBox { bbox, rgb }));
                }
            }
            return;
        }
        // A partial page can lose a competing key or a bar. Drop the evidence as a unit.
        if self.squares.len() + path.complete.len() > LIMIT {
            self.full = true;
            self.squares.clear();
            return;
        }
        self.squares
            .extend(path.complete.into_iter().map(|bbox| ColorBox { bbox, rgb }));
    }

    pub(super) fn incomplete(&mut self) {
        self.neutral_full = true;
        self.neutral.clear();
    }

    pub(super) fn finish(
        self,
        page: &PdfPage<'_>,
        display: Display,
        words: &[Word],
    ) -> (Vec<ColorBox>, Vec<ColorBox>) {
        let mut keys = BTreeMap::<_, (usize, bool)>::new();
        for a in &self.squares {
            let (count, key) = keys.entry(a.rgb).or_default();
            *count += 1;
            *key |= a.swatch();
        }
        let named = keys.values().filter(|(n, k)| *n >= 3 && *k).count() >= 2;
        // A source rectangle reports its own RGB. A surrounding
        // transparency group can change what reaches the paper. Store
        // the observed shades independently, including neutral fills.
        let observed = if !self.full
            && !self.neutral_full
            && self.squares.len() + self.neutral.len() <= LIMIT
            && keys.values().filter(|(n, _)| *n >= 4).count() >= 2
            && words
                .iter()
                .filter(|w| !w.hidden && w.excluded.is_none() && w.text.ends_with('%'))
                .take(6)
                .count()
                == 6
        {
            observe(page, display, self.squares.iter().chain(&self.neutral)).unwrap_or_default()
        } else {
            Vec::new()
        };
        (if named { self.squares } else { Vec::new() }, observed)
    }
}

fn observe<'a>(
    page: &PdfPage<'_>,
    display: Display,
    marks: impl Iterator<Item = &'a ColorBox>,
) -> Option<Vec<ColorBox>> {
    if !display.verified_bounds
        || !display.upright
        || display.rotation != 0
        || !page.annotations().is_empty()
    {
        return None;
    }
    let width = page.width().value;
    let height = page.height().value;
    let w = (width * 2.).ceil() as i32;
    let h = (height * 2.).ceil() as i32;
    if !(1..=4096).contains(&w)
        || !(1..=4096).contains(&h)
        || i64::from(w) * i64::from(h) > 3_000_000
    {
        return None;
    }
    let config = PdfRenderConfig::new()
        .set_target_size(w, h)
        .render_form_data(false)
        .limit_render_image_cache_size(true);
    let frame = page.render_with_config(&config).ok()?;
    if frame.width() != w || frame.height() != h {
        return None;
    }
    let bytes = frame.as_rgba_bytes();
    if bytes.len() != w as usize * h as usize * 4 {
        return None;
    }
    let mut out = Vec::new();
    for mark in marks {
        let r = mark.bbox;
        if r.x < 0. || r.y < 0. || r.right() > width || r.bottom() > height {
            continue;
        }
        if let Some((rgb, n, total)) = sample(
            r,
            &bytes,
            w as usize,
            h as usize,
            w as f32 / width,
            h as f32 / height,
        ) && n * 5 > total * 3
            && rgb.iter().any(|&v| v < 246)
        {
            out.push(ColorBox { bbox: r, rgb });
        }
    }
    Some(out)
}

// Keep only interior paint. Compound subpaths may share the PDF
// color yet render as different shades under a parent transparency group.
fn sample(
    r: Rect,
    data: &[u8],
    stride: usize,
    height: usize,
    sx: f32,
    sy: f32,
) -> Option<([u8; 3], usize, usize)> {
    let x0 = (r.x * sx).ceil() as usize;
    let x1 = (r.right() * sx).floor() as usize;
    let y0 = (r.y * sy).ceil() as usize;
    let y1 = (r.bottom() * sy).floor() as usize;
    if !r.finite()
        || r.x < 0.
        || r.y < 0.
        || x1 > stride
        || y1 > height
        || x1 <= x0 + 1
        || y1 <= y0 + 1
    {
        return None;
    }
    let mut counts = std::collections::BTreeMap::<[u8; 3], usize>::new();
    let mut n = 0;
    for y in (y0..y1).step_by((y1 - y0).div_ceil(32)) {
        for x in (x0..x1).step_by((x1 - x0).div_ceil(96)) {
            let pos = (y * stride + x) * 4;
            let &[r, g, b, 255] = data.get(pos..pos + 4)? else {
                return None;
            };
            *counts.entry([r, g, b]).or_default() += 1;
            n += 1;
        }
    }
    counts
        .into_iter()
        .max_by_key(|&(_, n)| n)
        .map(|(rgb, count)| (rgb, count, n))
}
