//! The outline of a glyph as filled cells, to compare with what is drawn.
use super::program::Cage;
use ttf_parser::OutlineBuilder;

pub const SIDE: usize = 20;
const STEPS: usize = 5;

type Point = (f32, f32);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Form {
    pub parts: u32,
    pub holes: u32,
}

/// An outline flattened to straight edges, in parts of the type size.
#[derive(Default)]
pub struct Sketch {
    pub edges: Vec<(Point, Point)>,
    start: Point,
    at: Point,
    em: f32,
    /// The distance to the next glyph.
    pub advance: f32,
}

impl Sketch {
    pub fn new(em: f32) -> Self {
        Self {
            em,
            ..Self::default()
        }
    }

    fn line(&mut self, to: Point) {
        self.edges.push((self.at, to));
        self.at = to;
    }

    pub fn cage(&self) -> Option<Cage> {
        let mut cage = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        for (x, y) in self.edges.iter().flat_map(|(a, b)| [*a, *b]) {
            cage = [
                cage[0].min(x),
                cage[1].min(y),
                cage[2].max(x),
                cage[3].max(y),
            ];
        }
        (cage[2] > cage[0] && cage[3] > cage[1]).then_some(cage)
    }

    /// What the reader of shapes looks at: the filled cells and the proportions.
    pub fn features(&self) -> Option<Vec<f32>> {
        let cage = self.cage()?;
        let mut values = self.raster(cage);
        values.iter_mut().for_each(|v| *v = *v * 2.0 - 1.0);
        let [l, b, r, t] = cage;
        let (wide, high) = (r - l, t - b);
        let measures = [
            wide,
            high,
            b,
            t,
            l,
            self.advance - r,
            0.5 * (wide.max(0.01) / high.max(0.01)).ln(),
            (8.0 * b).tanh(),
            (8.0 * (t - 0.6)).tanh(),
            (20.0 * b).tanh(),
            (20.0 * (high - 0.15)).tanh(),
            (20.0 * (wide - 0.15)).tanh(),
        ];
        values.extend(measures.map(|v| 3.0 * v));
        Some(values)
    }

    /// The part of each cell of an area, usually the glyph's own box, that is filled.
    pub fn raster(&self, cage: Cage) -> Vec<f32> {
        self.filled(cage, SIDE)
    }

    fn filled(&self, cage: Cage, side: usize) -> Vec<f32> {
        let n = side as f32;
        let [left, bottom, right, top] = cage;
        let place = |(x, y): Point| {
            (
                (x - left) / (right - left) * n,
                (top - y) / (top - bottom) * n,
            )
        };
        let edges = self.edges.iter().map(|(a, b)| (place(*a), place(*b)));
        fill(edges, side, side)
    }

    /// The bullet that the outline is: a filled disc or square above the line.
    pub fn bullet(&self, cage: Cage) -> Option<char> {
        let [left, low, right, high] = cage;
        let (wide, tall) = (right - left, high - low);
        if low < 0.1 || wide < 0.15 || (wide / tall - 1.0).abs() > 0.08 {
            return None;
        }
        let cells = self.raster(cage);
        let half = SIDE as f32 / 2.0;
        let (mut disc, mut square) = (0.0, 0.0);
        for (at, cell) in cells.iter().enumerate() {
            let from = |step: usize| step as f32 + 0.5 - half;
            let inside = half - from(at % SIDE).hypot(from(at / SIDE)) + 0.5;
            disc += (cell - inside.clamp(0.0, 1.0)).abs();
            square += 1.0 - cell;
        }
        let few = 0.03 * cells.len() as f32;
        match () {
            () if disc < few => Some('•'),
            () if square < few => Some('▪'),
            () => None,
        }
    }

    /// How many strokes stand side by side in the lower half, above the feet.
    pub fn strokes(&self, cage: Cage) -> usize {
        const FINE: usize = 64;
        let cells = self.filled(cage, FINE);
        let rows = cells
            .chunks_exact(FINE)
            .skip(FINE * 11 / 20)
            .take(FINE * 3 / 10);
        let runs = rows.map(|row| row.chunk_by(|a, b| (*a > 0.4) == (*b > 0.4)));
        let mut counts: Vec<usize> = runs
            .map(|runs| runs.filter(|run| run[0] > 0.4).count())
            .collect();
        counts.sort_unstable();
        counts[counts.len() / 2]
    }

