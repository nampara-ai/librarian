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
    search: Extent,
    fills: Vec<usize>,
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

/// Mute a glyph's own drawing operation, including when it belongs to a
/// Form. Restoration failures take precedence over a failed inspection.
pub(super) fn without_text<T>(
    text: PdfPageTextObject<'_>,
    inspect: impl FnOnce() -> Result<T>,
) -> Result<T> {
    let object = PdfPageObject::Text(text);
    ensure!(object.is_active()?, Inconclusive);
    let mut guard = Muted(Some(object));
    let trial = (|| {
        let object = guard.0.as_mut().ok_or(Inconclusive)?;
        object.set_inactive()?;
        ensure!(!object.is_active()?, Inconclusive);
        inspect()
    })();
    guard.restore()?;
    trial
}

pub(super) fn without<T>(
    page: &PdfPage<'_>,
    indices: &[usize],
    read: impl FnOnce() -> Result<T>,
) -> Result<T> {
    let mut guards = Vec::with_capacity(indices.len());
    let result = (|| {
        for &index in indices {
            let object = page.objects().get(index)?;
            ensure!(
                object.is_active()?,
                "Paint order changed during page inspection"
            );
            guards.push(Muted(Some(object)));
            let obj = guards
                .last_mut()
                .and_then(|guard| guard.0.as_mut())
                .context("Incomplete inspection handle")?;
            obj.set_inactive()?;
            ensure!(!obj.is_active()?, "Could not isolate page content");
        }
        read()
    })();
    // Attempt every restoration even if setup failed halfway. A
    // restoration error takes precedence over the inspection result.
    let mut restored = Ok(());
    for guard in guards.iter_mut().rev() {
        restored = restored.and(guard.restore());
    }
    restored?;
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
    // A clipped character may straddle an edge of a later fill. Use the
    // portion inside the clip only for finding potential covers. The run
    // keeps its original ink box for both pixel checks and source mapping.
    // A missing or disjoint clip must not discard an existing candidate.
    fn search_box(ink: Rect, clip: Option<Self>) -> Self {
        let full = Self {
            left: ink.x,
            top: ink.y,
            right: ink.right(),
            bottom: ink.bottom(),
        };
        let Some(c) = clip else { return full };
        let overlap = Self {
            left: full.left.max(c.left),
            top: full.top.max(c.top),
            right: full.right.min(c.right),
            bottom: full.bottom.min(c.bottom),
        };
        if overlap.right > overlap.left && overlap.bottom > overlap.top {
            overlap
        } else {
            full
        }
    }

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
    Extent::of(display, super::clip::corners(object)?)
}

