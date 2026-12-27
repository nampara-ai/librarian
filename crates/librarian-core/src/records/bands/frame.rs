//! Physical evidence for extending a broken internal divider or grouping
//! two description lines. Every referenced word belongs to the table.
use super::{Page, Rect};

pub(super) struct Frame {
    pub edges: Vec<f32>,
    pub extended: bool,
    rows: Vec<f32>,
    pub open: bool,
}

fn sorted(mut positions: Vec<f32>) -> Vec<f32> {
    positions.sort_unstable_by(f32::total_cmp);
    positions.dedup_by(|a, b| (*a - *b).abs() < 0.5);
    positions
}

impl Frame {
    pub fn find(p: &Page, bounds: Rect, em: f32) -> Option<Self> {
        let vertical = |r: &&Rect| r.finite() && r.w.abs() <= 1. && r.y <= bounds.y;
        let cuts = sorted(
            p.rules
                .iter()
                .filter(vertical)
                .filter(|r| r.bottom() >= bounds.bottom())
                .map(Rect::cx)
                .collect(),
        );
        if cuts.first().is_none_or(|x| *x > bounds.x)
            || cuts.last().is_none_or(|x| *x < bounds.right())
        {
            return Self::open_frame(p, bounds, em);
        }
        let left = cuts.partition_point(|&x| x <= bounds.x).checked_sub(1)?;
        let right = cuts.partition_point(|&x| x < bounds.right());
        let full = cuts.get(left..=right)?;
        if !(2..=33).contains(&full.len()) {
            return None;
        }
        let (lo, hi) = (cuts[left], cuts[right]);
        let bars = sorted(
            p.rules
                .iter()
                .filter(|r| r.finite() && r.h.abs() <= 1. && r.x <= lo && r.right() >= hi)
                .map(Rect::cy)
                .collect(),
        );
        let rows = if let Some(top) = bars.partition_point(|&y| y <= bounds.y).checked_sub(1) {
            let base = bars.partition_point(|&y| y < bounds.bottom());
            bars.get(top..=base).unwrap_or_default().to_vec()
        } else {
            vec![]
        };

        // A divider drawn through the heading can end before the last
        // row. Ignoring it can silently merge unrelated amount columns.
        let mut edges = full.to_vec();
        for r in p.rules.iter().filter(vertical) {
            let x = r.cx();
            if x <= lo
                || x >= hi
                || r.bottom() >= bounds.bottom()
                || r.bottom() <= bounds.y
                || full.iter().any(|f| (f - x).abs() < 0.5)
            {
                continue;
            }
            if rows.len() < 3 || r.bottom() < (rows[0] + rows[1]) / 2. {
                return None;
            }
            if edges.len() >= 33 {
                return None;
            }
            edges.push(x);
        }
        let edges = sorted(edges);
        if !(3..=33).contains(&edges.len()) {
            return None;
        }
        // A body-only cut can put two amounts under one heading.
        if p.rules.iter().any(|r| {
            r.finite()
                && r.w.abs() <= 1.
                && r.h >= em
                && r.cx() > lo
                && r.cx() < hi
                && r.y < bounds.bottom()
                && r.bottom() > bounds.y
                && edges.iter().all(|x| (r.cx() - x).abs() >= 0.5)
        }) {
            return None;
        }
        Some(Self {
            extended: edges.len() > full.len(),
            edges,
            rows,
            open: false,
        })
    }

    // Some ledgers omit both exterior rules. Require three lines with
    // matching endpoints enclosing a heading and the entire body. Each
    // internal divider must run from the upper line through the last word.
    fn open_frame(p: &Page, bounds: Rect, em: f32) -> Option<Self> {
        let mut bars = Vec::new();
        for r in &p.rules {
            if r.finite()
                && r.h.abs() <= 1.
                && r.x <= bounds.x
                && r.right() >= bounds.right()
                && r.cy() >= bounds.y - 2. * em
                && r.cy() <= bounds.bottom() + 2. * em
            {
                if bars.len() == 3 {
                    return None;
                }
                bars.push(r);
            }
        }
        bars.sort_unstable_by(|a, b| a.cy().total_cmp(&b.cy()));
        let [a, b, c] = bars[..] else {
            return None;
        };
        let (lo, hi) = (a.x, a.right());
        if [b, c]
            .iter()
            .any(|r| (r.x - lo).abs() > 1. || (r.right() - hi).abs() > 1.)
            || (bounds.y - a.cy()).abs() > 2. * em
            || b.cy() - a.cy() < em
            || c.cy() < bounds.bottom()
        {
            return None;
        }
        let mut edges = vec![lo, hi];
        for r in p.rules.iter().filter(|r| {
            r.finite()
                && r.w.abs() <= 1.
                && r.cx() > lo
                && r.cx() < hi
                && r.bottom() > b.cy()
                && r.y < bounds.bottom()
        }) {
            if r.y > a.cy() + 1. || r.bottom() < bounds.bottom() || edges.len() >= 33 {
                return None;
            }
            edges.push(r.cx());
        }
        let edges = sorted(edges);
        if edges.len() < 4 {
            return None;
        }
        Some(Self {
            edges,
            rows: vec![a.cy(), b.cy(), c.cy()],
            open: true,
            extended: false,
        })
    }

