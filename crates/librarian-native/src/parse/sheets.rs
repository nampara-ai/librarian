use super::{RasterPass, ReadRaster, SaveCrop, decoding, ink, level, raster, rows};
use anyhow::Result;
use image::DynamicImage;
use librarian_core::layout::{self, PageInput, Rect};

pub(super) struct Sheet<'p> {
    pub faces: Option<[u32; 2]>,
    pub retry: bool,
    pub index: usize,
    pub page: &'p mut PageInput,
    pub image: Option<DynamicImage>,
    pub unreadable: Vec<usize>,
    pub regions: Vec<(Rect, bool)>,
    pub font: u32,
    pub pass: RasterPass,
}

#[derive(Default)]
pub(super) struct Reading {
    pub index: usize,
    pub read: Option<u32>,
    pub mapping_retained: Option<u32>,
    pub tilt: Option<f32>,
}

pub(super) fn read<R: ReadRaster + ?Sized>(
    sheet: Sheet<'_>,
    mut reader: Option<&mut R>,
    mut save_crop: Option<SaveCrop<'_>>,
) -> Result<Reading> {
    let Sheet {
        faces,
        retry,
        index,
        page,
        image,
        unreadable,
        regions,
        font,
        pass,
    } = sheet;
    let legacy = pass == RasterPass::Legacy;
    let mut done = Reading {
        index,
        ..Reading::default()
    };
    let mixed = if let (Some(faces), Some(image)) = (faces, image.as_ref()) {
        done.read = Some(page.number);
        super::mixed::recover(page, image, faces)?
    } else {
        false
    };
    if let (Some(image), Some(reader)) = (&image, reader.as_deref_mut())
        && !mixed
        && !unreadable.is_empty()
    {
        if (legacy
            && reader.multilingual()
            && super::mixed::dominant(page, image, &unreadable, font))
            || whole(page, image, &unreadable, reader, font, pass)?.is_some()
        {
            done.read = Some(page.number);
            super::contrast::observe(page, image);
            return Ok(done);
        }
        if matches!(pass, RasterPass::Studio { .. }) {
            // Studio only nominates a full mapping read in the absence of
            // placements. A rejected trial must leave the original untouched.
            done.mapping_retained = Some(page.number);
            return Ok(done);
        }
        done.read = Some(page.number);
    }
    if regions.is_empty() {
        if let Some(image) = &image {
            super::contrast::observe(page, image);
        }
        return Ok(done);
    }
    let first_region = page.raster_regions.len();
    if retry && let (Some(image), Some(engine)) = (&image, reader.as_deref_mut()) {
        done.read = Some(page.number);
        if let super::transcript::Decision::Read { tilt } =
            super::transcript::retry(page, regions[0].0, image, engine, font)?
        {
            if let Some(degrees) = tilt {
                level::anchor_strips(page, first_region, image, degrees);
            }
            done.tilt = tilt;
            return Ok(done);
        }
        ink::layer(page, image, font);
    }
    let needs_ocr = regions.iter().any(|(_, selected)| *selected);
    let (first, drawn) = (page.next_line(), page.rules.len());
    let boxes: Vec<Rect> = regions.iter().map(|(rect, _)| *rect).collect();
    let straight = image
        .as_ref()
        .filter(|_| legacy && needs_ocr && level::scanned(page, &boxes))
        .and_then(level::straighten);
    if let Some((_, degrees)) = &straight {
        done.tilt = Some(*degrees);
        level::follow(page, *degrees);
    }
    let viewed = straight.as_ref().map(|(level, _)| level).or(image.as_ref());
    for (rect, selected) in regions {
        let active = reader.as_deref_mut().filter(|_| selected);
        if legacy {
            let (across, down) = (page.width, page.height);
            raster::read_region(page, rect, viewed, active, font, true, |crop| {
                let source = image
                    .as_ref()
                    .filter(|_| straight.is_some())
                    .and_then(|image| raster::cut(image, rect, across, down));
                let shown = source.as_ref().unwrap_or(crop);
                save_crop.as_mut().map(|save| save(shown)).transpose()
            })?;
        } else {
            raster::read_for_studio(page, rect, image.as_ref(), active, font, |_| Ok(None))?;
        }
    }
    let Some(image) = viewed else {
        return Ok(done);
    };
    if !needs_ocr {
        super::contrast::observe(page, image);
        return Ok(done);
    }
    if legacy {
        if let Some(degrees) = done.tilt {
            level::anchor_strips(page, first_region, image, degrees);
        }
        ink::settle(&mut page.words, first);
        ink::style(page, image, font, done.tilt);
        rows::level(page, first, drawn);
        super::transcript::shared_marks(page, image);
        let left = page.residue.iter().flatten();
        let shown: Vec<Rect> = page.images.iter().chain(left).copied().collect();
        page.raster_regions.retain(|region| {
            region.status != layout::RasterStatus::NoText
                || shown
                    .iter()
                    .any(|r| r.intersection_area(&region.bbox) > 0.0)
        });
    }
    super::contrast::observe(page, image);
    done.read = Some(page.number);
    Ok(done)
}

pub(crate) fn whole<R: ReadRaster + ?Sized>(
    page: &mut PageInput,
    image: &DynamicImage,
    unreadable: &[usize],
    reader: &mut R,
    font: u32,
    pass: RasterPass,
) -> Result<Option<usize>> {
    // The reader can update existing invisible text, suppress conflicts and
    // add rules before we know whether it recovered enough new words.
    // Publish those changes together with the replacement, or none of them.
    let mut trial = page.clone();
    let studio = matches!(pass, RasterPass::Studio { .. });
    let (before, rules) = (page.words.len(), page.rules.len());
    let first = page.next_line();
    decoding::exclude(&mut trial, unreadable);
    raster::read_mapping(&mut trial, image, reader, font, studio)?;
    let replacements = trial.words[before..]
        .iter()
        .filter(|w| w.digit_source.is_some())
        .count();
    let displaced = unreadable.len() + replacements;
    trial.recovery_rejected_strips = trial
        .raster_regions
        .get_mut(page.raster_regions.len())
        .and_then(|r| r.rejected_strips.take());
    trial.raster_regions.truncate(page.raster_regions.len());
    if rules > 0 {
        trial.rules.truncate(rules);
    }
    if (trial.words.len() - before) * 3 >= displaced {
        if rules > 0 {
            super::headings::recover(&mut trial, image, reader, font)?;
        }
        ink::settle(&mut trial.words, first);
        ink::style(&mut trial, image, font, None);
        rows::level(&mut trial, first, rules);
        super::transcript::shared_marks(&mut trial, image);
        if studio
            && (layout::decoding::unsupported_boxes(&trial)
                .is_none_or(|(missing, weak)| (missing + weak) * 5 > displaced)
                || trial.words[before..]
                    .iter()
                    .any(|w| !w.valid_digit_source(&trial.words)))
        {
            return Ok(None);
        }
        *page = trial;
        return Ok(Some(displaced));
    }
    Ok(None)
}