// A missing or ambiguous clip supplies no negative evidence. Use
// the same padded, outward-rounded window as the cover inspection.
pub(super) fn outside_clip(object: &PdfPageObject<'_>, display: Display, rect: Rect) -> bool {
    display.verified_bounds
        && display.upright
        && display.rotation == 0
        && rect.finite()
        && rect.w >= 0.
        && rect.h >= 0.
        && clip_bounds(object, display).is_some_and(|clip| clip.clear_of(rect))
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
// A full check can render five times on each background. Charge only
// the actual views, with the same per-inspection render and pixel ceilings.
const MAX_VIEWS: usize = MAX_WINDOWS * 10;
const MAX_PIXELS: usize = 24_000_000;

// On dense pages reuse a reference and its restoration across a short
// run of neighbours. Never mute two text objects at once. A change must
// show a printed edge inside the tested object's own on-page footprint.
// Everything else still needs its ordinary isolated inspection.
const STRIP: usize = 4;
fn printed_runs(
    page: &PdfPage<'_>,
    runs: &[CoveredRun],
    number: u32,
    views: &mut usize,
    pixels: &mut usize,
    check: &mut dyn FnMut() -> Result<()>,
) -> Result<[bool; STRIP]> {
    let mut seen = [false; STRIP];
    if runs.len() < 2 {
        return Ok(seen);
    }
    let area = runs
        .iter()
        .map(|run| run.rect)
        .reduce(|a, b| a.union(&b))
        .ok_or(Inconclusive)?;
    let [x, y, r, b] = window(area);
    let (w, h) = ((r - x) as i32, (b - y) as i32);
    if !(1..=8192).contains(&w) || !(1..=8192).contains(&h) {
        return Ok(seen);
    }
    let size = w as usize * h as usize;
    // Widely separated objects can form a very large rectangle. Cap both
    // temporary rasters together at 2 MiB, then fall back to single crops.
    if size > 256 * 1024 {
        return Ok(seen);
    }
    let limit = || JobIssue::CoverBudget(number);
    let sheet = (page.width().value * 2., page.height().value * 2.);
    let config = PdfRenderConfig::new()
        .set_clear_color(PdfColor::WHITE)
        .set_fixed_size(w, h)
        .clip(0, 0, w, h)
        .render_form_data(false)
        .limit_render_image_cache_size(true)
        .reset_matrix(PdfMatrix::new(2., 0., 0., 2., -x, -y))?;
    let mut render = || -> Result<Vec<u8>> {
        check()?;
        *views = views.checked_sub(1).ok_or_else(limit)?;
        *pixels = pixels.checked_sub(size).ok_or_else(limit)?;
        let bitmap = page.render_with_config(&config)?;
        ensure!(bitmap.width() == w && bitmap.height() == h, Inconclusive);
        let bytes = bitmap.as_rgba_bytes();
        ensure!(bytes.len() == 4 * size, Inconclusive);
        Ok(bytes)
    };
    let base = render()?;
    for (run, found) in runs.iter().zip(&mut seen) {
        let ink = run.rect;
        let x0 = (ink.x * 2. - x).floor() as usize;
        let x1 = (ink.right() * 2. - x).ceil() as usize;
        let y0 = (ink.y * 2. - y).floor() as usize;
        let y1 = (ink.bottom() * 2. - y).ceil() as usize;
        if x1 > w as usize
            || y1 > h as usize
            || !matches!(page.objects().get(run.object)?,
            PdfPageObject::Text(t) if t.render_mode()==PdfPageTextRenderMode::FilledUnstroked)
        {
            continue;
        }
        let trial = without(page, &[run.object], &mut render)?;
        *found = (y0..y1).any(|row| {
            let py = y + row as f32;
            py >= 2.
                && py + 3. <= sheet.1
                && (x0..x1).any(|col| {
                    let px = x + col as f32;
                    px >= 2.
                        && px + 3. <= sheet.0
                        && printed_edge(&base, &trial, w as usize, row * w as usize + col)
                })
        });
    }
    ensure!(base == render()?, Inconclusive);
    Ok(seen)
}

// Render just the object and a small surrounding margin. No unbounded
// page bitmap, no disk image, no dependency on fonts or OCR outside PDFium.
fn confirmed(
    page: &PdfPage<'_>,
    run: &CoveredRun,
    number: u32,
    views: &mut usize,
    remaining: &mut usize,
    check: &mut dyn FnMut() -> Result<()>,
) -> Result<bool> {
    let limit = || JobIssue::CoverBudget(number);
    let [x, y, right, bottom] = window(run.rect);
    let w = (right - x) as i32;
    let h = (bottom - y) as i32;
    ensure!((1..=8192).contains(&w) && (1..=8192).contains(&h), limit());
    let pixels = (w as usize) * (h as usize);
    enum Ink {
        Visible,
        Covered,
        Uncertain,
    }
    let mut inspect = |background| -> Result<Ink> {
        let config = PdfRenderConfig::new()
            .set_clear_color(background)
            .set_fixed_size(w, h)
            .clip(0, 0, w, h)
            .render_form_data(false)
            .limit_render_image_cache_size(true)
            .reset_matrix(PdfMatrix::new(2., 0., 0., 2., -x, -y))?;
        let mut view = || -> Result<blake3::Hash> {
            check()?;
            *views = views.checked_sub(1).with_context(limit)?;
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
    match inspect(PdfColor::BLACK)? {
        Ink::Covered => Ok(true),
        Ink::Visible => Err(Inconclusive.into()),
        Ink::Uncertain => Err(NoInk(run.object).into()),
    }
}

// An inconclusive comparison can be a second copy of a chart that the
// generator placed entirely outside its own clipping window. Do not make
// those glyphs available as a hidden transcript. Retry on a private page
// with only the provably clipped objects inactive and repeat every cover
// check. This path is never used to approve previously stored evidence.
#[derive(Debug, thiserror::Error)]
#[error("The covered text check was inconclusive. Inspect this PDF privately.")]
pub(super) struct Inconclusive;

// A second inspection is allowed only for a specific run that produced
// no detectable ink on either background. A confirmed cover or a change
// on the black background is never a reason to try another transcript.
#[derive(Debug, thiserror::Error)]
#[error("The covered text check was inconclusive. Inspect this PDF privately.")]
pub(super) struct NoInk(pub(super) usize);

fn clipped(obj: &PdfPageObject<'_>, display: Display) -> Result<bool> {
    // Some generators clip the enclosing form instead of each individual
    // text run. Only a text-only direct child in the page coordinate system
    // can use that evidence. Never infer a clip from an empty raster.
    if let PdfPageObject::XObjectForm(form) = obj {
        if !(1..=8).contains(&form.len()) || !obj.is_active()? {
            return Ok(false);
        }
        let Some(clip) = clip_bounds(obj, display) else {
            return Ok(false);
        };
        let m = obj.matrix()?;
        if [m.a(), m.b(), m.c(), m.d(), m.e(), m.f()] != [1., 0., 0., 1., 0., 0.] {
            return Ok(false);
        }
        let apart = |r: Rect| r.finite() && r.w > 0. && r.h > 0. && clip.clear_of(r);
        if !apart(bounds(obj, display)?) {
            return Ok(false);
        }
        for j in 0..form.len() {
            let child = form.get(j)?;
            if !matches!(&child,PdfPageObject::Text(t) if t.render_mode()==PdfPageTextRenderMode::FilledUnstroked)
                || !child.is_active()?
                || !apart(bounds(&child, display)?)
            {
                return Ok(false);
            }
        }
        return Ok(true);
    }
    let PdfPageObject::Text(text) = obj else {
        return Ok(false);
    };
    if text.render_mode() != PdfPageTextRenderMode::FilledUnstroked || !obj.is_active()? {
        return Ok(false);
    }
    let Some(clip) = clip_bounds(obj, display) else {
        return Ok(false);
    };
    let ink = bounds(obj, display)?;
    Ok(ink.finite() && ink.w > 0. && ink.h > 0. && clip.clear_of(ink))
}

// Only owned glyph evidence leaves this view. Keep the order and
// multiplicity of coincident glyphs. Whitespace generated by PDFium
// has no owning object and may change with the set of active objects.
// chars_for_object compares PDFium object handles within this text
// view. Tie them to page indices while the view is live. Neither bounds
// nor matching text distinguish coincident copies.
// A glyph can be drawn directly on the page or by a direct text child
// of a Form XObject. A reused handle or deeper owner is ambiguous here.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
struct Owner {
    root: usize,
    child: Option<usize>,
}
#[derive(PartialEq, Eq)]
struct Glyph {
    owner: Owner,
    value: u32,
    metrics: [u32; 7],
}
struct Owners<'a> {
    removed: &'a [usize],
    remaining: usize,
}
impl Owners<'_> {
    fn collect<'p>(
        &mut self,
        page: &'p PdfPage<'_>,
        text: &PdfPageText<'_>,
        number: u32,
        check: &mut dyn FnMut() -> Result<()>,
    ) -> Result<Vec<Option<Owner>>> {
        let limit = || JobIssue::CoverBudget(number);
        let n = usize::try_from(text.len()).map_err(|_| Inconclusive)?;
        ensure!(n > 0 && n <= 100_000, limit());
        let roots = page.objects().len();
        let mut objects = MAX_OBJECTS.checked_sub(roots).ok_or_else(limit)?;
        let mut active = Vec::new();
        let mut note = |object: PdfPageObject<'p>, owner: Owner| -> Result<()> {
            match object {
                PdfPageObject::Text(t) if object.is_active()? => {
                    check()?;
                    active.push((t, owner));
                }
                _ => {}
            }
            Ok(())
        };
        for root in 0..roots {
            let object = page.objects().get(root)?;
            if let PdfPageObject::XObjectForm(form) = &object {
                if !object.is_active()? {
                    continue;
                }
                let children = form.len();
                objects = objects.checked_sub(children).ok_or_else(limit)?;
                for child in 0..children {
                    note(
                        form.get(child)?,
                        Owner {
                            root,
                            child: Some(child),
                        },
                    )?;
                }
                ensure!(children == form.len(), Inconclusive);
            } else {
                note(object, Owner { root, child: None })?;
            }
        }
        ensure!(roots == page.objects().len(), Inconclusive);
        let mut slots = vec![None; n];
        // Keep the exhaustive object-to-slot proof wherever it fits.
        // Dense pages with many coincident objects retain their old cost.
        if active.len() <= self.remaining / n {
            for (obj, owner) in active {
                check()?;
                self.remaining -= n;
                for ch in text.chars_for_object(&obj)?.iter() {
                    let slot = slots
                        .get_mut(ch.index())
                        .context("Invalid text object slot")?;
                    ensure!(slot.replace(owner).is_none(), Inconclusive);
                }
            }
            return Ok(slots);
        }
        // The inverse query can be much cheaper on long text runs. Both
        // views keep the same shared ceiling. Compare only PDFium handles.
        // These page objects and direct Form children are already attached,
        // so inserting them into a group records a handle without painting.
        let mut all = page.objects().create_empty_group();
        let mut groups = Vec::new();
        for (obj, owner) in active {
            check()?;
            let mut object = PdfPageObject::Text(obj);
            self.remaining = self
                .remaining
                .checked_sub(groups.len() + 1)
                .ok_or_else(limit)?;
            ensure!(!all.contains(&object), Inconclusive);
            all.push(&mut object)?;
            let mut one = page.objects().create_empty_group();
            one.push(&mut object)?;
            groups.push((one, owner));
        }
        ensure!(page.objects().len() == roots, Inconclusive);
        let chars = text.chars();
        ensure!(chars.len() == n, Inconclusive);
        let mut last = 0;
        for (i, slot) in slots.iter_mut().enumerate() {
            if i.is_multiple_of(512) {
                check()?;
            }
            let ch = chars.get(i)?;
            if ch.is_generated()? {
                continue;
            }
            let obj = PdfPageObject::Text(ch.text_object()?);
            // Try the prior owner first, then continue in paint order.
            // Every comparison is charged even when the handle is absent.
            for j in (last..groups.len()).chain(0..last) {
                self.remaining = self.remaining.checked_sub(1).ok_or_else(limit)?;
                if groups[j].0.contains(&obj) {
                    *slot = Some(groups[j].1);
                    last = j;
                    break;
                }
            }
            ensure!(slot.is_some(), Inconclusive);
        }
        Ok(slots)
    }
}

