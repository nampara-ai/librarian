//! Adjudicate a proposed grid against independently detected native tables.
//! Only whole tables with exactly the original word ownership can replace it.
use super::{Sheet, eligible_field, in_flow};
use crate::layout::{
    Origin, Rect, RegionKind,
    lattice::Grid,
    tables::{TableCell, TableNode, columns, open},
    text::Ctx,
};
use std::collections::BTreeSet;

#[derive(Default)]
pub(super) struct Candidates {
    tables: Vec<Option<TableNode>>,
    owner: Vec<Option<usize>>,
}

pub(super) fn eligible(ctx: &Ctx, table: &TableNode) -> bool {
    table.modelled
        && !table.ruled
        && table.cols >= 3
        && table.rows >= 3
        && table
            .cells
            .iter()
            .filter(|c| {
                !c.header
                    && c.col > 0
                    && c.words
                        .iter()
                        .any(|id| ctx.word(*id).text.contains(|ch: char| ch.is_ascii_digit()))
            })
            .nth(1)
            .is_some()
}

impl Candidates {
    // Run only the unruled table detector, at most once on a candidate page.
    // It sees the complete page, independent of the proposed word assignment.
    pub(super) fn read(
        ctx: &Ctx,
        grids: &[Grid],
        captions: &[(Rect, bool)],
        figures: &[Rect],
        numbering: &[u32],
    ) -> Self {
        let p = ctx.page;
        if p.regions.is_none()
            || p.unopened
            || p.blank_text_preview
            || p.omitted_printable_widgets.unwrap_or_default() > 0
            || p.omitted_clipped_runs.is_some()
            || p.clip_reading.is_some()
            || p.overlays
                .as_ref()
                .is_some_and(|o| !o.complete || !o.items.is_empty())
            || p.words
                .iter()
                .any(|w| w.origin != Origin::Native || w.hidden || w.reread || w.excluded.is_some())
            || p.regions.iter().flatten().any(|r| {
                r.spelled()
                    || matches!(
                        r.kind,
                        RegionKind::CheckboxSelected
                            | RegionKind::CheckboxUnselected
                            | RegionKind::Form
                            | RegionKind::KeyValueRegion
                    )
            })
        {
            return Self::default();
        }
        let mut available: Vec<_> = p.words.iter().map(in_flow(p)).collect();
        for &id in numbering {
            available[id as usize] = false;
        }
        let sheet = Sheet::cut(ctx, &available);
        let (_, fields) = sheet.judged(p, grids, captions);
        let mut owner = vec![None; p.words.len()];
        let mut tables = Vec::new();
        for field in &fields {
            if !eligible_field(field, &[], figures) {
                continue;
            }
            for mut table in open::from_field(ctx, &sheet, field) {
                if table.confidence < 0.6 || !table.bbox.finite() {
                    continue;
                }
                columns::regroup(ctx, &mut table);
                for id in table.words() {
                    if owner[id as usize].replace(tables.len()).is_some() {
                        return Self::default();
                    }
                }
                tables.push(Some(table));
            }
        }
        Self { tables, owner }
    }

