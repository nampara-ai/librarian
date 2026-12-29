//! A fill may carry a caption, so a solid-color test can miss a whole text
//! run beneath it. Use the page's actual draw order. Never derive an object
//! identity from its bounds. All state changes are transient, inside the
//! already isolated PDFium document. No page contents are regenerated.
use super::Display;
use crate::studio::JobIssue;
use anyhow::{Context, Result, ensure};
use librarian_core::layout::{Rect, Word};
use pdfium_render::prelude::*;

/// A native text object whose contribution appeared only after removing
/// a later paint operation. The object index is valid for this open page.
pub(super) struct CoveredRun {
    object: usize,
    rect: Rect,
    fills: Vec<usize>,
    /// The same letters are drawn once more, as shapes. Only `hidden` asks for this.
    redrawn: bool,
}

// A failed render restarts with the same object states. Discard the
// inspection document if restoration itself fails. All objects are read
// from the caller's private, unsaved page.
struct Muted<'a>(Option<PdfPageObject<'a>>);

impl Muted<'_> {
    fn restore(&mut self) -> Result<()> {
        if let Some(object) = &mut self.0 {
            object.set_active()?;
            ensure!(object.is_active()?, "Could not restore the inspection view");
            self.0 = None;
        }
        Ok(())
    }
}

impl Drop for Muted<'_> {
    fn drop(&mut self) {
        let _ = self.restore();
    }
}

fn without<T>(
    page: &PdfPage<'_>,
    indices: &[usize],
    read: impl FnOnce() -> Result<T>,
) -> Result<T> {
    let mut guards = Vec::with_capacity(indices.len());
    for &index in indices {
        let object = page.objects().get(index)?;
        ensure!(
            object.is_active()?,
            "Paint order changed during page inspection"
        );
        let mut guard = Muted(Some(object));
        let obj = guard.0.as_mut().context("Incomplete inspection handle")?;
        obj.set_inactive()?;
        ensure!(!obj.is_active()?, "Could not isolate page content");
        guards.push(guard);
    }
    let result = read();
    for guard in guards.iter_mut().rev() {
        guard.restore()?
    }
    result
}

fn bounds(object: &PdfPageObject<'_>, display: Display) -> Result<Rect> {
    let r = object.bounds()?.to_rect();
    let (x, y, u, v) = (
        r.left().value,
        r.bottom().value,
        r.right().value,
        r.top().value,
    );
    Ok(display.rect([(x, y), (x, v), (u, y), (u, v)]))
}

// Return extrema directly. Reconstructing an outer edge as x + width
// can round inward for paths that extend far beyond the page.
#[derive(Clone, Copy)]
struct Extent {
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
}
impl Extent {
    fn of(display: Display, corners: [(f32, f32); 4]) -> Option<Self> {
        let mut result = Self {
            left: f32::MAX,
            top: f32::MAX,
            right: f32::MIN,
            bottom: f32::MIN,
        };
        for (x, y) in corners {
            let (x, y) = display.point(x, y);
            if !x.is_finite() || !y.is_finite() {
                return None;
            }
            result.left = result.left.min(x);
            result.top = result.top.min(y);
            result.right = result.right.max(x);
            result.bottom = result.bottom.max(y);
        }
        (result.right > result.left && result.bottom > result.top).then_some(result)
    }

    fn clear_of(&self, ink: Rect) -> bool {
        let [x, y, right, bottom] = window(ink);
        right < self.left * 2.
            || bottom < self.top * 2.
            || x > self.right * 2.
            || y > self.bottom * 2.
    }
}

fn window(r: Rect) -> [f32; 4] {
    [
        (r.x * 2.).floor() - 4.,
        (r.y * 2.).floor() - 4.,
        (r.right() * 2.).ceil() + 4.,
        (r.bottom() * 2.).ceil() + 4.,
    ]
}