// A page pixel changing when text is muted is insufficient. Text
// painted the same color as its background can cover a light speck.
// Demand a visible edge whose contrast falls when the glyph is muted.
// Use a stable adjacent sample, allowing for a 2x antialiasing fringe.
fn printed_edge(before: &[u8], muted: &[u8], stride: usize, pixel: usize) -> bool {
    const CONTRAST: u8 = 8;
    let start = 4 * pixel;
    if !(start..start + 3).any(|i| before[i].abs_diff(muted[i]) >= CONTRAST) {
        return false;
    }
    let height = before.len() / 4 / stride;
    let x = pixel % stride;
    let y = pixel / stride;
    let edge = |other: usize| {
        let sample = other * 4;
        (0..3).all(|c| before[sample + c].abs_diff(muted[sample + c]) <= 2)
            && (0..3).any(|c| {
                let i = start + c;
                let j = sample + c;
                before[i].abs_diff(muted[i]) >= CONTRAST
                    && before[i]
                        .abs_diff(before[j])
                        .saturating_sub(muted[i].abs_diff(muted[j]))
                        >= CONTRAST
            })
    };
    (1..=2).any(|d| {
        (x >= d && edge(pixel - d))
            || (x + d < stride && edge(pixel + d))
            || (y >= d && edge(pixel - d * stride))
            || (y + d < height && edge(pixel + d * stride))
    })
}

