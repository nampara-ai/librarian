use super::{
    build::{Builder, Grid, GridCell, Rich, Style, letters},
    format::{Format, general},
};
use super::{
    drawing,
    package::{Package, Reading},
};
use librarian_core::layout::Role;
use std::{cell::Cell, collections::HashMap, ops::Range, rc::Rc};

#[derive(Default)]
pub struct Look {
    pub format: Rc<Format>,
    pub plain: bool,
    pub style: Style,
}

#[derive(Default)]
pub struct Shelf {
    pub looks: Vec<Look>,
    pub strings: Vec<Rich>,
    pub later: bool,
    pub strayed: Cell<usize>,
}

pub const ROWS: u32 = 1 << 20;
pub const COLUMNS: u32 = 1 << 14;

pub enum Value {
    Number(f64),
    Shown(String),
    Text(String),
    Rich(Rich),
    Shared(usize),
    Flag(bool),
}

impl Shelf {
    pub fn report(&self, out: &mut Builder) {
        let strayed = self.strayed.get();
        if strayed > 0 {
            out.page = 1;
            out.finding(format!(
                "{strayed} cell(s) lie outside the limits of a sheet and are left out"
            ));
        }
    }

    pub fn entry(&self, row: u32, col: u32, look: usize, value: Value) -> Option<Entry> {
        if row >= ROWS || col >= COLUMNS {
            self.strayed.set(self.strayed.get() + 1);
            return None;
        }
        let look = self.looks.get(look);
        let style = look.map(|look| look.style.clone()).unwrap_or_default();
        let bold = style.bold;
        let mut content = Rich::default();
        let mut number = false;
        let whole = |shared: &Rich, content: &mut Rich| {
            if shared.spans.is_empty() {
                content.push(&shared.text, &style);
            } else {
                content.append(shared);
            }
        };
        match value {
            Value::Number(value) => {
                number = true;
                let shown = match look.filter(|look| !look.plain) {
                    Some(look) => look.format.number(value, self.later),
                    None => general(value),
                };
                content.push(&shown, &style);
            }
            Value::Shown(text) => {
                number = true;
                content.push(&text, &style);
            }
            Value::Text(text) => content.push(&text, &style),
            Value::Rich(rich) => whole(&rich, &mut content),
            Value::Shared(at) => whole(self.strings.get(at)?, &mut content),
            Value::Flag(set) => content.push(if set { "TRUE" } else { "FALSE" }, &style),
        }
        if let Some(text) = look
            .filter(|_| !number)
            .and_then(|look| look.format.text(&content.text))
        {
            content = Rich::default();
            content.push(&text, &style);
        }
        if content.is_blank() {
            return None;
        }
        Some(Entry {
            row,
            col,
            content: content.trimmed(),
            number,
            bold,
        })
    }
}

#[derive(Debug, Default)]
pub struct Entry {
    pub row: u32,
    pub col: u32,
    pub content: Rich,
    pub number: bool,
    pub bold: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Reach {
    pub top: u32,
    pub left: u32,
    pub bottom: u32,
    pub right: u32,
}

#[derive(Default)]
pub struct Sheet {
    pub name: String,
    pub entries: Vec<Entry>,
    pub merges: Vec<Reach>,
    pub tables: Vec<(Reach, u32)>,
    pub extra: Vec<(Role, Rich)>,
    pub media: Vec<Option<String>>,
    pub charts: Vec<Grid>,
}

type Row = Range<usize>;

const AREA: u64 = 4_000_000;

pub fn runs(text: &str, starts: &[(usize, usize)], fonts: &[Style]) -> Rich {
    let units: Vec<u16> = text.encode_utf16().collect();
    let mut out = Rich::default();
    let mut from = 0;
    let mut style = Style::default();
    for (start, font) in starts {
        let start = (*start).clamp(from, units.len());
        out.push(&String::from_utf16_lossy(&units[from..start]), &style);
        style = fonts.get(*font).cloned().unwrap_or_default();
        from = start;
    }
    out.push(&String::from_utf16_lossy(&units[from..]), &style);
    out
}

struct Block {
    rows: Vec<Row>,
    left: u32,
    right: u32,
    headers: Option<u32>,
}

impl Sheet {
    pub fn letters(&self) -> u64 {
        self.entries
            .iter()
            .map(|entry| letters(&entry.content.text))
            .sum()
    }

