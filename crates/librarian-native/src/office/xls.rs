use super::{
    build::{Builder, Rich, Style},
    charset,
    compound::{Compound, double, half, wide, word},
    drawing,
    format::{Format, builtin, general},
    sheet::{Look, Reach, Sheet, Shelf, Value, runs as runs_of, unnamed},
    xlsb::{fault, packed},
};
use anyhow::{Context, Result, bail, ensure};
use librarian_core::layout::{Document, Role};
use std::{collections::HashMap, rc::Rc};

const WEB: [u8; 16] = [
    0xe0, 0xc9, 0xea, 0x79, 0xf9, 0xba, 0xce, 0x11, 0x8c, 0x82, 0x00, 0xaa, 0x00, 0x4b, 0xa9, 0x0b,
];

struct Records<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Iterator for Records<'a> {
    type Item = (u16, &'a [u8]);

    fn next(&mut self) -> Option<Self::Item> {
        let kind = half(self.data, self.at)?;
        let size = usize::from(half(self.data, self.at + 2)?);
        let from = self.at + 4;
        let body = self.data.get(from..(from + size).min(self.data.len()))?;
        self.at = from + size;
        Some((kind, body))
    }
}

struct Pieces<'a> {
    parts: Vec<&'a [u8]>,
    part: usize,
    at: usize,
}

impl Pieces<'_> {
    fn settle(&mut self) {
        while self.part < self.parts.len() && self.at >= self.parts[self.part].len() {
            self.part += 1;
            self.at = 0;
        }
    }

    fn byte(&mut self) -> Option<u8> {
        self.settle();
        let byte = *self.parts.get(self.part)?.get(self.at)?;
        self.at += 1;
        Some(byte)
    }

    fn number(&mut self, size: usize) -> Option<usize> {
        let mut value = 0;
        for shift in 0..size {
            value |= usize::from(self.byte()?) << (8 * shift);
        }
        Some(value)
    }

    fn skip(&mut self, mut count: usize) {
        while count > 0 {
            self.settle();
            let Some(part) = self.parts.get(self.part) else {
                return;
            };
            let step = count.min(part.len() - self.at);
            self.at += step;
            count -= step;
        }
    }

    fn letters(&mut self, count: usize, mut broad: bool) -> Option<String> {
        let mut units: Vec<u16> = Vec::with_capacity(count.min(1 << 16));
        while units.len() < count {
            if self.at >= self.parts.get(self.part)?.len() {
                self.settle();
                broad = self.byte()? & 1 != 0;
            }
            units.push(if broad {
                self.number(2)? as u16
            } else {
                u16::from(self.byte()?)
            });
        }
        Some(String::from_utf16_lossy(&units))
    }

    fn string(&mut self, fonts: &[Style]) -> Option<Rich> {
        let count = self.number(2)?;
        let flags = self.byte()?;
        let runs = if flags & 8 != 0 { self.number(2)? } else { 0 };
        let extra = if flags & 4 != 0 { self.number(4)? } else { 0 };
        let text = self.letters(count, flags & 1 != 0)?;
        let mut starts = Vec::new();
        for _ in 0..runs {
            starts.push((self.number(2)?, fonted(self.number(2)?)));
        }
        self.skip(extra);
        Some(runs_of(&text, &starts, fonts))
    }
}

struct Codes {
    late: bool,
    page: u32,
}

impl Codes {
    fn narrow(&self, data: &[u8]) -> String {
        charset::page(self.page).decode(data).0.into_owned()
    }

    fn string(&self, data: &[u8], at: usize, long: bool) -> Option<String> {
        let (count, from) = if long {
            (usize::from(half(data, at)?), at + 2)
        } else {
            (usize::from(*data.get(at)?), at + 1)
        };
        if !self.late {
            return Some(self.narrow(data.get(from..(from + count).min(data.len()))?));
        }
        let broad = data.get(from)? & 1 != 0;
        let from = from + 1;
        Some(if broad {
            wide(data.get(from..(from + 2 * count).min(data.len()))?)
        } else {
            data.get(from..(from + count).min(data.len()))?
                .iter()
                .map(|b| char::from(*b))
                .collect()
        })
    }
}

fn fonted(font: usize) -> usize {
    if font >= 4 { font - 1 } else { font }
}

