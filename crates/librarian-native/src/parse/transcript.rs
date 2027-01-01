//! A searchable scan can have good text coverage and a damaged transcript.
//! Ask the reader for independent evidence only on a noisy image-backed layer.
use super::{ReadRaster, ink, level, raster, rows};
use anyhow::Result;
use image::DynamicImage;
use librarian_core::layout::{Exclusion, Origin, PageInput, Rect, Word};

// Hidden word boxes can be shifted relative to the actual impression.
// Use the already rendered page. Demand an isolated mark between the end
// of the stem and the next glyph, within the fresh reading itself.
fn printed_mark(
    page: &PageInput,
    image: &DynamicImage,
    i: usize,
    target: usize,
    body: Rect,
    budget: &mut usize,
) -> bool {
    use image::GenericImageView;
    let stem = &page.words[i - 1];
    let mark = page.words[i].bbox;
    let seen = &page.words[target];
    let em = stem.size;
    if !em.is_finite()
        || !(0.9..=1.).contains(&seen.confidence)
        || mark.x <= stem.bbox.right()
        || *budget < page.words.len()
    {
        return false;
    }
    *budget -= page.words.len();
    let region = mark.grow(0.15 * em);

    let (sx, sy) = (
        image.width() as f32 / page.width,
        image.height() as f32 / page.height,
    );
    let x0 = ((stem.bbox.right() + mark.x) * 0.5 * sx).floor() as u32;
    let x1 = (region.right() * sx).ceil() as u32;
    let y0 = (region.y * sy).floor() as u32;
    let y1 = (region.bottom() * sy).ceil() as u32;
    if !(4..=96).contains(&x1.saturating_sub(x0))
        || !(3..=96).contains(&y1.saturating_sub(y0))
        || x1 > image.width()
        || y1 > image.height()
    {
        return false;
    }
    let sample = Rect::from_edges(
        x0 as f32 / sx,
        y0 as f32 / sy,
        x1 as f32 / sx,
        y1 as f32 / sy,
    );
    let whole = body.union(&region).union(&seen.bbox).union(&sample);
    let cost = page
        .images
        .len()
        .saturating_add(((x1 - x0) * (y1 - y0)) as usize);
    let Some(rest) = budget.checked_sub(cost) else {
        return false;
    };
    *budget = rest;
    if !page
        .images
        .iter()
        .any(|r| r.contains_center(&body) && r.contains_center(&mark))
        || super::identifiers::clear_sample(page, whole, budget).is_none()
        || page.words.iter().enumerate().any(|(j, w)| {
            j != i && j != target && w.excluded.is_none() && whole.intersection_area(&w.bbox) > 0.
        })
    {
        return false;
    }
    let mut top = y1;
    let mut bottom = y0;
    let mut start = x1;
    let mut end = x0;
    let mut dots = 0;
    let mut inside = 0;
    for x in x0..x1 {
        let mut dark = 0;
        for y in y0..y1 {
            let [r, g, b, a] = image.get_pixel(x, y).0;
            if a >= 224 && r.max(g).max(b) < 140 {
                top = top.min(y);
                bottom = bottom.max(y);
                dark += 1;
                let u = (x as f32 + 0.5) / sx;
                let v = (y as f32 + 0.5) / sy;
                if u >= seen.bbox.x
                    && u <= seen.bbox.right()
                    && v >= seen.bbox.y
                    && v <= seen.bbox.bottom()
                {
                    inside += 1;
                }
            }
        }
        if dark == 0 {
            continue;
        }
        if dots > 0 && x > end + 1 {
            return false;
        }
        start = start.min(x);
        end = x;
        dots += dark;
    }
    dots >= 3
        && top > y0
        && bottom + 1 < y1
        && (bottom - top + 1) as f32 <= (mark.h + 0.12 * em) * sy
        && ((top as f32 + bottom as f32 + 1.) * 0.5 / sy - mark.cy()).abs() <= 0.12 * em
        && inside * 2 >= dots
        && start > x0
        && end + 1 < x1
        && (end - start + 1) as f32 <= 0.28 * em * sx
        && ((start as f32 + end as f32 + 1.) * 0.5 / sx - mark.cx()).abs() <= 0.15 * em
}

