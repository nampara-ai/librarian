//! Independent numeric columns can preserve row positions when OCR
//! baselines split a record. Require agreement before attaching labels.
mod amounts;

use super::{Ctx, Line, TableNode, intact, median, series, split_line, word_size};
use crate::layout::geom::{Rect, union_all};

fn number(s: &str) -> bool {
    series::field(s)
        && s.contains(char::is_numeric)
        && !s.starts_with(['.', ','])
        && !s.ends_with(['.', ','])
}

// Separate the recurring vertical runs by actual whitespace. Only
// numeric words vote. Isolated numbers in a caption do not make a run.
fn columns(ctx: &Ctx, ids: &[u32], em: f32) -> Vec<Vec<u32>> {
    let mut numbers: Vec<_> = ids
        .iter()
        .copied()
        .filter(|&i| number(&ctx.word(i).text))
        .collect();
    let bx = |i| ctx.word(i).bbox;
    numbers.sort_by(|&a, &b| bx(a).x.total_cmp(&bx(b).x));
    let mut cols = Vec::new();
    let mut rest = numbers.as_slice();
    while let Some(&id) = rest.first() {
        let mut right = bx(id).right();
        let mut len = 1;
        while len < rest.len() && bx(rest[len]).x - right < 0.6 * em {
            right = right.max(bx(rest[len]).right());
            len += 1;
        }
        if len >= 4 {
            let mut col = rest[..len].to_vec();
            col.sort_by(|&a, &b| bx(a).cy().total_cmp(&bx(b).cy()));
            cols.push(col);
        }
        rest = &rest[len..];
    }
    cols
}

// Estimate row spacing down each column. Measure tilt across neighbors
// close enough that a tilt of a few degrees cannot skip a whole record.
#[derive(Clone, Copy)]
struct Axes {
    em: f32,
    pitch: f32,
    slope: f32,
}

impl Axes {
    fn level(self, b: Rect) -> f32 {
        b.cy() - self.slope * b.cx()
    }
}

fn axes(ctx: &Ctx, cols: &[Vec<u32>], em: f32) -> Option<Axes> {
    let bx = |i| ctx.word(i).bbox;
    let mut steps = Vec::new();
    for col in cols {
        let mut gaps: Vec<_> = col
            .windows(2)
            .map(|w| bx(w[1]).cy() - bx(w[0]).cy())
            .collect();
        let pitch = median(&mut gaps);
        if !pitch.is_finite() || pitch < em {
            return None;
        }
        steps.push(pitch);
    }
    let pitch = median(&mut steps);
    let mut slopes = Vec::new();
    for pair in cols.windows(2) {
        for &i in &pair[0] {
            let a = bx(i);
            let right = &pair[1];
            let at = right.partition_point(|&j| bx(j).cy() < a.cy());
            let b = right[at.saturating_sub(1)..(at + 1).min(right.len())]
                .iter()
                .map(|&j| bx(j))
                .min_by(|x, y| (x.cy() - a.cy()).abs().total_cmp(&(y.cy() - a.cy()).abs()))?;
            let dx = b.cx() - a.cx();
            let dy = b.cy() - a.cy();
            if dx >= 2. * em && dy.abs() < 0.35 * pitch && dy.abs() <= 0.07 * dx {
                slopes.push(dy / dx);
            }
        }
    }
    (slopes.len() >= 4).then(|| Axes {
        em,
        pitch,
        slope: median(&mut slopes),
    })
}

struct Row {
    y: f32,
    values: Vec<Option<u32>>,
    labels: Vec<u32>,
    fragments: Vec<u32>,
}

