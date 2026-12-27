//! Lists of records from tables: the keys of the schema are matched to the
//! header paths of the columns once, then every row is read through that map.
use super::{
    find::Lens,
    sheet::Vocabulary,
    value::{self, Habits, Sort},
};
use crate::records::{self, Kind as Row, Table};

pub struct Grid {
    pub table: Table,
    /// Tokens of every header path.
    headers: Vec<Vec<u32>>,
    context: Vec<u32>,
}

pub struct Mapping {
    pub grid: usize,
    /// Column of every field, with its strength.
    pub columns: Vec<Option<(u32, f32)>>,
    pub score: f32,
}

pub fn grid(table: Table, near: &[String], vocabulary: &mut Vocabulary) -> Grid {
    let mut ids = |s: &str| -> Vec<u32> {
        super::text::tokens(s)
            .into_iter()
            .map(|t| vocabulary.id(t))
            .collect()
    };
    let headers = table
        .columns
        .iter()
        .map(|c| ids(&c.path.join(" ")))
        .collect();
    let context = near.iter().flat_map(|s| ids(s)).collect();
    Grid {
        table,
        headers,
        context,
    }
}

pub fn body(table: &Table) -> impl Iterator<Item = &records::Row> {
    table
        .records
        .iter()
        .filter(|r| r.row >= table.header_rows && matches!(r.role, Row::Data | Row::Unresolved))
}

fn fit(sort: Sort, table: &Table, col: u32, habits: &Habits) -> f32 {
    let (mut good, mut all) = (0., 0.);
    for row in body(table) {
        for c in row
            .cells
            .iter()
            .filter(|c| c.col == col && !c.text.trim().is_empty())
        {
            let words: Vec<&str> = c.text.split_whitespace().collect();
            all += 1.;
            good += value::find(sort, &words, habits.comma)
                .map_or(0., |(r, f)| if r.start == 0 { f } else { 0.5 * f });
        }
    }
    if all == 0. { 0.5 } else { good / all }
}

/// Match fields to columns one to one, the strongest pairs first.
pub fn map(
    lens: &Lens<'_>,
    grid: &Grid,
    at: usize,
    habits: &Habits,
    vocabulary: &Vocabulary,
) -> Option<Mapping> {
    let mut pairs = Vec::new();
    for (f, wanted) in lens.wanted.iter().enumerate() {
        for (c, header) in grid.headers.iter().enumerate() {
            let like = lens.header(f, header, &grid.context, vocabulary);
            if like >= 0.45 {
                let strength =
                    like * (0.45 + 0.55 * fit(wanted.sort, &grid.table, c as u32, habits));
                pairs.push((strength, f, c as u32));
            }
        }
    }
    pairs.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut columns: Vec<Option<(u32, f32)>> = vec![None; lens.wanted.len()];
    let mut used = std::collections::BTreeSet::new();
    for (strength, f, c) in pairs {
        if strength >= 0.42 && columns[f].is_none() && used.insert(c) {
            columns[f] = Some((c, strength));
        }
    }
    let score: f32 = columns.iter().flatten().map(|c| c.1).sum();
    let matched = columns.iter().flatten().count();
    let rows = body(&grid.table).count();
    // Two columns make a record; one is enough when the list wants only one or two values.
    let enough = matched >= 2 || (matched == 1 && lens.wanted.len() <= 2);
    (enough && rows > 0).then_some(Mapping {
        grid: at,
        columns,
        score,
    })
}