// Several adjacent hidden slots may all refer to the same fresh word.
// Every claimant must be present, in order, on the same line. A suffix
// cannot establish the identity of an unrelated preceding number.
fn shared_stem(page: &PageInput, i: usize, target: u32, claims: &[u8]) -> Option<Rect> {
    let count = *claims.get(target as usize)?;
    if !(1..=4).contains(&count) {
        return None;
    }
    let read = page.words.get(target as usize)?;
    let mark = &page.words[i];
    let start = i.checked_sub(count as usize)?;
    if claims[start..i].iter().any(|&n| n != 0) {
        return None;
    }
    let slots = page.words.get(start..i)?;
    let stem = slots.last()?;
    let mut prefix = read.text.strip_suffix(mark.text.as_str())?;
    if slots.len() > 1 {
        // Never concatenate two standalone numbers or adjacent fields. Only
        // the initial group may lack a comma. Later slots must start on one.
        if prefix.len() > 32 || slots[1..].iter().any(|w| !w.text.starts_with(',')) {
            return None;
        }
        let mut groups = prefix.split(',');
        let first = groups.next()?;
        if !(1..=3).contains(&first.len())
            || !first.bytes().all(|v| v.is_ascii_digit())
            || groups.any(|g| g.len() != 3 || !g.bytes().all(|v| v.is_ascii_digit()))
        {
            return None;
        }
    }
    let abbrev = mark.text == ","
        && slots.len() == 1
        && stem.text.strip_suffix('.').is_some_and(|s| {
            (2..=8).contains(&s.chars().count()) && s.chars().all(char::is_alphabetic)
        });
    if !stem.text.ends_with(char::is_alphanumeric) && !abbrev {
        return None;
    }
    let mut area = stem.bbox;
    let mut last = None;
    for word in slots {
        if word.excluded != Some(Exclusion::OcrConflict(target))
            || !word.hidden
            || word.origin != Origin::Native
            || word.text.is_empty()
            || word.font != mark.font
            || word.line != mark.line
            || !super::identifiers::plain(word)
            || !word.baseline.is_finite()
            || (word.baseline - stem.baseline).abs() > 0.12 * stem.size
        {
            return None;
        }
        if let Some(end) = last
            && !(-0.10..=0.4).contains(&((word.bbox.x - end) / stem.size))
        {
            return None;
        }
        prefix = prefix.strip_prefix(word.text.as_str())?;
        area = area.union(&word.bbox);
        last = Some(word.bbox.right());
    }
    prefix.is_empty().then_some(area)
}

