//! Lists of records from tables: the keys of the schema are matched to the
//! columns once, by header, content and position, then every row is read through
//! that map. A table that names the keys in its first column is read sideways.
use super::{
    find::Lens,
    habits::Habits,
    shape::Kind,
    sheet::Vocabulary,
    value::{self, Sort},
};
use crate::{
    layout::{Cell, Element, Rect},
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
    /// Only the alignment of its lines makes it a table.
    pub aligned: bool,
}

/// Whether a cell belongs to a column whose printed total is not the sum of its
/// rows, within these rows.
pub fn disputed(table: &Table, cell: &Cell) -> bool {
    let held = |header: &[u32; 2]| {
        let row = table.records.get(cell.row as usize);
        let mut figures = row.into_iter().flat_map(|r| &r.figures);
        figures.any(|f| f.header == *header && (f.col == cell.col || f.parts.contains(&cell.col)))
    };
    table.checks.iter().any(|check| {
        (check.first_row..=check.total_row).contains(&cell.row)
            && check
                .headers
                .iter()
                .zip(&check.residuals)
                .any(|(header, residual)| residual != "0" && held(header))
    })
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

/// Two tables that were read as one, apart: a row of words between figures, in
/// columns of figures, is the header of another table.
pub fn apart(e: &Element) -> Vec<Element> {
    let (rows, cols) = (e.rows as usize, e.cols as usize);
    if rows < 4 || cols < 2 || rows * cols > 200_000 || e.cells.iter().any(|c| c.rowspan > 1) {
        return vec![];
    }
    let mut grid = vec![""; rows * cols];
    for c in &e.cells {
        if let Some(slot) = grid.get_mut(c.row as usize * cols + c.col as usize) {
            *slot = c.text.trim();
        }
    }
    let figure = |s: &str| {
        let digits = s.chars().filter(char::is_ascii_digit).count();
        digits > 0 && digits * 2 >= s.chars().filter(|c| c.is_alphanumeric()).count()
    };
    const SAID: &[&str] = &[
        "included", "waived", "free", "none", "varies", "yes", "no", "tbd", "pending", "na", "nil",
        "closed", "total", "totals", "subtotal",
    ];
    let title = |s: &str| {
        let plain: String = s.chars().filter(|c| c.is_alphabetic()).collect();
        plain.len() >= 2
            && !s.contains(|c: char| c.is_ascii_digit())
            && s.split_whitespace().count() <= 5
            && !SAID.contains(&plain.to_lowercase().as_str())
    };
    let mut cuts = vec![0];
    for r in 2..rows - 1 {
        let row = &grid[r * cols..(r + 1) * cols];
        let filled: Vec<usize> = (0..cols).filter(|&c| !row[c].is_empty()).collect();
        let mut said: Vec<&str> = filled.iter().map(|&c| row[c]).collect();
        said.sort_unstable();
        said.dedup();
        if filled.len() < 2 || said.len() < filled.len() || !filled.iter().all(|&c| title(row[c])) {
            continue;
        }
        let next = |c: usize, mut rows: std::ops::Range<usize>, back: bool| {
            let cell = |r: usize| Some(grid[r * cols + c]).filter(|s| !s.is_empty());
            if back {
                rows.rev().find_map(cell)
            } else {
                rows.find_map(cell)
            }
        };
        let last = *cuts.last().unwrap_or(&0);
        let above = |c: usize| next(c, last + 1..r, true).is_some_and(figure);
        let below = |c: usize| next(c, r + 1..(r + 4).min(rows), false).is_some_and(figure);
        let between = filled.iter().filter(|&&c| above(c) && below(c)).count();
        if between * 3 >= filled.len() && between >= 1 && r > last + 1 {
            cuts.push(r);
        }
    }
    if cuts.len() < 2 {
        return vec![];
    }
    cuts.push(rows);
    cuts.windows(2)
        .map(|w| {
            let own = |c: &&Cell| (w[0]..w[1]).contains(&(c.row as usize));
            let cells: Vec<Cell> = e
                .cells
                .iter()
                .filter(own)
                .map(|c| Cell {
                    row: c.row - w[0] as u32,
                    header: c.header || (w[0] > 0 && c.row as usize == w[0]),
                    ..c.clone()
                })
                .collect();
            let boxes = cells.iter().filter(|c| !c.text.trim().is_empty());
            let (top, end) = boxes.fold((f32::MAX, f32::MIN), |a, c| {
                (a.0.min(c.bbox.y), a.1.max(c.bbox.y + c.bbox.h))
            });
            Element {
                id: format!("{}-{}", e.id, w[0]),
                rows: (w[1] - w[0]) as u32,
                bbox: Rect {
                    y: top,
                    h: (end - top).max(0.),
                    ..e.bbox
                },
                cells,
                ..e.clone()
            }
        })
        .collect()
}

/// A first row that holds the same kind of print as the rows under it is no
/// header, whatever its place or its type face says.
pub fn undress(table: &mut Table) {
    let Some(last) = table.header_rows.checked_sub(1) else {
        return;
    };
    if table.header_rows >= table.rows {
        return;
    }
    let Some(row) = table.records.iter().find(|r| r.row == last) else {
        return;
    };
    let (mut alike, mut other) = (0, 0);
    for c in row
        .cells
        .iter()
        .filter(|c| c.col > 0 && !c.text.trim().is_empty())
    {
        let same = c.colspan == 1
            && !period(&c.text)
            && digits(std::iter::once(c.text.as_str()))
                .zip(digits(column(table, c.col, last + 1)))
                .is_some_and(|(a, b)| a >= 0.3 && b >= 0.3 && (a - b).abs() <= 0.45);
        if same { alike += 1 } else { other += 1 }
    }
    // Under another header row the names in a row may outnumber its figures.
    if alike == 0 || alike < if last > 0 { 2 } else { other } {
        return;
    }
    table.header_rows = last;
    for c in &mut table.columns {
        let own = c.header_cells.iter().filter(|h| h[0] == last).count();
        c.path.truncate(c.path.len().saturating_sub(own));
        c.header_cells.retain(|h| h[0] != last);
    }
    for r in table.records.iter_mut().filter(|r| r.row == last) {
        r.role = Row::Data;
    }
}

/// A table that crosses names with periods or kinds, for a schema that asks for
/// one record per cell.
pub struct Crossed {
    /// The field for what heads a column.
    pub head: usize,
    /// The field for the cell.
    pub value: usize,
    pub columns: Vec<u32>,
}

/// Item, year and value from a table with a column for every year.
pub fn crossed(lens: &Lens<'_>, grid: &Grid) -> Option<Crossed> {
    const HEADS: &[&str] = &[
        "basis", "period", "year", "quarter", "month", "column", "measure", "metric", "tier",
        "scenario", "term",
    ];
    const VALUES: &[&str] = &["value", "amount", "rate", "price", "figure", "fee", "cost"];
    let named = |f: usize, names: &[&str]| {
        let own = super::text::tokens(&lens.wanted[f].field.name);
        own.last().is_some_and(|t| names.contains(&t.as_str()))
    };
    let only = |test: &dyn Fn(usize) -> bool| {
        let mut all = (0..lens.wanted.len()).filter(|&f| lens.wanted[f].field.leaf() && test(f));
        all.next().filter(|_| all.next().is_none())
    };
    let head = only(&|f| named(f, HEADS))?;
    let value = only(&|f| f != head && (lens.wanted[f].sort.counts() || named(f, VALUES)))?;
    let table = &grid.table;
    let mut names = std::collections::BTreeSet::new();
    let columns: Vec<u32> = (0..table.cols)
        .filter(|&c| {
            let title = table.columns[c as usize].path.last();
            digits(column(table, c, table.header_rows)).is_some_and(|d| d >= 0.3)
                && title.is_some_and(|t| !t.trim().is_empty() && names.insert(t.clone()))
        })
        .collect();
    (columns.len() >= 2 && table.header_rows > 0).then_some(Crossed {
        head,
        value,
        columns,
    })
}

/// A year or a short label of a period heads a column of figures: 2021, Q3.
fn period(text: &str) -> bool {
    let year = |w: &str| {
        w.len() == 4 && matches!(&w[..2], "19" | "20") && w.bytes().all(|b| b.is_ascii_digit())
    };
    let mut words = text
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty());
    words.clone().any(year) || words.all(|w| w.len() <= 3)
}

