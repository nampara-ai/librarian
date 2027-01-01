//! Read displayed raster placements, retaining the source crop before OCR preprocessing.
use super::*;
use crate::ocr::OcrWord;
use image::{DynamicImage, GrayImage, Luma};
use librarian_core::layout::{RasterRegion, RasterStatus};
use librarian_core::studio::targets::PhraseProbe;
use std::collections::BTreeSet;

// Outlined lettering is drawn with paths. A PDF can have thousands of
// these, one small bitmap and a few selectable words in the footer. Look
// for repeated baselines across the page, not just a complex logo. This is
// a routing signal only. Keep all native words and original image boxes.
fn outlined_text(page: &PageInput) -> bool {
    if page.drawings.len() < 48 || page.width <= 0.0 || page.height <= 0.0 {
        return false;
    }
    // Occupancy, rather than path count, keeps subdivided curves from
    // dominating the vote. Space and runtime are bounded even for big plans.
    let mut bands = [0_u64; 192];
    let mut glyphs = 0;
    for r in &page.drawings {
        if !r.finite()
            || !(0.002..=0.08).contains(&(r.h / page.height))
            || !(0.08..=2.5).contains(&(r.w / r.h))
        {
            continue;
        }
        let x = r.cx() / page.width;
        let y = r.bottom() / page.height;
        if (0.0..1.0).contains(&x) && (0.0..1.0).contains(&y) {
            bands[(y * 192.0) as usize] |= 1 << (x * 64.0) as usize;
            glyphs += 1;
        }
    }
    if glyphs < 48 || glyphs / 3 <= page.text_chars as usize {
        return false;
    }
    // Require several distinct rows. Ascenders and descenders from the
    // same line can put their paths in adjacent bands.
    let mut lines = 0;
    let mut next = 0;
    for (y, band) in bands.into_iter().enumerate() {
        if y >= next && band.count_ones() >= 6 {
            lines += 1;
            next = y + 3;
        }
    }
    lines >= 4
}

// Keep scan coverage on sparse pages (including forms with a few typed
// answers). On a text-rich page, leave small illustrations in the review
// queue. A substantial pre-existing OCR layer can supply the words.
pub(super) fn select(page: &PageInput, region: Rect) -> bool {
    let substantial = region.area() >= 0.15 * page.width * page.height;
    let sparse = || {
        page.words
            .iter()
            .filter(|w| w.excluded.is_none() && w.text.contains(char::is_alphanumeric))
            .take(24)
            .count()
            < 24
    };
    if !substantial && !sparse() || !page.needs_reading(region) {
        return false;
    }
    // A full-page picture can sit behind selectable text. Count occupied
    // areas as well as words so a few typed answers, a masthead or a
    // single narrow column cannot suppress the reading of a form.
    if !substantial || page.words.len() < 120 {
        return true;
    }
    let mut mask = 0_u64;
    let mut count = 0;
    for word in &page.words {
        if word.hidden
            || word.excluded.is_some()
            || word.rotated
            || !word.bbox.finite()
            || !region.contains_center(&word.bbox)
            || word.text.contains('\u{fffd}')
            || !word.text.contains(char::is_alphanumeric)
        {
            continue;
        }
        let x = (8. * (word.bbox.cx() - region.x) / region.w) as u32;
        let y = (8. * (word.bbox.cy() - region.y) / region.h) as u32;
        mask |= 1 << (8 * y.min(7) + x.min(7));
        count += 1;
        if count >= 120 && mask.count_ones() >= 40 {
            return false;
        }
    }
    true
}

fn masthead_cell(page: &PageInput, image: Rect, body: Rect) -> bool {
    let mut borders = page.rules.iter().filter(|line| {
        line.h <= 1.5
            && (line.x - image.x).abs() <= 1.5
            && (line.right() - image.right()).abs() <= 1.5
    });
    borders
        .clone()
        .any(|line| (0.0..=image.h).contains(&(image.y - line.cy())))
        && borders.any(|line| (body.y - line.cy()).abs() <= 1.5)
        && page.words.iter().any(|w| {
            w.origin == Origin::Native
                && w.excluded.is_none()
                && !w.hidden
                && !w.rotated
                && w.bbox.y >= image.bottom()
                && w.bbox.bottom() <= body.y
                && w.bbox.x >= image.x
                && w.bbox.right() <= image.right()
                && w.text.contains(char::is_alphabetic)
        })
}

// A scan can be split into a page body and narrow images carrying a
// letterhead or contact details. A few lines of live text elsewhere on the
// page do not cover those strips. Only extend an already selected scan.
pub(super) fn include_scan_strips(page: &PageInput, regions: &mut [(Rect, bool)]) {
    let Some(&(body, _)) = regions
        .iter()
        .find(|(r, selected)| *selected && r.area() >= page.width * page.height * 0.5)
    else {
        return;
    };
    if body.w < 0.65 * page.width {
        return;
    }
    let tolerance = page.width * 0.05;
    // A clipping may have a separate masthead in one ruled column
    // above the scan. Look for a single aligned picture, then check
    // its borders and live text once, not once per image placement.
    let mut inset = regions.iter_mut().filter(|(r, selected)| {
        !*selected
            && r.w >= r.h
            && r.w < body.w - 2. * tolerance
            && r.h <= 0.12 * page.height
            && (0.0..=0.08 * page.height).contains(&(body.y - r.bottom()))
            && ((r.x - body.x).abs() <= tolerance || (r.right() - body.right()).abs() <= tolerance)
    });
    if let Some((r, selected)) = inset.next()
        && inset.next().is_none()
        && masthead_cell(page, *r, body)
        && page.needs_reading(*r)
    {
        *selected = true;
    }
    for above in [true, false] {
        let mut candidates = regions.iter_mut().filter(|(r, selected)| {
            if *selected
                || r.h > 0.12 * page.height
                || (r.x - body.x).abs() > tolerance
                || (r.right() - body.right()).abs() > tolerance
            {
                return false;
            }
            let gap = if above {
                body.y - r.bottom()
            } else {
                r.y - body.bottom()
            };
            (0.0..=0.08 * page.height).contains(&gap)
        });
        if let Some((rect, selected)) = candidates.next()
            && candidates.next().is_none()
            && page.needs_reading(*rect)
        {
            *selected = true;
        }
    }
}