    /// The number of separate parts of the glyph and of the holes it encloses.
    pub fn form(&self, cage: Cage) -> Form {
        const FINE: usize = 64;
        const WIDE: usize = FINE + 2;
        let mut ink = vec![false; WIDE * WIDE];
        for (at, cell) in self.filled(cage, FINE).into_iter().enumerate() {
            ink[(at / FINE + 1) * WIDE + at % FINE + 1] = cell > 0.4;
        }
        let mut seen = vec![false; WIDE * WIDE];
        let (mut parts, mut grounds) = (0, 0);
        let mut open = Vec::new();
        for start in 0..ink.len() {
            if std::mem::replace(&mut seen[start], true) {
                continue;
            }
            open.push(start);
            let mut size = 0;
            while let Some(at) = open.pop() {
                size += 1;
                let (row, column) = (at / WIDE, at % WIDE);
                for y in row.saturating_sub(1)..(row + 2).min(WIDE) {
                    for x in column.saturating_sub(1)..(column + 2).min(WIDE) {
                        let next = y * WIDE + x;
                        // Ink also touches at the corners, the ground does not.
                        let beside = ink[start] || y == row || x == column;
                        if beside && !seen[next] && ink[next] == ink[start] {
                            seen[next] = true;
                            open.push(next);
                        }
                    }
                }
            }
            if size >= 4 {
                *if ink[start] { &mut parts } else { &mut grounds } += 1;
            }
        }
        Form {
            parts,
            holes: grounds - 1,
        }
    }
}

/// An area with some of the ground around it, against which the ink stands out.
pub fn grown(cage: Cage) -> Cage {
    const MARGIN: f32 = 0.1;
    let [left, bottom, right, top] = cage;
    let (wide, high) = (MARGIN * (right - left), MARGIN * (top - bottom));
    [left - wide, bottom - high, right + wide, top + high]
}

/// Mean, spread and common spread of two sets of cells.
fn compare(own: &[f32], drawn: &[f32]) -> [f32; 5] {
    let count = own.len() as f32;
    let middle = |cells: &[f32]| cells.iter().sum::<f32>() / count;
    let (a, b) = (middle(own), middle(drawn));
    let (mut first, mut second, mut both) = (0.0, 0.0, 0.0);
    for (x, y) in own.iter().zip(drawn) {
        both += (x - a) * (y - b);
        first += (x - a).powi(2);
        second += (y - b).powi(2);
    }
    [a, b, first, second, both]
}

/// How far the page has to match an outline to show that glyph and nothing else,
/// such as a scan that covers the text.
pub const SURE: f32 = 0.9;

/// How far an outline agrees with the drawn cells, up to 1. The type may be
/// lighter or darker than the ground.
pub fn likeness(own: &[f32], drawn: &[f32]) -> f32 {
    let [_, _, first, second, both] = compare(own, drawn);
    match first > 0.0 && second > 0.0 {
        true => both.abs() / (first * second).sqrt(),
        false => 0.0,
    }
}

/// Where the drawn cells lie between two outlines: at 0 for the other one and at
/// 1 for the own one. Nothing for outlines that hardly differ.
fn leaning(own: &[f32], other: &[f32], drawn: &[f32]) -> Option<f32> {
    /// The least difference of two outlines, in whole cells.
    const FAINT: f32 = 3.0;
    let [a, b, first, _, both] = compare(own, drawn);
    let slope = both / first;
    let (mut toward, mut apart) = (0.0, 0.0);
    for ((x, y), z) in own.iter().zip(other).zip(drawn) {
        let ink = (z - b) / slope + a;
        toward += (ink - y) * (x - y);
        apart += (x - y).powi(2);
    }
    (apart >= FAINT).then(|| toward / apart)
}

/// Which of several outlines is drawn, if it is clearly one.
pub fn shown(
    outlines: &[Vec<f32>],
    drawn: &[f32],
    same: impl Fn(usize, usize) -> bool,
) -> Option<(usize, f32)> {
    const ALIKE: f32 = 0.6;
    const CLEAR: f32 = 0.75;
    let fits: Vec<f32> = outlines.iter().map(|own| likeness(own, drawn)).collect();
    let best = (0..fits.len()).max_by(|a, b| fits[*a].total_cmp(&fits[*b]))?;
    let clear = |other: usize| {
        same(best, other)
            || leaning(&outlines[best], &outlines[other], drawn).is_some_and(|l| l >= CLEAR)
    };
    let clear = fits[best] > ALIKE && (0..fits.len()).all(|other| other == best || clear(other));
    clear.then_some((best, fits[best]))
}

