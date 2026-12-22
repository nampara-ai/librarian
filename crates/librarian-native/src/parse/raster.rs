//! Read displayed raster placements, retaining the source crop before OCR preprocessing.
use super::*;
use crate::ocr::OcrWord;
use image::{DynamicImage, GrayImage, Luma};
use librarian_core::layout::{RasterRegion, RasterStatus};

pub(super) fn placements(page: &PageInput) -> Vec<Rect> {
    let mut regions: Vec<Rect> = Vec::new();
    for rect in &page.images {
        let mut rect = Rect::from_edges(
            rect.x.max(0.),
            rect.y.max(0.),
            rect.right().min(page.width),
            rect.bottom().min(page.height),
        );
        if !rect.finite() || rect.w < 14. || rect.h < 14. {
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
    regions.retain(|r| r.area() >= 0.0015 * page.width * page.height);
    regions
}

pub(super) fn read_region(
    page: &mut PageInput,
    bbox: Rect,
    image: Option<&DynamicImage>,
    reader: Option<&mut Reader>,
    font: u32,
    mut save: impl FnMut(&DynamicImage) -> Result<Option<String>>,
) -> Result<()> {
    let mut region = RasterRegion {
        bbox,
        status: RasterStatus::Unread,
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
            page.raster_regions.push(region);
            return Ok(());
        }
        let crop = image.crop_imm(x, y, right - x, bottom - y);
        region.asset = save(&crop)?;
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
            let (ocr_image, rules) = remove_grid(&crop);
            region.ruled = !rules.is_empty();
            page.rules.extend(rules.into_iter().map(to_page));
            let words = reader.read(&ocr_image)?;
            let mut seen = false;
            let native = page.words.len();
            let base = page.words.iter().map(|w| w.line).max().map_or(0, |v| v + 1);
            let word_box = |word: &OcrWord| {
                let [wx, wy, w, h] = word.rect;
                to_page(Rect::new(wx, wy, w, h))
            };
            let phrase_matches: Vec<_> = words
                .chunk_by(|a, b| a.line == b.line)
                .flat_map(|line| native_phrase_matches(line, &page.words, word_box))
                .collect();
            for (index, word) in words.iter().enumerate() {
                let bbox = word_box(word);
                let text: String = word.text.chars().filter(|c| !c.is_control()).collect();
                if !bbox.finite() || bbox.area() <= 0. || text.trim().is_empty() {
                    continue;
                }
                seen = true;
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
                let anchor = aligned
                    .filter(|i| conflicts.contains(i))
                    .or_else(|| (conflicts.len() == 1).then(|| conflicts[0]));
                if matched.is_none_or(|i| page.words[i].text == text) {
                    let slot = matched.unwrap_or(page.words.len()) as u32;
                    for i in conflicts {
                        page.words[i].excluded = Some(Exclusion::OcrConflict(slot));
                    }
                }
                if let Some(source) = matched {
                    let existing = &mut page.words[source];
                    if existing.hidden {
                        existing.origin = Origin::OcrLayer;
                        existing.confidence = existing.confidence.min(word.score);
                    }
                    continue;
                }
                let line_word = anchor.map(|i| &page.words[i]);
                page.words.push(Word {
                    hyphen: words
                        .get(index + 1)
                        .is_none_or(|next| next.line != word.line)
                        && text.len() > 1
                        && text.ends_with('-'),
                    text,
                    bbox: line_word.map_or(bbox, |w| Rect::new(bbox.x, w.bbox.y, bbox.w, w.bbox.h)),
                    baseline: line_word.map_or(0., |w| w.baseline),
                    font,
                    size: line_word.map_or(bbox.h * 0.8, |w| w.size),
                    line: line_word.map_or(base + word.line, |w| w.line),
                    origin: Origin::Ocr,
                    confidence: word.score,
                    ..Default::default()
                });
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

/// Paddle divides a detected line into word boxes by character count. Two
/// adjacent words on the same native line can identify the text even when a
/// narrow word falls in the gap beside its true glyphs.
fn native_phrase_matches(
    line: &[OcrWord],
    native: &[Word],
    word_box: impl Fn(&OcrWord) -> Rect,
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
            matches!(w.origin, Origin::Native | Origin::OcrLayer) && bounds.contains_center(&w.bbox)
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

fn runs(image: &GrayImage, vertical: bool) -> Vec<Rect> {
    let (cols, rows) = if vertical {
        (image.height(), image.width())
    } else {
        image.dimensions()
    };
    let minimum = (cols / 40).max(32);
    let mut spans: Vec<Rect> = Vec::new();
    let mut prior: Vec<usize> = Vec::new();
    for row in 0..rows {
        let mut start = 0;
        let mut current = Vec::new();
        for col in 0..=cols {
            let dark = col < cols
                && if vertical {
                    image.get_pixel(row, col)[0]
                } else {
                    image.get_pixel(col, row)[0]
                } < 190;
            if dark {
                continue;
            }
            if col - start >= minimum {
                let index = prior
                    .iter()
                    .copied()
                    .find(|&i| {
                        let span = spans[i];
                        (span.x - start as f32).abs() <= 2.
                            && (span.right() - col as f32).abs() <= 2.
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
            start = col + 1;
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