// A path can cover a whole page before clipping (for example, the
// background of a code sample). Prove separation only for a complete,
// closed, four-sided clip. Leave other paths to the pixel check.
fn clip_bounds(object: &PdfPageObject<'_>, display: Display) -> Option<Extent> {
    let paths = object.get_clip_path()?;
    if paths.len() != 1 {
        return None;
    }
    let path = paths.get(0).ok()?;
    if path.len() != 5 {
        return None;
    }
    let mut vertices = [(0., 0.); 5];
    for (i, point) in vertices.iter_mut().enumerate() {
        let segment = path.get(i.try_into().ok()?).ok()?;
        match (i, segment.segment_type()) {
            (0, PdfPathSegmentType::MoveTo) | (1.., PdfPathSegmentType::LineTo) => {}
            _ => return None,
        }
        let (x, y) = segment.point();
        *point = (x.value, y.value);
        // The binding also returns the origin on a failed point read.
        if !x.value.is_finite() || !y.value.is_finite() || *point == (0., 0.) {
            return None;
        }
    }
    let [a, b, c, d, end] = vertices;
    if a != end {
        return None;
    }
    Extent::of(display, [a, b, c, d])
}

// Many table generators paint a set of narrow, widely separated rules
// in one operation. Its outer bounds may span the whole table. Both fill
// rules are confined to the union of the individual closed contours.
// Prove separation only if every segment is accounted for. Strokes may
// extend beyond the vertices. Keep them on the original pixel path.
fn contours(
    path: &PdfPagePathObject<'_>,
    display: Display,
    outer: Rect,
    remaining: &mut u32,
) -> Option<Vec<Extent>> {
    let segments = path.segments();
    let n = segments.len();
    if !(10..=640).contains(&n) || !n.is_multiple_of(5) || path.is_stroked().ok()? {
        return None;
    }
    *remaining = remaining.checked_sub(n)?;
    let pieces = segments.transform(path.matrix().ok()?);
    let mut boxes = Vec::with_capacity(n as usize / 5);
    for first in (0..n).step_by(5) {
        let mut points = [(0., 0.); 5];
        for (k, point) in points.iter_mut().enumerate() {
            let s = pieces.get(first + k as u32).ok()?;
            if s.is_close() != (k == 4) {
                return None;
            }
            match (k, s.segment_type()) {
                (0, PdfPathSegmentType::MoveTo) | (1.., PdfPathSegmentType::LineTo) => {}
                _ => return None,
            }
            // The binding applies the object matrix only on a successful
            // read. A returned origin is ambiguous, even on a valid page.
            let (x, y) = s.point();
            *point = (x.value, y.value);
            if *point == (0., 0.) || !x.value.is_finite() || !y.value.is_finite() {
                return None;
            }
        }
        let [a, b, c, d, end] = points;
        if a != end {
            return None;
        }
        boxes.push(Extent::of(display, [a, b, c, d])?);
    }
    // Require an independent agreement with PDFium in page coordinates.
    let span = boxes.iter().copied().reduce(|a, b| Extent {
        left: a.left.min(b.left),
        top: a.top.min(b.top),
        right: a.right.max(b.right),
        bottom: a.bottom.max(b.bottom),
    })?;
    [
        span.left - outer.x,
        span.top - outer.y,
        span.right - outer.right(),
        span.bottom - outer.bottom(),
    ]
    .into_iter()
    .all(|d| d.abs() <= 0.25)
    .then_some(boxes)
}

const MAX_OBJECTS: usize = 100_000;
const MAX_PAIRS: usize = 8_000_000;
const MAX_WINDOWS: usize = 96;
const MAX_PIXELS: usize = 24_000_000;

// Render just the object and a small surrounding margin. No unbounded
// page bitmap, no disk image, no dependency on fonts or OCR outside PDFium.
fn config(r: Rect, number: u32, background: PdfColor) -> Result<(PdfRenderConfig, i32, i32)> {
    let [x, y, right, bottom] = window(r);
    let w = (right - x) as i32;
    let h = (bottom - y) as i32;
    ensure!(
        (1..=8192).contains(&w) && (1..=8192).contains(&h),
        JobIssue::CoverBudget(number)
    );
    let config = PdfRenderConfig::new()
        .set_clear_color(background)
        .set_fixed_size(w, h)
        .clip(0, 0, w, h)
        .render_form_data(false)
        .limit_render_image_cache_size(true)
        .reset_matrix(PdfMatrix::new(2., 0., 0., 2., -x, -y))?;
    Ok((config, w, h))
}

