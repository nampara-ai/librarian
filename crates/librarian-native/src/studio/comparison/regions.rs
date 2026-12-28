//! A summed-area table of differences on the *original*, unregistered
//! raster grid. No resampling, denoising, or similarity threshold. A tiny
//! mark at the edge counts just as it does in the original page comparison.
use super::{PageInput, Rect, region};
use image::RgbImage;
use schemars::JsonSchema;
use serde::Serialize;

type Bounds = [u32; 4];

pub(super) struct Grid {
    pitch: usize,
    totals: Vec<u32>,
    w: u32,
    h: u32,
}

/// A tight extent of changed pixel samples. No changed sample belongs
/// to two locations on the same page pair.
#[derive(Debug, Serialize, JsonSchema)]
pub struct Location {
    /// Both pages have the same grid. Coordinates in raster pixels,
    /// starting at top left, without the right and bottom edges.
    pub pixels: [u32; 4],
    /// Original PDF points on both pages, measured from top left.
    pub bbox: Rect,
    pub changed_pixels: u32,
}

impl Grid {
    pub(super) fn new(a: &RgbImage, b: &RgbImage) -> Self {
        let (w, h) = a.dimensions();
        debug_assert_eq!((w, h), b.dimensions());
        // The comparison renderer caps both dimensions at EDGE.
        let pitch = w as usize + 1;
        let mut totals = vec![0; pitch * (h as usize + 1)];
        for (y, (left, right)) in a.rows().zip(b.rows()).enumerate() {
            let mut n = 0;
            for (x, (p, q)) in left.zip(right).enumerate() {
                let at = y * pitch + x + 1;
                n += u32::from(p != q);
                totals[at + pitch] = totals[at] + n;
            }
        }
        Self {
            w,
            h,
            pitch,
            totals,
        }
    }

    fn count(&self, [left, top, right, bottom]: Bounds) -> u32 {
        let v = |x: u32, y: u32| self.totals[y as usize * self.pitch + x as usize];
        (v(right, bottom) - v(right, top)) - (v(left, bottom) - v(left, top))
    }

    /// Move all four edges to the first changed pixel. The columns
    /// and rows at an occupied edge are kept in full.
    fn tight(&self, mut b: Bounds) -> Option<Bounds> {
        if self.count(b) == 0 {
            return None;
        }
        for axis in 0..2 {
            let span = |i| {
                let mut strip = b;
                strip[axis] = i;
                strip[axis + 2] = i + 1;
                self.count(strip) != 0
            };
            let range = b[axis]..b[axis + 2];
            let start = range.clone().find(|&i| span(i))?;
            let end = range.rev().find(|&i| span(i))?;
            b[axis] = start;
            b[axis + 2] = end + 1;
        }
        Some(b)
    }

    fn split(&self, b: Bounds) -> Option<(u32, Bounds, Bounds)> {
        // Split only across completely unchanged bands. Prefer the widest
        // open space, regardless of how small the changes on either side are.
        let mut best = None;
        let mut widest = 0;
        for axis in [1, 0] {
            let mut next = b[axis];
            for i in b[axis]..b[axis + 2] {
                let mut strip = b;
                strip[axis] = i;
                strip[axis + 2] = i + 1;
                if self.count(strip) == 0 {
                    continue;
                }
                if i - next > widest {
                    widest = i - next;
                    let (mut left, mut right) = (b, b);
                    left[axis + 2] = next;
                    right[axis] = i;
                    best = Some((widest, left, right));
                }
                next = i + 1;
            }
        }
        best
    }

    fn location(&self, p: &PageInput, b: Bounds) -> Location {
        Location {
            pixels: b,
            bbox: region(p, b, self.w, self.h),
            changed_pixels: self.count(b),
        }
    }

    // Only sample centers inside this original source crop count.
    // A mark just outside a picture can share its page extent.
    pub(super) fn inside(&self, p: &PageInput, r: Rect) -> u32 {
        let pixel = |v: f32, edge: f32, n: u32| ((v / edge * n as f32 - 0.5).ceil() as u32).min(n);
        if !r.finite() || r.w <= 0. || r.h <= 0. || p.width <= 0. || p.height <= 0. {
            return 0;
        }
        self.count([
            pixel(r.x, p.width, self.w),
            pixel(r.y, p.height, self.h),
            pixel(r.right(), p.width, self.w),
            pixel(r.bottom(), p.height, self.h),
        ])
    }
    pub(super) fn page(&self, p: &PageInput) -> Option<Location> {
        Some(self.location(p, self.tight([0, 0, self.w, self.h])?))
    }

    pub(super) fn places(&self, p: &PageInput, b: Bounds) -> Vec<Location> {
        let mut leaves = vec![(b, self.split(b))];
        // Bound the report size, never the number of pixels accounted
        // for. A mixed area stays whole after the last split.
        while leaves.len() < 12 {
            let Some((i, (_, a, c))) = leaves
                .iter()
                .enumerate()
                .filter_map(|(i, (_, s))| s.map(|s| (i, s)))
                .max_by_key(|(_, s)| s.0)
            else {
                break;
            };
            let (Some(first), Some(second)) = (self.tight(a), self.tight(c)) else {
                break;
            };
            leaves.swap_remove(i);
            for trimmed in [first, second] {
                leaves.push((trimmed, self.split(trimmed)));
            }
        }
        leaves.sort_unstable_by_key(|(a, _)| (a[1], a[0]));
        leaves
            .into_iter()
            .map(|(b, _)| self.location(p, b))
            .collect()
    }
}
