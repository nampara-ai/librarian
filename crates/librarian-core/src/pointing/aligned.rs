//! Tables that exist only in the alignment of their lines. The parser calls such
//! print text, which is right for reading it. For the fields of a list it is a
//! source of candidates: lines that repeat an alignment are records, the gaps
//! that all of them share part the columns, and the words above a column name it.
use super::sheet::{Sheet, bottom, right};
use crate::layout::{Cell, Element, Evidence, Origin, Rect, Role};
use std::ops::Range;

/// One gap-separated piece of a line.
struct Piece {
    left: f32,
    right: f32,
    figures: bool,
}

struct Group {
    lines: Vec<usize>,
    pieces: Vec<Piece>,
}

/// Lines between two rows of the same table, at most.
const APART: usize = 24;
/// Lines of a header, at most.
const HEADER: usize = 6;

fn figures(text: &str) -> bool {
    let digits = text.chars().filter(char::is_ascii_digit).count();
    digits * 2 >= text.chars().filter(|c| c.is_alphanumeric()).count().max(1)
}

fn pieces(sheet: &Sheet, line: usize) -> Vec<Piece> {
    sheet.lines[line]
        .clone()
        .map(|s| &sheet.segments[s])
        .map(|s| {
            let print: String = sheet.words[s.words.clone()]
                .iter()
                .map(|w| w.text.as_str())
                .collect();
            Piece {
                left: s.bbox.x,
                right: right(&s.bbox),
                figures: figures(&print),
            }
        })
        .collect()
}

/// Share of the pieces of two lines that start or end at the same place and hold
/// the same kind of print.
fn alike(a: &[Piece], b: &[Piece], size: f32) -> f32 {
    let near = |x: f32, y: f32| (x - y).abs() < 0.6 * size;
    let same = a
        .iter()
        .filter(|p| {
            b.iter()
                .any(|q| p.figures == q.figures && (near(p.left, q.left) || near(p.right, q.right)))
        })
        .count();
    if same < 2 {
        return 0.;
    }
    let (few, many) = (a.len().min(b.len()), a.len().max(b.len()));
    if same * 5 >= few * 4 && same * 2 >= many {
        same as f32 / many as f32
    } else {
        0.
    }
}

fn top(sheet: &Sheet, line: usize) -> f32 {
    sheet.segments[sheet.lines[line].start].bbox.y
}

fn size(sheet: &Sheet, line: usize) -> f32 {
    let s = &sheet.segments[sheet.lines[line].start];
    s.size.max(s.bbox.h).max(4.)
}

fn words(sheet: &Sheet, line: usize) -> impl Iterator<Item = usize> {
    sheet.lines[line]
        .clone()
        .flat_map(move |s| sheet.segments[s].words.clone())
}

/// Whether a line gives a total: Subtotal, Sub Total, Total.
fn totals(sheet: &Sheet, line: usize) -> bool {
    words(sheet, line).take(3).any(|w| {
        let word = sheet.words[w].text.to_lowercase();
        let word = word.trim_matches(|c: char| !c.is_alphabetic());
        matches!(word, "total" | "totals" | "subtotal" | "sub-total")
    })
}

/// Horizontal extent of every column: what the words of the rows cover together.
/// A narrow gap parts two columns only when one of them holds figures alone.
fn columns(sheet: &Sheet, rows: &[usize]) -> Vec<(f32, f32)> {
    let mut spans: Vec<(f32, f32, bool, usize)> = rows
        .iter()
        .flat_map(|&l| words(sheet, l))
        .map(|w| {
            let w = &sheet.words[w];
            (w.bbox.x, right(&w.bbox), figures(&w.text), 1)
        })
        .collect();
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    let size = rows.iter().map(|&l| size(sheet, l)).fold(4., f32::max);
    let mut out: Vec<(f32, f32, bool, usize)> = Vec::new();
    for s in spans {
        match out.last_mut() {
            Some(o) if s.0 < o.1 + 0.1 * size => {
                o.1 = o.1.max(s.1);
                o.2 &= s.2;
                o.3 += 1;
            }
            _ => out.push(s),
        }
    }
    let mut joined: Vec<(f32, f32, bool, usize)> = Vec::new();
    for s in out {
        match joined.last_mut() {
            // Two words of a name, or a stray figure in a column of words.
            Some(o) if s.0 - o.1 < 0.95 * size && !(s.2 && s.3 >= 2) && !(o.2 && o.3 >= 2) => {
                o.1 = s.1;
                o.2 &= s.2;
                o.3 += s.3;
            }
            _ => joined.push(s),
        }
    }
    joined.into_iter().map(|s| (s.0, s.1)).collect()
}

