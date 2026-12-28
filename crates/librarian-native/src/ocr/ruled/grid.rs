//! Find interior columns between ink strokes. A run of rows needs
//! simultaneous ink in different columns, even if OCR skipped a column.
use image::GrayImage;

#[derive(Debug)]
struct Stroke {
    first: i32,
    last: i32,
    top: i32,
    bottom: i32,
    samples: Vec<(i32, i32)>,
}

impl Stroke {
    fn x(&self, y: i32) -> i32 {
        let i = self.samples.partition_point(|&(at, _)| at < y);
        if i == 0 {
            return self.first;
        }
        if i == self.samples.len() {
            return self.last;
        }
        let (a, x) = self.samples[i - 1];
        let (b, z) = self.samples[i];
        x + (z - x) * (y - a) / (b - a)
    }
    fn slope(&self) -> f32 {
        (self.last - self.first) as f32 / (self.bottom - self.top) as f32
    }
}

// Vote in short strips for a dark, narrow trace. Gaps at crossings
// and drift from one strip to the next are common in bound volumes.
fn strokes(gray: &GrayImage) -> Vec<Stroke> {
    const STEP: usize = 24;
    let width = gray.width() as usize;
    let mut lines: Vec<Stroke> = Vec::new();
    let mut votes = vec![0u16; width];
    let mut budget = 8_000_000usize;
    let pixels = &gray.as_raw()[..width * gray.height() as usize];
    for (i, strip) in pixels.chunks(width * STEP).enumerate() {
        let y = (i * STEP) as i32;
        votes.fill(0);
        for row in strip.chunks_exact(width) {
            let mut x = 0;
            while x < width {
                if row[x] >= 180 {
                    x += 1;
                    continue;
                }
                let start = x;
                while x < width && row[x] < 180 {
                    x += 1;
                }
                if x - start <= 8 {
                    votes[(start + x) / 2] += 1;
                }
            }
        }
        let mut x = 1;
        while x + 1 < width {
            let n = votes[x - 1] + votes[x] + votes[x + 1];
            if n < 12 {
                x += 1;
                continue;
            }
            let pos =
                x as i32 + i32::from(votes[x + 1] > votes[x]) - i32::from(votes[x - 1] > votes[x]);
            // Limit trace comparisons on texture and halftone pages.
            let Some(left) = budget.checked_sub(lines.len()) else {
                return vec![];
            };
            budget = left;
            let found = lines
                .iter_mut()
                .filter(|l| {
                    y >= l.bottom
                        && y - l.bottom <= 96
                        && (pos - l.last).abs() <= 2 + (y - l.bottom) / 20
                })
                .min_by_key(|l| (l.last - pos).abs());
            if let Some(l) = found {
                l.bottom = y + STEP as i32;
                l.last = pos;
                l.samples.push((y + STEP as i32 / 2, pos));
            } else {
                if lines.len() >= 2048 {
                    return vec![];
                }
                lines.push(Stroke {
                    first: pos,
                    last: pos,
                    top: y,
                    bottom: y + STEP as i32,
                    samples: vec![(y + STEP as i32 / 2, pos)],
                });
            }
            x += 4;
        }
    }
    lines.retain(|l| {
        l.samples.len() >= 5
            && (l.samples.len() * STEP * 2) as i32 >= l.bottom - l.top
            && l.slope().abs() < 0.06
    });
    // A repeated digit stem can have many votes too. Require a nearly
    // continuous center with light margins on both sides of the trace.
    lines.retain(|line| {
        let mut seen = 0;
        let mut clear = 0;
        let end = line.bottom.min(gray.height() as i32);
        for y in line.top..end {
            let x = line.x(y) as usize;
            if x < 5 || x + 5 >= width {
                continue;
            }
            let p = y as usize * width + x;
            let raw = gray.as_raw();
            if raw[p - 2..=p + 2].iter().any(|&a| a < 180) {
                seen += 1;
                clear += i32::from(raw[p - 5] > 180 && raw[p + 5] > 180);
            }
        }
        seen * 10 >= 8 * (end - line.top) && clear * 10 >= 5 * (end - line.top)
    });
    lines.sort_by_key(|l| l.first + l.last);
    lines
}

#[derive(Debug)]
pub(super) struct Band {
    pub row: usize,
    pub col: usize,
    pub rect: [u32; 4],
    pub ink: Option<[u32; 4]>,
}

