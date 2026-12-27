use super::{
    build::{Builder, Rich, Style},
    mail,
    package::PART,
};
use crate::parse::Attach;
use anyhow::{Context, Result, ensure};
use librarian_core::layout::Document;
use std::{
    fs::File,
    io::{BufRead, BufReader, Read},
    path::Path,
};

const SMALL: u64 = 256 << 20;
const GROWTH: u64 = 200;
const HEADERS: usize = 64 << 10;

struct Listing<'a> {
    out: Builder,
    attach: Option<Attach<'a>>,
    left: usize,
}

impl<'a> Listing<'a> {
    fn new(attach: Option<Attach<'a>>) -> Self {
        Self {
            out: Builder::new(),
            attach,
            left: 0,
        }
    }

    fn list(&mut self, shown: &str, name: &str, data: Option<&[u8]>) -> Result<()> {
        let link = match (self.attach.as_mut(), data) {
            (Some(attach), Some(data)) => Some(attach(name, data)?),
            _ => None,
        };
        self.left += usize::from(link.is_none());
        let mut rich = Rich::default();
        let style = Style {
            link,
            ..Style::default()
        };
        rich.push(shown, &style);
        self.out.item(0, "-", rich);
        Ok(())
    }

    fn done(mut self, format: &str) -> Document {
        if self.left > 0 {
            self.out
                .finding(format!("{} file(s) are named and not read", self.left));
        }
        self.out.finish(format)
    }
}

pub fn zipped(path: &Path, attach: Option<Attach<'_>>) -> Result<Document> {
    let file = File::open(path)?;
    let mut room = SMALL.max(file.metadata()?.len().saturating_mul(GROWTH));
    let mut archive =
        zip::ZipArchive::new(BufReader::new(file)).context("it is damaged or not a ZIP archive")?;
    let mut listing = Listing::new(attach);
    for at in 0..archive.len() {
        let Ok(entry) = archive.by_index_raw(at) else {
            listing.list(&format!("file {} of the archive", at + 1), "", None)?;
            continue;
        };
        let name = entry.name().map(|name| name.replace('\\', "/"));
        let name = name.unwrap_or_else(|_| format!("file {} of the archive", at + 1));
        let unseen = |part: &str| part.starts_with('.') && part != "." && part != "..";
        if entry.is_dir()
            || name
                .split('/')
                .any(|part| unseen(part) || part == "__MACOSX")
        {
            continue;
        }
        let limit = PART.min(room);
        let fits = entry.size() <= limit;
        drop(entry);
        let data = fits.then(|| {
            let mut data = Vec::new();
            let entry = archive.by_index(at).ok()?;
            entry.take(limit + 1).read_to_end(&mut data).ok()?;
            (data.len() as u64 <= limit).then_some(data)
        });
        let data = data.flatten();
        room -= data.as_ref().map_or(0, |data| data.len() as u64);
        listing.list(&name, &name, data.as_deref())?;
    }
    Ok(listing.done("zip"))
}

pub fn mailbox(path: &Path, attach: Option<Attach<'_>>) -> Result<Document> {
    let mut input = BufReader::with_capacity(1 << 20, File::open(path)?);
    let mut listing = Listing::new(attach);
    let mut message = Vec::new();
    let mut line = Vec::new();
    let mut count = 0;
    let mut blank = true;
    loop {
        line.clear();
        let read = (&mut input).take(PART).read_until(b'\n', &mut line)?;
        let starts = blank && line.starts_with(b"From ");
        ensure!(count > 0 || starts, "it is damaged or not a mailbox");
        if (starts || read == 0) && !message.is_empty() {
            let head = &message[..message.len().min(HEADERS)];
            let subject = mail::parse(head, 0).subject;
            let name = format!("{count:05}.eml");
            let shown = if subject.is_empty() { &name } else { &subject };
            let whole = message.len() as u64 <= PART;
            listing.list(shown, &name, whole.then_some(&message))?;
            message.clear();
        }
        if read == 0 {
            break;
        }
        blank = line.iter().all(|byte| b"\r\n".contains(byte));
        if starts {
            count += 1;
        } else if message.len() as u64 <= PART {
            let quoted = line.iter().take_while(|byte| **byte == b'>').count();
            let escaped = quoted > 0 && line[quoted..].starts_with(b"From ");
            message.extend_from_slice(&line[usize::from(escaped)..]);
        }
    }
    Ok(listing.done("mbox"))
}
