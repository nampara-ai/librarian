//! Trim only the Reading derivative. Empty margins can have a slow color
//! gradient. Test every pixel for strokes and keep the original label bounds.
use super::{Content, rgb};
use image::{DynamicImage, GenericImageView};

type Color = [u8; 3];

fn delta(a: Color, b: Color) -> u8 {
    a[0].abs_diff(b[0])
        .max(a[1].abs_diff(b[1]))
        .max(a[2].abs_diff(b[2]))
}

fn light(p: Color) -> u8 {
    p[0].min(p[1]).min(p[2])
}

// A dark page boundary by itself could be printed. Require a wandering
// edge for the full height, followed by a continuous neutral shadow and
// a vertical strip of quiet paper. Stop at the first such strip.
fn crease(image: &DynamicImage, right: bool) -> Option<u32> {
    let (w, h) = image.dimensions();
    if w < 320 || h < 96 {
        return None;
    }
    let at = |x, y| rgb(image, if right { w - 1 - x } else { x }, y);
    let (mut lo, mut hi) = (w, 0);
    let mut prev = None;
    for y in 0..h {
        let dark = (0..w / 64).find(|x| light(at(*x, y)) < 88)?;
        let end = (dark..w / 24).find(|x| light(at(*x, y)) >= 153)?;
        if end - dark < 3 || prev.is_some_and(|p: u32| p.abs_diff(end) > 3) {
            return None;
        }
        for i in 0..end {
            let c = at(i, y);
            let d = light(c);
            if d >= 210 || c.iter().any(|u| u.abs_diff(d) > 24) {
                return None;
            }
        }
        lo = lo.min(end);
        hi = hi.max(end);
        prev = Some(end);
    }
    if hi - lo < 2 {
        return None;
    }
    let mut quiet = 0;
    for x in hi..hi + 20 {
        let (mut low, mut high) = (255, 0);
        for y in 0..h {
            let c = at(x, y);
            let d = light(c);
            if !(150..=219).contains(&d) || c.iter().any(|u| u.abs_diff(d) > 20) {
                return None;
            }
            low = low.min(d);
            high = high.max(d);
        }
        quiet = if high - low <= 9 { quiet + 1 } else { 0 };
        if quiet == 6 {
            return Some(x - 5);
        }
    }
    None
}

fn change(a: Color, b: Color) -> bool {
    let contrast = delta(a, b);
    if contrast < 5 {
        return false;
    }
    // Warm and cool patches of paper on a color scan can differ in
    // blue alone. Preserve changes in brightness, chromatic ink and
    // all strokes outside the narrow range of light neutral stock.
    let stock =
        |[r, g, b]: Color| r.min(g).min(b) >= 210 && r.abs_diff(g) <= 3 && b.abs_diff(g) <= 12;
    let value = |[r, g, b]: Color| 3 * u16::from(r) + 6 * u16::from(g) + u16::from(b);
    contrast >= 9 || !stock(a) || !stock(b) || value(a).abs_diff(value(b)) >= 36
}
#[derive(Clone, Copy)]
struct Span {
    start: u32,
    end: u32,
}

impl Span {
    fn mark(&mut self, x: u32) {
        self.start = self.start.min(x);
        self.end = self.end.max(x + 1);
    }
    fn empty(self) -> bool {
        self.start >= self.end
    }
}

