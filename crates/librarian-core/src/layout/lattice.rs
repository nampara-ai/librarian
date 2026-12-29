//! Table grids recovered from lines drawn in the file. Where an author drew a
//! grid, cell boundaries are a fact of the file, not an inference.
use super::geom::{cluster, median, merge_intervals, union_all};
use super::{PageInput, Rect, Word};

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
    /// Most borders between the cells can be seen on the page. The others are
    /// inferred: from gaps between short rules, or from the seams of shading.
    pub solid: bool,
    /// Several rows stand between two lines.
    pub stacked: bool,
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
/// Two shaded boxes this close to each other leave no visible line.
const TOUCH: f32 = 0.35;

/// The lines that can be seen on a page, by position.
struct Visible {
    across: Vec<(f32, f32, f32)>,
    down: Vec<(f32, f32, f32)>,
}

impl Visible {
    fn new(lines: &[Rect]) -> Self {
        let mut across: Vec<_> = lines
            .iter()
            .filter(|r| r.h <= 1.5 && r.w > r.h)
            .map(|r| (r.cy(), r.x, r.right()))
            .collect();
        let mut down: Vec<_> = lines
            .iter()
            .filter(|r| r.w <= 1.5 && r.h > r.w)
            .map(|r| (r.cx(), r.y, r.bottom()))
            .collect();
        across.sort_by(|a, b| a.0.total_cmp(&b.0));
        down.sort_by(|a, b| a.0.total_cmp(&b.0));
        Visible { across, down }
    }

    /// The length of the span that lines at this position cover.
    fn length(lines: &[(f32, f32, f32)], at: f32, from: f32, to: f32) -> f32 {
        let first = lines.partition_point(|l| l.0 < at - SNAP - 0.5);
        let mut spans: Vec<(f32, f32)> = lines[first..]
            .iter()
            .take_while(|l| l.0 <= at + SNAP + 0.5)
            .map(|l| (l.1.max(from), l.2.min(to)))
            .filter(|l| l.1 > l.0)
            .collect();
        spans.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (mut sum, mut reach) = (0.0, from);
        for (from, to) in spans {
            sum += (to - from.max(reach)).max(0.0);
            reach = reach.max(to);
        }
        sum
    }

    /// Can most of the borders between these cells be seen, in both directions?
    fn hold(&self, cells: &[GridCell]) -> bool {
        type Side = (f32, f32, f32);
        let share = |lines: &[Side], sides: &dyn Fn(&GridCell) -> Option<Side>| {
            let (mut all, mut seen) = (0.0, 0.0);
            for (at, from, to) in cells.iter().filter_map(sides) {
                all += to - from;
                seen += Self::length(lines, at, from, to);
            }
            seen >= 0.6 * all
        };
        share(&self.down, &|c| {
            (c.col > 0).then_some((c.rect.x, c.rect.y, c.rect.bottom()))
        }) && share(&self.across, &|c| {
            (c.row > 0).then_some((c.rect.y, c.rect.x, c.rect.right()))
        })
    }
}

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