/// The column over or under which a print stands: the one it covers most, or the
/// nearest within two letters.
fn over(columns: &[(f32, f32)], b: &Rect, reach: f32) -> Option<usize> {
    let shared = |c: &(f32, f32)| right(b).min(c.1) - b.x.max(c.0);
    let (at, most) = columns
        .iter()
        .enumerate()
        .map(|(i, c)| (i, shared(c)))
        .max_by(|a, b| a.1.total_cmp(&b.1))?;
    (most > -reach).then_some(at)
}

fn cell(sheet: &Sheet, at: (u32, u32), span: u32, header: bool, words: &[usize]) -> Cell {
    let boxes = words.iter().map(|&w| sheet.words[w].bbox);
    let bbox = boxes
        .reduce(|a, b| {
            let (x, y) = (a.x.min(b.x), a.y.min(b.y));
            Rect {
                x,
                y,
                w: right(&a).max(right(&b)) - x,
                h: bottom(&a).max(bottom(&b)) - y,
            }
        })
        .unwrap_or_default();
    let print: Vec<&str> = words
        .iter()
        .map(|&w| sheet.words[w].text.as_str())
        .collect();
    Cell {
        row: at.0,
        col: at.1,
        rowspan: 1,
        colspan: span,
        header,
        text: print.join(" "),
        bbox,
        words: words.iter().map(|&w| sheet.words[w].index).collect(),
        spans: vec![],
    }
}

/// The lines above the first row that name its columns, from the top.
fn header(sheet: &Sheet, columns: &[(f32, f32)], first: usize) -> Range<usize> {
    let mut from = first;
    let mut below = top(sheet, first);
    let mut named = false;
    for line in (0..first).rev().take(HEADER + 2) {
        let own = pieces(sheet, line);
        if below - top(sheet, line) > 2.4 * size(sheet, line) {
            break;
        }
        below = top(sheet, line);
        let numbers = own.iter().filter(|p| p.figures).count();
        if numbers * 2 > own.len() {
            break;
        }
        let mut hit: Vec<usize> = sheet.lines[line]
            .clone()
            .filter_map(|s| over(columns, &sheet.segments[s].bbox, 0.))
            .collect();
        hit.dedup();
        if hit.len() >= 2 {
            named = true;
            from = line;
        } else if named {
            // One word over a column goes on with its header; a wide line is a title.
            let wide = own.iter().map(|p| p.right - p.left).fold(0., f32::max);
            let table = columns[columns.len() - 1].1 - columns[0].0;
            if wide > 0.3 * table {
                break;
            }
        }
        if first - from >= HEADER {
            break;
        }
    }
    from..first
}