// A hidden layer can store the punctuation in its own slot. OCR often
// includes that same glyph at the end of a word. The ordinary overlap
// test may miss the small mark, leaving a second copy in the reading.
pub(super) fn shared_marks(page: &mut PageInput, image: &DynamicImage) {
    let mut budget = 1_000_000usize;
    if !page.has_hidden_ocr_layer()
        || !page.covered_text.is_empty()
        || page.overlays.as_ref().is_some_and(|s| {
            !s.complete
                || s.items
                    .iter()
                    .any(|a| a.kind == librarian_core::layout::OverlayKind::Redaction)
        })
        || page
            .words
            .iter()
            .any(|w| matches!(w.excluded, Some(Exclusion::Covered | Exclusion::Filled)))
    {
        return;
    }
    let mut claims = vec![0u8; page.words.len()];
    for word in &page.words {
        if let Some(Exclusion::OcrConflict(target)) = word.excluded
            && let Some(count) = claims.get_mut(target as usize)
        {
            *count = count.saturating_add(1);
        }
    }
    for i in 1..page.words.len() {
        let (stem, mark) = (&page.words[i - 1], &page.words[i]);
        let Some(Exclusion::OcrConflict(target)) = stem.excluded else {
            continue;
        };
        let j = target as usize;
        let Some(read) = page.words.get(j) else {
            continue;
        };
        if claims[i] != 0
            || mark.origin != Origin::Native
            || !mark.hidden
            || mark.excluded.is_some()
            || !matches!(mark.text.as_str(), "," | "." | ";" | ":")
            || read.origin != Origin::Ocr
            || read.hidden
            || read.excluded.is_some()
            || !super::identifiers::plain(mark)
            || !super::identifiers::plain(read)
        {
            continue;
        }
        let Some(body) = shared_stem(page, i, target, &claims) else {
            continue;
        };
        let em = stem.size;
        let combined = body.union(&mark.bbox);
        if em > 0.0
            && mark.bbox.w <= 0.35 * em
            && mark.bbox.h <= 0.65 * em
            && (-0.15..=0.4).contains(&((mark.bbox.x - stem.bbox.right()) / em))
            && (stem.baseline - mark.baseline).abs() <= 0.12 * em
            && (read.bbox.x - combined.x).abs() <= 0.2 * em
            && (read.bbox.right() - combined.right()).abs() <= 0.2 * em
            && read.bbox.overlap_y(&combined) >= 0.7 * combined.h.max(read.bbox.h)
            && printed_mark(page, image, i, j, body, &mut budget)
        {
            page.words[i].excluded = Some(Exclusion::OcrConflict(target));
            claims[j] = claims[j].saturating_add(1);
        }
    }
    // Dense punctuation must not spend the identifier pass's evidence budget.
    let mut identifier_budget = 1_000_000usize;
    super::identifiers::protect(page, image, &claims, &mut identifier_budget);
}

fn letters(text: &str) -> usize {
    text.chars().filter(|c| c.is_alphanumeric()).count()
}

fn damaged(text: &str) -> bool {
    // Interior punctuation and digits in a run of letters are common
    // recognition faults. Currency, ordinary punctuation, abbreviations,
    // and apostrophes should not on their own send a page to the reader.
    if text.contains(char::REPLACEMENT_CHARACTER) {
        return true;
    }
    let text = text.trim_matches(|c: char| !c.is_alphanumeric());
    let mut previous = false;
    let mut gap = false;
    for c in text.chars() {
        if c.is_alphabetic() {
            if gap {
                return true;
            }
            previous = true;
        } else if previous && (c.is_ascii_digit() || "|!%$^~<>?/\\;:=[]{}*+".contains(c)) {
            gap = true;
        } else {
            previous = false;
            gap = false;
        }
    }
    false
}

// Broken Latin transcripts can lose accents and substitute lookalike capitals
// in the middle of lowercase words. Require distinct examples. One proper name,
// even when repeated throughout the page, supplies just one observation.
fn anomaly(text: &str) -> bool {
    let bytes = text.as_bytes();
    let broken = matches!(bytes.first(), Some(b'[' | b'{'))
        && bytes.get(1).is_some_and(u8::is_ascii_lowercase)
        && !text.contains([']', '}']);
    broken
        || bytes.windows(3).any(|c| {
            c[0].is_ascii_lowercase() && c[1].is_ascii_uppercase() && c[2].is_ascii_lowercase()
        })
}