    pub(super) fn choose(&mut self, ctx: &Ctx, model: &TableNode) -> Option<Vec<TableNode>> {
        let mut ids = BTreeSet::new();
        let mut slots = BTreeSet::new();
        for id in model.words() {
            if !slots.insert(id) {
                return None;
            }
            ids.insert((*self.owner.get(id as usize)?)?);
        }
        // Every word has exactly one native owner. Equal counts rule out
        // extra words on a candidate, such as an unrelated neighboring title.
        let mut parts = ids
            .into_iter()
            .map(|i| Some((i, self.tables[i].as_ref()?)))
            .collect::<Option<Vec<_>>>()?;
        if parts.is_empty()
            || parts.iter().map(|(_, t)| t.words().count()).sum::<usize>() != slots.len()
        {
            return None;
        }
        if let [(_, other)] = parts.as_slice() {
            if !separate_headings(ctx, model, other) {
                return None;
            }
        } else {
            parts.sort_by(|a, b| a.1.bbox.y.total_cmp(&b.1.bbox.y));
            if !parts.windows(2).any(|v| v[0].1.cols != v[1].1.cols)
                || !parts.iter().all(|(_, t)| schedule(ctx, t))
                || parts.windows(2).any(|v| {
                    let (a, b) = (&v[0].1.bbox, &v[1].1.bbox);
                    a.bottom() >= b.y || a.overlap_x(b) < 0.9 * a.w.min(b.w)
                })
            {
                return None;
            }
        }
        let accepted = parts.into_iter().map(|(i, _)| i).collect::<Vec<_>>();
        accepted
            .into_iter()
            .map(|i| self.tables[i].take())
            .collect()
    }
}

// On a ruled table the cell rectangle can cover the entire slot. Measure
// the printed words so an assignment cannot supply its own evidence.
fn ink(ctx: &Ctx, c: &TableCell) -> Option<Rect> {
    let mut bounds: Option<Rect> = None;
    for &id in &c.words {
        let word = ctx.word(id);
        let r = word.bbox;
        if word.text.trim().is_empty() || !r.finite() || r.w <= 0. || r.h <= 0. {
            return None;
        }
        bounds = Some(bounds.map_or(r, |b| b.union(&r)));
    }
    bounds.filter(|b| b.right().is_finite() && b.bottom().is_finite())
}

fn figure(ctx: &Ctx, c: &TableCell) -> bool {
    c.words.iter().any(|&id| {
        let s = &ctx.word(id).text;
        s.contains(char::is_numeric) && !s.contains(char::is_alphabetic)
    })
}

// A symbol or short abbreviation may occupy a labelled slot. It cannot
// establish a numeric column or corroborate the position of another value.
fn mark(ctx: &Ctx, c: &TableCell) -> bool {
    let chars = c.words.iter().flat_map(|&id| ctx.word(id).text.chars());
    !chars.clone().any(char::is_numeric)
        && chars.filter(|ch| ch.is_alphabetic()).take(3).count() < 3
}

fn schedule(ctx: &Ctx, t: &TableNode) -> bool {
    // A simple native grid retains empty slots. Check that invariant before
    // walking by column, so a missing amount never shifts a later one left.
    let cols = t.cols as usize;
    if t.rows < 2
        || cols < 2
        || !t.bbox.finite()
        || (t.rows as usize).checked_mul(cols) != Some(t.cells.len())
        || t.cells.iter().enumerate().any(|(i, c)| {
            c.row as usize != i / cols
                || c.col as usize != i % cols
                || c.rowspan != 1
                || c.colspan != 1
                || c.header != (c.row == 0)
        })
    {
        return false;
    }
    let (head, body) = t.cells.split_at(cols);
    let named = |c: &TableCell| {
        c.words
            .iter()
            .any(|&id| ctx.word(id).text.contains(char::is_alphabetic))
    };
    let mut edge = f32::NEG_INFINITY;
    let mut stub = false;
    let mut complete = 0_u32;
    for row in t.cells.chunks_exact(cols) {
        let c = &row[0];
        if !c.words.is_empty() {
            let Some(r) = ink(ctx, c) else { return false };
            edge = edge.max(r.right());
            stub |= !c.header && named(c);
        }
        // A column can be perfectly straight while its amount belongs to
        // the next label. Require printed row overlap, even for sparse rows.
        if !c.header {
            let Some(label) = ink(ctx, c) else {
                return false;
            };
            let (mut top, mut bottom) = (label.y, label.bottom());
            for amount in row[1..].iter().filter(|c| !c.words.is_empty()) {
                let Some(text) = ink(ctx, amount) else {
                    return false;
                };
                top = top.max(text.y);
                bottom = bottom.min(text.bottom());
            }
            if top >= bottom {
                return false;
            }
        }
        if !c.header && row[1..].iter().all(|c| figure(ctx, c)) {
            complete += 1;
        }
    }
    let labelled =
        head.iter().any(named) || (cols >= 3 && head[1..].iter().all(|c| figure(ctx, c)));
    if !stub || !labelled {
        return false;
    }

    let mut numeric = false;
    for (col, label) in head.iter().enumerate().skip(1) {
        let Some(label) = ink(ctx, label) else {
            return false;
        };
        let mut band = label;
        let mut last_y = None;
        let mut detached = false;
        let mut left = f32::NEG_INFINITY;
        let mut right = f32::INFINITY;
        for row in body.chunks_exact(cols) {
            let c = &row[col];
            if c.words.is_empty() {
                continue;
            }
            let Some(r) = ink(ctx, c) else { return false };
            if r.cy() <= last_y.unwrap_or(label.cy()) {
                return false;
            }
            last_y = Some(r.cy());
            band = band.union(&r);
            let aligned = label.overlap_x(&r) > 0.;
            if figure(ctx, c) {
                numeric = true;
            } else if !mark(ctx, c) {
                return false;
            } else if aligned {
                continue;
            }
            detached |= !aligned;
            left = left.max(r.x);
            right = right.min(r.right());
        }
        // A shared gutter must separate every pair of columns. Figures
        // clear of a centered label need two complete rows and a vertical
        // line through all the figures, including those on sparse rows.
        if last_y.is_none() || band.x <= edge || (detached && (complete < 2 || left >= right)) {
            return false;
        }
        edge = band.right();
    }
    numeric
}

