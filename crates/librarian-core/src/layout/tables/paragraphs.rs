//! The middle of two predicted rows is not necessarily a record boundary.
//! A long label may hang below its row's short fields, or end alongside
//! them. Register complete lines against the adjacent printed fields.
mod marked;
mod sections;

use super::{Ctx, Line, TableCell, TableNode, lines_from};
use crate::layout::text::word_baseline;
use crate::layout::{Origin, Word};

#[derive(Clone, Copy, PartialEq)]
enum Alignment {
    Top,
    Bottom,
}

#[derive(Clone, Copy)]
struct Break {
    column: usize,
    alignment: Alignment,
    start: f32,
    indent: f32,
    em: f32,
    y: f32,
}

impl Break {
    fn agrees(&self, other: &Self) -> bool {
        self.alignment == other.alignment
            && self.column == other.column
            && (self.start == self.indent) == (other.start == other.indent)
            && (self.start - other.start).abs() <= 0.35 * self.em
            && (self.indent - other.indent).abs() <= 0.35 * self.em
            && (self.em - other.em).abs() <= 0.15 * self.em
    }
}

fn upright(w: &Word) -> bool {
    w.origin == Origin::Native
        && !w.hidden
        && !w.rotated
        && !w.leftward
        && w.quarter_turns == 0
        && w.excluded.is_none()
        && w.baseline.is_finite()
        && w.baseline > 0.
        && w.size > 0.
}

struct Anchor {
    y: f32,
    wrapped: bool,
    lone_key: bool,
}

// A wrapped short field may corroborate the top of a record, but never
// supplies a vote. A number in a lone first column requires a separately
// printed divider. All occupied fields must agree on their first line.
fn anchor(ctx: &Ctx, row: &[TableCell], column: usize) -> Option<Anchor> {
    let mut at = None::<f32>;
    let mut voters = 0;
    let mut numeric = false;
    let mut wrapped = false;
    for (i, c) in row.iter().enumerate() {
        if c.header || c.rowspan != 1 || c.colspan != 1 || c.col as usize != i {
            return None;
        }
        if c.words.is_empty() {
            continue;
        }
        let mut first = f32::INFINITY;
        let mut last = f32::NEG_INFINITY;
        let mut size = f32::INFINITY;
        let mut digits = false;
        for &id in &c.words {
            let w = ctx.word(id);
            if !upright(w) {
                return None;
            }
            if i == column {
                continue;
            }
            digits |= w.text.bytes().any(|b| b.is_ascii_digit());
            let y = word_baseline(w);
            first = first.min(y);
            last = last.max(y);
            size = size.min(w.size);
        }
        if i == column {
            continue;
        }
        if (first - *at.get_or_insert(first)).abs() > 0.25 * size {
            return None;
        }
        if last - first > 0.25 * size {
            wrapped = true;
        } else {
            voters += 1;
            numeric |= digits;
        }
    }
    let lone_key = voters == 1 && column != 0 && !row[0].words.is_empty() && !wrapped;
    if !numeric || !(voters >= 2 || lone_key) {
        return None;
    }
    Some(Anchor {
        y: at?,
        wrapped,
        lone_key,
    })
}

// A fill may cover many records. Only an actual edge inside the whitespace
// can confirm a sparse key after all the paragraph checks have succeeded.
fn printed_edge(ctx: &Ctx, row: &[TableCell], before: f32, after: f32) -> bool {
    let left = row[0].rect.x;
    let right = row[row.len() - 1].rect.right();
    let margin = 0.05 * (right - left);
    ctx.page.fills.len() <= 4000
        && ctx.page.fills.iter().any(|r| {
            r.finite()
                && r.h > 3.
                && (r.x - left).abs() <= margin
                && (r.right() - right).abs() <= margin
                && ((before..=after).contains(&r.y) || (before..=after).contains(&r.bottom()))
        })
}

