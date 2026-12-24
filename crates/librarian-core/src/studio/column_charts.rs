//! Find a vertical column chart whose printed data labels were read as a
//! sparse table. The tick scale, the printed labels and the column fills must
//! agree. Keep the whole printed plot as a crop, and its labels in reading order.
//! No value or series name is inferred from shape or colour.
use super::axes::value_axes;
use super::{Block, Layer, from_words, visual_rows};
use crate::layout::{Evidence, Origin, PageInput, Rect, Role, Word};

const MAX_SHAPES: usize = 1024;
const MAX_LABELS: usize = 128;

struct Label {
    bbox: Rect,
    value: f32,
}

impl Label {
    fn new(word: &Word) -> Option<Self> {
        let s = word.text.trim();
        let s = s.strip_suffix('%').unwrap_or(s);
        if !s.bytes().all(|c| c.is_ascii_digit() || c == b'.') {
            return None;
        }
        let value = s.parse::<f32>().ok()?;
        if !value.is_finite() || value < 0. {
            return None;
        }
        let bbox = word.bbox;
        Some(Self { bbox, value })
    }
}

/// Position of printed values on the page, measured from the tick labels.
struct Scale {
    zero: f32,
    unit: f32,
    /// Allows for rounded labels and for ticks set slightly off their line.
    near: f32,
}

impl Scale {
    fn y(&self, value: f32) -> f32 {
        self.zero - value * self.unit
    }

    fn meets(&self, a: f32, b: f32) -> bool {
        (a - b).abs() <= self.near
    }
}

fn covers(outer: &Rect, inner: &Rect, slack: f32) -> bool {
    outer.x <= inner.x + slack
        && outer.y <= inner.y + slack
        && outer.right() >= inner.right() - slack
        && outer.bottom() >= inner.bottom() - slack
}

fn native(w: &Word) -> bool {
    w.origin == Origin::Native
        && w.excluded.is_none()
        && !w.hidden
        && !w.rotated
        && w.bbox.finite()
        && w.size.is_finite()
        && w.size > 0.
}

/// Labels printed inside their segments. Each segment must start at the sum of
/// the labels below it. It may run on behind the next one, except at the top.
fn stacked(bars: &mut [Rect], labels: &[Label], scale: &Scale) -> bool {
    bars.sort_unstable_by(|a, b| a.x.total_cmp(&b.x));
    let (mut edge, mut columns, mut used) = (f32::NEG_INFINITY, 0, 0);
    for column in bars.chunk_by_mut(|a, b| b.x - a.x <= scale.near) {
        let first = column[0];
        let mut own: Vec<_> = labels
            .iter()
            .filter(|l| first.x < l.bbox.cx() && l.bbox.cx() < first.right())
            .collect();
        if first.x < edge
            || own.len() != column.len()
            || column.iter().any(|r| !scale.meets(r.w, first.w))
        {
            return false;
        }
        column.sort_unstable_by(|a, b| b.bottom().total_cmp(&a.bottom()));
        own.sort_unstable_by(|a, b| b.bbox.cy().total_cmp(&a.bbox.cy()));
        let mut sum = 0.;
        for (r, l) in column.iter().zip(&own) {
            let seated = scale.meets(r.bottom(), scale.y(sum));
            sum += l.value;
            if !seated || !r.contains_center(&l.bbox) || r.y > scale.y(sum) + scale.near {
                return false;
            }
        }
        if !scale.meets(column[column.len() - 1].y, scale.y(sum)) {
            return false;
        }
        edge = first.right();
        columns += 1;
        used += own.len();
    }
    columns >= 2 && used == labels.len()
}

/// Labels floating a constant distance above their columns. A fill can be one
/// column or the outline of a series drawn as one path. Either way it stands on
/// zero, peaks at a printed label and ends evenly around its outer labels.
fn grouped(bars: &[Rect], labels: &[Label], scale: &Scale, size: f32) -> bool {
    let gap = |l: &Label| scale.y(l.value) - l.bbox.bottom();
    let Some(usual) = labels.first().map(gap) else {
        return false;
    };
    let above = |r: &Rect, l: &Label| l.value > 0. && r.x < l.bbox.cx() && l.bbox.cx() < r.right();
    bars.len() >= 2
        && (0. ..=2. * size).contains(&usual)
        && labels.iter().all(|l| {
            let carried = |r: &Rect| above(r, l) && r.y <= scale.y(l.value) + scale.near;
            scale.meets(gap(l), usual) && (l.value == 0. || bars.iter().any(carried))
        })
        && bars.iter().all(|r| {
            let (mut left, mut right, mut peak) = (f32::INFINITY, f32::INFINITY, false);
            for l in labels.iter().filter(|l| above(r, l)) {
                left = left.min(l.bbox.cx() - r.x);
                right = right.min(r.right() - l.bbox.cx());
                peak |= scale.meets(r.y, scale.y(l.value));
            }
            peak && left > scale.near
                && scale.meets(left, right)
                && scale.meets(r.bottom(), scale.zero)
        })
}