/// Drop the implied edges that the author drew in part. Word breaks a border at
/// every row, also beside a merged cell. Where the edge of a row is drawn for
/// some cells, it is missing for the others because they are merged. Edges that
/// are not drawn anywhere in the grid stay implied.
fn left_out(
    implied: Vec<(f32, f32, f32)>,
    along: &[Stroke],
    across: &[Stroke],
) -> Vec<(f32, f32, f32)> {
    let on_border = |x: f32| across.iter().any(|v| (v.at - x).abs() <= SNAP);
    let drawn: Vec<bool> = implied
        .iter()
        .map(|&(at, from, to)| {
            along.iter().any(|s| {
                (s.at - at).abs() <= SNAP
                    && s.from >= from - SNAP
                    && s.to <= to + SNAP
                    && s.to - s.from < to - from - SNAP
                    && on_border(s.from)
                    && on_border(s.to)
            })
        })
        .collect();
    let mut kept = implied.clone();
    let mut keep = drawn.iter().map(|partly| !partly);
    kept.retain(|_| keep.next().unwrap());
    kept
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

/// Shading is often painted in pieces: once for the cell, again for every line
/// of text in it, and once more for the padding around them. Pieces of one
/// colour that touch are one surface, unless a line is drawn between them or
/// together they are not a rectangle.
fn surfaces(page: &PageInput) -> Vec<(Rect, u32)> {
    let mut pieces: Vec<(Rect, u32)> = page
        .fills
        .iter()
        .copied()
        .zip(page.tones.iter().copied())
        .filter(|(r, _)| r.finite() && r.w > 0.0 && r.h > 0.0)
        .collect();
    pieces.sort_by(|a, b| a.0.y.total_cmp(&b.0.y));
    let ruled = |a: &Rect, b: &Rect| {
        let below = (b.y - a.bottom()).abs() <= TOUCH;
        page.rules.iter().any(|r| {
            if below {
                r.h <= 0.0
                    && (r.y - b.y).abs() <= 2.0 * TOUCH
                    && r.overlap_x(b) > 0.5 * b.w.min(a.w)
            } else {
                let seam = if a.x < b.x { b.x } else { a.x };
                r.w <= 0.0
                    && (r.x - seam).abs() <= 2.0 * TOUCH
                    && r.overlap_y(b) > 0.5 * b.h.min(a.h)
            }
        })
    };
    let mut parent: Vec<usize> = (0..pieces.len()).collect();
    for i in 0..pieces.len() {
        let (a, tone) = pieces[i];
        for (j, (b, other)) in pieces.iter().enumerate().skip(i + 1) {
            if b.y > a.bottom() + TOUCH {
                break;
            }
            if *other != tone || a.grow(TOUCH).intersection_area(b) <= 0.0 {
                continue;
            }
            let along = a.overlap_x(b).max(a.overlap_y(b));
            if along > 1.0 && find(&mut parent, i) != find(&mut parent, j) && !ruled(&a, b) {
                let (a, b) = (find(&mut parent, i), find(&mut parent, j));
                parent[b] = a;
            }
        }
    }
    let mut groups: std::collections::BTreeMap<usize, Vec<usize>> = Default::default();
    for index in 0..pieces.len() {
        let root = find(&mut parent, index);
        groups.entry(root).or_default().push(index);
    }
    let mut out = Vec::new();
    for group in groups.into_values() {
        let tone = pieces[group[0]].1;
        let rects: Vec<Rect> = group.iter().map(|&i| pieces[i].0).collect();
        let whole = union_all(rects.iter().copied());
        if rects.len() == 1 {
            out.push((whole, tone));
            continue;
        }
        let inner = |r: &Rect| {
            rects.iter().any(|other| {
                other.area() > r.area()
                    && other.grow(1.0).contains_point(r.x, r.y)
                    && other.grow(1.0).contains_point(r.right(), r.bottom())
            })
        };
        let outer: Vec<Rect> = rects.iter().filter(|r| !inner(r)).copied().collect();
        if latticed(page, &outer) {
            out.extend(outer.into_iter().map(|r| (r, tone)));
            continue;
        }
        let mut own: Vec<Rect> = Vec::new();
        for rect in &outer {
            match own.iter_mut().rev().find(|r| {
                (r.x - rect.x).abs() <= 1.5
                    && (r.right() - rect.right()).abs() <= 1.5
                    && (rect.y - r.bottom()).abs() <= TOUCH
                    && !ruled(r, rect)
            }) {
                Some(r) => *r = r.union(rect),
                None => own.push(*rect),
            }
        }
        padded(&mut own);
        if tiled(&own) || rects.len() > 200 || spread(&rects) < 0.95 * whole.area() {
            out.extend(own.into_iter().map(|r| (r, tone)));
        } else {
            out.push((whole, tone));
        }
    }
    out
}

/// The underline of a link, or of a few words in a line of text, is no border.
fn linked(page: &PageInput, rule: &Rect) -> bool {
    if rule.h > 1.5 || rule.w < 6.0 {
        return false;
    }
    let level = |w: &&Word| {
        !w.rotated && (-0.6 * w.bbox.h..=0.3 * w.bbox.h).contains(&(w.bbox.bottom() - rule.cy()))
    };
    let mut line: Vec<&Word> = page.words.iter().filter(level).collect();
    line.sort_by(|a, b| a.bbox.x.total_cmp(&b.bbox.x));
    let held = |w: &Word| w.bbox.cx() > rule.x && w.bbox.cx() < rule.right();
    let (Some(first), Some(last)) = (
        line.iter().position(|w: &&Word| held(w)),
        line.iter().rposition(|w: &&Word| held(w)),
    ) else {
        return false;
    };
    let own = &line[first..=last];
    if !own.iter().all(|w| w.marks.underline)
        || (own[0].bbox.x - rule.x).abs() > 3.0
        || (own[own.len() - 1].bbox.right() - rule.right()).abs() > 3.0
    {
        return false;
    }
    let near = |a: &Word, b: &Word| b.bbox.x - a.bbox.right() < 0.5 * a.bbox.h;
    let border = |x: f32| {
        page.rules.iter().any(|r| {
            r.w <= 1.5 && (r.cx() - x).abs() <= SNAP && r.y < rule.cy() && r.bottom() > rule.cy()
        })
    };
    border(rule.x) && !border(rule.right())
        || first > 0 && near(line[first - 1], line[first])
        || last + 1 < line.len() && near(line[last], line[last + 1])
        || own
            .iter()
            .any(|w| w.text.contains("://") || w.text.contains("www.") || w.text.contains('@'))
}

/// Do two lines with entries in several columns stand between two borders?
fn stacked(page: &PageInput, hs: &[Stroke], vs: &[Stroke]) -> bool {
    let left = hs.iter().map(|h| h.from).fold(f32::MAX, f32::min);
    let right = hs.iter().map(|h| h.to).fold(f32::MIN, f32::max);
    let ys = edges(hs.iter().map(|h| h.at).collect());
    let xs = edges(vs.iter().map(|v| v.at).collect());
    let mut multiple = 0;
    let mut busy = 0;
    for band in ys.windows(2) {
        let mut words: Vec<&Word> = page
            .words
            .iter()
            .filter(|w| w.excluded.is_none() && !w.rotated)
            .filter(|w| {
                let b = &w.bbox;
                b.cy() > band[0] && b.cy() < band[1] && b.cx() > left && b.cx() < right
            })
            .collect();
        words.sort_by(|a, b| a.bbox.cy().total_cmp(&b.bbox.cy()));
        // (height of the line, columns with a word in it, those with a number)
        type Columns = std::collections::BTreeSet<usize>;
        let mut lines: Vec<(f32, Columns, Columns)> = Vec::new();
        for word in words {
            let col = xs.partition_point(|x| *x <= word.bbox.cx());
            let y = word.bbox.cy();
            if lines.last().is_none_or(|l| y - l.0 >= 0.5 * word.bbox.h) {
                lines.push((y, Columns::new(), Columns::new()));
            }
            let line = lines.last_mut().unwrap();
            line.1.insert(col);
            if word
                .text
                .starts_with(|c: char| c.is_ascii_digit() || "$€£(-–".contains(c))
                && word.text.contains(|c: char| c.is_ascii_digit())
            {
                line.2.insert(col);
            }
        }
        busy += usize::from(!lines.is_empty());
        let full = lines.iter().map(|l| l.1.len()).max().unwrap_or(0);
        let whole: Vec<_> = lines
            .iter()
            .filter(|l| full >= 2 && l.1.len() == full)
            .collect();
        let numbered = (1..=xs.len()).any(|col| {
            let held = whole.iter().filter(|l| l.2.contains(&col)).count();
            held >= 2 && held == whole.len()
        });
        let level = whole.len() >= 3 && whole.len() == lines.len();
        multiple += usize::from(numbered && whole.len() >= 2 || level);
    }
    multiple > 0 && 3 * multiple >= busy
}

/// Does text run through this place in more lines than it leaves open there?
fn runs(page: &PageInput, edge: &Stroke) -> bool {
    let beside: Vec<&Rect> = page
        .words
        .iter()
        .filter(|w| w.excluded.is_none() && !w.rotated)
        .map(|w| &w.bbox)
        .filter(|b| b.cy() > edge.from && b.cy() < edge.to)
        .filter(|b| b.right() > edge.at - 6.0 * b.h && b.x < edge.at + 6.0 * b.h)
        .collect();
    let (mut through, mut open) = (0, 0);
    for left in beside.iter().filter(|b| b.cx() < edge.at) {
        let next = beside
            .iter()
            .filter(|b| b.cx() >= edge.at && b.overlap_y(left) > 0.5 * b.h.min(left.h))
            .map(|b| b.x)
            .fold(f32::MAX, f32::min);
        let last = !beside.iter().any(|b| {
            b.cx() > left.cx() && b.cx() < edge.at && b.overlap_y(left) > 0.5 * b.h.min(left.h)
        });
        if last && next < f32::MAX {
            if next - left.right() < 0.4 * left.h {
                through += 1;
            } else {
                open += 1;
            }
        }
    }
    through > open
}

/// Boxes of one colour in rows and columns, nearly all with text: every box is
/// a cell.
fn latticed(page: &PageInput, rects: &[Rect]) -> bool {
    let columns = cluster(rects.iter().map(|r| r.x).collect(), 1.5);
    let rows = cluster(rects.iter().map(|r| r.y).collect(), 1.5);
    let filled = |r: &&Rect| page.words.iter().any(|w| r.contains_center(&w.bbox));
    columns.len() >= 2
        && rows.len() >= 2
        && rects.len() == columns.len() * rows.len()
        && rects.iter().all(|r| r.w >= 6.0 && r.h >= 6.0)
        && 4 * rects.iter().filter(filled).count() >= 3 * rects.len()
}

/// The strips of padding on both sides of a cell belong to the cell.
fn padded(rects: &mut Vec<Rect>) {
    const STRIP: f32 = 9.0;
    let (strips, mut cells): (Vec<Rect>, Vec<Rect>) =
        rects.iter().partition(|r| r.w <= STRIP && r.h > r.w);
    if strips.len() < 2 * cells.len() || cells.is_empty() {
        return;
    }
    let level = |a: &Rect, b: &Rect| (a.y - b.y).abs() <= 1.5 && (a.h - b.h).abs() <= 1.5;
    for cell in &mut cells {
        let beside = |right: bool| {
            strips.iter().find(|s| {
                let gap = if right {
                    s.x - cell.right()
                } else {
                    cell.x - s.right()
                };
                level(s, cell) && gap.abs() <= TOUCH
            })
        };
        let (Some(left), Some(right)) = (beside(false), beside(true)) else {
            return;
        };
        *cell = cell.union(left).union(right);
    }
    *rects = cells;
}

/// Boxes of one colour that stand side by side with the same edges in every
/// row are cells that touch. Padding around a cell never divides it evenly.
fn tiled(rects: &[Rect]) -> bool {
    let large: Vec<&Rect> = rects.iter().filter(|r| r.w >= 6.0 && r.h >= 6.0).collect();
    let same = |a: f32, b: f32| (a - b).abs() <= 1.5;
    large.len() >= 2
        && large.iter().all(|a| {
            large.iter().all(|b| {
                same(a.x, b.x) && same(a.right(), b.right())
                    || a.right() <= b.x + 1.5
                    || b.right() <= a.x + 1.5
            })
        })
        && large.iter().any(|a| !same(a.x, large[0].x))
}

/// The area that rectangles cover together.
fn spread(rects: &[Rect]) -> f32 {
    let mut ys: Vec<f32> = rects.iter().flat_map(|r| [r.y, r.bottom()]).collect();
    ys.sort_by(f32::total_cmp);
    ys.windows(2)
        .map(|band| {
            let middle = (band[0] + band[1]) / 2.0;
            let mut spans: Vec<(f32, f32)> = rects
                .iter()
                .filter(|r| r.y < middle && r.bottom() > middle)
                .map(|r| (r.x, r.right()))
                .collect();
            spans.sort_by(|a, b| a.0.total_cmp(&b.0));
            let (mut wide, mut reach) = (0.0, f32::MIN);
            for (from, to) in spans {
                wide += (to - from.max(reach)).max(0.0);
                reach = reach.max(to);
            }
            wide * (band[1] - band[0])
        })
        .sum()
}

/// Thick borders are painted as slim boxes. The padding strips of a shaded
/// cell have the colour of the cell and are no borders.
fn bars(page: &PageInput) -> Vec<Rect> {
    if page.tones.len() != page.fills.len() || page.fills.len() > 2000 {
        return Vec::new();
    }
    (0..page.fills.len())
        .filter(|&i| {
            let r = page.fills[i];
            let (short, long) = (r.w.min(r.h), r.w.max(r.h));
            r.finite()
                && (0.0..=4.5).contains(&short)
                && long >= 12.0
                && long >= 5.0 * short
                && stands_out(page, i)
        })
        .map(|i| {
            let r = page.fills[i];
            if r.w >= r.h {
                Rect::new(r.x, r.cy(), r.w, 0.0)
            } else {
                Rect::new(r.cx(), r.y, 0.0, r.h)
            }
        })
        .collect()
}

/// Whether a slim box differs from the larger boxes that it touches.
fn stands_out(page: &PageInput, slim: usize) -> bool {
    let (r, tone) = (page.fills[slim], page.tones[slim]);
    let mut beside = page
        .fills
        .iter()
        .zip(&page.tones)
        .filter(|(b, _)| b.w.min(b.h) > 4.5)
        .filter(|(b, _)| b.grow(1.0).intersection_area(&r) > 0.0)
        .map(|(_, tone)| *tone)
        .peekable();
    // White shows only on shading.
    (!white(tone) || beside.peek().is_some()) && !beside.any(|t| t == tone)
}

/// Boxes that touch or stand close to each other in a row or a column form one
/// group. The blank rows between stripes are added after the boxes.
fn joined(
    tiles: &[(Rect, u32)],
    within: &dyn Fn(&Rect) -> Vec<Rect>,
) -> (Vec<Rect>, Vec<Vec<usize>>) {
    const APART: f32 = 4.0;
    let same_width = |a: &Rect, b: &Rect, by: f32| {
        (a.x - b.x).abs() <= by && (a.right() - b.right()).abs() <= by
    };
    let mut tiles: Vec<Rect> = tiles.iter().map(|(r, _)| *r).collect();
    let painted = tiles.len();
    // The height of the blank rows between stripes, for each tile above one.
    let mut blanks: Vec<(usize, usize, Rect)> = Vec::new();
    let mut pairs = Vec::new();
    for i in 0..painted {
        for j in i + 1..painted {
            let (a, b) = (tiles[i], tiles[j]);
            let gap = b.y - a.bottom();
            let beside = (a.right() - b.x).abs().min((b.right() - a.x).abs()) <= APART
                && a.overlap_y(&b) >= 0.6 * a.h.min(b.h);
            let stacked = (-1.5..=APART).contains(&gap) && a.overlap_x(&b) >= 0.6 * a.w.min(b.w);
            if beside || stacked {
                pairs.push((i, j));
            } else if gap > APART && gap <= 1.6 * a.h.min(b.h) && same_width(&a, &b, 2.0) {
                let blank = Rect::from_edges(a.x, a.bottom(), a.right(), b.y);
                if !tiles
                    .iter()
                    .any(|t| t.intersection_area(&blank) > 0.1 * blank.area())
                {
                    blanks.push((i, j, blank));
                }
            }
        }
    }
    // Every second row is left white: a stripe has a blank row on both sides,
    // or its neighbour does. One gap alone separates two tables.
    let repeated = |i: usize, j: usize| blanks.iter().any(|(a, b, _)| *b == i || *a == j);
    for (i, j, blank) in &blanks {
        if repeated(*i, *j) && !within(blank).is_empty() {
            pairs.push((*i, tiles.len()));
            pairs.push((tiles.len(), *j));
            tiles.push(*blank);
        }
    }
    let mut parent: Vec<usize> = (0..tiles.len()).collect();
    for (i, j) in pairs {
        let (a, b) = (find(&mut parent, i), find(&mut parent, j));
        parent[a] = b;
    }
    let mut groups: std::collections::BTreeMap<usize, Vec<usize>> = Default::default();
    for index in 0..tiles.len() {
        let root = find(&mut parent, index);
        groups.entry(root).or_default().push(index);
    }
    let groups = groups.into_values().collect();
    (tiles, groups)
}

/// White on white paper cannot be seen.
fn white(tone: u32) -> bool {
    (0..3).all(|part| (tone >> (8 * part)) & 0xff >= 0xfa)
}

/// The edges of cells that are shaded instead of ruled. A cell counts when it
/// is one tile of a pattern: at least three tiles that touch side by side, one
/// above the other, or as stripes with blank rows between them, or a band that
/// ends at a drawn line of its own width. Most tiles must hold text. Bands
/// across the whole sheet, marked text and shaded prose are not cells.
fn painted_edges(page: &PageInput) -> Vec<(Rect, bool)> {
    if page.tones.len() != page.fills.len() || page.fills.len() > 2000 {
        return Vec::new();
    }
    let within = |r: &Rect| -> Vec<Rect> {
        let words = page.words.iter().map(|w| w.bbox);
        words.filter(|b| r.contains_center(b)).collect()
    };
    let marked = |r: &Rect| {
        let ink = within(r);
        let tall = ink.iter().map(|b| b.h).fold(0.0, f32::max);
        let wide = ink.iter().map(|b| b.right()).fold(r.x, f32::max)
            - ink.iter().map(|b| b.x).fold(r.right(), f32::min);
        r.h <= 1.5 * tall && wide >= r.w - tall
    };
    let same_width = |a: &Rect, b: &Rect, by: f32| {
        (a.x - b.x).abs() <= by && (a.right() - b.right()).abs() <= by
    };
    let mut tiles: Vec<(Rect, u32)> = surfaces(page)
        .into_iter()
        .filter(|(r, _)| r.w >= 6.0 && r.h >= 6.0 && r.w < 0.97 * page.width && !marked(r))
        .collect();
    tiles.sort_by(|a, b| a.0.y.total_cmp(&b.0.y).then(a.0.x.total_cmp(&b.0.x)));
    // White boxes among shaded ones are cells of the pattern. White boxes
    // around a few shaded ones cannot be seen on white paper.
    let (_, groups) = joined(&tiles, &within);
    let mut unseen: Vec<usize> = groups
        .iter()
        .filter(|group| {
            let tones = group.iter().filter_map(|&i| tiles.get(i));
            6 * tones.filter(|(_, tone)| !white(*tone)).count() < group.len()
        })
        .flatten()
        .copied()
        // A white box that others lie on is paper, too.
        .chain((0..tiles.len()).filter(|&i| {
            let mut others = tiles.iter().enumerate();
            others.any(|(j, (r, _))| j != i && tiles[i].0.contains_center(r))
        }))
        .filter(|&i| tiles.get(i).is_some_and(|(_, tone)| white(*tone)))
        .collect();
    unseen.sort_unstable();
    let mut index = 0;
    tiles.retain(|_| {
        index += 1;
        unseen.binary_search(&(index - 1)).is_err()
    });
    let tones: Vec<u32> = tiles.iter().map(|(_, tone)| *tone).collect();
    let painted = tiles.len();
    let (tiles, groups) = joined(&tiles, &within);
    let holds = |r: &Rect| !within(r).is_empty();
    // A stripe across all columns is a row when its text stands in pieces.
    let parted = |r: &Rect| {
        let mut ink = within(r);
        ink.sort_by(|a, b| a.x.total_cmp(&b.x));
        let mut reach = f32::MAX;
        ink.iter().any(|b| {
            let apart = b.x - reach > 1.5 * b.h;
            reach = if reach == f32::MAX {
                b.right()
            } else {
                reach.max(b.right())
            };
            apart
        })
    };
    let mut out = Vec::new();
    for group in &groups {
        let own: Vec<usize> = group.iter().copied().filter(|&i| i < painted).collect();
        let striped = group
            .iter()
            .all(|&i| same_width(&tiles[i], &tiles[group[0]], 2.0));
        let pattern = group.len() >= 3
            && 2 * own.iter().filter(|&&i| holds(&tiles[i])).count() >= own.len()
            && (!striped
                || 2 * group.iter().filter(|&&i| parted(&tiles[i])).count() >= group.len());
        for &index in group {
            let tile = tiles[index];
            let framed = || {
                holds(&tile)
                    && page.rules.iter().any(|r| {
                        r.h <= 1.5
                            && same_width(r, &tile, SNAP)
                            && (r.cy() - tile.y).abs().min((r.cy() - tile.bottom()).abs()) <= SNAP
                    })
            };
            if pattern || framed() {
                // Boxes of one colour that touch show no border between them.
                let seam = |x: f32, y: f32| {
                    let at = |r: &Rect| r.grow(TOUCH).contains_point(x, y);
                    index < painted
                        && (0..painted)
                            .any(|i| i != index && tones[i] == tones[index] && at(&tiles[i]))
                };
                let (x, y) = (tile.cx(), tile.cy());
                out.extend([
                    (Rect::new(tile.x, tile.y, tile.w, 0.0), !seam(x, tile.y)),
                    (
                        Rect::new(tile.x, tile.bottom(), tile.w, 0.0),
                        !seam(x, tile.bottom()),
                    ),
                    (Rect::new(tile.x, tile.y, 0.0, tile.h), !seam(tile.x, y)),
                    (
                        Rect::new(tile.right(), tile.y, 0.0, tile.h),
                        !seam(tile.right(), y),
                    ),
                ]);
            }
        }
    }
    out
}

/// Some producers stroke the thin rules but assemble heavier dividers
/// from rectangles, fitting a small tile at each junction. Treat only
/// long narrow fills meeting such tiles as rules. Do not use the small
/// tiles themselves as edges, or change the source objects. A strip in the
/// colour of the shaded cell beside it is the padding of that cell.
fn tiled_rules(page: &PageInput) -> Vec<Rect> {
    use std::collections::HashSet;
    let border = |v: f32| v > 1.5 && v <= SNAP;
    if page.rules.len() < 8
        || !(12..=32_000).contains(&page.fills.len())
        || !page.fills.iter().any(|r| border(r.w) && r.h >= 6.)
    {
        return Vec::new();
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
        return Vec::new();
    }
    let mut extra = Vec::new();
    let mut nrow = 0;
    let toned = page.tones.len() == page.fills.len();
    let shown = |i: usize| !toned || stands_out(page, i);
    for (i, r) in page.fills.iter().enumerate().filter(|(_, r)| r.finite()) {
        if border(r.h)
            && r.w >= 6.
            && (r.x.abs() < 0.5 || across.contains(&position(r.x, r.cy())))
            && ((page.width - r.right()).abs() < 0.5
                || across.contains(&position(r.right(), r.cy())))
            && shown(i)
        {
            extra.push(Rect::new(r.x, r.cy(), r.w, 0.));
            nrow += 1;
        } else if border(r.w)
            && r.h >= 6.
            && corners.contains(&position(r.x, r.y))
            && corners.contains(&position(r.x, r.bottom()))
            && (down.contains(&position(r.cx(), r.y))
                || down.contains(&position(r.cx(), r.bottom())))
            && shown(i)
        {
            extra.push(Rect::new(r.cx(), r.y, 0., r.h));
        }
    }
    if nrow < 2 || extra.len() - nrow < 2 || extra.len() > 2000 {
        return Vec::new();
    }
    extra
}

/// All grids of a page: from lines, from thick borders and from shading.
pub(crate) fn grids(page: &PageInput, captions: &[(Rect, bool)]) -> Vec<Grid> {
    let mut rules: Vec<Rect> = page
        .rules
        .iter()
        .filter(|r| !linked(page, r))
        .copied()
        .collect();
    rules.extend(bars(page));
    // The corner between two pieces of a border, painted as a dot or a dash.
    rules.extend(page.fills.iter().filter(|r| {
        let (short, long) = (r.w.min(r.h), r.w.max(r.h));
        short <= 1.0 && (1.5..6.0).contains(&long)
    }));
    let tiled = tiled_rules(page);
    let painted = painted_edges(page);
    let visible = {
        let mut lines = rules.clone();
        lines.extend(&tiled);
        lines.extend(painted.iter().filter(|(_, seen)| *seen).map(|(r, _)| *r));
        Visible::new(&lines)
    };
    rules.extend(painted.into_iter().map(|(r, _)| r));
    let plain = rules.len();
    rules.extend(&tiled);
    let mut h = strokes(&rules, true);
    let mut v = strokes(&rules, false);
    // An optional reconstruction must never push an otherwise usable
    // grid over the stroke budget.
    if h.0.len() + v.0.len() > 4000 && !tiled.is_empty() {
        rules.truncate(plain);
        h = strokes(&rules, true);
        v = strokes(&rules, false);
    }
    let (mut horizontal, h_breaks) = h;
    let (mut vertical, v_breaks) = v;
    if horizontal.len() + vertical.len() > 4000 {
        return Vec::new();
    }
    // Vertical borders that break at the same heights imply row edges between
    // them, and likewise for horizontal borders and column edges.
    if h_breaks.len() + v_breaks.len() <= 2000 {
        let rows = left_out(
            implied(&v_breaks, &vertical, &horizontal),
            &horizontal,
            &vertical,
        );
        let columns = left_out(
            implied(&h_breaks, &horizontal, &vertical),
            &vertical,
            &horizontal,
        );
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
        let (mut hs, mut vs) = (hs, vs);
        let left = hs.iter().map(|s| s.from).fold(f32::MAX, f32::min);
        let right = hs.iter().map(|s| s.to).fold(f32::MIN, f32::max);
        let mut top = hs.iter().map(|s| s.at).fold(f32::MAX, f32::min);
        let mut bottom = hs.iter().map(|s| s.at).fold(f32::MIN, f32::max);
        // Lines above the names, below them and below the last row, broken at
        // the columns: the rows between two lines are not drawn.
        let stacked = !vs.is_empty() && vs.iter().all(|v| !v.drawn) && stacked(page, &hs, &vs);
        // A place at which only borders break is no column when text runs
        // through it.
        if vs.iter().any(|v| !v.drawn) {
            let drawn: Vec<f32> = vs.iter().filter(|v| v.drawn).map(|v| v.at).collect();
            vs.retain(|v| {
                v.drawn || drawn.iter().any(|x| (x - v.at).abs() <= SNAP) || !runs(page, v)
            });
        }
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
        // Shading as wide as the lines closes the outer rows through which a
        // divider runs.
        let past = |y: f32| y < top - 6.0 || y > bottom + 6.0;
        let mut shaded: Vec<f32> = page
            .fills
            .iter()
            .filter(|r| (r.x - left).abs() <= SNAP && (r.right() - right).abs() <= SNAP)
            .flat_map(|r| [r.y, r.bottom()])
            .filter(|&y| {
                past(y)
                    && vs.iter().any(|v| {
                        v.drawn
                            && v.at > left + SNAP
                            && v.at < right - SNAP
                            && v.from <= y + SNAP
                            && v.to >= y - SNAP
                    })
            })
            .collect();
        shaded.sort_by(f32::total_cmp);
        shaded.dedup_by(|a, b| *a - *b <= SNAP);
        for at in shaded {
            hs.push(Stroke {
                drawn: true,
                at,
                from: left,
                to: right,
            });
            top = top.min(at);
            bottom = bottom.max(at);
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
            // An edge between columns that nobody drew ends at a row whose text
            // runs through it.
            let bands = |edge: &Stroke| -> Vec<Stroke> {
                if edge.drawn {
                    return vec![*edge];
                }
                ys.windows(2)
                    .map(|band| Stroke {
                        from: edge.from.max(band[0]),
                        to: edge.to.min(band[1]),
                        ..*edge
                    })
                    .filter(|piece| piece.to > piece.from && !runs(page, piece))
                    .collect()
            };
            let vs: Vec<Stroke> = vs.iter().flat_map(bands).collect();
            let (cells, ambiguous) = grid_cells(&hs, &vs, &xs, &ys);
            let rows_only = cols > 1
                && cells
                    .iter()
                    .all(|c| c.col == 0 && c.colspan as usize == cols)
                || cols == 1;
            let solid = !rows_only && !ambiguous && visible.hold(&cells);
            Some(Grid {
                bbox: Rect::from_edges(left, top, right, bottom),
                rows: rows as u32,
                cols: cols as u32,
                cells,
                rows_only,
                ambiguous,
                solid,
                stacked,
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
    spaced(&mut out);
    out.sort_by(|a, b| a.bbox.y.total_cmp(&b.bbox.y));
    out
}

/// Web pages frame every cell on its own and leave a small space between the
/// frames. Frames in rows and columns are one grid.
fn spaced(grids: &mut Vec<Grid>) {
    const SPACE: f32 = 5.0;
    let boxes: Vec<usize> = (0..grids.len())
        .filter(|&i| grids[i].cells.len() == 1 && grids[i].bbox.h >= 6.0)
        .collect();
    let mut parent: Vec<usize> = (0..boxes.len()).collect();
    for i in 0..boxes.len() {
        for j in i + 1..boxes.len() {
            let (a, b) = (grids[boxes[i]].bbox, grids[boxes[j]].bbox);
            if a.grow(SPACE).intersection_area(&b) > 0.0 && a.intersection_area(&b) < 1.0 {
                let (a, b) = (find(&mut parent, i), find(&mut parent, j));
                parent[b] = a;
            }
        }
    }
    let mut groups: std::collections::BTreeMap<usize, Vec<usize>> = Default::default();
    for (i, own) in boxes.iter().enumerate() {
        let root = find(&mut parent, i);
        groups.entry(root).or_default().push(*own);
    }
    let mut gone = Vec::new();
    for group in groups.into_values().filter(|g| g.len() >= 4) {
        let rects: Vec<Rect> = group.iter().map(|&i| grids[i].bbox).collect();
        let track = |ends: Vec<f32>| -> Vec<f32> {
            cluster(ends, SPACE).into_iter().map(|(at, _)| at).collect()
        };
        let xs = track(rects.iter().flat_map(|r| [r.x, r.right()]).collect());
        let ys = track(rects.iter().flat_map(|r| [r.y, r.bottom()]).collect());
        let at = |edges: &[f32], value: f32| edges.iter().position(|e| (e - value).abs() <= SPACE);
        let cells: Option<Vec<GridCell>> = rects
            .iter()
            .map(|r| {
                let (left, right) = (at(&xs, r.x)?, at(&xs, r.right())?);
                let (top, bottom) = (at(&ys, r.y)?, at(&ys, r.bottom())?);
                (right > left && bottom > top).then(|| GridCell {
                    row: top as u32,
                    col: left as u32,
                    rowspan: (bottom - top) as u32,
                    colspan: (right - left) as u32,
                    rect: Rect::from_edges(xs[left], ys[top], xs[right], ys[bottom]),
                })
            })
            .collect();
        let Some(mut cells) = cells else { continue };
        let (rows, cols) = (ys.len() - 1, xs.len() - 1);
        let held: u32 = cells.iter().map(|c| c.rowspan * c.colspan).sum();
        if rows < 2 || cols < 2 || held as usize != rows * cols {
            continue;
        }
        cells.sort_by_key(|c| (c.row, c.col));
        grids.push(Grid {
            bbox: union_all(rects),
            rows: rows as u32,
            cols: cols as u32,
            cells,
            rows_only: false,
            ambiguous: false,
            solid: true,
            stacked: false,
            row_edges: ys,
            with_implied_edges: None,
        });
        gone.extend(group);
    }
    let mut index = 0;
    grids.retain(|_| {
        index += 1;
        !gone.contains(&(index - 1))
    });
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
