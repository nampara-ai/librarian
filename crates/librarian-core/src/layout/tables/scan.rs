//! Reconstruct numeric records from positioned OCR words.
mod votes;
use super::{Ctx, Line, TableNode, median, series, split_line, tiers};
use crate::layout::Origin;
use crate::layout::text::{word_baseline, word_size};

// A text layer may use one line ID for several records. Estimate tilt
// from consecutive, widely spaced observations, then cluster a copy of
// the baselines. Keep the saved geometry and word IDs untouched.
fn lines(ctx: &Ctx, mut ids: Vec<u32>) -> Vec<Line> {
    let mut slopes = Vec::new();
    for pair in ids.windows(2) {
        let (a, b) = (ctx.word(pair[0]), ctx.word(pair[1]));
        let run = b.bbox.cx() - a.bbox.cx();
        // Tilt belongs to the segment. Reversing its endpoints changes
        // the signs of both the rise and the run.
        if run.abs() > 4. * word_size(a).max(word_size(b)) {
            let slope = (word_baseline(b) - word_baseline(a)) / run;
            if slope.abs() <= 0.07 {
                slopes.push(slope);
            }
        }
    }
    let tilt = if slopes.len() >= 6 {
        median(&mut slopes)
    } else {
        0.
    };
    let level = |id: u32| {
        let w = ctx.word(id);
        word_baseline(w) - tilt * w.bbox.cx()
    };
    // A fresh OCR pass may read whole columns in succession, each
    // with independent baselines. Hidden PDF text shares a text matrix
    // within a line and often has taller, overlapping character boxes.
    let tolerance = if ids.iter().all(|&id| ctx.word(id).origin == Origin::Ocr) {
        0.75
    } else {
        0.5
    };
    ids.sort_by(|&a, &b| level(a).total_cmp(&level(b)));
    let mut out = Vec::new();
    let mut rest = ids.as_slice();
    while let Some(&first) = rest.first() {
        let y = level(first);
        let em = word_size(ctx.word(first));
        let n = 1 + rest[1..]
            .iter()
            .take_while(|&&id| level(id) - y <= tolerance * em.min(word_size(ctx.word(id))))
            .count();
        let mut line = Line::build(ctx, rest[..n].to_vec());
        line.baseline = level(rest[n / 2]);
        out.push(line);
        rest = &rest[n..];
    }
    out
}

fn numeric(ctx: &Ctx, line: &Line) -> usize {
    line.words
        .iter()
        .filter(|&&id| {
            let s = &ctx.word(id).text;
            series::field(s) && s.contains(char::is_numeric)
        })
        .count()
}

// A two-line label can start above its amounts or end below them. Require
// a clear nearest record and a short gap, with no rule between the lines.
fn continuation(ctx: &Ctx, text: &Line, anchor: &Line, pitch: f32) -> bool {
    let at = text.baseline;
    let target = anchor.baseline;
    let h = text.size.max(anchor.size);
    let lo = text.bbox.cy().min(anchor.bbox.cy());
    let hi = text.bbox.cy().max(anchor.bbox.cy());
    (at - target).abs() < (0.72 * pitch).min(1.65 * h)
        && !ctx.page.rules.iter().any(|rule| {
            rule.w > 0.5 * anchor.bbox.w
                && rule.cy() > lo
                && rule.cy() < hi
                && rule.overlap_x(&text.bbox) > 0.
        })
}

// Clustering on a corrected baseline must respect the original scan.
// A surviving horizontal separator can veto a whole proposed record,
// including an amount already clustered with a neighboring label.
fn intact(ctx: &Ctx, row: &[Line], fragments: &[u32]) -> bool {
    let mut top = f32::INFINITY;
    let mut bottom = f32::NEG_INFINITY;
    let mut width = 0f32;
    for line in row {
        width = width.max(line.bbox.w);
        for &id in &line.words {
            let w = ctx.word(id);
            // A separate mark may belong to the following figure.
            if matches!(
                w.text.as_str(),
                "-" | "−" | "+" | "(" | ")" | "$" | "€" | "£" | "%"
            ) {
                return false;
            }
            top = top.min(w.bbox.cy());
            bottom = bottom.max(w.bbox.cy());
        }
    }
    // The column pass validates fragments separately. Their centers
    // still participate in the veto for a line through the whole row.
    for &id in fragments {
        let y = ctx.word(id).bbox.cy();
        top = top.min(y);
        bottom = bottom.max(y);
    }
    !ctx.page.rules.iter().any(|rule| {
        rule.w >= 0.5 * width
            && rule.cy() > top
            && rule.cy() < bottom
            && row.iter().any(|l| rule.overlap_x(&l.bbox) > 0.)
    })
}