/// Route the original unread placements together, before any OCR changes
/// the page. A suspect transcript still uses Studio's alternate readings.
pub(crate) fn select_for_studio(
    page: &PageInput,
    unread: impl Iterator<Item = (usize, Rect)>,
) -> impl Iterator<Item = (usize, Rect)> {
    let (slots, mut regions): (Vec<_>, Vec<_>) = unread
        .map(|(slot, bbox)| (slot, (bbox, select(page, bbox))))
        .unzip();
    include_scan_strips(page, &mut regions);
    let suspect = super::transcript::suspect(page, &regions);
    slots
        .into_iter()
        .zip(regions)
        .filter_map(move |(slot, (bbox, selected))| (selected || suspect).then_some((slot, bbox)))
}

fn sizable(page: &PageInput, region: &Rect) -> bool {
    region.w >= 14. && region.h >= 14. && region.area() >= 0.0015 * page.width * page.height
}

const SLICES: usize = 5000;

pub(super) fn placements(page: &PageInput, studio: bool, lettering: bool) -> Vec<Rect> {
    if (studio && outlined_text(page)) || page.images.len() > SLICES {
        // One composed view covers the paths and any bitmap placements
        // without sending overlapping crops to the reader a second time.
        return vec![Rect::new(0., 0., page.width, page.height)];
    }
    let mut regions: Vec<Rect> = Vec::new();
    let drawn = if lettering {
        shapes::lettering(page)
    } else {
        Vec::new()
    };
    for rect in page.images.iter().chain(&drawn) {
        let mut rect = Rect::from_edges(
            rect.x.max(0.),
            rect.y.max(0.),
            rect.right().min(page.width),
            rect.bottom().min(page.height),
        );
        if !rect.finite() || rect.w <= 0. || rect.h <= 0. {
            continue;
        }
        // Adjacent image tiles can hold different pieces of the same word.
        while let Some(index) = regions
            .iter()
            .position(|r| rect.grow(0.5).intersection_area(r) > 0.)
        {
            rect = rect.union(&regions.swap_remove(index));
        }
        regions.push(rect);
    }
    regions.retain(|region| sizable(page, region));
    if regions.is_empty() && !studio {
        let left = page.residue.iter().flatten().map(|area| {
            let around = area.grow(6.0);
            Rect::from_edges(
                around.x.max(0.),
                around.y.max(0.),
                around.right().min(page.width),
                around.bottom().min(page.height),
            )
        });
        regions.extend(left.filter(|region| sizable(page, region)));
    }
    regions
}

pub(super) fn cut(
    image: &DynamicImage,
    bbox: Rect,
    width: f32,
    height: f32,
) -> Option<DynamicImage> {
    let (sx, sy) = (image.width() as f32 / width, image.height() as f32 / height);
    let (x, y) = ((bbox.x * sx).floor() as u32, (bbox.y * sy).floor() as u32);
    let right = ((bbox.right() * sx).ceil() as u32).min(image.width());
    let bottom = ((bbox.bottom() * sy).ceil() as u32).min(image.height());
    (x < right && y < bottom).then(|| image.crop_imm(x, y, right - x, bottom - y))
}

pub(super) fn read_region(
    page: &mut PageInput,
    bbox: Rect,
    image: Option<&DynamicImage>,
    reader: Option<&mut (impl ReadRaster + ?Sized)>,
    font: u32,
    drawn: bool,
    save: impl FnMut(&DynamicImage) -> Result<Option<String>>,
) -> Result<()> {
    read(
        page,
        bbox,
        image,
        reader,
        font,
        save,
        Policy::Legacy {
            drawn,
            mapping: false,
        },
    )
}

pub(super) fn read_mapping(
    page: &mut PageInput,
    image: &DynamicImage,
    reader: &mut (impl ReadRaster + ?Sized),
    font: u32,
    studio: bool,
) -> Result<()> {
    let rect = Rect::new(0., 0., page.width, page.height);
    read(
        page,
        rect,
        Some(image),
        Some(reader),
        font,
        |_| Ok(None),
        Policy::Legacy {
            drawn: false,
            mapping: studio,
        },
    )
}

pub(super) fn read_sheet(
    page: &mut PageInput,
    bbox: Rect,
    image: &DynamicImage,
    reader: &mut impl ReadRaster,
    font: u32,
) -> Result<()> {
    read(
        page,
        bbox,
        Some(image),
        Some(reader),
        font,
        |_| Ok(None),
        Policy::Scan,
    )
}

pub(crate) fn read_for_studio(
    page: &mut PageInput,
    bbox: Rect,
    image: Option<&DynamicImage>,
    reader: Option<&mut (impl ReadRaster + ?Sized)>,
    font: u32,
    save: impl FnMut(&DynamicImage) -> Result<Option<String>>,
) -> Result<()> {
    read(page, bbox, image, reader, font, save, Policy::Alternate)
}

/// A clipped line is evidence for a source slot. It is never a new
/// standalone run, even if recognition returns half of a neighboring word.
pub(crate) fn read_slice(
    page: &mut PageInput,
    bbox: Rect,
    image: &DynamicImage,
    reader: &mut (impl ReadRaster + ?Sized),
    font: u32,
    probe: Option<PhraseProbe>,
) -> Result<()> {
    read(
        page,
        bbox,
        Some(image),
        Some(reader),
        font,
        |_| Ok(None),
        Policy::Corroborate(probe),
    )
}

enum Policy {
    Legacy { drawn: bool, mapping: bool },
    Alternate,
    Scan,
    Corroborate(Option<PhraseProbe>),
}

