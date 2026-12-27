//! Lists of records from tables: the keys of the schema are matched to the
//! columns once, by header, content and position, then every row is read through
//! that map. A table that names the keys in its first column is read sideways.
use super::{
    find::Lens,
    shape::Kind,
    sheet::Vocabulary,
    value::{self, Habits, Sort},
};
use crate::{
    layout::{Cell, Rect},
    records::{self, Kind as Row, Table},
};

pub struct Grid {
    pub table: Table,
    pub bbox: Rect,
    /// Tokens of every header path.
    headers: Vec<Vec<u32>>,
    /// Tokens of the first cell of every row.
    names: Vec<Vec<u32>>,
    context: Vec<u32>,
    /// Horizontal extent of every column.
    extent: Vec<(f32, f32)>,
    /// Share of digits in every column, where it holds anything.
    digits: Vec<Option<f32>>,
    /// The table is the header of the next one and holds no record.
    headed: bool,
}

#[derive(Clone)]
pub struct Mapping {
    pub grid: usize,
    /// Column (or row, when sideways) of every field, with its strength.
    pub columns: Vec<Option<(u32, f32)>>,
    pub sideways: bool,
    /// First row that holds data.
    pub from: u32,
    pub score: f32,
    /// Read through the map of the table before it.
    pub follows: bool,
}

pub fn grid(table: Table, bbox: Rect, near: &[String], vocabulary: &mut Vocabulary) -> Grid {
    let mut ids = |s: &str| -> Vec<u32> {
        super::text::tokens(s)
            .into_iter()
            .map(|t| vocabulary.id(t))
            .collect()
    };
    let rest: String = body(&table, table.header_rows)
        .flat_map(|r| &r.cells)
        .map(|c| c.text.as_str())
        .collect();
    let figures = rest.chars().filter(char::is_ascii_digit).count();
    let headed = table.cols >= 3
        && table.rows <= 6
        && table.header_rows > 0
        && table.header_rows < table.rows
        && figures * 20 < rest.chars().count();
    let headers = table
        .columns
        .iter()
        .map(|c| {
            let below = table
                .records
                .iter()
                .filter(|r| headed && r.row >= table.header_rows)
                .flat_map(|r| &r.cells);
            let below: Vec<&str> = below
                .filter(|x| x.col == c.col)
                .map(|x| x.text.as_str())
                .collect();
            ids(&format!("{} {}", c.path.join(" "), below.join(" ")))
        })
        .collect();
    let names = table
        .records
        .iter()
        .map(|r| {
            r.cells
                .iter()
                .find(|c| c.col == 0)
                .map(|c| ids(&c.text))
                .unwrap_or_default()
        })
        .collect();
    let context = near.iter().flat_map(|s| ids(s)).collect();
    let mut extent = vec![(f32::MAX, f32::MIN); table.cols as usize];
    for c in table
        .records
        .iter()
        .flat_map(|r| &r.cells)
        .filter(|c| c.colspan == 1 && !c.text.trim().is_empty())
    {
        let e = &mut extent[c.col as usize];
        *e = (e.0.min(c.bbox.x), e.1.max(c.bbox.x + c.bbox.w));
    }
    let digits = (0..table.cols)
        .map(|c| {
            let printed: String = column(&table, c, 0).collect();
            let all = printed.chars().filter(|c| c.is_alphanumeric()).count();
            (all > 0)
                .then(|| printed.chars().filter(char::is_ascii_digit).count() as f32 / all as f32)
        })
        .collect();
    Grid {
        table,
        bbox,
        headers,
        names,
        context,
        extent,
        digits,
        headed,
    }
}

/// The rows that hold records, from a given row on.
pub fn body(table: &Table, from: u32) -> impl Iterator<Item = &records::Row> {
    table.records.iter().filter(move |r| {
        r.row >= from
            && (matches!(r.role, Row::Data | Row::Unresolved)
                || (r.row < table.header_rows && r.role != Row::Blank))
    })
}

pub fn cell(row: &records::Row, col: u32) -> Option<&Cell> {
    row.cells
        .iter()
        .find(|c| c.col <= col && col < c.col + c.colspan)
}

/// Share of the printed cells that read as a field, and how many were printed.
fn fit<'a>(
    lens: &Lens<'_>,
    field: usize,
    cells: impl Iterator<Item = &'a str>,
    habits: &Habits,
) -> (f32, usize) {
    let wanted = &lens.wanted[field];
    let (mut good, mut all) = (0., 0);
    for text in cells.map(str::trim).filter(|t| !t.is_empty()) {
        all += 1;
        good += match &wanted.field.kind {
            Kind::Choice(options) => value::option(options, text).map_or(0., |o| o.1),
            _ => {
                let words: Vec<&str> = text.split_whitespace().collect();
                value::find(wanted.sort, &words, habits.comma).map_or(0., |(r, f)| {
                    if r.len() == words.len() { f } else { 0.4 * f }
                })
            }
        };
    }
    (if all == 0 { 0.5 } else { good / all as f32 }, all)
}

