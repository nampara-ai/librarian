//! Optional optical evidence for omitted initial letters in a scanned index.
//! Only the *position* is predicted. A letter must be read from an isolated
//! ink component and agree with an existing source word before insertion.
use super::{engine::CachedReader, reread::ReadRegion};
use anyhow::{Context, Result, ensure};
use image::{DynamicImage, GrayImage, Luma, imageops};
use librarian_core::{
    layout::{Origin, PageInput, Rect, Word},
    studio::{Block, Layer, SourceMap},
};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Clear,
    Clipped,
    Shape,
    Unreadable,
    Disagreement,
    Added,
}

/// One record per proposed gap, including why a gap was left empty.
/// Slot addresses refer to the retained input on the same PDF page.
#[derive(Serialize)]
pub struct Reading {
    pub page: u32,
    pub before: u32,
    pub ink: Option<Rect>,
    pub optical: Vec<String>,
    pub confidence: Option<f32>,
    pub outcome: Outcome,
    pub added: Option<u32>,
}

fn initial(page: &PageInput, slot: u32) -> Option<char> {
    let w = page.words.get(slot as usize)?;
    if w.excluded.is_some() || w.rotated {
        return None;
    }
    w.text
        .trim_start()
        .chars()
        .next()
        .filter(char::is_ascii_alphabetic)
        .map(|c| c.to_ascii_uppercase())
}

fn height(page: &PageInput) -> Option<f32> {
    let mut sizes: Vec<f32> = page
        .words
        .iter()
        .filter(|w| w.excluded.is_none() && !w.text.trim().is_empty() && w.bbox.h > 0.)
        .map(|w| w.bbox.h)
        .collect();
    let mid = sizes.len() / 2;
    if sizes.is_empty() {
        return None;
    }
    let even = sizes.len().is_multiple_of(2);
    let (low, value, _) = sizes.select_nth_unstable_by(mid, f32::total_cmp);
    Some(if even {
        (*value + low.iter().copied().fold(0., f32::max)) * 0.5
    } else {
        *value
    })
}

fn gap(page: &PageInput, row: Rect, h: f32) -> Option<Rect> {
    let left = row.x - h;
    let right = row.x + 3. * h;
    let bottom = row.y - 0.45 * h;
    if left < 0. || right > page.width || bottom > page.height {
        return None;
    }
    let mut top = (bottom - 4. * h).max(0.);
    for word in &page.words {
        let b = word.bbox;
        if b.y < bottom && b.x <= right && b.right() >= left {
            top = top.max(b.bottom() + 0.25 * h);
        }
    }
    (bottom - top >= 1.65 * h).then(|| Rect::from_edges(left, top, right, bottom))
}