fn read(
    page: &mut PageInput,
    bbox: Rect,
    image: Option<&DynamicImage>,
    reader: Option<&mut (impl ReadRaster + ?Sized)>,
    font: u32,
    mut save: impl FnMut(&DynamicImage) -> Result<Option<String>>,
    policy: Policy,
) -> Result<()> {
    let mut region = RasterRegion {
        bbox,
        status: RasterStatus::Unread,
        rejected_strips: None,
        ruled: false,
        asset: None,
    };
    if let Some(image) = image {
        let sx = image.width() as f32 / page.width;
        let sy = image.height() as f32 / page.height;
        let x = (bbox.x * sx).floor() as u32;
        let y = (bbox.y * sy).floor() as u32;
        let right = ((bbox.right() * sx).ceil() as u32).min(image.width());
        let bottom = ((bbox.bottom() * sy).ceil() as u32).min(image.height());
        if x >= right || y >= bottom {
            if matches!(policy, Policy::Corroborate(_)) {
                anyhow::bail!("The requested line has no visible pixels");
            }
            page.raster_regions.push(region);
            return Ok(());
        }
        let clipped;
        let crop = if x == 0 && y == 0 && right == image.width() && bottom == image.height() {
            image
        } else {
            clipped = image.crop_imm(x, y, right - x, bottom - y);
            &clipped
        };
        region.asset = save(crop)?;
        if let Some(reader) = reader {
            // Translate from actual clipped pixel edges, allowing independent
            // PDFium rounding on each axis.
            let to_page = |r: Rect| {
                Rect::new(
                    (x as f32 + r.x) / sx,
                    (y as f32 + r.y) / sy,
                    r.w / sx,
                    r.h / sy,
                )
            };
            let (ocr_image, rules) = remove_grid(crop);
            region.ruled = !rules.is_empty();
            if !matches!(policy, Policy::Corroborate(_)) {
                let drawn = matches!(policy, Policy::Legacy { drawn: true, .. });
                let pictured = |rule: &Rect| {
                    !drawn
                        || page.images.iter().any(|image| {
                            sizable(page, image) && image.grow(1.0).contains_center(rule)
                        })
                };
                let found: Vec<Rect> = rules.into_iter().map(to_page).filter(pictured).collect();
                page.rules.extend(found);
            }
            let reading = reader.observe(&ocr_image)?;
            let mut words = reading.words;
            if matches!(policy, Policy::Scan) && !region.ruled && reader.inspect_missing_lines() {
                super::residual::complete(&ocr_image, sy, &mut words, reader)?;
            }
            if !matches!(policy, Policy::Corroborate(_)) {
                // The crop rounds outwards to whole pixels. Its first and last
                // samples can straddle the placement or page edge.
                region.rejected_strips = reading.rejected.map(|boxes| {
                    boxes
                        .into_iter()
                        .filter_map(|[x, y, w, h]| {
                            let r = to_page(Rect::new(x, y, w, h));
                            let clipped = Rect::from_edges(
                                r.x.max(bbox.x).max(0.),
                                r.y.max(bbox.y).max(0.),
                                r.right().min(bbox.right()).min(page.width),
                                r.bottom().min(bbox.bottom()).min(page.height),
                            );
                            valid_box(clipped).then_some(clipped)
                        })
                        .collect()
                });
            }
            let mut seen = false;
            let mut repeated: Vec<bool> = Vec::new();
            let native = page.words.len();
            let base = page.next_line();
            let word_box = |word: &OcrWord| {
                let [wx, wy, w, h] = word.rect;
                to_page(Rect::new(wx, wy, w, h))
            };
            if matches!(policy, Policy::Legacy { drawn: true, .. }) {
                let within = |boxes: &[Rect], word: &OcrWord| {
                    let rect = word_box(word);
                    boxes
                        .iter()
                        .any(|other| other.contains_center(&rect) || rect.contains_center(other))
                };
                let pictures: Vec<Rect> = page
                    .images
                    .iter()
                    .copied()
                    .filter(|r| sizable(page, r))
                    .collect();
                let backing: Vec<Rect> = page
                    .words
                    .iter()
                    .filter(|word| embedded(word))
                    .map(|word| word.bbox)
                    .chain(pictures.iter().copied())
                    .collect();
                let typed: Vec<Rect> = page
                    .words
                    .iter()
                    .filter(|word| !word.hidden && word.excluded.is_none())
                    .map(|word| word.bbox)
                    .collect();
                let printed = |word: &OcrWord| {
                    let rect = word_box(word);
                    typed.iter().any(|other| {
                        let least = rect.area().min(other.area());
                        rect.intersection_area(other) > 0.3 * least
                    })
                };
                let lines: Vec<Vec<&OcrWord>> = words
                    .chunk_by(|a, b| a.line == b.line)
                    .map(|line| line.iter().filter(|w| !within(&backing, w)).collect())
                    .collect();
                let lettered = lines.iter().any(|line| {
                    let new = line.iter().copied().filter(|word| !printed(word));
                    shapes::certain(&new.collect::<Vec<_>>())
                });
                let read: BTreeSet<u32> = lines
                    .iter()
                    .filter(|line| lettered && shapes::worded(line))
                    .filter_map(|line| Some(line.first()?.line))
                    .collect();
                words.retain(|word| within(&backing, word) || read.contains(&word.line));
                let pictured = |word: &OcrWord| within(&pictures, word);
                repeated = words.iter().map(|w| printed(w) && !pictured(w)).collect();
            }
            let phrase_matches: Vec<_> = if matches!(policy, Policy::Corroborate(Some(_))) {
                Vec::new()
            } else {
                words
                    .chunk_by(|a, b| a.line == b.line)
                    .flat_map(|line| native_phrase_matches(line, &page.words, word_box, &policy))
                    .collect()
            };
            if !matches!(policy, Policy::Legacy { .. }) {
                let mut readings = Vec::new();
                for (index, word) in words.iter().enumerate() {
                    let rect = word_box(word);
                    let text: String = word.text.chars().filter(|c| !c.is_control()).collect();
                    if !valid_box(rect) || text.trim().is_empty() {
                        continue;
                    }
                    let mut token = Word {
                        hyphen: words
                            .get(index + 1)
                            .is_none_or(|next| next.line != word.line)
                            && text.len() > 1
                            && text.ends_with('-'),
                        text,
                        bbox: rect,
                        font,
                        size: rect.h * 0.8,
                        line: base.saturating_add(word.line),
                        origin: Origin::Ocr,
                        confidence: word.score,
                        reread: word.reread,
                        ..Default::default()
                    };
                    if let Policy::Corroborate(Some(probe)) = policy {
                        // source_slot can mark several hidden words as covered.
                        // The context of a phrase probe must be read-only.
                        let slot = probe.slot();
                        let Some(w) = page.words.get(slot).filter(|w| embedded(w)) else {
                            continue;
                        };
                        if w.bbox.contains_center(&rect) || rect.contains_center(&w.bbox) {
                            readings.push((token, Some(slot)));
                        }
                        continue;
                    }
                    let source = source_slot(&mut page.words, &mut token, phrase_matches[index]);
                    readings.push((token, source));
                }
                region.status = if let Policy::Corroborate(Some(probe)) = policy {
                    // An optional spelling check cannot reclassify a hidden
                    // source word or affect the confidence of a neighbor.
                    let accepted = if let Some((anchor, expected)) = probe.locator() {
                        // A directory can pick a crop. The alternative must come
                        // from the actual pixels, with its label on this same line.
                        if let [(token, Some(_))] = readings.as_slice()
                            && let Some(label) = page.words.get(anchor)
                            && token.text == expected.to_string()
                            && matches!(token.text.len(), 2..=5)
                            && (0.6..=1.).contains(&token.confidence)
                        {
                            let supports = words.iter().filter(|w| {
                                base.saturating_add(w.line) == token.line
                                    && (0.6..=1.).contains(&w.score)
                                    && w.text == label.text
                                    && label.bbox.right() < token.bbox.x
                                    && word_box(w).contains_center(&label.bbox)
                                    && label.bbox.contains_center(&word_box(w))
                            });
                            supports.count() == 1
                                && !words.iter().any(|w| {
                                    base.saturating_add(w.line) == token.line
                                        && word_box(w).cx() > token.bbox.right()
                                })
                        } else {
                            false
                        }
                    } else {
                        single_reading(page, probe, &readings)
                    };
                    if accepted {
                        let (token, _) = readings.remove(0);
                        record_conflict(page, probe.slot(), token);
                    }
                    if words.is_empty() {
                        RasterStatus::NoText
                    } else {
                        RasterStatus::NativeCovered
                    }
                } else {
                    merge_alternates(
                        page,
                        bbox,
                        readings,
                        matches!(policy, Policy::Corroborate(_)),
                    )
                };
                page.raster_regions.push(region);
                return Ok(());
            }
            // Track agreements and conflicts from this region only. Earlier
            // images can overlap the same page without confirming any word.
            let mut agreements = Vec::new();
            let mut disputes = Vec::new();
            let ink_box = |word: &OcrWord| {
                word.ink.filter(|_| word.turn == 0).map_or_else(
                    || word_box(word),
                    |[x, y, w, h]| to_page(Rect::new(x, y, w, h)),
                )
            };
            let mappings = if matches!(policy, Policy::Legacy { mapping: true, .. }) {
                librarian_core::records::corroborated_numbers(
                    page,
                    words.iter().map(|word| Word {
                        text: word.text.clone(),
                        origin: Origin::Ocr,
                        bbox: ink_box(word),
                        rotated: word.turn != 0,
                        confidence: word.score,
                        ..Default::default()
                    }),
                )
            } else {
                Default::default()
            };
            for (index, word) in words.iter().enumerate() {
                let bbox = ink_box(word);
                let text: String = word.text.chars().filter(|c| !c.is_control()).collect();
                if !bbox.finite() || bbox.area() <= 0. || text.trim().is_empty() {
                    continue;
                }
                seen = true;
                let across = if word.turn % 2 == 1 { bbox.w } else { bbox.h };
                let aligned = phrase_matches[index].filter(|&i| page.words[i].excluded.is_none());
                let mut matched = aligned.filter(|&i| {
                    let w = &page.words[i];
                    !w.hidden || w.text == text
                });
                let mut conflicts = Vec::new();
                if matched.is_none_or(|i| page.words[i].hidden) {
                    for (i, w) in page.words[..native].iter().enumerate() {
                        if w.excluded.is_some()
                            || (aligned != Some(i)
                                && (!(w.bbox.contains_center(&bbox)
                                    || bbox.contains_center(&w.bbox))
                                    || w.bbox.intersection_area(&bbox)
                                        < 0.5 * w.bbox.area().min(bbox.area())))
                        {
                            continue;
                        }
                        if !w.hidden {
                            matched = Some(i);
                            break;
                        }
                        if w.text == text {
                            matched = Some(i);
                        } else if w.origin == Origin::Native
                            && (aligned == Some(i) || !phrase_matches.contains(&Some(i)))
                        {
                            conflicts.push(i);
                        }
                    }
                }
                // Require the normal overlap merger to pick exactly this
                // source and reject a competing visible owner. Displace
                // only as we append the matching optical slot below.
                let replacement = matched.filter(|&i| {
                    mappings.get(&index) == Some(&i)
                        && conflicts.is_empty()
                        && page.words[..native].iter().enumerate().all(|(k, w)| {
                            k == i
                                || w.excluded.is_some()
                                || !(w.bbox.contains_center(&bbox) || bbox.contains_center(&w.bbox))
                        })
                });
                if replacement.is_some() {
                    matched = None;
                }
                // An omitted duplicate never gets a slot. A link to the
                // next free slot would silently identify a different word.
                if matched.is_none() && repeated.get(index) == Some(&true) {
                    continue;
                }
                if matched.is_none_or(|i| page.words[i].text == text) {
                    if let (None, [i]) = (matched, conflicts.as_slice())
                        && word.score < 0.75
                        && word.turn == 0
                    {
                        disputes.push((*i, page.words.len() - native));
                    }
                    let slot = matched.unwrap_or(page.words.len()) as u32;
                    for i in conflicts {
                        page.words[i].excluded = Some(Exclusion::OcrConflict(slot));
                    }
                }
                if let Some(source) = matched {
                    let existing = &mut page.words[source];
                    if existing.hidden {
                        if !existing.rotated && word.turn == 0 && word.score >= 0.75 {
                            agreements.push(source);
                        }
                        existing.origin = Origin::OcrLayer;
                        existing.confidence = existing.confidence.min(word.score);
                        existing.bbox = bbox;
                        existing.baseline = 0.;
                        existing.font = font;
                        existing.size = across * 0.8;
                        existing.rotated = word.turn != 0;
                        existing.quarter_turns = word.turn;
                        existing.line = base + word.line;
                    }
                    continue;
                }
                if let Some(i) = replacement {
                    page.words[i].excluded = Some(Exclusion::Undecodable);
                }
                page.words.push(Word {
                    digit_source: replacement.map(|i| i as u32),
                    hyphen: words
                        .get(index + 1)
                        .is_none_or(|next| next.line != word.line)
                        && text.len() > 1
                        && text.ends_with('-'),
                    text,
                    bbox,
                    font,
                    size: across * 0.8,
                    rotated: word.turn != 0,
                    quarter_turns: word.turn,
                    line: base + word.line,
                    origin: Origin::Ocr,
                    confidence: word.score,
                    reread: word.reread,
                    ..Default::default()
                });
            }
            if !disputes.is_empty()
                && !agreements.is_empty()
                && page.words.len().saturating_mul(disputes.len()) <= 8_000_000
            {
                let (old, new) = page.words.split_at_mut(native);
                super::transcript::repeated_words(
                    old,
                    new,
                    agreements.into_iter(),
                    disputes.into_iter(),
                );
            }
            region.status = if page.words.len() > native {
                RasterStatus::Recognized
            } else if seen {
                RasterStatus::NativeCovered
            } else {
                RasterStatus::NoText
            };
        }
    }
    page.raster_regions.push(region);
    Ok(())
}