/// Where the records of a table start.
pub struct Starts {
    /// The rows that start a record, when something counts the records.
    pub rows: Option<std::collections::BTreeSet<u32>>,
    /// The column whose cells in those rows are nothing but a counted label.
    pub label: Option<u32>,
    /// The columns that give amounts, dates and codes.
    pub typed: Vec<u32>,
}

/// The rows that start a record, when a column counts the records and rows
/// without a number stand between them; and the columns that give amounts, dates
/// and codes.
pub fn starts(lens: &Lens<'_>, grid: &Grid, map: &Mapping) -> Starts {
    let table = &grid.table;
    // The number at the start of a cell, or at the end of a short label: Comp 2.
    let number = |row: &records::Row, col: u32| {
        let text = row.cells.iter().find(|c| c.col == col)?.text.trim();
        let words: Vec<&str> = text.split_whitespace().collect();
        let named = (2..=3).contains(&words.len())
            && words[..words.len() - 1]
                .iter()
                .all(|w| w.chars().all(|c| c.is_alphabetic() || c == '#'));
        let word = if named { words.last() } else { words.first() }?;
        let word = word
            .trim_start_matches('#')
            .trim_end_matches(['.', ')', ':']);
        let plain = word.len() <= 4 && word.bytes().all(|b| b.is_ascii_digit());
        // 1990, 1991 are years, 0004 is the fourth record.
        let number = plain.then(|| word.parse::<u32>().ok()).flatten()?;
        (number < 1000).then_some((number, named))
    };
    let all = body(table, map.from).count();
    let mut columns: Vec<u32> = map.columns.iter().flatten().map(|c| c.0).collect();
    columns.push(0);
    columns.sort_unstable();
    // Labels and plain numbers count apart: 58 Miles is not the record after Comp 1.
    let kinds = columns.iter().flat_map(|&c| [(c, true), (c, false)]);
    let counted = kinds.into_iter().find_map(|(col, named)| {
        let said: Vec<(u32, u32)> = body(table, map.from)
            .filter_map(|r| {
                let (n, label) = number(r, col)?;
                (label == named).then_some((r.row, n))
            })
            .collect();
        // One more than the number before it, or the first of a new count.
        let steps = said.windows(2).filter(|w| w[1].1 == w[0].1 + 1).count();
        let anew = said
            .windows(2)
            .filter(|w| w[1].1 == 1 && w[0].1 > 1)
            .count();
        (said.len() >= 3
            && steps >= 2
            && (steps + anew) * 5 >= (said.len() - 1) * 4
            && said.len() < all)
            .then(|| (said.iter().map(|s| s.0).collect(), named.then_some(col)))
    });
    let typed = map
        .columns
        .iter()
        .enumerate()
        .filter(|(f, _)| {
            matches!(
                lens.wanted[*f].sort,
                Sort::Amount | Sort::Money | Sort::Date | Sort::Code
            )
        })
        .filter_map(|(_, c)| Some((*c)?.0))
        .filter(|&c| holds(table, map.from, c))
        .collect();
    let (rows, label) = counted.map_or((None, None), |(rows, label)| (Some(rows), label));
    Starts { rows, label, typed }
}