// All centers must resolve uniquely, either to the same URI or to no link.
fn link<'a>(ctx: &'a Ctx, words: &[u32]) -> Option<Option<&'a str>> {
    let mut current = None;
    for &id in words {
        let w = ctx.word(id);
        let mut hits = ctx
            .page
            .links
            .iter()
            .filter(|l| l.rect.contains_center(&w.bbox));
        let dest = if let Some(hit) = hits.next() {
            if hits.next().is_some() {
                return None;
            }
            Some(hit.uri.as_deref().filter(|v| !v.is_empty())?)
        } else {
            None
        };
        if *current.get_or_insert(dest) != dest {
            return None;
        }
    }
    current
}

// A justified line can run slightly past the end of its annotation.
// Require the final underlined word to straddle the same link's right
// edge, with no second annotation. Only an interior line is eligible.
// This is evidence for a row boundary, never a change to a URL or hit box.
fn clipped_underline(ctx: &Ctx, line: &Line, right: f32, uri: &str) -> bool {
    let Some((&last, prefix)) = line.words.split_last() else {
        return false;
    };
    if prefix.len() < 2 || link(ctx, prefix) != Some(Some(uri)) {
        return false;
    }
    let prev = ctx.word(prefix[prefix.len() - 1]);
    let tail = ctx.word(last);
    let em = line.size;
    if !tail.marks.underline
        || tail.marks != prev.marks
        || tail.contrasting_ink != prev.contrasting_ink
        || tail.font != prev.font
        || tail.ink_font != prev.ink_font
        || (tail.size - prev.size).abs() > 0.05 * em
        || (tail.baseline - prev.baseline).abs() > 0.05 * em
        || tail.line != prev.line
        || tail.text.chars().count() < 2
        || !tail.text.chars().all(char::is_alphabetic)
        || !(0.0..=em).contains(&(tail.bbox.x - prev.bbox.right()))
        || !(0.0..=em).contains(&(right - tail.bbox.right()))
    {
        return false;
    }
    let mut hits = ctx
        .page
        .links
        .iter()
        .filter(|l| l.rect.overlap_y(&tail.bbox) > 0. && l.rect.overlap_x(&tail.bbox) > 0.);
    hits.next().is_some_and(|l| {
        l.uri.as_deref() == Some(uri)
            && l.rect.contains_center(&prev.bbox)
            && l.rect.right() < tail.bbox.cx()
    }) && hits.next().is_none()
}

