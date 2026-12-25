use super::{
    build::{Builder, Rich, Style},
    drawing,
    format::{Format, builtin},
    package::{Package, Reading, Relations, Xml, parsed},
    sheet::{Entry, Look, Reach, Sheet, Shelf, Value, unnamed},
};
use anyhow::{Context, Result, bail};
use librarian_core::layout::{Document, Role};
use quick_xml::events::{BytesRef, BytesStart, Event};
use std::{collections::HashMap, io::BufRead, rc::Rc};

const CELLS: usize = 20_000_000;

struct Book {
    shelf: Shelf,
    unsettled: usize,
    cells: usize,
}

fn attribute(tag: &BytesStart<'_>, name: &str) -> Option<String> {
    tag.attributes().flatten().find_map(|a| {
        (a.key.local_name().into_inner() == name).then(|| {
            a.normalized_value(quick_xml::XmlVersion::Implicit1_0)
                .map_or_else(|_| a.value.to_string(), |v| v.into_owned())
        })
    })
}

fn referred(reference: &BytesRef<'_>, into: &mut String) {
    match reference.resolve_char_ref() {
        Ok(Some(c)) => into.push(c),
        _ => match &**reference {
            "lt" => into.push('<'),
            "gt" => into.push('>'),
            "amp" => into.push('&'),
            "quot" => into.push('"'),
            "apos" => into.push('\''),
            _ => {}
        },
    }
}

fn unescaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("_x") {
        out.push_str(&rest[..at]);
        let code = rest
            .get(at + 2..at + 7)
            .and_then(|code| code.strip_suffix('_'))
            .and_then(|code| u32::from_str_radix(code, 16).ok())
            .and_then(char::from_u32);
        match code {
            Some(c) => {
                if c != '\r' {
                    out.push(c);
                }
                rest = &rest[at + 7..];
            }
            None => {
                out.push_str("_x");
                rest = &rest[at + 2..];
            }
        }
    }
    out.push_str(rest);
    out
}

pub fn place(reference: &str) -> Option<(u32, u32)> {
    let mut col = 0u32;
    let mut row = 0u32;
    for b in reference.bytes() {
        match b {
            b'A'..=b'Z' if row == 0 => col = col.checked_mul(26)? + u32::from(b - b'A') + 1,
            b'a'..=b'z' if row == 0 => col = col.checked_mul(26)? + u32::from(b - b'a') + 1,
            b'0'..=b'9' => row = row.checked_mul(10)?.checked_add(u32::from(b - b'0'))?,
            b'$' => {}
            _ => return None,
        }
    }
    (col > 0 && row > 0 && col <= 16_384 && row <= 1_048_576).then(|| (row - 1, col - 1))
}

pub fn reach(reference: &str) -> Option<Reach> {
    let (from, to) = reference.split_once(':').unwrap_or((reference, reference));
    let ((top, left), (bottom, right)) = (place(from)?, place(to)?);
    Some(Reach {
        top: top.min(bottom),
        left: left.min(right),
        bottom: top.max(bottom),
        right: left.max(right),
    })
}

fn dressed(node: Xml<'_>) -> Style {
    let on = |name: &str| node.on(name) == Some(true);
    let raised = node.part("vertAlign").and_then(|n| n.value("val"));
    Style {
        bold: on("b"),
        italic: on("i"),
        strikeout: on("strike"),
        superscript: raised == Some("superscript"),
        subscript: raised == Some("subscript"),
        ..Style::default()
    }
}

fn looks(root: Xml<'_>) -> Vec<Look> {
    let codes: HashMap<u32, &str> = root
        .part("numFmts")
        .into_iter()
        .flat_map(|n| n.children())
        .filter_map(|n| Some((n.value("numFmtId")?.parse().ok()?, n.value("formatCode")?)))
        .collect();
    let fonts: Vec<Style> = root
        .part("fonts")
        .into_iter()
        .flat_map(|n| n.children())
        .filter(|n| n.is("font"))
        .map(dressed)
        .collect();
    let mut formats: HashMap<u32, Rc<Format>> = HashMap::new();
    root.part("cellXfs")
        .into_iter()
        .flat_map(|n| n.children())
        .filter(|n| n.is("xf"))
        .map(|n| {
            let number = |name: &str| n.value(name).and_then(|v| v.parse::<u32>().ok());
            let id = number("numFmtId").unwrap_or(0);
            let code = codes
                .get(&id)
                .copied()
                .or_else(|| builtin(id))
                .unwrap_or("General");
            Look {
                format: formats
                    .entry(id)
                    .or_insert_with(|| Rc::new(Format::new(code)))
                    .clone(),
                plain: code.eq_ignore_ascii_case("general"),
                style: number("fontId")
                    .and_then(|at| fonts.get(at as usize).cloned())
                    .unwrap_or_default(),
            }
        })
        .collect()
}