// One unambiguous run of amounts with a printed name for every value
// column. The amount lines establish the row count before rules, sparse
// labels or loose text above the names can split or extend the grid.
pub(in crate::layout) fn records(ctx: &Ctx, available: &[bool]) -> Option<TableNode> {
    if !(20..=5000).contains(&available.len()) || ctx.page.rules.len() > 2000 {
        return None;
    }
    let ids: Vec<_> = available
        .iter()
        .enumerate()
        .filter_map(|(i, &free)| free.then_some(i as u32))
        .collect();
    if ids
        .iter()
        .any(|&id| !ctx.word(id).ocr_typography() || ctx.word(id).rotated)
    {
        return None;
    }
    // Keep ordinary prose out of the line builder.
    if ids
        .iter()
        .filter(|&&id| series::field(&ctx.word(id).text))
        .take(8)
        .count()
        < 8
    {
        return None;
    }
    let lines = lines(ctx, ids);
    by_line(ctx, &lines).or_else(|| votes::read(ctx, &lines))
}

fn by_line(ctx: &Ctx, lines: &[Line]) -> Option<TableNode> {
    let anchors: Vec<_> = lines
        .iter()
        .enumerate()
        .filter_map(|(i, l)| (numeric(ctx, l) >= 2).then_some(i))
        .collect();
    if !(4..=400).contains(&anchors.len()) {
        return None;
    }
    let mut steps: Vec<_> = anchors
        .windows(2)
        .map(|p| lines[p[1]].baseline - lines[p[0]].baseline)
        .collect();
    let pitch = median(&mut steps);
    if steps.iter().any(|&p| p < 0.50 * pitch || p > 2.1 * pitch) {
        return None;
    }
    let mut first = anchors[0];
    let last = *anchors.last()?;
    let above = lines.get(first.checked_sub(1)?)?;
    if numeric(ctx, above) == 0
        && split_line(ctx, above, 0.8).len() == 1
        && continuation(ctx, above, &lines[first], pitch)
    {
        first -= 1;
    }
    let header = first.checked_sub(1)?;
    let leaf = &lines[header];
    let names = split_line(ctx, leaf, 0.8);
    if names.len() < 4 || lines[first].baseline - leaf.baseline > 2.4 * pitch {
        return None;
    }
    let mut end = last + 1;
    if let Some(below) = lines.get(end)
        && numeric(ctx, below) == 0
        && split_line(ctx, below, 0.8).len() == 1
        && continuation(ctx, below, &lines[last], pitch)
    {
        end += 1;
    }
    // A sparse final observation may have just one value. Never
    // truncate it to obtain a regular prefix.
    if lines.get(end).is_some_and(|l| {
        l.baseline - lines[last].baseline <= 1.6 * pitch
            && l.bbox.right() >= names[1].bbox.x
            && numeric(ctx, l) > 0
    }) {
        return None;
    }
    let mut body = vec![Vec::new(); anchors.len()];
    for (i, line) in lines.iter().enumerate().take(end).skip(first) {
        let pos = anchors.partition_point(|&a| a < i);
        let row = if anchors.get(pos) == Some(&i) {
            pos
        } else {
            let mut choices = [pos.checked_sub(1), Some(pos)]
                .into_iter()
                .flatten()
                .filter(|&r| {
                    anchors
                        .get(r)
                        .is_some_and(|&a| continuation(ctx, line, &lines[a], pitch))
                });
            let r = choices.next()?;
            if choices.next().is_some() || numeric(ctx, line) > 0 {
                return None;
            }
            r
        };
        body[row].push(line.clone());
    }
    if !body.iter().all(|row| intact(ctx, row, &[])) {
        return None;
    }
    let top = header.checked_sub(1).map(|i| &lines[i]).filter(|l| {
        l.bbox.right() >= names[1].bbox.x
            && leaf.baseline - l.baseline
                <= 1.35 * (lines[first].baseline - leaf.baseline).min(pitch)
    });
    // A lone title above a subset of names has no unique pair of
    // endpoints. Leave the grid to the ordinary readers.
    if top.is_some_and(|t| split_line(ctx, t, 0.8).len() < 2) {
        return None;
    }
    let table = tiers::assemble(ctx, None, top, leaf, &body)?;
    (table.cols >= 4).then_some(table)
}
