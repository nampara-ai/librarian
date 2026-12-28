//! A shape can be a digit without belonging to the amount. Inspect the
//! original pixels before trusting either reread or using a training label.
use super::Warning;
use image::GrayImage;

#[derive(Clone, Copy)]
struct Part {
    l: u32,
    t: u32,
    r: u32,
    b: u32,
    area: u32,
    dark: u32,
}

impl Part {
    fn height(self) -> u32 {
        self.b - self.t
    }
    fn width(self) -> u32 {
        self.r - self.l
    }
}

// Eight-connected ink inside a small, bounded window. The two thresholds
// serve different purposes. Never give the extra margin to the transcriber.
fn parts(gray: &GrayImage, [l, t, r, b]: [u32; 4], threshold: u8) -> Vec<Part> {
    let w = (r - l) as usize;
    let h = (b - t) as usize;
    if w == 0 || h == 0 {
        return Vec::new();
    }
    let mut ink = Vec::with_capacity(w * h);
    for y in t..b {
        let start = (y * gray.width() + l) as usize;
        ink.extend(
            gray.as_raw()[start..start + w]
                .iter()
                .map(|v| *v < threshold),
        );
    }
    let mut stack = vec![];
    let mut out = vec![];
    for i in 0..ink.len() {
        if !ink[i] {
            continue;
        }
        ink[i] = false;
        stack.push(i);
        let mut p = Part {
            l: r,
            t: b,
            r: l,
            b: t,
            area: 0,
            dark: 0,
        };
        while let Some(j) = stack.pop() {
            let (x, y) = (j % w, j / w);
            p.l = p.l.min(l + x as u32);
            p.r = p.r.max(l + x as u32 + 1);
            p.t = p.t.min(t + y as u32);
            p.b = p.b.max(t + y as u32 + 1);
            p.area += 1;
            p.dark +=
                u32::from(threshold == 155 || gray.get_pixel(l + x as u32, t + y as u32)[0] < 155);
            for v in y.saturating_sub(1)..=(y + 1).min(h - 1) {
                for u in x.saturating_sub(1)..=(x + 1).min(w - 1) {
                    let k = v * w + u;
                    if std::mem::take(&mut ink[k]) {
                        stack.push(k);
                    }
                }
            }
        }
        if p.area >= 2 {
            out.push(p);
        }
    }
    out
}

// Compare neighboring bottoms in source coordinates. A smaller digit
// sitting on the same baseline is ordinary. Allow drift with horizontal
// separation. Require substantial ink so punctuation cannot set the line.
fn raised(a: Part, b: Part) -> bool {
    let h = b.height();
    let gap = a.l.saturating_sub(b.r).max(b.l.saturating_sub(a.r));
    h >= 8
        && a.height() * 3 >= h
        && a.height() * 10 <= h * 11
        && a.t <= b.t + h / 8
        && gap <= h
        && (a.l >= b.r || b.l >= a.r)
        && b.b.saturating_sub(a.b) * 5 > h + gap / 2
}

fn mark(p: Part, t: u32, b: u32) -> bool {
    let h = b - t;
    let dot = p.b.abs_diff(b) * 4 <= h && p.height() * 3 <= h && p.width() * 3 <= h;
    let bar = p.width() * 4 >= h
        && p.width() <= h
        && p.width() >= p.height() * 2
        && (p.t + p.b).abs_diff(t + b) * 2 <= h;
    dot || bar
}