    pub fn spoken(&self) -> u64 {
        self.extra
            .iter()
            .filter(|(role, _)| *role == Role::Paragraph)
            .map(|(_, rich)| letters(&rich.text))
            .sum()
    }

    fn cells(&self, row: &Row) -> &[Entry] {
        &self.entries[row.clone()]
    }

    fn heads(&self, rows: &[Row]) -> bool {
        let Some(first) = rows.first().map(|row| self.cells(row)) else {
            return false;
        };
        let Some(second) = rows.get(1).map(|row| self.cells(row)) else {
            return false;
        };
        let worded = first.len() > 1 && first.iter().all(|entry| !entry.number);
        let bold = |cells: &[Entry]| cells.iter().all(|entry| entry.bold);
        worded && (second.iter().any(|entry| entry.number) || bold(first) && !bold(second))
    }

    fn blocks(&self) -> Vec<Block> {
        let mut rows: Vec<Row> = Vec::new();
        for (at, entry) in self.entries.iter().enumerate() {
            match rows.last_mut() {
                Some(last) if self.entries[last.start].row == entry.row => last.end = at + 1,
                _ => rows.push(at..at + 1),
            }
        }
        let number = |row: &Row| self.entries[row.start].row;
        let mut bands: Vec<Vec<Row>> = Vec::new();
        for row in rows {
            match bands.last_mut() {
                Some(band)
                    if band
                        .last()
                        .is_some_and(|last| number(last) + 1 == number(&row)) =>
                {
                    band.push(row);
                }
                _ => bands.push(vec![row]),
            }
        }
        let mut blocks: Vec<Block> = Vec::new();
        for band in bands {
            let left = band
                .iter()
                .map(|row| self.entries[row.start].col)
                .min()
                .unwrap_or(0);
            let right = band
                .iter()
                .map(|row| self.entries[row.end - 1].col)
                .max()
                .unwrap_or(0);
            let single = |row: &Row| row.len() == 1 && !self.entries[row.start].number;
            let lead = band.iter().take_while(|row| single(row)).count();
            let titles = if lead == band.len()
                || band[..lead]
                    .iter()
                    .all(|row| self.entries[row.start].col <= left + 1)
            {
                lead
            } else {
                0
            };
            let mut rest = band;
            for row in rest.drain(..titles) {
                blocks.push(Block {
                    left: self.entries[row.start].col,
                    right: self.entries[row.start].col,
                    rows: vec![row],
                    headers: None,
                });
            }
            let mut notes = Vec::new();
            while rest.len() > 2
                && rest.last().is_some_and(|row| {
                    single(row)
                        && self.entries[row.start].col <= left + 1
                        && self.entries[row.start].content.text.chars().count() > 60
                })
            {
                notes.extend(rest.pop());
            }
            if !rest.is_empty() {
                let follows = blocks.last_mut().filter(|last| {
                    titles == 0
                        && last.headers.is_none()
                        && last.right > last.left
                        && last.left <= left
                        && last.right >= right
                        && !self.heads(&rest)
                });
                match follows {
                    Some(last) => last.rows.append(&mut rest),
                    None => blocks.push(Block {
                        rows: rest,
                        left,
                        right,
                        headers: None,
                    }),
                }
            }
            for row in notes.into_iter().rev() {
                blocks.push(Block {
                    left: self.entries[row.start].col,
                    right: self.entries[row.start].col,
                    rows: vec![row],
                    headers: None,
                });
            }
        }
        blocks
    }

    fn cut(&mut self) -> Vec<Self> {
        let mut parts = Vec::new();
        for (reach, headers) in std::mem::take(&mut self.tables) {
            let inside = |entry: &Entry| {
                (reach.top..=reach.bottom).contains(&entry.row)
                    && (reach.left..=reach.right).contains(&entry.col)
            };
            let crossed = self
                .entries
                .iter()
                .any(|entry| (reach.top..=reach.bottom).contains(&entry.row) && !inside(entry));
            if !crossed {
                continue;
            }
            let (own, rest): (Vec<Entry>, Vec<Entry>) = std::mem::take(&mut self.entries)
                .into_iter()
                .partition(inside);
            self.entries = rest;
            if !own.is_empty() {
                parts.push(Self {
                    entries: own,
                    tables: vec![(reach, headers)],
                    ..Self::default()
                });
            }
        }
        parts
    }

