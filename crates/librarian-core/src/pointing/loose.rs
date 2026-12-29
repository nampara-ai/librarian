//! What a document says when nobody asks for anything in particular: captions
//! with their values, the fields of a form, and tables as lists of records. The
//! keys are the printed captions and headers, so the result can be cut down and
//! used as an example record for other documents of the same kind.
use super::{
    Forms, Found, Input, Place, Report, SCHEMA, Status, find, records, rows,
    sheet::{self, Sheet, bottom},
    trimmed,
};
use crate::layout::{self, Role};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// Words of a caption that can still be a key.
const LONG: usize = 8;

fn key(printed: &str) -> String {
    let words = unnumbered(printed)
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .take(LONG)
        .collect::<Vec<_>>()
        .join("_");
    if words.is_empty() {
        "value".into()
    } else {
        words
    }
}

/// A caption without the number that a form gives it: 12. County.
fn unnumbered(printed: &str) -> &str {
    let text = printed.trim_start();
    let digits = text.bytes().take_while(u8::is_ascii_digit).count();
    let Some((number, rest)) = text.split_once(char::is_whitespace) else {
        return printed;
    };
    let mark = number[digits..].trim_end_matches(['.', ')', ':']);
    let item = (1..=2).contains(&digits)
        && (mark.is_empty() || mark.len() == 1 && mark.bytes().all(|b| b.is_ascii_lowercase()));
    let named = rest.trim_start().starts_with(char::is_alphabetic);
    if item && named { rest } else { printed }
}

/// Take from the headers what names no column: a title over the whole table, and
/// a row of the same kind of print as the rows under it. Returns the title.
fn undress(table: &mut records::Table) -> Option<String> {
    while table.header_rows > 0 {
        let before = table.header_rows;
        rows::undress(table);
        if table.header_rows == before {
            break;
        }
    }
    let mut over: BTreeMap<[u32; 2], usize> = BTreeMap::new();
    for h in table.columns.iter().flat_map(|c| &c.header_cells) {
        *over.entry(*h).or_default() += 1;
    }
    let wide = |h: &[u32; 2]| table.cols >= 3 && over[h] * 5 >= table.cols as usize * 4;
    let mut title = None;
    for c in &mut table.columns {
        let own: Vec<bool> = c.header_cells.iter().map(&wide).collect();
        if own.len() != c.path.len() {
            continue;
        }
        if let Some(i) = own.iter().position(|w| *w) {
            title.get_or_insert_with(|| c.path[i].clone());
        }
        let mut at = own.iter();
        c.path.retain(|_| !at.next().copied().unwrap_or(false));
        c.header_cells.retain(|h| !wide(h));
    }
    let named = table.columns.iter().filter(|c| !c.path.is_empty()).count();
    if named * 2 < table.cols as usize {
        table.header_rows = 0;
        for c in &mut table.columns {
            c.path.clear();
            c.header_cells.clear();
        }
    }
    title
}

/// The cells of a form that prints a numbered caption in each and leaves the
/// lines under it for the answer.
fn form(sheet: &Sheet, e: &layout::Element, place: &BTreeMap<u32, usize>) -> Option<Vec<Asked>> {
    let printed: Vec<_> = e
        .cells
        .iter()
        .filter(|c| !c.text.trim().is_empty())
        .collect();
    let numbered = |c: &&&layout::Cell| unnumbered(&c.text).len() < c.text.trim_start().len();
    let all: Vec<_> = printed.iter().filter(numbered).collect();
    let columns: std::collections::BTreeSet<u32> = all.iter().map(|c| c.col).collect();
    if all.len() < 5 || columns.len() < 2 || all.len() * 4 < printed.len() {
        return None;
    }
    let line = |w: usize| sheet.segments[sheet.words[w].segment].line;
    let mut out = Vec::new();
    for c in printed {
        let words: Vec<usize> = c
            .words
            .iter()
            .filter_map(|w| place.get(w).copied())
            .collect();
        let Some(first) = words.iter().map(|&w| line(w)).min() else {
            continue;
        };
        let (caption, value): (Vec<usize>, Vec<usize>) =
            words.into_iter().partition(|&w| line(w) == first);
        if caption.len() <= LONG + 1 && !value.is_empty() {
            out.push((caption, value, Place::Below));
        }
    }
    Some(out)
}