fn confirmed(
    page: &PdfPage<'_>,
    run: &CoveredRun,
    number: u32,
    remaining: &mut usize,
    check: &mut dyn FnMut() -> Result<()>,
) -> Result<bool> {
    let limit = || JobIssue::CoverBudget(number);
    enum Ink {
        Visible,
        Covered,
        Uncertain,
    }
    let mut inspect = |background| -> Result<Ink> {
        let (config, w, h) = config(run.rect, number, background)?;
        let pixels = (w as usize) * (h as usize);
        let mut view = || -> Result<blake3::Hash> {
            check()?;
            *remaining = remaining.checked_sub(pixels).with_context(limit)?;
            let bitmap = page.render_with_config(&config)?;
            ensure!(
                bitmap.width() == w && bitmap.height() == h,
                "Unexpected cover preview size"
            );
            Ok(blake3::hash(&bitmap.as_raw_bytes()))
        };
        let original = view()?;
        let unchanged = without(page, &[run.object], &mut view)? == original;
        let hidden = unchanged
            && without(page, &run.fills, || {
                let uncovered = view()?;
                Ok(uncovered != original && without(page, &[run.object], &mut view)? != uncovered)
            })?;
        ensure!(
            view()? == original,
            "The inspection view did not return to its original pixels"
        );
        Ok(if !unchanged {
            Ink::Visible
        } else if hidden {
            Ink::Covered
        } else {
            Ink::Uncertain
        })
    };
    match inspect(PdfColor::WHITE)? {
        Ink::Visible => return Ok(false),
        Ink::Covered => return Ok(true),
        Ink::Uncertain => {}
    }
    // Uncovering white text on unpainted paper still shows white. A
    // contrasting backing can confirm a hold, never clear one. Both
    // inspections draw from the same per-page pixel budget.
    ensure!(
        matches!(inspect(PdfColor::BLACK)?, Ink::Covered),
        "The covered text check was inconclusive. Inspect this PDF privately."
    );
    Ok(true)
}

// Only direct page objects are paired here. Nested and partial covers
// still need visual inspection. An ordinary background before text never
// becomes its cover. Bound both rectangle comparisons and raster work.
fn candidates(
    page: &PdfPage<'_>,
    display: Display,
    number: u32,
    check: &mut dyn FnMut() -> Result<()>,
) -> Result<Vec<CoveredRun>> {
    let limit = || JobIssue::CoverBudget(number);
    let mut segments = 65536;
    let objects = page.objects();
    ensure!(objects.len() <= MAX_OBJECTS, limit());
    let mut text: Vec<CoveredRun> = Vec::new();
    let mut pairs = MAX_PAIRS;
    let mut separations = MAX_PAIRS;
    let mut windows = MAX_WINDOWS;
    let mut saw_text = false;
    let mut cursor = 0;
    for i in 0..objects.len() {
        if i > 0 && i.is_multiple_of(512) {
            check()?;
        }
        let obj = objects.get(i)?;
        if matches!(obj, PdfPageObject::Text(_)) {
            saw_text = true;
        }
        let PdfPageObject::Path(ref shape) = obj else {
            continue;
        };
        if !saw_text || matches!(shape.fill_mode()?, PdfPathFillMode::None) {
            continue;
        }
        let rect = bounds(&obj, display)?;
        if !rect.finite() || rect.w <= 0. || rect.h <= 0. || !obj.is_active()? {
            continue;
        }
        // Defer text geometry until there is a later, filled path.
        for j in cursor..i {
            let prior = objects.get(j)?;
            if let PdfPageObject::Text(ref native) = prior
                && native.is_visible()
                && prior.is_active()?
            {
                let ink = bounds(&prior, display)?;
                if ink.finite() && ink.w > 0. && ink.h > 0. {
                    text.push(CoveredRun {
                        object: j,
                        rect: ink,
                        fills: Vec::new(),
                        redrawn: false,
                    });
                }
            }
        }
        cursor = i + 1;
        pairs = pairs.checked_sub(text.len()).with_context(limit)?;
        let mut clip = None;
        let mut parts = None;
        for run in &mut text {
            let r = run.rect;
            if rect.x <= r.x
                && rect.y <= r.y
                && rect.right() >= r.right()
                && rect.bottom() >= r.bottom()
            {
                if clip
                    .get_or_insert_with(|| clip_bounds(&obj, display))
                    .is_some_and(|c| c.clear_of(r))
                {
                    continue;
                }
                if let Some(boxes) =
                    parts.get_or_insert_with(|| contours(shape, display, rect, &mut segments))
                    && boxes.len() <= separations
                {
                    separations -= boxes.len();
                    if boxes.iter().all(|b| b.clear_of(r)) {
                        continue;
                    }
                }
                if run.fills.is_empty() {
                    windows = windows.checked_sub(1).with_context(limit)?;
                }
                ensure!(run.fills.len() < 16, limit());
                run.fills.push(i);
            }
        }
    }
    text.retain(|run| !run.fills.is_empty());
    Ok(text)
}