fn valid_box(r: Rect) -> bool {
    r.finite() && r.w > 0. && r.h > 0. && r.area().is_finite() && r.area() > 0.
}

fn embedded(w: &Word) -> bool {
    w.excluded.is_none()
        && matches!(w.origin, Origin::Native | Origin::OcrLayer)
        && valid_box(w.bbox)
        && !w.text.trim().is_empty()
}

// A superscript often gets a different OCR line number from both
// neighbors. Require raised ink between the two printed words instead.
// Reader boxes may extend below the baseline or into adjacent letters.
fn raised_ink(
    image: &DynamicImage,
    window: Rect,
    reading: Rect,
    mark: Rect,
    left: Rect,
    right: Rect,
) -> Option<Rect> {
    let sx = window.w / image.width() as f32;
    let sy = window.h / image.height() as f32;
    let baseline = left.bottom().min(right.bottom());
    let middle = left.cy().min(right.cy());
    let body = left.h.min(right.h);
    let lo = reading.x.max(left.right());
    let hi = reading.right().min(right.x);
    let top = reading.y.max(mark.y - 0.25 * body);
    if lo >= hi || top >= middle || reading.y >= middle || reading.bottom() < mark.y {
        return None;
    }
    let grey = image.to_luma8();
    let x0 = ((lo - window.x) / sx).round() as u32;
    let x1 = (((hi - window.x) / sx).round() as u32).min(grey.width());
    let y0 = ((top - window.y) / sy).floor() as u32;
    let y1 = (((baseline - window.y) / sy).ceil() as u32).min(grey.height());
    let mut min_x = x1;
    let mut min_y = y1;
    let mut max_x = x0;
    let mut max_y = y0;
    let mut count = 0;
    for x in x0..x1 {
        let mut dark = (y0..y1).filter(|&y| grey.get_pixel(x, y).0[0] < 128);
        let Some(first) = dark.next() else { continue };
        // Omit isolated noise and the preceding word's trailing comma.
        if window.y + first as f32 * sy >= middle {
            continue;
        }
        let Some(last) = dark.next_back() else {
            continue;
        };
        count += 1;
        min_x = min_x.min(x);
        max_x = max_x.max(x + 1);
        min_y = min_y.min(first);
        max_y = max_y.max(last + 1);
    }
    if count < 3 {
        return None;
    }
    let ink = Rect::from_edges(
        window.x + min_x as f32 * sx,
        window.y + min_y as f32 * sy,
        window.x + max_x as f32 * sx,
        window.y + max_y as f32 * sy,
    );
    (ink.h >= 0.2 * body
        && ink.h <= 0.85 * body
        && ink.cy() < middle
        && ink.bottom() <= baseline - 0.2 * body
        && ink.y <= mark.bottom() + 0.35 * body
        && ink.x <= mark.cx()
        && ink.right() >= mark.cx()
        && reading.contains_center(&ink))
    .then_some(ink)
}