fn find_break(
    ctx: &Ctx,
    a: &[TableCell],
    b: &[TableCell],
    returning: Option<Break>,
) -> Option<Break> {
    if a.len() != b.len() || a[0].row + 1 != b[0].row {
        return None;
    }
    let column = (0..a.len()).max_by(|&i, &j| a[i].rect.w.total_cmp(&a[j].rect.w))?;
    let upper = &a[column];
    let lower = &b[column];
    if upper.words.len() < 2
        || lower.words.len() < 2
        || (upper.rect.x - lower.rect.x).abs() > 1.
        || (upper.rect.right() - lower.rect.right()).abs() > 1.
    {
        return None;
    }
    let top = anchor(ctx, a, column)?;
    let bottom = anchor(ctx, b, column)?;
    let ids: Vec<_> = upper.words.iter().chain(&lower.words).copied().collect();
    let lines = lines_from(ctx, &ids);
    let pos = |y: f32| {
        lines
            .iter()
            .position(|l| (l.baseline - y).abs() <= 0.25 * l.size)
    };
    let band = lines.get(pos(top.y)?..=pos(bottom.y)?)?;
    if band.len() < 3 {
        return None;
    }
    let first = &band[0];
    let last = band.last()?;
    let em = first.size.max(1.);
    let aligned = |l: &Line, x: f32| (l.bbox.x - x).abs() <= 0.3 * em;
    if band.iter().any(|l| {
        l.bold != first.bold
            || l.italic != first.italic
            || (l.size - em).abs() > 0.15 * em
            || l.bbox.x < upper.rect.x - 0.2 * em
            || l.bbox.right() > upper.rect.right() + 0.2 * em
    }) {
        return None;
    }
    let middle = &band[1..band.len() - 1];
    let x = middle[0].bbox.x;
    // With two completed hanging paragraphs behind us, the next
    // paragraph can return by one indent. Require the exact three
    // printed lanes. A standalone parent followed by its own child
    // has a fourth change in position and cannot pass this check.
    let tail = if let Some(style) = returning {
        if column != 0
            || style.column != column
            || style.alignment != Alignment::Bottom
            || (style.em - em).abs() > 0.15 * em
            || first.bold
            || band.len() < 4
            || !aligned(first, style.indent)
            || !aligned(last, style.start)
            || !aligned(&middle[0], style.start - (style.indent - style.start))
            || middle[0].bbox.right() < upper.rect.right() - 2.5 * em
            || band.iter().any(|l| link(ctx, &l.words) != Some(None))
        {
            return None;
        }
        last.bbox.x
    } else {
        if !aligned(last, first.bbox.x) {
            return None;
        }
        first.bbox.x
    };
    let offset = (x - tail) / em;
    let flush = band.iter().all(|l| aligned(l, first.bbox.x));
    if top.lone_key || (!flush && (top.wrapped || bottom.wrapped || bottom.lone_key)) {
        return None;
    }
    let (alignment, start, indent, gap) = if flush {
        // Require a key on the far side of the label and corroboration
        // from a separate lane on the right. Do not infer a new phase
        // from a single centered value inside the description.
        if column == 0
            || a[0].words.is_empty()
            || b[0].words.is_empty()
            || a[column + 1..].iter().all(|c| c.words.is_empty())
            || (!bottom.lone_key && b[column + 1..].iter().all(|c| c.words.is_empty()))
        {
            return None;
        }
        (Alignment::Top, first.bbox.x, first.bbox.x, band.len() - 1)
    } else if !(0.5..=2.5).contains(&offset.abs()) {
        return None;
    } else if offset > 0. {
        if !middle.iter().all(|l| aligned(l, x)) {
            return None;
        }
        (Alignment::Top, first.bbox.x, x, band.len() - 1)
    } else {
        if !band[2..].iter().all(|l| aligned(l, tail)) {
            return None;
        }
        (Alignment::Bottom, x, tail, 1)
    };
    let (left, right) = band.split_at(gap);
    let paragraph = if alignment == Alignment::Top {
        left
    } else {
        right
    };
    let lead = &paragraph[0];
    if lead.words.len() < 2
        || !lead
            .words
            .iter()
            .any(|&id| ctx.word(id).text.contains(char::is_alphabetic))
    {
        return None;
    }
    // Letters forming one continued entry use a stable leading. A gap
    // inside that paragraph is evidence of an intervening heading.
    let pitch = paragraph[1].baseline - lead.baseline;
    if !(0.8 * em..=1.55 * em).contains(&pitch)
        || paragraph
            .windows(2)
            .any(|p| (p[1].baseline - p[0].baseline - pitch).abs() > 0.2 * em)
    {
        return None;
    }
    let last_left = left.last()?;
    let first_right = &right[0];
    let step = first_right.baseline - last_left.baseline;
    if step < 0.9 * pitch || step > 2. * pitch || last_left.bbox.bottom() >= first_right.bbox.y {
        return None;
    }
    let target = link(ctx, &lead.words)?;
    let neighbor = if alignment == Alignment::Top {
        last
    } else {
        first
    };
    let other = link(ctx, &neighbor.words)?;
    if target.is_some() && target == other {
        return None;
    }
    let (end, interior) = paragraph[1..].split_last()?;
    if link(ctx, &end.words)? != target {
        return None;
    }
    for line in interior {
        match link(ctx, &line.words) {
            Some(dest) if dest == target => {}
            None if other.is_some()
                && target
                    .is_some_and(|uri| clipped_underline(ctx, line, upper.rect.right(), uri)) => {}
            _ => return None,
        }
    }
    if bottom.lone_key && !printed_edge(ctx, b, last_left.bbox.bottom(), first_right.bbox.y) {
        return None;
    }
    if alignment == Alignment::Top && (flush || target.is_none()) && step < 1.25 * pitch {
        return None;
    }
    // The caller also checks whether moving the boundary would cross
    // an observed rule. A link underline alone is not a record divider.
    let y = (last_left.bbox.bottom() + first_right.bbox.y) / 2.;
    Some(Break {
        column,
        alignment,
        start,
        indent,
        em,
        y,
    })
}