pub(super) fn inspect(
    page: &PdfPage<'_>,
    display: Display,
    number: u32,
    check: &mut dyn FnMut() -> Result<()>,
) -> Result<Vec<CoveredRun>> {
    let mut pixels = MAX_PIXELS;
    let mut hits = Vec::new();
    for run in candidates(page, display, number, check)? {
        if confirmed(page, &run, number, &mut pixels, check)? {
            hits.push(run);
        }
    }
    Ok(hits)
}

/// Whether the page shows the letters of a hidden text all the same. Some programs
/// draw them once more as shapes, with an outline or a shadow.
fn redrawn(
    page: &PdfPage<'_>,
    run: &CoveredRun,
    number: u32,
    remaining: &mut usize,
    check: &mut dyn FnMut() -> Result<()>,
) -> Result<bool> {
    let (config, w, h) = config(run.rect, number, PdfColor::WHITE)?;
    let (w, h) = (w as usize, h as usize);
    let mut view = || -> Result<Vec<u8>> {
        check()?;
        *remaining = (remaining.checked_sub(w * h)).context(JobIssue::CoverBudget(number))?;
        Ok(page.render_with_config(&config)?.as_raw_bytes())
    };
    let seen = view()?;
    let (with, alone) = without(page, &run.fills, || {
        Ok((view()?, without(page, &[run.object], &mut view)?))
    })?;
    ensure!(
        [&seen, &with, &alone].iter().all(|v| v.len() == 4 * w * h),
        "Unexpected cover preview size"
    );
    Ok(traced(&seen, &with, &alone, w))
}

/// Whether most of the outline of the letters lies on an edge of the page as seen.
/// The letters are where the two other views differ. Four bytes make a pixel.
fn traced(seen: &[u8], with: &[u8], alone: &[u8], w: usize) -> bool {
    const REACH: usize = 2;
    let h = seen.len() / 4 / w.max(1);
    let apart = |a: &[u8], b: &[u8]| a.iter().zip(b).take(3).any(|(a, b)| a.abs_diff(*b) > 48);
    let pixel = |view: &'_ [u8], x: usize, y: usize| -> [u8; 4] {
        let at = 4 * (y * w + x);
        [view[at], view[at + 1], view[at + 2], view[at + 3]]
    };
    let letter = |x: usize, y: usize| apart(&pixel(with, x, y), &pixel(alone, x, y));
    let edge = |x: usize, y: usize| {
        let here = pixel(seen, x, y);
        (x + 1 < w && apart(&here, &pixel(seen, x + 1, y)))
            || (y + 1 < h && apart(&here, &pixel(seen, x, y + 1)))
    };
    let (mut outline, mut met) = (0, 0);
    for y in 1..h.saturating_sub(1) {
        for x in 1..w.saturating_sub(1) {
            let inner =
                letter(x - 1, y) && letter(x + 1, y) && letter(x, y - 1) && letter(x, y + 1);
            if inner || !letter(x, y) {
                continue;
            }
            outline += 1;
            let rows = y.saturating_sub(REACH)..=(y + REACH).min(h - 1);
            let near = |y: usize| {
                let mut columns = x.saturating_sub(REACH)..=(x + REACH).min(w - 1);
                columns.any(|x| edge(x, y))
            };
            met += usize::from(rows.into_iter().any(near));
        }
    }
    outline > 0 && met * 10 >= outline * 7
}