pub fn grid(mut table: Table, bbox: Rect, near: &[String], vocabulary: &mut Vocabulary) -> Grid {
    undress(&mut table);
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
    // A column stands where its figures stand. A label over several columns
    // names a place only for a column that has nothing below it.
    let printed = |under: bool| {
        let mut extent = vec![(f32::MAX, f32::MIN); table.cols as usize];
        let rows = table.records.iter();
        let rows = rows.filter(|r| (r.row >= table.header_rows) == under);
        for c in rows
            .flat_map(|r| &r.cells)
            .filter(|c| c.colspan == 1 && !c.text.trim().is_empty())
        {
            let e = &mut extent[c.col as usize];
            *e = (e.0.min(c.bbox.x), e.1.max(c.bbox.x + c.bbox.w));
        }
        extent
    };
    let extent = printed(true)
        .into_iter()
        .zip(printed(false))
        .map(|(below, label)| if below.0 <= below.1 { below } else { label })
        .collect();
    let digits = (0..table.cols)
        .map(|c| digits(column(&table, c, 0)))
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
        aligned: false,
    }
}

/// A sum that a page hands on to the next is no record: Carried forward.
fn carried(row: &records::Row) -> bool {
    let cell = row.cells.iter().find(|c| !c.text.trim().is_empty());
    let words = cell.map_or(vec![], |c| super::text::tokens(&c.text));
    let own: Vec<&str> = words.iter().map(String::as_str).collect();
    let pair = |w: &[&str]| {
        matches!(w, ["carried" | "brought", "forward" | "over" | "down"])
            || matches!(w, ["à" | "a", "reporter"] | ["suma", "sigue"])
    };
    own.len() <= 6
        && (own.windows(2).any(pair) || matches!(own[..], ["übertrag" | "transport" | "riporto"]))
}

