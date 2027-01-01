//! A scanned strike can slope a few pixels across a long row of bold
//! type. The normal rule finder requires light paper along most of both
//! sides, which is rare *through* letters. Look inside fresh OCR boxes.
//! This supplies styling only. It cannot add a rule to a table.
use image::GrayImage;
use librarian_core::layout::{Origin, PageInput, StrikeShape, Word};

#[derive(Clone, Copy)]
struct Band {
    left: u32,
    right: u32,
    y: u32,
    em: f32,
}

fn dark(image: &GrayImage, x: u32, y: u32) -> bool {
    image.get_pixel(x, y)[0] < 190
}

fn candidate(w: &Word) -> bool {
    super::read(w)
        && w.origin == Origin::Ocr
        && !w.hidden
        && !w.leftward
        && w.quarter_turns == 0
        && w.scripts.is_empty()
        && w.superscript_start.is_none()
        && w.marks.strike_shape.is_none()
        && !w.text.chars().any(super::barred)
        && w.text.chars().any(char::is_alphanumeric)
}

fn measure(image: &GrayImage, w: &Word, sx: f32, sy: f32, terminal: bool) -> Option<Band> {
    if !candidate(w) {
        return None;
    }
    let em = w.size * sx;
    if !(8.0..=256.0).contains(&em) {
        return None;
    }
    let size = w.size * sy;
    let base = w.baseline * sy;
    let r = w.bbox;
    let left = (r.x * sx).ceil() as u32;
    let right = (r.right() * sx).floor() as u32;
    if right > image.width() {
        return None;
    }
    let width = right.checked_sub(left)?;
    // The last OCR box can include a sliver of paper after the stroke.
    // Try the inset only as a terminal, never as a bridge to another word.
    let inset = if terminal {
        ((em * 0.12).round() as u32).min(width / 10)
    } else {
        0
    };
    let right = right.checked_sub(inset)?;
    let width = width - inset;
    if !(14.0..=128.0).contains(&size) || !(10..=1024).contains(&width) || !base.is_finite() {
        return None;
    }
    let top = (base - 0.50 * size).max((r.y + 0.10 * r.h) * sy).ceil() as u32;
    let end = (base - 0.20 * size).min((r.y + 0.80 * r.h) * sy).floor() as u32;
    let pad = (0.12 * size).round() as u32;
    if top < pad || end >= image.height().saturating_sub(pad) {
        return None;
    }
    // There must be a single thin band of continuous ink, separated by
    // visible paper between glyphs, with type on both sides of the band.
    let mut hits = (top..=end).filter(|&y| {
        (left..right)
            .filter(|&x| !dark(image, x, y))
            .nth(2)
            .is_none()
    });
    let first = hits.next()?;
    let mut last = first;
    for at in hits {
        if at != last + 1 {
            return None;
        }
        last = at;
    }
    if last == first || last - first >= 2 * pad {
        return None;
    }
    let y = first + (last - first).div_ceil(2);
    let (mut paper, mut type_ink) = (0, 0);
    for x in left..right {
        let (a, b) = (dark(image, x, y - pad), dark(image, x, y + pad));
        paper += u32::from(!a && !b);
        type_ink += u32::from(a && b);
    }
    (paper * 8 >= width && type_ink * 8 >= width).then_some(Band { left, right, y, em })
}

type Contact = [Option<u32>; 3];

// Keep only ink that is one horizontal or diagonal step from a
// reachable pixel in the preceding column. Carry the same paths
// through spaces so a row of aligned crossbars cannot restart them.
fn trace(
    image: &GrayImage,
    columns: std::ops::Range<u32>,
    y: u32,
    mut contact: Contact,
) -> Option<Contact> {
    for x in columns {
        contact = [y - 1, y, y + 1].map(|row| {
            (dark(image, x, row)
                && contact
                    .iter()
                    .flatten()
                    .any(|from| row.abs_diff(*from) <= 1))
            .then_some(row)
        });
        if contact == [None; 3] {
            return None;
        }
    }
    Some(contact)
}

impl Band {
    fn paper(self, image: &GrayImage, x: u32) -> bool {
        (self.y - 1..=self.y + 1).all(|y| !dark(image, x, y))
    }

    fn stops(self, image: &GrayImage) -> bool {
        let limit = self
            .right
            .saturating_add((self.em * 0.20).ceil() as u32)
            .min(image.width());
        (self.right..limit.saturating_sub(1))
            .any(|x| self.paper(image, x) && self.paper(image, x + 1))
    }

    fn join(self, image: &GrayImage, prior: Self, paths: Contact) -> Option<Contact> {
        if self.left < prior.right.saturating_sub(2)
            || self.left.saturating_sub(prior.right) as f32 > prior.em
            || self.y.abs_diff(prior.y) > 2
        {
            return None;
        }
        let middle = prior.y.midpoint(self.y);
        let paths = trace(image, prior.right..self.left, middle, paths)?;
        trace(image, self.left.max(prior.right)..self.right, self.y, paths)
    }
}

