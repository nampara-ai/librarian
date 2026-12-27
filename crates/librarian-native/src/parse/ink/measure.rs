use image::GrayImage;

const LEANS: [f32; 7] = [-0.0524, 0.0, 0.0524, 0.1584, 0.2126, 0.2679, 0.3249];
const LONGEST: f32 = 0.6;

pub const SIZES: usize = 6;

pub struct Measure {
    pub sizes: [f32; SIZES],
    pub slant: f32,
    pub lean: f32,
    pub upright: f32,
    pub contrast: f32,
}

fn quantile(values: &mut [f32], share: f32) -> f32 {
    if values.is_empty() {
        return 0.0;
    }
    let at = ((values.len() - 1) as f32 * share).round() as usize;
    *values.select_nth_unstable_by(at, f32::total_cmp).1
}

pub struct Ink {
    pub cols: usize,
    pub rows: usize,
    pub soft: Vec<f32>,
    pub contrast: f32,
}

pub fn ink(gray: &GrayImage, area: [u32; 4]) -> Option<Ink> {
    let [x0, y0, x1, y1] = area;
    let (cols, rows) = ((x1 - x0) as usize, (y1 - y0) as usize);
    if cols < 6 || rows < 6 {
        return None;
    }
    let mut levels = [0usize; 256];
    for y in y0..y1 {
        for x in x0..x1 {
            levels[usize::from(gray.get_pixel(x, y)[0])] += 1;
        }
    }
    let at_share = |share: f32| {
        let mut left = (share * (cols * rows) as f32) as usize;
        levels
            .iter()
            .position(|count| {
                let found = left < *count;
                left = left.saturating_sub(*count);
                found
            })
            .unwrap_or(255) as f32
    };
    let (paper, reversed) = (at_share(0.5), at_share(0.98));
    let (mut ground, mut mark) = (at_share(0.9), at_share(0.02));
    if reversed - paper > 2.0 * (paper - mark) {
        (ground, mark) = (at_share(0.1), reversed);
    }
    let range = ground - mark;
    if range.abs() < 60.0 {
        return None;
    }
    let mut soft: Vec<f32> = Vec::with_capacity(cols * rows);
    for y in y0..y1 {
        let from = soft.len();
        soft.extend(
            (x0..x1)
                .map(|x| ((ground - f32::from(gray.get_pixel(x, y)[0])) / range).clamp(0.0, 1.0)),
        );
        let filled = soft[from..].iter().filter(|v| **v > 0.5).count();
        if filled * 20 >= cols * 17 {
            soft[from..].fill(0.0);
        }
    }
    Some(Ink {
        cols,
        rows,
        soft,
        contrast: range,
    })
}

pub fn measure(ink: &Ink, size: f32) -> Option<Measure> {
    let (cols, rows, soft) = (ink.cols, ink.rows, &ink.soft);
    let dark = |x: usize, y: usize| soft[y * cols + x] > 0.5;
    let (mut count, mut edges) = (0usize, 0usize);
    let reach = (rows as f32 * 0.4).ceil() as usize + 2;
    let mut columns = vec![vec![0u32; cols + 2 * reach]; LEANS.len()];
    for y in 0..rows {
        for x in 0..cols {
            if !dark(x, y) {
                continue;
            }
            count += 1;
            edges += usize::from(x == 0 || !dark(x - 1, y))
                + usize::from(x + 1 == cols || !dark(x + 1, y))
                + usize::from(y == 0 || !dark(x, y - 1))
                + usize::from(y + 1 == rows || !dark(x, y + 1));
            for (lean, counts) in LEANS.iter().zip(&mut columns) {
                let moved = x as f32 - lean * (rows - y) as f32 + reach as f32;
                if let Some(count) = counts.get_mut(moved.round() as usize) {
                    *count += 1;
                }
            }
        }
    }
    if count < 20 || edges == 0 {
        return None;
    }
    let runs = |outer: usize, inner: usize, at: &dyn Fn(usize, usize) -> usize| {
        let mut found = Vec::new();
        for o in 0..outer {
            let mut i = 0;
            while i < inner {
                if soft[at(o, i)] <= 0.5 {
                    i += 1;
                    continue;
                }
                let from = i;
                while i < inner && soft[at(o, i)] > 0.5 {
                    i += 1;
                }
                if (i - from) as f32 <= LONGEST * size {
                    found.push(
                        (from.saturating_sub(1)..(i + 1).min(inner))
                            .map(|k| soft[at(o, k)])
                            .sum::<f32>(),
                    );
                }
            }
        }
        found
    };
    let mut across = runs(rows, cols, &|y, x| y * cols + x);
    let mut down = runs(cols, rows, &|x, y| y * cols + x);
    let sharp = |counts: &[u32]| counts.iter().map(|c| f64::from(*c).powi(2)).sum::<f64>();
    let peaks: Vec<f64> = columns.iter().map(|c| sharp(c)).collect();
    let tallest = |range: std::ops::Range<usize>| {
        range
            .max_by(|&a, &b| peaks[a].total_cmp(&peaks[b]))
            .unwrap_or(0)
    };
    let (straight, leaning) = (tallest(0..3), tallest(3..LEANS.len()));
    Some(Measure {
        sizes: [
            2.0 * count as f32 / edges as f32 / size,
            quantile(&mut across, 0.35) / size,
            quantile(&mut across, 0.7) / size,
            quantile(&mut down, 0.35) / size,
            quantile(&mut down, 0.7) / size,
            soft.iter().sum::<f32>() / (cols as f32 * size),
        ],
        slant: (peaks[leaning] / peaks[straight].max(1.0)) as f32,
        lean: LEANS[leaning],
        upright: (peaks[straight] / (count as f64).powi(2)) as f32 * size,
        contrast: ink.contrast,
    })
}
