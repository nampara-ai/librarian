//! Opt-in fresh readings of image pages whose source words are all invisible.
//! Embedded text is used to decide eligibility only. The reader gets a new
//! page, the composite rendered by PDFium and no prior words or proof slots.
use super::{Origin, PageInput, PdfDocument, Rect, Result, layout, overprint, pixel_page};
use anyhow::ensure;
use std::collections::HashSet;

fn eligible(p: &PageInput) -> bool {
    if !p.has_hidden_ocr_layer() || !p.words.iter().all(|w| w.hidden && w.origin != Origin::Ocr) {
        return false;
    }
    // A screen for a page image, including scans tiled into thin strips.
    // This sum is not proof of coverage. We always render the entire page.
    let sheet = Rect::new(0., 0., p.width, p.height);
    sheet.finite()
        && sheet.area().is_finite()
        && sheet.area() > 0.
        && p.images
            .iter()
            .filter(|r| r.finite() && r.w > 0. && r.h > 0.)
            .map(|r| r.intersection_area(&sheet))
            .sum::<f32>()
            >= 0.4 * sheet.area()
}

pub(super) fn replace(
    pdf: &PdfDocument<'_>,
    pages: &mut [PageInput],
    repeated: &mut Vec<overprint::Proof>,
    available: bool,
) -> Result<Vec<u32>> {
    let mut fresh = Vec::new();
    for (index, p) in pages.iter_mut().enumerate() {
        if !eligible(p) {
            continue;
        }
        let number = p.number;
        ensure!(
            available,
            "Scan layers requires a local OCR reader on page {number}"
        );
        ensure!(
            !p.unopened
                && p.source_notices().next().is_none()
                && p.clip_reading.is_none()
                && p.covered_text.is_empty()
                && p.words.iter().all(|w| w.excluded.is_none()),
            "Page {number} has unresolved source evidence. Inspect the original before scanning its layer."
        );
        let blank = pixel_page(pdf, index)?;
        ensure!(
            blank.number == number
                && blank.width == p.width
                && blank.height == p.height
                && blank.pdf_to_view == p.pdf_to_view
                && blank
                    .overlays
                    .as_ref()
                    .is_some_and(|s| s.complete && s.items.is_empty()),
            "Page {number} has uncertain geometry or overlays. Inspect it before scanning its layer."
        );
        *p = blank;
        fresh.push(number);
    }
    if !fresh.is_empty() {
        repeated.retain(|proof| fresh.binary_search(&proof.number).is_err());
    }
    Ok(fresh)
}

// Reject a reduced retry or a failed rendering instead of publishing
// a seemingly successful parse with a stale transcript or an empty sheet.
pub(crate) fn confirm(pages: &[PageInput], fresh: &[u32], read: &[u32]) -> Result<()> {
    use layout::RasterStatus;
    if fresh.is_empty() {
        return Ok(());
    }
    let seen: HashSet<_> = read.iter().copied().collect();
    for &number in fresh {
        let p = &pages[(number - 1) as usize];
        ensure!(
            seen.contains(&number)
                && p.words.iter().all(|w| w.origin == Origin::Ocr && !w.hidden)
                && matches!(p.raster_regions.as_slice(),[region] if
                matches!(region.status, RasterStatus::Recognized|RasterStatus::NoText)
                && (region.status==RasterStatus::NoText)==p.words.is_empty()),
            "Could not complete a fresh reading of page {number}. Inspect the original."
        );
    }
    Ok(())
}