pub(super) fn suspect(page: &PageInput, regions: &[(Rect, bool)]) -> bool {
    let [(rect, false)] = regions else {
        return false;
    };
    if rect.area() < 0.7 * page.width * page.height
        || !ink::flat_layer(page)
        || !page.has_hidden_ocr_layer()
    {
        return false;
    }
    let (mut count, mut noise, mut debris) = (0usize, 0usize, 0usize);
    let mut fragments = 0;
    let mut anomalies = std::collections::BTreeSet::new();
    for w in page.words.iter().filter(|w| w.excluded.is_none()) {
        if !w.hidden || w.rotated || !rect.contains_center(&w.bbox) {
            return false;
        }
        let n = letters(&w.text);
        if n <= 1 && w.text.is_ascii() {
            fragments += 1;
        }
        if anomaly(&w.text) {
            anomalies.insert(w.text.as_str());
        }
        if n == 0
            || (n == 1
                && w.text.len() == 1
                && w.text.as_bytes()[0].is_ascii_alphabetic()
                && !matches!(w.text.as_str(), "a" | "A" | "I"))
        {
            debris += 1;
        } else if w.text.chars().any(char::is_alphabetic) {
            count += 1;
            noise += usize::from(damaged(&w.text));
        }
    }
    // A full-page scan may contain just a few stray letter fragments.
    // Require a second reading to pass the same evidence checks as usual.
    let slots = page.words.iter().filter(|w| w.excluded.is_none()).count();
    (fragments >= 6 && fragments * 3 >= slots * 2 && debris >= 3)
        || (debris >= 6 && debris > count)
        || count >= 16
            && ((noise >= 2 && 30 * noise >= count)
                || (anomalies.len() >= 2 && 300 * anomalies.len() >= count)
                || (debris >= 6 && 10 * debris >= count && noise >= 1)
                || (debris >= 12 && 5 * debris >= count))
}

fn numeric(text: &str) -> bool {
    let digits = text.chars().filter(|c| c.is_numeric()).count();
    digits > 0 && digits * 2 >= letters(text)
}

// A group of OCR boxes may be a single printed amount or identifier.
// Accept only an exact, contiguous reconstruction in the original box.
// Preserve the source token and link all of the parts to that slot.
fn split_number(
    source: &librarian_core::layout::Word,
    center: usize,
    words: &[librarian_core::layout::Word],
    pairs: &[usize],
) -> Option<std::ops::Range<usize>> {
    if source.text.len() > 128 || pairs[center] != 1 || source.text == words[center].text {
        return None;
    }
    let in_box = |i: usize| {
        let w = &words[i];
        w.origin == Origin::Ocr
            && w.excluded.is_none()
            && !w.rotated
            && w.line == words[center].line
            && (i == center || pairs[i] == 0)
            && source.bbox.contains_center(&w.bbox)
    };
    if !in_box(center) {
        return None;
    }
    let mut first = center;
    let mut end = center + 1;
    while first > center.saturating_sub(12) && in_box(first - 1) {
        first -= 1;
    }
    while end < words.len().min(first + 12) && in_box(end) {
        end += 1;
    }
    if end <= first + 1
        || words[first..end]
            .iter()
            .map(|w| w.text.len())
            .sum::<usize>()
            != source.text.len()
    {
        return None;
    }
    let mut rest = source.text.as_str();
    for w in &words[first..end] {
        rest = rest.strip_prefix(&w.text)?;
    }
    rest.is_empty().then_some(first..end)
}

// A retained spelling has no new confidence score. Its position, like
// the position of a corroborated word, follows the fresh line of ink.
fn follow_line(original: &mut Word, seen: &Word) {
    original.origin = Origin::OcrLayer;
    original.bbox = seen.bbox;
    original.scan_top = seen.scan_top;
    original.font = seen.font;
    original.size = seen.size;
    original.line = seen.line;
    original.baseline = 0.;
    original.rotated = seen.rotated;
    original.quarter_turns = seen.quarter_turns;
}

fn near(a: &str, b: &str) -> bool {
    let x: Vec<_> = a.chars().collect();
    let y: Vec<_> = b.chars().collect();
    let n = x.len().min(y.len());
    x.len().abs_diff(y.len()) <= 1 && super::proof::distance(&x, &y) <= if n >= 8 { 2 } else { 1 }
}