// Child bounds may be local to their form. Only consider the page-space
// glyph boxes. Reversibly muting the exact child must change ink inside
// every non-space glyph, including when a later fill intersects the form.
// A different child, path or sibling cannot supply the positive signal.
fn check_form_ink(
    page: &PdfPage<'_>,
    display: Display,
    glyphs: &[Glyph],
    number: u32,
    check: &mut dyn FnMut() -> Result<()>,
) -> Result<()> {
    use std::collections::BTreeMap;
    let limit = || JobIssue::CoverBudget(number);
    // On the clipped retry, a later Form may also conceal direct text.
    // Test direct glyphs in its footprint even when the Form itself has
    // no text children. Unknown bounds implicate all earlier glyphs.
    let mut forms = Vec::new();
    let items = page.objects();
    let roots = items.len();
    ensure!(roots <= MAX_OBJECTS, limit());
    for i in 0..roots {
        if i.is_multiple_of(512) {
            check()?;
        }
        let obj = items.get(i)?;
        // PDFium paints a Form by replaying its child list. Only a
        // zero count proves the list is empty. An error is not zero.
        if let PdfPageObject::XObjectForm(form) = &obj
            && obj.is_active()?
            && !form.is_empty()
        {
            let r = bounds(&obj, display)?;
            let r = (r.finite() && r.w > 0. && r.h > 0.).then_some(r);
            forms.push((i, r));
        }
    }
    ensure!(roots == items.len(), Inconclusive);
    // A surviving child requires an active, enumerated parent, even
    // on a page where every other object draws text directly.
    ensure!(
        glyphs.iter().all(|g| g.owner.child.is_none()
            || forms
                .binary_search_by_key(&g.owner.root, |&(root, _)| root)
                .is_ok()),
        Inconclusive
    );
    if forms.is_empty() {
        return Ok(());
    }
    let mut pairs = MAX_PAIRS;
    let mut runs = BTreeMap::new();
    for (i, g) in glyphs.iter().enumerate() {
        if i.is_multiple_of(512) {
            check()?;
        }
        let child = g.owner.child;
        if child.is_none() && forms.last().is_none_or(|(n, _)| *n <= g.owner.root) {
            continue;
        }
        if char::from_u32(g.value).is_some_and(char::is_whitespace) {
            continue;
        }
        let [_, _, x, y, u, v, _] = g.metrics.map(f32::from_bits);
        let ink = display.rect([(x, y), (x, v), (u, v), (u, y)]);
        ensure!(ink.finite() && ink.w > 0. && ink.h > 0., Inconclusive);
        if child.is_none() {
            let later = &forms[forms.partition_point(|(n, _)| *n <= g.owner.root)..];
            let mut clear = true;
            for (_, r) in later {
                pairs = pairs.checked_sub(1).ok_or_else(limit)?;
                if pairs.is_multiple_of(16_384) {
                    check()?;
                }
                if !r.is_some_and(|r| {
                    r.right() < ink.x
                        || r.x > ink.right()
                        || r.bottom() < ink.y
                        || r.y > ink.bottom()
                }) {
                    clear = false;
                    break;
                }
            }
            if clear {
                continue;
            }
        }
        runs.entry((g.owner.root, child))
            .or_insert_with(Vec::new)
            .push(ink);
        ensure!(runs.len() <= MAX_WINDOWS, limit());
    }
    check_ink_runs(page, number, runs, check)
}

type InkRuns = std::collections::BTreeMap<(usize, Option<usize>), Vec<Rect>>;

