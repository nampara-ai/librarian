//! Table grids recovered from lines drawn in the file. Where an author drew a
//! grid, cell boundaries are a fact of the file, not an inference.
use super::geom::{cluster, median, merge_intervals};
use super::{PageInput, Rect};

#[derive(Debug, Clone)]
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
    pub boxed: bool,
    pub row_edges: Vec<f32>,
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
const STUB: f32 = 6.0;
const BRIDGE: f32 = 4.0;
const THICK: f32 = 4.0;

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
            if to - from < STUB {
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
                    && point > s.from + STUB
                    && point < s.to - STUB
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

fn crossing((hs, vs): &(Vec<Stroke>, Vec<Stroke>)) -> Option<Rect> {
    let tracks = |strokes: &[Stroke]| edges(strokes.iter().map(|s| s.at).collect());
    let (xs, ys) = (tracks(vs), tracks(hs));
    (xs.len() >= 3 && ys.len() >= 3)
        .then(|| Rect::from_edges(xs[0], ys[0], xs[xs.len() - 1], ys[ys.len() - 1]))
}

fn abreast((hs, vs): (Vec<Stroke>, Vec<Stroke>)) -> Vec<(Vec<Stroke>, Vec<Stroke>)> {
    let drawn = hs.iter().filter(|s| s.drawn).map(|s| (s.from, s.to));
    let spans = merge_intervals(drawn.collect(), STUB);
    let tracks = |span: &(f32, f32)| {
        let own = vs
            .iter()
            .filter(|v| v.drawn && v.at >= span.0 - SNAP && v.at <= span.1 + SNAP);
        edges(own.map(|v| v.at).collect()).len()
    };
    if spans.len() < 2 || spans.iter().any(|span| tracks(span) < 3) {
        return vec![(hs, vs)];
    }
    let parts = spans.iter().map(|&(from, to)| {
        let rows = hs.iter().filter_map(|s| {
            let part = Stroke {
                from: s.from.max(from),
                to: s.to.min(to),
                ..*s
            };
            (part.to - part.from > STUB).then_some(part)
        });
        let columns = vs
            .iter()
            .filter(|v| v.at >= from - SNAP && v.at <= to + SNAP)
            .copied();
        (rows.collect(), columns.collect())
    });
    parts.collect()
}

fn parted(inner: &[Rect], above: &Stroke, below: &Stroke) -> bool {
    inner.iter().any(|grid| {
        grid.y > above.at
            && grid.bottom() < below.at
            && grid.cx() > above.from
            && grid.cx() < above.to
            && grid.w > 0.5 * (above.to - above.from)
    })
}

pub(crate) fn grids(page: &PageInput, captions: &[(Rect, bool)]) -> Vec<Grid> {
    let rules: Vec<Rect> = page
        .rules
        .iter()
        .copied()
        .chain(page.fills.iter().filter_map(bar))
        .filter_map(|rule| within(&rule, page.width, page.height))
        .collect();
    let (mut horizontal, h_breaks) = strokes(&rules, true);
    let (mut vertical, v_breaks) = strokes(&rules, false);
    if horizontal.len() + vertical.len() > 4000 {
        return Vec::new();
    }
    bridge(&mut vertical, &horizontal);
    bridge(&mut horizontal, &vertical);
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
    let inner: Vec<Rect> = groups.values().filter_map(crossing).collect();
    for (hs, vs) in groups
        .into_values()
        .flat_map(abreast)
        .flat_map(|(mut hs, vs)| {
            if !vs.is_empty() || hs.len() < 2 {
                return vec![(hs, vs)];
            }
            hs.sort_by(|a, b| a.at.total_cmp(&b.at));
            let mut parts: Vec<(Vec<Stroke>, Vec<Stroke>)> = Vec::new();
            for line in hs {
                match parts.last_mut() {
                    Some((part, _))
                        if !part.last().is_some_and(|last| parted(&inner, last, &line)) =>
                    {
                        part.push(line);
                    }
                    _ => parts.push((vec![line], Vec::new())),
                }
            }
            parts
        })
        .flat_map(|(hs, vs)| {
            if !vs.is_empty() || hs.len() < 4 || captions.is_empty() {
                return vec![(hs, vs)];
            }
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
        })
    {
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
        // Implied row edges run between the outermost vertical borders that
        // support them; outer columns without a border still share the row.
        let hs: Vec<Stroke> = hs
            .into_iter()
            .map(|mut s| {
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
        let ys: Vec<f32> = edges(ys)
            .into_iter()
            .filter(|y| *y >= top - SNAP && *y <= bottom + SNAP)
            .collect();
        if xs.len() < 2 || ys.len() < 2 || xs.len() > 60 || ys.len() > 400 {
            continue;
        }
        let (rows, cols) = (ys.len() - 1, xs.len() - 1);
        let framed = |tracks: &[f32], strokes: &[Stroke], length: f32| {
            let solid = tracks.iter().filter(|at| {
                let own = strokes
                    .iter()
                    .filter(|s| s.drawn && (s.at - **at).abs() <= SNAP + 0.5);
                own.map(|s| s.to - s.from).sum::<f32>() >= 0.5 * length
            });
            solid.count() * 3 >= tracks.len() * 2
        };
        let boxed = framed(&xs, &vs, bottom - top) && framed(&ys, &hs, right - left);
        let (cells, ambiguous) = grid_cells(&hs, &vs, &xs, &ys);
        let rows_only = cols > 1
            && cells
                .iter()
                .all(|c| c.col == 0 && c.colspan as usize == cols)
            || cols == 1;
        out.push(Grid {
            bbox: Rect::from_edges(left, top, right, bottom),
            rows: rows as u32,
            cols: cols as u32,
            cells,
            rows_only,
            ambiguous,
            boxed: boxed && !rows_only && !ambiguous,
            row_edges: ys,
        });
    }
    let proper: Vec<Rect> = out
        .iter()
        .filter(|grid| !grid.rows_only && grid.rows >= 2 && grid.cols >= 2)
        .map(|grid| grid.bbox)
        .collect();
    out.retain(|grid| {
        !grid.rows_only
            || !proper.iter().any(|inner| {
                grid.bbox.contains_center(inner)
                    && inner.w > 0.5 * grid.bbox.w
                    && inner.h < 0.9 * grid.bbox.h
                    && inner.intersection_area(&grid.bbox) > 0.9 * inner.area()
            })
    });
    out.sort_by(|a, b| a.bbox.y.total_cmp(&b.bbox.y));
    out
}

fn bridge(own: &mut Vec<Stroke>, across: &[Stroke]) {
    let mut joined: Vec<Stroke> = Vec::with_capacity(own.len());
    for stroke in own.drain(..) {
        let lone = |last: &Stroke| {
            let mut between = across.iter().filter(|line| {
                line.at >= last.to - SNAP
                    && line.at <= stroke.from + SNAP
                    && line.from <= stroke.at + SNAP
                    && line.to >= stroke.at - SNAP
            });
            between.next().is_some() && between.next().is_none()
        };
        match joined.last_mut() {
            Some(last)
                if last.at == stroke.at
                    && stroke.from > last.to
                    && stroke.from - last.to <= BRIDGE
                    && lone(last) =>
            {
                last.to = stroke.to;
            }
            _ => joined.push(stroke),
        }
    }
    *own = joined;
}

fn bar(fill: &Rect) -> Option<Rect> {
    if fill.h <= THICK && fill.w >= 12.0 * fill.h {
        Some(Rect::new(fill.x, fill.cy(), fill.w, 0.0))
    } else if fill.w <= THICK && fill.h >= 12.0 * fill.w {
        Some(Rect::new(fill.cx(), fill.y, 0.0, fill.h))
    } else {
        None
    }
}

fn within(rule: &Rect, width: f32, height: f32) -> Option<Rect> {
    let part = Rect::from_edges(
        rule.x.max(0.0),
        rule.y.max(0.0),
        rule.right().min(width),
        rule.bottom().min(height),
    );
    (part.w >= 0.0 && part.h >= 0.0).then_some(part)
}

fn grid_cells(hs: &[Stroke], vs: &[Stroke], xs: &[f32], ys: &[f32]) -> (Vec<GridCell>, bool) {
    let (rows, cols) = (ys.len() - 1, xs.len() - 1);
    // Cells without a separating line between them are one spanning cell.
    let mut cell_parent: Vec<usize> = (0..rows * cols).collect();
    let real: Vec<Stroke> = vs.iter().filter(|stroke| stroke.drawn).copied().collect();
    let drawn = |x: f32, band: &[f32]| covered(&real, x, band[0], band[1]);
    let traced: Vec<bool> = xs
        .iter()
        .map(|x| ys.windows(2).any(|band| drawn(*x, band)))
        .collect();
    for (r, band) in ys.windows(2).enumerate() {
        let framed = drawn(xs[0], band) && drawn(xs[cols], band);
        for (c, x) in xs.iter().enumerate().take(cols).skip(1) {
            let omitted = framed && traced[c] && !drawn(*x, band);
            if omitted || !covered(vs, *x, band[0], band[1]) {
                let (a, b) = (
                    find(&mut cell_parent, r * cols + c - 1),
                    find(&mut cell_parent, r * cols + c),
                );
                cell_parent[a] = b;
            }
        }
    }
    let real: Vec<Stroke> = hs.iter().filter(|stroke| stroke.drawn).copied().collect();
    let drawn = |y: f32, track: &[f32]| covered(&real, y, track[0], track[1]);
    for (r, y) in ys.iter().enumerate().take(rows).skip(1) {
        let traced = xs.windows(2).any(|track| drawn(*y, track));
        for (c, track) in xs.windows(2).enumerate() {
            let framed = drawn(ys[0], track) && drawn(ys[rows], track);
            let omitted = framed && traced && !drawn(*y, track);
            if omitted || !covered(hs, *y, track[0], track[1]) {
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
    let (cells, ambiguous) = grid_cells(&hs, &vs, xs, ys);
    (!ambiguous).then_some(cells)
}
