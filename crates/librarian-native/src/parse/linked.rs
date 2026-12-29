//! Files that only the catalog of a PDF names.
//!
//! PDFium lists the files of the name tree. PDF/A-3 also lets the entry `/AF` of
//! the catalog name a file, and some electronic invoices are found only there.
//! The objects on the way to such a file are read here from the bytes of the PDF.

use memchr::memmem::{find, find_iter, rfind};
use std::{borrow::Cow, collections::HashMap, io::Read};

/// Bytes that one stream may unpack to.
const LIMIT: u64 = 64 << 20;
const FILES: usize = 1_000;

struct Objects<'a> {
    data: &'a [u8],
    /// Where the newest state of each object begins.
    places: HashMap<u32, usize>,
    /// Objects packed into a stream, with the place of the stream.
    packed: HashMap<u32, (usize, Vec<u8>)>,
}

fn number(data: &[u8]) -> Option<(u32, &[u8])> {
    let data = data.trim_ascii_start();
    let end = data.iter().take_while(|byte| byte.is_ascii_digit()).count();
    let value = std::str::from_utf8(&data[..end]).ok()?.parse().ok()?;
    Some((value, &data[end..]))
}

/// The number of the object that `12 0 R` names, and what follows.
fn reference(data: &[u8]) -> Option<(u32, &[u8])> {
    let (object, rest) = number(data)?;
    let (_, rest) = number(rest)?;
    Some((object, rest.trim_ascii_start().strip_prefix(b"R")?))
}

/// The value of an entry of a dictionary. Entries of the dictionaries in it do
/// not count.
fn entry<'a>(object: &'a [u8], name: &[u8]) -> Option<&'a [u8]> {
    let (mut depth, mut at) = (0usize, 0);
    while at < object.len() {
        match object[at] {
            b'<' if object.get(at + 1) == Some(&b'<') => {
                depth += 1;
                at += 2;
            }
            b'>' if object.get(at + 1) == Some(&b'>') => {
                depth = depth.checked_sub(1).filter(|depth| *depth > 0)?;
                at += 2;
            }
            b'(' => at += text(&object[at..])?.1,
            b'/' => {
                let rest = &object[at + 1..];
                let ends = |byte: &u8| byte.is_ascii_whitespace() || b"/<>[]()%".contains(byte);
                let long = rest.iter().position(ends).unwrap_or(rest.len());
                if depth == 1 && rest[..long] == *name {
                    return Some(rest[long..].trim_ascii_start());
                }
                at += 1 + long;
            }
            _ => at += 1,
        }
    }
    None
}

/// A string in brackets, and how many bytes it takes.
fn text(data: &[u8]) -> Option<(Vec<u8>, usize)> {
    let (mut depth, mut at, mut found) = (0usize, 0, Vec::new());
    loop {
        match *data.get(at)? {
            b'\\' => {
                let digits = data[at + 1..].iter().take(3);
                let digits = digits
                    .take_while(|byte| (b'0'..b'8').contains(byte))
                    .count();
                if digits > 0 {
                    let octal = std::str::from_utf8(&data[at + 1..=at + digits]).ok()?;
                    found.push(u16::from_str_radix(octal, 8).ok()? as u8);
                    at += digits;
                } else {
                    found.push(*data.get(at + 1)?);
                    at += 1;
                }
            }
            b'(' => {
                if depth > 0 {
                    found.push(b'(');
                }
                depth += 1;
            }
            b')' => {
                depth -= 1;
                if depth == 0 {
                    return Some((found, at + 1));
                }
                found.push(b')');
            }
            byte => found.push(byte),
        }
        at += 1;
    }
}

