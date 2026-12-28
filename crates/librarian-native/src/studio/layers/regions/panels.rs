//! Locate uniform midtone rectangles independently of dark strokes.
//! Shaded table headers can look the same. These are review cues only.

#[derive(Clone, Copy, Debug)]
pub(super) struct Panel {
    pub left: usize,
    pub top: usize,
    pub right: usize,
    pub bottom: usize,
    pub fill_per_mille: u16,
}

// Require most of a small tile to look alike. Do not grow through
// antialiased type or a narrow black outline between touching rectangles.
fn tone(samples: [u8; 4]) -> u8 {
    let mut n = 0u16;
    let mut sum = 0u16;
    let mut lo = u8::MAX;
    let mut hi = 0u8;
    for s in samples {
        if (129..=207).contains(&s) {
            n += 1;
            sum += u16::from(s);
            lo = lo.min(s);
            hi = hi.max(s);
        }
    }
    if n >= 3 && hi - lo <= 18 {
        (sum / n) as u8
    } else {
        0
    }
}

pub(super) fn find(image: &[u8], width: usize, height: usize) -> Option<Vec<Panel>> {
    if width.max(height) > 1600 || width.min(height) < 12 || width * height != image.len() {
        return None;
    }
    // Each tile is visited once. One sentinel tile simplifies the
    // four-neighbor traversal. At the render limit the grid is 802².
    let stride = width / 2 + 2;
    let mut grid = vec![0u8; (height / 2 + 2) * stride];
    for (y, pair) in image.chunks_exact(2 * width).enumerate() {
        let row = &mut grid[(y + 1) * stride + 1..];
        for (x, target) in row.iter_mut().take(width / 2).enumerate() {
            let x = 2 * x;
            *target = tone([pair[x], pair[x + 1], pair[width + x], pair[width + x + 1]]);
        }
    }
    let mut stack = Vec::new();
    let mut out = Vec::new();
    for start in 0..grid.len() {
        let shade = grid[start];
        if shade == 0 {
            continue;
        }
        grid[start] = 0;
        stack.push(start);
        let (mut l, mut t, mut r, mut b) = (stride, height, 0, 0);
        let mut count = 0;
        while let Some(i) = stack.pop() {
            count += 1;
            let x = i % stride - 1;
            let y = i / stride - 1;
            l = l.min(x);
            t = t.min(y);
            r = r.max(x + 1);
            b = b.max(y + 1);
            for j in [i - 1, i + 1, i - stride, i + stride] {
                if grid[j].abs_diff(shade) <= 16 {
                    grid[j] = 0;
                    stack.push(j);
                }
            }
        }
        let area = (r - l) * (b - t);
        if r - l < 20 || b - t < 6 || count * 5 < area * 4 {
            continue;
        }
        if out.len() >= 512 {
            return None;
        }
        out.push(Panel {
            left: l * 2,
            top: t * 2,
            right: r * 2,
            bottom: b * 2,
            fill_per_mille: (count * 1000 / area) as u16,
        });
    }
    Some(out)
}