    fn table(&mut self, block: Block, out: &mut Builder) {
        let rows = block.rows.len();
        let places: Vec<u32> = block
            .rows
            .iter()
            .map(|row| self.entries[row.start].row)
            .collect();
        let merged = |reach: &&Reach| {
            reach.right >= block.left
                && reach.left <= block.right
                && places.first().is_some_and(|first| reach.bottom >= *first)
                && places.last().is_some_and(|last| reach.top <= *last)
        };
        let merges: Vec<Reach> = self.merges.iter().filter(merged).copied().collect();
        let headers = block.headers.unwrap_or_else(|| {
            let grouped = rows > 2
                && merges
                    .iter()
                    .any(|reach| reach.top == places[0] && reach.right > reach.left)
                && self.heads(&block.rows[1..]);
            if grouped {
                2
            } else {
                u32::from(self.heads(&block.rows))
            }
        });
        let mut grid = Grid {
            rows: rows as u32,
            cols: block.right - block.left + 1,
            cells: Vec::with_capacity(block.rows.iter().map(ExactSizeIterator::len).sum()),
        };
        let area = u64::from(grid.rows) * u64::from(grid.cols);
        let mut covered = std::collections::HashSet::new();
        let spanned = area < AREA
            && merges.iter().any(|reach| {
                let first = places.partition_point(|place| *place < reach.top);
                let after = places.partition_point(|place| *place <= reach.bottom);
                after - first > 1
                    || reach.right > reach.left
                        && places
                            .iter()
                            .take(headers as usize)
                            .any(|place| *place == reach.top)
            });
        let starts: HashMap<(u32, u32), Reach> = merges
            .iter()
            .rev()
            .map(|reach| ((reach.top, reach.left), *reach))
            .collect();
        for (at, row) in block.rows.iter().enumerate() {
            for index in row.clone() {
                let content = std::mem::take(&mut self.entries[index].content);
                let entry = &self.entries[index];
                let mut cell = GridCell {
                    row: at as u32,
                    col: entry.col - block.left,
                    rowspan: 1,
                    colspan: 1,
                    header: (at as u32) < headers,
                    content,
                };
                let reach = starts.get(&(entry.row, entry.col)).filter(|_| spanned);
                if let Some(reach) = reach {
                    let down = places[at..]
                        .iter()
                        .take_while(|place| **place <= reach.bottom)
                        .count() as u32;
                    let across = reach.right.min(block.right) - reach.left + 1;
                    let held = |row: &Row| {
                        self.entries[row.clone()].iter().any(|other| {
                            (reach.left..=reach.right).contains(&other.col)
                                && (other.row, other.col) != (reach.top, reach.left)
                        })
                    };
                    let free = !block.rows[at..at + down as usize].iter().any(held);
                    if free {
                        cell.rowspan = down;
                        cell.colspan = across;
                        for row in 0..down {
                            for col in 0..across {
                                covered.insert((cell.row + row, cell.col + col));
                            }
                        }
                    }
                }
                grid.cells.push(cell);
            }
        }
        if !covered.is_empty() {
            let filled: std::collections::HashSet<(u32, u32)> =
                grid.cells.iter().map(|cell| (cell.row, cell.col)).collect();
            for row in 0..grid.rows {
                for col in 0..grid.cols {
                    if !filled.contains(&(row, col)) && !covered.contains(&(row, col)) {
                        grid.cells.push(GridCell {
                            row,
                            col,
                            rowspan: 1,
                            colspan: 1,
                            header: row < headers,
                            content: Rich::default(),
                        });
                    }
                }
            }
            grid.cells.sort_by_key(|cell| (cell.row, cell.col));
        }
        let grid = grid.compact();
        if u64::from(grid.rows) * u64::from(grid.cols) > AREA.max(grid.cells.len() as u64 * 50) {
            out.add(Role::Paragraph, grid.lines());
        } else {
            out.table(grid);
        }
    }