/// A single tiny mark needs surrounding text at a larger scale. Keep only
/// evidence that is physically between the same two printed words. There is
/// deliberately no number inference from a note elsewhere on the page.
pub(crate) fn read_raised(
    windows: &PageWindows<'_, '_>,
    page: &mut PageInput,
    bbox: Rect,
    reader: &mut impl ReadRaster,
    font: u32,
    probe: PhraseProbe,
) -> Result<()> {
    let (image, window) = windows
        .mark_crop(page.width, page.height, bbox)
        .context("Cannot render the raised mark")?;
    let sx = window.w / image.width() as f32;
    let sy = window.h / image.height() as f32;
    let slot = probe.slot();
    let mark = page.words[slot].bbox;
    let left = &page.words[slot - 1];
    let right = &page.words[slot + 1];
    // Keep both complete neighbors, without clipped letters from another
    // word. Round to the same pixel grid as the source window.
    let pad = (left.size.min(right.size) / (6. * sx)).round() as u32;
    let first = (((left.bbox.x - window.x) / sx).round() as u32).saturating_sub(pad);
    let last = (((right.bbox.right() - window.x) / sx).round() as u32)
        .saturating_add(pad)
        .min(image.width());
    let (image, window) = if first < last {
        (
            image.crop_imm(first, 0, last - first, image.height()),
            Rect::new(
                window.x + first as f32 * sx,
                window.y,
                (last - first) as f32 * sx,
                window.h,
            ),
        )
    } else {
        (image, window)
    };
    let words = reader.read(&image)?;
    let located = |token: &OcrWord| {
        let [x, y, w, h] = token.ink.unwrap_or(token.rect);
        Rect::new(window.x + x * sx, window.y + y * sy, w * sx, h * sy)
    };
    let anchor = |source: &Word, read: &OcrWord| {
        let r = located(read);
        let punctuation = |c: char| !c.is_alphanumeric();
        let label = source.text.trim_matches(punctuation);
        !label.is_empty()
            && read.text.trim_matches(punctuation) == label
            && valid_box(r)
            && r.contains_center(&source.bbox)
            && source.bbox.overlap_x(&r) >= 0.5 * source.bbox.w
    };
    let mut contenders = words.iter().enumerate().filter(|(_, t)| {
        let b = located(t);
        valid_box(b)
            && b.cx() >= left.bbox.right()
            && b.cx() <= right.bbox.x
            && b.y < left.bbox.cy().min(right.bbox.cy())
            && b.bottom() >= mark.y
    });
    if let Some((i, word)) = contenders.next()
        && contenders.next().is_none()
        && let Some([before, _, after]) =
            i.checked_sub(1).and_then(|start| words.get(start..=i + 1))
        && [before, word, after].iter().all(|w| w.turn == 0)
        && (1..=3).contains(&word.text.len())
        && word.text.bytes().all(|b| b.is_ascii_digit())
        && anchor(left, before)
        && anchor(right, after)
        && let Some(rect) = raised_ink(&image, window, located(word), mark, left.bbox, right.bbox)
        && !page
            .words
            .iter()
            .enumerate()
            .any(|(k, w)| k != slot && w.excluded.is_none() && rect.contains_center(&w.bbox))
    {
        keep_reading(page, slot, word, rect, font);
    }
    finish_crop(page, bbox, &words);
    Ok(())
}