// Each occupied position must be corroborated by another column.
// No column may contribute twice. Missing cells stay at their addresses.
fn agree(cols: &[Vec<u32>], level: impl Fn(u32) -> f32, pitch: f32) -> Option<Vec<Row>> {
    let mut events: Vec<_> = cols
        .iter()
        .enumerate()
        .flat_map(|(k, c)| c.iter().map(move |&id| (k, id)))
        .collect();
    events.sort_by(|a, b| level(a.1).total_cmp(&level(b.1)));
    let mut rows = Vec::new();
    let mut rest = events.as_slice();
    while let Some(&(_, id)) = rest.first() {
        let first = level(id);
        let count = rest.partition_point(|&(_, i)| level(i) - first <= 0.38 * pitch);
        let group = &rest[..count];
        let end = level(group.last()?.1);
        rest = &rest[count..];
        // Starting the partition at the bottom must lead to the same
        // groups. A short gap across this cut admits a competing grouping.
        if let Some(&(_, next)) = rest.first()
            && level(next) - end <= 0.38 * pitch
        {
            return None;
        }
        if count < 2 {
            continue;
        }
        let y = (first + end) * 0.5;
        let mut values = vec![None; cols.len()];
        for &(k, id) in group {
            if values[k].replace(id).is_some() {
                return None;
            }
        }
        rows.push(Row {
            y,
            values,
            labels: Vec::new(),
            fragments: Vec::new(),
        });
    }
    if !(4..=400).contains(&rows.len()) {
        return None;
    }
    // A document date can provide two numbers above the actual header.
    if rows[1].y - rows[0].y > 2.2 * pitch {
        rows.remove(0);
    }
    if rows.len() < 4
        || rows
            .windows(2)
            .any(|r| !(0.55 * pitch..2.1 * pitch).contains(&(r[1].y - r[0].y)))
    {
        return None;
    }
    Some(rows)
}

fn headings(ctx: &Ctx, ids: &[u32], n: usize, first: f32, axes: Axes) -> Option<Vec<Line>> {
    let Axes { em, pitch, .. } = axes;
    let bx = |i| ctx.word(i).bbox;
    let level = |i| axes.level(bx(i));
    // Require one printed name for each column. A nearby second tier
    // belongs to the grouped heading reader.
    let top = ids
        .iter()
        .map(|&i| level(i))
        .filter(|&y| y < first - 0.55 * pitch)
        .max_by(f32::total_cmp)?;
    if first - top > 2.2 * pitch {
        return None;
    }
    let header = Line::build(
        ctx,
        ids.iter()
            .copied()
            .filter(|&i| (level(i) - top).abs() <= 0.8 * em && level(i) < first - 0.55 * pitch)
            .collect(),
    );
    if header.words.len() > 240 {
        return None;
    }
    let names = split_line(ctx, &header, 0.8);
    if names.len() != n + 1
        || names.iter().any(|l| {
            !l.words
                .iter()
                .any(|&i| ctx.word(i).text.contains(char::is_alphabetic))
        })
    {
        return None;
    }
    if ids.iter().any(|&i| {
        level(i) < top - 0.8 * em
            && level(i) > top - 1.35 * pitch.min(first - top)
            && bx(i).right() >= names[1].bbox.x
    }) {
        return None;
    }

    Some(names)
}

fn tracks(ctx: &Ctx, rows: &[Row], names: &[Line], axes: Axes) -> Option<Vec<Rect>> {
    let Axes { em, slope, .. } = axes;
    let bx = |i| ctx.word(i).bbox;
    // Certify the column positions from numeric votes alone.
    let mut tracks = Vec::new();
    for (k, name) in names.iter().skip(1).enumerate() {
        let mut boxes = Vec::new();
        for row in rows {
            if let Some(id) = row.values[k] {
                boxes.push(bx(id));
            }
        }
        if boxes.len() < 4 || boxes.len() * 2 < rows.len() {
            return None;
        }
        let span = union_all(boxes.iter().copied());
        let spread = |f: fn(&Rect) -> f32| {
            let mut lo = f32::INFINITY;
            let mut hi = f32::NEG_INFINITY;
            for b in &boxes {
                let x = f(b) + slope * b.cy();
                lo = lo.min(x);
                hi = hi.max(x);
            }
            hi - lo
        };
        if spread(Rect::right)
            .min(spread(Rect::cx))
            .min(spread(|b| b.x))
            > em
        {
            return None;
        }
        if name.bbox.overlap_x(&span) == 0. && (name.bbox.cx() - span.cx()).abs() > 4. * em {
            return None;
        }
        tracks.push(span);
    }
    // No column boundary can depend on a single pair of readings.
    if (1..tracks.len()).any(|k| {
        rows.iter()
            .filter(|row| row.values[k - 1].is_some() && row.values[k].is_some())
            .count()
            < 2
    }) {
        return None;
    }
    let mut right = names[0].bbox.right();
    for (track, name) in tracks.iter().zip(&names[1..]) {
        let combined = track.union(&name.bbox);
        if combined.x - right < 0.45 * em {
            return None;
        }
        right = combined.right();
    }
    Some(tracks)
}

