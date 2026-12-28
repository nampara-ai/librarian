//! Table grids recovered from lines drawn in the file. Where an author drew a
//! grid, cell boundaries are a fact of the file, not an inference.
use super::geom::{cluster, median, merge_intervals};
use super::{PageInput, Rect};

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct GridCell {
    pub row: u32,
    pub col: u32,
    pub rowspan: u32,
    pub colspan: u32,
    pub rect: Rect,
}

#[derive(Debug, Clone)]
pub(crate) struct Grid {
    pub bbox: Rect,
    pub rows: u32,
    pub cols: u32,
    pub cells: Vec<GridCell>,
    /// The grid has no interior vertical lines: columns must come from text.
    pub rows_only: bool,
    pub ambiguous: bool,
    pub row_edges: Vec<f32>,
    /// Implied borders that may cross the blank stub beside a group heading.
    /// Only a verified record reader may rely on those extra edges.
    pub with_implied_edges: Option<Box<Grid>>,
}

/// One merged straight line: fixed coordinate plus an extent on the other axis.
#[derive(Debug, Clone, Copy)]
struct Stroke {
    drawn: bool,
    at: f32,
    from: f32,
    to: f32,
}

const SNAP: f32 = 2.5;

/// Merged strokes plus the interior points where they were drawn in separate
/// pieces. Borders drawn one cell at a time break exactly at cell corners.
fn strokes(rules: &[Rect], horizontal: bool) -> (Vec<Stroke>, Vec<(f32, f32)>) {
    let mut raw: Vec<Stroke> = rules
        .iter()
        .filter(|r| r.finite())
        .filter_map(|r| {
            if horizontal && r.h <= 1.5 && r.w >= 1.0 {
                Some(Stroke {
                    drawn: true,
                    at: r.cy(),
                    from: r.x,
                    to: r.right(),
                })
            } else if !horizontal && r.w <= 1.5 && r.h >= 1.0 {
                Some(Stroke {
                    drawn: true,
                    at: r.cx(),
                    from: r.y,
                    to: r.bottom(),
                })
            } else {
                None
            }
        })
        .collect();
    raw.sort_by(|a, b| a.at.total_cmp(&b.at));
    let mut merged = Vec::new();
    let mut breaks = Vec::new();
    let mut start = 0;
    while start < raw.len() {
        let mut end = start + 1;
        while end < raw.len() && raw[end].at - raw[end - 1].at <= 1.2 {
            end += 1;
        }
        let at = raw[start..end].iter().map(|s| s.at).sum::<f32>() / (end - start) as f32;
        let first = merged.len();
        for (from, to) in merge_intervals(
            raw[start..end].iter().map(|s| (s.from, s.to)).collect(),
            SNAP,
        ) {
            if to - from < 6.0 {
                continue;
            }
            merged.push(Stroke {
                at,
                from,
                to,
                drawn: true,
            });
        }
        // Spans are ordered and disjoint. Only the first span ending past
        // an endpoint can contain it. Keep repeated endpoints for implied().
        let spans = &merged[first..];
        for piece in &raw[start..end] {
            for point in [piece.from, piece.to] {
                let i = spans.partition_point(|s| s.to <= point);
                if let Some(s) = spans.get(i)
                    && point > s.from + 2.0
                    && point < s.to - 2.0
                {
                    breaks.push((at, point));
                }
            }
        }
        start = end;
    }
    (merged, breaks)
}

