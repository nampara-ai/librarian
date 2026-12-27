use super::{
    build::{Builder, Rich, Style, letters},
    charset, html, rtf, tnef,
};
use crate::parse::Attach;
use anyhow::Result;
use base64::Engine;
use librarian_core::layout::{Document, Role};
use std::path::Path;

pub const NESTING: u32 = 20;

pub struct Attached {
    pub name: Option<String>,
    pub kind: String,
    pub data: Option<Vec<u8>>,
}

#[derive(Default)]
pub struct Letter {
    pub subject: String,
    pub fields: Vec<(&'static str, String)>,
    pub html: Option<String>,
    pub plain: Option<String>,
    pub rtf: Option<Vec<u8>>,
    pub attached: Vec<Attached>,
    pub inner: Vec<Letter>,
}

struct Part<'a> {
    headers: Vec<(String, String)>,
    body: &'a [u8],
}

fn split(data: &[u8]) -> Part<'_> {
    let mut headers: Vec<(String, String)> = Vec::new();
    let mut at = 0;
    while at < data.len() {
        let end = data[at..]
            .iter()
            .position(|b| *b == b'\n')
            .map_or(data.len(), |end| at + end);
        let line = data[at..end].strip_suffix(b"\r").unwrap_or(&data[at..end]);
        at = (end + 1).min(data.len());
        if line.is_empty() {
            break;
        }
        let line = charset::text(line, None);
        if line.starts_with([' ', '\t']) {
            if let Some((_, value)) = headers.last_mut() {
                value.push(' ');
                value.push_str(line.trim());
            }
        } else if let Some((name, value)) = line.split_once(':') {
            headers.push((name.trim().to_ascii_lowercase(), value.trim().to_owned()));
        }
        if end == data.len() {
            break;
        }
    }
    Part {
        headers,
        body: &data[at..],
    }
}

fn quoted(data: &[u8], header: bool) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len());
    let mut at = 0;
    while at < data.len() {
        match data[at] {
            b'_' if header => {
                out.push(b' ');
                at += 1;
            }
            b'=' => {
                let code = data
                    .get(at + 1..at + 3)
                    .and_then(|code| std::str::from_utf8(code).ok())
                    .and_then(|code| u8::from_str_radix(code, 16).ok());
                if let Some(code) = code {
                    out.push(code);
                    at += 3;
                } else if data[at + 1..].starts_with(b"\r\n") {
                    at += 3;
                } else if data[at + 1..].starts_with(b"\n") {
                    at += 2;
                } else {
                    out.push(b'=');
                    at += 1;
                }
            }
            b => {
                out.push(b);
                at += 1;
            }
        }
    }
    out
}

fn based(data: &[u8]) -> Vec<u8> {
    let clean: Vec<u8> = data
        .iter()
        .copied()
        .filter(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/'))
        .collect();
    let whole = clean.len() - usize::from(clean.len() % 4 == 1);
    base64::engine::general_purpose::STANDARD_NO_PAD
        .decode(&clean[..whole])
        .or_else(|_| {
            base64::engine::general_purpose::STANDARD_NO_PAD.decode(&clean[..whole / 4 * 4])
        })
        .unwrap_or_default()
}

pub fn unfolded(value: &str) -> String {
    let mut out = String::new();
    let mut rest = value;
    let mut encoded = false;
    while let Some(at) = rest.find("=?") {
        let (before, after) = rest.split_at(at);
        let mut pieces = after[2..].splitn(3, '?');
        let word = match (pieces.next(), pieces.next(), pieces.next()) {
            (Some(label), Some(kind), Some(tail)) => tail
                .find("?=")
                .map(|end| (label, kind, &tail[..end], &tail[end + 2..])),
            _ => None,
        };
        let Some((label, kind, body, tail)) = word else {
            out.push_str(&rest[..at + 2]);
            rest = &rest[at + 2..];
            encoded = false;
            continue;
        };
        if !(encoded && before.trim().is_empty()) {
            out.push_str(before);
        }
        let data = if kind.eq_ignore_ascii_case("b") {
            based(body.as_bytes())
        } else {
            quoted(body.as_bytes(), true)
        };
        out.push_str(&charset::text(&data, label.split('*').next()));
        rest = tail;
        encoded = true;
    }
    out.push_str(rest);
    out
}

impl Part<'_> {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(own, _)| own == name)
            .map(|(_, value)| value.as_str())
    }

    fn setting(&self, header: &str, name: &str) -> Option<String> {
        let value = self.header(header)?;
        let mut continued = String::new();
        for piece in pieces(value).into_iter().skip(1) {
            let Some((key, value)) = piece.split_once('=') else {
                continue;
            };
            let key = key.trim().to_ascii_lowercase();
            let value = value.trim().trim_matches('"');
            if key == name {
                return Some(unfolded(value));
            }
            if key
                .strip_prefix(name)
                .is_some_and(|rest| rest.starts_with('*'))
            {
                let value = value.rsplit("''").next().unwrap_or(value);
                continued.push_str(value);
            }
        }
        (!continued.is_empty())
            .then(|| charset::text(&quoted(continued.replace('%', "=").as_bytes(), false), None))
    }

    fn data(&self) -> Vec<u8> {
        match self
            .header("content-transfer-encoding")
            .unwrap_or_default()
            .to_ascii_lowercase()
            .trim()
        {
            "base64" => based(self.body),
            "quoted-printable" => quoted(self.body, false),
            _ => self.body.to_vec(),
        }
    }
}

