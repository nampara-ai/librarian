use super::{
    build::{Builder, Style},
    compound::{double, half, wide, word},
    drawing,
    format::{Format, builtin},
    package::Package,
    sheet::{Look, Reach, Sheet, Shelf, Value, runs, unnamed},
};
use anyhow::{Context, Result};
use librarian_core::layout::Document;
use std::{collections::HashMap, rc::Rc};

pub fn fault(code: u8) -> &'static str {
    match code {
        0x00 => "#NULL!",
        0x07 => "#DIV/0!",
        0x0f => "#VALUE!",
        0x17 => "#REF!",
        0x1d => "#NAME?",
        0x24 => "#NUM!",
        0x2a => "#N/A",
        _ => "#ERROR!",
    }
}

pub fn packed(raw: u32) -> f64 {
    let value = if raw & 2 != 0 {
        f64::from(raw as i32 >> 2)
    } else {
        f64::from_bits(u64::from(raw & !3) << 32)
    };
    if raw & 1 != 0 { value / 100.0 } else { value }
}

fn records(data: &[u8], mut each: impl FnMut(u32, &[u8])) {
    let mut at = 0;
    while at < data.len() {
        let mut kind = u32::from(data[at]);
        at += 1;
        if kind & 0x80 != 0 {
            let Some(high) = data.get(at) else {
                return;
            };
            kind = kind & 0x7f | u32::from(high & 0x7f) << 7;
            at += 1;
        }
        let mut size = 0usize;
        for shift in 0..4 {
            let Some(byte) = data.get(at) else {
                return;
            };
            at += 1;
            size |= usize::from(byte & 0x7f) << (7 * shift);
            if byte & 0x80 == 0 {
                break;
            }
        }
        let Some(body) = data.get(at..at + size) else {
            return;
        };
        each(kind, body);
        at += size;
    }
}

fn string(data: &[u8], at: usize) -> Option<(String, usize)> {
    let count = word(data, at)? as usize;
    if count == u32::MAX as usize {
        return Some((String::new(), at + 4));
    }
    let end = at + 4 + count.checked_mul(2)?;
    Some((wide(data.get(at + 4..end)?), end))
}

fn styles(data: &[u8]) -> (Vec<Look>, Vec<Style>) {
    let mut codes: HashMap<u32, String> = HashMap::new();
    let mut fonts: Vec<Style> = Vec::new();
    let mut looks = Vec::new();
    let mut inside = false;
    let mut raw = Vec::new();
    records(data, |kind, body| match kind {
        44 => {
            if let (Some(id), Some((code, _))) = (half(body, 0), string(body, 2)) {
                codes.insert(u32::from(id), code);
            }
        }
        43 => {
            let flags = half(body, 2).unwrap_or(0);
            let raised = half(body, 6).unwrap_or(0);
            fonts.push(Style {
                bold: half(body, 4).unwrap_or(400) >= 600,
                italic: flags & 2 != 0,
                strikeout: flags & 8 != 0,
                superscript: raised == 1,
                subscript: raised == 2,
                ..Style::default()
            });
        }
        617 => inside = true,
        618 => inside = false,
        47 if inside => raw.push((half(body, 2).unwrap_or(0), half(body, 4).unwrap_or(0))),
        _ => {}
    });
    for (format, font) in raw {
        let id = u32::from(format);
        let code = codes
            .get(&id)
            .map(String::as_str)
            .or_else(|| builtin(id))
            .unwrap_or("General");
        looks.push(Look {
            format: Rc::new(Format::new(code)),
            plain: code.eq_ignore_ascii_case("general"),
            style: fonts.get(usize::from(font)).cloned().unwrap_or_default(),
        });
    }
    (looks, fonts)
}