type Asked = (Vec<usize>, Vec<usize>, Place);

fn free(taken: &Map<String, Value>, name: String) -> String {
    if !taken.contains_key(&name) {
        return name;
    }
    (2..)
        .map(|n| format!("{name}_{n}"))
        .find(|n| !taken.contains_key(n))
        .unwrap_or(name)
}

struct Reading<'a> {
    pages: &'a [layout::PageInput],
    data: Map<String, Value>,
    found: Vec<Found>,
}

impl Reading<'_> {
    /// Keep one value under its caption. A caption without a value is kept as null.
    fn keep(
        &mut self,
        at: usize,
        sheet: &Sheet,
        caption: &[usize],
        words: &[usize],
        place: Place,
        sure: f32,
    ) {
        let say = |words: &[usize]| {
            words
                .iter()
                .map(|&w| sheet.words[w].text.as_str())
                .collect::<Vec<_>>()
                .join(" ")
        };
        let title = say(caption);
        // What a form says about the answer in brackets is no answer.
        let mut words = words;
        if words
            .first()
            .is_some_and(|&w| sheet.words[w].text.starts_with('('))
        {
            let closed = words
                .iter()
                .position(|&w| sheet.words[w].text.contains(')'));
            let rest = closed.map_or(&words[words.len()..], |i| &words[i + 1..]);
            if closed.is_none() || !rest.is_empty() {
                words = rest;
            }
        }
        let printed = say(words);
        let printed = trimmed(&printed);
        let mut name = key(&title);
        // A running title says the same on every page.
        match self.data.get(&name) {
            Some(_) if printed.is_empty() => return,
            Some(Value::String(said)) if said == printed => return,
            Some(Value::Null) => {
                let path = format!("/{name}");
                self.found.retain(|f| f.path != path);
                self.data.remove(&name);
            }
            _ => name = free(&self.data, name),
        }
        let path = format!("/{name}");
        if printed.is_empty() {
            self.data.insert(name, Value::Null);
            self.found.push(Found {
                caption: Some(trimmed(&title).to_owned()),
                page: Some(sheet.number),
                ..Found::empty(path, Status::Blank, sure)
            });
            return;
        }
        self.data.insert(name, printed.into());
        let own: Vec<u32> = words.iter().map(|&w| sheet.words[w].index).collect();
        self.found.push(Found {
            printed: Some(printed.to_owned()),
            page: Some(sheet.number),
            bbox: find::area(sheet, words),
            origin: own
                .first()
                .map(|&w| self.pages[at].words[w as usize].origin),
            words: own,
            caption: Some(trimmed(&title).to_owned()),
            place: Some(place),
            ..Found::empty(path, Status::Found, sure)
        });
    }

    /// The records of one table. Returns the name and keys it was kept under.
    fn table(
        &mut self,
        table: &records::Table,
        name: &str,
        before: Option<&(String, Vec<String>)>,
    ) -> Option<(String, Vec<String>)> {
        let mut keys: Vec<String> = Vec::new();
        for c in &table.columns {
            let own = c.path.last().map(|p| key(p)).unwrap_or_default();
            let whole = key(&c.path.join(" "));
            let mut name = match (own.is_empty(), c.col) {
                (true, 0) => "name".into(),
                (true, n) => format!("column_{}", n + 1),
                _ if table
                    .columns
                    .iter()
                    .filter(|o| o.path.last() == c.path.last())
                    .count()
                    > 1 =>
                {
                    whole
                }
                _ => own,
            };
            if keys.contains(&name) {
                name = format!("{name}_{}", c.col + 1);
            }
            keys.push(name);
        }
        let bare = table.header_rows == 0;
        // A table without a header, or with the same one, goes on from the last.
        let kept = before.filter(|b| b.1.len() == keys.len() && (bare || b.1 == keys));
        if bare && kept.is_none() && table.cols < 2 {
            return None;
        }
        let (name, keys) = match kept {
            Some(b) => b.clone(),
            None => (free(&self.data, key(name)), keys),
        };
        let mut list = match self.data.remove(&name) {
            Some(Value::Array(list)) => list,
            _ => vec![],
        };
        for row in rows::body(table, table.header_rows) {
            let mut record = Map::new();
            let here = format!("/{name}/{}", list.len());
            for (c, key) in keys.iter().enumerate() {
                let cell = row.cells.iter().find(|x| x.col == c as u32);
                let printed = cell.map_or("", |c| trimmed(&c.text));
                record.insert(
                    key.clone(),
                    if printed.is_empty() {
                        Value::Null
                    } else {
                        printed.into()
                    },
                );
                if let Some(cell) = cell.filter(|_| !printed.is_empty()) {
                    let disputed = rows::disputed(table, cell);
                    self.found.push(Found {
                        review: disputed
                            .then(|| "total_disagrees".into())
                            .into_iter()
                            .collect(),
                        printed: Some(printed.to_owned()),
                        page: Some(table.page),
                        bbox: Some(cell.bbox),
                        words: cell.words.clone(),
                        caption: Some(table.columns[c].path.join(" / ")).filter(|t| !t.is_empty()),
                        place: Some(Place::Cell),
                        origin: Some(table.origin),
                        ..Found::empty(format!("{here}/{key}"), Status::Found, 0.9)
                    });
                }
            }
            if record.values().any(|v| !v.is_null()) {
                list.push(record.into());
            }
        }
        if list.is_empty() {
            return None;
        }
        self.data.insert(name.clone(), list.into());
        Some((name, keys))
    }
}