fn keep_reading(page: &mut PageInput, slot: usize, word: &OcrWord, rect: Rect, font: u32) {
    let token = Word {
        text: word.text.clone(),
        bbox: rect,
        font,
        size: rect.h * 0.8,
        line: page.next_line().saturating_add(word.line),
        origin: Origin::Ocr,
        confidence: word.score,
        reread: word.reread,
        ..Default::default()
    };
    record_conflict(page, slot, token);
}

fn finish_crop(page: &mut PageInput, bbox: Rect, words: &[OcrWord]) {
    page.raster_regions.push(RasterRegion {
        bbox,
        ruled: false,
        asset: None,
        rejected_strips: None,
        status: if words.is_empty() {
            RasterStatus::NoText
        } else {
            RasterStatus::NativeCovered
        },
    });
}

/// A damaged index subject has its own small crop. Only a single, independently
/// supported observation at the original slot can become a manual choice.
pub(crate) fn read_subject(
    windows: &PageWindows<'_, '_>,
    page: &mut PageInput,
    bbox: Rect,
    reader: &mut impl ReadRaster,
    font: u32,
    probe: PhraseProbe,
    vocabulary: &librarian_core::studio::targets::SubjectWords,
) -> Result<()> {
    let (image, window) = windows
        .mark_crop(page.width, page.height, bbox)
        .context("Cannot render the index subject")?;
    let sx = window.w / image.width() as f32;
    let sy = window.h / image.height() as f32;
    let slot = probe.slot();
    let current = page
        .words
        .get(slot)
        .filter(|w| embedded(w))
        .context("Missing original index subject")?;
    let original = current.bbox;
    let words = reader.read(&image)?;
    if let [word] = words.as_slice()
        && word.turn == 0
        && vocabulary.supports(page.number, &current.text, &word.text)
    {
        let [x, y, w, h] = word.ink.unwrap_or(word.rect);
        // Both fresh and cached observations can provide tighter ink
        // bounds than the word rectangle. Check the coordinates we use.
        if !(x >= 0.
            && y >= 0.
            && w > 0.
            && h > 0.
            && x + w <= image.width() as f32
            && y + h <= image.height() as f32)
        {
            return Ok(());
        }
        let rect = Rect::new(window.x + x * sx, window.y + y * sy, w * sx, h * sy);
        if valid_box(rect)
            && rect.contains_center(&original)
            && original.contains_center(&rect)
            && rect.overlap_x(&original) >= 0.65 * original.w.max(rect.w)
            && rect.overlap_y(&original) >= 0.60 * original.h.min(rect.h)
            && !page.words.iter().enumerate().any(|(i, near)| {
                i != slot && near.excluded.is_none() && rect.contains_center(&near.bbox)
            })
        {
            keep_reading(page, slot, word, rect, font);
            // A rejected suggestion must not prevent another reader
            // from trying the same crop on the child.
            finish_crop(page, bbox, &words);
        }
    }
    Ok(())
}

fn single_reading(
    page: &PageInput,
    probe: PhraseProbe,
    readings: &[(Word, Option<usize>)],
) -> bool {
    let [(token, Some(slot))] = readings else {
        return false;
    };
    let source = &page.words[*slot];
    let r = token.bbox;
    source.bbox.contains_center(&r)
        && r.contains_center(&source.bbox)
        && !page
            .words
            .iter()
            .enumerate()
            .any(|(i, w)| i != *slot && embedded(w) && r.contains_center(&w.bbox))
        && probe.accepts(page, &token.text)
}

// A single edge is all Exclusion can encode. Keep the complete observed box
// for the slice reader; never split a merged amount across invented tokens.
fn source_slot(words: &mut [Word], token: &mut Word, phrase: Option<usize>) -> Option<usize> {
    if let Some(i) = phrase.filter(|&i| embedded(&words[i])) {
        return Some(i);
    }
    let a = token.bbox;
    let mut best = None;
    let mut score = 0.;
    let mut runner = 0.0_f32;
    for (i, w) in words.iter_mut().enumerate() {
        let b = w.bbox;
        if !embedded(w)
            || a.overlap_y(&b) < 0.5 * a.h.min(b.h)
            || a.overlap_x(&b) < 0.45 * a.w.min(b.w)
        {
            continue;
        }
        // A merged OCR box may span several hidden source slots. Keep all
        // supported fragments readable, not just the one carrying the edge.
        if w.hidden && a.contains_center(&b) && a.h.max(b.h) <= 2. * a.h.min(b.h) {
            w.origin = Origin::OcrLayer;
        }
        let overlap = a.intersection_area(&b);
        let quality = overlap / a.area().max(b.area());
        let exact = w.text == token.text && quality >= 0.5;
        let priority = if exact { 1. + quality } else { quality };
        if priority > score {
            runner = score;
            best = Some(i);
            score = priority;
        } else {
            runner = runner.max(priority);
        }
    }
    // An isolated box straddling equal source slots cannot corroborate
    // either one. Account for f32 roundoff before resolving the tie.
    if runner > 0. && score - runner <= 0.001 {
        token.excluded = Some(Exclusion::UnanchoredOcr);
        return None;
    }
    best
}

// Require actual enclosing rules, not just a grid somewhere on the sheet.
fn in_grid(rules: &[Rect], r: Rect) -> bool {
    let (mut left, mut right, mut top, mut bottom) = (false, false, false, false);
    for rule in rules {
        if rule.w <= 1. && rule.y <= r.cy() && r.cy() <= rule.bottom() {
            left |= rule.cx() < r.cx();
            right |= rule.cx() > r.cx();
        }
        if rule.h <= 1. && rule.x <= r.cx() && r.cx() <= rule.right() {
            top |= rule.cy() < r.cy();
            bottom |= rule.cy() > r.cy();
        }
    }
    left && right && top && bottom
}

// Literal comparison includes signs, decimal separators and dates.
fn record_conflict(page: &mut PageInput, i: usize, mut token: Word) {
    if page.words.iter().any(|prior| {
        matches!(prior.excluded,Some(Exclusion::OcrConflict(idx)) if idx as usize==i)
            && prior.text == token.text
            && prior.bbox.contains_center(&token.bbox)
    }) {
        return;
    }
    token.excluded = Some(Exclusion::OcrConflict(i as u32));
    page.words.push(token);
}