// A word corroborated at a separate position on this page is evidence
// against replacing the same spelling with one weak reading. Keep the
// two source slots and the disagreement. This is not a new agreement.
pub(super) fn repeated_words(
    old: &mut [Word],
    new: &mut [Word],
    agreements: impl Iterator<Item = usize>,
    disputes: impl Iterator<Item = (usize, usize)>,
) {
    fn stem(text: &str) -> Option<&str> {
        let word = text.trim_end_matches(['.', ',', ';', ':', '?', '!']);
        ((3..=48).contains(&word.chars().take(49).count()) && word.chars().all(char::is_alphabetic))
            .then_some(word)
    }
    let mut known = std::collections::BTreeMap::new();
    for i in agreements {
        if old[i].excluded.is_none()
            && let Some(word) = stem(&old[i].text)
        {
            known.entry(word.to_owned()).or_insert(old[i].bbox);
        }
    }
    if known.is_empty() {
        return;
    }
    let folded: std::collections::BTreeSet<_> = known.keys().map(|s| s.to_lowercase()).collect();
    for (i, j) in disputes {
        let a = &old[i];
        let b = &new[j];
        // During a region read the tentative conflict already points
        // forward to the fresh word. Never undo an unrelated exclusion.
        if !a.hidden
            || a.excluded
                .is_some_and(|why| why != Exclusion::OcrConflict((old.len() + j) as u32))
            || b.excluded.is_some()
            || a.rotated
            || b.rotated
            || b.confidence >= 0.75
            || anomaly(&a.text)
            || a.bbox.intersection_area(&b.bbox) < 0.5 * a.bbox.area().max(b.bbox.area())
        {
            continue;
        }
        if let Some(word) = stem(&a.text)
            && let Some(elsewhere) = known.get(word)
            && elsewhere.intersection_area(&a.bbox) == 0.
            && let Some(candidate) = stem(&b.text)
            && !folded.contains(&candidate.to_lowercase())
            && near(word, candidate)
            && a.text[word.len()..] == b.text[candidate.len()..]
        {
            // A second piece of ink over this slot may be part of a
            // split word. Do not keep the complete word next to a fragment.
            if old.iter().enumerate().any(|(k, w)| {
                k != i
                    && w.origin == Origin::OcrLayer
                    && w.excluded.is_none()
                    && w.line == b.line
                    && a.bbox.intersection_area(&w.bbox) > 0.
            }) || new.iter().enumerate().any(|(k, w)| {
                k != j
                    && w.origin == Origin::Ocr
                    && w.excluded.is_none()
                    && a.bbox.intersection_area(&w.bbox) > 0.
            }) {
                continue;
            }
            follow_line(&mut old[i], b);
            old[i].excluded = None;
            old[i].corroborated = false;
            new[j].excluded = Some(Exclusion::OcrConflict(i as u32));
        }
    }
}