/// Positions where at least two parallel strokes break: implied crossing edges.
/// `own` are the strokes that break, `across` the real strokes that cross them.
fn implied(breaks: &[(f32, f32)], own: &[Stroke], across: &[Stroke]) -> Vec<(f32, f32, f32)> {
    // (position, lowest supporting stroke, highest supporting stroke)
    let mut sorted: Vec<(f32, f32)> = breaks.to_vec();
    sorted.sort_by(|a, b| a.1.total_cmp(&b.1));
    let mut out = Vec::new();
    let mut start = 0;
    while start < sorted.len() {
        let mut end = start + 1;
        while end < sorted.len() && sorted[end].1 - sorted[end - 1].1 <= 1.5 {
            end += 1;
        }
        let group = &sorted[start..end];
        let position = group.iter().map(|g| g.1).sum::<f32>() / group.len() as f32;
        // Each supporter is the stroke that breaks here.
        let supporters: Vec<Stroke> = cluster(group.iter().map(|g| g.0).collect(), 1.5)
            .into_iter()
            .filter_map(|(at, _)| {
                own.iter()
                    .find(|s| (s.at - at).abs() <= 1.5 && s.from < position && s.to > position)
                    .copied()
            })
            .collect();
        // Two borders belong to one grid when a drawn line crosses both, or
        // when they run side by side over the same extent. Anything else is
        // a neighbouring table or drawing that happens to break at this point.
        let mut gaps: Vec<f32> = supporters.windows(2).map(|w| w[1].at - w[0].at).collect();
        let limit = (2.5 * median(&mut gaps)).max(40.0);
        let joined = |a: &Stroke, b: &Stroke| {
            let crossed = across.iter().any(|c| {
                c.from <= a.at + SNAP
                    && c.to >= b.at - SNAP
                    && c.at >= a.from.max(b.from) - SNAP
                    && c.at <= a.to.min(b.to) + SNAP
            });
            let together = (a.from - b.from).abs() <= 2.0 * SNAP
                && (a.to - b.to).abs() <= 2.0 * SNAP
                && b.at - a.at <= limit;
            if crossed || !together {
                return crossed;
            }
            let at_edge = |v: &&Stroke| (v.at - position).abs() <= SNAP;
            let ends = across
                .iter()
                .filter(at_edge)
                .any(|v| (v.to - a.at).abs() <= SNAP && v.from < a.at - SNAP);
            let begins = across
                .iter()
                .filter(at_edge)
                .any(|v| (v.from - b.at).abs() <= SNAP && v.to > b.at + SNAP);
            !(ends && begins)
        };
        let mut run_start = 0;
        for index in 1..=supporters.len() {
            let ends =
                index == supporters.len() || !joined(&supporters[index - 1], &supporters[index]);
            if ends {
                if index - run_start >= 2 {
                    out.push((position, supporters[run_start].at, supporters[index - 1].at));
                }
                run_start = index;
            }
        }
        start = end;
    }
    out
}

fn find(parent: &mut [usize], mut node: usize) -> usize {
    while parent[node] != node {
        parent[node] = parent[parent[node]];
        node = parent[node];
    }
    node
}

fn covered(strokes: &[Stroke], at: f32, from: f32, to: f32) -> bool {
    let need = (to - from) * 0.6;
    let mut have = 0.0;
    for stroke in strokes.iter().filter(|s| (s.at - at).abs() <= SNAP + 0.5) {
        have += (stroke.to.min(to) - stroke.from.max(from)).max(0.0);
    }
    have >= need
}

/// Snap sorted coordinates so double borders collapse into one edge.
fn edges(values: Vec<f32>) -> Vec<f32> {
    cluster(values, SNAP + 0.5)
        .into_iter()
        .map(|(mean, _)| mean)
        .collect()
}

/// Clustering endpoints from both sides of a short joint can split one
/// horizontal rule into two tracks. Both would then borrow the same ink in
/// separators(). Give that ink one coordinate only when the two tracks
/// straddle a unique physical rule and the interval is empty.
fn reconcile_joints(
    ys: &mut Vec<f32>,
    hs: &[Stroke],
    words: &[super::Word],
    left: f32,
    right: f32,
) {
    // A header above a borderless body also has short endpoints.
    // Join only between two independently drawn neighboring rows.
    let anchored = |y: f32| hs.iter().any(|s| s.drawn && (s.at - y).abs() <= SNAP);
    let mut i = 2;
    while i + 1 < ys.len() {
        let (a, b) = (ys[i - 1], ys[i]);
        if b - a <= 2. * SNAP {
            let mut nearby = hs
                .iter()
                .filter(|s| s.drawn && s.at >= a - SNAP && s.at <= b + SNAP);
            if let Some(line) = nearby.next()
                && line.at > a
                && line.at < b
                && line.at - a <= SNAP
                && b - line.at <= SNAP
                && nearby.next().is_none()
                && anchored(ys[i - 2])
                && anchored(ys[i + 1])
                && !words.iter().any(|w| {
                    let r = w.bbox;
                    // A label spanning both rows outside the drawn portion
                    // of a partial rule occupies neither proposed track.
                    r.cx() >= left
                        && r.cx() <= right
                        && r.cy() >= a
                        && r.cy() <= b
                        && !(r.y < a
                            && r.bottom() > b
                            && (r.right() <= line.from || r.x >= line.to))
                })
            {
                ys[i - 1] = line.at;
                ys.remove(i);
                continue;
            }
        }
        i += 1;
    }
}