fn check_ink_runs(
    page: &PdfPage<'_>,
    number: u32,
    runs: InkRuns,
    check: &mut dyn FnMut() -> Result<()>,
) -> Result<()> {
    let limit = || JobIssue::CoverBudget(number);
    let sheet = (page.width().value * 2., page.height().value * 2.);
    let mut pixels = MAX_PIXELS;
    let mut probes = MAX_PIXELS;
    for ((root, child), cells) in runs {
        check()?;
        let parent = page.objects().get(root)?;
        ensure!(parent.is_active()?, Inconclusive);
        let object = match (parent, child) {
            (PdfPageObject::XObjectForm(form), Some(i)) => form.get(i)?,
            (object, None) => object,
            _ => return Err(Inconclusive.into()),
        };
        ensure!(
            object.is_active()?
                && matches!(&object, PdfPageObject::Text(t)
            if t.render_mode() == PdfPageTextRenderMode::FilledUnstroked),
            Inconclusive
        );
        let rect = cells
            .iter()
            .copied()
            .reduce(|a, b| a.union(&b))
            .ok_or(Inconclusive)?;
        let [x, y, r, b] = window(rect);
        let (w, h) = ((r - x) as i32, (b - y) as i32);
        ensure!((1..=8192).contains(&w) && (1..=8192).contains(&h), limit());
        let count = w as usize * h as usize;
        pixels = pixels.checked_sub(4 * count).ok_or_else(limit)?;
        let config = PdfRenderConfig::new()
            .set_fixed_size(w, h)
            .clip(0, 0, w, h)
            .render_form_data(false)
            .limit_render_image_cache_size(true)
            .reset_matrix(PdfMatrix::new(2., 0., 0., 2., -x, -y))?;
        let mut render = || -> Result<Vec<u8>> {
            check()?;
            let image = page.render_with_config(&config)?;
            ensure!(image.width() == w && image.height() == h, Inconclusive);
            let bytes = image.as_rgba_bytes();
            ensure!(bytes.len() == count * 4, Inconclusive);
            Ok(bytes)
        };
        let before = render()?;
        let mut guard = Muted(Some(object));
        let trial = (|| -> Result<Vec<u8>> {
            let obj = guard.0.as_mut().ok_or(Inconclusive)?;
            obj.set_inactive()?;
            ensure!(!obj.is_active()?, Inconclusive);
            let muted = render()?;
            ensure!(muted == render()?, Inconclusive);
            Ok(muted)
        })();
        guard.restore()?;
        let muted = trial?;
        ensure!(before == render()?, Inconclusive);
        // A neighbouring glyph from the same text object can share part
        // of this glyph's footprint. Count footprints before crediting
        // changed pixels, so shared ink never proves both glyphs.
        let mut coverage = vec![0u8; count];
        let mut windows = Vec::with_capacity(cells.len());
        let stride = w as usize;
        for cell in cells {
            let x0 = (cell.x * 2. - x).floor() as usize;
            let y0 = (cell.y * 2. - y).floor() as usize;
            let x1 = (cell.right() * 2. - x).ceil() as usize;
            let y1 = (cell.bottom() * 2. - y).ceil() as usize;
            ensure!(
                x0 < x1 && x1 <= w as usize && y0 < y1 && y1 <= h as usize,
                Inconclusive
            );
            probes = probes
                .checked_sub((x1 - x0) * (y1 - y0))
                .ok_or_else(limit)?;
            for row in y0..y1 {
                if row.is_multiple_of(32) {
                    check()?;
                }
                for depth in &mut coverage[row * stride + x0..row * stride + x1] {
                    *depth = depth.saturating_add(1);
                }
            }
            windows.push((x0, x1, y0, y1));
        }
        for (x0, x1, y0, y1) in windows {
            let mut seen = false;
            for row in y0..y1 {
                if row.is_multiple_of(32) {
                    check()?;
                }
                let py = y + row as f32;
                if py < 2. || py + 3. > sheet.1 {
                    continue;
                }
                if (x0..x1).any(|col| {
                    let px = x + col as f32;
                    let at = row * stride + col;
                    px >= 2.
                        && px + 3. <= sheet.0
                        && coverage[at] == 1
                        && printed_edge(&before, &muted, stride, at)
                }) {
                    seen = true;
                    break;
                }
            }
            ensure!(seen, Inconclusive);
        }
    }
    Ok(())
}

// Reconstruct the character addresses from the verified PDF and the
// positioned word. A lexical match alone is insufficient: a different
// axis can repeat exactly the same tick. Never use OCR or the proposed
// scale to supply a digit. Keep the complete owner for overlap accounting.
#[cfg(feature = "chart-evidence")]
#[derive(Clone, Copy, PartialEq)]
pub(super) enum ChartInk {
    Ticks,
    VerticalLabel,
}