fn align(page: &mut PageInput, first: usize) -> bool {
    let (old, new) = page.words.split_at_mut(first);
    let mut trust = 0.;
    let mut recognized = 0;
    let mut word_trust = 0.;
    let mut words = 0;
    for w in new
        .iter()
        .filter(|w| w.excluded.is_none() && w.origin == Origin::Ocr)
    {
        let n = letters(&w.text);
        recognized += n;
        if n > 0 {
            word_trust += w.confidence;
            words += 1;
        }
        trust += n as f32 * w.confidence;
    }
    if recognized < 24
        || trust < (2. / 3.) * recognized as f32
        || first.saturating_mul(new.len()) > 8_000_000
    {
        return false;
    }
    let (mut total, mut supported) = (0, 0);
    let mut paired = vec![None; old.len()];
    for (i, w) in old.iter().enumerate().filter(|(_, w)| w.excluded.is_none()) {
        let n = letters(&w.text);
        total += n;
        let r = w.bbox;
        let mut best = None;
        let mut area = 0.;
        for (j, other) in new.iter().enumerate() {
            if other.excluded.is_some() || other.origin != Origin::Ocr {
                continue;
            }
            let b = other.bbox;
            let overlap = r.intersection_area(&b);
            if overlap > area
                && r.overlap_y(&b) >= 0.4 * r.h.min(b.h)
                && r.overlap_x(&b) >= 0.45 * r.w.min(b.w)
            {
                area = overlap;
                best = Some(j);
            }
        }
        if let Some(j) = best {
            paired[i] = Some(j);
            supported += n;
        }
    }
    // Unmatched original words stay in the reading. The candidate must
    // account spatially for most of the old ink and recover similar volume.
    if total == 0 || 4 * supported < 3 * total || 5 * recognized < 4 * total {
        return false;
    }
    // Reuse the original slot on exact agreement. A new box may span several
    // originals. Assign its final index before attaching any conflict edges.
    let mut same = vec![None; new.len()];
    let mut pairs = vec![0usize; new.len()];
    let mut numbers = vec![None; new.len()];
    for (i, j) in paired.iter().enumerate() {
        let Some(j) = *j else { continue };
        pairs[j] += 1;
        if numeric(&old[i].text) {
            numbers[j] = Some(i);
        }
        if old[i].text == new[j].text && same[j].is_none() {
            same[j] = Some(i);
            // Two readings agree at this location. Credit that word once.
            trust += letters(&new[j].text) as f32 * (1. - new[j].confidence);
        }
    }
    // The bundled reader assigns each word its weakest character score.
    // Weighting that minimum by length a second time can veto an otherwise
    // reliable page of long words. Use the mean per word as a second vote
    // only with near-complete positional support and a substantial sample.
    let corroborated =
        supported * 10 >= total * 9 && words >= 32 && word_trust >= 0.75 * words as f32;
    if trust < 0.75 * recognized as f32 && !corroborated {
        return false;
    }
    for (j, number) in numbers.iter().enumerate() {
        if let Some(i) = *number
            && let Some(parts) = split_number(&old[i], j, new, &pairs)
        {
            for k in parts {
                new[k].excluded = Some(Exclusion::OcrConflict(i as u32));
            }
        }
    }
    // One reading may span two amounts or disagree with an existing number.
    // Keep the original slots and point the competing token back at one of
    // them. Confidence elsewhere on the page cannot resolve this conflict.
    for (j, number) in numbers.into_iter().enumerate() {
        if let Some(i) = number
            && (pairs[j] > 1 || (same[j].is_none() && new[j].confidence < 0.9))
        {
            same[j] = None;
            new[j].excluded = Some(Exclusion::OcrConflict(i as u32));
        }
    }
    let agreements: Vec<_> = same
        .iter()
        .enumerate()
        .filter_map(|(j, &i)| i.filter(|_| pairs[j] == 1 && new[j].excluded.is_none()))
        .collect();
    let disputes = paired.iter().enumerate().filter_map(|(i, &j)| {
        let j = j?;
        (pairs[j] == 1 && same[j].is_none()).then_some((i, j))
    });
    repeated_words(old, new, agreements.into_iter(), disputes);
    let mut next = first;
    let slots: Vec<usize> = same
        .iter()
        .map(|&s| {
            s.unwrap_or_else(|| {
                next += 1;
                next - 1
            })
        })
        .collect();
    for (i, j) in paired.into_iter().enumerate() {
        let Some(j) = j else { continue };
        if new[j].excluded.is_some() {
            continue;
        }
        if slots[j] == i {
            let original = &mut old[i];
            let seen = &new[j];
            follow_line(original, seen);
            original.corroborated = true;
            original.confidence = seen.confidence;
        } else {
            old[i].excluded = Some(Exclusion::OcrConflict(slots[j] as u32));
        }
    }
    let mut i = 0;
    page.words.retain(|_| {
        let keep = i < first || same[i - first].is_none();
        i += 1;
        keep
    });
    true
}

pub(super) enum Decision {
    Original,
    Read { tilt: Option<f32> },
}

