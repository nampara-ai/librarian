#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Area {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Area {
    fn low(&self, across: bool) -> f64 {
        if across { self.x } else { self.y }
    }

    fn high(&self, across: bool) -> f64 {
        if across {
            self.x + self.w
        } else {
            self.y + self.h
        }
    }
}

fn widest(areas: &[Area], items: &[usize], across: bool) -> Option<(f64, f64)> {
    let mut sorted: Vec<&Area> = items.iter().map(|at| &areas[*at]).collect();
    sorted.sort_by(|a, b| a.low(across).total_cmp(&b.low(across)));
    let mut reach = f64::NEG_INFINITY;
    let mut best: Option<(f64, f64)> = None;
    for area in sorted {
        let trim = (area.high(across) - area.low(across)) * 0.05;
        let gap = area.low(across) + trim - reach;
        if reach.is_finite() && gap > 0.0 && best.is_none_or(|(widest, _)| gap > widest) {
            best = Some((gap, reach + gap / 2.0));
        }
        reach = reach.max(area.high(across) - trim);
    }
    best
}

fn split(areas: &[Area], mut items: Vec<usize>, out: &mut Vec<usize>) {
    if items.len() < 2 {
        out.append(&mut items);
        return;
    }
    let (down, side) = (widest(areas, &items, false), widest(areas, &items, true));
    let across = match (down, side) {
        (Some((down, _)), Some((side, _))) => side > down,
        (None, Some(_)) => true,
        _ => false,
    };
    let Some((_, cut)) = (if across { side } else { down }) else {
        items.sort_by(|a, b| {
            let (a, b) = (&areas[*a], &areas[*b]);
            a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x))
        });
        out.append(&mut items);
        return;
    };
    let middle = |at: &usize| (areas[*at].low(across) + areas[*at].high(across)) / 2.0;
    let (first, second): (Vec<usize>, Vec<usize>) =
        items.into_iter().partition(|at| middle(at) < cut);
    split(areas, first, out);
    split(areas, second, out);
}

pub fn reading(areas: &[Area]) -> Vec<usize> {
    let mut out = Vec::with_capacity(areas.len());
    split(areas, (0..areas.len()).collect(), &mut out);
    out
}