// Corroborate a single detached final line. The printed paragraph and
// the observed links must agree with the independent
// detector box, without borrowing a decision from another boundary.
pub(super) fn linked_end(ctx: &Ctx, a: &[TableCell], b: &[TableCell]) -> Option<(usize, Vec<u32>)> {
    if !(3..=1024).contains(&ctx.page.links.len()) {
        return None;
    }
    if a.iter().chain(b).any(|c| c.words.len() > 256) {
        return None;
    }
    let cut = find_break(ctx, a, b, None)?;
    let j = cut.column;
    if cut.alignment != Alignment::Top || cut.start != cut.indent || j == 0 {
        return None;
    }
    let source = &a[j].words;
    let other = &b[j].words;
    let destination = link(ctx, source)??;
    let mut incoming = Vec::new();
    let mut remaining = Vec::new();
    for &id in other {
        if ctx.word(id).bbox.cy() < cut.y {
            incoming.push(id)
        } else {
            remaining.push(id)
        }
    }
    let start = ctx.word(*incoming.first()?);
    if incoming.len() < 2
        || incoming.len() > 64
        || remaining.len() < 2
        || incoming.iter().any(|&id| {
            let word = ctx.word(id);
            (word.baseline - start.baseline).abs() > 0.08 * cut.em
                || word.text.contains(char::is_numeric)
        })
        || link(ctx, &incoming)?? != destination
        || link(ctx, &remaining)?? == destination
    {
        return None;
    }
    let previous = lines_from(ctx, source);
    let following = lines_from(ctx, &remaining);
    if previous.len() < 2 || following.len() != 1 {
        return None;
    }
    // A shared index target cannot tell two exhibits apart. Require a
    // separate, local annotation for each of these lines and none outside.
    let mut used = std::collections::BTreeSet::new();
    for line in previous
        .iter()
        .map(|t| t.words.as_slice())
        .chain(std::iter::once(incoming.as_slice()))
    {
        let (index, annotation) = ctx
            .page
            .links
            .iter()
            .enumerate()
            .find(|(_, l)| l.rect.contains_center(&ctx.word(line[0]).bbox))?;
        if !used.insert(index)
            || annotation.rect.h > 1.5 * cut.em
            || line
                .iter()
                .any(|&i| !annotation.rect.contains_center(&ctx.word(i).bbox))
        {
            return None;
        }
    }
    if ctx
        .page
        .links
        .iter()
        .filter(|l| l.uri.as_deref() == Some(destination))
        .count()
        != used.len()
    {
        return None;
    }
    let last = previous.last()?;
    let pitch = previous[1].baseline - previous[0].baseline;
    let extension = start.baseline - last.baseline;
    // Do not absorb a short heading or a deliberate hard line break.
    // The first word on a genuine wrap cannot fit on the previous line.
    if !(0.85 * pitch..=1.15 * pitch).contains(&extension)
        || following[0].baseline - start.baseline < 1.25 * extension
        || (start.bbox.x - last.bbox.x).abs() > 0.3 * cut.em
        || last.bbox.right() + start.bbox.w <= a[j].rect.right()
        || last.words.last()?.checked_add(1) != Some(*incoming.first()?)
    {
        return None;
    }
    if (last.size - cut.em).abs() > 0.1 * cut.em
        || last.bbox.bottom() >= start.bbox.y
        || last.words.iter().any(|&i| ctx.word(i).font != start.font)
    {
        return None;
    }
    Some((j, incoming))
}

