use super::{
    build::letters,
    package::Package,
    styles::{Ground, Look, Shade, Shape},
};
use librarian_core::layout::Placed;
use std::{collections::HashMap, fmt::Write};

const SLIM: i32 = 60;

pub fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\t' | '\n' => out.push(c),
            c if c < ' ' || matches!(c, '\u{fffe}' | '\u{ffff}') => {}
            c => out.push(c),
        }
    }
    out
}

fn flag(out: &mut String, name: &str, value: Option<bool>) {
    if let Some(value) = value {
        let _ = write!(out, "<{name} val=\"{}\"/>", u8::from(value));
    }
}

pub fn look(look: &Look, style: Option<&str>) -> String {
    let mut out = String::new();
    if let Some(style) = style {
        let _ = write!(out, "<rStyle val=\"{}\"/>", escaped(style));
    }
    if let Some(font) = &look.font {
        let _ = write!(out, "<rFonts ascii=\"{}\"/>", escaped(font));
    }
    flag(&mut out, "b", look.bold);
    flag(&mut out, "i", look.italic);
    flag(&mut out, "caps", look.caps);
    flag(&mut out, "strike", look.strike);
    flag(&mut out, "vanish", look.hidden);
    flag(&mut out, "u", look.underline);
    match look.ground {
        Some(Ground::Highlighted) => out.push_str("<highlight val=\"black\"/>"),
        _ => flag(&mut out, "highlight", look.highlight),
    }
    if look.ground == Some(Ground::Shaded) {
        out.push_str("<shd fill=\"000000\"/>");
    }
    match look.ink {
        Some(Shade::Dark) => out.push_str("<color val=\"000000\"/>"),
        Some(Shade::Light) => out.push_str("<color val=\"FFFFFF\"/>"),
        Some(Shade::Automatic) => out.push_str("<color val=\"auto\"/>"),
        None => {}
    }
    if let Some(raised) = look.raised {
        let kind = match raised {
            0 => "baseline",
            1.. => "superscript",
            _ => "subscript",
        };
        let _ = write!(out, "<vertAlign val=\"{kind}\"/>");
    }
    if let Some(size) = look.size {
        let _ = write!(out, "<sz val=\"{size}\"/>");
    }
    if out.is_empty() {
        out
    } else {
        format!("<rPr>{out}</rPr>")
    }
}

pub fn shape(shape: &Shape) -> String {
    let mut out = String::new();
    if let Some(level) = shape.outline {
        let _ = write!(out, "<outlineLvl val=\"{level}\"/>");
    }
    if shape.list.is_some() || shape.depth.is_some() {
        out.push_str("<numPr>");
        if let Some(list) = &shape.list {
            let _ = write!(out, "<numId val=\"{list}\"/>");
        }
        if let Some(depth) = shape.depth {
            let _ = write!(out, "<ilvl val=\"{depth}\"/>");
        }
        out.push_str("</numPr>");
    }
    flag(&mut out, "pageBreakBefore", shape.break_before);
    if let Some(side) = shape.placed {
        let side = match side {
            Placed::Start => "start",
            Placed::Center => "center",
            Placed::End => "end",
        };
        let _ = write!(out, "<jc val=\"{side}\"/>");
    }
    out
}

#[derive(Clone, Default)]
pub struct Revision {
    pub gone: bool,
    pub author: String,
    pub date: String,
}

pub fn moment(stamp: u32) -> String {
    let part = |from: u32, size: u32| stamp >> from & ((1 << size) - 1);
    let (year, month, day) = (1900 + part(20, 9), part(16, 4), part(11, 5));
    if !(1..=12).contains(&month) || day == 0 {
        return String::new();
    }
    let (hour, minute) = (part(6, 5), part(0, 6));
    format!("{year}-{month:02}-{day:02}T{hour:02}:{minute:02}:00")
}

pub fn run(out: &mut String, revision: Option<&Revision>, inner: &str) {
    let Some(revision) = revision else {
        let _ = write!(out, "<r>{inner}</r>");
        return;
    };
    let name = if revision.gone { "del" } else { "ins" };
    let _ = write!(
        out,
        "<{name} author=\"{}\" date=\"{}\"><r>{inner}</r></{name}>",
        escaped(&revision.author),
        revision.date
    );
}