fn pieces(value: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut inside = false;
    for c in value.chars() {
        match c {
            '"' => inside = !inside,
            ';' if !inside => {
                out.push(String::new());
                continue;
            }
            _ => {}
        }
        if let Some(last) = out.last_mut() {
            last.push(c);
        }
    }
    out
}

fn sections<'a>(body: &'a [u8], boundary: &str) -> Vec<&'a [u8]> {
    let mark = format!("--{boundary}").into_bytes();
    let mut out = Vec::new();
    let mut open: Option<usize> = None;
    let mut at = 0;
    while at < body.len() {
        let end = body[at..]
            .iter()
            .position(|b| *b == b'\n')
            .map_or(body.len(), |end| at + end + 1);
        let line = &body[at..end];
        if line.starts_with(&mark) {
            if let Some(from) = open {
                let part = &body[from..at];
                let part = part.strip_suffix(b"\n").unwrap_or(part);
                out.push(part.strip_suffix(b"\r").unwrap_or(part));
            }
            open = (!line[mark.len()..].starts_with(b"--")).then_some(end);
        }
        at = end;
    }
    if let Some(from) = open {
        out.push(&body[from..]);
    }
    out
}

fn blank(text: &str) -> bool {
    text.trim().is_empty()
}

fn gather(part: &Part<'_>, letter: &mut Letter, depth: u32) {
    let kind = part
        .header("content-type")
        .map(|value| {
            value
                .split(';')
                .next()
                .unwrap_or_default()
                .trim()
                .to_ascii_lowercase()
        })
        .unwrap_or_else(|| "text/plain".to_owned());
    if kind.starts_with("multipart/") {
        if let Some(boundary) = part.setting("content-type", "boundary")
            && depth < NESTING
        {
            for section in sections(part.body, &boundary) {
                gather(&split(section), letter, depth + 1);
            }
        }
        return;
    }
    let name = part
        .setting("content-disposition", "filename")
        .or_else(|| part.setting("content-type", "name"));
    let attached = part
        .header("content-disposition")
        .is_some_and(|value| value.to_ascii_lowercase().starts_with("attachment"));
    if kind == "message/rfc822" && depth < NESTING {
        letter.inner.push(parse(&part.data(), depth + 1));
        return;
    }
    let label = part.setting("content-type", "charset");
    let body = || charset::text(&part.data(), label.as_deref());
    match kind.as_str() {
        "text/html" if !attached && letter.html.is_none() => letter.html = Some(body()),
        "text/plain" if !attached && name.is_none() => {
            let text = body();
            match &mut letter.plain {
                Some(plain) => {
                    plain.push_str("\n\n");
                    plain.push_str(&text);
                }
                None => letter.plain = Some(text),
            }
        }
        _ => {
            let data = part.data();
            if let Some(packed) = tnef::letter(&data, depth + 1) {
                if letter.html.is_none() && letter.plain.as_deref().is_none_or(blank) {
                    letter.html = packed.html;
                    letter.plain = packed.plain;
                    letter.rtf = packed.rtf;
                }
                letter.attached.extend(packed.attached);
                letter.inner.extend(packed.inner);
                return;
            }
            let inline = part.header("content-id").is_some() && kind.starts_with("image/");
            if !inline {
                letter.attached.push(Attached {
                    name,
                    kind,
                    data: Some(data),
                });
            }
        }
    }
}

