//! Locate dense horizontal strokes in a 1600-pixel page render.
//! Dark type, rules and illustrations can also produce candidates. The
//! bounds are approximate and must never be used to suppress source text.

#[derive(Clone, Copy, Debug)]
pub(super) struct Band {
    pub left: usize,
    pub top: usize,
    pub right: usize,
    pub bottom: usize,
    pub dark_per_mille: u16,
}

// Integral counts keep the cost of a window independent of its area.
struct Ink {
    stride: usize,
    counts: Vec<u32>,
}

impl Ink {
    fn new(image: &[u8], width: usize, height: usize) -> Self {
        let stride = width + 1;
        let mut counts = vec![0; (height + 1) * stride];
        for (y, row) in image.chunks_exact(width).enumerate() {
            let mut across = 0;
            for (x, &gray) in row.iter().enumerate() {
                across += u32::from(gray <= 128);
                counts[(y + 1) * stride + x + 1] = across + counts[y * stride + x + 1];
            }
        }
        Self { stride, counts }
    }

    fn count(&self, x: usize, y: usize, r: usize, b: usize) -> usize {
        let get = |x: usize, y: usize| self.counts[y * self.stride + x] as usize;
        get(r, b) + get(x, y) - get(x, b) - get(r, y)
    }

    fn finish(&self, line: Track, width: usize, height: usize) -> Option<Band> {
        if line.samples < 3 {
            return None;
        }
        let left = (line.left / line.samples).saturating_sub(3);
        let right = (line.right / line.samples + 3).min(width);
        let top = line.start.saturating_sub(2);
        let bottom = (line.end + 2).min(height);
        let w = right - left;
        let h = bottom - top;
        if w < 44 || !(9..=220).contains(&h) || w < 2 * h + h / 2 {
            return None;
        }
        let count = self.count(left, top, right, bottom);
        if count * 10 < w * h * 6 {
            return None;
        }
        // A solid interior in a dark photograph is weak evidence. Look
        // for light space on a long edge or on both short edges of a step.
        let gap = |x, y, r, b| self.count(x, y, r, b) * 5 < (r - x) * (b - y) * 2;
        let above = top >= 4 && gap(left, top - 4, right, top);
        let below = bottom + 4 <= height && gap(left, bottom, right, bottom + 4);
        let start = left >= 4 && gap(left - 4, top, left, bottom);
        let end = right + 4 <= width && gap(right, top, right + 4, bottom);
        // Small dark strokes also occur in display type. Require clear
        // space on both long edges. In a stack of large stepped labels,
        // a wide, dense stroke may have only one short edge exposed.
        let clear = if w < 80 {
            above && below
        } else {
            above
                || below
                || (start && end)
                || (w > 4 * h && (start || end) && count * 5 > w * h * 4)
        };
        if !clear {
            return None;
        }
        Some(Band {
            left,
            top,
            right,
            bottom,
            dark_per_mille: (count * 1000 / (w * h)) as u16,
        })
    }
}

#[derive(Default)]
struct Track {
    start: usize,
    end: usize,
    left: usize,
    right: usize,
    samples: usize,
}

impl Track {
    fn follows(&self, left: usize, right: usize) -> bool {
        let margin = 8 + (right - left) / 5;
        left.abs_diff(self.left / self.samples) <= margin
            && right.abs_diff(self.right / self.samples) <= margin
    }

    fn add(&mut self, x: usize, r: usize, y: usize) {
        if self.samples == 0 {
            self.start = y;
        }
        self.end = y + 2;
        self.left += x;
        self.right += r;
        self.samples += 1;
    }
}

pub(super) fn find(image: &[u8], width: usize, height: usize) -> Option<Vec<Band>> {
    if width.max(height) > 1600 || width.min(height) < 12 || width * height != image.len() {
        return None;
    }
    let map = Ink::new(image, width, height);
    let mut out = Vec::new();
    let mut active: Vec<Track> = Vec::new();
    let mut next = Vec::new();
    for y in (4..height - 3).step_by(2) {
        // Centers at two-pixel intervals. A small break in the ink may be
        // a letter or a scan artifact. Larger breaks start a new interval.
        let mut run = None;
        let mut add = |l: usize, r: usize| {
            if r - l < 40 {
                return;
            }
            let mut stroke = active
                .iter()
                .position(|a| a.follows(l, r))
                .map(|j| active.swap_remove(j))
                .unwrap_or_default();
            stroke.add(l, r, y);
            next.push(stroke);
        };
        for x in (10..width.saturating_sub(9)).step_by(2) {
            if map.count(x - 10, y - 3, x + 10, y + 3) >= 79 {
                let (start, _) = *run.get_or_insert((x, x));
                run = Some((start, x + 2));
            } else if let Some((start, end)) = run
                && x >= end + 18
            {
                add(start, end);
                run = None;
            }
        }
        if let Some((l, r)) = run {
            add(l, r);
        }
        out.extend(
            active
                .drain(..)
                .filter_map(|a| map.finish(a, width, height)),
        );
        if out.len() > 512 {
            return None;
        }
        std::mem::swap(&mut active, &mut next);
    }
    out.extend(
        active
            .into_iter()
            .filter_map(|a| map.finish(a, width, height)),
    );
    out.sort_by_key(|a| (a.top, a.left, a.bottom, a.right));
    (out.len() <= 512).then_some(out)
}