/// The table's words, when it is sparse and holds one plain number per cell.
fn data_labels(page: &PageInput, b: &Block) -> Option<Vec<Label>> {
    let e = &b.element;
    let slots = e.rows.checked_mul(e.cols)? as usize;
    if b.layer != Layer::Content
        || b.removed
        || b.edited
        || e.page != page.number
        || e.role != Role::Table
        || e.evidence == Evidence::Declared
        || e.cells.len() > 4096
        || e.continues
        || !e.bbox.finite()
        || !(4..=4096).contains(&slots)
        || !(4..=MAX_LABELS).contains(&e.words.len())
        || e.words.len() * 4 > slots * 3
        || e.cells
            .iter()
            .any(|c| c.words.len() > 1 || c.words.is_empty() != c.text.trim().is_empty())
        || !e.cells.iter().flat_map(|c| &c.words).eq(&e.words)
    {
        return None;
    }
    let labels: Vec<Label> = e
        .words
        .iter()
        .map(|&i| {
            let w = page.words.get(i as usize).filter(|w| native(w))?;
            Label::new(w)
        })
        .collect::<Option<_>>()?;
    let mut values: Vec<f32> = labels.iter().map(|l| l.value).collect();
    values.sort_unstable_by(f32::total_cmp);
    values.dedup();
    (values.len() >= 3).then_some(labels)
}

struct Plot {
    frame: Rect,
    axis: Rect,
    size: f32,
}

impl Plot {
    /// A second line can finish a category name. Read it with the first
    /// line only when every group has a centered heading over the data,
    /// and the continuation fits just below a strict subset of them.
    fn wrap_categories(
        &self,
        page: &PageInput,
        captions: &[Vec<u32>],
        values: &[Vec<u32>],
    ) -> Option<Vec<u32>> {
        let [first, second, ..] = captions else {
            return None;
        };
        let rect = |i: u32| page.words[i as usize].bbox;
        let close = |&a: &u32, &b: &u32| rect(b).x - rect(a).right() <= 0.6 * self.size;
        let span = |row: &[u32]| rect(row[0]).union(&rect(row[row.len() - 1]));
        let mut names: Vec<_> = first.chunk_by(close).map(|part| part.to_vec()).collect();
        let tails: Vec<_> = second.chunk_by(close).collect();
        if names.len() != values.len() || tails.is_empty() || tails.len() >= names.len() {
            return None;
        }
        for (data, name) in values.iter().zip(&names) {
            if (span(data).cx() - span(name).cx()).abs() > self.size {
                return None;
            }
        }
        let mut next = names.iter_mut();
        for tail in tails {
            let r = span(tail);
            let name = next.find(|name| (span(name).cx() - r.cx()).abs() <= self.size / 2.)?;
            let leading = r.cy() - span(name).cy();
            if !(0.8 * self.size..=1.6 * self.size).contains(&leading) {
                return None;
            }
            name.extend_from_slice(tail);
        }
        // A centered axis title can sit right under the middle column.
        // Only fold lines when both positions and the original PDF word
        // sequence place the continuation within the category list.
        let joined: Vec<u32> = names.into_iter().flatten().collect();
        joined
            .windows(2)
            .all(|ids| ids[0].checked_add(1) == Some(ids[1]))
            .then_some(joined)
    }

