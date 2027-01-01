use super::detect::{Point, Quad};
use image::{RgbImage, imageops, imageops::FilterType};

pub const HEIGHT: u32 = 48;
const GLIMPSE: u32 = 14 * HEIGHT;
pub const LONGEST: u32 = 2400;
const TALLEST: u32 = 64;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Turn {
    Upright,
    Left,
    Right,
    Over,
}

impl Turn {
    pub fn quarters(self) -> u32 {
        match self {
            Self::Upright => 0,
            Self::Left => 1,
            Self::Over => 2,
            Self::Right => 3,
        }
    }
}

pub struct Strip {
    pub image: RgbImage,
    pub quad: Quad,
    pub turn: Turn,
}

fn distance(a: Point, b: Point) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

pub fn size(quad: &Quad) -> (f32, f32) {
    (
        distance(quad[0], quad[1]).max(distance(quad[3], quad[2])),
        distance(quad[0], quad[3]).max(distance(quad[1], quad[2])),
    )
}

fn blend(quad: &Quad, u: f32, v: f32) -> Point {
    let axis = |k: usize| {
        (quad[0][k] * (1.0 - u) + quad[1][k] * u) * (1.0 - v)
            + (quad[3][k] * (1.0 - u) + quad[2][k] * u) * v
    };
    [axis(0), axis(1)]
}

fn sample(page: &RgbImage, at: Point) -> [u8; 3] {
    let x = at[0].clamp(0.0, page.width() as f32 - 1.0);
    let y = at[1].clamp(0.0, page.height() as f32 - 1.0);
    let (left, top) = (x as u32, y as u32);
    let (right, below) = (
        (left + 1).min(page.width() - 1),
        (top + 1).min(page.height() - 1),
    );
    let (dx, dy) = (x - left as f32, y - top as f32);
    let corners = [
        page.get_pixel(left, top).0,
        page.get_pixel(right, top).0,
        page.get_pixel(left, below).0,
        page.get_pixel(right, below).0,
    ];
    std::array::from_fn(|c| {
        let mix = |a: u8, b: u8, t: f32| f32::from(a) * (1.0 - t) + f32::from(b) * t;
        let upper = mix(corners[0][c], corners[1][c], dx);
        let lower = mix(corners[2][c], corners[3][c], dx);
        (upper * (1.0 - dy) + lower * dy).round() as u8
    })
}

fn drawn(page: &RgbImage, quad: &Quad, beside: f32, above: f32) -> RgbImage {
    let (width, height) = size(quad);
    let (across, down) = (beside * height / width.max(1.0), above);
    let quad = [
        blend(quad, -across, -down),
        blend(quad, 1.0 + across, -down),
        blend(quad, 1.0 + across, 1.0 + down),
        blend(quad, -across, 1.0 + down),
    ];
    let (width, height) = size(&quad);
    let (width, height) = (
        width.ceil().clamp(2.0, 16000.0) as u32,
        height.ceil().clamp(2.0, 4000.0) as u32,
    );
    RgbImage::from_fn(width, height, |x, y| {
        let u = (x as f32 + 0.5) / width as f32;
        let v = (y as f32 + 0.5) / height as f32;
        image::Rgb(sample(page, blend(&quad, u, v)))
    })
}