fn place(ctx: &Ctx, a: &mut [TableCell], b: &mut [TableCell], cut: &Break) {
    let y = cut.y;
    if a.iter().any(|c| c.rect.y >= y) || b.iter().any(|c| c.rect.bottom() <= y) {
        return;
    }
    let col = cut.column;
    let rect = |id: &u32| ctx.word(*id).bbox;
    let crosses = |w: &u32| rect(w).y < y && rect(w).bottom() > y;
    for (j, (up, down)) in a.iter().zip(b.iter()).enumerate() {
        if up.words.iter().chain(&down.words).any(crosses) {
            return;
        }
        let wrong_top = up.words.iter().any(|id| rect(id).cy() > y);
        let wrong_bottom = down.words.iter().any(|id| rect(id).cy() < y);
        if j != col && (wrong_top || wrong_bottom) {
            return;
        }
        if j == col
            && (wrong_top, wrong_bottom)
                != (
                    cut.alignment == Alignment::Bottom,
                    cut.alignment == Alignment::Top,
                )
        {
            return;
        }
    }
    // Never move only a figure, a date or punctuation. The sequence
    // being reassigned must itself include part of the written label.
    let carries_text = |id: &u32| ctx.word(*id).text.contains(char::is_alphabetic);
    if !a[col]
        .words
        .iter()
        .any(|id| rect(id).cy() > y && carries_text(id))
        && !b[col]
            .words
            .iter()
            .any(|id| rect(id).cy() < y && carries_text(id))
    {
        return;
    }
    let words = std::mem::take(&mut a[col].words)
        .into_iter()
        .chain(std::mem::take(&mut b[col].words));
    (a[col].words, b[col].words) = words.partition(|id| rect(id).cy() < y);
    for c in a {
        c.rect.h = y - c.rect.y;
    }
    for c in b {
        c.rect.h = c.rect.bottom() - y;
        c.rect.y = y;
    }
}

// The row above a value sometimes contains the start of its label and
// nothing in the value columns. Require the same hanging entry convention
// on two consecutive boundaries immediately before or after this pair.
fn bottom_witness(cuts: &[(usize, Option<Break>)], i: usize) -> Option<Break> {
    let pair = |j: usize| {
        let first = cuts.get(j)?.1?;
        let next = cuts.get(j + 1)?.1?;
        (first.alignment == Alignment::Bottom && first.agrees(&next)).then_some(first)
    };
    let before = i.checked_sub(3).and_then(pair);
    let after = pair(i + 1);
    if let (Some(a), Some(b)) = (before, after)
        && !a.agrees(&b)
    {
        return None;
    }
    before.or(after)
}