/// The hidden texts of a page that is read all the same. Studio stops at a text
/// that it cannot judge. Here such a text is left to the check of the colours.
/// The second value is false if that happened. The page must then be opened
/// again, because its view may be out of order.
pub(super) fn hidden(
    page: &PdfPage<'_>,
    display: Display,
    number: u32,
    check: &mut dyn FnMut() -> Result<()>,
) -> Result<(Vec<CoveredRun>, bool)> {
    let mut stopped = None;
    let mut asked = || {
        check().map_err(|error| {
            stopped = Some(error);
            anyhow::anyhow!("Stopped")
        })
    };
    let mut pixels = MAX_PIXELS;
    let mut sound = true;
    let mut hits = Vec::new();
    match candidates(page, display, number, &mut asked) {
        Ok(runs) => {
            for mut run in runs {
                let found =
                    confirmed(page, &run, number, &mut pixels, &mut asked).and_then(|found| {
                        run.redrawn =
                            found && redrawn(page, &run, number, &mut pixels, &mut asked)?;
                        Ok(found)
                    });
                match found {
                    Ok(true) => hits.push(run),
                    Ok(false) => {}
                    Err(_) => sound = false,
                }
            }
        }
        Err(_) => sound = false,
    }
    match stopped {
        Some(error) => Err(error),
        None => Ok((hits, sound)),
    }
}

/// The words that hold letters of the hidden texts: first those that hold no
/// other letter, then those that do.
pub(super) fn words_of(
    runs: &[CoveredRun],
    page: &PdfPage<'_>,
    display: Display,
    chars: &PdfPageTextChars<'_>,
    words: &[Word],
    ranges: &[std::ops::Range<usize>],
) -> Result<(Vec<usize>, Vec<usize>)> {
    let same = |run: &&CoveredRun| {
        let object = page.objects().get(run.object).ok();
        object.is_some_and(|o| {
            // The text may have been moved and put back since it was measured.
            let near = |r: Rect| {
                let a = [r.x, r.y, r.right(), r.bottom()];
                let b = [run.rect.x, run.rect.y, run.rect.right(), run.rect.bottom()];
                a.iter().zip(b).all(|(a, b)| (a - b).abs() <= 0.1)
            };
            matches!(o, PdfPageObject::Text(_)) && bounds(&o, display).is_ok_and(near)
        })
    };
    let runs: Vec<&CoveredRun> = runs.iter().filter(same).collect();
    if runs.is_empty() || words.len() != ranges.len() {
        return Ok((Vec::new(), Vec::new()));
    }
    let mut letters = Vec::new();
    for (at, (word, range)) in words.iter().zip(ranges).enumerate() {
        if !runs.iter().any(|run| run.meets(&word.bbox)) {
            continue;
        }
        for index in range.clone() {
            let letter = chars.get(index)?;
            if !letter.is_generated()? {
                letters.push((at, letter));
            }
        }
    }
    // Every handle is bound before the texts are taken from the view.
    let mut owners = Vec::with_capacity(letters.len());
    for (at, letter) in &letters {
        owners.push((*at, PdfPageObject::Text(letter.text_object()?)));
    }
    let objects: Vec<usize> = runs.iter().map(|run| run.object).collect();
    without(page, &objects, || {
        let (mut whole, mut parts) = (Vec::new(), Vec::new());
        for letters in owners.chunk_by(|a, b| a.0 == b.0) {
            let mut gone = 0;
            for (_, owner) in letters {
                gone += usize::from(!owner.is_active()?);
            }
            match gone {
                0 => {}
                all if all == letters.len() => whole.push(letters[0].0),
                _ => parts.push(letters[0].0),
            }
        }
        Ok((whole, parts))
    })
}

pub(super) fn require_visible(
    page: &PdfPage<'_>,
    display: Display,
    number: u32,
    check: &mut dyn FnMut() -> Result<()>,
) -> Result<()> {
    let runs = inspect(page, display, number, check)
        .with_context(|| format!("Cannot complete the cover check on page {number}"))?;
    ensure!(
        runs.is_empty(),
        "Page {number} contains text obscured by a later fill. Inspect a private project in Studio."
    );
    Ok(())
}