#[derive(Default)]
struct Plot {
    last: String,
    title: String,
    names: Vec<String>,
    linked: u8,
    texted: bool,
    kind: u16,
    labels: Vec<(usize, String)>,
    columns: Vec<HashMap<usize, String>>,
}

impl Plot {
    fn take(&mut self, kind: u16, body: &[u8], codes: &Codes) {
        let place = || {
            let side = |at: usize| half(body, at).map(usize::from);
            Some((side(0)?, side(2)?))
        };
        match kind {
            0x1003 => {
                self.names.push(String::new());
                self.texted = false;
            }
            0x1025 => {
                self.texted = true;
                self.last.clear();
            }
            0x1051 => self.linked = body.first().copied().unwrap_or(0),
            0x100d => {
                let text = codes.string(body, 2, false).unwrap_or_default();
                let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
                if self.texted {
                    self.last = text;
                } else if self.linked == 0
                    && let Some(name) = self.names.last_mut()
                {
                    *name = text;
                }
            }
            0x1027 if half(body, 0) == Some(1) => self.title = std::mem::take(&mut self.last),
            0x1065 => self.kind = half(body, 0).unwrap_or(0),
            0x0203 | 0x0204 => {
                let Some((row, col)) = place() else {
                    return;
                };
                let text = if kind == 0x0203 {
                    double(body, 6).map(general)
                } else {
                    codes.string(body, 6, true)
                };
                let Some(text) = text.filter(|_| row < 5000 && col < 256) else {
                    return;
                };
                if self.kind == 2 {
                    if col == 0 {
                        self.labels.push((row, text));
                    }
                } else if self.kind == 1 {
                    if self.columns.len() <= col {
                        self.columns.resize(col + 1, HashMap::new());
                    }
                    self.columns[col].insert(row, text);
                }
            }
            _ => {}
        }
    }

    fn drawn(mut self) -> Option<drawing::Chart> {
        self.names.resize(self.columns.len(), String::new());
        drawing::plotted(self.title, &self.names, self.labels, &self.columns)
    }
}

fn target(body: &[u8]) -> Option<(Reach, String)> {
    let side = |at: usize| half(body, at).map(u32::from);
    let reach = Reach {
        top: side(0)?,
        bottom: side(2)?,
        left: side(4)?,
        right: side(6)?,
    };
    let flags = word(body, 28)?;
    let mut at = 32;
    for bit in [0x10, 0x80] {
        if flags & bit != 0 {
            at += 4 + 2 * word(body, at)? as usize;
        }
    }
    if flags & 1 == 0 || body.get(at..at + 16)? != WEB {
        return None;
    }
    let size = word(body, at + 16)? as usize;
    let text = wide(body.get(at + 20..(at + 20 + size).min(body.len()))?);
    let link = text.split('\0').next().unwrap_or_default().to_owned();
    drawing::address(&link).then(|| (reach, drawing::cleaned(&link)))
}

