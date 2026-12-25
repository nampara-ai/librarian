use super::{
    build::{Builder, Grid, GridCell, Rich, letters},
    charset, mail,
};
use anyhow::{Result, ensure};
use librarian_core::layout::Document;

const CELLS: usize = 20_000_000;

fn divided(text: &str, mark: u8) -> Vec<Vec<String>> {
    let bytes = text.as_bytes();
    let mut rows = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut at = 0;
    let mut from = 0;
    let mut quoted = false;
    while at < bytes.len() {
        let byte = bytes[at];
        if quoted {
            if byte == b'"' {
                field.push_str(&text[from..at]);
                if bytes.get(at + 1) == Some(&b'"') {
                    field.push('"');
                    at += 1;
                } else {
                    quoted = false;
                }
                from = at + 1;
            }
            at += 1;
            continue;
        }
        if byte == b'"' && field.is_empty() && text[from..at].trim().is_empty() {
            quoted = true;
            from = at + 1;
        } else if byte == mark {
            field.push_str(&text[from..at]);
            row.push(std::mem::take(&mut field));
            from = at + 1;
        } else if byte == b'\n' || byte == b'\r' {
            field.push_str(&text[from..at]);
            row.push(std::mem::take(&mut field));
            rows.push(std::mem::take(&mut row));
            if byte == b'\r' && bytes.get(at + 1) == Some(&b'\n') {
                at += 1;
            }
            from = at + 1;
        }
        at += 1;
    }
    field.push_str(&text[from..]);
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows.retain(|row| row.iter().any(|field| !field.trim().is_empty()));
    rows
}

fn mark(text: &str, usual: u8) -> u8 {
    let cut = text
        .char_indices()
        .nth(65_536)
        .map_or(text.len(), |(at, _)| at);
    let head = &text[..cut];
    let score = |mark: u8| {
        let mut rows = divided(head, mark);
        if cut < text.len() {
            rows.pop();
        }
        let widths: Vec<usize> = rows.iter().map(Vec::len).collect();
        let first = widths.first().copied().unwrap_or(0);
        if first < 2 {
            return (0, 0);
        }
        let even = widths.iter().filter(|width| **width == first).count();
        (even * 100 / widths.len(), first)
    };
    [usual, b',', b';', b'\t', b'|']
        .into_iter()
        .rev()
        .max_by_key(|mark| score(*mark))
        .filter(|mark| score(*mark).0 >= 50)
        .unwrap_or(usual)
}

pub fn read(data: &[u8], usual: u8, format: &str) -> Result<Document> {
    let text = charset::text(data, None);
    let text = text.trim_start_matches('\u{feff}');
    let mut mark = mark(text, usual);
    let mut body = text;
    if let Some(rest) = text.strip_prefix("sep=")
        && let Some(sign) = rest.bytes().next().filter(u8::is_ascii)
    {
        mark = sign;
        body = rest.split_once('\n').map_or("", |(_, body)| body);
    }
    let rows = divided(body, mark);
    let count: usize = rows.iter().map(Vec::len).sum();
    ensure!(count <= CELLS, "The file holds more than {CELLS} cells");
    let mut source = 0;
    let mut grid = Grid {
        rows: rows.len() as u32,
        cols: rows.iter().map(Vec::len).max().unwrap_or(0) as u32,
        cells: Vec::with_capacity(count),
    };
    for (at, row) in rows.into_iter().enumerate() {
        for (col, field) in row.into_iter().enumerate() {
            let field = field.trim();
            if field.is_empty() {
                continue;
            }
            source += letters(field);
            grid.cells.push(GridCell {
                row: at as u32,
                col: col as u32,
                rowspan: 1,
                colspan: 1,
                header: at == 0,
                content: Rich::plain(field),
            });
        }
    }
    let mut out = Builder::new();
    if !grid.cells.is_empty() {
        out.table(grid);
    }
    out.source = Some(source);
    Ok(out.finish(format))
}

pub fn text(data: &[u8]) -> Document {
    let text = charset::text(data, None);
    let mut out = Builder::new();
    out.source = Some(letters(&text));
    mail::plain(&text, &mut out);
    out.finish("txt")
}
