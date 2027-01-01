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
            let start = a.from.max(b.from);
            let stop = a.to.min(b.to);
            let together = (a.from - b.from).abs() <= 2.0 * SNAP
                && (a.to - b.to).abs() <= 2.0 * SNAP
                && b.at - a.at <= limit;
            // A printed crossing takes precedence. Otherwise two equally
            // spaced schedules can appear to be a single grid with a blank
            // column. Match independent ends on the same physical track.
            // Allow the same small break at the header as between the
            // side strokes. This extra tolerance cannot create a crossing.
            let mut prior_pair = false;
            let mut gap = false;
            let (mut ends, mut begins) = (false, false);
            let first = across.partition_point(|c| c.at < start - 2.0 * SNAP);
            for bars in across[first..].chunk_by(|s, t| s.at == t.at) {
                let at = bars[0].at;
                if at > stop + 2.0 * SNAP {
                    break;
                }
                if at >= start - SNAP
                    && at <= stop + SNAP
                    && bars
                        .iter()
                        .any(|c| c.from <= a.at + SNAP && c.to >= b.at - SNAP)
                {
                    return true;
                }
                if !together || gap {
                    continue;
                }
                let left = bars
                    .iter()
                    .any(|v| (v.to - a.at).abs() <= SNAP && v.from < a.at - SNAP);
                let right = bars
                    .iter()
                    .any(|v| (v.from - b.at).abs() <= SNAP && v.to > b.at + SNAP);
                if (at - position).abs() <= SNAP {
                    ends |= left;
                    begins |= right;
                    gap = ends && begins;
                } else if left && right && b.at - a.at > 2.0 * SNAP {
                    if at < position {
                        prior_pair = true
                    } else {
                        gap = prior_pair
                    }
                }
            }
            together && !gap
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

// A border can end at a merged field while the perpendicular rules
// still break on every track. Where a printed segment ends on two
// actual crossings, keep its extent. A nearby label underline or the
// edge of a separate grid does not establish either crossing.
fn partial_edge(at: f32, lo: f32, hi: f32, parallel: &[Stroke], transverse: &[Stroke]) -> bool {
    let crosses = |position: f32| {
        let start = transverse.partition_point(|s| s.at < position - SNAP);
        transverse[start..]
            .iter()
            .take_while(|s| s.at <= position + SNAP)
            .any(|s| s.drawn && s.from <= at + SNAP && s.to >= at - SNAP)
    };
    let start = parallel.partition_point(|s| s.at < at - SNAP);
    parallel[start..]
        .iter()
        .take_while(|s| s.at <= at + SNAP)
        .any(|s| {
            s.drawn
                && s.from >= lo - SNAP
                && s.to <= hi + SNAP
                && (s.from > lo + 2. * SNAP || s.to < hi - 2. * SNAP)
                && crosses(s.from)
                && crosses(s.to)
        })
}

fn find(parent: &mut [usize], mut node: usize) -> usize {
    while parent[node] != node {
        parent[node] = parent[parent[node]];
        node = parent[node];
    }
    node
}