pub(super) fn inspect(
    gray: &GrayImage,
    cell: [u32; 4],
    ink: [u32; 4],
    digits: bool,
) -> Option<Warning> {
    let [x, y, u, v] = cell;
    let [l, t, r, b] = ink;
    let h = b - t;
    // Grid bands can include up to a third of the line height in
    // padding on each side of a 128-pixel span.
    if !(6..=256).contains(&h) || r - l > 12 * h {
        return None;
    }
    let mut glyphs = parts(gray, ink, 155);
    // A dark mark can be covered by both OCR boxes and still disappear
    // in an all-digit string. Require a separate run of occupied columns.
    // This avoids treating a broken stem as a decimal under the stem.
    let unaccounted = digits
        && glyphs.iter().any(|&p| {
            if !mark(p, t, b) {
                return false;
            }
            let left = p.l.saturating_sub(1).max(l);
            let right = (p.r + 1).min(r);
            (t..b).all(|y| {
                (left..right).all(|x| {
                    (p.l <= x && x < p.r && p.t <= y && y < p.b) || gray.get_pixel(x, y)[0] >= 155
                })
            })
        });
    glyphs.retain(|p| {
        p.height() >= 4
            && p.height() * 4 >= h
            && p.width() <= p.height() * 2
            && p.area >= p.height()
    });
    glyphs.sort_unstable_by_key(|p| p.l);
    if glyphs
        .windows(2)
        .any(|p| raised(p[0], p[1]) || raised(p[1], p[0]))
    {
        return Some(Warning::RaisedDigit);
    }
    // Inspect the owned margins and gaps within a number. Restrict
    // warnings to components absent from the dark mask. A faint edge of
    // a numeral belongs to its dark stroke, not to a separate mark.
    let margin = h + 2;
    let top = t.saturating_sub(h / 6).max(y);
    let bottom = (b + h / 6).min(v);
    let window = [
        l.saturating_sub(margin).max(x),
        top,
        (r + margin).min(u),
        bottom,
    ];
    for p in parts(gray, window, 211) {
        // The dark pass discards single pixels. One darker core pixel
        // must not hide the surrounding light dot from both passes.
        if p.dark >= 2 {
            continue;
        }
        let gap = l.saturating_sub(p.r).max(p.l.saturating_sub(r));
        if gap * 2 > h {
            continue;
        }
        if mark(p, t, b) {
            return Some(Warning::FaintMark);
        }
    }
    unaccounted.then_some(Warning::UnaccountedMark)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Luma;

    fn paint(g: &mut GrayImage, [x, y, r, b]: [u32; 4], shade: u8) {
        for j in y..b {
            for i in x..r {
                g.put_pixel(i, j, Luma([shade]));
            }
        }
    }

    #[test]
    fn position_distinguishes_a_raised_marker_from_small_aligned_type() {
        let mut gray = GrayImage::from_pixel(80, 40, Luma([255]));
        let cell = [10, 0, 75, 40];
        paint(&mut gray, [35, 11, 46, 33], 0);
        paint(&mut gray, [49, 10, 60, 32], 0); // slight slope
        let mut raised = gray.clone();
        paint(&mut raised, [23, 4, 31, 21], 0);
        paint(&mut gray, [23, 17, 31, 34], 0);
        assert_eq!(inspect(&gray, cell, [23, 10, 60, 34], true), None);
        assert_eq!(
            inspect(&raised, cell, [23, 4, 60, 33], true),
            Some(Warning::RaisedDigit)
        );
    }

    #[test]
    fn faint_internal_decimal_cannot_be_treated_as_a_digit_gap() {
        let mut image = GrayImage::from_pixel(60, 40, Luma([255]));
        for x in [11, 31] {
            paint(&mut image, [x, 8, x + 13, 30], 0);
        }
        let cell = [4, 2, 55, 38];
        let ink = [11, 8, 44, 30];
        paint(&mut image, [24, 8, 26, 30], 180);
        assert_eq!(inspect(&image, cell, ink, true), None);
        paint(&mut image, [27, 27, 30, 30], 185);
        assert_eq!(inspect(&image, cell, ink, true), Some(Warning::FaintMark));
        image.put_pixel(28, 28, Luma([154]));
        assert_eq!(inspect(&image, cell, ink, true), Some(Warning::FaintMark));
    }

    #[test]
    fn digit_only_agreement_cannot_consume_detached_dark_punctuation() {
        let mut gray = GrayImage::from_pixel(70, 40, Luma([255]));
        let cell = [2, 2, 62, 38];
        let ink = [10, 10, 42, 30];
        paint(&mut gray, [30, 10, 42, 30], 0);
        for rect in [[10, 27, 14, 30], [10, 18, 19, 20]] {
            let mut page = gray.clone();
            paint(&mut page, rect, 0);
            assert_eq!(
                inspect(&page, cell, ink, true),
                Some(Warning::UnaccountedMark)
            );
            assert_eq!(inspect(&page, cell, ink, false), None);
            paint(&mut page, [4, 10, 8, 30], 0);
            assert_eq!(
                inspect(&page, cell, [4, 10, 42, 30], true),
                Some(Warning::UnaccountedMark)
            );
        }
        // A fragment below a stem has no independent column. A taller
        // broken stem can still trigger the separate baseline check.
        paint(&mut gray, [10, 14, 14, 24], 0);
        paint(&mut gray, [10, 27, 14, 30], 0);
        assert_eq!(inspect(&gray, cell, ink, true), None);
        paint(&mut gray, [10, 10, 14, 14], 0);
        assert_eq!(inspect(&gray, cell, ink, true), Some(Warning::RaisedDigit));
    }

    #[test]
    fn lost_light_mark_must_be_inside_the_cell_and_have_a_plausible_position() {
        let mut gray = GrayImage::from_pixel(55, 40, Luma([255]));
        let ink = [20, 8, 32, 30];
        let cell = [9, 3, 54, 37];
        paint(&mut gray, ink, 0);
        paint(&mut gray, [4, 27, 7, 30], 155); // beyond divider
        paint(&mut gray, [12, 4, 14, 36], 157); // faint rule
        gray.put_pixel(17, 29, Luma([160])); // isolated speck
        assert_eq!(inspect(&gray, cell, ink, true), None);
        for mark in [[15, 28, 18, 30], [10, 18, 17, 20], [35, 17, 43, 20]] {
            let mut test = GrayImage::from_pixel(55, 40, Luma([255]));
            paint(&mut test, ink, 0);
            paint(&mut test, mark, 155);
            assert_eq!(inspect(&test, cell, ink, true), Some(Warning::FaintMark));
        }
    }
}
