use super::{
    charset,
    compound::{Compound, half, wide, word},
    docx,
    draft::{self, Draft, Merge, Revision, Row, Story, escaped},
    escher::{self, Figure},
    styles::{self, Ground, Look, Shade, Shape},
};
use anyhow::{Context, Result, bail, ensure};
use librarian_core::layout::{Document, Placed};
use std::{collections::HashMap, fmt::Write};

const STYLES: usize = 1;
const NOTE_MARKS: usize = 2;
const NOTE_TEXTS: usize = 3;
const COMMENT_MARKS: usize = 4;
const COMMENT_TEXTS: usize = 5;
const SECTIONS: usize = 6;
const MARGINS: usize = 11;
const RUNS: usize = 12;
const PARAGRAPHS: usize = 13;
const FONTS: usize = 15;
const PIECES: usize = 33;
const COMMENT_AUTHORS: usize = 36;
const COMMENT_RANGES: usize = 37;
const ANCHORS: usize = 40;
const HEAD_ANCHORS: usize = 41;
const COMMENT_STARTS: usize = 42;
const COMMENT_ENDS: usize = 43;
const END_MARKS: usize = 46;
const END_TEXTS: usize = 47;
const DRAWINGS: usize = 50;
const EDITORS: usize = 51;
const BOXES: usize = 56;
const HEAD_BOXES: usize = 58;
const LISTS: usize = 73;
const LIST_USES: usize = 74;
const COMMENT_DATES: usize = 112;
const INCH: i32 = 1440;

#[derive(Clone, Default)]
struct Run {
    look: Look,
    style: Option<u16>,
    special: bool,
    removed: bool,
    added: bool,
    editors: [Option<u16>; 2],
    edited: [Option<u32>; 2],
    data: bool,
    embedded: bool,
    place: Option<u32>,
    symbol: Option<(u16, u16)>,
}

#[derive(Clone, Default)]
struct Paragraph {
    style: u16,
    shape: Shape,
    inside: bool,
    depth: Option<u32>,
    row_end: bool,
    inner_cell: bool,
    inner_end: bool,
    row: Row,
    dropped: bool,
}

#[derive(Clone)]
struct Styled {
    name: String,
    kind: u16,
    based: u16,
    look: Look,
    shape: Shape,
}

#[derive(Default)]
struct Spans(Vec<(u32, u32, usize, usize)>);

impl Spans {
    fn at(&self, place: u32) -> Option<(u32, u32, usize, usize)> {
        let at = self
            .0
            .partition_point(|span| span.0 <= place)
            .checked_sub(1)?;
        Some(self.0[at]).filter(|span| span.1 > place)
    }
}

#[derive(Default)]
struct File {
    main: Vec<u8>,
    table: Vec<u8>,
    data: Vec<u8>,
    letters: Vec<u16>,
    places: Vec<u32>,
    pieces: Vec<(u32, Vec<u8>)>,
    styles: Vec<Option<Styled>>,
    fonts: Vec<String>,
    runs: Spans,
    paragraphs: Spans,
    notes: HashMap<u32, (bool, usize)>,
    sections: HashMap<u32, bool>,
    boxes: HashMap<u32, (u32, u32)>,
    anchors: HashMap<u32, u32>,
    figures: HashMap<u32, Figure>,
    skipped: u64,
    editors: Vec<String>,
    remarks: HashMap<u32, usize>,
    edges: HashMap<u32, String>,
}

fn signed(data: &[u8], at: usize) -> Option<i32> {
    half(data, at).map(|v| i32::from(v as i16))
}

fn changes(data: &[u8], mut each: impl FnMut(u16, &[u8])) {
    let mut at = 0;
    while let Some(code) = half(data, at) {
        at += 2;
        let size = match code >> 13 {
            0 | 1 => 1,
            2 | 4 | 5 => 2,
            3 => 4,
            7 => 3,
            _ if code == 0xd608 => {
                let size = half(data, at).map_or(0, usize::from);
                at += 2;
                size.saturating_sub(1)
            }
            _ => {
                let size = data.get(at).copied().map_or(0, usize::from);
                at += 1;
                if code == 0xc615 && size == 255 {
                    let count = |at: usize| data.get(at).copied().map_or(0, usize::from);
                    let removed = count(at) * 4;
                    2 + removed + count(at + 1 + removed) * 3
                } else {
                    size
                }
            }
        };
        let Some(operand) = data.get(at..at + size) else {
            return;
        };
        each(code, operand);
        at += size;
    }
}

fn toggled(operand: &[u8], under: Option<bool>) -> Option<bool> {
    match operand.first() {
        Some(0x80) => under,
        Some(0x81) => Some(under != Some(true)),
        Some(value) => Some(*value != 0),
        None => None,
    }
}