// Return true only when the upper track has become a completely empty
// interior spacer. A bold scope line always keeps its own track.
fn join_lead(
    ctx: &Ctx,
    a: &mut [TableCell],
    b: &mut [TableCell],
    style: Break,
    rules: &[f32],
) -> bool {
    let col = style.column;
    let upper = &a[col];
    let lower = &b[col];
    if upper.words.len() < 2
        || lower.words.is_empty()
        || a[0].row + 1 != b[0].row
        || a.iter().zip(b.iter()).enumerate().any(|(j, (up, down))| {
            up.header
                || up.rowspan != 1
                || up.colspan != 1
                || up.col as usize != j
                || up.row != upper.row
                || down.row != lower.row
                || (up.rect.x - down.rect.x).abs() > 1.
                || (up.rect.right() - down.rect.right()).abs() > 1.
                || (j != col && !up.words.is_empty())
        })
        || upper.words.iter().any(|&id| !upright(ctx.word(id)))
    {
        return false;
    }
    let Some(Anchor {
        y: value,
        wrapped: false,
        lone_key: false,
    }) = anchor(ctx, b, col)
    else {
        return false;
    };
    let ids: Vec<_> = upper.words.iter().chain(&lower.words).copied().collect();
    let lines = lines_from(ctx, &ids);
    if lines.len() < 3 {
        return false;
    }
    let heading = lines[0].bold;
    let body = &lines[usize::from(heading)..];
    let lead = &body[0];
    let end = &body[body.len() - 1];
    let em = style.em;
    let pitch = body[1].baseline - lead.baseline;
    if lead.words.len() < 2
        || !lead
            .words
            .iter()
            .any(|&id| ctx.word(id).text.contains(char::is_alphabetic))
        || (end.baseline - value).abs() > 0.25 * em
        || !(0.8 * em..=1.55 * em).contains(&pitch)
        || lead.bbox.bottom() > upper.rect.bottom()
        || end.bbox.y < lower.rect.y
        || rules
            .iter()
            .any(|y| *y > lead.bbox.y && *y < end.bbox.bottom())
        || body
            .windows(2)
            .any(|p| (p[1].baseline - p[0].baseline - pitch).abs() > 0.2 * em)
        || body.iter().enumerate().any(|(i, l)| {
            let x = if i == 0 { style.start } else { style.indent };
            l.bold
                || l.italic != lead.italic
                || (l.size - em).abs() > 0.15 * em
                || (l.bbox.x - x).abs() > 0.35 * em
                || l.bbox.right() > upper.rect.right() + 0.2 * em
                || link(ctx, &l.words) != Some(None)
        })
    {
        return false;
    }
    if heading {
        let title = &lines[0];
        let y = (title.bbox.bottom() + lead.bbox.y) / 2.;
        if title.bbox.bottom() < lead.bbox.y
            && (title.bbox.x - style.start).abs() <= 0.35 * em
            && !rules.iter().any(|r| *r >= y && *r <= upper.rect.bottom())
        {
            place(ctx, a, b, &Break { y, ..style });
        }
        return false;
    }
    // A standalone unvalued label above an indented item may be a
    // parent. Require an existing continuation *in the upper track*
    // and another at the same indent below, before combining them.
    if body[1].bbox.bottom() > upper.rect.bottom()
        || lead.bbox.right() < upper.rect.right() - 2.5 * em
    {
        return false;
    }
    // Duplicate evidence means the two predicted tracks overlap.
    // Leave the existing shape available for review.
    let mut ids = ids;
    ids.sort_unstable();
    ids.dedup();
    if ids.len() != upper.words.len() + lower.words.len() {
        return false;
    }
    let mut words = std::mem::take(&mut a[col].words);
    words.append(&mut b[col].words);
    b[col].words = words;
    for (up, down) in a.iter().zip(b) {
        down.rect.h = down.rect.bottom() - up.rect.y;
        down.rect.y = up.rect.y;
    }
    true
}