fn parts(gray: &GrayImage, lines: &[&Stroke]) -> Vec<Band> {
    let n = lines.len() - 1;
    let top = lines.iter().map(|l| l.top).max().unwrap();
    let bottom = lines
        .iter()
        .map(|l| l.bottom)
        .min()
        .unwrap()
        .min(gray.height() as i32);
    if bottom - top < 96 {
        return vec![];
    }
    let middle = (top + bottom) / 2;
    let mut slopes = lines.iter().map(|l| l.slope()).collect::<Vec<_>>();
    slopes.sort_by(f32::total_cmp);
    let tilt = slopes[slopes.len() / 2];
    let origin = lines[0].x(middle);
    let mut votes = vec![0usize; (bottom - top) as usize];
    let mut offsets = vec![];
    let w = gray.width() as usize;
    for pair in lines.windows(2) {
        let (l, r) = (pair[0], pair[1]);
        let dx = (l.x(middle) + r.x(middle)) / 2 - origin;
        let offset = (tilt * dx as f32).round() as i32;
        offsets.push(offset);
        for y in top..bottom {
            let Some(vote) = votes.get_mut((y - top + offset) as usize) else {
                continue;
            };
            let start = (l.x(y) + 3) as usize;
            let end = (r.x(y) - 2).max(0) as usize;
            if start + 8 >= end || end > w {
                return vec![];
            }
            let p = y as usize * w;
            let dark = gray.as_raw()[p + start..p + end]
                .iter()
                .filter(|&&x| x < 155)
                .count();
            if dark >= ((end - start) / 24).max(3) && dark * 3 < (end - start) * 2 {
                *vote += 1;
            }
        }
    }
    let mut spans = Vec::new();
    let mut y = 0;
    let threshold = 2.max(n.div_ceil(4));
    while y < votes.len() {
        if votes[y] < threshold {
            y += 1;
            continue;
        }
        let start = y;
        while y < votes.len() && votes[y] >= threshold {
            y += 1;
        }
        if y - start >= 5 && y - start <= 128 {
            spans.push((top + start as i32, top + y as i32));
        }
    }
    if spans.len() < 4 || spans.len() * n > 5000 {
        return vec![];
    }
    let mut heights = spans.iter().map(|(a, b)| b - a).collect::<Vec<_>>();
    heights.sort_unstable();
    let typical = heights[heights.len() / 2];
    spans.retain(|&(a, b)| (b - a) * 2 >= typical && (b - a) * 2 <= typical * 3);
    if spans.len() < 4 {
        return vec![];
    }
    let mut out = Vec::new();
    for (row, &(a, b)) in spans.iter().enumerate() {
        let gap = 1.max(typical / 3);
        let lo = if row == 0 {
            a - gap
        } else {
            (a - gap).max((a + spans[row - 1].1) / 2)
        };
        let hi = spans
            .get(row + 1)
            .map_or(b + gap, |next| (b + gap).min((b + next.0) / 2));
        for (col, pair) in lines.windows(2).enumerate() {
            let y0 = (lo - offsets[col]).max(top);
            let y1 = (hi - offsets[col]).min(bottom);
            if y1 <= y0 {
                continue;
            }
            let x0 = pair[0].x(y0).max(pair[0].x(y1)) + 3;
            let x1 = pair[1].x(y0).min(pair[1].x(y1)) - 2;
            if x0 < 0 || x1 <= x0 || x1 > w as i32 {
                continue;
            }
            let rect = [x0 as u32, y0 as u32, x1 as u32, y1 as u32];
            out.push(Band {
                row,
                col,
                rect,
                ink: bounds(gray, rect),
            });
        }
    }
    out
}

fn bounds(gray: &GrayImage, [l, t, r, b]: [u32; 4]) -> Option<[u32; 4]> {
    let mut ink = [r, b, l, t];
    let mut total = 0;
    for y in t..b {
        let start = (y * gray.width() + l) as usize;
        let row = &gray.as_raw()[start..start + (r - l) as usize];
        for (i, &v) in row.iter().enumerate() {
            if v < 155 {
                let x = l + i as u32;
                ink[0] = ink[0].min(x);
                ink[1] = ink[1].min(y);
                ink[2] = ink[2].max(x + 1);
                ink[3] = ink[3].max(y + 1);
                total += 1;
            }
        }
    }
    (total >= 8 && ink[3] >= ink[1] + 4).then_some(ink)
}

pub(super) fn locate(gray: &GrayImage) -> Vec<Vec<Band>> {
    if gray.width() < 48
        || gray.height() < 120
        || gray.width().max(gray.height()) > 12000
        || u64::from(gray.width()) * u64::from(gray.height()) > 40_000_000
    {
        return vec![];
    }
    let lines = strokes(gray);
    if lines.len() > 256 {
        return vec![];
    }
    let found = panels(gray, &lines, false);
    if found.is_empty() {
        // Losing one stroke on a tight crop may split the only panel.
        // Defer the width check until the weak strokes have been measured.
        return panels(gray, &lines, true);
    }
    found
}