/// A component includes drawn strokes first, then implied crossings. Some
/// dividers are drawn one piece per cell. Register a row at a new height
/// only if both physical dividers restart there. An overlay on an existing
/// bar or divider is neither extra support nor a reason to reject the grid.
fn body_tracks(
    hs: &[Stroke],
    vs: &[Stroke],
    breaks: &[(f32, f32)],
) -> Option<(Vec<Stroke>, [Stroke; 2])> {
    let [a, b] = vs[..vs.partition_point(|s| s.drawn)] else {
        return None;
    };
    let pair = [a, b];
    if vs[2..].iter().any(|v| {
        !pair
            .iter()
            .any(|p| (p.at - v.at).abs() <= SNAP && v.from >= p.from - SNAP && v.to <= p.to + SNAP)
    }) {
        return None;
    }
    let drawn = &hs[..hs.partition_point(|s| s.drawn)];
    if drawn.len() < 2 {
        return None;
    }
    let mut rows = drawn.to_vec();
    let top = rows[0];
    let bottom = rows[rows.len() - 1];
    for y in edges(hs[drawn.len()..].iter().map(|h| h.at).collect()) {
        if drawn.iter().any(|h| (h.at - y).abs() <= SNAP) {
            continue;
        }
        if y <= top.at
            || y >= bottom.at
            || !pair.iter().all(|v| {
                breaks
                    .iter()
                    .any(|&(x, end)| x == v.at && (end - y).abs() <= 1.5)
            })
        {
            return None;
        }
        rows.push(Stroke {
            at: y,
            drawn: false,
            ..top
        });
    }
    rows.sort_by(|a, b| a.at.total_cmp(&b.at));
    (rows.len() >= 3).then_some((rows, pair))
}

/// Two common ends alone could just be a box. Require two interior dividers
/// through a populated three-column body, then assess each open band alone.
fn open_ends(
    page: &PageInput,
    captions: &[(Rect, bool)],
    hs: &[Stroke],
    vs: &[Stroke],
    left: f32,
    right: f32,
) -> [Option<f32>; 2] {
    let none = [None; 2];
    let [a, b] = vs else { return none };
    // Physical strokes retain coordinate order within a component.
    let xs = [left, a.at, b.at, right];
    let top = hs[0].at;
    let bottom = hs[hs.len() - 1].at;
    if xs.windows(2).any(|x| x[1] - x[0] <= 2.0 * SNAP)
        || vs
            .iter()
            .any(|v| v.from > top + SNAP || v.to < bottom - SNAP)
        || hs
            .iter()
            .any(|h| h.from > left + SNAP || h.to < right - SNAP)
        || hs.windows(2).any(|h| h[1].at - h[0].at <= 6.0)
    {
        return none;
    }
    let mut heights: Vec<_> = hs.windows(2).map(|h| h[1].at - h[0].at).collect();
    let typical = median(&mut heights);
    let candidate = |p: f32, q: f32, edge: f32, direction: f32| {
        let end = (p + q) * 0.5;
        ((p - q).abs() <= SNAP
            && (p - edge) * direction > 6.0
            && (q - edge) * direction > 6.0
            && (end - edge).abs() <= 3.0 * typical)
            .then_some(end)
    };
    let above = candidate(a.from, b.from, top, -1.0);
    let below = candidate(a.to, b.to, bottom, 1.0);
    if above.is_none() && below.is_none() {
        return none;
    }

    let words = || {
        page.words
            .iter()
            .filter(|w| w.excluded.is_none() && w.bbox.finite() && !w.text.trim().is_empty())
    };
    let column = |r: Rect| usize::from(r.cx() >= a.at) + usize::from(r.cx() >= b.at);
    let fits = |r: Rect, c: usize| r.x >= xs[c] - SNAP && r.right() <= xs[c + 1] + SNAP;
    let mut body = vec![0u8; hs.len() - 1];
    for w in words() {
        let r = w.bbox;
        if r.cy() <= top || r.cy() >= bottom || r.cx() < left || r.cx() > right {
            continue;
        }
        let c = column(r);
        if fits(r, c) && w.text.chars().any(char::is_alphanumeric) {
            let row = hs.partition_point(|h| h.at <= r.cy()) - 1;
            body[row] |= 1 << c;
        }
    }
    if body.iter().filter(|mask| mask.count_ones() >= 2).count() < 2
        || body.iter().fold(0u8, |all, &mask| all | mask) != 0b111
    {
        return none;
    }

    let aligned = |start: f32, stop: f32, header: bool| {
        if captions
            .iter()
            .any(|(r, _)| r.x < right && r.right() > left && r.y < stop && r.bottom() > start)
        {
            return false;
        }
        // Compare vertical spans, not individual baselines: a wrapped label
        // can straddle the line occupied by its single-line neighbours.
        let mut spans = [(f32::MAX, f32::MIN); 3];
        let mut ink = Vec::new();
        let mut labels = 0u8;
        let mut occupied = 0u8;
        let mut numeric = false;
        for w in words() {
            let r = w.bbox;
            if r.cy() < start || r.cy() >= stop || r.cx() < left || r.cx() > right {
                continue;
            }
            let c = column(r);
            if !fits(r, c) || r.y < start - SNAP || r.bottom() > stop + SNAP {
                return false;
            }
            ink.push((r.y, r.bottom()));
            spans[c].0 = spans[c].0.min(r.y);
            spans[c].1 = spans[c].1.max(r.bottom());
            occupied |= 1 << c;
            if w.text.chars().any(char::is_alphabetic) {
                labels |= 1 << c;
            }
            numeric |= c == 2 && w.text.chars().any(char::is_numeric);
        }
        let first = if header {
            if labels != 0b111 {
                return false;
            }
            0
        } else {
            if occupied != 0b110 || labels & 0b010 == 0 || !numeric {
                return false;
            }
            1
        };
        let latest = spans[first..].iter().map(|s| s.0).fold(start, f32::max);
        let earliest = spans[first..].iter().map(|s| s.1).fold(stop, f32::min);
        // Do not bridge a whole empty body row to reach distant text.
        latest < earliest
            && merge_intervals(ink, typical).len() == 1
            && spans[first..]
                .iter()
                .all(|&(y, end)| y - start < typical && stop - end < typical)
    };
    [
        above.filter(|&y| aligned(y, top, true)),
        below.filter(|&y| aligned(bottom, y, false)),
    ]
}