// A name without a value can occupy one track above several priced
// entries. Keep the track independent. The two rows with amounts must
// already provide their own candidate boundary in the original grid.
fn siblings(ctx: &Ctx, cells: &mut [TableCell], second: Break, rules: &[f32]) -> Option<()> {
    let n = cells.len() / 3;
    if second.column != 0 || second.alignment != Alignment::Bottom {
        return None;
    }
    let (label, rest) = cells.split_at(n);
    let (first, next) = rest.split_at(n);
    let left = &label[0];
    if left.row.checked_add(1)? != first[0].row
        || left.words.is_empty()
        || label[1..].iter().any(|c| !c.words.is_empty())
        || label.iter().zip(first).enumerate().any(|(j, (a, b))| {
            a.row != left.row
                || a.col as usize != j
                || a.header
                || a.colspan != 1
                || a.rowspan != 1
                || (a.rect.x - b.rect.x).abs() > 1.
                || (a.rect.right() - b.rect.right()).abs() > 1.
        })
    {
        return None;
    }
    let y = anchor(ctx, first, 0)?.y;
    // Require the same two or more numeric lanes for both priced entries.
    let numeric = |c: &TableCell| {
        c.words
            .iter()
            .any(|&i| ctx.word(i).text.contains(char::is_numeric))
    };
    if first[1..].iter().filter(|c| numeric(c)).count() < 2
        || first[1..]
            .iter()
            .zip(&next[1..])
            .any(|(a, b)| numeric(a) != numeric(b))
    {
        return None;
    }
    let ids: Vec<_> = left.words.iter().chain(&first[0].words).copied().collect();
    if ids.iter().any(|&i| !upright(ctx.word(i))) || link(ctx, &ids) != Some(None) {
        return None;
    }
    let lines = lines_from(ctx, &ids);
    let em = second.em;
    let end = lines
        .iter()
        .position(|l| (l.baseline - y).abs() <= 0.25 * em)?;
    let [name, lead, tail @ ..] = lines.get(..=end)? else {
        return None;
    };
    let step = second.indent - second.start;
    if tail.len() < 2
        || !(0.5 * em..=2.5 * em).contains(&step)
        || (name.bbox.x + step - second.start).abs() > 0.3 * em
        || (lead.bbox.x - second.start).abs() > 0.3 * em
        || name.bbox.bottom() >= lead.bbox.y
        || name.bbox.right() >= left.rect.right() - 2.5 * em
        || lead.bbox.right() < first[0].rect.right() - 2.5 * em
        || [name, lead].iter().any(|l| {
            l.words.len() < 2
                || !l
                    .words
                    .iter()
                    .any(|&i| ctx.word(i).text.contains(char::is_alphabetic))
        })
        || tail
            .iter()
            .any(|l| (l.bbox.x - second.indent).abs() > 0.3 * em)
        || lines[1..=end].iter().any(|l| {
            l.bold != lead.bold || l.italic != lead.italic || (l.size - em).abs() > 0.15 * em
        })
    {
        return None;
    }
    let pitch = tail[0].baseline - lead.baseline;
    let cut = (name.bbox.bottom() + lead.bbox.y) / 2.;
    if !(0.8 * em..=1.55 * em).contains(&pitch)
        || lines[..=end]
            .windows(2)
            .any(|w| (w[1].baseline - w[0].baseline - pitch).abs() > 0.2 * em)
        || rules.iter().any(|v| {
            *v >= cut.min(left.rect.bottom()) - 0.5
                && *v <= second.y.max(first[0].rect.bottom()) + 0.5
        })
    {
        return None;
    }

    // Reunite an entire printed line even when the detector split it
    // between neighboring cells. Both boundaries must work together.
    let mut trial = cells.to_vec();
    let (a, rest) = trial.split_at_mut(n);
    let (b, c) = rest.split_at_mut(n);
    place(ctx, a, b, &Break { y: cut, ..second });
    place(ctx, b, c, &second);
    let exact = |cell: &TableCell, lines: &[Line]| {
        let mut ids: Vec<_> = lines.iter().flat_map(|l| l.words.iter().copied()).collect();
        let mut owned = cell.words.clone();
        ids.sort_unstable();
        owned.sort_unstable();
        owned == ids
    };
    if !exact(&a[0], &lines[..1])
        || !exact(&b[0], &lines[1..=end])
        || !c[0]
            .words
            .iter()
            .any(|&id| ctx.word(id).text.contains(char::is_alphabetic))
    {
        return None;
    }
    cells.clone_from_slice(&trial);
    Some(())
}