impl CoveredRun {
    pub(super) fn place(&self) -> Rect {
        self.rect
    }

    pub(super) fn redrawn(&self) -> bool {
        self.redrawn
    }

    pub(super) fn meets(&self, place: &Rect) -> bool {
        self.rect.intersection_area(place) > 0.
    }

    /// Match the source object, including the interior of words assembled
    /// from several PDF drawing operations. Two objects may share a box.
    pub(super) fn exclude(
        &self,
        page: &PdfPage<'_>,
        number: u32,
        chars: &PdfPageTextChars<'_>,
        words: &mut [Word],
        ranges: &[std::ops::Range<usize>],
        remaining: &mut usize,
    ) -> Result<librarian_core::layout::CoveredText> {
        ensure!(
            words.len() == ranges.len(),
            "Incomplete native cover mapping"
        );
        let limit = || JobIssue::CoverBudget(number);
        *remaining = remaining.checked_sub(words.len()).with_context(limit)?;
        let mut candidates = Vec::new();
        for (i, (word, range)) in words.iter().zip(ranges).enumerate() {
            if self.rect.intersection_area(&word.bbox) <= 0. {
                continue;
            }
            *remaining = remaining.checked_sub(range.len()).with_context(limit)?;
            ensure!(
                range.len() <= 32768 && candidates.len() + range.len() <= 65536,
                limit()
            );
            for index in range.clone() {
                let ch = chars.get(index)?;
                if ch.is_generated()? {
                    continue;
                }
                candidates.push((i, ch));
            }
        }
        // A text object borrows its glyph. Bind every handle before
        // hiding the run, while keeping its owner alive through restoration.
        let mut objects = Vec::new();
        for (i, ch) in &candidates {
            let object = PdfPageObject::Text(ch.text_object()?);
            if object.is_active()? {
                objects.push((*i, object));
            }
        }
        let slots = without(page, &[self.object], || {
            let mut slots = Vec::new();
            for (i, object) in objects {
                let index = u32::try_from(i)?;
                if slots.last() != Some(&index) && !object.is_active()? {
                    words[i].excluded = Some(librarian_core::layout::Exclusion::Covered);
                    slots.push(index);
                }
            }
            Ok(slots)
        })?;
        Ok(librarian_core::layout::CoveredText {
            object: self.object.try_into()?,
            slots,
        })
    }

    /// A different word marked covered in a nearby area is not evidence
    /// about this object. Old projects without the binding require reimport.
    pub(super) fn unaccounted(
        &self,
        p: &librarian_core::layout::PageInput,
        eligible: impl Fn(usize, &Word) -> bool,
    ) -> bool {
        let Some(record) = p
            .covered_text
            .iter()
            .find(|r| r.object as usize == self.object)
        else {
            return true;
        };
        record.slots.is_empty()
            || record.slots.iter().any(|&i| {
                let index = i as usize;
                p.words.get(index).is_none_or(|w| {
                    w.excluded != Some(librarian_core::layout::Exclusion::Covered)
                        || w.origin != librarian_core::layout::Origin::Native
                        || self.rect.intersection_area(&w.bbox) <= 0.
                        || eligible(index, w)
                })
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A sheet of 40 by 40 pixels with the ink that `drawn` gives.
    fn sheet(drawn: impl Fn(usize, usize) -> bool) -> Vec<u8> {
        let pixel = |at: usize| [if drawn(at % 40, at / 40) { 0 } else { 255 }; 4];
        (0..1600).flat_map(pixel).collect()
    }

    #[test]
    fn letters_drawn_again_as_an_outline_are_told_from_a_plain_cover() {
        let ring = |x: usize, y: usize| {
            let far = x.abs_diff(20).max(y.abs_diff(20));
            (6..=10).contains(&far)
        };
        let (paper, text) = (sheet(|_, _| false), sheet(ring));
        let outline = sheet(|x, y| {
            let far = x.abs_diff(20).max(y.abs_diff(20));
            far == 5 || far == 11
        });
        let halves = sheet(|x, _| x < 20);
        assert!(traced(&outline, &text, &paper, 40));
        assert!(!traced(&paper, &text, &paper, 40));
        assert!(!traced(&halves, &text, &paper, 40));
    }
}