/// The part of each cell that closed lines of edges fill, from the top row down.
pub fn fill(edges: impl Iterator<Item = (Point, Point)>, wide: usize, high: usize) -> Vec<f32> {
    let across = wide + 1;
    let n = wide as f32;
    let mut area = vec![0.0_f32; across * high + 2];
    for (from, to) in edges {
        let (mut a, mut b, mut turn) = (from, to, 1.0);
        if a.1 == b.1 {
            continue;
        }
        if a.1 > b.1 {
            (a, b, turn) = (b, a, -1.0);
        }
        let slope = (b.0 - a.0) / (b.1 - a.1);
        for row in a.1.max(0.0) as usize..(b.1.ceil() as usize).min(high) {
            let (upper, lower) = (a.1.max(row as f32), b.1.min(row as f32 + 1.0));
            if lower <= upper {
                continue;
            }
            let one = (a.0 + (upper - a.1) * slope).clamp(0.0, n);
            let two = (a.0 + (lower - a.1) * slope).clamp(0.0, n);
            let (x0, x1) = (one.min(two), one.max(two));
            let height = turn * (lower - upper);
            let first = (x0 as usize).min(wide - 1);
            let last = (x1.ceil() as usize).max(first + 1);
            // Each cell right of the edge gains the share the edge leaves it.
            let mut before = 0.0;
            for cell in first..=last {
                let gained = share(x0, x1, cell as f32 + 1.0);
                area[row * across + cell] += height * (gained - before);
                before = gained;
            }
        }
    }
    let mut cells = Vec::with_capacity(wide * high);
    for row in area.chunks_exact(across).take(high) {
        let mut sum = 0.0;
        for value in &row[..wide] {
            sum += value;
            cells.push(sum.abs().min(1.0));
        }
    }
    cells
}

/// The filled part of the cell that ends at `end`, for an edge that runs evenly
/// from `x0` to `x1` with the filled side on its right.
fn share(x0: f32, x1: f32, end: f32) -> f32 {
    let begin = end - 1.0;
    let part = |x: f32| {
        // The integral of (end - x) held between 0 and 1.
        if x <= begin {
            x - begin
        } else if x >= end {
            0.5
        } else {
            let left = end - x;
            0.5 - 0.5 * left * left
        }
    };
    if x1 - x0 < 1e-6 {
        (end - x0).clamp(0.0, 1.0)
    } else {
        ((part(x1) - part(x0)) / (x1 - x0)).clamp(0.0, 1.0)
    }
}

impl OutlineBuilder for Sketch {
    fn move_to(&mut self, x: f32, y: f32) {
        self.close();
        self.start = (x / self.em, y / self.em);
        self.at = self.start;
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.line((x / self.em, y / self.em));
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let (a, b, c) = (
            self.at,
            (x1 / self.em, y1 / self.em),
            (x / self.em, y / self.em),
        );
        for step in 1..=STEPS {
            let t = step as f32 / STEPS as f32;
            let u = 1.0 - t;
            let at = |a: f32, b: f32, c: f32| u * u * a + 2.0 * u * t * b + t * t * c;
            self.line((at(a.0, b.0, c.0), at(a.1, b.1, c.1)));
        }
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let a = self.at;
        let [b, c, d] = [(x1, y1), (x2, y2), (x, y)].map(|(x, y)| (x / self.em, y / self.em));
        for step in 1..=STEPS {
            let t = step as f32 / STEPS as f32;
            let u = 1.0 - t;
            let at = |a: f32, b: f32, c: f32, d: f32| {
                u * u * u * a + 3.0 * u * u * t * b + 3.0 * u * t * t * c + t * t * t * d
            };
            self.line((at(a.0, b.0, c.0, d.0), at(a.1, b.1, c.1, d.1)));
        }
    }
    fn close(&mut self) {
        if self.at != self.start {
            self.line(self.start);
        }
    }
}

#[test]
fn a_disc_and_a_square_above_the_line_are_bullets() {
    let drawn = |corners: usize, low: f32| {
        let mut sketch = Sketch::new(1.0);
        for at in 0..corners {
            let turn = (at as f32 + 0.5) / corners as f32 * std::f32::consts::TAU;
            let reach = 0.2 / (std::f32::consts::PI / corners as f32).cos();
            let (x, y) = (0.2 + reach * turn.cos(), low + 0.2 + reach * turn.sin());
            match at {
                0 => sketch.move_to(x, y),
                _ => sketch.line_to(x, y),
            }
        }
        sketch.close();
        sketch.bullet([0.0, low, 0.4, low + 0.4])
    };
    assert_eq!((drawn(48, 0.2), drawn(4, 0.2)), (Some('•'), Some('▪')));
    assert_eq!((drawn(48, 0.0), drawn(8, 0.2)), (None, None));
}