pub(super) fn settle(ctx: &Ctx, table: &mut TableNode, rules: &[f32]) {
    let n = table.cols as usize;
    if n < 3 || table.rows < 4 || ctx.page.links.len() > 1024 {
        return;
    }
    let mut candidates = Vec::new();
    let mut start = 0;
    for row in table.cells.chunk_by(|x, y| x.row == y.row) {
        let end = start + row.len();
        let cut = if row.len() == n {
            table.cells.get(end..end + n).and_then(|next| {
                if next.last()?.row != next[0].row {
                    return None;
                }
                let proposed = find_break(ctx, row, next, None)?;
                let original = row[proposed.column].rect.bottom();
                if rules.iter().any(|y| {
                    *y >= original.min(proposed.y) - 0.5 && *y <= original.max(proposed.y) + 0.5
                }) {
                    return None;
                }
                Some(proposed)
            })
        } else {
            None
        };
        candidates.push((start, cut));
        start = end;
    }
    for (i, (start, cut)) in candidates.iter().enumerate() {
        let Some(cut) = cut else { continue };
        // The adjacent pair must independently show the same paragraph
        // convention. Well assigned rows can supply this evidence.
        if ![i.wrapping_sub(1), i + 1].into_iter().any(|j| {
            candidates
                .get(j)
                .and_then(|v| v.1.as_ref())
                .is_some_and(|other| cut.agrees(other))
        }) {
            continue;
        }
        let (a, b) = table.cells[*start..*start + 2 * n].split_at_mut(n);
        place(ctx, a, b, cut);
    }
    // Keep these corrections out of the independent witness set.
    // Otherwise one inferred step could justify a chain of extra steps.
    for (i, window) in candidates.windows(4).enumerate() {
        let (Some(before), Some(previous), None) = (window[0].1, window[1].1, window[2].1) else {
            continue;
        };
        let start = window[2].0;
        let end = candidates.get(i + 4).map_or(table.cells.len(), |v| v.0);
        if !before.agrees(&previous)
            || previous.alignment != Alignment::Bottom
            || window[3].0 != start + n
            || end != start + 2 * n
        {
            continue;
        }
        // A sibling starting at the continuation indent can turn
        // this apparent lead into a parent of several records. Require
        // the end of the grid or a separate unlabelled subtotal.
        if let Some(following) = table.cells.get(end..)
            && !following.is_empty()
        {
            let Some(row) = following.get(..n) else {
                continue;
            };
            let col = previous.column;
            if !row[col].words.is_empty()
                || row.iter().enumerate().any(|(j, c)| {
                    c.row != row[0].row
                        || c.col as usize != j
                        || c.colspan != 1
                        || c.rowspan != 1
                        || c.header
                })
                || !row.iter().skip(col + 1).any(|c| {
                    c.words.iter().any(|&id| {
                        let w = ctx.word(id);
                        upright(w) && w.text.contains(char::is_numeric)
                    })
                })
            {
                continue;
            }
        }
        let (a, b) = table.cells[start..end].split_at_mut(n);
        if let Some(cut) = find_break(ctx, a, b, Some(previous)) {
            let original = a[cut.column].rect.bottom();
            if cut.y < original
                && !rules
                    .iter()
                    .any(|y| *y >= cut.y - 0.5 && *y <= original + 0.5)
            {
                place(ctx, a, b, &cut);
            }
        }
    }
    // Two repeated key/marker pairs and an independently measured
    // paragraph gap can identify a boundary even in a two-record body.
    for (i, window) in candidates.windows(2).enumerate() {
        let start = window[0].0;
        let end = candidates.get(i + 2).map_or(table.cells.len(), |v| v.0);
        if window[1].0 != start + n || end != start + 2 * n {
            continue;
        }
        let (a, b) = table.cells[start..end].split_at_mut(n);
        if let Some(cut) = marked::boundary(ctx, a, b) {
            let before = a[cut.column].rect.bottom();
            if before < cut.y
                && !rules
                    .iter()
                    .any(|y| *y >= before - 0.5 && *y <= cut.y + 0.5)
            {
                place(ctx, a, b, &cut);
            }
        }
    }
    let mut groups = Vec::new();
    for (i, window) in candidates.windows(3).enumerate() {
        let start = window[0].0;
        let end = candidates.get(i + 3).map_or(table.cells.len(), |v| v.0);
        if window[1].0 == start + n
            && window[2].0 == start + 2 * n
            && end == start + 3 * n
            && let Some(second) = window[1].1
            && siblings(ctx, &mut table.cells[start..end], second, rules).is_some()
        {
            groups.push((i, second));
        }
    }
    let mut compact = false;
    for (i, window) in candidates.windows(2).enumerate() {
        let start = window[0].0;
        let end = candidates.get(i + 2).map_or(table.cells.len(), |v| v.0);
        if window[1].0 != start + n || end != start + 2 * n || window[0].1.is_some() {
            continue;
        }
        let (rows, rest) = table.cells.split_at_mut(end);
        let (a, b) = rows[start..].split_at_mut(n);
        if let Some(following) = rest.get(..n)
            && sections::printed_title(ctx, a, b, following, rules).is_some()
        {
            continue;
        }
        let Some(style) = bottom_witness(&candidates, i) else {
            continue;
        };
        compact |= join_lead(ctx, a, b, style, rules);
    }
    sections::settle(ctx, table, &candidates, &groups, rules);
    if compact {
        super::drop_empty_tracks(table);
    }
}