fn separate_headings(ctx: &Ctx, model: &TableNode, other: &TableNode) -> bool {
    let cells = model.cells.iter().zip(&other.cells);
    if model.rows != other.rows
        || model.cols != other.cols
        || other.cols < 3
        || other.rows < 3
        || model.cells.len() != other.cells.len()
        || cells.clone().any(|(a, b)| {
            (a.row, a.col, a.rowspan, a.colspan, a.header)
                != (b.row, b.col, b.rowspan, b.colspan, b.header)
        })
    {
        return false;
    }

    // Exactly one filled heading becomes two, in printed word order.
    let mut changed = cells.filter(|(a, b)| a.words != b.words);
    let (Some((a, left)), Some((b, right)), None) =
        (changed.next(), changed.next(), changed.next())
    else {
        return false;
    };
    if !left.header
        || !right.header
        || left.col == 0
        || left.col.checked_add(1) != Some(right.col)
        || a.words.is_empty() == b.words.is_empty()
        || !a
            .words
            .iter()
            .chain(&b.words)
            .eq(left.words.iter().chain(&right.words))
    {
        return false;
    }
    let (Some(l), Some(r)) = (ink(ctx, left), ink(ctx, right)) else {
        return false;
    };
    if l.overlap_y(&r) <= 0. || !schedule(ctx, other) {
        return false;
    }

    // A single horizontal shift must put both labels over their figures.
    // Each amount limits the possible shifts, even when its neighbor is blank.
    let mut low = f32::NEG_INFINITY;
    let mut high = f32::INFINITY;
    let mut observe = |c: &TableCell, label: Rect| {
        if !figure(ctx, c) {
            return None;
        }
        let value = ink(ctx, c)?;
        low = low.max(value.x - label.right());
        high = high.min(value.right() - label.x);
        Some(value)
    };
    let col = left.col as usize;
    let mut paired = 0_u32;
    for row in other.cells.chunks_exact(other.cols as usize).skip(1) {
        if let (Some(a), Some(b)) = (observe(&row[col], l), observe(&row[col + 1], r)) {
            if a.overlap_y(&b) <= 0. {
                return false;
            }
            paired += 1;
        }
    }
    paired >= 2 && low < high
}
