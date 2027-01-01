//! Keep printed headers local. A link, when present, locates omitted
//! units at their actual page and column in this same layout.
use super::{Column, Element, Figure, Kind, Role, Row, Table, amounts, roles};
use crate::layout::Origin;
use schemars::JsonSchema;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Serialize, JsonSchema)]
pub struct UnitSource {
    /// Table containing the units. Look up its columns by the same zero-based index.
    pub element: String,
    pub page: u32,
    pub caption: String,
    pub current_caption: String,
}

struct Title<'a> {
    caption: &'a Element,
    title: Option<&'a Element>,
}

impl Title<'_> {
    fn key(&self) -> Option<(String, bool)> {
        let mut words = self.caption.text.split_whitespace();
        if !words.next()?.eq_ignore_ascii_case("table") {
            return None;
        }
        let number = words.next()?;
        if number.is_empty() || !number.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let mut body = words.collect::<Vec<_>>();
        let continuation = matches!(body.as_slice(), [s] if s.eq_ignore_ascii_case("continued"))
            || matches!(body.as_slice(), ["-" | "–" | "—", s] if s.eq_ignore_ascii_case("continued"));
        if continuation {
            body.clear();
        }
        if let Some(extra) = self.title {
            body.extend(extra.text.split_whitespace());
        }
        if body.is_empty() || !body.iter().any(|s| s.chars().any(char::is_alphabetic)) {
            return None;
        }
        Some((format!("{number} {}", body.join(" ")), continuation))
    }
}

// Reject intervening content, competing tables, missing titles and
// unbounded caption text. Never look backwards through a document.
pub(super) fn captions(elements: &[Element]) -> BTreeMap<u32, (String, String, bool)> {
    let mut result = BTreeMap::new();
    let mut seen = BTreeSet::new();
    let mut pending: Option<Title<'_>> = None;
    for e in elements {
        let prev = pending.take().filter(|p| p.caption.page == e.page);
        match e.role {
            Role::Caption if e.text.len() <= 1024 && e.id.len() <= 128 => {
                pending = Some(Title {
                    caption: e,
                    title: None,
                });
            }
            Role::Heading | Role::Paragraph if e.text.len() <= 1024 => {
                if let Some(mut p) = prev
                    && p.title.is_none()
                {
                    p.title = Some(e);
                    pending = Some(p);
                }
            }
            Role::Table => {
                if !seen.insert(e.page) {
                    result.remove(&e.page);
                } else if let Some(p) = prev
                    && let Some((key, continued)) = p.key()
                {
                    result.insert(e.page, (p.caption.id.clone(), key, continued));
                }
            }
            _ => {}
        }
    }
    result
}

fn compatible(first: &Table, current: &Table) -> bool {
    if first.header_rows != 2
        || current.header_rows != 1
        || first.cols != current.cols
        || first.cols < 3
        || first.element.len() > 128
        || [first, current].iter().any(|t| {
            t.origin != Origin::Native
                || t.header_source != "layout"
                || t.records.len() <= t.header_rows as usize
                || t.review.contains("header_crosses_body")
                || t.review.contains("page_routed")
                || t.columns.iter().any(|c| !c.inferred_cells.is_empty())
        })
    {
        return false;
    }
    let mut paths = BTreeSet::new();
    first.columns.iter().zip(&current.columns).all(|(a, b)| {
        if a.col == 0 {
            return a.path == b.path && a.header_cells == b.header_cells;
        }
        a.header_cells.len() == 2
            && b.header_cells == [[0, b.col]]
            && a.header_cells[0] == [0, a.col]
            && a.header_cells[1][0] == 1
            && a.path[0] == b.path[0]
            && amounts::unit(&a.path[1])
            && paths.insert(&a.path)
    })
}

// A missing stub or shifted amount must not turn a year-sized price into
// a label. Require a full row of separate cells on the stub's line.
fn aligned_row(row: &Row, width: usize) -> bool {
    if row.role != Kind::Data || row.cells.len() != width {
        return false;
    }
    let mut right = f32::NEG_INFINITY;
    let mut top = f32::NEG_INFINITY;
    let mut bottom = f32::INFINITY;
    for c in &row.cells {
        if c.header || c.rowspan != 1 || c.colspan != 1 || c.bbox.w <= 0. || c.bbox.x < right {
            return false;
        }
        right = c.bbox.right();
        top = top.max(c.bbox.y);
        bottom = bottom.min(c.bbox.bottom());
    }
    top < bottom
}