pub(super) fn retry<R: ReadRaster + ?Sized>(
    page: &mut PageInput,
    bbox: Rect,
    image: &DynamicImage,
    reader: &mut R,
    font: u32,
) -> Result<Decision> {
    let mut candidate = page.clone();
    let before = page.words.len();
    let line = page.next_line();
    let drawn = page.rules.len();
    let straight = level::straighten(image);
    if let Some((_, angle)) = &straight {
        level::follow(&mut candidate, *angle)
    }
    let viewed = straight.as_ref().map_or(image, |(i, _)| i);
    // Keep all source indices stable and avoid merging a new line with
    // fragments from the old layer before the coverage check.
    for w in &mut candidate.words {
        if w.excluded.is_none() {
            w.excluded = Some(Exclusion::Invisible);
        }
    }
    raster::read_region(
        &mut candidate,
        bbox,
        Some(viewed),
        Some(reader),
        font,
        true,
        |_| Ok(None),
    )?;
    for (old, w) in page.words.iter().zip(&mut candidate.words) {
        w.excluded = old.excluded;
    }
    if !align(&mut candidate, before) {
        return Ok(Decision::Original);
    }
    ink::settle(&mut candidate.words, line);
    ink::style(
        &mut candidate,
        viewed,
        font,
        straight.as_ref().map(|(_, angle)| *angle),
    );
    rows::level(&mut candidate, line, drawn);
    shared_marks(&mut candidate, viewed);
    super::contrast::observe(&mut candidate, viewed);
    *page = candidate;
    Ok(Decision::Read {
        tilt: straight.map(|(_, angle)| angle),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use librarian_core::layout::Word;

    #[test]
    fn alignment_requires_coverage_and_keeps_evidence_indices() {
        let token = |n: usize, text: &str, fresh: bool| Word {
            origin: if fresh { Origin::Ocr } else { Origin::Native },
            hidden: !fresh,
            confidence: 0.95,
            text: text.to_string(),
            bbox: Rect::new(n as f32 * 80., 30., 70., 12.),
            ..Word::default()
        };
        let mut p = PageInput {
            words: vec![
                token(0, "General", false),
                token(1, "l0cation", false),
                token(2, "reference", false),
                token(3, "A", false),
                token(0, "General", true),
                token(1, "location", true),
                token(2, "reference", true),
                token(4, "ABC", true),
            ],
            ..Default::default()
        };
        let mut displaced = p.clone();
        for w in &mut displaced.words[4..] {
            w.bbox.y += 60.;
        }
        assert!(!align(&mut displaced, 4));
        assert!(displaced.words.iter().all(|w| w.excluded.is_none()));
        let mut weak = p.clone();
        for w in &mut weak.words[4..] {
            w.confidence = 0.3;
        }
        assert!(!align(&mut weak, 4));
        assert!(align(&mut p, 4));
        assert_eq!(p.words.len(), 6);
        assert!(p.words[0].corroborated && p.words[2].corroborated);
        assert_eq!(p.words[1].excluded, Some(Exclusion::OcrConflict(4)));
        assert_eq!(p.words[1].text, "l0cation");
        assert_eq!(p.words[4].text, "location");
        assert_eq!(p.words[3].excluded, None);
    }

    #[test]
    fn keep_uncertain_amounts_and_merged_numbers() {
        fn item(n: i32, text: &str, fresh: bool) -> Word {
            Word {
                origin: if fresh { Origin::Ocr } else { Origin::Native },
                hidden: !fresh,
                confidence: 0.99,
                text: text.to_string(),
                bbox: Rect::new(n as f32 * 60., 30., 55., 12.),
                ..Word::default()
            }
        }
        let mut p = PageInput {
            words: vec![
                item(0, "Independent", false),
                item(1, "contractor", false),
                item(2, "$123.00", false),
                item(3, "100", false),
                item(4, "200", false),
                item(5, "t0tal", false),
                item(0, "Independent", true),
                item(1, "contractor", true),
                item(2, "$128.00", true),
                item(3, "100200", true),
                item(5, "total", true),
            ],
            ..Default::default()
        };
        p.words[8].confidence = 0.52;
        p.words[9].bbox.w = 115.;
        assert!(align(&mut p, 6));
        assert!(p.words[2..5].iter().all(|w| w.excluded.is_none()));
        assert_eq!(p.words[6].excluded, Some(Exclusion::OcrConflict(2)));
        assert_eq!(p.words[7].excluded, Some(Exclusion::OcrConflict(4)));
        assert_eq!(p.words[5].excluded, Some(Exclusion::OcrConflict(8)));
        assert_eq!(p.words[8].text, "total");
    }
    #[test]
    fn distinct_signs_of_corruption_are_needed_for_a_second_reading() {
        let region = Rect::new(0., 0., 300., 450.);
        let mut p = PageInput {
            width: 300.,
            height: 450.,
            images: vec![region],
            words: (0..20)
                .map(|i| Word {
                    text: "McDonald".into(),
                    hidden: true,
                    size: 10.,
                    origin: Origin::Native,
                    bbox: Rect::new(30., 15. * i as f32, 45., 10.),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        };
        assert!(!suspect(&p, &[(region, false)]));
        p.words[0].text = "[ranse".into();
        assert!(suspect(&p, &[(region, false)]));
        p.words[0].hidden = false;
        assert!(!suspect(&p, &[(region, false)]));
        assert!(!anomaly("[alpha]"));
    }

    #[test]
    fn long_weak_words_need_nearly_complete_spatial_support() {
        let mut p = PageInput::default();
        for fresh in [false, true] {
            for i in 0..40 {
                let long = i % 4 == 0;
                p.words.push(Word {
                    text: if !fresh {
                        "original"
                    } else if long {
                        "independently"
                    } else {
                        "other"
                    }
                    .into(),
                    origin: if fresh { Origin::Ocr } else { Origin::Native },
                    hidden: !fresh,
                    confidence: if long { 0.5 } else { 0.9 },
                    bbox: Rect::new(0., 20. * i as f32, 90., 12.),
                    ..Default::default()
                });
            }
        }
        let mut partial = p.clone();
        for w in &mut partial.words[40..48] {
            w.bbox.x += 150.;
        }
        assert!(!align(&mut partial, 40));
        assert!(align(&mut p, 40));
    }

    #[test]
    fn exact_numeric_parts_preserve_source_and_neighbor() {
        let mut p = PageInput::default();
        let mut add = |text: &str, x: f32, width: f32, fresh: bool| {
            p.words.push(Word {
                text: text.into(),
                hidden: !fresh,
                confidence: 1.,
                origin: if fresh { Origin::Ocr } else { Origin::Native },
                bbox: Rect::new(x, 0., width, 10.),
                ..Word::default()
            })
        };
        add("Reimbursement", 0., 100., false);
        add("$1045.23", 110., 70., false);
        add("Accounts", 190., 70., false);
        add("Reimbursement", 0., 100., true);
        add("$1045.", 110., 50., true);
        add("2", 161., 8., true);
        add("3", 171., 8., true);
        add("Accounts", 190., 70., true);
        assert!(split_number(&p.words[1], 1, &p.words[3..], &[1, 1, 0, 0, 1]).is_some());
        let mut shifted = p.clone();
        shifted.words[6].line = 2;
        assert!(split_number(&p.words[1], 1, &shifted.words[3..], &[1, 1, 0, 0, 1]).is_none());
        assert!(align(&mut p, 3));
        assert_eq!(p.words.len(), 6);
        assert!(p.words[..3].iter().all(|w| w.excluded.is_none()));
        assert!(
            p.words[3..]
                .iter()
                .all(|w| w.excluded == Some(Exclusion::OcrConflict(1)))
        );
    }
}