impl Run {
    fn change(&mut self, data: &[u8], base: &Look, fonts: &[String]) {
        changes(data, |code, operand| {
            let first = operand.first().copied().unwrap_or(0);
            let on = first != 0;
            let look = &mut self.look;
            match code {
                0x0800 => self.removed = on,
                0x0801 => self.added = on,
                0x4804 => self.editors[0] = half(operand, 0),
                0x4863 => self.editors[1] = half(operand, 0),
                0x6805 => self.edited[0] = word(operand, 0),
                0x6864 => self.edited[1] = word(operand, 0),
                0x0855 => self.special = on,
                0x0806 => self.data = on,
                0x080a | 0x0856 => self.embedded = on,
                0x0835 => look.bold = toggled(operand, base.bold),
                0x0836 => look.italic = toggled(operand, base.italic),
                0x0837 | 0x2a53 => look.strike = toggled(operand, base.strike),
                0x083b => look.caps = toggled(operand, base.caps),
                0x083c => look.hidden = toggled(operand, base.hidden),
                0x2a3e => look.underline = Some(on && first != 5),
                0x2a0c => {
                    look.highlight = Some(on);
                    look.ground = Some(match first {
                        1 => Ground::Highlighted,
                        _ => Ground::Light,
                    });
                }
                0xca71 if operand.len() == 10 => {
                    let back = &operand[4..8];
                    let dark = back[..3].iter().all(|p| i32::from(*p) <= styles::DARK);
                    if look.ground != Some(Ground::Highlighted) {
                        look.ground = Some(if dark && back[3] != 0xff {
                            Ground::Shaded
                        } else {
                            Ground::Light
                        });
                    }
                }
                0x2a42 => {
                    look.ink = Some(match first {
                        0 => Shade::Automatic,
                        1 => Shade::Dark,
                        _ => Shade::Light,
                    });
                }
                0x6870 => {
                    look.ink = Some(match operand {
                        [_, _, _, 0xff] => Shade::Automatic,
                        [parts @ .., _] if parts.iter().all(|p| i32::from(*p) <= styles::DARK) => {
                            Shade::Dark
                        }
                        _ => Shade::Light,
                    });
                }
                0x2a48 => {
                    look.raised = Some(match first {
                        1 => 1,
                        2 => -1,
                        _ => 0,
                    });
                }
                0x4a43 => look.size = half(operand, 0).map(u32::from),
                0x4a30 => self.style = half(operand, 0),
                0x4a4f => {
                    look.font = half(operand, 0)
                        .and_then(|at| fonts.get(usize::from(at)))
                        .cloned();
                }
                0x2a33 => *look = Look::default(),
                0x6a03 => self.place = word(operand, 0),
                0x6a09 => self.symbol = half(operand, 0).zip(half(operand, 2)),
                _ => {}
            }
        });
    }
}

impl Paragraph {
    fn change(&mut self, change: &[u8], data: &[u8]) {
        let mut further = Vec::new();
        changes(change, |code, operand| {
            let first = operand.first().copied().unwrap_or(0);
            let on = first != 0;
            match code {
                0x4600 => self.style = half(operand, 0).unwrap_or(0),
                0x2416 => self.inside = on,
                0x2417 => self.row_end = on,
                0x6649 => self.depth = word(operand, 0),
                0x244b => self.inner_cell = on,
                0x244c => self.inner_end = on,
                0x260a => self.shape.depth = Some(first.min(8)),
                0x460b => {
                    let list = half(operand, 0).filter(|list| *list < 0x7ff).unwrap_or(0);
                    self.shape.list = Some(list.to_string());
                }
                0x2640 => self.shape.outline = Some(first),
                0x2407 => self.shape.break_before = Some(on),
                0x2403 | 0x2461 => {
                    self.shape.placed = Some(match first {
                        1 => Placed::Center,
                        2 => Placed::End,
                        _ => Placed::Start,
                    });
                }
                0x442c => self.dropped = first & 7 != 0,
                0x3404 => self.row.header = on,
                0x5400 | 0x548a => self.row.side = first,
                0x6645 | 0x6646 => further.extend(word(operand, 0)),
                _ => self.arrange(code, operand),
            }
        });
        for at in further {
            let at = at as usize;
            let size = half(data, at).map_or(0, usize::from);
            if let Some(more) = data.get(at + 2..at + 2 + size) {
                self.change(more, &[]);
            }
        }
    }