/// Check the actual PDF strokes. The reconstructed lattice can also
/// contain implied edges which cannot safely delimit an OCR window.
pub(super) fn drawn_frame(rules: &[Rect]) -> impl Fn(Rect) -> bool {
    let horizontal = strokes(rules, true).0;
    let vertical = strokes(rules, false).0;
    let spans = |lines: &[Stroke], at: f32, start: f32, end: f32| {
        lines.iter().any(|s| {
            s.drawn && (s.at - at).abs() <= SNAP && s.from <= start + SNAP && s.to >= end - SNAP
        })
    };
    move |r| {
        [r.y, r.bottom()]
            .iter()
            .all(|&y| spans(&horizontal, y, r.x, r.right()))
            && [r.x, r.right()]
                .iter()
                .all(|&x| spans(&vertical, x, r.y, r.bottom()))
    }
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

/// Some producers stroke the thin rules but assemble heavier dividers
/// from rectangles, fitting a small tile at each junction. Treat only
/// long narrow fills meeting such tiles as rules. Do not use the small
/// tiles themselves as edges, or change the source objects.
fn tiled_rules(page: &PageInput) -> std::borrow::Cow<'_, [Rect]> {
    use std::borrow::Cow;
    use std::collections::HashSet;
    let only_lines = Cow::Borrowed(page.rules.as_slice());
    let border = |v: f32| v > 1.5 && v <= SNAP;
    if page.rules.len() < 8
        || !(12..=32_000).contains(&page.fills.len())
        || !page.fills.iter().any(|r| border(r.w) && r.h >= 6.)
    {
        return only_lines;
    }
    // Match the face of a junction to the end of a bar. Half-point
    // bins absorb the rounding of independently transformed corners.
    let position = |x: f32, y: f32| ((x * 2.).round() as i32, (y * 2.).round() as i32);
    let mut across = HashSet::new();
    let mut down = HashSet::new();
    let mut corners = HashSet::new();
    for r in page
        .fills
        .iter()
        .filter(|r| r.finite() && r.w > 0. && r.h > 0. && r.w <= SNAP && r.h <= SNAP)
    {
        if border(r.h) {
            across.insert(position(r.x, r.cy()));
            across.insert(position(r.right(), r.cy()));
        }
        // A thick divider often terminates at a much thinner rule
        // just above a section title. The small corner there shares
        // its left edge. Still require a full tile at the other end.
        corners.insert(position(r.x, r.y));
        corners.insert(position(r.x, r.bottom()));
        if border(r.w) {
            down.insert(position(r.cx(), r.y));
            down.insert(position(r.cx(), r.bottom()));
        }
    }
    if across.len() < 4 || down.len() < 4 {
        return only_lines;
    }
    let mut extra = Vec::new();
    let mut nrow = 0;
    for r in page.fills.iter().filter(|r| r.finite()) {
        if border(r.h)
            && r.w >= 6.
            && (r.x.abs() < 0.5 || across.contains(&position(r.x, r.cy())))
            && ((page.width - r.right()).abs() < 0.5
                || across.contains(&position(r.right(), r.cy())))
        {
            extra.push(Rect::new(r.x, r.cy(), r.w, 0.));
            nrow += 1;
        } else if border(r.w)
            && r.h >= 6.
            && corners.contains(&position(r.x, r.y))
            && corners.contains(&position(r.x, r.bottom()))
            && (down.contains(&position(r.cx(), r.y))
                || down.contains(&position(r.cx(), r.bottom())))
        {
            extra.push(Rect::new(r.cx(), r.y, 0., r.h));
        }
    }
    if nrow < 2 || extra.len() - nrow < 2 || extra.len() > 2000 {
        return only_lines;
    }
    let mut all = page.rules.clone();
    all.extend(extra);
    Cow::Owned(all)
}

