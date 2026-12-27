use super::{
    charset,
    compound::{Compound, half, is, wide, word},
    enclosed,
    mail::{Attached, Letter, NESTING},
    msg,
};
use std::collections::HashMap;

const MARK: u32 = 0x223e_9f78;
const NEW: u32 = 0x0006_9002;
const TITLE: u32 = 0x0001_8010;
const DATA: u32 = 0x0006_800f;
const DETAILS: u32 = 0x0006_9005;
const BODY: u32 = 0x0002_800c;
const MESSAGE: u32 = 0x0006_9003;
const PAGE: u32 = 0x0006_9007;

#[derive(Default)]
struct Details {
    page: u32,
    held: HashMap<u32, Vec<u8>>,
}

#[derive(Default)]
struct Pending {
    title: Option<Vec<u8>>,
    data: Option<Vec<u8>>,
    details: Details,
}

pub fn letter(data: &[u8], depth: u32) -> Option<Letter> {
    if word(data, 0)? != MARK || depth > NESTING {
        return None;
    }
    let mut page = 1252;
    let mut body = None;
    let mut message = Details::default();
    let mut files: Vec<Pending> = Vec::new();
    let mut at = 6;
    while let (Some(id), Some(size)) = (word(data, at + 1), word(data, at + 5)) {
        let from = at + 9;
        let Some(value) = from
            .checked_add(size as usize)
            .and_then(|to| data.get(from..to))
        else {
            break;
        };
        at = from + value.len() + 2;
        if files.is_empty() && matches!(id, TITLE | DATA | DETAILS) || id == NEW {
            files.push(Pending::default());
        }
        let last = files.last_mut();
        match (id, last) {
            (PAGE, _) => page = word(value, 0).unwrap_or(page),
            (BODY, _) => body = Some(value),
            (MESSAGE, _) => message = Details::read(value, page),
            (TITLE, Some(file)) => file.title = Some(value.to_vec()),
            (DATA, Some(file)) => file.data = Some(value.to_vec()),
            (DETAILS, Some(file)) => file.details = Details::read(value, page),
            _ => {}
        }
    }
    let mut letter = Letter {
        subject: message.text(0x37).unwrap_or_default(),
        plain: message
            .text(0x1000)
            .or_else(|| body.and_then(|body| shown(body, page))),
        ..Letter::default()
    };
    let mut binary = |id: u32| message.held.remove(&(id << 16 | 0x102));
    letter.html = binary(0x1013).map(|data| charset::text(&data, None));
    if letter.html.is_none() {
        msg::styled(&mut letter, binary(0x1009), false);
    }
    for file in files {
        file.placed(&mut letter, page, depth);
    }
    Some(letter)
}

fn shown(data: &[u8], page: u32) -> Option<String> {
    let text = charset::page(page).decode_without_bom_handling(data).0;
    let text = text.split('\0').next().unwrap_or_default().trim();
    (!text.is_empty()).then(|| text.to_owned())
}

impl Pending {
    fn placed(mut self, letter: &mut Letter, page: u32, depth: u32) {
        let details = &self.details;
        let name = [0x3707, 0x3704]
            .into_iter()
            .find_map(|id| details.text(id))
            .or_else(|| self.title.as_deref().and_then(|title| shown(title, page)))
            .or_else(|| details.text(0x3001));
        let mut data = self.data.take();
        if let Some(object) = self.details.held.get(&0x3701_000d) {
            let object = object.get(16..).unwrap_or_default();
            if let Some(inner) = self::letter(object, depth + 1) {
                letter.inner.push(inner);
                return;
            }
            if is(object)
                && let Ok(compound) = Compound::new(object.to_vec())
                && let Some(found) =
                    enclosed::held(&compound, 0, name.as_deref().unwrap_or("object"))
            {
                letter.attached.push(Attached {
                    name: Some(found.name),
                    kind: String::new(),
                    data: Some(found.data),
                });
                return;
            }
        }
        data = data.or_else(|| self.details.held.remove(&0x3701_0102));
        letter.attached.push(Attached {
            name,
            kind: "unnamed attachment".to_owned(),
            data,
        });
    }
}

impl Details {
    fn read(data: &[u8], page: u32) -> Self {
        let mut held = HashMap::new();
        let mut at = 4;
        for _ in 0..word(data, 0).unwrap_or(0) {
            let Some((tag, value)) = property(data, &mut at) else {
                break;
            };
            held.entry(tag).or_insert(value);
        }
        Self { page, held }
    }

    fn text(&self, id: u32) -> Option<String> {
        if let Some(data) = self.held.get(&(id << 16 | 0x1f)) {
            let text = wide(data);
            let text = text.trim_end_matches('\0').trim();
            return (!text.is_empty()).then(|| text.to_owned());
        }
        shown(self.held.get(&(id << 16 | 0x1e))?, self.page)
    }
}

fn property(data: &[u8], at: &mut usize) -> Option<(u32, Vec<u8>)> {
    let mut next = |size: usize| {
        let from = *at;
        let piece = data.get(from..from.checked_add(size)?)?;
        *at = (from + size).next_multiple_of(4).min(data.len());
        Some(piece)
    };
    let head = next(4)?;
    let (kind, id) = (half(head, 0)?, half(head, 2)?);
    if id >= 0x8000 {
        next(16)?;
        let named = word(next(4)?, 0)? == 1;
        let value = word(next(4)?, 0)?;
        if named {
            next(value as usize)?;
        }
    }
    let base = kind & 0x0fff;
    let width = match base {
        1..=4 | 0xa | 0xb => 4,
        5..=7 | 0x14 | 0x40 => 8,
        0x48 => 16,
        0xd | 0x1e | 0x1f | 0x102 => 0,
        _ => return None,
    };
    let count = if width == 0 || kind & 0x1000 != 0 {
        word(next(4)?, 0)?
    } else {
        1
    };
    let mut value = None;
    for _ in 0..count {
        let size = if width == 0 {
            word(next(4)?, 0)? as usize
        } else {
            width
        };
        let piece = next(size)?;
        value.get_or_insert_with(|| piece.to_vec());
    }
    let tag = u32::from(id) << 16 | u32::from(base);
    Some((tag, value.unwrap_or_default()))
}
