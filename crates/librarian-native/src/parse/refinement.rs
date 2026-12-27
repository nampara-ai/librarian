//! Local layout and table inference on the displayed pages of a Studio project.
use super::{measured_tables, page_geometry, reconstruct, structure_image};
use crate::{inference, structure::Structure, studio};
use anyhow::{Context, Result, ensure};
use librarian_core::layout::{DocumentInput, PageInput, Rect};
use pdfium_render::prelude::PdfDocument;
use std::path::Path;

fn load(root: &Path) -> Result<Structure> {
    let engines = studio::structure_assets(root)?;
    Structure::load(&engines, inference::share().min(2))
        .context("Cannot load Studio structure models")
}

fn valid_box(b: Rect) -> bool {
    b.finite() && b.w >= 0. && b.h >= 0. && b.right().is_finite() && b.bottom().is_finite()
}

pub(crate) fn structure_skip(page: &PageInput) -> Option<&'static str> {
    if page.unopened {
        return Some("unopened");
    }
    let layer = page.has_hidden_ocr_layer();
    let (mut readable, mut sideways) = (0usize, 0usize);
    for word in page.words.iter().filter(|w| page.readable(w, layer)) {
        readable += 1;
        sideways += usize::from(word.quarter_turns != 0);
    }
    if readable == 0 {
        Some("no_readable_words")
    } else if sideways > readable / 2 {
        Some("sideways")
    } else {
        None
    }
}

fn check_page(page: &PageInput) -> Result<()> {
    let n = page.number;
    ensure!(
        structure_skip(page).is_none(),
        "Unsupported structure page {n}"
    );
    ensure!(
        page.width.is_finite() && page.height.is_finite() && page.width > 0. && page.height > 0.,
        "Invalid Studio page geometry on page {n}"
    );
    let layer = page.has_hidden_ocr_layer();
    for word in page.words.iter().filter(|w| page.readable(w, layer)) {
        ensure!(valid_box(word.bbox), "Invalid word geometry on page {n}");
    }
    Ok(())
}

fn check_regions(page: &PageInput) -> Result<()> {
    let n = page.number;
    let sheet = Rect::new(0., 0., page.width, page.height);
    let regions = page
        .regions
        .as_ref()
        .with_context(|| format!("Missing structure result on page {n}"))?;
    for region in regions {
        ensure!(
            region.score.is_finite()
                && valid_box(region.bbox)
                && region.bbox.intersection_area(&sheet) > 0.,
            "Invalid structure region on page {n}"
        );
        if let Some(table) = &region.table {
            // Stitched tables can have zero-width empty cells. Word ownership
            // is assigned by reconstruction from the original slots.
            ensure!(
                table
                    .cells
                    .iter()
                    .all(|c| valid_box(c.bbox) && c.words.is_empty()),
                "Invalid structure table on page {n}"
            );
        }
    }
    Ok(())
}

/// Pass the library root and strictly increasing one-based pages after protection
/// checks. A page without readable words is an error. Regions stay in display
/// space, so a majority of readable words at nonzero quarter turns also fails.
/// Progress announces each page before rendering. Only a successful return
/// replaces regions, including an empty list when inference found nothing.
pub(crate) fn structure_for_studio(
    root: &Path,
    pdf: &PdfDocument<'_>,
    input: &mut DocumentInput,
    selected: &[u32],
    progress: &mut impl FnMut(u32) -> Result<()>,
) -> Result<Vec<u32>> {
    if selected.is_empty() {
        return Ok(Vec::new());
    }
    ensure!(
        pdf.pages().len() as usize == input.pages.len(),
        "The PDF page count changed before structure refinement"
    );
    let _busy = inference::busy();
    let mut model = None;
    let mut trial = DocumentInput {
        format: input.format.clone(),
        fonts: input.fonts.clone(),
        ..Default::default()
    };
    let mut pending = Vec::with_capacity(selected.len());
    let mut previous = 0;
    for &n in selected {
        ensure!(n > previous, "Invalid structure page sequence at page {n}");
        previous = n;
        let index = n as usize - 1;
        let page = input
            .pages
            .get(index)
            .filter(|p| p.number == n)
            .with_context(|| format!("Missing Studio page {n}"))?;
        check_page(page)?;
        progress(n)?;
        let source = pdf
            .pages()
            .get(index as i32)
            .with_context(|| format!("Cannot open page {n} for structure refinement"))?;
        let (width, height, display) = page_geometry(&source);
        ensure!(
            width > 0.
                && height > 0.
                && (width - page.width).abs() < 0.01
                && (height - page.height).abs() < 0.01
                && page.pdf_to_view.is_none_or(|m| m == display.matrix()),
            "PDF display geometry changed on page {n}"
        );
        let reader = match &mut model {
            Some(reader) => reader,
            None => model.insert(load(root)?),
        };
        let image = structure_image(&source, page.width)
            .with_context(|| format!("Cannot render page {n} for structure refinement"))?;
        ensure!(
            image.width() > 0 && image.height() > 0,
            "Empty render on page {n}"
        );

        // Measure this page independently. Even Some([]) changes the layout path.
        trial.pages.clear();
        trial.pages.push(page.clone());
        trial.pages[0].regions = None;
        let measured = measured_tables(
            &reconstruct(&trial).with_context(|| format!("Cannot measure tables on page {n}"))?,
            n,
        );
        reader
            .read(&image, &mut trial.pages[0], &measured)
            .with_context(|| format!("Structure inference failed on page {n}"))?;
        check_regions(&trial.pages[0])?;
        reconstruct(&trial).with_context(|| format!("Cannot reconstruct structure on page {n}"))?;
        pending.push((n, trial.pages[0].regions.take()));
    }
    let mut processed = Vec::with_capacity(pending.len());
    for (n, regions) in pending {
        input.pages[n as usize - 1].regions = regions;
        processed.push(n);
    }
    Ok(processed)
}