// A single plain stub also introduces local period pairs. It may support the
// boundary comparison without being promoted to a section or exported as one.
fn captioned(caption: &Row, row: &Row) -> bool {
    if caption.role == Kind::Section {
        return row.section_rows == [caption.row];
    }
    if caption.role != Kind::Unresolved || !row.section_rows.is_empty() {
        return false;
    }
    let (Some(title), Some(year)) = (caption.cells.first(), row.cells.first()) else {
        return false;
    };
    title.col == 0
        && !title.header
        && title.rowspan == 1
        && title.colspan == 1
        && title.text.chars().any(char::is_alphabetic)
        && !title.spans.iter().any(|s| s.strikeout)
        && caption.cells[1..].iter().all(|c| c.text.trim().is_empty())
        && title.bbox.w > 0.
        && title.bbox.h > 0.
        && title.bbox.bottom() <= year.bbox.y
        && title.bbox.x < year.bbox.right()
        && title.bbox.right() > year.bbox.x
}

// Keep the whole run so a longer series cannot furnish a two-year prefix.
fn section_runs(rows: &[Row]) -> impl DoubleEndedIterator<Item = &[Row]> {
    rows.chunk_by(|_, row| row.role == Kind::Data)
}

// Work outwards from the break. Two consecutive local sections must already
// have this ordered pair and the same physical owners as the proposed row.
fn boundary_figures<'a>(
    edge: &Row,
    columns: &[Column],
    years: [u16; 2],
    mut groups: impl Iterator<Item = &'a [Row]>,
) -> Option<Vec<Figure>> {
    if edge.label_col.is_some() || !edge.figures.is_empty() || !aligned_row(edge, columns.len()) {
        return None;
    }
    let figures = amounts::period_figures(edge, columns)?;
    for _ in 0..2 {
        let [section, a, b] = groups.next()? else {
            return None;
        };
        for (row, year) in [a, b].into_iter().zip(years) {
            if !captioned(section, row)
                || row.label_col != Some(0)
                || roles::calendar_year(row) != Some(year)
                || !aligned_row(row, columns.len())
                || row
                    .cells
                    .iter()
                    .zip(&edge.cells)
                    .any(|(c, e)| c.bbox.x.max(e.bbox.x) >= c.bbox.right().min(e.bbox.right()))
                || row.figures.len() != figures.len()
                || row.figures.iter().zip(&figures).any(|(f, g)| {
                    f.symbol == Some('%')
                        || f.col != g.col
                        || f.header != g.header
                        || f.parts != [f.col]
                })
            {
                return None;
            }
        }
    }
    Some(figures)
}

fn split_period(first: &mut Table, next: &mut Table) {
    let [before @ .., section, tail] = &mut first.records[first.header_rows as usize..] else {
        return;
    };
    let [head, after @ ..] = &mut next.records[next.header_rows as usize..] else {
        return;
    };
    let (Some(a), Some(b)) = (roles::calendar_year(tail), roles::calendar_year(head)) else {
        return;
    };
    if first.amount_holds.iter().any(|h| h.row == tail.row)
        || next.amount_holds.iter().any(|h| h.row == head.row)
        || a.abs_diff(b) != 1
        || !captioned(section, tail)
        || !head.section_rows.is_empty()
        || first.review.contains("duplicate_header_path")
        || next.review.contains("duplicate_header_path")
    {
        return;
    }
    let Some(left) = boundary_figures(tail, &first.columns, [a, b], section_runs(before).rev())
    else {
        return;
    };
    let Some(right) = boundary_figures(head, &next.columns, [a, b], section_runs(after)) else {
        return;
    };
    // Commit both candidates together. Section references and checks stay
    // page-local. Keep the original unresolved-row warnings.
    for (row, figures, review) in [
        (tail, left, &mut first.review),
        (head, right, &mut next.review),
    ] {
        row.label_col = Some(0);
        row.figures = figures;
        row.complete_figures = false;
        review.insert("inferred_period_label".into());
    }
}

pub(super) fn link(tables: &mut [Table], captions: BTreeMap<u32, (String, String, bool)>) {
    let mut start = 0;
    for i in 1..tables.len() {
        let (previous, rest) = tables.split_at_mut(i);
        let t = &mut rest[0];
        let first = &previous[start];
        if previous[i - 1].page.checked_add(1) == Some(t.page)
            && let Some((id, key, false)) = captions.get(&first.page)
            && let Some((here, other, true)) = captions.get(&t.page)
            && key == other
            && compatible(first, t)
        {
            t.unit_source = Some(UnitSource {
                element: first.element.clone(),
                page: first.page,
                caption: id.clone(),
                current_caption: here.clone(),
            });
            t.review.insert("continued_units".into());
            // Residuals are local to each column. An exchange would also
            // need proof of compatible units from a different page.
            for check in &mut t.checks {
                check.possible_swap = None;
            }
            // Only the immediate unit-bearing parent can supply this boundary.
            if start == i - 1 {
                split_period(&mut previous[start], t);
            }
        } else {
            start = i;
        }
    }
}