pub(crate) fn grids(page: &PageInput, captions: &[(Rect, bool)]) -> Vec<Grid> {
    let (mut horizontal, h_breaks) = strokes(&page.rules, true);
    let (mut vertical, v_breaks) = strokes(&page.rules, false);
    if horizontal.len() + vertical.len() > 4000 {
        return Vec::new();
    }
    // Vertical borders that break at the same heights imply row edges between
    // them, and likewise for horizontal borders and column edges.
    if h_breaks.len() + v_breaks.len() <= 2000 {
        let rows = implied(&v_breaks, &vertical, &horizontal);
        let columns = implied(&h_breaks, &horizontal, &vertical);
        let physical = horizontal.len();
        for (y, left, right) in rows {
            let cap = |direction: f32| {
                horizontal[..physical]
                    .iter()
                    .filter(|s| {
                        (s.at - y) * direction > SNAP
                            && s.from <= left + SNAP
                            && s.to >= right - SNAP
                    })
                    .min_by(|a, b| (a.at - y).abs().total_cmp(&(b.at - y).abs()))
            };
            let mut inferred = Stroke {
                drawn: false,
                at: y,
                from: left,
                to: right,
            };
            if let (Some(a), Some(b)) = (cap(-1.), cap(1.))
                && (a.from - b.from).abs() <= SNAP
                && (a.to - b.to).abs() <= SNAP
                && !horizontal[..physical].iter().any(|s| {
                    (s.at - y).abs() <= SNAP && s.to >= left - SNAP && s.from <= right + SNAP
                })
            {
                let clear = |from: f32, to: f32| {
                    !vertical
                        .iter()
                        .any(|v| v.at > from + SNAP && v.at < to - SNAP && v.from < y && v.to > y)
                        && !page.words.iter().any(|w| {
                            w.bbox.cx() > from
                                && w.bbox.cx() < to
                                && w.bbox.y < y
                                && w.bbox.bottom() > y
                        })
                };
                if clear(a.from, left) {
                    inferred.from = a.from;
                }
                if clear(right, a.to) {
                    inferred.to = a.to;
                }
            }
            horizontal.push(inferred);
        }
        for (x, top, bottom) in columns {
            vertical.push(Stroke {
                drawn: false,
                at: x,
                from: top,
                to: bottom,
            });
        }
    }
    if horizontal.len() < 2 {
        return Vec::new();
    }
    let (nh, nv) = (horizontal.len(), vertical.len());
    let mut parent: Vec<usize> = (0..nh + nv).collect();
    let mut crossed = vec![false; nh];
    for (i, h) in horizontal.iter().enumerate() {
        for (j, v) in vertical.iter().enumerate() {
            let crosses = v.at >= h.from - SNAP
                && v.at <= h.to + SNAP
                && h.at >= v.from - SNAP
                && h.at <= v.to + SNAP;
            if crosses {
                crossed[i] = true;
                let (a, b) = (find(&mut parent, i), find(&mut parent, nh + j));
                parent[a] = b;
            }
        }
    }
    // Horizontal rules with the same extent stacked above each other belong
    // together even without vertical lines (booktabs-style tables).
    for i in 0..nh {
        for j in i + 1..nh {
            let (a, b) = (&horizontal[i], &horizontal[j]);
            let same = (a.from - b.from).abs() <= 3.0 && (a.to - b.to).abs() <= 3.0;
            if same && a.to - a.from >= 40.0 && !crossed[i] && !crossed[j] {
                let (ra, rb) = (find(&mut parent, i), find(&mut parent, j));
                parent[ra] = rb;
            }
        }
    }
    let mut groups: std::collections::BTreeMap<usize, (Vec<Stroke>, Vec<Stroke>)> =
        std::collections::BTreeMap::new();
    for (i, stroke) in horizontal.iter().enumerate() {
        let root = find(&mut parent, i);
        groups.entry(root).or_default().0.push(*stroke);
    }
    for (j, stroke) in vertical.iter().enumerate() {
        let root = find(&mut parent, nh + j);
        groups.entry(root).or_default().1.push(*stroke);
    }
    let mut out = Vec::new();
    for (hs, vs) in groups.into_values().flat_map(|(mut hs, vs)| {
        if !vs.is_empty() || hs.len() < 4 || captions.is_empty() {
            return vec![(hs, vs)];
        }
        hs.sort_by(|a, b| a.at.total_cmp(&b.at));
        let mut groups = Vec::new();
        let mut start = 0;
        for i in 2..hs.len() - 1 {
            let line = hs[i];
            if i - start >= 2
                && captions.iter().any(|(rect, figure)| {
                    !figure
                        && rect.y > hs[i - 1].at
                        && rect.bottom() < line.at
                        && rect.x <= line.to
                        && rect.right() >= line.from - (line.to - line.from) * 0.5
                })
            {
                groups.push((hs[start..i].to_vec(), Vec::new()));
                start = i;
            }
        }
        groups.push((hs[start..].to_vec(), vs));
        groups
    }) {
        if hs.len() < 2 {
            continue;
        }
        let mut hs = hs;
        let left = hs.iter().map(|s| s.from).fold(f32::MAX, f32::min);
        let right = hs.iter().map(|s| s.to).fold(f32::MIN, f32::max);
        let mut top = hs.iter().map(|s| s.at).fold(f32::MAX, f32::min);
        let mut bottom = hs.iter().map(|s| s.at).fold(f32::MIN, f32::max);
        // Components with vertical dividers retain the stroke insertion order.
        // Reserve both outer edges under the existing row limit.
        // A single physical divider can carry several implied strokes
        // when the two ends of a cell border overlap. Count actual tracks
        // in body_tracks and verify every inferred stroke against them.
        if vs.len() >= 2
            && (3..=398).contains(&hs.len())
            && right - left >= 20.0
            && let Some((rows, pair)) = body_tracks(&hs, &vs, &v_breaks)
        {
            let [above, below] = open_ends(page, captions, &rows, &pair, left, right);
            for at in [above, below].into_iter().flatten() {
                hs.push(Stroke {
                    drawn: false,
                    at,
                    from: left,
                    to: right,
                });
                top = top.min(at);
                bottom = bottom.max(at);
            }
        }
        // Borders that run past the outermost drawn line to a common end close
        // a row whose own edge was not drawn as a line (a shaded header band).
        for above in [true, false] {
            let ends: Vec<f32> = vs
                .iter()
                .map(|v| if above { v.from } else { v.to })
                .filter(|e| {
                    if above {
                        *e < top - 6.0
                    } else {
                        *e > bottom + 6.0
                    }
                })
                .collect();
            let shared = cluster(ends, SNAP)
                .into_iter()
                .filter(|(_, count)| *count >= 3)
                .map(|(at, _)| at)
                .fold(None, |best: Option<f32>, at| match best {
                    Some(b) if above == (b < at) => Some(b),
                    _ => Some(at),
                });
            if let Some(at) = shared {
                let touching =
                    |v: &&Stroke| ((if above { v.from } else { v.to }) - at).abs() <= SNAP + 0.5;
                let from = vs
                    .iter()
                    .filter(touching)
                    .map(|v| v.at)
                    .fold(f32::MAX, f32::min);
                let to = vs
                    .iter()
                    .filter(touching)
                    .map(|v| v.at)
                    .fold(f32::MIN, f32::max);
                hs.push(Stroke {
                    at,
                    from,
                    to,
                    drawn: false,
                });
                if above {
                    top = at;
                } else {
                    bottom = at;
                }
            }
        }
        if right - left < 20.0 || bottom - top < 6.0 {
            continue;
        }
        // A short rule where new columns start marks the bottom of a
        // group heading. Keep its drawn width. Vertical lines in the
        // neighbouring cells can break here even when the cells span
        // both rows, and the outer border may be absent.
        let dividers: Vec<_> = hs
            .iter()
            .filter(|s| {
                s.drawn
                    && (s.from > left + SNAP || s.to < right - SNAP)
                    && vs.iter().any(|v| {
                        v.drawn
                            && (v.from - s.at).abs() <= SNAP
                            && v.at > s.from + SNAP
                            && v.at < s.to - SNAP
                    })
            })
            .copied()
            .collect();
        let project = |include_implied: bool| {
            // Implied row edges run between the outermost vertical borders that
            // support them; outer columns without a border still share the row.
            let hs: Vec<Stroke> = hs
                .iter()
                .filter(|s| {
                    s.drawn
                        || !dividers.iter().any(|d| {
                            (d.at - s.at).abs() <= SNAP
                                && d.from < s.to - SNAP
                                && d.to > s.from + SNAP
                        })
                        // Retry only the implied edges that cross blank space.
                        // Drawn dividers keep their endpoints on both passes.
                        || (include_implied && !page.words.iter().any(|word| {
                            let b = word.bbox;
                            b.cx() >= s.from && b.cx() <= s.to && b.y < s.at && b.bottom() > s.at
                        }))
                })
                .copied()
                .map(|mut s| {
                    if dividers.iter().any(|d| (d.at - s.at).abs() <= SNAP) {
                        return s;
                    }
                    if s.from - left <= 0.5 * (right - left) && s.from > left {
                        let lone = !vs.iter().any(|v| v.at < s.from - SNAP);
                        if lone {
                            s.from = left;
                        }
                    }
                    if right - s.to <= 0.5 * (right - left) && s.to < right {
                        let lone = !vs.iter().any(|v| v.at > s.to + SNAP);
                        if lone {
                            s.to = right;
                        }
                    }
                    s
                })
                .collect();
            let mut xs: Vec<f32> = vs.iter().map(|s| s.at).collect();
            xs.push(left);
            xs.push(right);
            let xs = edges(xs);
            let mut ys: Vec<f32> = hs.iter().map(|s| s.at).collect();
            for v in &vs {
                ys.push(v.from);
                ys.push(v.to);
            }
            let mut ys: Vec<f32> = edges(ys)
                .into_iter()
                .filter(|y| *y >= top - SNAP && *y <= bottom + SNAP)
                .collect();
            if xs.len() < 2 || ys.len() < 2 || xs.len() > 60 || ys.len() > 400 {
                return None;
            }
            reconcile_joints(&mut ys, &hs, &page.words, left, right);
            let (rows, cols) = (ys.len() - 1, xs.len() - 1);
            let (cells, ambiguous) = grid_cells(
                &hs,
                &vs,
                &xs,
                &ys,
                (!include_implied).then_some(page.words.as_slice()),
            );
            let rows_only = cols > 1
                && cells
                    .iter()
                    .all(|c| c.col == 0 && c.colspan as usize == cols)
                || cols == 1;
            Some(Grid {
                bbox: Rect::from_edges(left, top, right, bottom),
                rows: rows as u32,
                cols: cols as u32,
                cells,
                rows_only,
                ambiguous,
                row_edges: ys,
                with_implied_edges: None,
            })
        };
        if let Some(mut grid) = project(false) {
            if !dividers.is_empty()
                && !grid.rows_only
                && grid.cols >= 3
                && page.regions.is_none()
                && let Some(other) = project(true)
                && !other.ambiguous
                && other.cells != grid.cells
            {
                grid.with_implied_edges = Some(Box::new(other));
            }
            out.push(grid);
        }
    }
    out.sort_by(|a, b| a.bbox.y.total_cmp(&b.bbox.y));
    out
}