    /// Read the scale separately from the data. Never turn a run of prose
    /// beside or below the chart into image text just because it shares a
    /// background. Outside the axis and data we only accept short labels
    /// under the baseline with clear gaps between groups of words.
    fn lines(&self, page: &PageInput, ids: Vec<u32>, data: &[u32]) -> Option<Vec<Vec<u32>>> {
        let word = |i: u32| &page.words[i as usize];
        let rect = |i: u32| word(i).bbox;
        let mut ticks = Vec::new();
        let mut below = Vec::new();
        for i in ids {
            if data.contains(&i) {
                continue;
            }
            let r = rect(i);
            if self.axis.contains_center(&r) {
                ticks.push(i);
            } else if r.cy() > self.axis.bottom()
                && r.x > self.axis.right()
                && word(i).size <= 1.3 * self.size
            {
                below.push(i);
            } else {
                return None;
            }
        }
        let captions = visual_rows(page, below);
        if captions.len() > 4 {
            return None;
        }
        for line in &captions {
            let close = |&a: &u32, &b: &u32| rect(b).x - rect(a).right() <= 0.6 * self.size;
            for run in line.chunk_by(close) {
                if run.len() > 5
                    || rect(*run.last()?).right() - rect(run[0]).x > 0.35 * self.frame.w
                {
                    return None;
                }
            }
        }
        ticks.sort_by(|&a, &b| rect(a).cy().total_cmp(&rect(b).cy()));
        let mut lines = vec![ticks];
        let mut values = data.to_vec();
        values.sort_by(|&a, &b| rect(a).cx().total_cmp(&rect(b).cx()));
        // A stack reads top to bottom. Adjacent columns read left to
        // right. Only a wide gutter separates groups of printed values.
        for group in values.chunk_by_mut(|&a, &b| rect(b).cx() - rect(a).cx() <= 4. * self.size) {
            for stack in group.chunk_by_mut(|&a, &b| rect(b).cx() - rect(a).cx() <= self.size / 3.)
            {
                stack.sort_by(|&a, &b| rect(a).cy().total_cmp(&rect(b).cy()));
            }
            lines.push(group.to_vec());
        }
        if let Some(names) = self.wrap_categories(page, &captions, &lines[1..]) {
            lines.push(names);
            lines.extend(captions.into_iter().skip(2));
        } else {
            lines.extend(captions);
        }
        Some(lines)
    }
}

fn plot(page: &PageInput, blocks: &[Block], at: usize, axes: &[(Rect, f32)]) -> Option<Plot> {
    let labels = data_labels(page, &blocks[at])?;
    let table = blocks[at].element.bbox;

    // Exactly one scale beside the table, on its left.
    let beside: Vec<_> = axes
        .iter()
        .copied()
        .filter(|(r, size)| {
            r.overlap_y(&table) > 0.
                && table.x - r.right() <= 3. * size
                && r.x - table.right() <= 3. * size
        })
        .collect();
    let &[(axis, size)] = beside.as_slice() else {
        return None;
    };
    let mut ticks: Vec<Label> = page
        .words
        .iter()
        .filter(|w| native(w) && axis.contains_center(&w.bbox))
        .map(Label::new)
        .collect::<Option<_>>()?;
    ticks.sort_unstable_by(|a, b| a.bbox.cy().total_cmp(&b.bbox.cy()));
    let (top, zero) = (ticks.first()?, ticks.last()?);
    let (ceiling, floor) = (top.bbox.cy(), zero.bbox.cy());
    if ticks.len() < 4 || zero.value != 0. || top.value <= 0. || floor <= ceiling {
        return None;
    }
    let near = size / 3.;
    let scale = Scale {
        zero: floor,
        unit: (floor - ceiling) / top.value,
        near,
    };
    if axis.right() > table.x + near
        || table.y < ceiling - size
        || table.bottom() > floor + size
        || !ticks
            .iter()
            .all(|t| scale.meets(t.bbox.cy(), scale.y(t.value)))
    {
        return None;
    }

    // An axis line may stand at the left. Any other upright is a cell border,
    // and a horizontal line that misses every tick is a row border.
    let upright = |r: &Rect| {
        r.w <= near
            && r.h >= size
            && r.cx() > table.x + size
            && r.cx() < table.right() + near
            && r.overlap_y(&table) > 0.
    };
    let row = |r: &Rect| {
        r.h <= near
            && r.w >= size
            && r.x < table.right()
            && r.right() > table.x
            && (table.y - near..=table.bottom() + near).contains(&r.cy())
            && !ticks.iter().any(|t| scale.meets(t.bbox.cy(), r.cy()))
    };
    if page.rules.iter().chain(&page.drawings).any(upright) || page.rules.iter().any(row) {
        return None;
    }

    // Apart from a panel behind the whole plot, every fill must be explained.
    let mut bars: Vec<Rect> = page
        .fills
        .iter()
        .copied()
        .filter(|r| r.intersection_area(&table) > 0. && !covers(r, &table, near))
        .collect();
    if bars.len() > MAX_LABELS
        || !(stacked(&mut bars, &labels, &scale) || grouped(&bars, &labels, &scale, size))
    {
        return None;
    }

    // Require an enclosing picture or an explicit background panel. A
    // neighbouring paragraph must never be pulled in by extending a crop.
    let ink = axis.union(&table);
    let frame = blocks
        .iter()
        .filter(|b| b.visible() && b.element.role == Role::Picture)
        .map(|b| b.element.bbox)
        .chain(page.fills.iter().copied())
        .filter(|r| covers(r, &ink, 0.) && r.w <= 1.5 * ink.w && r.h <= 2. * ink.h)
        .min_by(|a, b| a.area().total_cmp(&b.area()))?;
    if !frame.finite()
        || frame.x < 0.
        || frame.y < 0.
        || frame.right() > page.width
        || frame.bottom() > page.height
        || page.images.iter().any(|r| r.intersection_area(&frame) > 0.)
    {
        return None;
    }
    Some(Plot { frame, axis, size })
}

