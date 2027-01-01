//! Tesseract can report most of a line's height for a much shorter word.
//! Test the actual vertical support of both readings in the original image.
//! Do not change the detector box, word score, or the general alignment rule.
use super::{OcrWord, aligns, anchors, parts, reliable, uncertain};
use image::{DynamicImage, GenericImageView, Pixel};

type Bounds = [f32; 4];

fn bounds(w: &OcrWord) -> Bounds {
    w.ink.unwrap_or(w.rect)
}

fn center_inside([x, y, w, h]: Bounds, [u, v, a, b]: Bounds) -> bool {
    (x..=x + w).contains(&(u + a * 0.5)) && (y..=y + h).contains(&(v + b * 0.5))
}

// A competing narrow mark must count even when its overlap is too small
// to pass the normal two-way alignment check.
fn claims(a: Bounds, b: Bounds) -> bool {
    let dx = (a[0] + a[2]).min(b[0] + b[2]) - a[0].max(b[0]);
    let dy = (a[1] + a[3]).min(b[1] + b[3]) - a[1].max(b[1]);
    dx > 0.
        && dy > 0.
        && (center_inside(a, b)
            || center_inside(b, a)
            || dx * dy >= 0.35 * (a[2] * a[3]).min(b[2] * b[3]))
}

fn only(list: &[OcrWord], w: &OcrWord) -> Option<usize> {
    let area = bounds(w);
    let mut found = list
        .iter()
        .enumerate()
        .filter(|(_, v)| claims(area, bounds(v)));
    let (i, _) = found.next()?;
    found.next().is_none().then_some(i)
}

fn measured(image: &DynamicImage, w: &OcrWord, remaining: &mut u32) -> Option<OcrWord> {
    let [x, y, width, height] = w.ink?;
    if ![x, y, width, height].into_iter().all(f32::is_finite)
        || x < 0.
        || y < 0.
        || width <= 0.
        || height <= 0.
    {
        return None;
    }
    let (left, top) = (x.round() as u32, y.round() as u32);
    let (right, bottom) = ((x + width).round() as u32, (y + height).round() as u32);
    if right > image.width() || bottom > image.height() || right <= left || bottom <= top {
        return None;
    }
    let area = (right - left).checked_mul(bottom - top)?;
    if !(24..=65536).contains(&area) {
        return None;
    }
    *remaining = remaining.checked_sub(area)?;
    let (mut first, mut end) = (bottom, top);
    let (mut dark, mut light) = (0, 0);
    for row in top..bottom {
        let mut strokes = 0u32;
        for col in left..right {
            let pixel = image.get_pixel(col, row);
            if pixel[3] < 240 {
                return None;
            }
            match pixel.to_luma()[0] {
                0..=127 => strokes += 1,
                208..=255 => light += 1,
                _ => {}
            }
        }
        dark += strokes;
        if strokes >= 2 {
            first = first.min(row);
            end = row + 1;
        }
    }
    if end <= first || dark < 12 || light * 20 < area * 7 {
        return None;
    }
    let mut cropped = w.clone();
    cropped.ink = Some([x, first as f32, width, (end - first) as f32]);
    Some(cropped)
}

// Restricted to weak Devanagari letters on pages independently identified
// as Bengali. A vote must survive both the untrimmed and ink-based checks.
pub(super) fn add(
    image: &DynamicImage,
    primary: &[OcrWord],
    first: &[OcrWord],
    second: &[OcrWord],
    changes: &mut Vec<(usize, String)>,
) {
    if !anchors(second, "ben") {
        return;
    }
    let mut comparisons = 2_000_000usize;
    let mut pixels = 1_500_000;
    let cost = primary
        .len()
        .saturating_add(first.len())
        .saturating_add(second.len())
        .saturating_mul(2);
    for (index, old) in primary.iter().enumerate() {
        if !uncertain(old)
            || old.score >= 0.65
            || !parts(old)
                .0
                .chars()
                .all(|c| (0x900..=0x97f).contains(&(c as u32)))
        {
            continue;
        }
        let Some(left) = comparisons.checked_sub(cost) else {
            break;
        };
        comparisons = left;
        let (Some(i), Some(j)) = (only(first, old), only(second, old)) else {
            continue;
        };
        let (a, b) = (&first[i], &second[j]);
        // A tight box in one pass and a line-height box in the other
        // may have different heights. Exclude *any* competing claimant
        // before requiring all three measured extents to align below.
        if a.text != b.text
            || parts(old).1 != parts(a).1
            || !reliable(a, "ben")
            || !reliable(b, "ben")
            || (aligns(old, a) && aligns(old, b))
            || only(first, b) != Some(i)
            || only(second, a) != Some(j)
            || only(primary, a) != Some(index)
            || only(primary, b) != Some(index)
        {
            continue;
        }
        if let Some(x) = measured(image, a, &mut pixels)
            && let Some(y) = measured(image, b, &mut pixels)
            && aligns(old, &x)
            && aligns(old, &y)
            && aligns(&x, &y)
        {
            changes.push((index, a.text.clone()));
        }
    }
}