/// The name of a file, written as a string in brackets or as digits.
fn name(data: &[u8]) -> Option<String> {
    let bytes = match data.first()? {
        b'(' => text(data)?.0,
        b'<' => {
            let digits = data[1..].iter().take_while(|byte| **byte != b'>');
            let digits = digits.filter_map(|byte| (*byte as char).to_digit(16));
            let digits: Vec<u8> = digits.map(|digit| digit as u8).collect();
            digits
                .chunks(2)
                .map(|pair| pair[0] << 4 | pair.get(1).unwrap_or(&0))
                .collect()
        }
        _ => return None,
    };
    Some(match bytes.strip_prefix(&[0xFE, 0xFF]) {
        Some(wide) => {
            let units = wide
                .as_chunks::<2>()
                .0
                .iter()
                .map(|pair| u16::from_be_bytes(*pair));
            String::from_utf16_lossy(&units.collect::<Vec<u16>>())
        }
        None => match std::str::from_utf8(&bytes) {
            Ok(name) => name.to_owned(),
            Err(_) => bytes.iter().map(|byte| *byte as char).collect(),
        },
    })
}

/// The bytes of a stream object, if they are packed in the usual way or not at all.
fn stream<'a>(object: &'a [u8]) -> Option<Cow<'a, [u8]>> {
    let from = find(object, b"stream")? + 6;
    let body = &object[from..];
    let body = body.strip_prefix(b"\r").unwrap_or(body);
    let body = body.strip_prefix(b"\n").unwrap_or(body);
    let filter = entry(object, b"Filter").unwrap_or_default();
    let filter = filter
        .strip_prefix(b"[")
        .unwrap_or(filter)
        .trim_ascii_start();
    if filter.starts_with(b"/FlateDecode") && entry(object, b"DecodeParms").is_none() {
        let mut found = Vec::new();
        let mut reader = flate2::read::ZlibDecoder::new(body).take(LIMIT);
        // What could be unpacked before a fault is kept.
        let _ = reader.read_to_end(&mut found);
        return (!found.is_empty()).then_some(Cow::Owned(found));
    }
    if filter.starts_with(b"/") {
        return None;
    }
    let long = entry(object, b"Length").filter(|length| reference(length).is_none());
    let end = match long.and_then(number) {
        Some((length, _)) if length as usize <= body.len() => length as usize,
        _ => {
            let end = find(body, b"endstream")?;
            let body = &body[..end];
            let body = body.strip_suffix(b"\n").unwrap_or(body);
            body.strip_suffix(b"\r").unwrap_or(body).len()
        }
    };
    Some(Cow::Borrowed(&body[..end]))
}

impl<'a> Objects<'a> {
    fn of(data: &'a [u8]) -> Self {
        let mut places = HashMap::new();
        let mut holders = Vec::new();
        for at in find_iter(data, b" obj") {
            let back = |from: usize| {
                let digits = data[..from].iter().rev();
                from - digits.take_while(|byte| byte.is_ascii_digit()).count()
            };
            let version = back(at);
            let Some(blank) = version.checked_sub(1).filter(|_| version < at) else {
                continue;
            };
            let Some((object, _)) = number(&data[back(blank)..blank]) else {
                continue;
            };
            // Later states of a file stand behind the earlier ones.
            places.insert(object, at + 4);
            let head = &data[at + 4..data.len().min(at + 260)];
            if find(head, b"/ObjStm").is_some() {
                holders.push(at + 4);
            }
        }
        let mut objects = Objects {
            data,
            places,
            packed: HashMap::new(),
        };
        for holder in holders {
            objects.unpack(holder);
        }
        objects
    }

    fn unpack(&mut self, holder: usize) -> Option<()> {
        let object = &self.data[holder..];
        let count = number(entry(object, b"N")?)?.0;
        let first = number(entry(object, b"First")?)?.0 as usize;
        let all = stream(object)?;
        let mut head = all.get(..first)?;
        let mut starts = Vec::new();
        for _ in 0..count {
            let (object, rest) = number(head)?;
            let (at, rest) = number(rest)?;
            starts.push((object, first + at as usize));
            head = rest;
        }
        for (index, (object, from)) in starts.iter().enumerate() {
            let to = starts.get(index + 1).map_or(all.len(), |(_, next)| *next);
            if let Some(body) = all.get(*from..to) {
                self.packed.insert(*object, (holder, body.to_vec()));
            }
        }
        Some(())
    }

    fn get(&self, object: u32) -> Option<&[u8]> {
        let plain = self.places.get(&object).copied();
        match self.packed.get(&object) {
            Some((holder, body)) if plain.is_none_or(|plain| plain < *holder) => Some(body),
            _ => self.data.get(plain?..),
        }
    }