fn column<'a>(table: &'a Table, col: u32, from: u32) -> impl Iterator<Item = &'a str> {
    body(table, from)
        .filter_map(move |r| r.cells.iter().find(|c| c.col == col))
        .map(|c| c.text.as_str())
}

fn assign(mut pairs: Vec<(f32, usize, u32)>, fields: usize) -> Vec<Option<(u32, f32)>> {
    pairs.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
    let mut columns: Vec<Option<(u32, f32)>> = vec![None; fields];
    let mut used = std::collections::BTreeSet::new();
    for (strength, f, c) in pairs {
        if strength >= 0.42 && columns[f].is_none() && used.insert(c) {
            columns[f] = Some((c, strength));
        }
    }
    columns
}

fn enough(columns: &[Option<(u32, f32)>], fields: usize) -> bool {
    let matched = columns.iter().flatten().count();
    matched >= 2 || (matched == 1 && fields <= 2)
}

/// Match fields to columns one to one, the strongest pairs first.
pub fn map(
    lens: &Lens<'_>,
    grid: &Grid,
    at: usize,
    habits: &Habits,
    vocabulary: &Vocabulary,
    spread: bool,
) -> Option<Mapping> {
    let (table, fields) = (&grid.table, lens.wanted.len());
    let mut pairs = Vec::new();
    for (f, wanted) in lens.wanted.iter().enumerate() {
        for (c, header) in grid.headers.iter().enumerate() {
            let c = c as u32;
            let like = lens.header(f, header, &grid.context, vocabulary);
            let (fit, cells) = if grid.headed {
                (0.7, 0)
            } else {
                fit(lens, f, column(table, c, table.header_rows), habits)
            };
            // The words of a closed list identify their column under any header.
            let known = matches!(wanted.field.kind, Kind::Choice(_)) && cells >= 2 && fit >= 0.9;
            if like >= 0.45 || known {
                let strength = like * (0.45 + 0.55 * fit);
                pairs.push((
                    if known {
                        strength.max(0.55 * fit)
                    } else {
                        strength
                    },
                    f,
                    c,
                ));
            }
        }
    }
    let mut columns = assign(pairs, fields);
    // With a list for the remaining columns, the first one names the row.
    if spread
        && columns.iter().flatten().next().is_none()
        && table.cols >= 2
        && table.header_rows > 0
    {
        if let Some(f) = (0..fields).find(|&f| lens.wanted[f].sort == Sort::Text) {
            columns[f] = Some((0, 0.55));
        }
    }
    let score: f32 = columns.iter().flatten().map(|c| c.1).sum();
    let upright = ((enough(&columns, fields) || (spread && score > 0.))
        && (grid.headed || body(table, table.header_rows).next().is_some()))
    .then(|| {
        name_column(lens, grid, &mut columns, habits);
        let from = if grid.headed {
            table.rows
        } else {
            table.header_rows
        };
        Mapping {
            grid: at,
            columns,
            sideways: false,
            from,
            score,
            follows: false,
        }
    });
    if upright.is_none()
        && let Some(columns) = labelled(lens, grid, habits)
    {
        // The first row of such a table is a record like the others.
        return Some(Mapping {
            grid: at,
            columns,
            sideways: false,
            from: 0,
            score: 1.,
            follows: false,
        });
    }
    let mut pairs = Vec::new();
    for f in 0..fields {
        for (r, name) in grid.names.iter().enumerate().filter(|(_, n)| !n.is_empty()) {
            let like = lens.header(f, name, &grid.context, vocabulary);
            if like >= 0.6 {
                let cells = table.records[r]
                    .cells
                    .iter()
                    .filter(|c| c.col > 0)
                    .map(|c| c.text.as_str());
                pairs.push((
                    like * (0.45 + 0.55 * fit(lens, f, cells, habits).0),
                    f,
                    r as u32,
                ));
            }
        }
    }
    let columns = assign(pairs, fields);
    let side: f32 = columns.iter().flatten().map(|c| c.1).sum();
    let beats = side > 1.25 * upright.as_ref().map_or(0., |u| u.score);
    if columns.iter().flatten().count() >= 2 && table.cols >= 2 && beats {
        return Some(Mapping {
            grid: at,
            columns,
            sideways: true,
            from: 1,
            score: side,
            follows: false,
        });
    }
    upright
}