/// The tables of a page that only the alignment of its lines shows.
pub fn tables(sheet: &Sheet, origin: Origin) -> Vec<Element> {
    if sheet.lines.len() > 600 {
        return vec![];
    }
    let mut groups: Vec<Group> = Vec::new();
    for line in 0..sheet.lines.len() {
        let own = pieces(sheet, line);
        if own.len() < 2 || own.iter().all(|p| !p.figures) {
            continue;
        }
        let size = size(sheet, line);
        let best = groups
            .iter_mut()
            .filter(|g| line - g.lines[g.lines.len() - 1] <= APART)
            .map(|g| (alike(&g.pieces, &own, size), g))
            .filter(|g| g.0 > 0.)
            .max_by(|a, b| a.0.total_cmp(&b.0));
        match best {
            Some((_, g)) => {
                g.lines.push(line);
                if own.len() > g.pieces.len() {
                    g.pieces = own;
                }
            }
            None => groups.push(Group {
                lines: vec![line],
                pieces: own,
            }),
        }
    }
    let mut out = Vec::new();
    for mut g in groups {
        // Below the total of a short list stand taxes, payments and change.
        if g.pieces.len() <= 4
            && let Some(end) = g.lines.iter().position(|&l| totals(sheet, l))
        {
            g.lines.truncate(end);
        }
        let least = if g.pieces.len() < 3 { 3 } else { 2 };
        if g.lines.len() < least {
            continue;
        }
        let columns = columns(sheet, &g.lines);
        if !(2..=40).contains(&columns.len()) {
            continue;
        }
        let first = g.lines[0];
        let head = header(sheet, &columns, first);
        let mut cells = Vec::new();
        let mut names: Vec<Vec<usize>> = vec![vec![]; columns.len()];
        let mut bands: Vec<usize> = Vec::new();
        for line in head.clone() {
            let own = pieces(sheet, line).len();
            let reach = 2. * size(sheet, line);
            // A single print right above the first row is the band of its records.
            if own == 1 && line + 1 == first {
                bands.push(line);
                continue;
            }
            for w in words(sheet, line) {
                if let Some(c) = over(&columns, &sheet.words[w].bbox, reach) {
                    names[c].push(w);
                }
            }
        }
        let titled = names.iter().filter(|n| !n.is_empty()).count() >= 2;
        let mut row = 0;
        if titled {
            for (c, own) in names.iter().enumerate() {
                cells.push(cell(sheet, (0, c as u32), 1, true, own));
            }
            row = 1;
        }
        let wide = columns.len() as u32;
        for (i, &line) in g.lines.iter().enumerate() {
            let before = if i == 0 {
                bands.clone()
            } else {
                // A single print between two rows, from the left edge: a band.
                (g.lines[i - 1] + 1..line)
                    .filter(|&l| {
                        let own = pieces(sheet, l);
                        own.len() == 1
                            && !own[0].figures
                            && (own[0].left - columns[0].0).abs() < size(sheet, l)
                    })
                    .collect()
            };
            // Only the last of them belongs to the row.
            if let Some(&band) = before.last() {
                let own: Vec<usize> = words(sheet, band).collect();
                cells.push(cell(sheet, (row, 0), wide, false, &own));
                row += 1;
            }
            let mut own: Vec<Vec<usize>> = vec![vec![]; columns.len()];
            for w in words(sheet, line) {
                if let Some(c) = over(&columns, &sheet.words[w].bbox, f32::MAX) {
                    own[c].push(w);
                }
            }
            for (c, w) in own.iter().enumerate() {
                cells.push(cell(sheet, (row, c as u32), 1, false, w));
            }
            row += 1;
        }
        let last = *g.lines.last().unwrap_or(&first);
        let upper = top(sheet, if titled { head.start } else { first });
        let lower = sheet.lines[last]
            .clone()
            .map(|s| bottom(&sheet.segments[s].bbox))
            .fold(upper, f32::max);
        let (x, end) = (columns[0].0, columns[columns.len() - 1].1);
        out.push(Element {
            formula: None,
            chart: None,
            image_asset: None,
            id: format!("p{}-aligned{}", sheet.number, out.len() + 1),
            page: sheet.number,
            role: Role::Table,
            level: None,
            text: String::new(),
            bbox: Rect {
                x,
                y: upper,
                w: end - x,
                h: lower - upper,
            },
            order: 0,
            display: false,
            font_size: size(sheet, first),
            bold: false,
            spans: vec![],
            cells,
            rows: row,
            cols: wide,
            continues: false,
            tight: false,
            stacked: false,
            contents: false,
            repeated: false,
            origin,
            evidence: Evidence::Layout,
            confidence: 0.5,
            words: vec![],
        });
    }
    out
}
