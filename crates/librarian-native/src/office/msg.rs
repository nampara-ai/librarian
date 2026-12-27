use super::{
    charset,
    compound::{Compound, word},
    enclosed,
    mail::{self, Attached, Letter},
    rtf::sheeted,
};
use crate::parse::Attach;
use anyhow::{Result, ensure};
use std::collections::HashMap;

const NESTING: u32 = 8;
const BODY: usize = 256 << 20;
const PRIMED: &[u8] = b"{\\rtf1\\ansi\\mac\\deff0\\deftab720{\\fonttbl;}{\\f0\\fnil \\froman \\fswiss \\fmodern \\fscript \\fdecor MS Sans SerifSymbolArialTimes New RomanCourier{\\colortbl\\red0\\green0\\blue0\r\n\\par \\pard\\plain\\f0\\fs20\\b\\i\\u\\tab\\tx";

struct Shelf<'a> {
    compound: &'a Compound,
    storage: usize,
    streams: HashMap<u32, String>,
    fixed: HashMap<u32, u64>,
    page: Option<u32>,
}

impl<'a> Shelf<'a> {
    fn open(compound: &'a Compound, storage: usize, lead: usize, page: Option<u32>) -> Self {
        let streams = compound
            .streams(storage)
            .into_iter()
            .filter_map(|name| {
                let tag = name.to_ascii_lowercase();
                let tag = tag.strip_prefix("__substg1.0_")?.get(..8)?;
                Some((u32::from_str_radix(tag, 16).ok()?, name))
            })
            .collect();
        let mut fixed = HashMap::new();
        let data = compound
            .stream(storage, "__properties_version1.0")
            .unwrap_or_default();
        for entry in data.get(lead..).unwrap_or_default().chunks_exact(16) {
            let tag = word(entry, 0).unwrap_or(0);
            let value = u64::from(word(entry, 8).unwrap_or(0))
                | u64::from(word(entry, 12).unwrap_or(0)) << 32;
            fixed.insert(tag, value);
        }
        let page = [0x3ffd_0003, 0x3fde_0003]
            .iter()
            .find_map(|tag| fixed.get(tag))
            .map(|page| *page as u32)
            .or(page);
        Self {
            compound,
            storage,
            streams,
            fixed,
            page,
        }
    }

    fn data(&self, id: u32, kind: u32) -> Option<Vec<u8>> {
        let name = self.streams.get(&(id << 16 | kind))?;
        self.compound.stream(self.storage, name)
    }

    fn text(&self, id: u32) -> Option<String> {
        let text = if let Some(data) = self.data(id, 0x1f) {
            let units: Vec<u16> = data
                .chunks_exact(2)
                .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
                .collect();
            String::from_utf16_lossy(&units)
        } else {
            let data = self.data(id, 0x1e)?;
            let encoding = charset::page(self.page.unwrap_or(1252));
            encoding.decode_without_bom_handling(&data).0.into_owned()
        };
        let text = text.trim_end_matches('\0').to_owned();
        (!text.trim().is_empty()).then_some(text)
    }

    fn line(&self, id: u32) -> Option<String> {
        self.text(id)
            .map(|text| text.split_whitespace().collect::<Vec<_>>().join(" "))
    }

    fn number(&self, id: u32) -> Option<u32> {
        self.fixed.get(&(id << 16 | 3)).map(|value| *value as u32)
    }

    fn moment(&self, id: u32) -> Option<String> {
        self.fixed
            .get(&(id << 16 | 0x40))
            .filter(|time| **time > 0)
            .map(|time| dated(*time))
    }
}

fn dated(time: u64) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    const DAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
    let seconds = time / 10_000_000;
    let (days, rest) = (seconds / 86_400, seconds % 86_400);
    let shifted = days + 584_694;
    let era = shifted / 146_097;
    let of_era = shifted % 146_097;
    let year = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year + year / 4 - year / 100);
    let place = (5 * of_year + 2) / 153;
    let day = of_year - (153 * place + 2) / 5 + 1;
    let month = (place + 2) % 12;
    let year = era * 400 + year + u64::from(month < 2);
    format!(
        "{}, {day} {} {year} {:02}:{:02}:{:02} +0000",
        DAYS[(days % 7) as usize],
        MONTHS[month as usize],
        rest / 3600,
        rest / 60 % 60,
        rest % 60
    )
}