    // A short line over all number columns can separate totals
    // from the detail rows even with a label on the same baseline.
    pub fn footer(&self, p: &Page, bounds: Rect, em: f32) -> Option<f32> {
        let first = self.edges[1];
        let last = *self.edges.last()?;
        let start = self.header_cut().unwrap_or(bounds.y);
        p.rules
            .iter()
            .filter(|r| {
                r.finite()
                    && r.h.abs() <= 1.
                    && (r.x - first).abs() <= 0.25 * em
                    && (r.right() - last).abs() <= 0.25 * em
                    && r.cy() > start
                    && r.cy() < bounds.bottom()
            })
            .map(Rect::cy)
            .min_by(f32::total_cmp)
    }

    pub fn checked_rect(&self, bounds: Rect) -> Rect {
        let mut rect = Rect::from_edges(
            self.edges[0],
            bounds.y,
            self.edges[self.edges.len() - 1],
            bounds.bottom(),
        );
        if self.open || self.extended {
            rect.y = rect.y.min(self.rows[0]);
            rect.h = self.rows[self.rows.len() - 1] - rect.y;
        }
        rect
    }

    pub fn header_cut(&self) -> Option<f32> {
        self.open.then(|| self.rows[1])
    }

    pub fn inside_row(&self, i: usize, rect: Rect) -> bool {
        rect.y >= self.rows[i + 1] && rect.bottom() <= self.rows[i + 2]
    }

    // Require a physically separated heading and repeated
    // right-alignment within each amount strip. One ambiguous amount
    // disqualifies all links on its baseline.
    pub fn validate(
        &self,
        p: &Page,
        headers: &[Vec<u32>],
        columns: &[Vec<u32>],
        crossing: Option<u32>,
    ) -> Option<()> {
        let cut = self.rows[1];
        let word = |i: u32| &p.words[i as usize];
        if headers
            .iter()
            .flatten()
            .any(|&i| word(i).bbox.bottom() > cut)
            || columns.iter().flatten().any(|&i| word(i).bbox.y < cut)
        {
            return None;
        }
        if let Some(i) = crossing {
            let v = word(i);
            if v.bbox.y < cut
                || columns[1..]
                    .iter()
                    .flatten()
                    .any(|&j| (v.baseline - word(j).baseline).abs() < v.size.max(word(j).size))
            {
                return None;
            }
        }
        for col in &columns[1..] {
            if col.len() < 2 {
                return None;
            }
            let first = word(col[0]);
            if col.iter().any(|&i| {
                (word(i).bbox.right() - first.bbox.right()).abs()
                    > 0.35 * first.size.min(word(i).size)
            }) {
                return None;
            }
        }
        Some(())
    }

    // A wrapped label needs printed top and bottom borders for each row.
    // The amount must align with the label's midpoint in the caller.
    pub fn combine(&self, p: &Page, labels: &mut Vec<Vec<u32>>) -> Option<bool> {
        if self.rows.len() < 6 || self.rows.len() >= labels.len() + 2 {
            return Some(false);
        }
        let word = |id: u32| &p.words[id as usize];
        let mut iter = labels.iter().peekable();
        let mut groups = Vec::new();
        for pair in self.rows[1..].windows(2) {
            let mut group = Vec::new();
            let mut count = 0;
            while let Some(line) = iter.next_if(|v| word(v[0]).baseline < pair[1]) {
                if count == 2
                    || line
                        .iter()
                        .any(|&i| word(i).bbox.y < pair[0] || word(i).bbox.bottom() > pair[1])
                {
                    return None;
                }
                if let Some(&id) = group.first() {
                    let (a, b) = (word(id), word(line[0]));
                    let gap = b.baseline - a.baseline;
                    if gap < 0.8 * a.size.min(b.size) || gap > 1.6 * a.size.max(b.size) {
                        return None;
                    }
                }
                group.extend_from_slice(line);
                count += 1;
            }
            let first = word(*group.first()?);
            let last = word(*group.last()?);
            if ((first.baseline + last.baseline - pair[0] - pair[1]) / 2.).abs() > 0.6 * first.size
            {
                return None;
            }
            groups.push(group);
        }
        if iter.next().is_some() {
            return None;
        }
        *labels = groups;
        Some(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_interrupted_heading_must_agree_with_the_body() {
        let bounds = Rect::new(5., 5., 110., 110.);
        let mut page = Page {
            number: 1,
            words: vec![],
            rules: vec![
                Rect::new(0., 0., 0., 120.),
                Rect::new(40., 0., 0., 120.),
                Rect::new(80., 0., 0., 20.),
                Rect::new(120., 0., 0., 120.),
                Rect::new(0., 0., 120., 0.),
                Rect::new(0., 20., 120., 0.),
                Rect::new(0., 120., 120., 0.),
                Rect::new(40., 100., 80., 0.),
            ],
        };
        let frame = Frame::find(&page, bounds, 10.).unwrap();
        assert_eq!(frame.edges, [0., 40., 80., 120.]);
        assert_eq!(frame.footer(&page, bounds, 10.), Some(100.));
        // A body-only separator disagrees with the partial header rule.
        page.rules.push(Rect::new(90., 22., 0., 98.));
        assert!(Frame::find(&page, bounds, 10.).is_none());
    }
}