pub fn sheet(page: &RgbImage, quads: &[Quad]) -> RgbImage {
    let crops: Vec<RgbImage> = quads
        .iter()
        .map(|quad| {
            let crop = drawn(page, quad, 0.15, 0.05);
            if crop.height() <= TALLEST {
                return crop;
            }
            let width = (crop.width() * TALLEST).div_ceil(crop.height());
            imageops::resize(&crop, width, TALLEST, FilterType::Triangle)
        })
        .collect();
    let mut heights: Vec<u32> = crops.iter().map(RgbImage::height).collect();
    heights.sort_unstable();
    let gap = heights
        .get(heights.len() / 2)
        .map_or(4, |h| h * 7 / 20)
        .max(4);
    let paper: [u8; 3] = std::array::from_fn(|c| {
        let mut tally = [0u32; 256];
        for pixel in crops.iter().flat_map(|crop| crop.pixels()) {
            tally[usize::from(pixel.0[c])] += 1;
        }
        let half = tally.iter().sum::<u32>() / 2;
        let mut seen = 0;
        tally
            .iter()
            .position(|&n| {
                seen += n;
                seen > half
            })
            .unwrap_or(255) as u8
    });
    let width = crops.iter().map(RgbImage::width).max().unwrap_or(1) + 2 * gap;
    let height = heights.iter().sum::<u32>() + gap * (crops.len() as u32 + 1);
    let mut sheet = RgbImage::from_pixel(width, height, image::Rgb(paper));
    let mut top = gap;
    for crop in &crops {
        imageops::replace(&mut sheet, crop, i64::from(gap), i64::from(top));
        top += crop.height() + gap;
    }
    sheet
}

impl Strip {
    pub fn cut(page: &RgbImage, quad: Quad, turn: Turn) -> Self {
        let quad = match turn {
            Turn::Upright => quad,
            Turn::Left => [quad[1], quad[2], quad[3], quad[0]],
            Turn::Right => [quad[3], quad[0], quad[1], quad[2]],
            Turn::Over => [quad[2], quad[3], quad[0], quad[1]],
        };
        let crop = drawn(page, &quad, 0.0, 0.0);
        let reach = (f64::from(HEIGHT) * f64::from(crop.width()) / f64::from(crop.height())).ceil();
        let image = imageops::resize(
            &crop,
            reach.clamp(4.0, 60000.0) as u32,
            HEIGHT,
            FilterType::Triangle,
        );
        Self { image, quad, turn }
    }

    /// A cropped prefix and an exact-width line may both be GLIMPSE
    /// pixels wide. Only the latter can stand in for a complete reading.
    pub(super) fn orientation_probe(self) -> (Self, bool) {
        if self.image.width() <= GLIMPSE.min(LONGEST) {
            (self, true)
        } else {
            (self.glimpse(), false)
        }
    }

    pub fn glimpse(&self) -> Self {
        let width = self.image.width().min(GLIMPSE);
        Self {
            image: imageops::crop_imm(&self.image, 0, 0, width, HEIGHT).to_image(),
            quad: self.quad,
            turn: self.turn,
        }
    }

    pub fn pieces(self) -> Vec<Self> {
        if self.image.width() <= LONGEST {
            return vec![self];
        }
        let blank = Mask::of(&self.image).blanks();
        let width = self.image.width();
        let mut cuts = vec![0];
        while width - cuts[cuts.len() - 1] > LONGEST {
            let from = cuts[cuts.len() - 1];
            let window = from + LONGEST / 2..from + LONGEST;
            let widest = blank
                .iter()
                .filter(|(a, b)| window.contains(&((a + b) / 2)))
                .max_by_key(|(a, b)| b - a);
            cuts.push(widest.map_or(from + LONGEST, |(a, b)| (a + b) / 2));
        }
        cuts.push(width);
        cuts.windows(2)
            .map(|pair| {
                let (from, to) = (pair[0] as f32 / width as f32, pair[1] as f32 / width as f32);
                Self {
                    image: imageops::crop_imm(&self.image, pair[0], 0, pair[1] - pair[0], HEIGHT)
                        .to_image(),
                    quad: [
                        blend(&self.quad, from, 0.0),
                        blend(&self.quad, to, 0.0),
                        blend(&self.quad, to, 1.0),
                        blend(&self.quad, from, 1.0),
                    ],
                    turn: self.turn,
                }
            })
            .collect()
    }
}

pub struct Mask {
    width: u32,
    ink: Vec<bool>,
}