// A word in the following caption can start a few pixels above its
// measured box. Require actual strokes crossing the source boundary
// at two different words, with clear paper separating them from the art.
fn fringe(image: &DynamicImage, rows: &mut [Span], content: &Content, pad: u32, edges: [u32; 2]) {
    let Some(next) = &content.below else {
        return;
    };
    let (w, h) = image.dimensions();
    if next.width() != w || next.height() < 12 || !content.needs_context() {
        return;
    }
    let height = (content.first_line[0][3] - content.first_line[0][1]) * h as f32;
    if !height.is_finite() || height < 12. {
        return;
    }
    let allowance = ((0.25 * height).ceil() as usize).min(6);
    let start = rows.len() - allowance;
    let Some(prior) = start.checked_sub(2 * pad as usize) else {
        return;
    };
    if rows.last().is_none_or(|v| v.empty()) || rows[prior..start].iter().any(|r| !r.empty()) {
        return;
    }
    let mut first = None;
    let mut multiple = false;
    let mut ends = 0;
    let mut last = None;
    for x in edges[0]..w - edges[1] {
        let near = x.saturating_sub(2)..(x + 3).min(w);
        let darkest = |row: u32| {
            near.clone()
                .map(|u| light(rgb(next, u, row)))
                .min()
                .unwrap_or(255)
        };
        let mut tip = false;
        for y in start as u32..h {
            if light(rgb(image, x, y)) < 160 {
                tip = true;
            }
            if tip && !near.clone().any(|u| light(rgb(image, u, y)) < 184) {
                return;
            }
        }
        if !tip {
            // A faint independent mark must not disappear with the tips.
            let min_y = start as u32;
            if (min_y..h).any(|y| {
                let c = rgb(image, x, y);
                x >= 2 && change(c, rgb(image, x - 2, y))
                    || y >= 2 && change(c, rgb(image, x, y - 2))
            }) && !(x.saturating_sub(5)..(x + 6).min(w))
                .any(|u| light(rgb(image, u, h - 1)) < 180)
            {
                return;
            }
            continue;
        }
        // Isolated ticks, rules, dots, or any horizontal uncertainty
        // cannot be removed on the strength of the caption link alone.
        if (0..4).any(|y| darkest(y) >= 180) || !(4..12).any(|y| darkest(y) < 155) {
            return;
        }
        let Some(word) = content.first_line.iter().position(|&[l, t, r, _]| {
            (t - 1.) * h as f32 <= 10.
                && (x as f32) >= l * w as f32 - 3.
                && (x as f32) <= r * w as f32 + 3.
        }) else {
            return;
        };
        multiple |= word != *first.get_or_insert(word);
        if last.is_none_or(|p| x > p + 3) {
            ends += 1;
        }
        last = Some(x);
    }
    if !multiple || ends < 3 {
        return;
    }
    for row in rows[start..].iter().copied().filter(|r| !r.empty()) {
        let near_bounds = |x: u32| {
            content.first_line.iter().any(|r| {
                x as f32 >= r[0] * w as f32 - pad as f32 * 2.
                    && x as f32 <= r[2] * w as f32 + pad as f32 * 2.
            })
        };
        if !near_bounds(row.start) || !near_bounds(row.end) {
            return;
        }
    }
    rows[start..].fill(Span { start: w, end: 0 });
}

pub(super) fn extent(
    image: &DynamicImage,
    paper: Color,
    content: &Content,
    pad: u32,
) -> Option<[u32; 4]> {
    let (w, h) = image.dimensions();
    let edges = std::array::from_fn::<_, 2, _>(|index| {
        if content.physical_edges[index] {
            crease(image, index == 1).unwrap_or(0)
        } else {
            0
        }
    });
    let mut rows = vec![Span { start: w, end: 0 }; h as usize];
    let mut columns = vec![paper; 2 * w as usize];
    let mut marks = 0;
    for (y, row) in rows.iter_mut().enumerate() {
        let start = edges[0];
        let end = w - edges[1];
        let mut left = [paper; 2];
        for x in start..end {
            let i = x as usize;
            let above = &mut columns[y % 2 * w as usize + i];
            let p = rgb(image, x, y as u32);
            let across = x >= start + 2 && change(p, left[i % 2]);
            let down = y >= 2 && change(p, *above);
            left[i % 2] = p;
            *above = p;
            let fading = (edges[0] > 0 && x < w / 12 || edges[1] > 0 && x >= w - w / 12)
                && light(p) >= 160
                && p.iter().all(|v| v.abs_diff(light(p)) <= 20);
            if across || down || !fading && delta(p, paper) >= 22 {
                marks += 1;
                row.mark(x);
                if across {
                    row.mark(x - 2);
                }
            }
        }
    }
    if marks < 16 {
        return None;
    }
    fringe(image, &mut rows, content, pad, edges);
    let (mut l, mut t, mut r, mut b) = (w, h, 0u32, 0u32);
    for (y, row) in rows.iter().enumerate().filter(|(_, span)| !span.empty()) {
        l = l.min(row.start);
        r = r.max(row.end);
        t = t.min((y as u32).saturating_sub(2));
        b = b.max(y as u32 + 1);
    }
    if l >= r || t >= b {
        return None;
    }
    if let Some(coords) = content.labels {
        if !coords.iter().all(|v| v.is_finite()) {
            return None;
        }
        let [x0, y0, x1, y1] = coords.map(|v| v.clamp(0., 1.));
        l = l.min((x0 * w as f32).floor() as u32);
        r = r.max((x1 * w as f32).ceil() as u32);
        t = t.min((y0 * h as f32).floor() as u32);
        b = b.max((y1 * h as f32).ceil() as u32);
    }
    Some([l, t, r, b])
}