pub(crate) fn grids(page: &PageInput, captions: &[(Rect, bool)]) -> Vec<Grid> {
    let rules = tiled_rules(page);
    let mut h = strokes(&rules, true);
    let mut v = strokes(&rules, false);
    // An optional reconstruction must never push an otherwise usable
    // grid over the stroke budget.
    if h.0.len() + v.0.len() > 4000 && matches!(rules, std::borrow::Cow::Owned(_)) {
        h = strokes(&page.rules, true);
        v = strokes(&page.rules, false);
    }
    let (mut horizontal, h_breaks) = h;
    let (mut vertical, v_breaks) = v;
    if horizontal.len() + vertical.len() > 4000 {
        return Vec::new();
    }
    // Vertical borders that break at the same heights imply row edges between
    // them, and likewise for horizontal borders and column edges.
    if h_breaks.len() + v_breaks.len() <= 2000 {
        let mut rows = implied(&v_breaks, &vertical, &horizontal);
        let mut columns = implied(&h_breaks, &horizontal, &vertical);
        rows.retain(|&(y, left, right)| !partial_edge(y, left, right, &horizontal, &vertical));
        columns.retain(|&(x, top, bottom)| !partial_edge(x, top, bottom, &vertical, &horizontal));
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
            let ys: Vec<f32> = edges(ys)
                .into_iter()
                .filter(|y| *y >= top - SNAP && *y <= bottom + SNAP)
                .collect();
            if xs.len() < 2 || ys.len() < 2 || xs.len() > 60 || ys.len() > 400 {
                return None;
            }
            let (rows, cols) = (ys.len() - 1, xs.len() - 1);
            let (cells, ambiguous) = grid_cells(&hs, &vs, &xs, &ys);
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

fn nearby(rules: &[Rect], xs: &[f32], ys: &[f32]) -> Vec<Rect> {
    let last = ys.len() - 1;
    let right = xs.len() - 1;
    // Don't sort every stroke in a diagram again for a nearby table.
    let margin = SNAP + 0.5;
    rules
        .iter()
        .copied()
        .filter(|r| {
            r.right() >= xs[0] - margin
                && r.x <= xs[right] + margin
                && r.bottom() >= ys[0] - margin
                && r.y <= ys[last] + margin
        })
        .collect()
}

/// A pair of column borders can end at the foot of a final open
/// amount row. Both endpoints must agree. A single dangling line is
/// insufficient evidence to extend the table.
pub(super) fn paired_foot(
    page: &PageInput,
    left: f32,
    right: f32,
    from: f32,
    last: f32,
) -> Option<f32> {
    let (vertical, _) = strokes(&page.rules, false);
    let end = |x: f32| {
        let mut lines = vertical
            .iter()
            .filter(|v| (v.at - x).abs() <= SNAP && v.from <= from + SNAP && v.to >= last - SNAP);
        let to = lines.next()?.to;
        lines.next().is_none().then_some(to)
    };
    let a = end(left)?;
    let b = end(right)?;
    if (a - b).abs() > SNAP {
        return None;
    }
    let foot = a.midpoint(b);
    if !foot.is_finite() || foot > page.height || a.min(b) < last - SNAP {
        return None;
    }
    if foot <= last + SNAP {
        return Some(last);
    }
    // No partial bar or internal divider may compete for that last band.
    if page.rules.iter().any(|r| {
        r.x < right - SNAP
            && r.right() > left + SNAP
            && r.bottom() > last + SNAP
            && r.y < foot - SNAP
    }) {
        return None;
    }
    Some(foot)
}

/// Recheck an unusually subdivided table using only the lines the author
/// actually drew. Keep the existing coordinate system, including line breaks
/// in a neighbouring description. An open or nonrectangular region is no
/// authority for changing word ownership.
pub(super) fn closed_cells(page: &PageInput, xs: &[f32], ys: &[f32]) -> Vec<GridCell> {
    if ![xs, ys]
        .into_iter()
        .all(|v| v.len() > 1 && v.windows(2).all(|w| w[1] - w[0] > SNAP))
    {
        return vec![];
    }
    let local = nearby(&page.rules, xs, ys);
    let (hs, _) = strokes(&local, true);
    let (vs, _) = strokes(&local, false);
    if hs
        .len()
        .saturating_add(vs.len())
        .saturating_mul(xs.len())
        .saturating_mul(ys.len())
        > 2_000_000
    {
        return vec![];
    }
    let (cells, ambiguous) = grid_cells(&hs, &vs, xs, ys);
    if ambiguous {
        return vec![];
    }
    // One uninterrupted line must close each side. Two partial rules
    // that merely overlap in projection do not establish a border.
    let continuous = |lines: &[Stroke], at: f32, lo: f32, hi: f32| {
        lines
            .iter()
            .any(|s| (s.at - at).abs() <= SNAP && s.from <= lo + 1.0 && s.to >= hi - 1.0)
    };
    cells
        .into_iter()
        .filter(|cell| {
            let r = cell.rect;
            [r.x, r.right()]
                .into_iter()
                .all(|x| continuous(&vs, x, r.y, r.bottom()))
                && [r.y, r.bottom()]
                    .into_iter()
                    .all(|y| continuous(&hs, y, r.x, r.right()))
        })
        .collect()
}

fn grid_cells(hs: &[Stroke], vs: &[Stroke], xs: &[f32], ys: &[f32]) -> (Vec<GridCell>, bool) {
    let (rows, cols) = (ys.len() - 1, xs.len() - 1);
    // Cells without a separating line between them are one spanning cell.
    let mut cell_parent: Vec<usize> = (0..rows * cols).collect();
    for (r, band) in ys.windows(2).enumerate() {
        for (c, x) in xs.iter().enumerate().take(cols).skip(1) {
            if !covered(vs, *x, band[0], band[1]) {
                let (a, b) = (
                    find(&mut cell_parent, r * cols + c - 1),
                    find(&mut cell_parent, r * cols + c),
                );
                cell_parent[a] = b;
            }
        }
    }
    for (r, y) in ys.iter().enumerate().take(rows).skip(1) {
        for (c, track) in xs.windows(2).enumerate() {
            if !covered(hs, *y, track[0], track[1]) {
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
    let margin = SNAP + 0.5;
    let local = nearby(rules, xs, ys);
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