// OCR can put a live group immediately after the crossed one. The
// strike may touch the opening bracket itself and that glyph masks the
// precise endpoint. Look for a single letter-free gap above and below
// the stroke, close to the textual boundary and the measured stop.
fn bracket_gap(
    image: &GrayImage,
    band: Band,
    w: &Word,
    span: std::ops::Range<u32>,
    sy: f32,
    expected: f32,
    stop: u32,
) -> bool {
    let em = w.size * sy;
    if !(14.0..=128.0).contains(&em) {
        return false;
    }
    let pad = (em * 0.12).round() as u32;
    let top = (w.bbox.y.min(w.scan_bounds().y) * sy).floor() as u32;
    let bottom = (w.bbox.bottom().max(w.baseline) * sy).ceil() as u32;
    if bottom > image.height()
        || bottom.saturating_sub(top) > 2 * em as u32
        || top.saturating_add(2 * pad) > band.y
        || band.y.saturating_add(2 * pad) > bottom
    {
        return false;
    }
    let gap_pad = (band.em * 0.12).round() as u32;
    let clear = |x| {
        (top..band.y - pad)
            .chain(band.y + pad + 1..bottom)
            .all(|y| !dark(image, x, y))
    };
    let mut start = span.start;
    let mut found = false;
    for x in span.clone() {
        if clear(x) {
            continue;
        }
        // Ignore the page margin, normal tracking between letters and
        // wide spaces. The first clear column through the band must
        // occur in this gap or at the very next glyph.
        if start > span.start
            && (gap_pad..=4 * gap_pad).contains(&(x - start))
            && (start.saturating_sub(gap_pad) as f32..=x.saturating_add(gap_pad) as f32)
                .contains(&expected)
            && (start..=x.saturating_add(2 * gap_pad)).contains(&stop)
        {
            if found {
                return false;
            }
            found = true;
        }
        start = x + 1;
    }
    found
}

// Never continue to the far edge of a joined OCR word. The only
// sub-word case we admit is one unambiguous boundary between adjacent
// bracket groups. Check that a measured stop agrees with that boundary.
fn split(image: &GrayImage, tail: Band, paths: Contact, w: &Word, sx: f32, sy: f32) -> Option<u16> {
    if !candidate(w) || w.marks.strikeout || !w.text.is_ascii() {
        return None;
    }
    let left = w.bbox.x * sx;
    let right = w.bbox.right() * sx;
    let width = right - left;
    if !(-2.0..=tail.em).contains(&(left - tail.right as f32))
        || right > image.width() as f32
        || !(12.0..=1024.0).contains(&width)
        || !((w.bbox.y * sy)..(w.bbox.bottom() * sy)).contains(&(tail.y as f32))
        || !(0.20..=0.50).contains(&((w.baseline * sy - tail.y as f32) / (w.size * sy)))
    {
        return None;
    }
    let mut breaks = w
        .text
        .as_bytes()
        .windows(2)
        .enumerate()
        .filter(|(_, pair)| matches!(*pair, b")(" | b"]["));
    let end = breaks.next()?.0 + 1;
    if breaks.next().is_some() || end < 2 || end + 2 > w.text.len() {
        return None;
    }
    let stop = (tail.right..right as u32).find(|&x| tail.paper(image, x))?;
    if stop + 1 >= right as u32 || !tail.paper(image, stop + 1) {
        return None;
    }
    trace(image, tail.right..stop, tail.y, paths)?;
    let measured = (stop as f32 - left) / width;
    let fraction = end as f32 / w.text.len() as f32;
    if !(0.15..=0.85).contains(&measured)
        || !bracket_gap(
            image,
            tail,
            w,
            left.ceil() as u32..right as u32,
            sy,
            left + width * fraction,
            stop,
        )
        || (stop..right as u32)
            .filter(|&x| tail.paper(image, x))
            .count()
            < 4
    {
        return None;
    }
    u16::try_from(end).ok()
}

fn mark(line: &mut [Word], image: &GrayImage, sx: f32, sy: f32) -> usize {
    let Some(mut first) = measure(image, &line[0], sx, sy, false) else {
        return 1;
    };
    // A rounded box can start on bare paper. Only the first word may
    // start a pixel or two late, within the missing-column allowance in
    // measure(). A gap after the first ink must still break the trace.
    let inset = ((first.em * 0.08) as u32).min(2);
    for _ in 0..inset {
        if !first.paper(image, first.left) {
            break;
        }
        first.left += 1;
    }
    let margin = (first.em * 0.25).ceil() as u32;
    if !(first.left.saturating_sub(margin)..first.left.saturating_sub(1))
        .any(|x| first.paper(image, x) && first.paper(image, x + 1))
    {
        return 1;
    }
    let Some(mut paths) = trace(image, first.left..first.right, first.y, [Some(first.y); 3]) else {
        return 1;
    };
    let mut tail = first;
    let mut covered = 1;
    for w in &line[1..] {
        let joined = measure(image, w, sx, sy, false)
            .and_then(|band| band.join(image, tail, paths).map(|path| (band, path)));
        let Some((next, more)) = joined else {
            if covered >= 4
                && let Some(last) = measure(image, w, sx, sy, true)
                && last.join(image, tail, paths).is_some()
                && last.stops(image)
            {
                tail = last;
                covered += 1;
            }
            break;
        };
        paths = more;
        tail = next;
        covered += 1;
    }
    if covered < 5 || ((tail.right - first.left) as f32) < 10.0 * first.em {
        return covered;
    }
    let mut used = covered;
    if !tail.stops(image) {
        let Some(next) = line.get_mut(covered) else {
            return covered;
        };
        let Some(end) = split(image, tail, paths, next, sx, sy) else {
            return covered;
        };
        next.marks.strikeout = true;
        next.marks.strike_shape = Some(StrikeShape::Prefix { end });
        used += 1;
    }
    for word in &mut line[..covered] {
        word.marks.strikeout = true;
    }
    used
}

pub(super) fn observe(page: &mut PageInput, image: &GrayImage, sx: f32, sy: f32) {
    if page.words.iter().any(|w| w.origin != Origin::Ocr) {
        return;
    }
    for line in page.words.chunk_by_mut(|a, b| a.line == b.line) {
        let mut start = 0;
        while start + 5 <= line.len() {
            start += mark(&mut line[start..], image, sx, sy);
        }
    }
}