/// A border drawn in pieces can imply a divider across a merged cell. Inside
/// a closed frame, a gap in a physically traced divider takes precedence.
/// Retain inference on open sides, wholly implied dividers and partial strokes.
/// Group by position once so a large grid need not rescan all rules per cell.
fn separators(
    strokes: &[Stroke],
    edges: &[f32],
    tracks: &[f32],
    prefer_gaps: bool,
    distinct: impl Fn(usize, usize) -> bool,
) -> Vec<bool> {
    let n = tracks.len() - 1;
    let mut keep = vec![false; edges.len() * n];
    let mut framed = vec![true; n];
    let mut ink = vec![0.0f32; n];
    let mut total = vec![0.0f32; n];
    let last = edges.len() - 1;
    for i in [0, last].into_iter().chain(1..last) {
        ink.fill(0.0);
        total.fill(0.0);
        for s in strokes
            .iter()
            .filter(|s| (s.at - edges[i]).abs() <= SNAP + 0.5)
        {
            for (j, t) in tracks.windows(2).enumerate() {
                let length = (s.to.min(t[1]) - s.from.max(t[0])).max(0.0);
                total[j] += length;
                if s.drawn {
                    ink[j] += length;
                }
            }
        }
        let need = |j: usize| (tracks[j + 1] - tracks[j]) * 0.6;
        if i == 0 || i == last {
            for j in 0..n {
                framed[j] &= ink[j] >= need(j);
            }
            continue;
        }
        let traced = prefer_gaps && (0..n).any(|j| ink[j] >= need(j));
        for j in 0..n {
            let omitted = traced
                && framed[j]
                && ink[j] < need(j)
                && ink[j] <= SNAP
                && total[j] >= need(j)
                && !distinct(i, j);
            keep[i * n + j] = total[j] >= need(j) && !omitted;
        }
    }
    keep
}

