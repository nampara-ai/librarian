use pdfium_render::prelude::*;

/// The JPX decoder chooses how many resolution levels to skip from
/// the destination *bitmap*, even for an unscaled view into a page.
#[derive(Default)]
pub(super) struct Sampling {
    jpx: Vec<(u32, u32)>,
}

impl Sampling {
    pub(super) fn read(page: &PdfPage<'_>) -> Option<Self> {
        let mut result = Self::default();
        let mut budget = 100_000;
        result.scan(page.objects(), 0, &mut budget)?;
        result.jpx.sort_unstable();
        result.jpx.dedup();
        Some(result)
    }

    fn scan<'a>(
        &mut self,
        objects: &impl PdfPageObjectsCommon<'a>,
        depth: u32,
        budget: &mut usize,
    ) -> Option<()> {
        let count = objects.len();
        *budget = budget.checked_sub(count)?;
        for index in 0..count {
            let object = objects.get(index).ok()?;
            match object {
                PdfPageObject::XObjectForm(form) => {
                    if depth >= 8 {
                        return None;
                    }
                    self.scan(&form, depth + 1, budget)?;
                }
                PdfPageObject::Image(image) => {
                    let filters = image.filters();
                    if filters.len() > 16 {
                        return None;
                    }
                    for i in 0..filters.len() {
                        if filters.get(i).ok()?.name() == "JPXDecode" {
                            // Metadata calls can start a decode. Bound those too.
                            if self.jpx.len() >= 64 {
                                return None;
                            }
                            let (w, h) = (image.width().ok()?, image.height().ok()?);
                            if w <= 0 || h <= 0 {
                                return None;
                            }
                            self.jpx.push((w as u32, h as u32));
                            break;
                        }
                    }
                }
                _ => {}
            }
        }
        Some(())
    }

    /// Match the full frame's decoder level on at least one axis of
    /// each image. Enlarge whichever combination costs the fewest pixels.
    pub(super) fn extent(&self, fw: u32, fh: u32, bw: u32, bh: u32) -> (u32, u32) {
        let mut limits = Vec::new();
        for &(w, h) in &self.jpx {
            // PDFium CPDF_DIB::StartLoadDIBBase takes floor(log2(min(...))).
            // w,h are positive i32, so even the next shift is at most 31.
            let level = (w / fw).min(h / fh).max(1).ilog2();
            let x = (w >> (level + 1)) + 1;
            let y = (h >> (level + 1)) + 1;
            if x > bw && y > bh {
                limits.push((x, y));
            }
        }
        if limits.is_empty() {
            return (bw, bh);
        }
        limits.sort_unstable();
        let mut best = (fw, fh);
        let mut height = bh;
        for (width, min_height) in limits.into_iter().rev() {
            if width <= fw && width * height < best.0 * best.1 {
                best = (width, height);
            }
            // Narrower choices must satisfy this constraint by height.
            if min_height > fh {
                return best;
            }
            height = height.max(min_height);
        }
        if bw * height < best.0 * best.1 {
            best = (bw, height);
        }
        best
    }
}