pub(super) fn plan(
    map: &SourceMap,
    wanted: &BTreeSet<u32>,
    protected: &BTreeSet<u32>,
    check: &mut impl FnMut() -> Result<()>,
) -> Result<BTreeMap<u32, Vec<ReadRegion>>> {
    let mut output = BTreeMap::<u32, Vec<ReadRegion>>::new();
    let mut blocks = map.blocks.as_slice();
    let mut pages = map.coverage.as_slice();
    while !pages.is_empty() {
        check()?;
        let eligible =
            |c: &librarian_core::studio::Coverage| c.index && !protected.contains(&c.page);
        let n = pages.iter().take_while(|p| eligible(p)).count();
        let (run, rest) = pages.split_at(n.max(1));
        pages = rest;
        let (rows, rest) =
            blocks.split_at(blocks.partition_point(|b| b.element.page <= run[run.len() - 1].page));
        blocks = rest;
        if n == 0 || (!wanted.is_empty() && !run.iter().any(|c| wanted.contains(&c.page))) {
            continue;
        }
        // Require evidence of the index's casing convention within this run.
        let mut seen: BTreeSet<_> = rows
            .iter()
            .filter(|b| b.visible() && b.layer == Layer::Divider)
            .filter_map(|b| {
                let s = b.element.text.trim();
                (s.len() == 1 && s.as_bytes()[0].is_ascii_uppercase())
                    .then(|| s.as_bytes()[0] as char)
            })
            .collect();
        if seen.len() < 2 {
            continue;
        }
        // One first entry per initial across *all* eligible pages in this run,
        // even when the caller has limited the set of pages to render.
        let entry = |b: &&Block| b.visible() && b.layer == Layer::Index && b.indent == Some(0);
        let mut heights = BTreeMap::new();
        for b in rows.iter().filter(entry) {
            let e = &b.element;
            let page = &map.input.pages[e.page as usize - 1];
            let Some(&slot) = e.words.first() else {
                continue;
            };
            let Some(letter) = initial(page, slot) else {
                continue;
            };
            if !seen.insert(letter) || (!wanted.is_empty() && !wanted.contains(&e.page)) {
                continue;
            }
            // A preceding native entry owns its initial too. An optical
            // occurrence later in the run must not become the first.
            let w = &page.words[slot as usize];
            if !w.hidden && !matches!(w.origin, Origin::OcrLayer | Origin::Ocr) {
                continue;
            }
            check()?;
            let Some(h) = *heights.entry(e.page).or_insert_with(|| height(page)) else {
                continue;
            };
            if let Some(bbox) = gap(page, e.bbox, h) {
                output
                    .entry(e.page)
                    .or_default()
                    .push(ReadRegion::divider(bbox, slot));
            }
        }
    }
    Ok(output)
}

// Test topology only on the small normalized tile. A Latin capital
// normally has one connected ink mass. Refuse multiple separated marks
// but allow minor flecks. OCR must independently identify the letter.
fn one_mark(tile: &GrayImage) -> bool {
    let mut dark = tile.clone();
    let mut ink = 0usize;
    let mut largest = 0;
    let mut stack = Vec::new();
    for (x, y, v) in tile.enumerate_pixels() {
        if v[0] >= 128 {
            continue;
        }
        ink += 1;
        if dark.get_pixel(x, y)[0] >= 128 {
            continue;
        }
        dark.put_pixel(x, y, Luma([255]));
        stack.push((x, y));
        let mut size = 0;
        while let Some((a, b)) = stack.pop() {
            size += 1;
            for ny in b.saturating_sub(1)..=(b + 1).min(tile.height() - 1) {
                for nx in a.saturating_sub(1)..=(a + 1).min(tile.width() - 1) {
                    if dark.get_pixel(nx, ny)[0] < 128 {
                        stack.push((nx, ny));
                        dark.put_pixel(nx, ny, Luma([255]));
                    }
                }
            }
        }
        largest = largest.max(size);
    }
    ink > 0 && largest * 8 >= ink * 7
}