pub fn parse(data: &[u8], depth: u32) -> Letter {
    let start = data
        .iter()
        .position(|b| !b.is_ascii_whitespace())
        .unwrap_or(0);
    let part = split(&data[start..]);
    let mut letter = Letter {
        subject: unfolded(part.header("subject").unwrap_or_default()),
        ..Letter::default()
    };
    for (label, name) in [
        ("From", "from"),
        ("To", "to"),
        ("Cc", "cc"),
        ("Bcc", "bcc"),
        ("Date", "date"),
    ] {
        if let Some(value) = part.header(name).filter(|value| !value.is_empty()) {
            letter.fields.push((label, unfolded(value)));
        }
    }
    gather(&part, &mut letter, depth);
    letter
}

pub fn plain(text: &str, out: &mut Builder) {
    let mut held: Vec<&str> = Vec::new();
    let flush = |held: &mut Vec<&str>, out: &mut Builder| {
        let long = held
            .iter()
            .take(held.len().saturating_sub(1))
            .all(|line| line.chars().count() > 55);
        let glue = if long { " " } else { "\n" };
        let text = held.join(glue);
        held.clear();
        out.add(Role::Paragraph, Rich::plain(text));
    };
    for line in text.lines() {
        if line.trim().is_empty() {
            flush(&mut held, out);
        } else {
            held.push(line.trim_end());
        }
    }
    flush(&mut held, out);
}

pub fn field(headers: &str, name: &str) -> Option<String> {
    split(headers.trim_start().as_bytes())
        .header(name)
        .map(unfolded)
        .filter(|value| !value.is_empty())
}

fn write(letter: Letter, out: &mut Builder, attach: &mut Option<Attach<'_>>) -> Result<u64> {
    let mut rich = Rich::default();
    let bold = Style {
        bold: true,
        ..Style::default()
    };
    for (label, value) in &letter.fields {
        if !rich.is_blank() {
            rich.push("\n", &Style::default());
        }
        rich.push(&format!("{label}:"), &bold);
        rich.push(&format!(" {value}"), &Style::default());
    }
    let mut count = letters(&letter.subject) + letters(&rich.text);
    out.add(Role::Title, Rich::plain(letter.subject));
    out.add(Role::Paragraph, rich);
    let blank = |text: &String| text.trim().is_empty();
    let formatted = letter.rtf.and_then(|data| rtf::read(&data, false).ok());
    match (letter.html, formatted, letter.plain) {
        (Some(body), _, _) if !blank(&body) => count += html::write(&body, out),
        (_, Some(body), _) => {
            count += body.stats.chars_in;
            out.absorb(body);
        }
        (_, _, Some(body)) => {
            count += letters(&body);
            plain(&body, out);
        }
        _ => {}
    }
    if !letter.attached.is_empty() {
        let mut rich = Rich::default();
        rich.push("Attachments:", &bold);
        let mut unread = 0;
        for (at, attached) in letter.attached.iter().enumerate() {
            rich.push(if at == 0 { " " } else { ", " }, &Style::default());
            let link = match (attach.as_mut(), &attached.data) {
                (Some(attach), Some(data)) => {
                    Some(attach(attached.name.as_deref().unwrap_or_default(), data)?)
                }
                _ => None,
            };
            unread += usize::from(link.is_none());
            let style = Style {
                link,
                ..Style::default()
            };
            rich.push(attached.name.as_ref().unwrap_or(&attached.kind), &style);
        }
        count += letters(&rich.text);
        out.add(Role::Paragraph, rich);
        if unread > 0 {
            out.finding(format!("{unread} attachment(s) are named and not read"));
        }
    }
    for inner in letter.inner {
        out.page += 1;
        count += write(inner, out, attach)?;
    }
    Ok(count)
}

pub fn finished(letter: Letter, format: &str, mut attach: Option<Attach<'_>>) -> Result<Document> {
    let mut out = Builder::new();
    let count = write(letter, &mut out, &mut attach)?;
    out.source = Some(count);
    Ok(out.finish(format))
}

pub fn read(path: &Path, attach: Option<Attach<'_>>) -> Result<Document> {
    let data = std::fs::read(path)?;
    let letter = parse(&data, 0);
    anyhow::ensure!(
        !letter.fields.is_empty() || !letter.subject.is_empty(),
        "The file holds no message"
    );
    finished(letter, "eml", attach)
}
