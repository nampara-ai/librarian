//! Full-sheet scans. Only owned pixels and disjoint OCR state leave the PDF owner.
use super::{DocumentInput, PageInput, PdfDocument, ReadRaster, ocr_font, raster, render_page};
use anyhow::{Context, Result, ensure};
use image::DynamicImage;
use librarian_core::layout::RasterStatus;
use std::thread;

pub(super) fn read<R: ReadRaster>(
    usage: &super::usage::Usage,
    pdf: &PdfDocument<'_>,
    input: &mut DocumentInput,
    reader: &mut R,
    progress: &mut impl FnMut(usize, usize) -> Result<()>,
) -> Result<Vec<u32>> {
    let pages = input.pages.len();
    let mut companion = if pages >= 2 {
        reader
            .companion()
            .context("Cannot prepare the second scan reader")?
    } else {
        None
    };
    let font = ocr_font(&mut input.fonts);
    let mut numbers = Vec::with_capacity(pages);
    let mut remaining = input.pages.iter_mut().enumerate();
    while let Some((index, first)) = remaining.next() {
        if index > 0 {
            progress(index, pages)?;
        }
        let pixels = render(pdf, index, first)?;
        // Never advance the iterator a second time on the serial path.
        let partner = if companion.is_some() {
            remaining.next()
        } else {
            None
        };
        let Some((secondary, (next, second))) = companion.as_mut().zip(partner) else {
            numbers.push(usage.on_page(first.number, || recognize(first, pixels, reader, font))?);
            continue;
        };

        let number = first.number;
        let (first_number, second_result) = thread::scope(|scope| -> Result<_> {
            let worker = thread::Builder::new()
                .spawn_scoped(scope, move || {
                    usage.on_page(first.number, || recognize(first, pixels, secondary, font))
                })
                .with_context(|| format!("Cannot start scan worker for page {number}"))?;
            // Defer the owner's error until the worker has joined and page order is known.
            let second_result = render(pdf, next, second).and_then(|image| {
                usage.on_page(second.number, || recognize(second, image, reader, font))
            });
            let first_number = worker
                .join()
                .map_err(|_| anyhow::anyhow!("Scan worker panicked on page {number}"))??;
            Ok((first_number, second_result))
        })?;
        numbers.push(first_number);
        progress(next, pages)?;
        numbers.push(second_result?);
    }
    Ok(numbers)
}

/// Use the same geometry, overlay survey and recognition checks as a full
/// optical import. No hidden words or native text runs from the old page.
pub(crate) fn read_page_from_ink(
    pdf: &PdfDocument<'_>,
    index: usize,
    reader: &mut impl ReadRaster,
    font: u32,
) -> Result<PageInput> {
    let mut page = super::pixel_page(pdf, index)?;
    let pixels = render(pdf, index, &page)?;
    recognize(&mut page, pixels, reader, font)?;
    Ok(page)
}

fn render(pdf: &PdfDocument<'_>, index: usize, page: &PageInput) -> Result<DynamicImage> {
    let source = pdf
        .pages()
        .get(index as i32)
        .with_context(|| format!("Cannot open scan page {}", page.number))?;
    render_page(&source, page.width)
        .with_context(|| format!("Cannot render scan page {}", page.number))
}

pub(crate) fn recognize(
    page: &mut PageInput,
    pixels: DynamicImage,
    reader: &mut impl ReadRaster,
    font: u32,
) -> Result<u32> {
    // Use the original sheet even below the raster placement size cutoff.
    for sheet in page.images.clone() {
        raster::read_sheet(page, sheet, &pixels, reader, font)
            .with_context(|| format!("Cannot scan page {}", page.number))?;
    }
    ensure!(
        page.raster_regions.first().is_some_and(|region| matches!(
            region.status,
            RasterStatus::Recognized | RasterStatus::NoText
        )),
        "Scan did not read page {}",
        page.number
    );
    super::contrast::observe(page, &pixels);
    Ok(page.number)
}