fn isolate(
    gray: &GrayImage,
    page: &PageInput,
    rect: Rect,
    h: f32,
) -> Result<(DynamicImage, Rect), Outcome> {
    let sx = gray.width() as f32 / page.width;
    let sy = gray.height() as f32 / page.height;
    let x0 = (rect.x * sx) as u32;
    let y0 = (rect.y * sy) as u32;
    let x1 = ((rect.right() * sx).ceil() as u32).min(gray.width());
    let y1 = ((rect.bottom() * sy).ceil() as u32).min(gray.height());
    let (mut l, mut t, mut r, mut b) = (x1, y1, x0, y0);
    for y in y0..y1 {
        for x in x0..x1 {
            if gray.get_pixel(x, y)[0] < 164 {
                l = l.min(x);
                t = t.min(y);
                r = r.max(x + 1);
                b = b.max(y + 1);
            }
        }
    }
    if r <= l || b <= t {
        return Err(Outcome::Clear);
    }
    if l == x0 || t == y0 || r == x1 || b == y1 {
        return Err(Outcome::Clipped);
    }
    let ink = Rect::new(
        l as f32 / sx,
        t as f32 / sy,
        (r - l) as f32 / sx,
        (b - t) as f32 / sy,
    );
    if !(0.08..=2.25).contains(&(ink.w / h)) || !(0.53..=2.).contains(&(ink.h / h)) {
        return Err(Outcome::Shape);
    }
    let mut raw = imageops::crop_imm(gray, l, t, r - l, b - t).to_image();
    let (&dark, &light) = (
        raw.iter().min().ok_or(Outcome::Clear)?,
        raw.iter().max().ok_or(Outcome::Clear)?,
    );
    if dark < light {
        for pixel in raw.iter_mut() {
            *pixel = (u16::from(*pixel - dark) * 255 / u16::from(light - dark)) as u8;
        }
    }
    let width = (48. * raw.width() as f32 / raw.height() as f32)
        .round()
        .clamp(1., 224.) as u32;
    let resized = imageops::resize(&raw, width, 48, imageops::FilterType::Lanczos3);
    if !one_mark(&resized) {
        return Err(Outcome::Shape);
    }
    let mut padded = GrayImage::from_pixel(width + 36, 84, Luma([255]));
    imageops::replace(&mut padded, &resized, 18, 18);
    Ok((DynamicImage::ImageLuma8(padded), ink))
}

pub(super) struct Sheet {
    gray: GrayImage,
    h: f32,
    line: u32,
}

impl Sheet {
    pub(super) fn new(image: &DynamicImage, page: &PageInput) -> Result<Self> {
        Ok(Self {
            gray: image.to_luma8(),
            h: height(page).context("Missing index metrics")?,
            line: page.words.iter().map(|w| w.line).max().unwrap_or_default(),
        })
    }

    pub(super) fn read(
        &mut self,
        reader: &mut CachedReader<'_>,
        page: &mut PageInput,
        rect: Rect,
        before: u32,
        font: u32,
    ) -> Result<Reading> {
        let mut item = Reading {
            page: page.number,
            before,
            ink: None,
            optical: vec![],
            confidence: None,
            outcome: Outcome::Unreadable,
            added: None,
        };
        let (image, bbox) = match isolate(&self.gray, page, rect, self.h) {
            Ok(glyph) => glyph,
            Err(reason) => {
                item.outcome = reason;
                return Ok(item);
            }
        };
        item.ink = Some(bbox);
        let words = reader.read_divider(&image)?;
        item.optical = words.iter().map(|w| w.text.clone()).collect();
        let [glyph] = words.as_slice() else {
            return Ok(item);
        };
        ensure!(
            (0.0..=1.0).contains(&glyph.score),
            "Invalid divider confidence"
        );
        item.confidence = Some(glyph.score);
        let raw = glyph.text.trim();
        if raw.len() != 1
            || !raw.as_bytes()[0].is_ascii_alphabetic()
            || glyph.turn != 0
            || glyph.score < 0.5
        {
            return Ok(item);
        }
        let letter = raw.as_bytes()[0].to_ascii_uppercase() as char;
        if Some(letter) != initial(page, before) {
            item.outcome = Outcome::Disagreement;
            return Ok(item);
        }
        self.line = self.line.checked_add(1).context("Too many index lines")?;
        let slot = page.words.len().try_into()?;
        let engine = reader.used().context("Missing divider reader")?;
        let name = serde_json::to_value(engine)?;
        page.index_letters
            .push(librarian_core::layout::DividerEvidence {
                slot,
                before,
                optical: char::from(raw.as_bytes()[0]),
                reader: name.as_str().context("Unknown divider reader")?.into(),
                reader_id: reader.identity.clone(),
            });
        item.added = Some(slot);
        item.outcome = Outcome::Added;
        page.words.push(Word {
            text: letter.to_string(),
            bbox,
            font,
            size: bbox.h,
            line: self.line,
            origin: Origin::Ocr,
            confidence: glyph.score,
            ..Word::default()
        });
        Ok(item)
    }
}