fn grid_cells(
    hs: &[Stroke],
    vs: &[Stroke],
    xs: &[f32],
    ys: &[f32],
    words: Option<&[super::Word]>,
) -> (Vec<GridCell>, bool) {
    let prefer_gaps = words.is_some();
    let (rows, cols) = (ys.len() - 1, xs.len() - 1);
    // At a disputed seam two independent amounts are evidence of distinct
    // records. Index the words once, only if a framed gap needs adjudication.
    let amounts = std::cell::OnceCell::new();
    let numbered = |r: usize, c: usize| {
        let slots = amounts.get_or_init(|| {
            let mut slots = vec![false; rows * cols];
            for w in words.unwrap_or_default() {
                let b = w.bbox;
                if b.x < xs[0]
                    || b.right() > xs[cols]
                    || b.y < ys[0]
                    || b.bottom() > ys[rows]
                    || !w.text.contains(char::is_numeric)
                    || w.text.contains(char::is_alphabetic)
                {
                    continue;
                }
                let x = xs[1..cols].partition_point(|&v| v <= b.cx());
                let y = ys[1..rows].partition_point(|&v| v <= b.cy());
                if b.x >= xs[x] && b.right() <= xs[x + 1] && b.y >= ys[y] && b.bottom() <= ys[y + 1]
                {
                    slots[y * cols + x] = true;
                }
            }
            slots
        });
        slots[r * cols + c]
    };
    // Cells without a separating line between them are one spanning cell.
    let mut cell_parent: Vec<usize> = (0..rows * cols).collect();
    // Column recovery already assigns a row's separate amounts to their
    // own tracks in unspan(). A partial cut there could strand a value
    // in a wide span. Protect adjacent records on the row axis here.
    let vertical = separators(vs, xs, ys, prefer_gaps, |_, _| false);
    let horizontal = separators(hs, ys, xs, prefer_gaps, |r, c| {
        numbered(r - 1, c) && numbered(r, c)
    });
    for r in 0..rows {
        for c in 1..cols {
            if !vertical[c * rows + r] {
                let (a, b) = (
                    find(&mut cell_parent, r * cols + c - 1),
                    find(&mut cell_parent, r * cols + c),
                );
                cell_parent[a] = b;
            }
        }
    }
    for r in 1..rows {
        for c in 0..cols {
            if !horizontal[r * cols + c] {
                let (a, b) = (
                    find(&mut cell_parent, (r - 1) * cols + c),
                    find(&mut cell_parent, r * cols + c),
                );
                cell_parent[a] = b;
            }
        }
    }
    let mut counts = vec![0; rows * cols];
    let mut spans: std::collections::BTreeMap<usize, (usize, usize, usize, usize)> =
        std::collections::BTreeMap::new();
    for r in 0..rows {
        for c in 0..cols {
            let root = find(&mut cell_parent, r * cols + c);
            counts[root] += 1;
            let entry = spans.entry(root).or_insert((r, c, r, c));
            entry.0 = entry.0.min(r);
            entry.1 = entry.1.min(c);
            entry.2 = entry.2.max(r);
            entry.3 = entry.3.max(c);
        }
    }
    let mut cells = Vec::with_capacity(spans.len());
    let mut ambiguous = false;
    for r in 0..rows {
        for c in 0..cols {
            let root = find(&mut cell_parent, r * cols + c);
            let (r0, c0, r1, c1) = spans[&root];
            // An alternate path around a broken corner can cross a kept
            // divider even when the entire component is rectangular.
            if prefer_gaps
                && ((r > r0 && horizontal[r * cols + c]) || (c > c0 && vertical[c * rows + r]))
            {
                return grid_cells(hs, vs, xs, ys, None);
            }
            let (h, w) = if counts[root] == (r1 + 1 - r0) * (c1 + 1 - c0) {
                if r != r0 || c != c0 {
                    continue;
                }
                (r1 + 1 - r0, c1 + 1 - c0)
            } else {
                ambiguous = true;
                (1, 1)
            };
            cells.push(GridCell {
                row: r as u32,
                col: c as u32,
                rowspan: h as u32,
                colspan: w as u32,
                rect: Rect::from_edges(xs[c], ys[r], xs[c + w], ys[r + h]),
            });
        }
    }

    // A missing segment can indicate a damaged border. Reject a proposed
    // nonrectangular union and retry with the full inferred mesh.
    if ambiguous && prefer_gaps {
        return grid_cells(hs, vs, xs, ys, None);
    }
    (cells, ambiguous)
}