fn merge_alternates(
    page: &mut PageInput,
    region: Rect,
    readings: Vec<(Word, Option<usize>)>,
    corroborate: bool,
) -> RasterStatus {
    if readings.is_empty() {
        return RasterStatus::NoText;
    }
    // On an already transcribed sheet a dense second body can be a screen
    // capture, artwork or background. Preserve small omissions, local gaps
    // in confirmed lines and table cells. Do not fabricate conflict edges
    // from unrelated picture labels to distant source words.
    let sheet = region.area() >= 0.4 * page.width * page.height;
    let guarded = sheet && !page.needs_reading(region);
    let mut anchors = std::collections::BTreeMap::<u32, Vec<Rect>>::new();
    let mut isolated = 0;
    if guarded {
        for (token, slot) in &readings {
            if slot.is_some_and(|i| page.words[i].text == token.text) {
                anchors.entry(token.line).or_default().push(token.bbox);
            } else if slot.is_none()
                && token.excluded.is_none()
                && !in_grid(&page.rules, token.bbox)
            {
                isolated += 1;
            }
        }
    }
    let mut added = false;
    for (mut token, slot) in readings {
        if let Some(i) = slot {
            let source = &mut page.words[i];
            // Supported invisible text must remain readable even on mixed
            // pages where the whole-page hidden-layer heuristic is false.
            if source.hidden {
                source.origin = Origin::OcrLayer;
            }
            if source.text == token.text {
                source.corroborated = true;
                if source.hidden {
                    source.confidence = source.confidence.min(token.confidence);
                }
                continue;
            }
            record_conflict(page, i, token);
            continue;
        } else if corroborate || token.excluded.is_some() {
            token.excluded = Some(Exclusion::UnanchoredOcr);
        } else {
            let r = token.bbox;
            if isolated >= 24
                && !in_grid(&page.rules, r)
                && !anchors
                    .get(&token.line)
                    .is_some_and(|line| line.iter().any(|a| a.grow(2. * r.h).contains_center(&r)))
            {
                token.excluded = Some(Exclusion::UnanchoredOcr);
            } else {
                added = true;
            }
        }
        page.words.push(token);
    }
    if added {
        RasterStatus::Recognized
    } else {
        RasterStatus::NativeCovered
    }
}

/// Legacy Paddle results divide each line into word boxes by character count. Two
/// adjacent words on the same native line can identify the text even when a
/// narrow word falls in the gap beside its true glyphs.
fn native_phrase_matches(
    line: &[OcrWord],
    native: &[Word],
    word_box: impl Fn(&OcrWord) -> Rect,
    policy: &Policy,
) -> Vec<Option<usize>> {
    let mut matches = vec![None; line.len()];
    if line.len() < 2 || native.is_empty() {
        return matches;
    }
    let boxes: Vec<_> = line.iter().map(word_box).collect();
    let bounds = boxes.iter().copied().reduce(|a, b| a.union(&b)).unwrap();
    let mut candidates: Vec<_> = native
        .iter()
        .enumerate()
        .filter(|(_, w)| {
            // During Studio import an excluded slot cannot anchor its neighbor.
            (matches!(policy, Policy::Legacy { .. }) || w.excluded.is_none())
                && matches!(w.origin, Origin::Native | Origin::OcrLayer)
                && bounds.contains_center(&w.bbox)
        })
        .collect();
    candidates.sort_by(|(_, a), (_, b)| {
        a.line
            .cmp(&b.line)
            .then_with(|| a.bbox.x.total_cmp(&b.bbox.x))
    });
    let mut consumed = 0;
    for i in 0..line.len() - 1 {
        // Consecutive pairs may share their middle word. Each native token
        // otherwise confirms at most one OCR token, including repeated labels.
        let start = consumed - usize::from(matches[i].is_some());
        let phrase_box = boxes[i].union(&boxes[i + 1]);
        let mut pairs = candidates[start..]
            .windows(2)
            .enumerate()
            .filter(|(_, pair)| {
                let source_box = pair[0].1.bbox.union(&pair[1].1.bbox);
                pair[0].1.line == pair[1].1.line
                    && pair[0].1.text == line[i].text
                    && pair[1].1.text == line[i + 1].text
                    && source_box.overlap_x(&phrase_box) >= 0.5 * source_box.w.min(phrase_box.w)
            });
        if let Some((offset, _)) = pairs.next()
            && pairs.next().is_none()
            && matches[i].is_none_or(|index| index == start + offset)
        {
            matches[i] = Some(start + offset);
            matches[i + 1] = Some(start + offset + 1);
            consumed = start + offset + 2;
        }
    }
    // A clipped word between two confirmed phrases can lose a leading or
    // trailing glyph. Only reconcile it with the single intervening native
    // word when the boxes also overlap or the text is identical.
    for i in 1..line.len() - 1 {
        let (Some(left), None, Some(right)) = (matches[i - 1], matches[i], matches[i + 1]) else {
            continue;
        };
        if right == left + 2 && candidates[left].1.line == candidates[right].1.line {
            let source = candidates[left + 1].1;
            let text = line[i].text.as_str();
            if source.text == text
                || (source.bbox.overlap_x(&boxes[i]) > 0.
                    && (source.hidden
                        || source.text.starts_with(text)
                        || source.text.ends_with(text)))
            {
                matches[i] = Some(left + 1);
            }
        }
    }
    matches
        .into_iter()
        .map(|slot| slot.map(|s| candidates[s].0))
        .collect()
}

