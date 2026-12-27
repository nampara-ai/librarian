use scraper::{Html, Node, Selector};
use std::{collections::HashSet, sync::LazyLock};

const WIDEST_SPAN: u32 = 200;
pub(super) const MOST_SLOTS: usize = 40_000;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Field {
    pub row: u32,
    pub col: u32,
    pub rowspan: u32,
    pub colspan: u32,
    pub header: bool,
    pub text: String,
}

pub(super) struct Block<'a> {
    pub label: &'a str,
    pub corners: [f32; 4],
    pub body: &'a str,
}

fn heading(line: &str) -> Option<(&str, [f32; 4], usize)> {
    let (label, rest) = line.strip_prefix("![")?.split_once("](")?;
    let (corners, _) = rest.split_once(')')?;
    let mut numbers = corners.split(',').map(|n| n.trim().parse::<u16>());
    let mut next = || numbers.next()?.ok().map(f32::from);
    let corners = [next()?, next()?, next()?, next()?];
    let length = line.len() - rest.len() + rest.find(')')? + 1;
    Some((label.trim_end_matches('+'), corners, length))
}

pub(super) fn blocks(reading: &str) -> Vec<Block<'_>> {
    let mut starts = Vec::new();
    let mut at = 0;
    for line in reading.split_inclusive('\n') {
        if let Some((label, corners, length)) = heading(line) {
            starts.push((at, label, corners, at + length));
        }
        at += line.len();
    }
    let ends = starts.iter().skip(1).map(|s| s.0).chain([reading.len()]);
    starts
        .iter()
        .zip(ends)
        .map(|(&(_, label, corners, from), end)| Block {
            label,
            corners,
            body: reading[from..end].trim(),
        })
        .collect()
}

pub(super) fn fields(markup: &str, bars: bool) -> Vec<Field> {
    static ROWS: LazyLock<Selector> =
        LazyLock::new(|| Selector::parse("tr").expect("the selector is valid"));
    let page = Html::parse_fragment(markup);
    let mut fields: Vec<Field> = Vec::new();
    let mut held: HashSet<(u32, u32)> = HashSet::new();
    let mut group = None;
    let mut opened = 0;
    for (row, line) in page.select(&ROWS).enumerate() {
        let row = row as u32;
        let parent = line.parent().map(|p| p.id());
        if group != parent {
            close(&mut fields[opened..], row);
            opened = fields.len();
            held.clear();
            group = parent;
        }
        let mut col = 0;
        for cell in line.child_elements() {
            let header = cell.value().name() == "th";
            if !header && cell.value().name() != "td" {
                continue;
            }
            while held.contains(&(row, col)) {
                col += 1;
            }
            let span = |name| {
                cell.attr(name)
                    .and_then(|n| n.trim().parse::<u32>().ok())
                    .unwrap_or(1)
                    .clamp(1, WIDEST_SPAN)
            };
            let (rowspan, colspan) = (span("rowspan"), span("colspan"));
            for down in 0..rowspan {
                held.extend((0..colspan).map(|across| (row + down, col + across)));
            }
            if held.len() > MOST_SLOTS {
                return Vec::new();
            }
            let mut text = String::new();
            for node in cell.descendants() {
                match node.value() {
                    Node::Text(part) => text.push_str(part),
                    Node::Element(e) if e.name() == "br" => text.push(' '),
                    _ => {}
                }
            }
            fields.push(Field {
                row,
                col,
                rowspan,
                colspan,
                header,
                text,
            });
            col += colspan;
        }
        if fields.len() > MOST_SLOTS {
            return Vec::new();
        }
    }
    let rows = page.select(&ROWS).count() as u32;
    close(&mut fields[opened..], rows);
    if bars && fields.iter().any(|f| f.text.contains('|')) {
        unbarred(fields)
    } else {
        fields
    }
}

fn close(fields: &mut [Field], end: u32) {
    for field in fields {
        field.rowspan = field.rowspan.min(end.saturating_sub(field.row).max(1));
    }
}

fn unbarred(fields: Vec<Field>) -> Vec<Field> {
    let barred: HashSet<u32> = fields
        .iter()
        .filter(|f| f.text.contains('|'))
        .map(|f| f.row)
        .collect();
    let width = fields
        .iter()
        .filter(|f| !barred.contains(&f.row))
        .map(|f| f.col + f.colspan)
        .max()
        .map_or(usize::MAX, |n| n as usize);
    let mut out: Vec<Field> = Vec::new();
    let mut at = 0;
    for line in fields.chunk_by(|a, b| a.row == b.row) {
        if !barred.contains(&line[0].row) {
            out.extend(line.iter().cloned().map(|field| Field { row: at, ..field }));
            at += 1;
            continue;
        }
        let mut lines: Vec<Vec<(&str, bool)>> = vec![Vec::new()];
        for field in line {
            for (n, part) in field.text.split('\n').enumerate() {
                let mut part = part.trim();
                if n > 0 {
                    if part.is_empty() {
                        continue;
                    }
                    lines.push(Vec::new());
                    part = part.strip_prefix('|').unwrap_or(part);
                }
                let whole = part.strip_suffix('|').unwrap_or(part);
                if let Some(last) = lines.last_mut() {
                    last.extend(whole.split('|').map(|t| (t.trim(), field.header)));
                }
            }
        }
        for mut cells in lines {
            while cells.len() > width && cells.last().is_some_and(|c| c.0.is_empty()) {
                cells.pop();
            }
            if cells.iter().all(|c| c.0.is_empty()) {
                continue;
            }
            for (col, (text, header)) in cells.into_iter().enumerate() {
                out.push(Field {
                    row: at,
                    col: col as u32,
                    rowspan: 1,
                    colspan: 1,
                    header,
                    text: text.to_owned(),
                });
            }
            at += 1;
        }
    }
    for field in &mut out {
        field.rowspan = field.rowspan.min(at - field.row);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_span_ends_with_its_group_and_bars_part_cells() {
        let reading = "![title](1,2,3,4) # Sales\n\n![table+](10,20,990,980) <table><thead><tr>\
            <th rowspan=\"2\">in millions</th><th>2024</th><th>2023</th></tr></thead><tbody>\
            <tr><td>Net sales</td><td>&dollar; 5 | &dollar; 6</td><td></td></tr>\
            <tr><td>Cost</td><td>1</td><td>2 |\n| Tax | 3 | 4 |</td></tr></tbody></table>";
        let blocks = blocks(reading);
        assert_eq!((blocks[0].label, blocks[0].body), ("title", "# Sales"));
        assert_eq!(blocks[1].label, "table");
        assert_eq!(blocks[1].corners, [10.0, 20.0, 990.0, 980.0]);
        let rows: Vec<Vec<String>> = fields(blocks[1].body, true)
            .chunk_by(|a, b| a.row == b.row)
            .map(|row| {
                assert!(row.iter().enumerate().all(|(n, f)| f.col == n as u32));
                assert!(row.iter().all(|f| f.rowspan == 1));
                row.iter().map(|f| f.text.clone()).collect()
            })
            .collect();
        assert_eq!(
            rows,
            [
                ["in millions", "2024", "2023"],
                ["Net sales", "$ 5", "$ 6"],
                ["Cost", "1", "2"],
                ["Tax", "3", "4"],
            ]
        );
    }
}
