//! Doubtful digits of a scan, settled by the sums of their table.
//!
//! The reader of an image is often of two minds about a digit. A sum that holds in
//! the other columns and fails in this one says which of the two was printed, as a
//! check digit does: only the likeliest change that makes it come out is taken, and
//! only if chance would hardly make one.
use super::{Broken, Cell, Document, DocumentInput, Found, Grid, Place, Role, Word, reading};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// The lead of a digit from which the next one is not right more often than by chance.
const SURE: f32 = 5.0;
/// The most digits that are changed for one sum.
const TOGETHER: usize = 3;
/// The cheapest doubts of a sum that are tried.
const TRIED: usize = 40;
/// How much likelier than the next change the best one must be, as a logarithm.
const CLEAR: f32 = 3.0;
/// The bits that a change must hold beyond what chance would give.
const CHANCE: f32 = 7.0;
/// One in so many printed sums does not come out, as a logarithm.
const SOUND: f32 = 4.6;

/// Another reading of one digit.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Flip {
    cell: Place,
    /// Which digit of the amount.
    digit: usize,
    other: char,
    /// What it adds to the amount, in the smallest unit of the table.
    shift: i128,
    lead: f32,
}

/// Where a digit of a cell stands: the word and the character in it.
type Spot = (u32, usize);

/// The digits of a cell with their places. Nothing if the words are not its text.
fn spots(cell: &Cell, words: &[Word]) -> Option<Vec<(Spot, char)>> {
    let mut out = Vec::new();
    for &index in &cell.words {
        let letters = words.get(index as usize)?.text.chars().enumerate();
        let digits = letters.filter(|(_, c)| c.is_ascii_digit());
        out.extend(digits.map(|(at, c)| ((index, at), c)));
    }
    let text = cell.text.chars().filter(char::is_ascii_digit);
    text.eq(out.iter().map(|(_, c)| *c)).then_some(out)
}

/// The doubts about the digits of a table.
fn doubts(cells: &[Cell], words: &[Word]) -> BTreeMap<Place, Vec<(usize, char, f32)>> {
    let mut out: BTreeMap<Place, Vec<(usize, char, f32)>> = BTreeMap::new();
    for cell in cells {
        if cell.words.iter().all(|i| {
            let word = words.get(*i as usize);
            word.is_none_or(|word| word.doubts.is_empty())
        }) {
            continue;
        }
        let Some(spots) = spots(cell, words) else {
            continue;
        };
        for (digit, ((index, at), read)) in spots.into_iter().enumerate() {
            let doubts = words[index as usize].doubts.iter();
            let here = doubts.filter(|doubt| {
                let dollar = doubt.other == '$' && digit == 0;
                doubt.at as usize == at
                    && doubt.read == read
                    && (dollar || doubt.other.is_ascii_digit())
            });
            let found = here.map(|doubt| (digit, doubt.other, doubt.lead));
            out.entry((cell.row, cell.col)).or_default().extend(found);
        }
    }
    out
}

/// The likeliest change that makes a sum come out.
fn mend(grid: &Grid, broken: &Broken, flips: &BTreeMap<Place, Vec<Flip>>) -> Option<Vec<Flip>> {
    let total = broken.cell(broken.shape.0);
    let terms = broken.shape.1.iter();
    let terms = terms.map(|(at, sign)| (broken.cell(*at), -i128::from(*sign)));
    let mut open: Vec<(Flip, i128)> = std::iter::once((total, 1))
        .chain(terms)
        .filter_map(|(cell, sign)| Some((flips.get(&cell)?, sign)))
        .flat_map(|(flips, sign)| flips.iter().map(move |flip| (*flip, sign * flip.shift)))
        .collect();
    open.sort_by(|a, b| a.0.lead.total_cmp(&b.0.lead));
    open.truncate(TRIED);
    let mut found: Vec<(f32, Vec<usize>)> = Vec::new();
    let mut costs: Vec<f32> = Vec::new();
    let mut stack: Vec<Vec<usize>> = vec![Vec::new()];
    while let Some(chosen) = stack.pop() {
        for next in chosen.last().map_or(0, |last| last + 1)..open.len() {
            let same = |&i: &usize| {
                (open[i].0.cell, open[i].0.digit) == (open[next].0.cell, open[next].0.digit)
            };
            if chosen.iter().any(same) {
                continue;
            }
            let mut set = chosen.clone();
            set.push(next);
            let cost: f32 = set.iter().map(|i| open[*i].0.lead).sum();
            let change: i128 = set.iter().map(|i| open[*i].1).sum();
            costs.push(cost);
            if change == -broken.off {
                found.push((cost, set.clone()));
            }
            if set.len() < TOGETHER {
                stack.push(set);
            }
        }
    }
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (cost, best) = found.first()?;
    // A reading that the reader is sure of can stand against a change, not for one.
    let sure = best.iter().any(|i| open[*i].0.lead >= SURE);
    if sure || found.get(1).is_some_and(|next| next.0 - cost < CLEAR) {
        return None;
    }
    let cells = std::iter::once(total).chain(broken.shape.1.iter().map(|(at, _)| broken.cell(*at)));
    let unit = grid.unit(cells.clone()).max(1);
    let mut sizes: Vec<u128> = cells
        .filter_map(|cell| grid.values.get(&cell))
        .map(|value| value.unsigned_abs() / unit.unsigned_abs())
        .collect();
    sizes.sort_unstable_by(|a, b| b.cmp(a));
    let size = *sizes.get(1)? as f32 + 1.0;
    let tries = costs.iter().filter(|other| **other <= cost + CLEAR).count() as f32;
    let proof = (size / tries).log2() >= CHANCE && *cost + CLEAR <= size.ln() + SOUND;
    proof.then(|| best.iter().map(|i| open[*i].0).collect())
}