pub fn text(out: &mut String, held: &mut String, properties: &str, revision: Option<&Revision>) {
    if !held.is_empty() {
        let inner = format!("{properties}<t>{}</t>", escaped(held));
        run(out, revision, &inner);
        held.clear();
    }
}

pub fn comment(id: &str, author: &str, date: &str, story: &str) -> String {
    format!(
        "<comment id=\"{}\" author=\"{}\" date=\"{date}\">{story}</comment>",
        escaped(id),
        escaped(author)
    )
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Merge {
    #[default]
    None,
    Start,
    Continue,
}

#[derive(Clone, Default)]
pub struct Row {
    pub edges: Vec<i32>,
    pub down: Vec<Merge>,
    pub across: Vec<Merge>,
    pub header: bool,
    pub side: u8,
}

#[derive(Default)]
struct Level {
    rows: Vec<(Row, Vec<String>)>,
    cells: Vec<String>,
    cell: String,
}

impl Level {
    fn write(mut self) -> String {
        let right = |row: &Row| row.edges.last().copied();
        let most = self.rows.iter().filter_map(|(row, _)| right(row)).max();
        for (row, _) in &mut self.rows {
            let gap = most.zip(right(row)).map_or(0, |(most, own)| most - own);
            let shift = match row.side {
                1 => gap / 2,
                2 => gap,
                _ => 0,
            };
            for edge in &mut row.edges {
                *edge += shift;
            }
        }
        let mut edges: Vec<i32> = self
            .rows
            .iter()
            .flat_map(|(row, _)| row.edges.iter().copied())
            .collect();
        edges.sort_unstable();
        let mut columns: Vec<i32> = Vec::new();
        for edge in edges {
            if columns.last().is_none_or(|last| edge - last > SLIM) {
                columns.push(edge);
            }
        }
        let place = |edge: i32| {
            columns
                .partition_point(|column| *column <= edge)
                .saturating_sub(1)
        };
        let mut out = "<tbl>".to_owned();
        for (row, cells) in self.rows {
            out.push_str("<tr><trPr>");
            if row.header {
                out.push_str("<tblHeader/>");
            }
            let before = row.edges.first().map_or(0, |edge| place(*edge));
            if before > 0 {
                let _ = write!(out, "<gridBefore val=\"{before}\"/>");
            }
            out.push_str("</trPr>");
            for (at, cell) in cells.into_iter().enumerate() {
                out.push_str("<tc><tcPr>");
                if let (Some(left), Some(right)) = (row.edges.get(at), row.edges.get(at + 1)) {
                    let span = place(*right).saturating_sub(place(*left)).max(1);
                    if span > 1 {
                        let _ = write!(out, "<gridSpan val=\"{span}\"/>");
                    }
                }
                for (name, merges) in [("vMerge", &row.down), ("hMerge", &row.across)] {
                    match merges.get(at) {
                        Some(Merge::Start) => {
                            let _ = write!(out, "<{name} val=\"restart\"/>");
                        }
                        Some(Merge::Continue) => {
                            let _ = write!(out, "<{name} val=\"continue\"/>");
                        }
                        _ => {}
                    }
                }
                let _ = write!(out, "</tcPr>{cell}</tc>");
            }
            out.push_str("</tr>");
        }
        out.push_str("</tbl>");
        out
    }
}

#[derive(Default)]
pub struct Story {
    out: String,
    tables: Vec<Level>,
}

impl Story {
    fn place(&mut self) -> &mut String {
        match self.tables.last_mut() {
            Some(level) => &mut level.cell,
            None => &mut self.out,
        }
    }

    fn close(&mut self) {
        let Some(mut level) = self.tables.pop() else {
            return;
        };
        if !level.cell.is_empty() {
            level.cells.push(std::mem::take(&mut level.cell));
        }
        if !level.cells.is_empty() {
            let cells = std::mem::take(&mut level.cells);
            level.rows.push((Row::default(), cells));
        }
        let table = level.write();
        self.place().push_str(&table);
    }

    fn settle(&mut self, depth: usize) {
        while self.tables.len() > depth {
            self.close();
        }
        while self.tables.len() < depth {
            self.tables.push(Level::default());
        }
    }

    pub fn paragraph(&mut self, depth: usize, properties: &str, content: &str) {
        self.settle(depth);
        let _ = write!(self.place(), "<p><pPr>{properties}</pPr>{content}</p>");
    }

    pub fn cell(&mut self) {
        if let Some(level) = self.tables.last_mut() {
            level.cells.push(std::mem::take(&mut level.cell));
        }
    }

    pub fn row(&mut self, depth: usize, row: Row) {
        self.settle(depth);
        if let Some(level) = self.tables.last_mut() {
            if !level.cell.is_empty() {
                let rest = std::mem::take(&mut level.cell);
                match level.cells.last_mut() {
                    Some(last) => last.push_str(&rest),
                    None => level.cells.push(rest),
                }
            }
            level.rows.push((row, std::mem::take(&mut level.cells)));
        }
    }

    pub fn finish(mut self) -> String {
        self.settle(0);
        self.out
    }
}

#[derive(Default)]
pub struct Draft {
    pub body: String,
    pub styles: String,
    pub numbering: String,
    pub settings: String,
    pub notes: Vec<String>,
    pub end_notes: Vec<String>,
    pub comments: Vec<String>,
    pub headers: Vec<String>,
    pub footers: Vec<String>,
    pub expected: Option<u64>,
}

pub fn held(xml: &str) -> u64 {
    let mut count = 0;
    for part in xml.split("<t>").skip(1) {
        let text = part.split("</t>").next().unwrap_or_default();
        let entities = text.matches('&').count() as u64;
        let bare: usize = text
            .split('&')
            .skip(1)
            .filter_map(|rest| rest.find(';'))
            .sum();
        count += letters(text) - bare as u64 - entities;
    }
    count
}

fn whole(name: &str, body: &str) -> Vec<u8> {
    format!("<{name}>{body}</{name}>").into_bytes()
}

impl Draft {
    pub fn doubt(&self) -> Option<String> {
        self.expected.and_then(|expected| {
            let stories = [
                &self.headers,
                &self.footers,
                &self.notes,
                &self.end_notes,
                &self.comments,
            ];
            let count = held(&self.body)
                + stories
                    .into_iter()
                    .flatten()
                    .map(|story| held(story))
                    .sum::<u64>();
            (count != expected)
                .then(|| format!("{expected} characters in the file and {count} after reading"))
        })
    }

    pub fn package(self) -> Package {
        let mut parts = HashMap::new();
        let mut relations = String::new();
        let mut put = |name: String, kind: &str, data: Vec<u8>| {
            let _ = write!(
                relations,
                "<Relationship Id=\"{name}\" Type=\"/{kind}\" Target=\"{name}.xml\"/>"
            );
            parts.insert(format!("word/{name}.xml"), data);
        };
        let mut section = String::new();
        for (kind, stories) in [("header", self.headers), ("footer", self.footers)] {
            for (at, story) in stories.into_iter().enumerate() {
                let name = format!("{kind}{at}");
                let _ = write!(section, "<{kind}Reference id=\"{name}\"/>");
                put(name, kind, whole("hdr", &story));
            }
        }
        for (kind, name, stories) in [
            ("footnotes", "footnote", self.notes),
            ("endnotes", "endnote", self.end_notes),
        ] {
            let mut body = String::new();
            for (at, story) in stories.into_iter().enumerate() {
                let _ = write!(body, "<{name} id=\"{at}\">{story}</{name}>");
            }
            put(kind.to_owned(), kind, whole(kind, &body));
        }
        put("styles".into(), "styles", whole("styles", &self.styles));
        put(
            "numbering".into(),
            "numbering",
            whole("numbering", &self.numbering),
        );
        put(
            "settings".into(),
            "settings",
            whole("settings", &self.settings),
        );
        put(
            "comments".into(),
            "comments",
            whole("comments", &self.comments.concat()),
        );
        let body = format!("<body>{}<sectPr>{section}</sectPr></body>", self.body);
        parts.insert("word/document.xml".to_owned(), whole("document", &body));
        parts.insert(
            "word/_rels/document.xml.rels".to_owned(),
            whole("Relationships", &relations),
        );
        Package::made(parts)
    }
}