// Require a single owner even for tokens that supplied no numeric vote.
// A fragment may occupy a blank only inside the established column.
fn bind(
    ctx: &Ctx,
    ids: &[u32],
    rows: &mut [Row],
    names: &[Line],
    tracks: &[Rect],
    axes: Axes,
) -> Option<()> {
    let Axes { em, pitch, .. } = axes;
    let first = rows.first()?.y;
    let last = rows.last()?.y;
    let bx = |i| ctx.word(i).bbox;
    let mut used = vec![false; ctx.page.words.len()];
    for id in rows.iter().flat_map(|row| row.values.iter().flatten()) {
        used[*id as usize] = true;
    }
    let stub_end = tracks[0].x.min(names[1].bbox.x) - 0.45 * em;
    for &id in ids {
        if used[id as usize] {
            continue;
        }
        let y = axes.level(bx(id));
        if y < first - 0.55 * pitch || y > last + 0.55 * pitch {
            if y > last
                && y - last < 1.7 * pitch
                && bx(id).right() >= stub_end
                && (ctx.word(id).text.contains(char::is_numeric)
                    || amounts::fragment(&ctx.word(id).text))
            {
                return None;
            }
            continue;
        }
        let at = rows.partition_point(|r| r.y < y);
        let mut candidates = (at.saturating_sub(1)..(at + 1).min(rows.len()))
            .filter(|&r| (rows[r].y - y).abs() < 0.54 * pitch);
        let r = candidates.next()?;
        if candidates.next().is_some() {
            return None;
        }
        let s = &ctx.word(id).text;
        if amounts::fragment(s) {
            // A dash in an empty field has no partner to check against.
            // Project the row to the mark and respect short local rules.
            let b = bx(id);
            let center = rows[r].y + axes.slope * b.cx();
            if (y - rows[r].y).abs() > 0.3 * pitch
                || ctx.page.rules.iter().any(|rule| {
                    rule.w > rule.h
                        && rule.cy() > center.min(b.cy())
                        && rule.cy() < center.max(b.cy())
                        && rule.overlap_x(&b) > 0.
                })
            {
                return None;
            }
            rows[r].fragments.push(id);
        } else if bx(id).right() < stub_end {
            if series::field(s) && !s.bytes().all(|c| c.is_ascii_digit()) {
                return None;
            }
            rows[r].labels.push(id);
        } else {
            // Preserve an opaque OCR reading only inside an independently
            // established slot. It cannot create a row or a column.
            if number(s)
                || !s.chars().all(char::is_alphanumeric)
                || (y - rows[r].y).abs() > 0.3 * pitch
            {
                return None;
            }
            let mut fits = tracks
                .iter()
                .enumerate()
                .filter(|(_, b)| b.overlap_x(&bx(id)) >= 0.65 * bx(id).w && bx(id).w > 0.);
            let (k, _) = fits.next()?;
            if fits.next().is_some() || rows[r].values[k].replace(id).is_some() {
                return None;
            }
        }
    }
    Some(())
}