pub fn read(mut package: Package, main: &str) -> Result<Document> {
    let relations = package.relations(main)?;
    let data = package.bytes(main)?.context("The file holds no workbook")?;
    let part = |kind: &str| {
        relations
            .values()
            .find(|r| r.kind == kind && !r.external)
            .map(|r| r.target.clone())
    };
    let mut shelf = Shelf::default();
    let mut sheets = Vec::new();
    records(&data, |kind, body| match kind {
        153 => shelf.later = word(body, 0).unwrap_or(0) & 1 != 0,
        156 => {
            let hidden = word(body, 0).unwrap_or(0) != 0;
            if let Some((id, next)) = string(body, 8)
                && let Some((name, _)) = string(body, next)
                && let Some(target) = drawing::target(&relations, Some(&id))
            {
                sheets.push((name, hidden, target));
            }
        }
        _ => {}
    });
    let mut fonts = Vec::new();
    if let Some(name) = part("styles")
        && let Some(data) = package.bytes(&name)?
    {
        (shelf.looks, fonts) = styles(&data);
    }
    if let Some(name) = part("sharedStrings")
        && let Some(data) = package.bytes(&name)?
    {
        records(&data, |kind, body| {
            if kind == 19 {
                let (text, next) = string(body, 1).unwrap_or_default();
                let count = match body.first() {
                    Some(flags) if flags & 1 != 0 => word(body, next).unwrap_or(0) as usize,
                    _ => 0,
                };
                let starts: Vec<(usize, usize)> = body
                    .get(next + 4..)
                    .unwrap_or_default()
                    .chunks_exact(4)
                    .take(count)
                    .map(|run| {
                        let side = |at: usize| usize::from(half(run, at).unwrap_or(0));
                        (side(0), side(2))
                    })
                    .collect();
                shelf.strings.push(runs(&text, &starts, &fonts));
            }
        });
    }
    let many = sheets.len() > 1;
    let mut out = Builder::new();
    let mut source = 0;
    for (at, (name, hidden, part)) in sheets.into_iter().enumerate() {
        out.page = at as u32 + 1;
        if hidden {
            out.finding("this sheet is hidden in the workbook");
        }
        let data = package.bytes(&part);
        let Some(data) = package.attempt(&part, data) else {
            package.report(&mut out);
            continue;
        };
        let Some(data) = data else {
            out.finding("this sheet is missing from the file");
            continue;
        };
        let relations = package.related(&part);
        let mut sheet = Sheet::default();
        let mut links = Vec::new();
        let mut row = 0;
        records(&data, |kind, body| {
            let value = match kind {
                0 => {
                    row = word(body, 0).unwrap_or(0);
                    return;
                }
                176 | 494 => {
                    let side = |at: usize| word(body, at).unwrap_or(0);
                    let reach = Reach {
                        top: side(0),
                        bottom: side(4),
                        left: side(8),
                        right: side(12),
                    };
                    if kind == 176 {
                        sheet.merges.push(reach);
                    } else if let Some((id, _)) = string(body, 16)
                        && let Some(target) = drawing::link(&relations, Some(&id))
                    {
                        links.push((reach, target));
                    }
                    return;
                }
                2 => word(body, 8).map(|raw| Value::Number(packed(raw))),
                3 | 11 => body.get(8).map(|code| Value::Text(fault(*code).to_owned())),
                4 | 10 => body.get(8).map(|flag| Value::Flag(*flag != 0)),
                5 | 9 => double(body, 8).map(Value::Number),
                6 | 8 => string(body, 8).map(|(text, _)| Value::Text(text)),
                7 => word(body, 8).map(|at| Value::Shared(at as usize)),
                _ => None,
            };
            if let Some(value) = value {
                let col = word(body, 0).unwrap_or(0);
                let look = (word(body, 4).unwrap_or(0) & 0xff_ffff) as usize;
                sheet.entries.extend(shelf.entry(row, col, look, value));
            }
        });
        let comments = relations.values().filter(|r| r.kind == "comments");
        for part in comments {
            let mut count = 0;
            let data = package.bytes(&part.target);
            if let Some(data) = package.attempt(&part.target, data).flatten() {
                records(&data, |kind, _| count += usize::from(kind == 635));
            }
            if count > 0 {
                out.finding(format!("{count} comment(s) are not part of the text"));
            }
        }
        if let Some(part) = relations.values().find(|r| r.kind == "drawing") {
            sheet.drawn(&mut package, &part.target);
        }
        package.report(&mut out);
        if sheet.entries.is_empty() && sheet.extra.is_empty() && sheet.charts.is_empty() {
            continue;
        }
        sheet.link(&links);
        source += sheet.letters() + sheet.spoken();
        let named = many || !unnamed(&name);
        sheet.name = name;
        sheet.write(named, &mut out);
    }
    shelf.report(&mut out);
    out.source = Some(source);
    Ok(out.finish("xlsb"))
}