/// The label of a sum can stand right of the first column, below the quantities or
/// the prices: words in a column that holds figures in the records above, and
/// beside them nothing but figures.
fn summed(table: &Table, from: u32, row: &records::Row) -> bool {
    let start = |c: &Cell| c.text.trim().chars().next();
    let words = |c: char| c.is_alphabetic();
    let mut printed = row.cells.iter().filter(|c| start(c).is_some());
    let Some(label) = printed.next().filter(|c| c.col > 0) else {
        return false;
    };
    let figures = |c: &Cell| c.text.contains(|c: char| c.is_ascii_digit());
    let mut beside = printed.peekable();
    if !start(label).is_some_and(words) || beside.peek().is_none() || !beside.all(figures) {
        return false;
    }
    let at = |row: &records::Row, col: u32| cell(row, col).and_then(start);
    let above = |r: &&records::Row| r.row >= from && r.role == Row::Data && at(r, 0).is_some();
    let mut above = table
        .records
        .iter()
        .take_while(|r| r.row < row.row)
        .filter(above)
        .filter_map(|r| at(r, label.col))
        .peekable();
    above.peek().is_some() && !above.any(words)
}

/// The rows that hold records, from a given row on.
pub fn body(table: &Table, from: u32) -> impl Iterator<Item = &records::Row> {
    table.records.iter().filter(move |r| {
        r.row >= from
            && !carried(r)
            && !summed(table, from, r)
            && (matches!(r.role, Row::Data | Row::Unresolved)
                || (r.row < table.header_rows && r.role != Row::Blank))
    })
}

/// The same with the rows of totals, which are items of a statement.
pub fn lines(table: &Table, from: u32) -> impl Iterator<Item = &records::Row> {
    let kept = |r: &&records::Row| matches!(r.role, Row::Data | Row::Unresolved | Row::Total);
    table
        .records
        .iter()
        .filter(move |r| r.row >= from && kept(r))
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
        if wanted.measured && !value::measure(text) {
            continue;
        }
        good += match &wanted.field.kind {
            Kind::Choice(options) => value::option(options, text).map_or(0., |o| o.1),
            _ => {
                let words: Vec<&str> = text.split_whitespace().collect();
                value::find(wanted.sort, &words, &[], habits).map_or(0., |(r, f)| {
                    // 27 KG is a number with its unit.
                    let unit = wanted.sort.counts()
                        && r.start == 0
                        && words.len() - r.len() <= 2
                        && words[r.end..]
                            .iter()
                            .all(|w| !w.chars().any(|c| c.is_ascii_digit()));
                    if r.len() == words.len() {
                        f
                    } else if unit {
                        0.9 * f
                    } else {
                        0.4 * f
                    }
                })
            }
        };
    }
    (if all == 0 { 0.5 } else { good / all as f32 }, all)
}