// Two lines of a wrapped stub must share horizontal space. Keep short
// separators in the stub effective even when the table is very wide.
fn label(ctx: &Ctx, mut ids: Vec<u32>, axes: Axes, split: bool) -> Option<Line> {
    let level = |i| axes.level(ctx.word(i).bbox);
    ids.sort_by(|&a, &b| level(a).total_cmp(&level(b)));
    let top = level(*ids.first()?);
    let mid = ids.partition_point(|&i| level(i) - top <= 0.5 * axes.em);
    if mid < ids.len() {
        let a = union_all(ids[..mid].iter().map(|&i| ctx.word(i).bbox));
        let b = union_all(ids[mid..].iter().map(|&i| ctx.word(i).bbox));
        if level(*ids.last()?) - level(ids[mid]) > 0.5 * axes.em
            || a.overlap_x(&b) <= 0.
            || ctx.page.rules.iter().any(|r| {
                r.w > r.h
                    && r.cy() > a.cy().min(b.cy())
                    && r.cy() < a.cy().max(b.cy())
                    && r.overlap_x(&a) > 0.
                    && r.overlap_x(&b) > 0.
            })
        {
            return None;
        }
    }
    let line = Line::build(ctx, ids);
    // A room or account identifier can be part of a row name. It
    // needs an adjoining word on the same line, well inside the stub.
    for (at, &i) in line.words.iter().enumerate() {
        let w = ctx.word(i);
        if !series::field(&w.text) {
            continue;
        }
        let near = &line.words[at.saturating_sub(1)..(at + 2).min(line.words.len())];
        if !split
            || !near.iter().any(|&j| {
                let other = ctx.word(j);
                other.text.contains(char::is_alphabetic)
                    && (level(i) - level(j)).abs() < 0.4 * axes.em
                    && (w.bbox.x - other.bbox.right()).max(other.bbox.x - w.bbox.right())
                        <= 0.6 * axes.em
            })
        {
            return None;
        }
    }
    (line
        .words
        .iter()
        .any(|&id| ctx.word(id).text.contains(char::is_alphabetic))
        && split_line(ctx, &line, 0.8).len() == 1)
        .then_some(line)
}

pub(super) fn read(ctx: &Ctx, lines: &[Line]) -> Option<TableNode> {
    let ids: Vec<_> = lines.iter().flat_map(|l| l.words.iter().copied()).collect();
    let em = median(
        &mut ids
            .iter()
            .map(|&i| word_size(ctx.word(i)))
            .collect::<Vec<_>>(),
    );
    let cols = columns(ctx, &ids, em);
    if !(3..=32).contains(&cols.len()) {
        return None;
    }
    let axes = axes(ctx, &cols, em)?;
    let mut rows = agree(&cols, |i| axes.level(ctx.word(i).bbox), axes.pitch)?;
    let names = headings(ctx, &ids, cols.len(), rows[0].y, axes)?;
    let tracks = tracks(ctx, &rows, &names, axes)?;
    bind(ctx, &ids, &mut rows, &names, &tracks, axes)?;
    let split = rows.iter().any(|r| !r.fragments.is_empty());
    // Include headings in the horizontal bounds only after measuring
    // the columns from repeated numeric observations.
    let corridors = if split {
        tracks
            .iter()
            .zip(&names[1..])
            .map(|(b, name)| b.union(&name.bbox))
            .collect()
    } else {
        Vec::new()
    };
    let n = names.len();
    let mut cells: Vec<_> = names
        .into_iter()
        .enumerate()
        .map(|(k, name)| series::cell(ctx, 0, k, 1, true, name.words))
        .collect();
    for (r, row) in rows.into_iter().enumerate() {
        let mut words = row.labels.clone();
        words.extend(row.values.iter().flatten());
        if !intact(ctx, &[Line::build(ctx, words)], &row.fragments) {
            return None;
        }
        let label = label(ctx, row.labels, axes, split)?;
        let mut right = label.bbox.right();
        let index = r as u32 + 1;
        cells.push(series::cell(ctx, index, 0, 1, false, label.words));
        let fields = amounts::place(ctx, &corridors, row.values, row.fragments, axes)?;
        for (k, ids) in fields.into_iter().enumerate() {
            let field = series::cell(ctx, index, k + 1, 1, false, ids);
            if !field.words.is_empty() {
                if field.rect.x - right <= 0.8 * em {
                    return None;
                }
                right = field.rect.right();
            }
            cells.push(field);
        }
    }
    Some(TableNode {
        bbox: union_all(cells.iter().filter(|c| !c.words.is_empty()).map(|c| c.rect)),
        rows: (cells.len() / n) as u32,
        cols: n as u32,
        cells,
        ruled: false,
        modelled: false,
        confidence: 0.8,
    })
}