    fn arrange(&mut self, code: u16, operand: &[u8]) {
        let merge = |kind: u16| match kind {
            0 => Merge::None,
            1 => Merge::Continue,
            _ => Merge::Start,
        };
        match code {
            0xd608 => {
                let count = operand.first().copied().map_or(0, usize::from);
                let flags = |at: usize| half(operand, 3 + count * 2 + at * 20).unwrap_or(0);
                self.row.edges = (0..=count)
                    .filter_map(|at| signed(operand, 1 + at * 2))
                    .collect();
                self.row.across = (0..count)
                    .map(|at| match flags(at) & 3 {
                        0 => Merge::None,
                        1 => Merge::Start,
                        _ => Merge::Continue,
                    })
                    .collect();
                self.row.down = (0..count).map(|at| merge(flags(at) >> 5 & 3)).collect();
            }
            0xd62b => {
                if let [at, kind, ..] = operand
                    && let Some(slot) = self.row.down.get_mut(usize::from(*at))
                {
                    *slot = merge(u16::from(*kind));
                }
            }
            0x5624 => {
                if let [from, to] = operand {
                    for at in *from..*to {
                        if let Some(slot) = self.row.across.get_mut(usize::from(at)) {
                            *slot = if at == *from {
                                Merge::Start
                            } else {
                                Merge::Continue
                            };
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

fn area(main: &[u8], table: &[u8], index: usize) -> Vec<u8> {
    if index >= half(main, 152).map_or(0, usize::from) {
        return Vec::new();
    }
    let at = 154 + index * 8;
    let from = word(main, at).unwrap_or(0) as usize;
    let size = word(main, at + 4).unwrap_or(0) as usize;
    let to = from.saturating_add(size).min(table.len());
    table.get(from..to).unwrap_or_default().to_vec()
}

fn listed(data: &[u8], size: usize) -> Vec<(u32, &[u8])> {
    let count = data.len().saturating_sub(4) / (4 + size);
    (0..count)
        .filter_map(|at| {
            let from = (count + 1) * 4 + at * size;
            Some((word(data, at * 4)?, data.get(from..from + size)?))
        })
        .collect()
}

fn table(data: &[u8], extra: usize) -> Vec<(String, Vec<u8>)> {
    let mut at = 6;
    let mut out = Vec::new();
    while let Some((name, next)) = counted(data, at).filter(|_| out.len() < 65_536) {
        let Some(rest) = data.get(next..next + extra) else {
            break;
        };
        out.push((name, rest.to_vec()));
        at = next + extra;
    }
    out
}

fn counted(data: &[u8], at: usize) -> Option<(String, usize)> {
    let next = at + 2 + usize::from(half(data, at)?) * 2;
    let units: Vec<u16> = data
        .get(at + 2..next)?
        .chunks_exact(2)
        .filter_map(|unit| half(unit, 0))
        .collect();
    Some((String::from_utf16_lossy(&units), next))
}

fn places(data: &[u8]) -> Vec<u32> {
    data.chunks_exact(4).filter_map(|b| word(b, 0)).collect()
}

fn brief(value: u16) -> Vec<u8> {
    if value & 1 != 0 {
        return Vec::new();
    }
    let code: u16 = match value >> 1 & 0x7f {
        0x0c => 0x260a,
        0x09 => 0x2407,
        0x05 => 0x2403,
        0x41 => 0x0800,
        0x42 => 0x0801,
        0x4d => 0x2a0c,
        0x53 => 0x2a33,
        0x55 => 0x0835,
        0x56 => 0x0836,
        0x57 => 0x0837,
        0x5b => 0x083b,
        0x5c => 0x083c,
        0x5e => 0x2a3e,
        0x68 => 0x2a48,
        _ => return Vec::new(),
    };
    let [low, high] = code.to_le_bytes();
    vec![low, high, (value >> 8) as u8]
}

impl File {
    fn area(&self, index: usize) -> Vec<u8> {
        area(&self.main, &self.table, index)
    }

    fn read_text(&mut self) -> Result<()> {
        let list = self.area(PIECES);
        let mut shared: Vec<&[u8]> = Vec::new();
        let mut at = 0;
        while list.get(at) == Some(&1) {
            let size = half(&list, at + 1).map_or(0, usize::from);
            shared.push(list.get(at + 3..at + 3 + size).unwrap_or_default());
            at += 3 + size;
        }
        ensure!(list.get(at) == Some(&2), "the text table is damaged");
        let table = list.get(at + 5..).unwrap_or_default();
        let count = table.len().saturating_sub(4) / 12;
        for (at, (start, piece)) in listed(table, 8).into_iter().enumerate() {
            debug_assert!(at < count);
            let end = word(table, (at + 1) * 4).unwrap_or(start);
            let raw = word(piece, 2).unwrap_or(0);
            let narrow = raw & 0x4000_0000 != 0;
            let from = (raw & 0x3fff_ffff) as usize;
            let size = end.saturating_sub(start) as usize;
            let change = half(piece, 6).unwrap_or(0);
            let change = if change & 1 != 0 {
                shared
                    .get(usize::from(change >> 1))
                    .map(|change| change.to_vec())
                    .unwrap_or_default()
            } else {
                brief(change)
            };
            self.pieces.push((self.letters.len() as u32, change));
            if narrow {
                let from = from / 2;
                let data = self
                    .main
                    .get(from..from.saturating_add(size))
                    .context("the text runs past the end of the file")?;
                self.letters.extend(data.iter().map(|b| {
                    match b {
                        0x80..=0x9f => encoding_rs::WINDOWS_1252
                            .decode_without_bom_handling(&[*b])
                            .0
                            .encode_utf16()
                            .next()
                            .unwrap_or(0),
                        b => u16::from(*b),
                    }
                }));
                self.places
                    .extend((0..size as u32).map(|at| from as u32 + at));
            } else {
                let data = self
                    .main
                    .get(from..from.saturating_add(size * 2))
                    .context("the text runs past the end of the file")?;
                self.letters.extend(
                    data.chunks_exact(2)
                        .map(|pair| u16::from_le_bytes([pair[0], pair[1]])),
                );
                self.places
                    .extend((0..size as u32).map(|at| from as u32 + at * 2));
            }
        }
        Ok(())
    }

    fn spans(&self, index: usize, paragraphs: bool) -> Spans {
        let mut spans = Vec::new();
        for (_, page) in listed(&self.area(index), 4) {
            let base = word(page, 0).unwrap_or(0) as usize * 512;
            let Some(page) = self.main.get(base..base + 512) else {
                continue;
            };
            let count = usize::from(page[511]);
            let width = if paragraphs { 13 } else { 1 };
            for at in 0..count {
                let (Some(start), Some(end)) = (word(page, at * 4), word(page, at * 4 + 4)) else {
                    break;
                };
                let slot = (count + 1) * 4 + at * width;
                let offset = page.get(slot).copied().map_or(0, usize::from) * 2;
                let (mut from, mut size) = (offset, 0);
                if offset > 0 {
                    size = usize::from(page[offset]);
                    from += 1;
                    if paragraphs && size == 0 {
                        size = usize::from(page.get(from).copied().unwrap_or(0)) * 2;
                        from += 1;
                    } else if paragraphs {
                        size = size * 2 - 1;
                    }
                }
                let to = (from + size).min(511);
                spans.push((start, end, base + from.min(to), base + to));
            }
        }
        spans.sort_unstable();
        Spans(spans)
    }

    fn read_fonts(&mut self) {
        let list = self.area(FONTS);
        let mut at = 4;
        while let Some(size) = list.get(at).copied().map(usize::from) {
            let entry = list.get(at + 1..at + 1 + size).unwrap_or_default();
            let name = wide(entry.get(39..).unwrap_or_default());
            self.fonts
                .push(name.split('\0').next().unwrap_or_default().to_owned());
            at += 1 + size;
        }
    }

    fn read_styles(&mut self) {
        let sheet = self.area(STYLES);
        let head = half(&sheet, 0).map_or(0, usize::from);
        let fixed = half(&sheet, 4).map_or(10, usize::from).max(10);
        let mut at = 2 + head;
        while let Some(size) = half(&sheet, at).map(usize::from) {
            at += 2;
            let entry = sheet.get(at..at + size).unwrap_or_default();
            at += size + size % 2;
            self.styles.push(self.style(entry, fixed));
        }
        for at in 0..self.styles.len() {
            let mut chain = Vec::new();
            let mut next = at;
            while let Some(Some(style)) = self.styles.get(next) {
                if chain.len() > 24 {
                    break;
                }
                chain.push(style.look.clone());
                next = usize::from(style.based);
            }
            let whole = chain
                .iter()
                .fold(Look::default(), |look, under| look.over(under));
            if let Some(Some(style)) = self.styles.get_mut(at)
                && style.kind == 1
            {
                style.look = whole;
            }
        }
    }

    fn style(&self, entry: &[u8], fixed: usize) -> Option<Styled> {
        let second = half(entry, 2)?;
        let kind = second & 15;
        let length = half(entry, fixed).map_or(0, usize::from);
        let name = wide(entry.get(fixed + 2..fixed + 2 + length * 2)?);
        let mut styled = Styled {
            name: match half(entry, 0)? & 0xfff {
                level @ 1..=9 => format!("heading {level}"),
                level @ 19..=27 => format!("toc {}", level - 18),
                34 => "caption".to_owned(),
                62 => "title".to_owned(),
                85 => "hyperlink".to_owned(),
                _ => name.split(',').next().unwrap_or_default().trim().to_owned(),
            },
            kind,
            based: second >> 4,
            look: Look::default(),
            shape: Shape::default(),
        };
        let mut at = fixed + 4 + length * 2;
        for part in 0..half(entry, 4)? & 15 {
            at += at % 2;
            let size = half(entry, at).map_or(0, usize::from);
            let change = entry.get(at + 2..at + 2 + size).unwrap_or_default();
            at += 2 + size;
            match (kind, part) {
                (1, 0) => {
                    let mut paragraph = Paragraph::default();
                    paragraph.change(change.get(2..).unwrap_or_default(), &self.data);
                    styled.shape = paragraph.shape;
                }
                (1, 1) | (2, 0) => {
                    let mut run = Run::default();
                    run.change(change, &Look::default(), &self.fonts);
                    styled.look = run.look;
                }
                _ => {}
            }
        }
        Some(styled)
    }

    fn styles_xml(&self) -> String {
        let mut out = String::new();
        for (at, style) in self.styles.iter().enumerate() {
            let Some(style) = style else {
                continue;
            };
            let (kind, usual) = match style.kind {
                1 => ("paragraph", u8::from(at == 0)),
                2 => ("character", 0),
                _ => continue,
            };
            let _ = write!(
                out,
                "<style type=\"{kind}\" default=\"{usual}\" styleId=\"{at}\"><name val=\"{}\"/>",
                escaped(&style.name)
            );
            if style.based != 0xfff && usize::from(style.based) != at {
                let _ = write!(out, "<basedOn val=\"{}\"/>", style.based);
            }
            let _ = write!(
                out,
                "<pPr>{}</pPr>{}</style>",
                draft::shape(&style.shape),
                draft::look(&style.look, None)
            );
        }
        out
    }

    fn numbering_xml(&self) -> String {
        let table = &self.table;
        let start = |index: usize| word(&self.main, 154 + index * 8).unwrap_or(0) as usize;
        if self.area(LISTS).is_empty() {
            return String::new();
        }
        let mut out = String::new();
        let from = start(LISTS);
        let count = half(table, from).map_or(0, usize::from);
        let mut at = from + 2 + count * 28;
        for list in 0..count {
            let head = from + 2 + list * 28;
            let (Some(id), Some(flags)) = (word(table, head), table.get(head + 26)) else {
                break;
            };
            let _ = write!(out, "<abstractNum abstractNumId=\"{id}\">");
            for depth in 0..if flags & 1 != 0 { 1 } else { 9 } {
                let style = half(table, head + 8 + depth * 2).unwrap_or(0xfff);
                out.push_str(&level(table, &mut at, depth, style));
            }
            out.push_str("</abstractNum>");
        }
        let from = start(LIST_USES);
        let count = word(table, from).unwrap_or(0) as usize;
        let count = count.min(self.area(LIST_USES).len() / 16);
        let mut at = from + 4 + count * 16;
        for list in 0..count {
            let head = from + 4 + list * 16;
            let (Some(id), Some(levels)) = (word(table, head), table.get(head + 12)) else {
                break;
            };
            let _ = write!(
                out,
                "<num numId=\"{}\"><abstractNumId val=\"{id}\"/>",
                list + 1
            );
            at += 4;
            for _ in 0..*levels {
                let (Some(first), Some(flags)) = (word(table, at), word(table, at + 4)) else {
                    break;
                };
                at += 8;
                let depth = (flags & 15) as usize;
                let _ = write!(out, "<lvlOverride ilvl=\"{depth}\">");
                if flags & 16 != 0 && flags & 32 == 0 {
                    let _ = write!(out, "<startOverride val=\"{first}\"/>");
                }
                if flags & 32 != 0 {
                    out.push_str(&level(table, &mut at, depth, 0xfff));
                }
                out.push_str("</lvlOverride>");
            }
            out.push_str("</num>");
        }
        out
    }

    fn read_drawings(&mut self) {
        let list = self.area(DRAWINGS);
        let mut records = escher::records(&list);
        records.next();
        records.pass(1);
        while let Some(drawing) = records.next() {
            records.pass(1);
            let shapes = drawing.part(0xf003).into_iter().flat_map(|r| r.parts());
            for shape in shapes.skip(1) {
                let mut figure = Figure::default();
                if shape.kind == 0xf004 {
                    figure.shape(shape);
                } else {
                    figure.add(shape, 0);
                }
                if let Some(id) = figure.members.first() {
                    self.figures.insert(*id, figure);
                }
            }
        }
    }

    fn text(&self, from: u32, to: u32) -> String {
        let end = (to as usize).min(self.letters.len());
        String::from_utf16_lossy(self.letters.get(from as usize..end).unwrap_or_default())
    }

    fn piece(&self, at: u32) -> (u32, &[u8]) {
        let next = self.pieces.partition_point(|piece| piece.0 <= at);
        let end = self
            .pieces
            .get(next)
            .map_or(self.letters.len() as u32, |piece| piece.0);
        (
            end,
            next.checked_sub(1)
                .map_or(&[], |at| self.pieces[at].1.as_slice()),
        )
    }

    fn paragraph(&self, end: u32) -> Paragraph {
        let mut paragraph = Paragraph::default();
        let place = self.places.get(end as usize).copied().unwrap_or(0);
        if let Some((_, _, from, to)) = self.paragraphs.at(place)
            && to >= from + 2
        {
            paragraph.style = half(&self.main, from).unwrap_or(0);
            paragraph.change(&self.main[from + 2..to], &self.data);
        }
        paragraph.change(self.piece(end).1, &self.data);
        paragraph
    }

    fn run(&self, at: u32, base: &Look) -> (Run, u32) {
        let mut run = Run::default();
        let place = self.places[at as usize];
        let (limit, change) = self.piece(at);
        let wide = self.places.get(at as usize + 1) == Some(&(place + 2));
        let mut end = at + 1;
        if let Some((_, to, from, until)) = self.runs.at(place) {
            run.change(&self.main[from..until], base, &self.fonts);
            let count = if wide { (to - place) / 2 } else { to - place };
            end = at + count.max(1);
        }
        run.change(change, base, &self.fonts);
        (run, end.min(limit))
    }

    fn story(&mut self, from: u32, to: u32, nesting: u32) -> String {
        let mut story = Story::default();
        let mut fields: Vec<bool> = Vec::new();
        let to = to.min(self.letters.len() as u32);
        let mut start = from;
        while start < to {
            let mut end = start;
            while end < to
                && !matches!(self.letters[end as usize], 0x0d | 0x07)
                && !(self.letters[end as usize] == 0x0c && self.sections.contains_key(&(end + 1)))
            {
                end += 1;
            }
            let end = end.min(to - 1);
            let paragraph = self.paragraph(end);
            let mark = self.letters[end as usize];
            let (content, struck) = self.content(start, end + 1, &paragraph, &mut fields, nesting);
            let depth = match (paragraph.inside, paragraph.depth) {
                (_, Some(depth)) => depth.min(20) as usize,
                (inside, None) => usize::from(inside),
            };
            let ends_row = paragraph.row_end && mark == 0x07 || paragraph.inner_end;
            if ends_row {
                story.row(depth.max(1), paragraph.row);
            } else {
                let mut properties = format!("<pStyle val=\"{}\"/>", paragraph.style)
                    + &draft::shape(&paragraph.shape);
                if paragraph.dropped {
                    properties.push_str("<framePr dropCap=\"drop\"/>");
                }
                if struck && mark == 0x0d && !paragraph.inner_cell {
                    properties.push_str("<rPr><del/></rPr>");
                }
                if let Some(fresh) = self
                    .sections
                    .get(&(end + 1))
                    .filter(|_| mark == 0x0c && end + 1 < to)
                {
                    let kind = if *fresh { "nextPage" } else { "continuous" };
                    let _ = write!(properties, "<sectPr><type val=\"{kind}\"/></sectPr>");
                }
                let cell = mark == 0x07 || paragraph.inner_cell;
                let depth = if cell { depth.max(1) } else { depth };
                story.paragraph(depth, &properties, &content);
                if cell {
                    story.cell();
                }
            }
            start = end + 1;
        }
        story.finish()
    }

    fn content(
        &mut self,
        from: u32,
        to: u32,
        paragraph: &Paragraph,
        fields: &mut Vec<bool>,
        nesting: u32,
    ) -> (String, bool) {
        let base = match self.styles.get(usize::from(paragraph.style)) {
            Some(Some(style)) => style.look.clone(),
            _ => Look::default(),
        };
        let mut out = String::new();
        let mut begun = None;
        let mut struck = false;
        let mut at = from;
        while at < to {
            let (run, end) = self.run(at, &base);
            let end = end.clamp(at + 1, to);
            let style = run.style.map(|id| id.to_string());
            let properties = draft::look(&run.look, style.as_deref());
            let revision = self.revision(&run);
            let revision = revision.as_ref();
            struck = run.removed;
            let mut held = String::new();
            let units = &self.letters[at as usize..end as usize];
            let signs: Vec<char> = char::decode_utf16(units.iter().copied())
                .map(|c| c.unwrap_or('\u{fffd}'))
                .collect();
            let mut place = at;
            for sign in signs {
                let here = place;
                place += sign.len_utf16() as u32;
                if let Some(edge) = self.edges.get(&here) {
                    draft::text(&mut out, &mut held, &properties, revision);
                    out.push_str(edge);
                }
                let coded = fields.iter().any(|code| *code);
                let ordinary = sign >= ' ' && run.symbol.is_none();
                if ordinary {
                    if coded {
                        let letter = sign.to_string();
                        self.skipped += super::build::letters(&letter);
                        let inner = format!("<instrText>{}</instrText>", escaped(&letter));
                        draft::run(&mut out, revision, &inner);
                    } else {
                        held.push(sign);
                    }
                    continue;
                }
                draft::text(&mut out, &mut held, &properties, revision);
                let inner = match sign {
                    '\t' => "<tab/>".to_owned(),
                    '\u{0b}' => "<br/>".to_owned(),
                    '\u{0c}' if here + 1 < to => "<br type=\"page\"/>".to_owned(),
                    '\u{1e}' => "<noBreakHyphen/>".to_owned(),
                    '\u{13}' => {
                        fields.push(true);
                        out.push_str("<r><fldChar fldCharType=\"begin\">");
                        begun = Some(out.len());
                        out.push_str("</fldChar></r>");
                        continue;
                    }
                    '\u{14}' => {
                        if let Some(code) = fields.last_mut() {
                            *code = false;
                        }
                        "<fldChar fldCharType=\"separate\"/>".to_owned()
                    }
                    '\u{15}' => {
                        fields.pop();
                        "<fldChar fldCharType=\"end\"/>".to_owned()
                    }
                    '\u{02}' if run.special => match self.notes.get(&here) {
                        Some((end, id)) => {
                            let name = if *end { "endnote" } else { "footnote" };
                            format!("<{name}Reference id=\"{id}\"/>")
                        }
                        None => continue,
                    },
                    '\u{05}' if run.special => match self.remarks.get(&here) {
                        Some(id) => format!("<commentReference id=\"{id}\"/>"),
                        None => continue,
                    },
                    '\u{01}' if run.data => {
                        if let (Some(form), Some(begun)) = (self.form(&run), begun) {
                            out.insert_str(begun, &form);
                        }
                        continue;
                    }
                    '\u{01}' if run.special && !coded => match self.inline(&run) {
                        Some(picture) => picture,
                        None => continue,
                    },
                    '\u{08}' if run.special => self.anchored(here, nesting),
                    _ => match run.symbol {
                        Some((font, code)) => {
                            let font = self.fonts.get(usize::from(font));
                            if sign >= ' ' {
                                self.skipped +=
                                    super::build::letters(sign.encode_utf8(&mut [0; 4]));
                            }
                            format!(
                                "<sym font=\"{}\" char=\"{code:04X}\"/>",
                                escaped(font.map_or("", String::as_str))
                            )
                        }
                        _ => continue,
                    },
                };
                let whole = format!("{properties}{inner}");
                let field = matches!(sign, '\u{13}'..='\u{15}');
                draft::run(&mut out, revision.filter(|_| !field), &whole);
            }
            draft::text(&mut out, &mut held, &properties, revision);
            at = end;
        }
        (out, struck)
    }

    fn revision(&self, run: &Run) -> Option<Revision> {
        let side = usize::from(run.removed);
        (run.removed || run.added).then(|| Revision {
            gone: run.removed,
            author: run.editors[side]
                .and_then(|at| self.editors.get(usize::from(at)))
                .cloned()
                .unwrap_or_default(),
            date: run.edited[side].map(draft::moment).unwrap_or_default(),
        })
    }

    fn remarked(&mut self) -> Vec<(String, String)> {
        let list = self.area(COMMENT_AUTHORS);
        let mut authors = Vec::new();
        let mut at = 0;
        while let Some((name, next)) = counted(&list, at) {
            authors.push(name);
            at = next;
        }
        let list = self.area(COMMENT_MARKS);
        let marks = listed(&list, 30);
        let dates = self.area(COMMENT_DATES);
        let dates = (dates.len() == marks.len() * 18).then_some(dates);
        let mut tags = HashMap::new();
        let mut remarks = Vec::new();
        for (at, (place, entry)) in marks.into_iter().enumerate() {
            self.remarks.insert(place, at);
            tags.insert(word(entry, 26), at);
            let author = half(entry, 20).and_then(|at| authors.get(usize::from(at)));
            let date = dates.as_ref().and_then(|dates| word(dates, at * 18));
            remarks.push((
                author.cloned().unwrap_or_default(),
                date.map(draft::moment).unwrap_or_default(),
            ));
        }
        let ranges = table(&self.area(COMMENT_RANGES), 10);
        let ends = places(&self.area(COMMENT_ENDS));
        for ((from, entry), (_, extra)) in listed(&self.area(COMMENT_STARTS), 4)
            .into_iter()
            .zip(ranges)
        {
            let end = half(entry, 0).and_then(|at| ends.get(usize::from(at)));
            let id = tags.get(&word(&extra, 2)).copied();
            if let (Some(end), Some(id)) = (end.filter(|end| **end > from), id) {
                for (place, name) in [(from, "Start"), (*end, "End")] {
                    let edge = self.edges.entry(place).or_default();
                    let _ = write!(edge, "<commentRange{name} id=\"{id}\"/>");
                }
            }
        }
        remarks
    }

    fn form(&self, run: &Run) -> Option<String> {
        let at = run.place? as usize;
        let head = half(&self.data, at + 4).map_or(0, usize::from);
        let data = self.data.get(at + head..)?;
        let bits = half(data, 4).filter(|_| word(data, 0) == Some(u32::MAX))?;
        let result = u32::from(bits >> 2 & 31);
        let name = half(data, 10).map_or(0, usize::from);
        let next = 12 + name * 2 + 2;
        let usual = u32::from(half(data, next)?);
        let value = if result == 25 { usual } else { result };
        match bits & 3 {
            1 => Some(format!(
                "<ffData><checkBox><checked val=\"{}\"/></checkBox></ffData>",
                u8::from(value != 0)
            )),
            _ => None,
        }
    }

    fn inline(&self, run: &Run) -> Option<String> {
        let at = run.place? as usize;
        let size = word(&self.data, at)? as usize;
        let head = half(&self.data, at + 4).map_or(0, usize::from);
        let kind = half(&self.data, at + 6)?;
        let side = |from: usize, scale: usize| {
            let side = i32::from(half(&self.data, at + from).unwrap_or(0));
            side * i32::from(half(&self.data, at + scale).unwrap_or(1000)) / 1000
        };
        let (across, down) = (side(28, 32), side(30, 34));
        let mut from = at + head;
        if kind == 0x66 {
            from += 1 + usize::from(*self.data.get(from)?);
        }
        let mut figure = Figure::default();
        for record in escher::records(self.data.get(from..at.checked_add(size)?)?).take(1) {
            figure.shape(record);
        }
        let points = 12_700 * 72 / INCH;
        Some(format!(
            "<drawing><extent cx=\"{}\" cy=\"{}\"/><docPr descr=\"{}\"/><blip/></drawing>",
            i64::from(across) * i64::from(points),
            i64::from(down) * i64::from(points),
            escaped(&figure.description)
        ))
    }

    fn anchored(&mut self, at: u32, nesting: u32) -> String {
        let Some(id) = self.anchors.get(&at).copied() else {
            return String::new();
        };
        let figure = self.figures.get(&id).cloned().unwrap_or_default();
        let mut out = String::new();
        for member in figure.members.iter().chain([&id]) {
            if let Some((from, to)) = self.boxes.remove(member)
                && nesting < 5
            {
                let story = self.story(from, to, nesting + 1);
                let _ = write!(out, "<pict><txbxContent>{story}</txbxContent></pict>");
            }
        }
        if out.is_empty() && figure.picture {
            out = format!(
                "<drawing><docPr descr=\"{}\"/><blip/></drawing>",
                escaped(&figure.description)
            );
        }
        out
    }
}

fn level(table: &[u8], at: &mut usize, depth: usize, style: u16) -> String {
    let head = *at;
    let byte = |from: usize| table.get(head + from).copied().unwrap_or(0);
    let start = word(table, head).unwrap_or(1);
    let format = match byte(4) {
        0 => "decimal",
        1 => "upperRoman",
        2 => "lowerRoman",
        3 => "upperLetter",
        4 => "lowerLetter",
        5 => "ordinal",
        6 => "cardinalText",
        7 => "ordinalText",
        22 => "decimalZero",
        23 => "bullet",
        255 => "none",
        _ => "decimal",
    };
    let flags = byte(5);
    let text_at = head + 28 + usize::from(byte(24)) + usize::from(byte(25));
    let count = half(table, text_at).map_or(0, usize::from);
    let to = text_at + 2 + count * 2;
    let text: String = table
        .get(text_at + 2..to)
        .unwrap_or_default()
        .chunks_exact(2)
        .filter_map(|pair| char::from_u32(u32::from(u16::from_le_bytes([pair[0], pair[1]]))))
        .map(|c| match c as u32 {
            place @ 0..=8 => format!("%{}", place + 1),
            _ => c.to_string(),
        })
        .collect();
    *at = to;
    let mut out = format!(
        "<lvl ilvl=\"{depth}\"><start val=\"{start}\"/><numFmt val=\"{format}\"/><lvlText val=\"{}\"/>",
        escaped(&text)
    );
    if flags & 4 != 0 {
        out.push_str("<isLgl/>");
    }
    if flags & 8 != 0 {
        let _ = write!(out, "<lvlRestart val=\"{}\"/>", byte(26));
    }
    if style != 0xfff {
        let _ = write!(out, "<pStyle val=\"{style}\"/>");
    }
    out.push_str("</lvl>");
    out
}

pub fn read(compound: &Compound, marked: bool) -> Result<Document> {
    let main = compound
        .stream(0, "WordDocument")
        .context("The file holds no Word document")?;
    let flags = half(&main, 10).unwrap_or(0);
    if flags & 0x0100 != 0 {
        bail!("it is password-protected; supply an unlocked copy");
    }
    if half(&main, 2).unwrap_or(0) < 0xc1 {
        return early(&main, flags);
    }
    let name = if flags & 0x0200 != 0 {
        "1Table"
    } else {
        "0Table"
    };
    let mut file = File {
        table: compound.stream(0, name).context("the file is damaged")?,
        data: compound.stream(0, "Data").unwrap_or_default(),
        main,
        ..File::default()
    };
    file.read_text()?;
    file.read_fonts();
    file.read_styles();
    file.read_drawings();
    file.runs = file.spans(RUNS, false);
    file.paragraphs = file.spans(PARAGRAPHS, true);
    for (at, (_, section)) in listed(&file.area(SECTIONS), 12).into_iter().enumerate() {
        let list = file.area(SECTIONS);
        let end = word(&list, (at + 1) * 4).unwrap_or(0);
        let mut fresh = true;
        if let Some(from) = word(section, 2).filter(|from| *from != u32::MAX) {
            let from = from as usize;
            let size = half(&file.main, from).map_or(0, usize::from);
            let change = file.main.get(from + 2..from + 2 + size);
            changes(change.unwrap_or_default(), |code, operand| {
                if code == 0x3009 {
                    fresh = operand.first().is_some_and(|kind| *kind > 1);
                }
            });
        }
        file.sections.insert(end, fresh);
    }
    let count = |at: usize| word(&file.main, at).unwrap_or(0);
    let body = count(76);
    let notes = count(80);
    let margins = count(84);
    let comments = count(92);
    let ends = count(96);
    let boxes = count(100);
    let head_boxes = count(104);
    let note_base = body;
    let margin_base = note_base + notes;
    let end_base = margin_base + margins + comments;
    let box_base = end_base + ends;
    let head_box_base = box_base + boxes;
    let whole = head_box_base + head_boxes;
    for (index, base) in [(ANCHORS, 0), (HEAD_ANCHORS, margin_base)] {
        for (at, anchor) in listed(&file.area(index), 26) {
            let id = word(anchor, 0).unwrap_or(0);
            file.anchors.insert(base + at, id);
        }
    }
    for (index, base) in [(BOXES, box_base), (HEAD_BOXES, head_box_base)] {
        let list = file.area(index);
        for (at, (from, entry)) in listed(&list, 22).into_iter().enumerate() {
            let to = word(&list, (at + 1) * 4).unwrap_or(from);
            let id = word(entry, 14).unwrap_or(0);
            if id != 0 && to > from {
                file.boxes.insert(id, (base + from, base + to));
            }
        }
    }
    for (index, end) in [(NOTE_MARKS, false), (END_MARKS, true)] {
        for (at, (place, _)) in listed(&file.area(index), 2).into_iter().enumerate() {
            file.notes.insert(place, (end, at));
        }
    }
    file.editors = table(&file.area(EDITORS), 0)
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    let remarks = file.remarked();
    let mut draft = Draft {
        styles: file.styles_xml(),
        numbering: file.numbering_xml(),
        body: file.story(0, body, 0),
        ..Draft::default()
    };
    let mut seen = Vec::new();
    let mut repeated = 0;
    let stories = places(&file.area(MARGINS));
    for (at, pair) in stories.windows(2).enumerate().skip(6) {
        let (from, to) = (margin_base + pair[0], margin_base + pair[1]);
        let text = file.text(from, to);
        if to <= from || at + 2 >= stories.len() {
            continue;
        }
        let head = matches!((at - 6) % 6, 0 | 1 | 4);
        if seen.contains(&(head, text.clone())) {
            repeated += super::build::letters(&text);
            continue;
        }
        let story = file.story(from, to, 0);
        let place = if head {
            &mut draft.headers
        } else {
            &mut draft.footers
        };
        place.push(story);
        seen.push((head, text));
    }
    for (index, base, end) in [(NOTE_TEXTS, note_base, false), (END_TEXTS, end_base, true)] {
        let texts = places(&file.area(index));
        let marks = file.notes.values().filter(|note| note.0 == end).count();
        for pair in texts.windows(2).take(marks) {
            let story = file.story(base + pair[0], base + pair[1], 0);
            if end {
                draft.end_notes.push(story);
            } else {
                draft.notes.push(story);
            }
        }
    }
    let texts = places(&file.area(COMMENT_TEXTS));
    for (at, (pair, (author, date))) in texts.windows(2).zip(remarks).enumerate() {
        let base = margin_base + margins;
        let story = file.story(base + pair[0], base + pair[1], 0);
        let comment = draft::comment(&at.to_string(), &author, &date, &story);
        draft.comments.push(comment);
    }
    let mut rest: Vec<(u32, u32)> = file.boxes.drain().map(|(_, range)| range).collect();
    rest.sort_unstable();
    for (from, to) in rest {
        if from < head_box_base {
            let story = file.story(from, to, 1);
            draft.body.push_str(&story);
        } else {
            repeated += super::build::letters(&file.text(from, to));
        }
    }
    let lead = stories
        .get(6)
        .map_or(margins, |first| (*first).min(margins));
    let outside = file.text(margin_base, margin_base + lead);
    let expected = super::build::letters(&file.text(0, whole))
        .saturating_sub(super::build::letters(&outside) + repeated + file.skipped);
    draft.expected = Some(expected);
    let doubt = draft.doubt();
    let mut document = docx::read(draft.package(), "word/document.xml", "doc", marked)?;
    if let Some(text) = doubt {
        document.doubt(0, text);
    }
    Ok(document)
}

fn early(main: &[u8], flags: u16) -> Result<Document> {
    let at = |at: usize| word(main, at).unwrap_or(0) as usize;
    let (from, body) = (at(0x18), at(0x34));
    let page = charset::page(match half(main, 6).unwrap_or(0) & 0x3ff {
        0x19 | 0x22 | 0x23 | 0x02 => 1251,
        0x05 | 0x0e | 0x15 | 0x18 | 0x1b | 0x24 => 1250,
        0x08 => 1253,
        0x1f => 1254,
        _ => 1252,
    });
    let mut data = Vec::new();
    if flags & 4 != 0 {
        let list = main.get(at(0x160)..).unwrap_or_default();
        let list = list.get(..at(0x164)).unwrap_or(list);
        let mut at = 0;
        while list.get(at) == Some(&1) {
            at += 3 + half(list, at + 1).map_or(0, usize::from);
        }
        let table = list.get(at + 5..).unwrap_or_default();
        for (at, (start, piece)) in listed(table, 8).into_iter().enumerate() {
            let end = word(table, (at + 1) * 4).unwrap_or(start);
            let from = word(piece, 2).unwrap_or(0) as usize;
            let size = end.saturating_sub(start) as usize;
            data.extend_from_slice(main.get(from..from + size).unwrap_or_default());
        }
        data.truncate(body);
    } else {
        data.extend_from_slice(main.get(from..from + body).unwrap_or_default());
    }
    let text = page.decode_without_bom_handling(&data).0;
    let mut out = super::build::Builder::new();
    out.finding("the file was written by Word 6.0 or 95; its text is read without formatting");
    let mut codes: Vec<bool> = Vec::new();
    let mut plain = String::new();
    for c in text.chars() {
        match c {
            '\u{13}' => codes.push(true),
            '\u{14}' => {
                if let Some(code) = codes.last_mut() {
                    *code = false;
                }
            }
            '\u{15}' => {
                codes.pop();
            }
            _ if codes.contains(&true) => {}
            '\u{07}' => plain.push('\t'),
            '\u{0b}' | '\u{0c}' | '\r' => plain.push('\n'),
            c => plain.push(c),
        }
    }
    for line in plain.lines() {
        out.add(
            librarian_core::layout::Role::Paragraph,
            super::build::Rich::plain(line),
        );
    }
    Ok(out.finish("doc"))
}