/// The digits of a table that its sums settle.
fn table(cells: &[Cell], words: &[Word]) -> Vec<(Spot, char)> {
    let doubts = doubts(cells, words);
    if doubts.values().all(Vec::is_empty) {
        return Vec::new();
    }
    let mut cells = cells.to_vec();
    let mut settled: Vec<(Spot, char)> = Vec::new();
    let mut closed: BTreeSet<Place> = BTreeSet::new();
    let Some((mut found, mut grid)) = reading(&cells) else {
        return settled;
    };
    // Each round settles at least one amount or closes one.
    for _ in 0..doubts.len() {
        let mut flips: BTreeMap<Place, Vec<Flip>> = BTreeMap::new();
        for (cell, doubts) in doubts.iter().filter(|(cell, _)| !closed.contains(cell)) {
            let (Some(amount), Some(value)) = (grid.printed.get(cell), grid.values.get(cell))
            else {
                continue;
            };
            let scale = 10i128.pow(grid.places.saturating_sub(amount.places));
            let text = cells.iter().find(|c| (c.row, c.col) == *cell);
            let digits: Vec<char> = text
                .map(|c| c.text.chars().filter(char::is_ascii_digit).collect())
                .unwrap_or_default();
            let shifted = doubts.iter().filter_map(|&(digit, other, lead)| {
                let place = (amount.digits as usize).checked_sub(digit + 1)?;
                // A dollar takes the digit away.
                let step = i128::from(other.to_digit(10).unwrap_or(0))
                    - i128::from(digits.get(digit)?.to_digit(10)?);
                let shift = step * 10i128.pow(place as u32) * scale;
                Some(Flip {
                    cell: *cell,
                    digit,
                    other,
                    shift: if *value < 0 { -shift } else { shift },
                    lead,
                })
            });
            flips.insert(*cell, shifted.collect());
        }
        let mends = found.fails.iter();
        let mends = mends.filter_map(|broken| mend(&grid, broken, &flips));
        let Some(mut best) = mends.min_by(|a, b| {
            let cost = |set: &[Flip]| set.iter().map(|flip| flip.lead).sum::<f32>();
            cost(a).total_cmp(&cost(b))
        }) else {
            break;
        };
        let mut trial = cells.clone();
        // From the last digit, for a dollar in the place of the first moves the others.
        best.sort_by_key(|flip| std::cmp::Reverse(flip.digit));
        for flip in &best {
            closed.insert(flip.cell);
            if let Some(cell) = trial.iter_mut().find(|c| (c.row, c.col) == flip.cell) {
                cell.text = with(&cell.text, flip.digit, flip.other);
            }
        }
        // A change must not break what came out before.
        let Some((after, next)) = reading(&trial).filter(|(after, _)| better(&found, after)) else {
            continue;
        };
        for flip in &best {
            let cell = cells.iter().find(|c| (c.row, c.col) == flip.cell);
            let spots = cell.and_then(|cell| spots(cell, words));
            if let Some(((spot, _), other)) = spots
                .and_then(|spots| spots.get(flip.digit).copied())
                .map(|spot| (spot, flip.other))
            {
                settled.push((spot, other));
            }
        }
        (cells, found, grid) = (trial, after, next);
    }
    settled
}

