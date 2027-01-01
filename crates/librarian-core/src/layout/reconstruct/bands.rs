//! Running bands can become the first line of the last column, or the
//! last line of the first column. Regions nominate them. A full-width
//! break in the actual page flow must independently confirm the split.
use super::{Element, ModelRegion, PageInput, PageResult, RegionKind, Role};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Band {
    Top,
    Body,
    Bottom,
}

fn supported(e: &Element, regions: &[ModelRegion], kind: RegionKind) -> bool {
    regions.iter().any(|r| {
        r.kind == kind
            && r.score >= 0.65
            && r.bbox.intersection_area(&e.bbox) >= 0.52 * e.bbox.area()
    })
}

fn nominate(e: &Element, regions: &[ModelRegion], height: f32) -> Band {
    let b = e.bbox;
    if matches!(
        e.role,
        Role::Paragraph
            | Role::Heading
            | Role::PageNumber
            | Role::Header
            | Role::Footer
            | Role::Footnote
    ) && b.h <= 0.05 * height
    {
        if b.bottom() <= 0.14 * height && supported(e, regions, RegionKind::PageHeader) {
            return Band::Top;
        }
        if b.y >= 0.84 * height
            && (supported(e, regions, RegionKind::PageFooter)
                || (e.role == Role::Footnote && supported(e, regions, RegionKind::Footnote)))
        {
            return Band::Bottom;
        }
    }
    Band::Body
}

// Two separate folios may belong to facing pages on the same sheet.
// Their numbering systems or scripts need not agree.
fn facing<'a>(members: impl Iterator<Item = &'a Element>, width: f32) -> bool {
    let mut halves = [false; 2];
    for e in members {
        let s = e.text.trim();
        if !s.is_empty() && s.chars().all(char::is_numeric) {
            halves[usize::from(e.bbox.cx() >= 0.5 * width)] = true;
        }
    }
    halves[0] && halves[1]
}

// A section heading can start at the left margin even when it spans
// both columns. Verify the seam on each side of the heading. A gap in
// a single column, or a heading beside continuing text, is insufficient.
fn pair(elements: &[Element], ids: &[usize], em: f32, width: f32) -> Option<[usize; 2]> {
    let y = ids
        .iter()
        .map(|&i| elements[i].bbox.y)
        .min_by(f32::total_cmp)?;
    let mut starts = ids
        .iter()
        .copied()
        .filter(|&i| elements[i].bbox.y <= y + em);
    let (left, right) = (starts.next()?, starts.next()?);
    let (a, b) = (elements[left].bbox, elements[right].bbox);
    if starts.next().is_some() || a.right() + em > b.x || a.w.min(b.w) < 0.2 * width {
        return None;
    }
    let edge = (a.right() + b.x) * 0.5;
    ids.iter()
        .all(|&i| {
            let e = &elements[i];
            matches!(e.role, Role::Paragraph | Role::ListItem)
                && (e.bbox.right() <= edge || e.bbox.x >= edge)
        })
        .then_some([left, right])
}