impl Mask {
    pub fn of(strip: &RgbImage) -> Self {
        let shades: Vec<u8> = strip
            .pixels()
            .map(|p| {
                let [r, g, b] = p.0.map(u32::from);
                ((r * 3 + g * 6 + b) / 10) as u8
            })
            .collect();
        let mut tally = [0u32; 256];
        for &shade in &shades {
            tally[usize::from(shade)] += 1;
        }
        let rank = |share: f32| {
            let mut left = (share * shades.len() as f32) as u32;
            tally
                .iter()
                .position(|&n| {
                    let here = left < n;
                    left = left.saturating_sub(n);
                    here
                })
                .unwrap_or(255) as u32
        };
        let (dark, middle, light) = (rank(0.03), rank(0.5), rank(0.97));
        let paper = if middle - dark >= light - middle {
            rank(0.75)
        } else {
            rank(0.25)
        };
        let contrast = paper.abs_diff(dark).max(paper.abs_diff(light));
        Self {
            width: strip.width(),
            ink: shades
                .iter()
                .map(|&shade| u32::from(shade).abs_diff(paper) * 2 > contrast)
                .collect(),
        }
    }

    fn at(&self, x: u32, y: u32) -> bool {
        self.ink[(y * self.width + x) as usize]
    }

    pub fn blanks(&self) -> Vec<(u32, u32)> {
        let band = HEIGHT / 8..HEIGHT - HEIGHT / 8;
        let mut runs = Vec::new();
        let mut since = None;
        for x in 0..self.width {
            let empty = !band.clone().any(|y| self.at(x, y));
            match (empty, since) {
                (true, None) => since = Some(x),
                (false, Some(from)) => {
                    runs.push((from, x));
                    since = None;
                }
                _ => {}
            }
        }
        if let Some(from) = since {
            runs.push((from, self.width));
        }
        runs
    }

    pub fn bounds(&self, from: u32, to: u32) -> Option<[u32; 4]> {
        let to = to.min(self.width);
        let columns = || (from..to).filter(|&x| (0..HEIGHT).any(|y| self.at(x, y)));
        let (left, right) = (columns().next()?, columns().next_back()? + 1);
        let rows: Vec<bool> = (0..HEIGHT)
            .map(|y| (left..right).any(|x| self.at(x, y)))
            .collect();
        let middle = HEIGHT as usize / 2;
        let core = (0..middle)
            .flat_map(|d| [middle - d, middle + d])
            .find(|&y| rows[y])?;
        let walk = |step: isize| {
            let (mut edge, mut at, mut gap) = (core, core as isize, 0);
            while (0..HEIGHT as isize).contains(&at) && gap < 6 {
                if rows[at as usize] {
                    (edge, gap) = (at as usize, 0);
                } else {
                    gap += 1;
                }
                at += step;
            }
            edge as u32
        };
        Some([left, walk(-1), right, walk(1) + 1])
    }
}

pub fn place(quad: &Quad, width: u32, bounds: [u32; 4]) -> [f32; 4] {
    let [left, top, right, bottom] = bounds.map(|v| v as f32);
    let (u0, u1) = (left / width as f32, right / width as f32);
    let (v0, v1) = (top / HEIGHT as f32, bottom / HEIGHT as f32);
    let corners = [
        blend(quad, u0, v0),
        blend(quad, u1, v0),
        blend(quad, u1, v1),
        blend(quad, u0, v1),
    ];
    let (along, down) = (
        (quad[1][0] - quad[0][0]).abs(),
        (quad[1][1] - quad[0][1]).abs(),
    );
    let level = down <= 0.2 * along || along <= 0.2 * down;
    if level {
        let (mut w, mut h) = size(&corners);
        if down > along {
            (w, h) = (h, w);
        }
        let centre: Point =
            std::array::from_fn(|k| corners.iter().map(|c| c[k]).sum::<f32>() / 4.0);
        return [centre[0] - w / 2.0, centre[1] - h / 2.0, w, h];
    }
    envelope(&corners)
}

pub(super) fn envelope(corners: &Quad) -> [f32; 4] {
    let edge = |k: usize, pick: fn(f32, f32) -> f32| {
        corners.iter().map(|c| c[k]).reduce(pick).unwrap_or(0.0)
    };
    let (x, y) = (edge(0, f32::min), edge(1, f32::min));
    [x, y, edge(0, f32::max) - x, edge(1, f32::max) - y]
}