pub(super) fn painted(fills: &[Rect], x: f32, right: f32, y: f32, bottom: f32) -> bool {
    fills.iter().any(|r| {
        (r.x - x).abs() <= 1.0
            && (r.right() - right).abs() <= 1.0
            && (r.y - y).abs() <= 1.0
            && (r.bottom() - bottom).abs() <= 1.0
    })
}

/// Only the physical lines can distinguish a spanning label from pieces
/// of the same border that the author drew separately above each column.
pub(super) fn drawn_headers(
    rules: &[Rect],
    xs: &[f32],
    ys: &[f32],
    fills: &[Rect],
) -> Option<Vec<GridCell>> {
    let last = ys.len() - 1;
    let right = xs.len() - 1;
    // Don't sort every stroke in a diagram again for a nearby table.
    let margin = SNAP + 0.5;
    let local: Vec<_> = rules
        .iter()
        .copied()
        .filter(|r| {
            r.right() >= xs[0] - margin
                && r.x <= xs[right] + margin
                && r.bottom() >= ys[0] - margin
                && r.y <= ys[last] + margin
        })
        .collect();
    let (mut hs, _) = strokes(&local, true);
    let (vs, _) = strokes(&local, false);
    // A continuous painted background never overrides a drawn split.
    if last == 1
        && hs.iter().any(|s| {
            s.at > ys[0] + margin && s.at < ys[last] - margin && s.from < xs[right] && s.to > xs[0]
        })
    {
        return None;
    }
    if !covered(&hs, ys[0], xs[0], xs[right])
        || !covered(&hs, ys[last], xs[0], xs[right])
        || xs[1..right]
            .iter()
            .any(|&x| !covered(&vs, x, ys[last - 1], ys[last]))
        || ys[1..last]
            .iter()
            .any(|&y| !xs.windows(2).any(|p| covered(&hs, y, p[0], p[1])))
    {
        return None;
    }
    // Two distinct cell backgrounds can preserve an empty heading
    // above a label even when the visible line stops one column short.
    for levels in ys.windows(3) {
        for edge in xs.windows(2) {
            if painted(fills, edge[0], edge[1], levels[0], levels[1])
                && painted(fills, edge[0], edge[1], levels[1], levels[2])
                && !covered(&hs, levels[1], edge[0], edge[1])
            {
                hs.push(Stroke {
                    at: levels[1],
                    from: edge[0],
                    to: edge[1],
                    drawn: false,
                });
            }
        }
    }
    let (cells, ambiguous) = grid_cells(&hs, &vs, xs, ys, None);
    (!ambiguous).then_some(cells)
}

