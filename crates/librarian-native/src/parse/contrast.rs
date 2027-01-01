//! Inspect pixels already in hand for OCR. Contrasting pigment across dark
//! type is a reason to look at the paper. It cannot establish a deletion,
//! the order of the strokes, authorship or any replacement text.
use image::{ColorType, DynamicImage};
use librarian_core::layout::{Exclusion, Origin, PageInput};

pub(crate) fn observe(page: &mut PageInput, image: &DynamicImage) {
    let channels = match image.color() {
        ColorType::Rgb8 => 3,
        ColorType::Rgba8 => 4,
        _ => return,
    };
    let (width, height) = (image.width(), image.height());
    if width == 0 || height == 0 || page.width <= 0.0 || page.height <= 0.0 {
        return;
    }
    let (sx, sy) = (width as f32 / page.width, height as f32 / page.height);
    let mut budget = u64::from(width) * u64::from(height);
    for word in &mut page.words {
        if !matches!(word.excluded, None | Some(Exclusion::OcrConflict(_)))
            || word.rotated
            || word.quarter_turns != 0
            || word.contrasting_ink.is_some()
            || !(matches!(word.origin, Origin::Ocr | Origin::OcrLayer) || word.hidden)
        {
            continue;
        }
        let b = word.scan_bounds();
        let x = (b.x * sx) as u32;
        let y = (b.y * sy) as u32;
        let right = ((b.right() * sx).ceil() as u32).min(width);
        let bottom = ((b.bottom() * sy).ceil() as u32).min(height);
        let (w, h) = (right.saturating_sub(x), bottom.saturating_sub(y));
        if !(10..=160).contains(&h) || w < 2 * h || w > 1600 {
            continue;
        }
        // Pathological overlapping OCR boxes must not multiply page work.
        let Some(left) = budget.checked_sub(u64::from(w) * u64::from(h)) else {
            break;
        };
        budget = left;
        let start = (y as usize * width as usize + x as usize) * channels;
        word.contrasting_ink = Some(mixed(
            &image.as_bytes()[start..],
            width as usize * channels,
            channels,
            w,
            h,
        ));
    }
}

// A colored sample must actually occur between two dark samples
// in the same column. Two rules bracketing a word do not count.
fn mixed(data: &[u8], stride: usize, channels: usize, w: u32, h: u32) -> bool {
    #[derive(Clone, Copy)]
    struct Column {
        first: u8,
        last: u8,
        dark: bool,
        central: bool,
        after_dark: bool,
        between: bool,
    }
    let mut columns = [Column {
        first: h as u8,
        last: 0,
        dark: false,
        central: false,
        after_dark: false,
        between: false,
    }; 1600];
    let columns = &mut columns[..w as usize];
    let (mut paper, mut black, mut color) = (0, 0, 0);
    for y in 0..h {
        let start = y as usize * stride;
        let row = &data[start..start + columns.len() * channels];
        let central = (h..=3 * h).contains(&(4 * y));
        for (c, p) in columns.iter_mut().zip(row.chunks_exact(channels)) {
            if channels == 4 && p[3] < 235 {
                continue;
            }
            let hi = p[0].max(p[1]).max(p[2]);
            let lo = p[0].min(p[1]).min(p[2]);
            if lo >= 210 && hi - lo <= 28 {
                paper += 1;
            } else if hi < 142 && hi - lo <= 32 {
                c.between |= c.after_dark;
                c.dark = true;
                black += 1;
            } else if hi - lo >= 48 && lo <= 160 && hi >= 78 {
                c.first = c.first.min(y as u8);
                c.last = y as u8;
                c.central |= central;
                c.after_dark |= central && c.dark;
                color += 1;
            }
        }
    }
    let (mut overlap, mut between, mut center) = (0, 0, 0);
    let (mut top, mut bottom) = (h, 0);
    for c in columns.iter().filter(|c| c.dark && c.first < h as u8) {
        top = top.min(u32::from(c.first));
        bottom = bottom.max(u32::from(c.last));
        overlap += 1;
        between += u32::from(c.between);
        center += u32::from(c.central);
    }
    let area = w * h;
    paper * 3 >= area
        && black * 12 >= area
        && color * 100 >= area
        && color <= black
        && overlap >= h
        && between * 3 >= h
        && center * 2 >= h
        && (bottom + 1).saturating_sub(top) * 2 >= h
}