/// A table of two columns without a header names in the first what is in the second.
fn pairs(table: &records::Table, place: &BTreeMap<u32, usize>) -> Option<Vec<Asked>> {
    let rows: Vec<_> = rows::body(table, 0).collect();
    let mut names = std::collections::BTreeSet::new();
    let mut out = Vec::new();
    for row in &rows {
        let of = |col: u32| {
            row.cells
                .iter()
                .find(|c| c.col == col && !c.text.trim().is_empty())
        };
        let words = |c: &layout::Cell| -> Vec<usize> {
            c.words
                .iter()
                .filter_map(|w| place.get(w).copied())
                .collect()
        };
        let Some(name) = of(0).filter(|c| c.text.chars().any(char::is_alphabetic)) else {
            continue;
        };
        let caption = words(name);
        if (1..=LONG).contains(&caption.len()) && names.insert(key(&name.text)) {
            out.push((caption, of(1).map(words).unwrap_or_default(), Place::Right));
        }
    }
    (out.len() * 4 >= rows.len() * 3 && !out.is_empty()).then_some(out)
}

/// Captions that end in a colon, each with what stands beside or under it.
fn captions(sheet: &Sheet, used: &mut [bool]) -> Vec<(Vec<usize>, Vec<usize>, Place)> {
    let mut out = Vec::new();
    for (s, segment) in sheet.segments.iter().enumerate() {
        let mut from = segment.words.start;
        let ends: Vec<usize> = segment
            .words
            .clone()
            .filter(|&w| sheet.words[w].colon)
            .collect();
        for (i, &end) in ends.iter().enumerate() {
            // Between two captions of one line, the last word names the second.
            let start = if i == 0 { from } else { end.max(from + 1) };
            let stop = ends
                .get(i + 1)
                .map_or(segment.words.end, |&n| n.max(end + 1));
            from = end + 1;
            let caption: Vec<usize> = (start..=end).collect();
            let letters = |w: &usize| sheet.words[*w].text.chars().any(char::is_alphabetic);
            let link = |w: &usize| {
                sheet.words[*w].text.contains("://") || sheet.words[*w].text.contains("www.")
            };
            if caption.len() > LONG
                || !caption.iter().any(letters)
                || caption.iter().any(link)
                || caption.iter().any(|&w| used[w])
            {
                continue;
            }
            let mut words: Vec<usize> = (end + 1..stop).filter(|&w| !used[w]).collect();
            let mut place = Place::Inline;
            let named = |s: usize| {
                sheet.segments[s]
                    .words
                    .clone()
                    .any(|w| sheet.words[w].colon || used[w])
            };
            if words.is_empty() && end + 1 == segment.words.end {
                let line = &sheet.lines[segment.line];
                if s + 1 < line.end && !named(s + 1) {
                    place = Place::Right;
                    words = sheet.segments[s + 1].words.clone().collect();
                } else if let Some(under) = sheet.lines.get(segment.line + 1).and_then(|l| {
                    l.clone().find(|&u| {
                        let b = &sheet.segments[u].bbox;
                        !named(u)
                            && (b.x - segment.bbox.x).abs() < 2. * segment.size
                            && b.y - bottom(&segment.bbox) < 1.2 * segment.size
                    })
                }) {
                    place = Place::Below;
                    words = sheet.segments[under].words.clone().collect();
                }
            }
            for &w in caption.iter().chain(&words) {
                used[w] = true;
            }
            out.push((caption, words, place));
        }
    }
    out
}

