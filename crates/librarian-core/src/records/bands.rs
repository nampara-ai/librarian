//! An independent check for native ledgers. Ignore the parser's column
//! assignments after collecting the table's word IDs. Require drawn
//! boundaries for the columns and a shared baseline for each proposed link.
use super::{
    Report, Table,
    amounts::{amount, sign_at_edge},
    charge,
};
use crate::layout::{Origin, Rect, Word};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Serialize, JsonSchema)]
pub struct Band {
    /// Spatial observations. These do not replace any source cells.
    pub links: Vec<Link>,
    /// Amount word indices without a unique supported assignment.
    pub unresolved: Vec<u32>,
    /// Groups of label words without a supported amount.
    pub unpaired_labels: Vec<Vec<u32>>,
}

#[derive(Serialize, JsonSchema)]
pub struct Link {
    /// Page-local word indices in horizontal order.
    pub label: Vec<u32>,
    pub header: Vec<u32>,
    pub amount: u32,
}

#[derive(Deserialize)]
pub(super) struct Page {
    pub(super) number: u32,
    pub(super) words: Vec<Word>,
    pub(super) rules: Vec<Rect>,
}

#[derive(Deserialize)]
pub(super) struct Pages {
    pub(super) pages: Vec<Page>,
}

pub(super) fn attach(report: &mut Report, bytes: &[u8]) -> Result<(), &'static str> {
    const NEED: &str = "Band checks require a PDF layout from parse --words";
    if report.format != "pdf" {
        return Err(NEED);
    }
    let pages = serde_json::from_slice::<Pages>(bytes).map_err(|_| NEED)?;
    let by_id: BTreeMap<_, _> = pages.pages.iter().map(|p| (p.number, p)).collect();
    if by_id.len() != pages.pages.len()
        || by_id.len() != report.pages.len()
        || report.pages.iter().any(|s| {
            by_id
                .get(&s.number)
                .is_none_or(|p| p.words.len() != s.words as usize)
        })
    {
        return Err(NEED);
    }
    // Bound repeated page scans on documents with many tiny tables.
    let mut remaining = 8_000_000;
    for table in &mut report.tables {
        let page = by_id[&table.page];
        charge(&mut remaining, page.rules.len() + page.words.len())
            .map_err(|_| "Band checks exceed the page scan budget")?;
        table.band = observe(table, page);
        if let Some(band) = &table.band {
            if !band.unresolved.is_empty() || !band.unpaired_labels.is_empty() {
                table.review.insert("band_unpaired".into());
            }
            if !corroborated(table, band, page) {
                table.review.insert("band_disagrees".into());
            }
        }
    }
    Ok(())
}

fn corroborated(table: &Table, band: &Band, page: &Page) -> bool {
    let mut by_word = BTreeMap::new();
    for row in &table.records {
        for cell in &row.cells {
            for &id in &cell.words {
                if by_word.insert(id, (row, cell)).is_some() {
                    return false;
                }
            }
        }
    }
    let owner = |ids: &[u32]| {
        let &(row, cell) = by_word.get(ids.first()?)?;
        (cell.words.as_slice() == ids).then_some((row, cell))
    };
    band.links.iter().all(|link| {
        let (Some((row, cell)), Some((_, header)), Some((_, label)), Some(word)) = (
            owner(&[link.amount]),
            owner(&link.header),
            owner(&link.label),
            page.words.get(link.amount as usize),
        ) else {
            return false;
        };
        if cell.row != label.row || cell.col == label.col || row.label_col != Some(label.col) {
            return false;
        }
        // Figures follow the sorted digit cells. Require one owner and no split sign.
        let i = row.figures.partition_point(|f| f.col < cell.col);
        let Some(figure) = row.figures.get(i) else {
            return false;
        };
        figure.col == cell.col
            && row
                .figures
                .get(i + 1)
                .is_none_or(|next| next.col != cell.col)
            && figure.parts == [cell.col]
            && figure.header == [header.row, header.col]
            && word.origin == Origin::Native
            && figure.matches_amount(&word.text)
    })
}