fn section(elements: &[Element], body: &mut [usize], regions: &[ModelRegion], width: f32) {
    // Leave multiple and nested sections to normal segmentation.
    let mut titles = body
        .iter()
        .copied()
        .filter(|&i| elements[i].role == Role::Heading);
    let Some(h) = titles.next() else { return };
    let title = &elements[h];
    if titles.next().is_some() || !supported(title, regions, RegionKind::SectionHeader) {
        return;
    }
    let em = title.font_size;
    if !em.is_finite() || em <= 0. {
        return;
    }
    let mut before = Vec::new();
    let mut after = Vec::new();
    for &i in body.iter() {
        if i == h {
            continue;
        }
        let area = elements[i].bbox;
        if area.bottom() + 2. * em <= title.bbox.y {
            before.push(i)
        } else if area.y >= title.bbox.bottom() + 0.5 * em {
            after.push(i)
        } else {
            return;
        }
    }
    let (Some(upper), Some(lower)) = (
        pair(elements, &before, em, width),
        pair(elements, &after, em, width),
    ) else {
        return;
    };
    if upper
        .into_iter()
        .zip(lower)
        .any(|(a, b)| (elements[a].bbox.x - elements[b].bbox.x).abs() > 2. * em)
    {
        return;
    }
    // A sentence broken at the gutter gives a second, independent cue.
    // Never join the text here. Continuation and dehyphenation remain
    // the responsibility of the paragraph pass.
    let Some(at) = before.iter().position(|&i| i == upper[1]) else {
        return;
    };
    if at == 0 {
        return;
    }
    let (left, right) = (&elements[before[at - 1]], &elements[upper[1]]);
    if left.bbox.right() >= right.bbox.x
        || super::terminal(&left.text)
        || !right
            .text
            .trim_start()
            .chars()
            .next()
            .is_some_and(char::is_lowercase)
    {
        return;
    }
    let n = before.len();
    body[..n].copy_from_slice(&before);
    body[n] = h;
    body[n + 1..].copy_from_slice(&after);
}

pub(super) fn order(page: &PageInput, sheet: &mut PageResult) {
    let Some(regions) = page.regions.as_deref() else {
        return;
    };
    let elements = &sheet.elements;
    let (w, h) = (page.width, page.height);
    if sheet.framed
        || regions.is_empty()
        || regions.len() > 512
        || !(3..=2048).contains(&elements.len())
        || !(w > 0. && h > 0.)
    {
        return;
    }
    let mut positions = Vec::new();
    let mut bands = vec![Band::Body; elements.len()];
    let (mut top, mut bottom, mut head, mut foot) = (h, 0.0_f32, 0.0_f32, h);
    for (i, e) in elements.iter().enumerate() {
        let b = e.bbox;
        // The original full-sheet backing and any non-reading elements
        // keep their exact ordinal positions throughout the permutation.
        if e.role == Role::Hidden
            || (e.role == Role::Picture && e.words.is_empty() && b.h > 0.75 * h)
        {
            continue;
        }
        if !(b.finite() && b.w > 0. && b.h > 0.) {
            return;
        }
        positions.push(i);
        bands[i] = nominate(e, regions, h);
        match bands[i] {
            Band::Top => head = head.max(b.bottom()),
            Band::Bottom => foot = foot.min(b.y),
            Band::Body => {
                top = top.min(b.y);
                bottom = bottom.max(b.bottom());
            }
        }
    }
    if bottom <= top || positions.len() < 3 {
        return;
    }
    let gap = h * 0.01;
    let grouped = &bands;
    let members = |kind| {
        positions
            .iter()
            .copied()
            .filter(move |&i| grouped[i] == kind)
            .map(|i| &elements[i])
    };
    let upper = head + gap <= top && !facing(members(Band::Top), w);
    let lower = bottom + gap <= foot && !facing(members(Band::Bottom), w);
    for &i in &positions {
        if (bands[i] == Band::Top && !upper) || (bands[i] == Band::Bottom && !lower) {
            bands[i] = Band::Body;
        }
    }
    let mut reading = positions.clone();
    reading.sort_by_key(|&i| bands[i]);
    let first = reading.partition_point(|&i| bands[i] == Band::Top);
    let last = reading.partition_point(|&i| bands[i] != Band::Bottom);
    section(elements, &mut reading[first..last], regions, w);
    if reading == positions {
        return;
    }

    // Move the elements with their flow identities before assigning IDs
    // or considering paragraph continuations. Preserve order inside bands.
    let mut destination: Vec<_> = (0..elements.len()).collect();
    for (&from, to) in reading.iter().zip(positions) {
        destination[from] = to;
        if bands[from] != Band::Body {
            sheet.flows[from] = u32::MAX;
        }
    }
    for i in 0..destination.len() {
        while destination[i] != i {
            let j = destination[i];
            destination.swap(i, j);
            sheet.elements.swap(i, j);
            sheet.flows.swap(i, j);
        }
    }
}