fn strings<R: BufRead>(input: R) -> Result<Vec<Rich>> {
    let mut reader = quick_xml::Reader::from_reader(input);
    let mut buffer = Vec::new();
    let mut out = Vec::new();
    let mut whole = Rich::default();
    let mut style = Style::default();
    let mut text = String::new();
    let (mut inside, mut spoken) = (false, false);
    loop {
        buffer.clear();
        match reader
            .read_event_into(&mut buffer)
            .context("The shared strings are damaged")?
        {
            Event::Start(tag) => match tag.local_name().into_inner() {
                "si" => whole = Rich::default(),
                "r" => style = Style::default(),
                "rPh" => spoken = true,
                "t" => inside = !spoken,
                _ => {}
            },
            Event::Empty(tag) => match tag.local_name().into_inner() {
                "si" => out.push(Rich::default()),
                name => ornament(&tag, name, &mut style),
            },
            Event::Text(part) if inside => text.push_str(&part.xml10_content()),
            Event::CData(part) if inside => text.push_str(&part),
            Event::GeneralRef(part) if inside => referred(&part, &mut text),
            Event::End(tag) => match tag.local_name().into_inner() {
                "t" if inside => {
                    whole.push(&unescaped(&text), &style);
                    text.clear();
                    inside = false;
                }
                "rPh" => spoken = false,
                "r" => style = Style::default(),
                "si" => out.push(std::mem::take(&mut whole)),
                _ => {}
            },
            Event::Eof => return Ok(out),
            _ => {}
        }
    }
}

fn ornament(tag: &BytesStart<'_>, name: &str, style: &mut Style) {
    let set = || !matches!(attribute(tag, "val").as_deref(), Some("0" | "false"));
    match name {
        "b" => style.bold = set(),
        "i" => style.italic = set(),
        "strike" => style.strikeout = set(),
        "vertAlign" => match attribute(tag, "val").as_deref() {
            Some("superscript") => style.superscript = true,
            Some("subscript") => style.subscript = true,
            _ => {}
        },
        _ => {}
    }
}

pub fn read(mut package: Package, main: &str) -> Result<Document> {
    if main.ends_with(".bin") {
        return super::xlsb::read(package, main);
    }
    let xml = package.text(main)?.context("The file holds no workbook")?;
    let tree = parsed(&xml, main)?;
    let root = tree.root_element();
    let relations = package.relations(main)?;
    let part = |kind: &str| {
        relations
            .values()
            .find(|r| r.kind == kind && !r.external)
            .map(|r| r.target.clone())
    };
    let mut book = Book {
        shelf: Shelf {
            later: root
                .part("workbookPr")
                .and_then(|n| n.value("date1904"))
                .is_some_and(|v| matches!(v, "1" | "true")),
            ..Shelf::default()
        },
        unsettled: 0,
        cells: 0,
    };
    if let Some(name) = part("sharedStrings")
        && let Some(found) = package.stream(&name, |input| strings(input))?
    {
        book.shelf.strings = found;
    }
    if let Some(name) = part("styles")
        && let Some(xml) = package.text(&name)?
    {
        book.shelf.looks = looks(parsed(&xml, &name)?.root_element());
    }
    let sheets: Vec<(String, bool, String)> = root
        .part("sheets")
        .into_iter()
        .flat_map(|n| n.children())
        .filter(|n| n.is("sheet"))
        .filter_map(|n| {
            let id = n
                .attributes()
                .find(|a| a.name() == "id" && a.namespace().is_some())?;
            Some((
                n.value("name").unwrap_or_default().to_owned(),
                matches!(n.value("state"), Some("hidden" | "veryHidden")),
                drawing::target(&relations, Some(id.value()))?,
            ))
        })
        .collect();
    let many = sheets.len() > 1;
    let mut out = Builder::new();
    let mut source = 0;
    for (at, (name, hidden, part)) in sheets.into_iter().enumerate() {
        out.page = at as u32 + 1;
        if hidden {
            out.finding("this sheet is hidden in the workbook");
        }
        let before = book.unsettled;
        let mut sheet = book.sheet(&mut package, &part, &mut out)?;
        if book.unsettled > before {
            out.finding(format!(
                "{} formula(s) have no stored result; the formula is shown",
                book.unsettled - before
            ));
        }
        if sheet.entries.is_empty() && sheet.extra.is_empty() && sheet.charts.is_empty() {
            continue;
        }
        source += sheet.letters()
            + sheet
                .extra
                .iter()
                .filter(|(role, _)| *role == Role::Paragraph)
                .map(|(_, rich)| super::build::letters(&rich.text))
                .sum::<u64>();
        let named = many || !unnamed(&name);
        sheet.name = name;
        sheet.write(named, &mut out);
    }
    out.source = Some(source);
    Ok(out.finish("xlsx"))
}