/// Read a layout made with word positions without a schema.
pub fn describe(layout: &[u8]) -> Result<Report, String> {
    let input: Input = super::input(layout)?;
    let forms: Forms = serde_json::from_slice(layout).map_err(|e| e.to_string())?;
    let mut vocabulary = sheet::Vocabulary::default();
    let bold = |font: u32| input.fonts.get(font as usize).is_some_and(|f| f.bold);
    let mut reading = Reading {
        pages: &input.pages,
        data: Map::new(),
        found: vec![],
    };
    let mut before: Option<(String, Vec<String>)> = None;
    let numbers = layout::thousands::numbers_of(&input.pages);
    for (at, page) in input.pages.iter().enumerate() {
        let mut sheet = sheet::read(page, &numbers[at], &input.document, bold, &mut vocabulary);
        sheet.attach(&forms.document.fields, &mut vocabulary);
        let mut used = vec![false; sheet.words.len()];
        let place: BTreeMap<u32, usize> = sheet
            .words
            .iter()
            .enumerate()
            .map(|(i, w)| (w.index, i))
            .collect();
        for pair in &sheet.pairs {
            for &w in pair.caption.iter().chain(&pair.value) {
                used[w] = true;
            }
            reading.keep(at, &sheet, &pair.caption, &pair.value, Place::Box, 0.9);
        }
        let mut near = String::new();
        for e in input
            .document
            .elements
            .iter()
            .filter(|e| e.page == page.number)
        {
            match e.role {
                Role::Heading | Role::Title | Role::Caption => near = e.text.clone(),
                Role::Table => {
                    let Some(mut table) = records::of(e) else {
                        continue;
                    };
                    // A grid of captions is a form and is read by its captions.
                    let printed = |c: &&layout::Cell| !c.text.trim().is_empty();
                    let cells = e.cells.iter().filter(printed).count();
                    let asks = e.cells.iter().filter(|c| c.text.contains(':')).count();
                    if asks * 3 > cells || table.cols < 2 {
                        continue;
                    }
                    let mut asked = form(&sheet, e, &place);
                    let title = undress(&mut table);
                    if asked.is_none() && table.cols == 2 && table.header_rows == 0 {
                        asked = pairs(&table, &place);
                    }
                    if let Some(asked) = asked {
                        for (caption, words, at_place) in asked {
                            for &w in caption.iter().chain(&words) {
                                used[w] = true;
                            }
                            reading.keep(at, &sheet, &caption, &words, at_place, 0.7);
                        }
                        near.clear();
                        continue;
                    }
                    let name = match (&title, near.is_empty()) {
                        (_, false) => &near,
                        (Some(title), true) => title,
                        (None, true) => "table",
                    };
                    if let Some(kept) = reading.table(&table, name, before.as_ref()) {
                        before = Some(kept);
                        near.clear();
                        let words = e.cells.iter().flat_map(|c| &c.words);
                        for w in words.filter_map(|w| place.get(w)) {
                            used[*w] = true;
                        }
                    }
                }
                _ => {}
            }
        }
        for (caption, words, place) in captions(&sheet, &mut used) {
            let sure = match place {
                Place::Inline => 0.9,
                Place::Right => 0.8,
                _ => 0.6,
            };
            reading.keep(at, &sheet, &caption, &words, place, sure);
        }
    }
    let needs_ocr = super::needs_ocr(&input.document);
    super::review(&mut reading.found, &needs_ocr);
    let mut report = Report {
        tables: super::checked(&input.document),
        needs_ocr,
        schema: SCHEMA.into(),
        source_blake3: input.source_blake3,
        data: reading.data.into(),
        fields: reading.found,
        claims: vec![],
    };
    if let Some(places) = &input.places {
        super::flat::name(&mut report, places);
    }
    Ok(report)
}