#[cfg(feature = "chart-evidence")]
pub(super) fn check_chart_ink(
    kind: ChartInk,
    page: &PdfPage<'_>,
    display: Display,
    number: u32,
    labels: &[&Word],
    check: &mut dyn FnMut() -> Result<()>,
) -> Result<()> {
    use std::collections::{BTreeMap, BTreeSet};
    let limit = || JobIssue::CoverBudget(number);
    ensure!(
        display.verified_bounds && display.upright && display.rotation == 0,
        Inconclusive
    );
    ensure!(!labels.is_empty() && labels.len() <= MAX_WINDOWS, limit());
    let text = page.text()?;
    let mut owners = Owners {
        removed: &[],
        remaining: MAX_PAIRS,
    };
    let slots = owners.collect(page, &text, number, check)?;
    ensure!(
        slots.len().saturating_mul(labels.len()) <= owners.remaining,
        limit()
    );
    let chars = text.chars();
    let mut matches = vec![Vec::new(); labels.len()];
    let mut runs = BTreeMap::new();
    let mut claimed = BTreeSet::new();
    for (id, owner) in slots.into_iter().enumerate() {
        if id.is_multiple_of(512) {
            check()?;
        }
        let ch = chars.get(id)?;
        if ch.unicode_char().is_some_and(char::is_whitespace) {
            continue;
        }
        let r = ch.tight_bounds()?;
        let (l, b, r, t) = (
            r.left().value,
            r.bottom().value,
            r.right().value,
            r.top().value,
        );
        let ink = display.rect([(l, b), (l, t), (r, t), (r, b)]);
        ensure!(ink.finite(), Inconclusive);
        if let Some(owner) = owner {
            runs.entry((owner.root, owner.child))
                .or_insert_with(Vec::new)
                .push(ink);
        }
        let mut touched = false;
        for (word, positions) in labels.iter().zip(&mut matches) {
            let vertical = kind == ChartInk::VerticalLabel;
            let (dx, dy) = if vertical { (0.2, 0.6) } else { (0.6, 0.2) };
            let q = word.bbox;
            if ink.x >= q.right()
                || ink.y >= q.bottom()
                || ink.bottom() <= q.y
                || ink.right() <= q.x
            {
                // The scene can omit an isolated punctuation glyph.
                // Never infer a complete number with other glyph ink
                // immediately beside it, even if each digit is visible.
                ensure!(
                    ink.x >= q.right() + dx * word.size
                        || ink.y >= q.bottom() + dy * word.size
                        || ink.bottom() <= q.y - dy * word.size
                        || ink.right() <= q.x - dx * word.size,
                    Inconclusive
                );
                continue;
            }
            let owner = owner.ok_or(Inconclusive)?;
            ensure!(
                !touched && owner.child.is_none() && ink.w > 0. && ink.h > 0.,
                Inconclusive
            );
            touched = true;
            let m = ch.matrix()?;
            let size = ch.unscaled_font_size().value.abs() * m.c().hypot(m.d());
            let (x, y) = ch.origin()?;
            let (x, y) = display.point(x.value, y.value);
            ensure!(
                !ch.is_generated()?
                    && x.is_finite()
                    && y.is_finite()
                    && (size - word.size).abs() <= 0.01,
                Inconclusive
            );
            let advance = if vertical {
                // Confirm rotation from the original text matrix, not the
                // box aspect ratio. The first glyph supplies the origin.
                let along = match word.quarter_turns {
                    1 if m.b() < 0. && m.c() > 0. => y,
                    3 if m.b() > 0. && m.c() < 0. => -y,
                    _ => return Err(Inconclusive.into()),
                };
                ensure!(
                    word.rotated
                        && m.a().abs() <= 0.001 * m.b().abs()
                        && m.d().abs() <= 0.001 * m.c().abs()
                        && (!positions.is_empty() || (y - word.baseline).abs() <= 0.02),
                    Inconclusive
                );
                along
            } else {
                ensure!(
                    m.a() > 0.
                        && m.d() > 0.
                        && m.b().abs() <= 0.001 * m.a()
                        && m.c().abs() <= 0.001 * m.d()
                        && (y - word.baseline).abs() <= 0.02,
                    Inconclusive
                );
                x
            };
            let c = ch.unicode_char().ok_or(Inconclusive)?;
            ensure!(
                c.is_ascii_graphic()
                    && word.text.as_bytes().get(positions.len()) == Some(&(c as u8)),
                Inconclusive
            );
            positions.push((id, advance, ink));
            claimed.insert((owner.root, owner.child));
            ensure!(claimed.len() <= MAX_WINDOWS, limit());
        }
    }
    for (word, positions) in labels.iter().zip(matches) {
        ensure!(
            !positions.is_empty()
                && positions.len() == word.text.len()
                && positions
                    .windows(2)
                    .all(|s| s[0].0 + 1 == s[1].0 && s[0].1 < s[1].1)
                && positions
                    .into_iter()
                    .map(|(_, _, r)| r)
                    .reduce(|a, b| a.union(&b))
                    == Some(word.bbox),
            Inconclusive
        );
    }
    drop(text);
    runs.retain(|id, _| claimed.contains(id));
    ensure!(
        !runs.is_empty() && runs.len() == claimed.len(),
        Inconclusive
    );
    check_ink_runs(page, number, runs, check)
}