fn better(before: &Found, after: &Found) -> bool {
    after.proved.len() > before.proved.len() && before.proved.is_subset(&after.proved)
}

/// A text with another character in the place of one of its digits.
fn with(text: &str, digit: usize, other: char) -> String {
    let mut seen = 0;
    let letters = text.chars().map(|c| {
        let here = c.is_ascii_digit() && seen == digit;
        seen += usize::from(c.is_ascii_digit());
        if here { other } else { c }
    });
    letters.collect()
}

/// Settles the doubtful digits of all tables in the words of their pages, and says
/// whether any changed.
pub fn settle(input: &mut DocumentInput, document: &Document) -> bool {
    let pages = input.pages.iter().enumerate();
    let pages: HashMap<u32, usize> = pages.map(|(at, page)| (page.number, at)).collect();
    let mut any = false;
    for element in document.elements.iter().filter(|e| e.role == Role::Table) {
        let Some(at) = pages.get(&element.page) else {
            continue;
        };
        let words = &mut input.pages[*at].words;
        for ((index, at), other) in table(&element.cells, words) {
            let word = &mut words[index as usize];
            let text: String = word
                .text
                .chars()
                .enumerate()
                .map(|(i, c)| if i == at { other } else { c })
                .collect();
            let read = std::mem::replace(&mut word.text, text);
            word.misread.get_or_insert(read);
            any = true;
        }
    }
    any
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{Doubt, Rect};

    /// One word to a cell. `{38:0.9}` is a 3 that could be an 8.
    fn scan(rows: &[&[&str]]) -> (Vec<Cell>, Vec<Word>) {
        let (mut cells, mut words) = (Vec::new(), Vec::new());
        for (row, texts) in rows.iter().enumerate() {
            for (col, printed) in texts.iter().enumerate() {
                let mut word = Word::default();
                let mut rest = *printed;
                while let Some((before, after)) = rest.split_once('{') {
                    word.text.push_str(before);
                    let (doubt, after) = after.split_once('}').unwrap();
                    let (signs, lead) = doubt.split_once(':').unwrap();
                    let signs: Vec<char> = signs.chars().collect();
                    word.doubts.push(Doubt {
                        at: word.text.chars().count() as u32,
                        read: signs[0],
                        other: signs[1],
                        lead: lead.parse().unwrap(),
                    });
                    word.text.push(signs[0]);
                    rest = after;
                }
                word.text.push_str(rest);
                cells.push(Cell {
                    row: row as u32,
                    col: col as u32,
                    rowspan: 1,
                    colspan: 1,
                    header: row == 0,
                    text: word.text.clone(),
                    bbox: Rect::default(),
                    words: vec![words.len() as u32],
                    spans: Vec::new(),
                });
                words.push(word);
            }
        }
        (cells, words)
    }

    #[test]
    fn sums_settle_the_digits_that_the_reader_doubts_and_no_others() {
        let read = |tax: &str, sales: &str| {
            let (cells, words) = scan(&[
                &["", "2024", "2023"],
                &["Sales", sales, "41,907"],
                &["Services", "7,{38:4.0}85", "6,148"],
                &["Total revenue", "55,601", "48,055"],
                &["Cost of sales", "(31,274)", "(28,916)"],
                &["Tax", tax, "(4,127)"],
                &["Net income", "19,1{38:6.0}8", "15,012"],
            ]);
            let settled = table(&cells, &words).into_iter();
            let mut settled: Vec<_> = settled.map(|((word, at), c)| (word, at, c)).collect();
            settled.sort_unstable();
            settled
        };
        // Everything comes out, so the doubts do not matter.
        assert_eq!(read("(5,1{83:0.2}9)", "48,216"), []);
        // The tax was read with a 3 for the 8.
        assert_eq!(read("(5,1{38:1.2}9)", "48,216"), [(16, 4, '8')]);
        // The net income could be wrong as well.
        assert_eq!(read("(5,1{38:4.0}9)", "48,216"), []);
        // Two digits of one amount.
        let two = read("(5,189)", "4{38:1.0},2{71:0.5}6");
        assert_eq!(two, [(4, 1, '8'), (4, 4, '1')]);
        // The first digit is a dollar.
        assert_eq!(read("(5,189)", "{5$:1.5}48,216"), [(4, 0, '$')]);
        // The reader is sure of it: the misprint is reported and stays.
        assert_eq!(read("(5,139)", "48,216"), []);
    }
}