#[derive(Default)]
struct Raw {
    row: u32,
    col: u32,
    look: usize,
    kind: String,
    value: String,
    formula: String,
    rich: Rich,
}

impl Book {
    fn sheet(&mut self, package: &mut Package, part: &str, out: &mut Builder) -> Result<Sheet> {
        let mut sheet = Sheet::default();
        let mut links: Vec<(Reach, String)> = Vec::new();
        let mut drawn = None;
        let mut unseen = 0usize;
        let relations = package.relations(part)?;
        package
            .stream(part, |input| {
                self.scan(
                    input,
                    &relations,
                    &mut sheet,
                    &mut links,
                    &mut drawn,
                    &mut unseen,
                )
            })?
            .with_context(|| format!("The sheet {part} is missing"))?;
        if unseen > 0 {
            out.finding(format!(
                "{unseen} hidden row(s) or column(s) are included in the text"
            ));
        }
        sheet.link(&links);
        for relation in relations.values().filter(|r| !r.external) {
            match relation.kind.as_str() {
                "table" => {
                    let Some(xml) = package.text(&relation.target)? else {
                        continue;
                    };
                    let tree = parsed(&xml, &relation.target)?;
                    let root = tree.root_element();
                    if let Some(reach) = root.value("ref").and_then(reach) {
                        let headers = root
                            .value("headerRowCount")
                            .and_then(|v| v.parse().ok())
                            .unwrap_or(1);
                        sheet.tables.push((reach, headers));
                    }
                }
                "comments" => {
                    let count = match package.text(&relation.target)? {
                        Some(xml) => parsed(&xml, &relation.target)?
                            .root_element()
                            .descendants()
                            .filter(|n| n.is("comment"))
                            .count(),
                        None => 0,
                    };
                    if count > 0 {
                        out.finding(format!("{count} comment(s) are not part of the text"));
                    }
                }
                _ => {}
            }
        }
        sheet
            .tables
            .sort_by_key(|(reach, _)| (reach.top, reach.left));
        if let Some(target) = drawing::target(&relations, drawn.as_deref()) {
            self.drawn(package, &target, &mut sheet)?;
        }
        Ok(sheet)
    }