// Require one owner for every word in the panel. Preserve the old blocks as
// evidence, including the parser's cell addresses. Only the new crop is visible.
fn assemble(
    page: &PageInput,
    blocks: &[Block],
    at: usize,
    plot: Plot,
) -> Option<(Block, Vec<usize>)> {
    let area = plot.frame;
    let mut owned = Vec::new();
    let mut ids = Vec::new();
    let mut picture = None;
    for (i, b) in blocks.iter().enumerate() {
        let e = &b.element;
        if !b.visible() || area.intersection_area(&e.bbox) == 0. {
            continue;
        }
        if b.edited
            || b.marker.is_some()
            || b.layer != Layer::Content
            || e.image_asset.is_some()
            || !covers(&area, &e.bbox, 0.)
            || e.continues
            || (e.words.is_empty() && !e.text.is_empty())
        {
            return None;
        }
        match e.role {
            Role::Table if i == at => (),
            Role::Picture if e.bbox == area && picture.is_none() => picture = Some(b),
            Role::Footnote | Role::Paragraph => (),
            _ => return None,
        }
        ids.extend_from_slice(&e.words);
        owned.push(i);
    }
    if !(2..=64).contains(&owned.len()) || ids.len() > 512 {
        return None;
    }
    ids.sort_unstable();
    let mut inside = page
        .words
        .iter()
        .enumerate()
        .filter(|(_, w)| w.excluded.is_none() && area.contains_center(&w.bbox));
    if !inside
        .clone()
        .map(|(i, _)| i as u32)
        .eq(ids.iter().copied())
        || !inside.all(|(_, w)| native(w))
    {
        return None;
    }

    let lines = plot.lines(page, ids, &blocks[at].element.words)?;
    let labels = lines
        .iter()
        .map(|line| {
            line.iter()
                .map(|&i| page.words[i as usize].text.trim())
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect::<Vec<_>>()
        .join("\n");
    let id = format!("{}-plot", blocks[at].element.id);
    let mut art = from_words(
        page,
        id,
        Role::Picture,
        lines.into_iter().flatten().collect(),
    );
    art.text = labels;
    art.bbox = area;
    let mut chart = Block::new(art, Layer::Content);
    chart.caption_id = picture.and_then(|b| b.caption_id.clone());
    Some((chart, owned))
}

pub(super) fn refine(page: &PageInput, blocks: &mut Vec<Block>, start: usize) {
    if page.fills.len() < 2
        || page.words.len() > 4096
        || blocks.len() - start > 512
        || [&page.fills, &page.rules, &page.drawings, &page.images]
            .iter()
            .any(|shapes| shapes.len() > MAX_SHAPES)
        || !blocks[start..]
            .iter()
            .any(|b| b.visible() && b.element.role == Role::Table)
    {
        return;
    }
    let words: Vec<_> = page.words.iter().filter(|w| native(w)).collect();
    let axes = value_axes(&words, false);
    if axes.is_empty() || axes.len() > 16 {
        return;
    }
    for i in (start..blocks.len()).rev() {
        let current = &blocks[start..];
        let Some(panel) = plot(page, current, i - start, &axes) else {
            continue;
        };
        let Some((art, owned)) = assemble(page, current, i - start, panel) else {
            continue;
        };
        for j in owned {
            blocks[start + j].layer = Layer::Evidence;
        }
        blocks.insert(i, art);
    }
}