    /// The value itself where an entry names another object.
    fn value<'b>(&'b self, value: &'b [u8]) -> Option<&'b [u8]> {
        match reference(value) {
            Some((object, _)) => self.get(object).map(<[u8]>::trim_ascii_start),
            None => Some(value),
        }
    }
}

/// The files that the catalog names, each with its content where it can be read.
/// A locked file has none.
pub(super) fn files(data: &[u8]) -> Vec<(String, Option<Vec<u8>>)> {
    let marks = |wanted: &[u8]| find(data, wanted).is_some();
    if !(marks(b"/AF") || marks(b"/ObjStm")) || marks(b"/Encrypt") {
        return Vec::new();
    }
    let objects = Objects::of(data);
    let read = || -> Option<Vec<(String, Option<Vec<u8>>)>> {
        let root = rfind(data, b"/Root")? + 5;
        let catalog = objects.get(reference(&data[root..])?.0)?;
        let named = objects.value(entry(catalog, b"AF")?)?;
        let mut rest = named.strip_prefix(b"[").unwrap_or(named);
        let mut found = Vec::new();
        while let Some((object, more)) = reference(rest).filter(|_| found.len() < FILES) {
            rest = more;
            let file = || -> Option<(String, Option<Vec<u8>>)> {
                let spec = objects.get(object)?;
                let holds = objects.value(entry(spec, b"EF")?)?;
                let title = entry(spec, b"UF").or(entry(spec, b"F"));
                let title = title.and_then(|title| name(objects.value(title)?));
                let content = entry(holds, b"F").or(entry(holds, b"UF"))?;
                let content = objects.value(content).and_then(stream);
                Some((title.unwrap_or_default(), content.map(Cow::into_owned)))
            };
            found.extend(file());
        }
        Some(found)
    };
    read().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn the_newest_state_of_a_file_that_the_catalog_names_is_read() {
        let pack = |data: &[u8]| {
            let mut out = flate2::write::ZlibEncoder::new(Vec::new(), Default::default());
            out.write_all(data).unwrap();
            out.finish().unwrap()
        };
        let object = |head: String, body: &[u8]| {
            [
                head.as_bytes(),
                b"stream\r\n",
                body,
                b"\r\nendstream\nendobj\n",
            ]
            .concat()
        };
        let specs = b"5 0 6 74 <</F(a \\(1\\).xml)/UF<FEFF00E9002E0078006D006C>/EF<</F 7 0 R/UF 7 0 R>>    >> [4 0 R 5 0 R]";
        let specs = &specs[..];
        let first = find(specs, b"<<").unwrap();
        let one = pack(b"<one/>");
        let second = find(&specs[first..], b"[4").unwrap();
        let specs = String::from_utf8_lossy(specs).replace("6 74", &format!("6 {second}"));
        let mut data =
            b"%PDF-1.7\n1 0 obj <</Pages 2 0 R/Names<</AF 9 0 R>>/AF 6 0 R>> endobj\n".to_vec();
        data.extend(b"4 0 obj <</F(plain.xml)/EF<</F 8 0 R>>>> endobj\n");
        data.extend(object("8 0 obj <</Length 5>>".into(), b"<old>"));
        data.extend(object(
            "7 0 obj <</Filter[/FlateDecode]/Length 10 0 R>>".into(),
            &one,
        ));
        let packed = pack(specs.as_bytes());
        let head = format!("3 0 obj <</Type/ObjStm/N 2/First {first}/Filter/FlateDecode>>");
        data.extend(object(head, &packed));
        data.extend(b"trailer <</Root 1 0 R>>\n%%EOF\n");
        data.extend(object("8 0 obj <</Length 6>>".into(), b"<new/>"));
        data.extend(b"trailer <</Root 1 0 R>>\n%%EOF\n");
        let expected = [("plain.xml", "<new/>"), ("é.xml", "<one/>")];
        let expected = expected.map(|(name, text)| (name.to_owned(), Some(text.into())));
        assert_eq!(files(&data), expected);
        data.extend(b"/Encrypt 11 0 R");
        assert!(files(&data).is_empty());
    }
}