fn unpacked(data: &[u8]) -> Option<Vec<u8>> {
    let size = word(data, 4)? as usize;
    let kind = word(data, 8)?;
    let body = data.get(16..)?;
    if kind == 0x414c_454d {
        return Some(body.get(..size.min(body.len()))?.to_vec());
    }
    if kind != 0x7546_5a4c || size > BODY {
        return None;
    }
    let mut window = [0u8; 4096];
    window[..PRIMED.len()].copy_from_slice(PRIMED);
    let mut at = PRIMED.len();
    let mut out = Vec::with_capacity(size);
    let mut input = body.iter().copied();
    'whole: while let Some(control) = input.next() {
        for bit in 0..8 {
            if control >> bit & 1 == 0 {
                let Some(byte) = input.next() else {
                    break 'whole;
                };
                out.push(byte);
                window[at] = byte;
                at = (at + 1) % 4096;
                continue;
            }
            let (Some(high), Some(low)) = (input.next(), input.next()) else {
                break 'whole;
            };
            let place = usize::from(high) << 4 | usize::from(low) >> 4;
            let count = usize::from(low & 15) + 2;
            if place == at || out.len() > BODY {
                break 'whole;
            }
            for step in 0..count {
                let byte = window[(place + step) % 4096];
                out.push(byte);
                window[at] = byte;
                at = (at + 1) % 4096;
            }
        }
    }
    out.truncate(size);
    Some(out)
}

fn web(rtf: &[u8]) -> Option<String> {
    let head = rtf.get(..rtf.len().min(400))?;
    if !head.windows(9).any(|part| part == b"\\fromhtml") {
        return None;
    }
    #[derive(Clone, Copy)]
    struct State {
        silent: bool,
        skipped: bool,
        tagged: bool,
        page: u32,
        width: usize,
    }
    let mut usual = 1252;
    let mut fonts: HashMap<i32, u32> = HashMap::new();
    let mut defining = None;
    let mut out = String::new();
    let mut bytes: Vec<u8> = Vec::new();
    let mut state = State {
        silent: false,
        skipped: false,
        tagged: false,
        page: 0,
        width: 1,
    };
    let mut stack = Vec::new();
    let mut drop = 0usize;
    let mut wide: Option<u16> = None;
    let mut at = 0;
    let mut starred = false;
    let flush = |bytes: &mut Vec<u8>, out: &mut String, page: u32| {
        if !bytes.is_empty() {
            out.push_str(&charset::page(page).decode_without_bom_handling(bytes).0);
            bytes.clear();
        }
    };
    while at < rtf.len() {
        let page = if state.page == 0 { usual } else { state.page };
        let shown = !state.skipped && (state.tagged || !state.silent);
        match rtf[at] {
            b'{' => {
                flush(&mut bytes, &mut out, page);
                stack.push(state);
                at += 1;
                drop = 0;
            }
            b'}' => {
                flush(&mut bytes, &mut out, page);
                state = stack.pop()?;
                at += 1;
                drop = 0;
            }
            b'\r' | b'\n' => at += 1,
            b'\\' => {
                at += 1;
                let sign = *rtf.get(at)?;
                if !sign.is_ascii_alphabetic() {
                    at += 1;
                    let byte = match sign {
                        b'\'' => {
                            let code = rtf
                                .get(at..at + 2)
                                .and_then(|pair| std::str::from_utf8(pair).ok())
                                .and_then(|pair| u8::from_str_radix(pair, 16).ok());
                            at += 2;
                            code
                        }
                        b'\\' | b'{' | b'}' => Some(sign),
                        b'*' => {
                            starred = true;
                            None
                        }
                        b'~' => Some(b' '),
                        b'_' => Some(b'-'),
                        _ => None,
                    };
                    if let Some(byte) = byte {
                        if drop > 0 {
                            drop -= 1;
                        } else if shown {
                            bytes.push(byte);
                        }
                    }
                    continue;
                }
                let from = at;
                while rtf.get(at).is_some_and(u8::is_ascii_alphabetic) {
                    at += 1;
                }
                let name = std::str::from_utf8(&rtf[from..at]).ok()?;
                let digits = at;
                if rtf.get(at) == Some(&b'-') {
                    at += 1;
                }
                while rtf.get(at).is_some_and(u8::is_ascii_digit) {
                    at += 1;
                }
                let number: Option<i32> = std::str::from_utf8(&rtf[digits..at])
                    .ok()
                    .and_then(|text| text.parse().ok());
                if rtf.get(at) == Some(&b' ') {
                    at += 1;
                }
                let star = std::mem::take(&mut starred);
                match name {
                    "htmltag" => state.tagged = true,
                    "htmlrtf" => {
                        flush(&mut bytes, &mut out, page);
                        state.silent = number != Some(0);
                    }
                    "fonttbl" | "colortbl" | "stylesheet" | "info" | "pict" => state.skipped = true,
                    "ansicpg" => usual = number.unwrap_or(1252) as u32,
                    "f" if state.skipped => defining = number,
                    "fcharset" => {
                        if let (Some(font), Some(set)) = (defining, number) {
                            fonts.insert(font, sheeted(set).unwrap_or(0));
                        }
                    }
                    "f" => {
                        flush(&mut bytes, &mut out, page);
                        state.page = number
                            .and_then(|font| fonts.get(&font))
                            .copied()
                            .unwrap_or(0);
                    }
                    "uc" => state.width = number.unwrap_or(1).max(0) as usize,
                    "u" => {
                        flush(&mut bytes, &mut out, page);
                        let unit = number.unwrap_or(0) as i16 as u16;
                        if shown {
                            match (wide.take(), unit) {
                                (_, 0xd800..=0xdbff) => wide = Some(unit),
                                (Some(high), 0xdc00..=0xdfff) => {
                                    out.push_str(&String::from_utf16_lossy(&[high, unit]));
                                }
                                _ => out.push_str(&String::from_utf16_lossy(&[unit])),
                            }
                        }
                        drop = state.width;
                    }
                    _ if star && !state.tagged => state.skipped = true,
                    "par" | "line" if shown => bytes.extend(b"\r\n"),
                    "tab" if shown => bytes.push(b'\t'),
                    "lquote" if shown => bytes.extend("&lsquo;".bytes()),
                    "rquote" if shown => bytes.extend("&rsquo;".bytes()),
                    "ldblquote" if shown => bytes.extend("&ldquo;".bytes()),
                    "rdblquote" if shown => bytes.extend("&rdquo;".bytes()),
                    "bullet" if shown => bytes.extend("&bull;".bytes()),
                    "endash" if shown => bytes.extend("&ndash;".bytes()),
                    "emdash" if shown => bytes.extend("&mdash;".bytes()),
                    _ => {}
                }
            }
            byte => {
                at += 1;
                if drop > 0 {
                    drop -= 1;
                } else if shown {
                    bytes.push(byte);
                }
            }
        }
    }
    Some(out)
}