fn panels(gray: &GrayImage, lines: &[Stroke], defer_width: bool) -> Vec<Vec<Band>> {
    let mut groups: Vec<Vec<&Stroke>> = Vec::new();
    for line in lines {
        let mut found = false;
        for g in &mut groups {
            let last = g.last().unwrap();
            let distance = (line.first - last.first + line.last - last.last) / 2;
            let overlap = g[0].bottom.min(line.bottom) - g[0].top.max(line.top);
            if overlap * 2 < (line.bottom - line.top).max(g[0].bottom - g[0].top)
                || (!defer_width && distance > gray.width() as i32 / 3)
            {
                continue;
            }
            if distance >= 18 {
                g.push(line);
            }
            found = true;
            break;
        }
        if !found {
            groups.push(vec![line]);
        }
    }
    groups
        .into_iter()
        .filter(|g| (3..=65).contains(&g.len()) || (defer_width && g.len() == 2))
        .map(|g| refine(gray, &g, defer_width))
        .filter(|p| !p.is_empty())
        .collect()
}
// Faint dividers can disappear for many rows. Between two measured
// edges, project along their common tilt. A narrow dark peak with
// white space on both sides has to persist beyond one character.
fn interior(gray: &GrayImage, left: &Stroke, right: &Stroke, top: i32, bottom: i32) -> Vec<Stroke> {
    let mid = (top + bottom) / 2;
    let start = left.x(mid);
    let end = right.x(mid);
    let tilt = (left.slope() + right.slope()) * 0.5;
    let len = (end - start).max(0) as usize;
    if len < 40 {
        return vec![];
    }
    let w = gray.width() as usize;
    let raw = gray.as_raw();
    let offset = |y: i32| ((y - mid) as f32 * tilt).round() as i32;
    let mut counts = vec![0i32; len];
    for y in top..bottom {
        let x = start + offset(y);
        if x < 0 || x as usize + len > w {
            return vec![];
        }
        let pos = y as usize * w + x as usize;
        for (v, &shade) in counts.iter_mut().zip(&raw[pos..pos + len]) {
            *v += i32::from(shade < 155);
        }
    }
    let n = bottom - top;
    let mut result = vec![];
    let mut i = 18;
    while i + 18 < len {
        let center = counts[i - 2..=i + 2].iter().sum::<i32>();
        let flank = counts[i - 5..i - 2]
            .iter()
            .sum::<i32>()
            .max(counts[i + 3..=i + 5].iter().sum());
        if center * 2 >= n && flank * 20 <= n && counts[i] >= counts[i - 1].max(counts[i + 1]) {
            let x = start + i as i32;
            let mut support = 0;
            let mut run = 0;
            let mut longest = 0;
            for y in top..bottom {
                let p = y as usize * w + (x + offset(y)) as usize;
                if raw[p - 2..=p + 2].iter().any(|&v| v < 155) {
                    support += 1;
                    run += 1;
                    longest = longest.max(run);
                } else {
                    run = 0;
                }
            }
            if support * 3 >= n && longest >= 32 {
                let first = x + offset(top);
                let last = x + offset(bottom);
                result.push(Stroke {
                    first,
                    last,
                    top,
                    bottom,
                    samples: vec![(top, first), (bottom, last)],
                });
                i += 18;
                continue;
            }
        }
        i += 1;
    }
    result
}

fn refine(gray: &GrayImage, lines: &[&Stroke], defer_width: bool) -> Vec<Band> {
    let top = lines.iter().map(|l| l.top).max().unwrap();
    let bottom = lines
        .iter()
        .map(|l| l.bottom)
        .min()
        .unwrap()
        .min(gray.height() as i32);
    if bottom - top < 96 {
        return vec![];
    }
    let too_wide = |pair: &[&Stroke]| {
        let (a, b) = (pair[0], pair[1]);
        (b.first - a.first + b.last - a.last) / 2 > gray.width() as i32 / 3
    };
    if defer_width && !lines.windows(2).any(too_wide) {
        return vec![];
    }
    let extra: Vec<_> = lines
        .windows(2)
        .flat_map(|p| interior(gray, p[0], p[1], top, bottom))
        .collect();
    if lines.len() + extra.len() > 65 {
        return vec![];
    }
    let mut all = lines.to_vec();
    all.extend(&extra);
    all.sort_by_key(|l| l.x((top + bottom) / 2));
    if defer_width && (extra.is_empty() || all.windows(2).any(too_wide)) {
        return vec![];
    }
    parts(gray, &all)
}