pub fn read(compound: &Compound) -> Result<Document> {
    let data = compound
        .stream(0, "Workbook")
        .or_else(|| compound.stream(0, "Book"))
        .context("The file holds no workbook")?;
    let mut codes = Codes {
        late: false,
        page: 1252,
    };
    let mut shelf = Shelf::default();
    let mut formats: HashMap<u32, String> = HashMap::new();
    let mut fonts: Vec<Style> = Vec::new();
    let mut raw: Vec<(u16, u16)> = Vec::new();
    let mut sheets: Vec<(usize, bool, String)> = Vec::new();
    let mut shared: Vec<&[u8]> = Vec::new();
    let mut last = 0;
    for (kind, body) in (Records { data: &data, at: 0 }) {
        match kind {
            0x0809 => {
                let version = half(body, 0).unwrap_or(0);
                ensure!(
                    matches!(version, 0x0500 | 0x0600),
                    "The workbook was written by an Excel version older than 5.0"
                );
                codes.late = version == 0x0600;
            }
            0x000a => break,
            0x002f => bail!("it is password-protected; supply an unlocked copy"),
            0x0042 => codes.page = u32::from(half(body, 0).unwrap_or(1252)),
            0x0022 => shelf.later = half(body, 0) == Some(1),
            0x0085 => {
                if matches!(body.get(5), Some(0 | 2))
                    && let (Some(from), Some(name)) = (word(body, 0), codes.string(body, 6, false))
                {
                    let hidden = body.get(4).is_some_and(|state| state & 3 != 0);
                    sheets.push((from as usize, hidden, name));
                }
            }
            0x041e => {
                if let (Some(id), Some(code)) = (half(body, 0), codes.string(body, 2, codes.late)) {
                    formats.insert(u32::from(id), code);
                }
            }
            0x0031 => {
                let flags = half(body, 2).unwrap_or(0);
                let raised = half(body, 8).unwrap_or(0);
                fonts.push(Style {
                    bold: half(body, 6).unwrap_or(400) >= 600,
                    italic: flags & 2 != 0,
                    strikeout: flags & 8 != 0,
                    superscript: raised == 1,
                    subscript: raised == 2,
                    ..Style::default()
                });
            }
            0x00e0 => raw.push((half(body, 2).unwrap_or(0), half(body, 0).unwrap_or(0))),
            0x00fc => shared.push(body),
            0x003c if last == 0x00fc => {
                shared.push(body);
                continue;
            }
            _ => {}
        }
        last = kind;
    }
    if let Some(first) = shared.first_mut() {
        let count = word(first, 4).unwrap_or(0);
        *first = first.get(8..).unwrap_or_default();
        let mut pieces = Pieces {
            parts: shared,
            part: 0,
            at: 0,
        };
        for _ in 0..count {
            let Some(text) = pieces.string(&fonts) else {
                break;
            };
            shelf.strings.push(text);
        }
    }
    let mut made: HashMap<u32, Rc<Format>> = HashMap::new();
    for (format, font) in raw {
        let id = u32::from(format);
        let code = formats
            .get(&id)
            .map(String::as_str)
            .or_else(|| builtin(id))
            .unwrap_or("General");
        shelf.looks.push(Look {
            format: made
                .entry(id)
                .or_insert_with(|| Rc::new(Format::new(code)))
                .clone(),
            plain: code.eq_ignore_ascii_case("general"),
            style: fonts
                .get(fonted(usize::from(font)))
                .cloned()
                .unwrap_or_default(),
        });
    }
    let many = sheets.len() > 1;
    let mut out = Builder::new();
    let mut source = 0;
    for (at, (from, hidden, name)) in sheets.into_iter().enumerate() {
        out.page = at as u32 + 1;
        if hidden {
            out.finding("this sheet is hidden in the workbook");
        }
        let mut sheet = self::sheet(&data, from, &codes, &shelf, &mut out);
        if sheet.entries.is_empty() && sheet.extra.is_empty() && sheet.charts.is_empty() {
            continue;
        }
        source += sheet.letters() + sheet.spoken();
        let named = many || !unnamed(&name);
        sheet.name = name;
        sheet.write(named, &mut out);
    }
    shelf.report(&mut out);
    out.source = Some(source);
    Ok(out.finish("xls"))
}