/// Find thin horizontal and vertical ink runs with at least two crossings
/// in each direction. Supply the original borders to the layout table reader;
/// erase them in the engine input so they do not join neighboring characters.
fn remove_grid(image: &DynamicImage) -> (DynamicImage, Vec<Rect>) {
    let mut pixels = image.to_luma8();
    let horizontal = runs(&pixels, false);
    // Every accepted grid needs two horizontal strokes even before
    // crossing checks. On ordinary pages this avoids a column-major pass.
    if horizontal.len() < 2 {
        return (DynamicImage::ImageLuma8(pixels), Vec::new());
    }
    let vertical = runs(&pixels, true);
    let crosses = |h: &Rect, v: &Rect| h.grow(1.).intersection_area(v) > 0.;
    let horizontal: Vec<_> = horizontal
        .into_iter()
        .filter(|h| vertical.iter().filter(|v| crosses(h, v)).take(2).count() == 2)
        .collect();
    let vertical: Vec<_> = vertical
        .into_iter()
        .filter(|v| horizontal.iter().filter(|h| crosses(h, v)).take(2).count() == 2)
        .collect();
    let mut rules = Vec::new();
    if horizontal.len() >= 2 && vertical.len() >= 2 {
        for (rect, vertical) in horizontal
            .into_iter()
            .map(|r| (r, false))
            .chain(vertical.into_iter().map(|r| (r, true)))
        {
            for y in rect.y as u32..rect.bottom() as u32 {
                for x in rect.x as u32..rect.right() as u32 {
                    pixels.put_pixel(x, y, Luma([255]));
                }
            }
            rules.push(if vertical {
                Rect::new(rect.cx(), rect.y, 0., rect.h)
            } else {
                Rect::new(rect.x, rect.cy(), rect.w, 0.)
            });
        }
    }
    (DynamicImage::ImageLuma8(pixels), rules)
}

/// Each consecutive window of minimum length must end in dark ink to
/// be part of an unbroken rule starting at its first pixel. A light probe
/// excludes every start through that probe. For a dark probe recover the
/// full containing run, keeping the exact boundaries and order.
fn long_runs(
    cols: u32,
    minimum: u32,
    dark: impl Fn(u32) -> bool,
) -> impl Iterator<Item = (u32, u32)> {
    debug_assert!(minimum > 0);
    let mut first = 0;
    std::iter::from_fn(move || {
        while cols - first >= minimum {
            let probe = first + minimum - 1;
            if !dark(probe) {
                first = probe + 1;
                continue;
            }
            let mut start = probe;
            while start > first && dark(start - 1) {
                start -= 1;
            }
            let mut end = probe + 1;
            while end < cols && dark(end) {
                end += 1;
            }
            first = end.saturating_add(1).min(cols);
            if end - start >= minimum {
                return Some((start, end));
            }
        }
        None
    })
}

pub(super) fn runs(image: &GrayImage, vertical: bool) -> Vec<Rect> {
    let (cols, rows) = if vertical {
        (image.height(), image.width())
    } else {
        image.dimensions()
    };
    let minimum = (cols / 40).max(32);
    let mut spans: Vec<Rect> = Vec::new();
    let mut prior: Vec<usize> = Vec::new();
    for row in 0..rows {
        let mut current = Vec::new();
        let dark = |col| {
            let p = if vertical {
                image.get_pixel(row, col)
            } else {
                image.get_pixel(col, row)
            };
            p[0] < 190
        };
        for (start, col) in long_runs(cols, minimum, dark) {
            let index = prior
                .iter()
                .copied()
                .find(|&i| {
                    let span = spans[i];
                    (span.x - start as f32).abs() <= 2. && (span.right() - col as f32).abs() <= 2.
                })
                .unwrap_or_else(|| {
                    spans.push(Rect::new(
                        start as f32,
                        row as f32,
                        (col - start) as f32,
                        0.,
                    ));
                    spans.len() - 1
                });
            spans[index].h += 1.;
            current.push(index);
            // Bound crossing comparisons on photographs or patterned backgrounds.
            if spans.len() > 512 {
                return Vec::new();
            }
        }
        prior = current;
    }
    let shade = |col: u32, row: u32| {
        i16::from(if vertical {
            image.get_pixel(row, col)[0]
        } else {
            image.get_pixel(col, row)[0]
        })
    };
    spans
        .into_iter()
        .filter(|r| r.h <= 6. && r.w >= 10. * r.h)
        .filter(|r| {
            // A border has lighter paper on BOTH sides. Successive dark runs
            // at the edge of a photograph or filled shape otherwise look like
            // many separate thin strokes as their endpoints move.
            let mid = r.cy() as u32;
            let above = (r.y as u32).saturating_sub(2);
            let below = (r.bottom() as u32 + 1).min(rows - 1);
            let positions = (r.x as u32..r.right() as u32).step_by(4);
            let count = positions.len();
            positions
                .filter(|&col| {
                    let ink = shade(col, mid);
                    shade(col, above) - ink > 25 && shade(col, below) - ink > 25
                })
                .count()
                * 2
                > count
        })
        .map(|r| {
            if vertical {
                Rect::new(r.y, r.x, r.h, r.w)
            } else {
                r
            }
        })
        .collect()
}

#[cfg(test)]
mod selection {
    use super::*;

    #[test]
    fn probing_preserves_all_eligible_runs() {
        let check = |bits: &[bool], min: u32| {
            let mut expect = Vec::new();
            let n = bits.len() as u32;
            let mut start = 0;
            for i in 0..=n {
                if i == n || !bits[i as usize] {
                    if i - start >= min {
                        expect.push((start, i));
                    }
                    start = i + 1;
                }
            }
            let got = long_runs(n, min, |i| bits[i as usize]).collect::<Vec<_>>();
            assert_eq!(got, expect);
        };
        for m in 0..4096 {
            let bits: Vec<_> = (0..12).map(|n| m & (1 << n) != 0).collect();
            for k in 1..=13 {
                check(&bits, k);
            }
        }
        for len in [0usize, 31, 32, 33, 100, 2401] {
            for seed in 0..64 {
                let bits: Vec<_> = (0..len).map(|x| ((x + seed) % 97) < 66).collect();
                check(&bits, (len as u32 / 40).max(32));
            }
        }
    }

    #[test]
    fn spare_answers_cannot_mask_an_unread_scan() {
        let full = Rect::new(0., 0., 600., 800.);
        let logo = Rect::new(530., 740., 60., 50.);
        let mut page = PageInput {
            width: 600.,
            height: 800.,
            images: vec![full],
            ..Default::default()
        };
        let word = |i: usize| Word {
            text: "sample".into(),
            size: 11.,
            bbox: Rect::new(
                12. + (i % 8) as f32 * 70.,
                16. + (i / 8) as f32 * 26.,
                32.,
                10.,
            ),
            ..Default::default()
        };
        assert!(select(&page, full));
        page.words.extend((0..8).map(word));
        assert!(select(&page, full));
        page.words.extend((8..128).map(|_| word(0)));
        assert!(select(&page, full));
        assert!(!select(&page, logo));
        page.words = (0..224).map(word).collect();
        assert!(!select(&page, full));
        for w in &mut page.words {
            w.text = "\u{fffd}".into();
        }
        assert!(select(&page, full));
    }
}
