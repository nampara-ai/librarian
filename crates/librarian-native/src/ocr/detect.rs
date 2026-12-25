pub type Point = [f32; 2];
pub type Quad = [Point; 4];

#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub ink: f32,
    pub accept: f32,
    pub growth: f32,
}

const MOST: usize = 3000;
const LEAST_SIDE: f32 = 3.0;

struct Frame {
    centre: Point,
    along: Point,
    width: f32,
    height: f32,
}

impl Frame {
    fn corner(&self, across: f32, down: f32) -> Point {
        let [cos, sin] = self.along;
        let (x, y) = (across * self.width / 2.0, down * self.height / 2.0);
        [
            self.centre[0] + x * cos - y * sin,
            self.centre[1] + x * sin + y * cos,
        ]
    }

    fn quad(&self) -> Quad {
        [
            self.corner(-1.0, -1.0),
            self.corner(1.0, -1.0),
            self.corner(1.0, 1.0),
            self.corner(-1.0, 1.0),
        ]
    }

    fn holds(&self, x: f32, y: f32) -> bool {
        let [cos, sin] = self.along;
        let (dx, dy) = (x - self.centre[0], y - self.centre[1]);
        (dx * cos + dy * sin).abs() <= self.width / 2.0 + 0.5
            && (dy * cos - dx * sin).abs() <= self.height / 2.0 + 0.5
    }
}

fn hull(mut points: Vec<Point>) -> Vec<Point> {
    points.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    points.dedup();
    if points.len() < 3 {
        return points;
    }
    let turn = |a: Point, b: Point, c: Point| {
        (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
    };
    let half = |points: &mut dyn Iterator<Item = Point>| {
        let mut chain: Vec<Point> = Vec::new();
        for p in points {
            while let [.., a, b] = chain[..]
                && turn(a, b, p) <= 0.0
            {
                chain.pop();
            }
            chain.push(p);
        }
        chain.pop();
        chain
    };
    let mut ring = half(&mut points.iter().copied());
    ring.extend(half(&mut points.iter().rev().copied()));
    ring
}

fn tightest(ring: &[Point]) -> Option<Frame> {
    (0..ring.len())
        .filter_map(|i| {
            let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
            let (mut cos, mut sin) = (b[0] - a[0], b[1] - a[1]);
            let length = cos.hypot(sin);
            if length <= 0.0 {
                return None;
            }
            (cos, sin) = (cos / length, sin / length);
            if cos.abs() < sin.abs() {
                (cos, sin) = (sin, -cos);
            }
            if cos < 0.0 {
                (cos, sin) = (-cos, -sin);
            }
            let mut span = [f32::MAX, f32::MIN, f32::MAX, f32::MIN];
            for p in ring {
                let (u, v) = (p[0] * cos + p[1] * sin, p[1] * cos - p[0] * sin);
                span = [
                    span[0].min(u),
                    span[1].max(u),
                    span[2].min(v),
                    span[3].max(v),
                ];
            }
            let (u, v) = ((span[0] + span[1]) / 2.0, (span[2] + span[3]) / 2.0);
            Some(Frame {
                centre: [u * cos - v * sin, u * sin + v * cos],
                along: [cos, sin],
                width: span[1] - span[0],
                height: span[3] - span[2],
            })
        })
        .min_by(|a, b| (a.width * a.height).total_cmp(&(b.width * b.height)))
}

pub fn quads(scores: &[f32], width: usize, height: usize, limits: Limits) -> Vec<Quad> {
    let mut seen: Vec<bool> = scores.iter().map(|&s| s <= limits.ink).collect();
    let mut found = Vec::new();
    let mut open = Vec::new();
    for start in 0..scores.len() {
        if seen[start] {
            continue;
        }
        seen[start] = true;
        open.push(start);
        let mut rows: std::collections::BTreeMap<usize, (usize, usize)> = Default::default();
        while let Some(at) = open.pop() {
            let (x, y) = (at % width, at / width);
            let row = rows.entry(y).or_insert((x, x));
            *row = (row.0.min(x), row.1.max(x));
            for ny in y.saturating_sub(1)..=(y + 1).min(height - 1) {
                for nx in x.saturating_sub(1)..=(x + 1).min(width - 1) {
                    let next = ny * width + nx;
                    if !seen[next] {
                        seen[next] = true;
                        open.push(next);
                    }
                }
            }
        }
        let edges = rows
            .iter()
            .flat_map(|(&y, &(l, r))| [[l as f32, y as f32], [r as f32, y as f32]])
            .collect();
        let Some(mut frame) = tightest(&hull(edges)) else {
            continue;
        };
        if frame.width.min(frame.height) < LEAST_SIDE {
            continue;
        }
        let (mut total, mut count) = (0.0, 0);
        let left = rows.values().map(|r| r.0).min().unwrap_or(0);
        let right = rows.values().map(|r| r.1).max().unwrap_or(0);
        for &y in rows.keys() {
            for x in left..=right {
                if frame.holds(x as f32, y as f32) {
                    total += scores[y * width + x];
                    count += 1;
                }
            }
        }
        if total < limits.accept * count as f32 {
            continue;
        }
        let growth =
            limits.growth * frame.width * frame.height / (2.0 * (frame.width + frame.height));
        frame.width += 2.0 * growth;
        frame.height += 2.0 * growth;
        found.push(frame.quad());
        if found.len() == MOST {
            break;
        }
    }
    found
}