fn read_glyphs(
    owners: &mut Owners<'_>,
    page: &PdfPage<'_>,
    text: &PdfPageText<'_>,
    display: Display,
    number: u32,
    check: &mut dyn FnMut() -> Result<()>,
    mut skipped: Option<&mut Vec<u32>>,
) -> Result<(Vec<Glyph>, usize)> {
    let slots = owners.collect(page, text, number, check)?;
    let chars = text.chars();
    ensure!(slots.len() == chars.len(), Inconclusive);
    let mut seen = Vec::new();
    for (i, owner) in slots.into_iter().enumerate() {
        if i.is_multiple_of(512) {
            check()?
        }
        let ch = chars.get(i)?;
        if ch.is_generated()? {
            ensure!(
                ch.unicode_char().is_some_and(char::is_whitespace),
                Inconclusive
            );
            continue;
        }
        let owner = owner.ok_or(Inconclusive)?;
        let obj = PdfPageObject::Text(ch.text_object()?);
        ensure!(obj.is_active()?, Inconclusive);
        let cut = owners.removed.binary_search(&owner.root).is_ok();
        if owner.child.is_some() && cut {
            let form = page.objects().get(owner.root)?;
            let clip = clip_bounds(&form, display).ok_or(Inconclusive)?;
            if !ch.unicode_char().is_some_and(char::is_whitespace) {
                let c = ch.tight_bounds()?;
                let (l, b, r, t) = (
                    c.left().value,
                    c.bottom().value,
                    c.right().value,
                    c.top().value,
                );
                let ink = display.rect([(l, b), (l, t), (r, b), (r, t)]);
                ensure!(
                    ink.finite() && ink.w > 0. && ink.h > 0. && clip.clear_of(ink),
                    Inconclusive
                );
            }
        } else {
            ensure!(cut == clipped(&obj, display)?, Inconclusive);
        }
        if cut {
            let Some(ref mut omitted) = skipped else {
                return Err(Inconclusive.into());
            };
            omitted.push(u32::try_from(i)?);
            continue;
        }
        let cell = ch.tight_bounds()?;
        let (x, y) = ch.origin()?;
        let evidence = [
            x.value,
            y.value,
            cell.left().value,
            cell.bottom().value,
            cell.right().value,
            cell.top().value,
            ch.scaled_font_size().value,
        ];
        ensure!(evidence.iter().all(|n| n.is_finite()), Inconclusive);
        let [x, y, l, b, r, t, size] = evidence.map(f32::to_bits);
        seen.push(Glyph {
            owner,
            value: ch.unicode_value(),
            metrics: [x, y, l, b, r, t, size],
        });
    }
    ensure!(!seen.is_empty(), Inconclusive);
    ensure!(
        usize::try_from(text.len()).ok() == Some(chars.len()),
        Inconclusive
    );
    Ok((seen, chars.len()))
}

pub(super) fn visible_text<'p>(
    page: &'p PdfPage<'_>,
    display: Display,
    number: u32,
    trigger: usize,
    check: &mut dyn FnMut() -> Result<()>,
) -> Result<(PdfPageText<'p>, librarian_core::layout::ClipReading, usize)> {
    let limit = || JobIssue::CoverBudget(number);
    ensure!(
        page.annotations().is_empty()
            && display.verified_bounds
            && display.rotation == 0
            && display.upright,
        Inconclusive
    );
    let n = page.objects().len();
    ensure!(n <= MAX_OBJECTS, limit());
    let mut outside = Vec::new();
    for i in 0..n {
        if i.is_multiple_of(512) {
            check()?
        }
        let obj = page.objects().get(i)?;
        if clipped(&obj, display)? {
            ensure!(outside.len() < 4096, limit());
            outside.push(i);
        }
    }
    ensure!(outside.binary_search(&trigger).is_ok(), Inconclusive);
    let width = (page.width().value * 2.).ceil() as i32;
    let height = (page.height().value * 2.).ceil() as i32;
    ensure!(
        (1..=4096).contains(&width)
            && (1..=4096).contains(&height)
            && i64::from(width) * i64::from(height) <= 3_000_000,
        limit()
    );
    // Render the whole sheet at the target density. A fixed bitmap alone
    // enlarges the canvas without scaling the page in the matrix renderer.
    let config = PdfRenderConfig::new()
        .set_target_size(width, height)
        .render_form_data(false)
        .limit_render_image_cache_size(true);
    let frame = || -> Result<_> {
        let bitmap = page.render_with_config(&config)?;
        ensure!(
            bitmap.width() == width && bitmap.height() == height,
            Inconclusive
        );
        Ok(blake3::hash(&bitmap.as_raw_bytes()))
    };
    check()?;
    let before = frame()?;
    let mut owners = Owners {
        removed: &outside,
        remaining: MAX_PAIRS,
    };
    let (evidence, _) = without(page, &outside, || {
        check()?;
        ensure!(before == frame()?, Inconclusive);
        require_visible(page, display, number, check)?;
        let temporary = page.text()?;
        read_glyphs(&mut owners, page, &temporary, display, number, check, None)
    })?;
    check()?;
    ensure!(frame()? == before, Inconclusive);
    check_form_ink(page, display, &evidence, number, check)?;
    ensure!(frame()? == before, Inconclusive);
    // Read the *restored* page. All subsequent character references
    // are in the original PDFium coordinate and index space.
    let text = page.text()?;
    let mut omitted = Vec::new();
    let (survivors, count) = read_glyphs(
        &mut owners,
        page,
        &text,
        display,
        number,
        check,
        Some(&mut omitted),
    )?;
    ensure!(!omitted.is_empty() && evidence == survivors, Inconclusive);
    let record = librarian_core::layout::ClipReading {
        trigger: u32::try_from(trigger)?,
        objects: outside
            .into_iter()
            .map(u32::try_from)
            .collect::<std::result::Result<Vec<_>, _>>()?,
        characters: omitted,
    };
    Ok((text, record, count))
}