#[test]
fn inferred_edges_yield_to_framed_gaps_and_rescue_broken_corners() {
    let edges = [0., 30., 60.];
    let edge = |at, from, drawn| Stroke {
        drawn,
        at,
        from,
        to: 60.,
    };
    let complete = [edge(0., 0., true), edge(30., 0., true), edge(60., 0., true)];
    let broken = [
        complete[0],
        edge(30., 30., true),
        complete[2],
        edge(30., 0., false),
    ];
    let read = |hs: &[Stroke], vs: &[Stroke]| {
        let (cells, ambiguous) = grid_cells(hs, vs, &edges, &edges, Some(&[]));
        assert!(!ambiguous);
        cells
    };
    assert_eq!(read(&complete, &broken)[0].colspan, 2);
    assert_eq!(read(&broken, &complete)[0].rowspan, 2);
    // Two gaps meeting at a corner would create an L-shaped cell.
    assert_eq!(read(&broken, &broken).len(), 4);
    assert_eq!(read(&complete, &broken[1..]).len(), 4);
    let mut partial = broken;
    partial[1].from = 20.;
    assert_eq!(read(&complete, &partial).len(), 4);
    // A separately painted boundary is authoritative in drawn_headers().
    assert_eq!(
        grid_cells(&complete, &broken, &edges, &edges, None).0.len(),
        4
    );
}

#[test]
fn a_short_joint_uses_a_drawn_bar_once() {
    let bar = Stroke {
        drawn: true,
        at: 30.,
        from: 0.,
        to: 100.,
    };
    let read = |lines: &[Stroke], words: &[super::Word]| {
        let mut rows = vec![0., 28.4, 31.8, 60.];
        let mut bounded = vec![Stroke { at: 0., ..bar }, Stroke { at: 60., ..bar }];
        bounded.extend_from_slice(lines);
        reconcile_joints(&mut rows, &bounded, words, 0., 100.);
        rows
    };
    assert_eq!(read(&[bar], &[]), vec![0., 30., 60.]);
    let mut rows = vec![0., 28.4, 31.8, 60., 90.];
    let sparse = [Stroke { at: 0., ..bar }, bar, Stroke { at: 90., ..bar }];
    reconcile_joints(&mut rows, &sparse, &[], 0., 100.);
    assert_eq!(rows.len(), 5);
    assert_eq!(
        read(
            &[Stroke {
                drawn: false,
                ..bar
            }],
            &[]
        )
        .len(),
        4
    );
    assert_eq!(read(&[bar, Stroke { at: 33., ..bar }], &[]).len(), 4);
    let stub = super::Word {
        bbox: Rect::new(50., 29., 10., 2.),
        ..Default::default()
    };
    assert_eq!(read(&[bar], &[stub]).len(), 4);
    let label = super::Word {
        bbox: Rect::new(5., 23., 10., 14.),
        ..Default::default()
    };
    let partial = Stroke { from: 20., ..bar };
    assert_eq!(read(&[bar], std::slice::from_ref(&label)).len(), 4);
    assert_eq!(read(&[partial], &[label]).len(), 3);
}
