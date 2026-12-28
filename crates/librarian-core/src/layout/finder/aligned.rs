//! Tables of words that the decision trees do not know: lines whose entries
//! stand on the same columns.
use super::{Field, Piece, Sheet};
use crate::layout::geom::{median, union_all};
use std::ops::Range;

/// How many entries a line holds at least, and how many such lines a table.
const ENTRIES: usize = 3;
const LINES: usize = 3;
/// In type sizes: the blank between two columns at least, the width of the
/// entries on average at most, and the distance of two lines at most.
const GAP: f32 = 1.0;
const WIDTH: f32 = 12.0;
const STEP: f32 = 6.0;
/// Of 31 such blocks on labelled pages of web files 30 lie in a table.
const LIKELY: f32 = 0.9;

type Column = (f32, f32);

impl Sheet {
    /// Fields among the words that are still free. A line with a piece of a
    /// field that the trees found ends a block.
    pub(crate) fn aligned(&self, fields: &[Field], free: &[bool]) -> Vec<Field> {
        let taken = |piece: &Piece| piece.words.iter().any(|&id| !free[id as usize]);
        let mut held: Vec<bool> = self.pieces.iter().map(taken).collect();
        for field in fields.iter().filter(|field| field.likely >= 0.5) {
            field.pieces.iter().for_each(|&at| held[at] = true);
        }
        let lines: Vec<Range<usize>> = self.lines.iter().map(|l| l.pieces.clone()).collect();
        blocks(&self.pieces, &lines, &held)
            .into_iter()
            .map(|block| Field {
                bbox: union_all(self.pieces[block.clone()].iter().map(|p| p.bbox)),
                words: self.pieces[block.clone()]
                    .iter()
                    .map(|p| p.words.len())
                    .sum(),
                likely: LIKELY,
                pieces: block.collect(),
            })
            .collect()
    }
}

fn blocks(pieces: &[Piece], lines: &[Range<usize>], held: &[bool]) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    let mut at = 0;
    while at < lines.len() {
        let Some((count, columns)) = block(pieces, &lines[at..], held) else {
            at += 1;
            continue;
        };
        let lines = &lines[at..at + count];
        if tabular(pieces, lines, &columns) {
            found.push(lines[0].start..lines[count - 1].end);
        }
        at += count;
    }
    found
}

/// How many lines from the first one on have their entries on the same
/// columns, and these columns.
fn block(pieces: &[Piece], lines: &[Range<usize>], held: &[bool]) -> Option<(usize, Vec<Column>)> {
    // Bullets, arrows and lone colons are no entries.
    let named = |piece: &&Piece| piece.tally.letters + piece.tally.digits > 0;
    let full = |line: &Range<usize>| pieces[line.clone()].iter().filter(named).count() >= ENTRIES;
    if !full(lines.first()?) {
        return None;
    }
    let mut columns: Vec<Column> = Vec::new();
    let mut count = 0;
    let mut found = None;
    for (at, line) in lines.iter().enumerate() {
        let row = &pieces[line.clone()];
        let size = row.iter().fold(1.0f32, |size, piece| size.max(piece.size));
        let step = |above: &Range<usize>| row[0].baseline - pieces[above.start].baseline;
        let far = at > 0 && step(&lines[at - 1]) > STEP * size;
        if far || held[line.clone()].contains(&true) {
            break;
        }
        let Some(wider) = placed(&columns, row, size) else {
            break;
        };
        columns = wider;
        if full(line) {
            count += 1;
            if count >= LINES {
                found = Some((at + 1, columns.clone()));
            }
        }
    }
    found
}

/// The columns with the entries of another line in them. There are none when
/// an entry meets two columns, two entries meet one, or a gap closes.
fn placed(columns: &[Column], row: &[Piece], size: f32) -> Option<Vec<Column>> {
    let slack = 0.1 * size;
    let mut wider = columns.to_vec();
    let mut used = vec![false; columns.len()];
    for piece in row {
        let (left, right) = (piece.bbox.x, piece.bbox.right());
        let meets = |column: &Column| left < column.1 - slack && right > column.0 + slack;
        let met: Vec<usize> = (0..wider.len()).filter(|&at| meets(&wider[at])).collect();
        match met[..] {
            [] => {
                wider.push((left, right));
                used.push(true);
            }
            [at] if !used[at] => {
                used[at] = true;
                wider[at] = (wider[at].0.min(left), wider[at].1.max(right));
            }
            _ => return None,
        }
    }
    wider.sort_by(|a, b| a.0.total_cmp(&b.0));
    wider
        .windows(2)
        .all(|pair| pair[1].0 - pair[0].1 >= GAP * size)
        .then_some(wider)
}