// The fill and stroke may have separate opacity. Keep unknown paths
// in the inspection, including a transparent fill with an unknown stroke.
pub(super) fn invisible_fill(object: &PdfPageObject<'_>, stroke: Option<bool>) -> bool {
    stroke == Some(false) && object.fill_color().is_ok_and(|c| c.alpha() == 0)
}

// Preserve paint order and both inclusive edges. A path which misses
// one necessary bound for every run in the group cannot cover any of
// them. These are extrema of text edges, not the union of the boxes.
#[derive(Clone, Copy)]
struct CoverGroup {
    max_left: f32,
    max_top: f32,
    min_right: f32,
    min_bottom: f32,
}

impl CoverGroup {
    const SIZE: usize = 32;

    fn new(r: Extent) -> Self {
        Self {
            max_left: r.left,
            max_top: r.top,
            min_right: r.right,
            min_bottom: r.bottom,
        }
    }

    fn add(&mut self, r: Extent) {
        self.max_left = self.max_left.max(r.left);
        self.max_top = self.max_top.max(r.top);
        self.min_right = self.min_right.min(r.right);
        self.min_bottom = self.min_bottom.min(r.bottom);
    }

    fn excludes(self, fill: Rect) -> bool {
        fill.x > self.max_left
            || fill.y > self.max_top
            || fill.right() < self.min_right
            || fill.bottom() < self.min_bottom
    }
}

// Only direct page objects are paired here. Nested and partial covers
// still need visual inspection. An ordinary background before text never
// becomes its cover. Bound both rectangle comparisons and raster work.
pub(super) fn inspect(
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
    let mut groups: Vec<CoverGroup> = Vec::new();
    let mut pairs = MAX_PAIRS;
    let mut separations = MAX_PAIRS;
    // A full shared window uses one reference, one render per object
    // and one restoration. Charge all extra work to the same balances.
    let mut candidates = MAX_VIEWS / (STRIP + 2) * STRIP;
    let mut views = MAX_VIEWS;
    let mut pixels = MAX_PIXELS;
    let mut hits = Vec::new();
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
        if invisible_fill(&obj, shape.is_stroked().ok()) {
            continue;
        }
        let rect = bounds(&obj, display)?;
        if !rect.finite() || rect.w <= 0. || rect.h <= 0. || !obj.is_active()? {
            continue;
        }
        // Defer text geometry until there is a later, filled path.
        for j in cursor..i {
            if j > cursor && (j - cursor).is_multiple_of(512) {
                check()?;
            }
            let prior = objects.get(j)?;
            if let PdfPageObject::Text(ref native) = prior
                && native.is_visible()
                && prior.is_active()?
            {
                let ink = bounds(&prior, display)?;
                if ink.finite() && ink.w > 0. && ink.h > 0. {
                    let search = Extent::search_box(ink, clip_bounds(&prior, display));
                    if text.len().is_multiple_of(CoverGroup::SIZE) {
                        groups.push(CoverGroup::new(search));
                    } else {
                        groups[text.len() / CoverGroup::SIZE].add(search);
                    }
                    text.push(CoveredRun {
                        object: j,
                        rect: ink,
                        search,
                        fills: Vec::new(),
                    });
                }
            }
        }
        cursor = i + 1;
        let mut clip = None;
        let mut parts = None;
        for (index, chunk) in text.chunks_mut(CoverGroup::SIZE).enumerate() {
            if index > 0 && index.is_multiple_of(64) {
                check()?;
            }
            // Charge one query for a proven exclusion, or the full set of
            // comparisons. A dense page never costs more of its budget.
            if groups[index].excludes(rect) {
                pairs = pairs.checked_sub(1).with_context(limit)?;
                continue;
            }
            pairs = pairs.checked_sub(chunk.len()).with_context(limit)?;
            for run in chunk {
                let r = run.rect;
                if rect.x <= run.search.left
                    && rect.y <= run.search.top
                    && rect.right() >= run.search.right
                    && rect.bottom() >= run.search.bottom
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
                        candidates = candidates.checked_sub(1).with_context(limit)?;
                    }
                    ensure!(run.fills.len() < 16, limit());
                    run.fills.push(i);
                }
            }
        }
    }
    text.retain(|run| !run.fills.is_empty());
    if text.len() > MAX_VIEWS / 3 {
        for group in text.chunks_mut(STRIP) {
            let seen = printed_runs(page, group, number, &mut views, &mut pixels, check)?;
            for (run, printed) in group.iter_mut().zip(seen) {
                if printed {
                    run.fills.clear();
                }
            }
        }
        text.retain(|run| !run.fills.is_empty());
    }
    for run in text {
        match confirmed(page, &run, number, &mut views, &mut pixels, check) {
            Ok(true) => {
                ensure!(hits.len() < MAX_WINDOWS, limit());
                hits.push(run);
            }
            Ok(false) => {}
            Err(error) if !hits.is_empty() && error.is::<NoInk>() => {
                return Err(Inconclusive.into());
            }
            Err(error) => return Err(error),
        }
    }
    Ok(hits)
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
