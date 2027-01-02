//! What a page shows, without reference to the file it came from: words and
//! shapes in points with a top-left origin, in the order they were painted.
use serde::{Deserialize, Serialize};

pub type Ink = [u8; 3];

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Frame {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

impl Frame {
    pub fn new(x0: f32, y0: f32, x1: f32, y1: f32) -> Self {
        Self { x0, y0, x1, y1 }
    }

    /// The smallest frame around the points. `None` without points.
    pub fn around(points: impl Iterator<Item = (f32, f32)>) -> Option<Self> {
        points.fold(None, |frame: Option<Self>, (x, y)| {
            Some(match frame {
                None => Self::new(x, y, x, y),
                Some(f) => Self::new(f.x0.min(x), f.y0.min(y), f.x1.max(x), f.y1.max(y)),
            })
        })
    }

    pub fn w(&self) -> f32 {
        self.x1 - self.x0
    }
    pub fn h(&self) -> f32 {
        self.y1 - self.y0
    }
    pub fn cx(&self) -> f32 {
        (self.x0 + self.x1) / 2.0
    }
    pub fn cy(&self) -> f32 {
        (self.y0 + self.y1) / 2.0
    }
    pub fn area(&self) -> f32 {
        self.w().max(0.0) * self.h().max(0.0)
    }
    pub fn grow(&self, by: f32) -> Self {
        Self::new(self.x0 - by, self.y0 - by, self.x1 + by, self.y1 + by)
    }
    pub fn union(&self, o: &Self) -> Self {
        Self::new(
            self.x0.min(o.x0),
            self.y0.min(o.y0),
            self.x1.max(o.x1),
            self.y1.max(o.y1),
        )
    }
    pub fn meet(&self, o: &Self) -> Self {
        Self::new(
            self.x0.max(o.x0),
            self.y0.max(o.y0),
            self.x1.min(o.x1),
            self.y1.min(o.y1),
        )
    }
    pub fn holds(&self, x: f32, y: f32) -> bool {
        x >= self.x0 && x <= self.x1 && y >= self.y0 && y <= self.y1
    }
    pub fn contains(&self, o: &Self) -> bool {
        o.x0 >= self.x0 && o.x1 <= self.x1 && o.y0 >= self.y0 && o.y1 <= self.y1
    }
    pub fn touches(&self, o: &Self) -> bool {
        self.x0 <= o.x1 && o.x0 <= self.x1 && self.y0 <= o.y1 && o.y0 <= self.y1
    }
    /// The distance between two frames along each axis; 0 where they overlap.
    pub fn gap(&self, o: &Self) -> (f32, f32) {
        (
            (o.x0 - self.x1).max(self.x0 - o.x1).max(0.0),
            (o.y0 - self.y1).max(self.y0 - o.y1).max(0.0),
        )
    }
    /// The frame mirrored on the diagonal: rows become columns.
    pub fn flip(&self) -> Self {
        Self::new(self.y0, self.x0, self.y1, self.x1)
    }
    pub fn finite(&self) -> bool {
        self.x0.is_finite() && self.y0.is_finite() && self.x1.is_finite() && self.y1.is_finite()
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Word {
    /// The number the front end uses for this word.
    pub id: u32,
    pub text: String,
    pub frame: Frame,
    /// Degrees clockwise from upright text.
    #[serde(default)]
    pub angle: f32,
    /// Height of the baseline, where the front end knows it. Digits of an old
    /// style face differ in height, and only their baseline is common.
    #[serde(default)]
    pub base: Option<f32>,
    pub size: f32,
    #[serde(default)]
    pub bold: bool,
    #[serde(default)]
    pub ink: Option<Ink>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Dot {
    pub x: f32,
    pub y: f32,
    /// False for a point added to flatten a curve.
    pub node: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Run {
    pub dots: Vec<Dot>,
    pub closed: bool,
}

impl Run {
    /// Four straight edges through all four corners of the supplied frame.
    pub fn is_rectangle(&self, f: Frame) -> bool {
        if !(4..=5).contains(&self.dots.len())
            || !self.dots.iter().all(|p| p.node)
            || f.w() <= 0.02
            || f.h() <= 0.02
        {
            return false;
        }
        let first = self.dots[0];
        if self.dots.len() == 5 && self.dots[4] != first {
            return false;
        }
        let mut corners = 0u8;
        let mut last = self.dots[3];
        for p in &self.dots[..4] {
            if ((p.x - last.x).abs() < 0.01) == ((p.y - last.y).abs() < 0.01) {
                return false;
            }
            last = *p;
            let x = (p.x - f.x0).abs() < 0.01;
            let y = (p.y - f.y0).abs() < 0.01;
            if !x && (p.x - f.x1).abs() >= 0.01 || !y && (p.y - f.y1).abs() >= 0.01 {
                return false;
            }
            corners |= 1 << ((x as u8) + 2 * (y as u8));
        }
        corners == 15
    }
}

/// One painted path.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Shape {
    pub runs: Vec<Run>,
    #[serde(default)]
    pub fill: Option<Ink>,
    #[serde(default)]
    pub stroke: Option<Ink>,
    /// Line width in page points.
    #[serde(default)]
    pub width: f32,
    /// Lengths of dashes and gaps in page points; empty for a solid line.
    #[serde(default)]
    pub dash: Vec<f32>,
    /// The window through which the path is seen.
    #[serde(default)]
    pub clip: Option<Frame>,
    /// What lies below can be seen through the filling.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub sheer: bool,
    /// Followed in a picture: the vertices are steps on the way, not data.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub traced: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Scene {
    pub width: f32,
    pub height: f32,
    pub words: Vec<Word>,
    pub shapes: Vec<Shape>,
    #[serde(default)]
    pub images: Vec<Frame>,
}

impl Scene {
    pub(crate) fn reading_rotation(&self) -> u16 {
        let near =
            |angle: f32, to: f32| ((angle - to + 180.0).rem_euclid(360.0) - 180.0).abs() < 8.0;
        let count = |to: f32| {
            let words = self.words.iter().filter(|w| near(w.angle, to));
            words.map(|w| w.text.chars().count()).sum::<usize>()
        };
        let all: usize = self.words.iter().map(|w| w.text.chars().count()).sum();
        let up = [270.0, 90.0].map(count);
        let upwards = up[0] > up[1];
        if all == 0 || up[0].max(up[1]) * 10 < all * 6 || self.words.len() < 6 {
            return 0;
        }
        if upwards { 90 } else { 270 }
    }

    /// The page turned so that its text is upright, where nearly all of it runs
    /// upwards or downwards, and the way back for frames.
    pub fn upright(&self) -> Option<(Scene, impl Fn(&Frame) -> Frame + use<>)> {
        let upwards = match self.reading_rotation() {
            0 => return None,
            angle => angle == 90,
        };
        let (width, height) = (self.width, self.height);
        let turn = move |x: f32, y: f32| match upwards {
            true => (height - y, x),
            false => (y, width - x),
        };
        let back = move |x: f32, y: f32| match upwards {
            true => (y, height - x),
            false => (width - y, x),
        };
        let frame = |f: &Frame, by: &dyn Fn(f32, f32) -> (f32, f32)| {
            let corners = [by(f.x0, f.y0), by(f.x1, f.y1)];
            Frame::around(corners.into_iter()).unwrap_or(*f)
        };
        let mut out = self.clone();
        (out.width, out.height) = (height, width);
        for word in &mut out.words {
            word.frame = frame(&word.frame, &turn);
            word.angle = (word.angle + if upwards { 90.0 } else { -90.0 }).rem_euclid(360.0);
            word.base = None;
        }
        for shape in &mut out.shapes {
            for dot in shape.runs.iter_mut().flat_map(|r| &mut r.dots) {
                (dot.x, dot.y) = turn(dot.x, dot.y);
            }
            shape.clip = shape.clip.map(|c| frame(&c, &turn));
        }
        for image in &mut out.images {
            *image = frame(image, &turn);
        }
        let around = move |f: &Frame| {
            let corners = [back(f.x0, f.y0), back(f.x1, f.y1)];
            Frame::around(corners.into_iter()).unwrap_or(*f)
        };
        Some((out, around))
    }

    /// Points of all shapes, a measure of their size in memory.
    pub fn points(&self) -> usize {
        let runs = self.shapes.iter().flat_map(|s| &s.runs);
        runs.map(|r| r.dots.len()).sum()
    }
}