fn column(table: &Table, col: u32, from: u32) -> impl Iterator<Item = &str> {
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
            // A paragraph in the first row is no header.
            let like = if header.len() > 16 {
                0.
            } else {
                lens.header(f, header, &grid.context, vocabulary)
            };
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
        && let Some(f) = (0..fields).find(|&f| lens.wanted[f].sort == Sort::Text)
    {
        columns[f] = Some((0, 0.55));
    }
    let score: f32 = columns.iter().flatten().map(|c| c.1).sum();
    let upright = ((enough(&columns, fields) || (spread && score > 0.))
        && (grid.headed || body(table, table.header_rows).next().is_some()))
    .then(|| {
        name_column(lens, grid, &mut columns, habits);
        remaining(lens, grid, &mut columns, habits);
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
        && let Some(x) = crossed(lens, grid)
        && !x.columns.contains(&0)
        && let Some(f) =
            (0..fields).find(|&f| f != x.head && f != x.value && lens.wanted[f].sort == Sort::Text)
    {
        let mut columns = vec![None; fields];
        columns[f] = Some((0, 0.7));
        columns[x.value] = Some((x.columns[0], 0.7));
        return Some(Mapping {
            grid: at,
            columns,
            sideways: false,
            from: table.header_rows,
            score: 1.,
            follows: false,
        });
    }
    if upright.is_none()
        && let Some(columns) = labelled(lens, grid, habits).or_else(|| priced(lens, grid, habits))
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
    let tokens = |f: usize| super::text::tokens(&lens.wanted[f].field.name);
    let all = 0..lens.wanted.len();
    // Two fields that ask for a value need a header to tell them apart.
    if all
        .clone()
        .filter(|&f| tokens(f).last().is_some_and(|t| t == "value"))
        .count()
        > 1
    {
        return None;
    }
    let plain = all.clone().find(|&f| tokens(f) == ["value"]);
    // The word must be the noun: item_value, and not value_impact.
    let nouns = ["value", "result", "rate"];
    let noun = |&f: &usize| {
        f != label
            && tokens(f)
                .last()
                .is_some_and(|t| nouns.contains(&t.as_str()))
    };
    let value = plain.or_else(|| all.clone().find(noun))?;
    // A name and a value in lines of text are no record with many fields.
    if grid.aligned && lens.wanted.len() > 10 {
        return None;
    }
    let words = grid.digits[0].is_some_and(|d| d < 0.4);
    let (fit, cells) = fit(lens, value, column(table, 1, 0), habits);
    if !words || cells < 2 || fit < 0.3 {
        return None;
    }
    let mut columns = vec![None; lens.wanted.len()];
    columns[label] = Some((0, 0.6));
    columns[value] = Some((1, 0.6));
    // Further values, such as one in other units, stand in the next columns.
    let more = all.filter(|&f| f != value && f != label && tokens(f).iter().any(|t| t == "value"));
    for (f, col) in more.zip(2..table.cols) {
        columns[f] = Some((col, 0.55));
    }
    Some(columns)
}

/// The one column of words that no header gave away belongs to the one field that
/// asks for a description.
fn remaining(lens: &Lens<'_>, grid: &Grid, columns: &mut [Option<(u32, f32)>], habits: &Habits) {
    if columns.iter().flatten().count() < 2 {
        return;
    }
    let taken = |c: u32| columns.iter().flatten().any(|m| m.0 == c);
    let words: Vec<u32> = (0..grid.table.cols)
        .filter(|&c| !taken(c) && grid.digits[c as usize].is_some_and(|d| d < 0.3))
        .collect();
    let open: Vec<usize> = (0..lens.wanted.len())
        .filter(|&f| columns[f].is_none() && lens.wanted[f].sort == Sort::Text)
        .filter(|&f| {
            super::text::tokens(&lens.wanted[f].field.name)
                .iter()
                .any(|t| matches!(t.as_str(), "description" | "item" | "product" | "name"))
        })
        .collect();
    if let ([c], [f]) = (&words[..], &open[..]) {
        let (fit, cells) = fit(
            lens,
            *f,
            column(&grid.table, *c, grid.table.header_rows),
            habits,
        );
        if cells >= 2 && fit >= 0.5 {
            columns[*f] = Some((*c, 0.5));
        }
    }
}

/// A list without a header: words on the left, an amount on the right. They are
/// what was bought and what it cost.
fn priced(lens: &Lens<'_>, grid: &Grid, habits: &Habits) -> Option<Vec<Option<(u32, f32)>>> {
    let table = &grid.table;
    if table.header_rows > 0 || !(2..=4).contains(&table.cols) || lens.wanted.len() > 10 {
        return None;
    }
    let named = |names: &[&str], sort: Sort| {
        names.iter().find_map(|n| {
            (0..lens.wanted.len()).find(|&f| {
                lens.wanted[f].sort == sort
                    && super::text::tokens(&lens.wanted[f].field.name)
                        .iter()
                        .any(|t| t == n)
            })
        })
    };
    let item = named(
        &["description", "item", "product", "service", "name"],
        Sort::Text,
    )?;
    let cost = named(&["total", "amount", "price", "charge", "cost"], Sort::Money)?;
    let left = (0..table.cols - 1).find(|&c| grid.digits[c as usize].is_some_and(|d| d < 0.4))?;
    let last = table.cols - 1;
    let (fit, cells) = fit(lens, cost, column(table, last, 0), habits);
    if fit < 0.7 || cells < 2 {
        return None;
    }
    let mut columns = vec![None; lens.wanted.len()];
    columns[item] = Some((left, 0.5));
    columns[cost] = Some((last, 0.5));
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

/// Whether a block adds up the records of the table before it: it is narrower and
/// opens with a sum.
pub fn sums(before: &Grid, grid: &Grid) -> bool {
    let printed = grid.table.records.iter().flat_map(|r| &r.cells);
    let mut opening = printed.map(|c| super::text::tokens(&c.text));
    grid.table.cols < before.table.cols
        && opening.find(|t| !t.is_empty()).is_some_and(|t| {
            let mut first = t.iter().take(2);
            first.any(|t| t == "total" || t == "subtotal")
        })
}

/// Read a table that has no header of its own through the map of an earlier
/// one, when its columns stand in the same places and hold the same kind of
/// print. `root` is the table that carries the header.
pub fn follow(
    lens: &Lens<'_>,
    first: &Mapping,
    root: &Grid,
    before: &Grid,
    grid: &Grid,
    at: usize,
    habits: &Habits,
) -> Option<Mapping> {
    if sums(before, grid) {
        return None;
    }
    let mut columns = vec![None; first.columns.len()];
    let (mut fits, mut count, mut misfits) = (0., 0, 0);
    // A column that was blank so far must not take the place of a filled one.
    let blank = |c: u32| before.digits[c as usize].is_none();
    let mut order: Vec<(usize, u32, f32)> = first
        .columns
        .iter()
        .enumerate()
        .filter_map(|(f, m)| m.map(|(c, strength)| (f, c, strength)))
        .collect();
    order.sort_by_key(|&(_, c, _)| blank(c));
    for (f, c, strength) in order {
        let (a, b) = before.extent[c as usize];
        let shared = |e: &(f32, f32)| e.1.min(b) - e.0.max(a);
        let Some((col, e)) = grid
            .extent
            .iter()
            .enumerate()
            .filter(|(_, e)| e.0 <= e.1 && shared(e) > 0.)
            .max_by(|x, y| shared(x.1).total_cmp(&shared(y.1)))
        else {
            continue;
        };
        let col = col as u32;
        let least = if blank(c) { 0.6 } else { 0.3 };
        if shared(e) < least * (b - a).min(e.1 - e.0)
            || columns.iter().flatten().any(|x: &(u32, f32)| x.0 == col)
        {
            continue;
        }
        if let (Some(a), Some(b)) = (before.digits[c as usize], grid.digits[col as usize]) {
            if !before.headed && (a - b).abs() > 0.4 {
                misfits += 1;
                continue;
            }
            fits += fit(lens, f, column(&grid.table, col, 0), habits).0;
            count += 1;
        }
        columns[f] = Some((col, strength));
    }
    let filled = |c: &&(u32, f32)| !blank(c.0);
    let matched = first.columns.iter().flatten().filter(filled).count();
    if misfits * 4 > count || count * 3 < matched * 2 || count < 2 || fits / (count as f32) < 0.75 {
        return None;
    }
    // Does a row hold the same kind of print as the columns, or is it a header?
    let reads = |row: &records::Row| {
        let said: Vec<bool> = columns
            .iter()
            .enumerate()
            .filter_map(|(f, c)| {
                let col = (*c)?.0;
                // A cell over several columns, such as a running head, names none of them.
                let own = cell(row, col).filter(|c| c.colspan == 1)?;
                let text = Some(own.text.trim()).filter(|t| !t.is_empty())?;
                let kind = digits(std::iter::once(text))?;
                let usual = grid.digits[col as usize].unwrap_or(kind);
                Some(
                    (kind - usual).abs() <= 0.5
                        && fit(lens, f, std::iter::once(text), habits).0 >= 0.5,
                )
            })
            .collect();
        (said.len() >= 2).then(|| said.iter().filter(|&&s| s).count() * 4 >= said.len() * 3)
    };
    // A header that is not the one of the first table starts another table.
    if grid
        .table
        .records
        .iter()
        .take(grid.table.header_rows as usize)
        .any(|r| reads(r) == Some(false))
    {
        let words = |g: &Grid| {
            g.headers
                .iter()
                .flatten()
                .copied()
                .collect::<std::collections::BTreeSet<u32>>()
        };
        let (a, b) = (words(root), words(grid));
        let common = a.intersection(&b).count();
        // A running head above the same header adds words of its own.
        let inside = a.len() >= 3 && common * 5 >= a.len() * 4;
        if common * 2 < a.union(&b).count() && !inside {
            return None;
        }
    }
    let from = grid
        .table
        .records
        .iter()
        .find(|r| reads(r) == Some(true))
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

/// Share of digits among the letters and digits of some print.
fn digits<'a>(print: impl Iterator<Item = &'a str>) -> Option<f32> {
    let (mut figures, mut all) = (0, 0);
    for c in print.flat_map(str::chars).filter(|c| c.is_alphanumeric()) {
        all += 1;
        figures += usize::from(c.is_ascii_digit());
    }
    (all > 0).then(|| figures as f32 / all as f32)
}

/// Whether any row prints something in a column of its own.
pub fn holds(table: &Table, from: u32, col: u32) -> bool {
    column(table, col, from).any(|t| !t.trim().is_empty())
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

/// The one name in a header row that is a band over the whole table.
pub fn band(table: &Table) -> Option<&Cell> {
    let row = table
        .records
        .iter()
        .find(|r| r.row == 0 && table.header_rows > 0)?;
    let mut said = row.cells.iter().filter(|c| !c.text.trim().is_empty());
    said.next().filter(|c| c.col == 0 && said.next().is_none())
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
