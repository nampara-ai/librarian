//! Small, unscaled views of the actual composite page.
//! The named math inventory supplies possibilities, never the orientation.
use image::DynamicImage;

struct Row {
    left: u32,
    right: u32,
    count: u32,
}

fn membership(rows: &[Row], w: u32, mirror: bool) -> bool {
    let h = rows.len() as u32;
    let mut bands = [0; 3];
    let (mut upper, mut lower, mut middle) = (w, w, w);
    let mut previous: Option<(u32, u32)> = None;
    for (i, r) in rows.iter().enumerate() {
        // Every line through the back must be a connected run of ink.
        let (a, b) = if mirror {
            (w - 1 - r.right, w - 1 - r.left)
        } else {
            (r.left, r.right)
        };
        if r.count != b - a + 1 || previous.is_some_and(|(l, r)| l > b + 1 || r + 1 < a) {
            return false;
        }
        previous = Some((a, b));
        let f = (2 * i as u32 + 1) * 50 / h;
        if (16..84).contains(&f) && a * 10 > 4 * w {
            return false;
        }
        if b * 10 >= 8 * w {
            let band = match f {
                0..=15 => 0,
                40..=60 => 1,
                85..=100 => 2,
                _ => return false,
            };
            if a * 10 > 6 * w {
                return false;
            }
            bands[band] += 1;
        } else if b * 10 >= 6 * w {
            // No isolated ink or partial arms in either gap.
            return false;
        }
        match f {
            9..=15 => upper = upper.min(a),
            45..=55 => middle = middle.min(a),
            85..=91 => lower = lower.min(a),
            _ => (),
        }
    }
    // Both shoulders must curve away from the opening's deepest
    // point. Three bars on a straight stem are insufficient.
    bands.into_iter().all(|n| n > 0 && n * 7 <= h)
        && upper < w
        && lower < w
        && middle * 10 <= w
        && upper.min(lower) * 12 >= middle * 12 + w
}

fn star(rows: &[Row], w: u32) -> bool {
    let h = rows.len() as u32;
    let mut arms = [false; 2];
    let mut shoulders = [false; 2];
    let mut stem = [false; 3];
    for (i, r) in rows.iter().enumerate() {
        let f = (2 * i as u32 + 1) * 50 / h;
        let narrow =
            r.left * 4 >= w && r.right * 4 <= 3 * w && r.left * 5 <= w * 3 && r.right * 5 >= w * 2;
        let both = r.left * 6 < w && r.right * 6 >= w * 5 && r.count < r.right - r.left + 1;
        // A pair of horizontal bars across a stem has no diagonals.
        // Both halves need intermediate reaches towards the middle.
        if r.left * 6 >= w && r.left * 3 <= w && r.right * 3 >= 2 * w && r.right * 6 <= 5 * w {
            match f {
                27..=45 if arms[0] => shoulders[0] = true,
                55..=73 if !arms[1] => shoulders[1] = true,
                _ => (),
            }
        }
        match f {
            4..=14 => stem[0] |= narrow,
            18..=41 => arms[0] |= both,
            45..=55 => stem[1] |= narrow,
            59..=82 => arms[1] |= both,
            86..=96 => stem[2] |= narrow,
            _ => (),
        }
    }
    arms.into_iter().all(|v| v) && shoulders.into_iter().all(|v| v) && stem.into_iter().all(|v| v)
}

// Count separate stems across the central rows. The gap
// must be light for the full central height of the character.
fn double_r(gray: &image::GrayImage, rows: &[Row]) -> bool {
    let (w, h) = gray.dimensions();
    let mut stems = 0;
    let mut gap = 0;
    let mut dark = false;
    for x in w / 14..w * 9 / 20 {
        let mut band = h / 6..5 * h / 6;
        let filled = band.clone().all(|y| gray.get_pixel(x, y)[0] < 160);
        if filled && !dark {
            if stems == 1 && gap < (w / 20).max(1) {
                return false;
            }
            stems += 1;
        }
        if filled {
            gap = 0;
        } else if band.all(|y| gray.get_pixel(x, y)[0] >= 192) {
            gap += 1;
        }
        dark = filled;
    }
    let n = rows.len();
    let waist = rows[2 * n / 5..3 * n / 5]
        .iter()
        .map(|r| r.right)
        .min()
        .unwrap_or(w);
    stems == 2
        && waist >= w / 2
        && rows[n / 4].right > waist + w / 10
        && rows[5 * n / 6].right > waist + w / 10
}

pub(super) fn inspect(image: DynamicImage, candidate: char) -> Option<char> {
    let gray = image.into_luma8();
    let (w, h) = gray.dimensions();
    if !(20..=512).contains(&w) || !(20..=512).contains(&h) {
        return None;
    }
    let mut rows = Vec::with_capacity(h as usize);
    let mut area = 0;
    let mut first = w;
    let mut last = 0;
    let mut ended = false;
    for line in gray.rows() {
        let mut row = Row {
            left: w,
            right: 0,
            count: 0,
        };
        for (x, _) in line.enumerate().filter(|(_, p)| p[0] < 160) {
            let x = x as u32;
            row.left = row.left.min(x);
            row.right = x;
            row.count += 1;
        }
        if row.count == 0 {
            ended |= !rows.is_empty();
            continue;
        }
        if ended {
            return None;
        }
        first = first.min(row.left);
        last = last.max(row.right);
        area += row.count;
        rows.push(row);
    }
    // Reject ink which doesn't account for the measured extent,
    // including a clipped/rasterized fragment or a solid overlay.
    if first > 2
        || last + 3 < w
        || rows.len() + 3 < h as usize
        || area * 12 < w * h
        || area * 4 > 3 * w * h
    {
        return None;
    }
    match candidate {
        '∈' => match (membership(&rows, w, false), membership(&rows, w, true)) {
            (true, false) => Some('∈'),
            (false, true) => Some('∋'),
            _ => None,
        },
        '∗' => star(&rows, w).then_some('∗'),
        'ℝ' => double_r(&gray, &rows).then_some(candidate),
        _ => None,
    }
}