fn observe(table: &mut Table, p: &Page) -> Option<Band> {
    if table.origin != Origin::Native || table.rows < 2 {
        return None;
    }
    let ids: BTreeSet<_> = table
        .records
        .iter()
        .flat_map(|r| r.cells.iter())
        .flat_map(|c| c.words.iter().copied())
        .collect();
    if !(8..=65_536).contains(&ids.len()) || *ids.last()? as usize >= p.words.len() {
        return None;
    }
    let word = |i: u32| &p.words[i as usize];
    let mut bounds = word(*ids.first()?).bbox;
    for &i in &ids {
        let w = word(i);
        if w.origin != Origin::Native
            || w.hidden
            || w.rotated
            || w.leftward
            || w.quarter_turns != 0
            || w.excluded.is_some()
            || w.superscript_start.is_some()
            || !w.scripts.is_empty()
            || w.marks.strikeout
            || !w.bbox.finite()
            || w.bbox.w <= 0.
            || w.bbox.h <= 0.
            || !(1.0..=256.).contains(&w.size)
            || !w.baseline.is_finite()
            || w.baseline <= 0.
            || (w.baseline - w.bbox.bottom()).abs() > w.size * 0.5
            || w.text.trim().is_empty()
        {
            return None;
        }
        bounds = bounds.union(&w.bbox);
    }
    let mut cuts: Vec<_> = p
        .rules
        .iter()
        .filter(|r| {
            r.finite() && r.w.abs() <= 1. && r.y <= bounds.y && r.bottom() >= bounds.bottom()
        })
        .map(Rect::cx)
        .collect();
    cuts.sort_unstable_by(f32::total_cmp);
    cuts.dedup_by(|a, b| (*a - *b).abs() < 0.5);
    let left = cuts.partition_point(|&x| x <= bounds.x).checked_sub(1)?;
    let right = cuts.partition_point(|&x| x < bounds.right());
    let edges = cuts.get(left..=right)?;
    if !(3..=33).contains(&edges.len()) {
        return None;
    }
    let frame = Rect::from_edges(edges[0], bounds.y, *edges.last()?, bounds.bottom());
    // Reject a claimed table fragment if someone else's words or a missing
    // sign share its physical space.
    if p.words
        .iter()
        .enumerate()
        .any(|(id, w)| frame.contains_center(&w.bbox) && !ids.contains(&(id as u32)))
    {
        table.review.insert("band_frame_conflict".into());
        return None;
    }
    let mut columns = vec![Vec::new(); edges.len() - 1];
    for id in ids {
        let w = word(id);
        let col = edges.partition_point(|&x| x <= w.bbox.x).checked_sub(1)?;
        if w.bbox.right() > *edges.get(col + 1)? {
            return None;
        }
        columns[col].push(id);
    }
    for column in &mut columns {
        column.sort_unstable_by(|&a, &b| {
            word(a)
                .baseline
                .total_cmp(&word(b).baseline)
                .then_with(|| word(a).bbox.x.total_cmp(&word(b).bbox.x))
                .then_with(|| a.cmp(&b))
        });
    }
    let top = word(*columns.first()?.first()?);
    let same = |w: &Word, r: &Word| (w.baseline - r.baseline).abs() <= 0.15 * w.size.min(r.size);
    let mut headers = Vec::new();
    for column in &mut columns {
        let n = column.iter().take_while(|&&id| same(word(id), top)).count();
        if !(1..=12).contains(&n) {
            return None;
        }
        headers.push(column.drain(..n).collect::<Vec<_>>());
    }
    // A first line of amounts is insufficient evidence of a header.
    // Require a named stub and a named or period heading in every strip.
    if headers.iter().enumerate().any(|(col, group)| {
        !group.iter().any(|&id| {
            let s = word(id).text.trim();
            s.chars().any(char::is_alphabetic)
                || (col > 0 && s.len() == 4 && matches!(s.parse::<u16>(), Ok(1800..=2199)))
        })
    }) {
        return None;
    }
    let mut labels: Vec<Vec<u32>> = Vec::new();
    for &id in &columns[0] {
        if labels.last().is_none_or(|v| !same(word(v[0]), word(id))) {
            labels.push(vec![id]);
        } else {
            labels.last_mut()?.push(id);
        }
    }
    if labels.len() < 4
        || labels.iter().any(|v| {
            v.len() > 12
                || !v
                    .iter()
                    .any(|&i| word(i).text.chars().any(char::is_alphabetic))
        })
    {
        return None;
    }
    let y = |v: &Vec<u32>| word(v[0]).baseline;
    let mut min = f32::INFINITY;
    let mut max = 0f32;
    for pair in labels.windows(2) {
        let gap = y(&pair[1]) - y(&pair[0]);
        if gap < 1.1 * word(pair[0][0]).size.max(word(pair[1][0]).size) {
            return None;
        }
        min = min.min(gap);
        max = max.max(gap);
    }
    if max > 1.2 * min {
        return None;
    }
    for v in headers.iter_mut().chain(&mut labels) {
        v.sort_unstable_by(|&a, &b| word(a).bbox.x.total_cmp(&word(b).bbox.x));
        if v.windows(2)
            .any(|pair| word(pair[0]).bbox.cx() >= word(pair[1]).bbox.cx())
        {
            return None;
        }
    }
    let mut unresolved = vec![];
    let mut slots = BTreeMap::<(usize, usize), Vec<u32>>::new();
    for (col, values) in columns.iter().enumerate().skip(1) {
        for &id in values {
            let w = word(id);
            // Refuse split signs, ditto marks, units and footnotes.
            amount(&w.text)?;
            let k = labels.partition_point(|v| y(v) < w.baseline);
            let matches = k.saturating_sub(1)..(k + 1).min(labels.len());
            let mut aligned = matches.filter(|&i| same(word(labels[i][0]), w));
            if let Some(i) = aligned.next()
                && aligned.next().is_none()
            {
                slots.entry((i, col)).or_default().push(id);
            } else {
                unresolved.push(id);
            }
        }
    }
    let mut paired = BTreeSet::new();
    let mut links = vec![];
    for ((i, col), ids) in slots {
        if ids.len() != 1
            || labels[i]
                .last()
                .is_some_and(|&id| sign_at_edge(&word(id).text))
        {
            unresolved.extend(ids);
            continue;
        }
        paired.insert(i);
        links.push(Link {
            label: labels[i].clone(),
            header: headers[col].clone(),
            amount: ids[0],
        });
    }
    if paired.len() < 3 || paired.len() * 3 < labels.len() * 2 {
        return None;
    }
    let unpaired_labels = labels
        .into_iter()
        .enumerate()
        .filter_map(|(i, v)| (!paired.contains(&i)).then_some(v))
        .collect();
    unresolved.sort_unstable();
    Some(Band {
        links,
        unresolved,
        unpaired_labels,
    })
}