    fn drawn(&self, package: &mut Package, part: &str, sheet: &mut Sheet) -> Result<()> {
        let Some(xml) = package.text(part)? else {
            return Ok(());
        };
        let tree = parsed(&xml, part)?;
        let relations = package.relations(part)?;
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
                        sheet.extra.push((Role::Paragraph, Rich::plain(text)));
                    }
                }
            } else if node.is("pic") {
                let described = node
                    .descendants()
                    .find(|n| n.is("cNvPr"))
                    .and_then(|n| n.value("descr"))
                    .unwrap_or_default();
                sheet.extra.push((Role::Picture, Rich::plain(described)));
            } else if node.is("chart")
                && let Some(target) = drawing::target(&relations, node.value("id"))
                && let Some(chart) = drawing::chart(package, &target)?
            {
                sheet.extra.push((Role::Caption, Rich::made(chart.title)));
                if let Some(grid) = chart.grid.filter(|_| sheet.entries.is_empty()) {
                    sheet.charts.push(grid);
                }
            }
        }
        Ok(())
    }

    fn scan(
        &mut self,
        input: &mut dyn BufRead,
        relations: &Relations,
        sheet: &mut Sheet,
        links: &mut Vec<(Reach, String)>,
        drawn: &mut Option<String>,
        unseen: &mut usize,
    ) -> Result<()> {
        let mut reader = quick_xml::Reader::from_reader(input);
        let mut buffer = Vec::new();
        let mut cell: Option<Raw> = None;
        let (mut row, mut col) = (0u32, 0u32);
        let mut started = false;
        let mut text = String::new();
        let mut style = Style::default();
        let mut inside = false;
        loop {
            buffer.clear();
            let event = reader
                .read_event_into(&mut buffer)
                .context("The sheet is damaged")?;
            let closed = matches!(event, Event::Empty(_));
            match event {
                Event::Start(tag) | Event::Empty(tag) => match tag.local_name().into_inner() {
                    "row" => {
                        let given = attribute(&tag, "r").and_then(|v| v.parse::<u32>().ok());
                        row = match given {
                            Some(number) => number.saturating_sub(1),
                            None if started => row + 1,
                            None => 0,
                        };
                        started = true;
                        col = 0;
                        *unseen += usize::from(matches!(
                            attribute(&tag, "hidden").as_deref(),
                            Some("1" | "true")
                        ));
                    }
                    "col" => {
                        *unseen += usize::from(matches!(
                            attribute(&tag, "hidden").as_deref(),
                            Some("1" | "true")
                        ));
                    }
                    "c" => {
                        let mut found = Raw {
                            row,
                            col,
                            ..Raw::default()
                        };
                        for part in tag.attributes().flatten() {
                            match part.key.local_name().into_inner() {
                                "r" => {
                                    if let Some((row, col)) = place(&part.value) {
                                        (found.row, found.col) = (row, col);
                                    }
                                }
                                "s" => found.look = part.value.parse().unwrap_or(0),
                                "t" => found.kind = part.value.to_string(),
                                _ => {}
                            }
                        }
                        col = found.col + 1;
                        if !closed {
                            cell = Some(found);
                        }
                    }
                    "v" | "f" | "t" => {
                        inside = !closed && cell.is_some();
                        text.clear();
                    }
                    "r" => style = Style::default(),
                    "mergeCell" => {
                        sheet
                            .merges
                            .extend(attribute(&tag, "ref").as_deref().and_then(reach));
                    }
                    "hyperlink" => {
                        let target = drawing::link(relations, attribute(&tag, "id").as_deref());
                        let reach = attribute(&tag, "ref").as_deref().and_then(reach);
                        if let (Some(target), Some(reach)) = (target, reach) {
                            links.push((reach, target));
                        }
                    }
                    "drawing" => *drawn = attribute(&tag, "id"),
                    name if cell.is_some() => ornament(&tag, name, &mut style),
                    _ => {}
                },
                Event::Text(part) if inside => text.push_str(&part.xml10_content()),
                Event::CData(part) if inside => text.push_str(&part),
                Event::GeneralRef(part) if inside => referred(&part, &mut text),
                Event::End(tag) => match tag.local_name().into_inner() {
                    "v" => {
                        inside = false;
                        if let Some(cell) = &mut cell {
                            cell.value = std::mem::take(&mut text);
                        }
                    }
                    "f" => {
                        inside = false;
                        if let Some(cell) = &mut cell {
                            cell.formula = std::mem::take(&mut text);
                        }
                    }
                    "t" => {
                        inside = false;
                        if let Some(cell) = &mut cell {
                            cell.rich.push(&unescaped(&text), &style);
                        }
                    }
                    "c" => {
                        if let Some(raw) = cell.take()
                            && let Some(entry) = self.entry(raw)
                        {
                            self.cells += 1;
                            if self.cells > CELLS {
                                bail!("The workbook has more than {CELLS} filled cells");
                            }
                            sheet.entries.push(entry);
                        }
                    }
                    _ => {}
                },
                Event::Eof => return Ok(()),
                _ => {}
            }
        }
    }

    fn entry(&mut self, raw: Raw) -> Option<Entry> {
        let value = match raw.kind.as_str() {
            "s" => Value::Shared(raw.value.trim().parse().ok()?),
            "inlineStr" => Value::Rich(raw.rich),
            "str" => Value::Text(unescaped(&raw.value)),
            "b" => Value::Flag(raw.value.trim() == "1"),
            "e" => Value::Text(raw.value),
            "d" => Value::Shown(raw.value.trim_end_matches("T00:00:00").to_owned()),
            _ if raw.value.is_empty() => Value::Text(String::new()),
            _ => match raw.value.trim().parse::<f64>() {
                Ok(value) => Value::Number(value),
                Err(_) => Value::Shown(raw.value),
            },
        };
        let empty = matches!(&value, Value::Text(text) if text.is_empty());
        if empty && !raw.formula.is_empty() {
            self.unsettled += 1;
            let text = Value::Text(format!("={}", raw.formula));
            return self.shelf.entry(raw.row, raw.col, usize::MAX, text);
        }
        self.shelf.entry(raw.row, raw.col, raw.look, value)
    }
}