fn sheet(data: &[u8], from: usize, codes: &Codes, shelf: &Shelf, out: &mut Builder) -> Sheet {
    let mut sheet = Sheet::default();
    let mut links = Vec::new();
    let mut depth = 0;
    let mut pending: Option<(u32, u32, usize)> = None;
    let mut boxed = 0;
    let mut object = 0;
    let mut plots: Vec<Plot> = Vec::new();
    let mut plotting = false;
    let (mut unseen, mut comments) = (0, 0);
    for (kind, body) in (Records { data, at: from }) {
        match kind {
            0x0809 => {
                depth += 1;
                plotting = half(body, 2) == Some(0x20);
                if plotting {
                    plots.push(Plot::default());
                }
                continue;
            }
            0x000a => {
                depth -= 1;
                plotting = false;
                if depth <= 0 {
                    break;
                }
                continue;
            }
            _ if plotting => {
                if let Some(plot) = plots.last_mut() {
                    plot.take(kind, body, codes);
                }
                continue;
            }
            _ if depth != 1 => continue,
            _ => {}
        }
        let row = u32::from(half(body, 0).unwrap_or(0));
        let col = u32::from(half(body, 2).unwrap_or(0));
        let look = usize::from(half(body, 4).unwrap_or(0));
        let mut put = |row: u32, col: u32, look: usize, value: Option<Value>| {
            if let Some(entry) = value.and_then(|value| shelf.entry(row, col, look, value)) {
                sheet.entries.push(entry);
            }
        };
        match kind {
            0x00fd => put(
                row,
                col,
                look,
                word(body, 6).map(|at| Value::Shared(at as usize)),
            ),
            0x0204 | 0x00d6 => put(row, col, look, codes.string(body, 6, true).map(Value::Text)),
            0x0203 => put(row, col, look, double(body, 6).map(Value::Number)),
            0x027e => put(
                row,
                col,
                look,
                word(body, 6).map(|raw| Value::Number(packed(raw))),
            ),
            0x00bd => {
                let count = body.len().saturating_sub(6) / 6;
                for at in 0..count {
                    let look = usize::from(half(body, 4 + at * 6).unwrap_or(0));
                    let value = word(body, 6 + at * 6).map(|raw| Value::Number(packed(raw)));
                    put(row, col + at as u32, look, value);
                }
            }
            0x0205 => {
                let code = body.get(6).copied().unwrap_or(0);
                let value = if body.get(7) == Some(&1) {
                    Value::Text(fault(code).to_owned())
                } else {
                    Value::Flag(code != 0)
                };
                put(row, col, look, Some(value));
            }
            0x0006 => {
                if half(body, 12) == Some(0xffff) {
                    let code = body.get(8).copied().unwrap_or(0);
                    match body.get(6) {
                        Some(0) => pending = Some((row, col, look)),
                        Some(1) => put(row, col, look, Some(Value::Flag(code != 0))),
                        Some(2) => {
                            put(row, col, look, Some(Value::Text(fault(code).to_owned())));
                        }
                        _ => {}
                    }
                } else {
                    put(row, col, look, double(body, 6).map(Value::Number));
                }
            }
            0x0207 => {
                if let Some((row, col, look)) = pending.take() {
                    put(row, col, look, codes.string(body, 0, true).map(Value::Text));
                }
            }
            0x00e5 => {
                for at in 0..usize::from(half(body, 0).unwrap_or(0)) {
                    let side = |slot: usize| half(body, 2 + at * 8 + slot * 2).map(u32::from);
                    if let (Some(top), Some(bottom), Some(left), Some(right)) =
                        (side(0), side(1), side(2), side(3))
                    {
                        sheet.merges.push(Reach {
                            top,
                            left,
                            bottom,
                            right,
                        });
                    }
                }
            }
            0x01b8 => links.extend(target(body)),
            0x0208 => {
                unseen += usize::from(half(body, 12).is_some_and(|flags| flags & 0x20 != 0));
            }
            0x007d => unseen += usize::from(half(body, 8).is_some_and(|flags| flags & 1 != 0)),
            0x001c => comments += 1,
            0x005d => {
                object = half(body, 4).unwrap_or(0);
                if object == 8 && codes.late {
                    sheet.extra.push((Role::Picture, Rich::default()));
                }
            }
            0x01b6 if object == 0x19 => boxed = 0,
            0x01b6 => boxed = usize::from(half(body, 10).unwrap_or(0)),
            0x003c if boxed > 0 => {
                let mut pieces = Pieces {
                    parts: vec![body.get(1..).unwrap_or_default()],
                    part: 0,
                    at: 0,
                };
                let broad = body.first().is_some_and(|flag| flag & 1 != 0);
                if let Some(text) = pieces.letters(boxed, broad) {
                    sheet.extra.push((Role::Paragraph, Rich::plain(text)));
                }
                boxed = 0;
            }
            _ => {}
        }
    }
    if unseen > 0 {
        out.finding(format!(
            "{unseen} hidden row(s) or column(s) are included in the text"
        ));
    }
    if comments > 0 {
        out.finding(format!("{comments} comment(s) are not part of the text"));
    }
    for chart in plots.into_iter().filter_map(Plot::drawn) {
        sheet.extra.push((Role::Caption, Rich::made(chart.title)));
        if let Some(grid) = chart.grid.filter(|_| sheet.entries.is_empty()) {
            sheet.charts.push(grid);
        }
    }
    sheet.link(&links);
    sheet
}
