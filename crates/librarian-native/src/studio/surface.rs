//! Read-only estimates in render coordinates. Uncertain paper is not blank.

use image::{DynamicImage, GenericImageView};

type Bounds = (u32, u32, u32, u32);

/// Normalized source word positions for an automatic Reading image.
pub(super) struct Content {
    pub physical_edges: [bool; 2],
    pub labels: Option<[f32; 4]>,
    pub first_line: Vec<[f32; 4]>,
    /// A small verified strip below the source rectangle. Used only for
    /// checking continuous strokes. Never published or saved to the project.
    pub below: Option<DynamicImage>,
}

impl Content {
    pub fn needs_context(&self) -> bool {
        self.first_line.len() >= 2
    }
    pub fn observe(&mut self, page: &DynamicImage, x: u32, y: u32, width: u32) {
        if self.needs_context() && width <= 4200 && page.height().saturating_sub(y) >= 12 {
            self.below = Some(page.crop_imm(x, y, width, 12));
        }
    }
}

mod margins;

pub(super) fn trim(image: &DynamicImage, content: &Content) -> Option<Bounds> {
    let paper = paper_color(image)?;
    let (w, h) = image.dimensions();
    let pad = (w.min(h) / 80).max(5);
    let [left, top, right, bottom] = margins::extent(image, paper, content, pad)?;
    let inset = |margin: u32, total: u32, boundary: bool| {
        if margin
            >= if boundary {
                2 * pad
            } else {
                (3 * pad).max(total / 25)
            }
        {
            margin - pad
        } else {
            0
        }
    };
    let x = inset(left, w, content.physical_edges[0]);
    let y = inset(top, h, false);
    let width = w - x - inset(w - right, w, content.physical_edges[1]);
    let height = h - y - inset(h - bottom, h, false);
    (width < w || height < h).then_some((x, y, width, height))
}

/// Only for pages with no known text. A single supported mark vetoes blankness.
pub(super) fn likely_blank(image: &DynamicImage) -> bool {
    let Some(paper) = paper_color(image) else {
        return false;
    };
    !scan(image, paper, |_, _| true)
}

// Composite transparency over white without allocating a converted image.
fn rgb(image: &DynamicImage, x: u32, y: u32) -> [u8; 3] {
    let [r, g, b, a] = image.get_pixel(x, y).0;
    if a == 255 {
        return [r, g, b];
    }
    [r, g, b].map(|v| 255 - ((u16::from(255 - v) * u16::from(a) + 127) / 255) as u8)
}

// Estimate the stock rather than assuming pure white. Require a majority of
// samples close to the same light color before interpreting sparse marks.
fn paper_color(image: &DynamicImage) -> Option<[u8; 3]> {
    let (w, h) = image.dimensions();
    if w.min(h) < 16 || w.min(h) > 2600 || w.max(h) > 4200 {
        return None;
    }
    let mut hist = [[0_usize; 256]; 3];
    let mut count = 0;
    let dx = w.div_ceil(128);
    let dy = h.div_ceil(128);
    for y in (dy / 2..h).step_by(dy as usize) {
        for x in (dx / 2..w).step_by(dx as usize) {
            for (bins, value) in hist.iter_mut().zip(rgb(image, x, y)) {
                bins[value as usize] += 1;
            }
            count += 1;
        }
    }
    let mut paper = [0; 3];
    for (channel, bins) in paper.iter_mut().zip(&hist) {
        let mut total = 0;
        let median = bins.iter().position(|n| {
            total += *n;
            total > count / 2
        })?;
        if median < 210 {
            return None;
        }
        let nearby: usize = bins[median - 6..=255.min(median + 6)].iter().sum();
        if nearby * 2 <= count {
            return None;
        }
        *channel = median as u8;
    }
    Some(paper)
}

// Ignore only a narrow, neutral, continuous binding against a vertical edge.
// Check every row: stop at the first textured column or reversal of the fade.
fn binding(image: &DynamicImage, from_right: bool, paper: [u8; 3]) -> u32 {
    let (w, h) = image.dimensions();
    let ceiling = paper[0].min(paper[1]).min(paper[2]) - 4;
    let mut previous = 0;
    for i in 0..w / 12 {
        let x = if from_right { w - 1 - i } else { i };
        let (mut low, mut high) = (255_u8, 0_u8);
        for y in 0..h {
            let [r, g, b] = rgb(image, x, y);
            low = low.min(r.min(g).min(b));
            high = high.max(r.max(g).max(b));
            if high - low > 8 || high >= ceiling || low.saturating_add(2) < previous {
                return i;
            }
        }
        previous = low;
    }
    // A band that never ends inside the limit could be part of the image.
    0
}

// Scan at full resolution; subsampling here can miss an entire hairline.
fn scan(image: &DynamicImage, paper: [u8; 3], mut stop: impl FnMut(u32, u32) -> bool) -> bool {
    let (w, h) = image.dimensions();
    let left = binding(image, false, paper);
    let right = w - binding(image, true, paper);
    let mut columns = vec![0_u32; w as usize];
    for y in 0..h {
        let mut window = 0_u32;
        for x in left..right {
            let [r, g, b] = rgb(image, x, y);
            let contrast = r
                .abs_diff(paper[0])
                .max(g.abs_diff(paper[1]))
                .max(b.abs_diff(paper[2]));
            // Keep faint and strong marks in separate halves of one word.
            // Shift in a pixel vertically, then a three-pixel column horizontally.
            let flags = u32::from(contrast >= 5) | (u32::from(contrast >= 32) << 16);
            let col = &mut columns[x as usize];
            *col = ((*col << 1) & 0x0006_0006) | flags;
            window = ((window & 0x003f_003f) << 3) | *col;
            let stroke = (window & 0xffff).count_ones() >= 3 || (window >> 16).count_ones() >= 2;
            if stroke && stop(x, y) {
                return true;
            }
        }
    }
    false
}