/// Whether the lines are rows of a table and not columns of text.
fn tabular(pieces: &[Piece], lines: &[Range<usize>], columns: &[Column]) -> bool {
    let (start, end) = (lines[0].start, lines[lines.len() - 1].end);
    let block = &pieces[start..end];
    let width = |entries: &[&Piece]| {
        let sum: f32 = entries.iter().map(|p| p.bbox.w / p.size).sum();
        sum / entries.len().max(1) as f32
    };
    let whole = lines.iter().filter(|l| l.len() == columns.len()).count();
    if 2 * whole < lines.len() || width(&block.iter().collect::<Vec<_>>()) > WIDTH {
        return false;
    }
    let size = median(&mut block.iter().map(|p| p.size).collect::<Vec<_>>());
    let mut steps: Vec<f32> = lines
        .windows(2)
        .map(|pair| pieces[pair[1].start].baseline - pieces[pair[0].start].baseline)
        .collect();
    let near = 2.6 * median(&mut steps).max(1.2 * size);
    let (top, bottom) = (block[0].baseline, block[block.len() - 1].baseline);
    // The text of a page column goes on above or below the lines.
    let flows = |column: &Column| {
        let inside = |p: &&Piece| p.bbox.x < column.1 && p.bbox.right() > column.0;
        let entries: Vec<&Piece> = block.iter().filter(inside).collect();
        let goes_on = |p: &&Piece| {
            p.bbox.w > WIDTH * size
                && (p.bbox.x - column.0).abs() < 0.4 * size
                && p.baseline > top - near
                && p.baseline < bottom + near
        };
        width(&entries) >= WIDTH
            && pieces[..start]
                .iter()
                .chain(&pieces[end..])
                .filter(goes_on)
                .count()
                >= 2
    };
    !columns.first().is_some_and(flows) && !columns.last().is_some_and(flows)
}

#[cfg(test)]
mod tests {
    use super::super::Tally;
    use super::*;
    use crate::layout::Rect;

    fn sheet(rows: &[&[(f32, f32)]]) -> (Vec<Piece>, Vec<Range<usize>>) {
        let (mut pieces, mut lines) = (Vec::new(), Vec::new());
        for (line, row) in rows.iter().enumerate() {
            let start = pieces.len();
            for &(x, w) in *row {
                let y = 12.0 * line as f32;
                pieces.push(Piece {
                    bbox: Rect::new(x, y, w, 10.0),
                    words: vec![pieces.len() as u32],
                    line,
                    size: 10.0,
                    baseline: y + 8.0,
                    tally: Tally {
                        letters: usize::from(w > 5.0),
                        ..Tally::default()
                    },
                    figure: false,
                    opens_low: false,
                    ends: false,
                    dotted: false,
                });
            }
            lines.push(start..pieces.len());
        }
        (pieces, lines)
    }

    fn found(rows: &[&[(f32, f32)]]) -> Vec<(usize, usize)> {
        let (pieces, lines) = sheet(rows);
        let blocks = blocks(&pieces, &lines, &vec![false; pieces.len()]);
        blocks.into_iter().map(|b| (b.start, b.end)).collect()
    }

    #[test]
    fn words_on_the_same_columns_are_a_table_and_columns_of_text_are_not() {
        let entries: [&[(f32, f32)]; 5] = [
            &[(50.0, 400.0)],
            &[(50.0, 40.0), (150.0, 60.0), (300.0, 30.0)],
            &[(50.0, 70.0), (150.0, 40.0), (300.0, 50.0)],
            &[(150.0, 30.0)],
            &[(50.0, 30.0), (150.0, 50.0), (300.0, 80.0)],
        ];
        assert_eq!(found(&entries), [(1, 11)]);
        // Three columns of text fill their width.
        let text: &[(f32, f32)] = &[(50.0, 150.0), (215.0, 150.0), (380.0, 150.0)];
        assert!(found(&[text; 5]).is_empty());
        // Values beside a column of text that goes on below them.
        let beside: &[(f32, f32)] = &[(50.0, 40.0), (120.0, 30.0), (215.0, 200.0)];
        let below: &[(f32, f32)] = &[(215.0, 200.0)];
        assert!(found(&[beside, beside, beside, below, below]).is_empty());
        // A bullet is no entry.
        let listed: &[(f32, f32)] = &[(50.0, 4.0), (70.0, 40.0), (215.0, 60.0)];
        assert!(found(&[listed; 4]).is_empty());
    }
}