    fn lay(mut self, out: &mut Builder) {
        let declared = self.tables.first().copied();
        let mut blocks = self.blocks();
        if let Some((reach, headers)) = declared {
            let rows: Vec<Row> = blocks.drain(..).flat_map(|block| block.rows).collect();
            blocks.push(Block {
                rows,
                left: reach.left,
                right: reach.right,
                headers: Some(headers),
            });
        }
        let mut blocks = blocks.into_iter().peekable();
        while let Some(block) = blocks.next() {
            if block.right > block.left || block.headers.is_some() {
                self.table(block, out);
                continue;
            }
            let before = blocks.peek().is_some_and(|next| next.right > next.left);
            let many = block.rows.len() > 3;
            for row in block.rows {
                let entry = &mut self.entries[row.start];
                let content = std::mem::take(&mut entry.content);
                let short = content.text.split_whitespace().count() <= 12;
                if many {
                    out.item(0, "•", content);
                } else if entry.bold && before && short && !entry.number {
                    out.heading(3, content);
                } else {
                    out.add(Role::Paragraph, content);
                }
            }
        }
    }

    pub fn drawn(&mut self, package: &mut Package, part: &str) {
        let Some(xml) = package.found(part) else {
            return;
        };
        let Some(tree) = package.tree(&xml, part) else {
            return;
        };
        let relations = package.related(part);
        for node in tree.root_element().descendants() {
            if node.is("sp") {
                for paragraph in node
                    .part("txBody")
                    .into_iter()
                    .flat_map(|n| n.children())
                    .filter(|n| n.is("p"))
                {
                    let text = drawing::shown(paragraph);
                    if !text.is_empty() {
                        self.extra.push((Role::Paragraph, Rich::plain(text)));
                    }
                }
            } else if node.is("pic") {
                let described = node
                    .descendants()
                    .find(|n| n.is("cNvPr"))
                    .and_then(|n| n.value("descr"))
                    .unwrap_or_default();
                self.extra.push((Role::Picture, Rich::plain(described)));
                let blip = node.descendants().find(|n| n.is("blip"));
                self.media.push(drawing::target(
                    &relations,
                    blip.and_then(|n| n.value("embed")),
                ));
            } else if node.is("chart")
                && let Some(target) = drawing::target(&relations, node.value("id"))
                && let Some(chart) = drawing::chart(package, &target)
            {
                self.extra.push((Role::Caption, Rich::made(chart.title)));
                if let Some(grid) = chart.grid.filter(|_| self.entries.is_empty()) {
                    self.charts.push(grid);
                }
            }
        }
    }

    pub fn write(mut self, named: bool, out: &mut Builder) {
        self.entries.sort_by_key(|entry| (entry.row, entry.col));
        if named {
            out.heading(2, Rich::made(self.name.as_str()));
        }
        let extra = std::mem::take(&mut self.extra);
        let mut media = std::mem::take(&mut self.media).into_iter();
        let charts = std::mem::take(&mut self.charts);
        let mut parts = self.cut();
        for part in &mut parts {
            part.merges.clone_from(&self.merges);
        }
        let start = |sheet: &Self| {
            sheet
                .entries
                .first()
                .map_or((u32::MAX, 0), |entry| (entry.row, entry.col))
        };
        parts.sort_by_key(start);
        let mut rest = self;
        for part in parts {
            let (top, _) = start(&part);
            let at = rest.entries.partition_point(|entry| entry.row < top);
            let tail = rest.entries.split_off(at);
            let head = Self {
                entries: std::mem::replace(&mut rest.entries, tail),
                merges: rest.merges.clone(),
                ..Self::default()
            };
            head.lay(out);
            part.lay(out);
        }
        rest.lay(out);
        for (role, content) in extra {
            if role == Role::Picture {
                out.picture(&content.text, media.next().flatten());
            } else {
                out.add(role, content);
            }
        }
        for chart in charts {
            out.table(chart);
        }
    }
}

pub fn unnamed(name: &str) -> bool {
    let lower = name.trim().to_lowercase();
    lower
        .strip_prefix("sheet")
        .is_some_and(|rest| rest.trim().chars().all(|c| c.is_ascii_digit()))
}

impl Sheet {
    pub fn link(&mut self, links: &[(Reach, String)]) {
        if links.is_empty() {
            return;
        }
        for entry in &mut self.entries {
            let link = links.iter().find(|(reach, _)| {
                (reach.top..=reach.bottom).contains(&entry.row)
                    && (reach.left..=reach.right).contains(&entry.col)
            });
            if let Some((_, target)) = link {
                let text = std::mem::take(&mut entry.content).text;
                let style = Style {
                    link: Some(target.clone()),
                    ..Style::default()
                };
                entry.content.push(&text, &style);
            }
        }
    }
}