fn person(name: Option<String>, address: Option<String>) -> Option<String> {
    let address = address.filter(|address| address.contains('@'));
    match (name, address) {
        (Some(name), Some(address)) if name != address && !name.contains(&address) => {
            Some(format!("{name} <{address}>"))
        }
        (None, Some(address)) => Some(address),
        (name, _) => name,
    }
}

pub fn styled(letter: &mut Letter, packed: Option<Vec<u8>>, native: bool) {
    let Some(rtf) = packed.and_then(|data| unpacked(&data)) else {
        return;
    };
    letter.html = web(&rtf);
    let native = native || letter.plain.is_none();
    let texted = rtf.windows(9).take(400).any(|part| part == b"\\fromtext");
    if letter.html.is_none() && native && !texted {
        letter.rtf = Some(rtf);
    }
}

fn letter(compound: &Compound, storage: usize, lead: usize, depth: u32) -> Letter {
    let shelf = Shelf::open(compound, storage, lead, None);
    let mut letter = Letter {
        subject: shelf.line(0x37).unwrap_or_default(),
        ..Letter::default()
    };
    let headers = shelf.text(0x7d).unwrap_or_default();
    let mut people: [Vec<String>; 3] = Default::default();
    let mut storages = compound.storages(storage);
    storages.sort();
    for (name, at) in &storages {
        if name.starts_with("__recip_version1.0_") {
            let own = Shelf::open(compound, *at, 8, shelf.page);
            let address = own.line(0x39fe).or_else(|| own.line(0x3003));
            let kind = own.number(0xc15).unwrap_or(1) & 0xf;
            if let Some(person) = person(own.line(0x3001), address) {
                people[(kind.clamp(1, 3) - 1) as usize].push(person);
            }
        }
    }
    let from = person(
        shelf.line(0xc1a).or_else(|| shelf.line(0x42)),
        shelf
            .line(0x5d01)
            .or_else(|| shelf.line(0x5d02))
            .or_else(|| shelf.line(0xc1f))
            .or_else(|| shelf.line(0x65)),
    );
    let date = mail::field(&headers, "date")
        .or_else(|| shelf.moment(0x39))
        .or_else(|| shelf.moment(0xe06));
    let [to, copied, blind] = people.map(|list| (!list.is_empty()).then(|| list.join("; ")));
    let fields = [
        ("From", from),
        ("To", to.or_else(|| shelf.line(0xe04))),
        ("Cc", copied.or_else(|| shelf.line(0xe03))),
        ("Bcc", blind.or_else(|| shelf.line(0xe02))),
        ("Date", date),
        ("Start", shelf.moment(0x60)),
        ("End", shelf.moment(0x61)),
    ];
    let class = shelf.line(0x1a).unwrap_or_default().to_lowercase();
    letter.fields.extend(
        fields
            .into_iter()
            .filter_map(|(label, value)| Some((label, value?))),
    );
    if class.starts_with("ipm.contact") {
        for (label, id) in [
            ("Name", 0x3001),
            ("Company", 0x3a16),
            ("Title", 0x3a17),
            ("Department", 0x3a18),
            ("Business phone", 0x3a08),
            ("Mobile phone", 0x3a1c),
            ("Home phone", 0x3a09),
            ("Fax", 0x3a24),
            ("Address", 0x3a15),
        ] {
            if let Some(value) = shelf.line(id) {
                letter.fields.push((label, value));
            }
        }
    }
    letter.html = shelf.data(0x1013, 0x102).map_or_else(
        || shelf.text(0x1013),
        |data| {
            let label = shelf
                .number(0x3fde)
                .map(|page| charset::page(page).name().to_owned());
            Some(charset::text(&data, label.as_deref()))
        },
    );
    letter.plain = shelf.text(0x1000);
    if letter.html.is_none() {
        let native = shelf.number(0x1016) == Some(2);
        styled(&mut letter, shelf.data(0x1009, 0x102), native);
    }
    for (name, at) in &storages {
        if !name.starts_with("__attach_version1.0_") {
            continue;
        }
        let own = Shelf::open(compound, *at, 8, shelf.page);
        let inner = compound
            .storages(*at)
            .into_iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("__substg1.0_3701000D"));
        let called = own
            .line(0x3707)
            .or_else(|| own.line(0x3704))
            .or_else(|| own.line(0x3001));
        if let Some((_, inner)) = inner.as_ref().filter(|_| depth < NESTING) {
            let inner = *inner;
            let message = Shelf::open(compound, inner, 24, None);
            if message.streams.keys().any(|tag| tag >> 16 == 0x1a) {
                letter
                    .inner
                    .push(self::letter(compound, inner, 24, depth + 1));
                continue;
            }
        }
        let kind = own.line(0x370e).unwrap_or_default();
        let shown = own.line(0x3712).is_some()
            && (kind.starts_with("image/")
                || called.as_ref().is_some_and(|name| {
                    let name = name.to_lowercase();
                    [".png", ".jpg", ".jpeg", ".gif", ".bmp"]
                        .iter()
                        .any(|end| name.ends_with(end))
                }))
            && letter.html.is_some();
        if shown {
            continue;
        }
        let object = inner.and_then(|(_, inner)| {
            enclosed::held(compound, inner, called.as_deref().unwrap_or("object"))
        });
        letter.attached.push(match object {
            Some(object) => Attached {
                name: Some(object.name),
                kind: String::new(),
                data: Some(object.data),
            },
            None => Attached {
                name: called,
                kind: "unnamed attachment".to_owned(),
                data: own.data(0x3701, 0x102),
            },
        });
    }
    letter
}

pub fn read(
    compound: &Compound,
    attach: Option<Attach<'_>>,
) -> Result<librarian_core::layout::Document> {
    let letter = letter(compound, 0, 32, 0);
    ensure!(
        !letter.fields.is_empty() || !letter.subject.is_empty() || letter.plain.is_some(),
        "The file holds no message"
    );
    mail::finished(letter, "msg", attach)
}