/// A table of labels and values: the schema asks for a name and what stands
/// beside it, and no header says which column is which.
fn labelled(lens: &Lens<'_>, grid: &Grid, habits: &Habits) -> Option<Vec<Option<(u32, f32)>>> {
    let table = &grid.table;
    if !(2..=4).contains(&table.cols) || body(table, 0).count() < 2 {
        return None;
    }
    let named = |names: &[&str], not: Option<usize>| {
        names.iter().find_map(|n| {
            (0..lens.wanted.len()).find(|&f| {
                Some(f) != not
                    && super::text::tokens(&lens.wanted[f].field.name)
                        .iter()
                        .any(|t| t == n)
            })
        })
    };
    let label = named(
        &["name", "label", "parameter", "item", "title", "description"],
        None,
    )
    .filter(|&f| lens.wanted[f].sort == Sort::Text)?;
    let value = named(&["value", "result", "rate"], Some(label))?;
    let words = grid.digits[0].is_some_and(|d| d < 0.4);
    let (fit, cells) = fit(lens, value, column(table, 1, 0), habits);
    if !words || cells < 2 || fit < 0.3 {
        return None;
    }
    let mut columns = vec![None; lens.wanted.len()];
    columns[label] = Some((0, 0.6));
    columns[value] = Some((1, 0.6));
    Some(columns)
}

/// The first column often names the rows under a blank header. It goes to the
/// first text field that is left over.
fn name_column(lens: &Lens<'_>, grid: &Grid, columns: &mut [Option<(u32, f32)>], habits: &Habits) {
    if !grid.headers.first().is_some_and(Vec::is_empty)
        || columns.iter().flatten().any(|c| c.0 == 0)
    {
        return;
    }
    let left = (0..columns.len()).find(|&f| {
        columns[f].is_none()
            && lens.wanted[f].sort == Sort::Text
            && matches!(lens.wanted[f].field.kind, Kind::Text)
    });
    if let Some(f) = left {
        let (fit, cells) = fit(
            lens,
            f,
            column(&grid.table, 0, grid.table.header_rows),
            habits,
        );
        if cells > 0 && fit >= 0.6 {
            columns[f] = Some((0, 0.5));
        }
    }
}

/// Read a table that has no header of its own through the map of an earlier
/// one, when its columns stand in the same places and hold the same sorts.
pub fn follow(
    lens: &Lens<'_>,
    first: &Mapping,
    before: &Grid,
    grid: &Grid,
    at: usize,
    habits: &Habits,
) -> Option<Mapping> {
    let mut columns = vec![None; first.columns.len()];
    let (mut fits, mut count) = (0., 0);
    for (f, mapped) in first.columns.iter().enumerate() {
        let Some((c, strength)) = *mapped else {
            continue;
        };
        let (a, b) = before.extent[c as usize];
        let same = grid
            .extent
            .iter()
            .enumerate()
            .filter(|(_, e)| e.0 <= e.1)
            .map(|(i, e)| (e.1.min(b) - e.0.max(a), i as u32))
            .max_by(|x, y| x.0.total_cmp(&y.0));
        let Some((shared, col)) = same.filter(|s| s.0 > 0.) else {
            continue;
        };
        if shared < 0.3 * (b - a).min(grid.extent[col as usize].1 - grid.extent[col as usize].0)
            || columns.iter().flatten().any(|x: &(u32, f32)| x.0 == col)
        {
            continue;
        }
        // A continued column holds the same kind of print as before.
        if let (Some(a), Some(b)) = (before.digits[c as usize], grid.digits[col as usize]) {
            if !before.headed && (a - b).abs() > 0.4 {
                return None;
            }
            fits += fit(lens, f, column(&grid.table, col, 0), habits).0;
            count += 1;
        }
        columns[f] = Some((col, strength));
    }
    let matched = first.columns.iter().flatten().count();
    if count * 3 < matched * 2 || count < 2 || fits / (count as f32) < 0.75 {
        return None;
    }
    // Rows on top that do not read as records are a repeated header.
    let reads = |row: &records::Row| {
        let said: Vec<f32> = columns
            .iter()
            .enumerate()
            .filter_map(|(f, c)| {
                cell(row, (*c)?.0)
                    .filter(|c| !c.text.trim().is_empty())
                    .map(|c| fit(lens, f, std::iter::once(c.text.as_str()), habits).0)
            })
            .collect();
        said.len() >= 2 && said.iter().sum::<f32>() / said.len() as f32 >= 0.75
    };
    let from = grid
        .table
        .records
        .iter()
        .find(|r| reads(r))
        .map(|r| r.row)?;
    let score = columns.iter().flatten().map(|c| c.1).sum();
    Some(Mapping {
        grid: at,
        columns,
        sideways: false,
        from,
        score,
        follows: true,
    })
}

/// The first column holds words and the others mostly figures.
pub fn names_rows(grid: &Grid) -> bool {
    let rest: Vec<f32> = grid.digits.iter().skip(1).flatten().copied().collect();
    grid.digits
        .first()
        .copied()
        .flatten()
        .is_some_and(|d| d < 0.4)
        && !rest.is_empty()
        && rest.iter().sum::<f32>() / rest.len() as f32 > 0.6
}

/// The section row that stands above a row.
pub fn section(table: &Table, row: &records::Row) -> Option<Cell> {
    let above = row.section_rows.last()?;
    table
        .records
        .get(*above as usize)?
        .cells
        .iter()
        .find(|c| !c.text.trim().is_empty())
        .cloned()
}
