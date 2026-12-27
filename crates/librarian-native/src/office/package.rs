use super::build::Builder;
use anyhow::{Context, Result, bail};
use roxmltree::Node;
use std::{
    collections::HashMap,
    fs::File,
    io::{BufRead, BufReader, Cursor, Read, Seek},
    path::Path,
};

pub const PART: u64 = 512 * 1024 * 1024;

trait Source: BufRead + Seek {}

impl<T: BufRead + Seek> Source for T {}

#[derive(Default)]
pub struct Package {
    archive: Option<zip::ZipArchive<Box<dyn Source>>>,
    names: HashMap<String, String>,
    made: HashMap<String, Vec<u8>>,
    flaws: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct Relation {
    pub kind: String,
    pub target: String,
    pub external: bool,
}

pub type Relations = HashMap<String, Relation>;

impl Package {
    pub fn open(path: &Path) -> Result<Self> {
        Self::archived(Box::new(BufReader::new(File::open(path)?)))
    }

    pub fn over(data: Vec<u8>) -> Result<Self> {
        Self::archived(Box::new(Cursor::new(data)))
    }

    fn archived(source: Box<dyn Source>) -> Result<Self> {
        let archive = zip::ZipArchive::new(source)
            .context("it is damaged or not a document of the kind its name says")?;
        let names = archive
            .file_names()
            .flatten()
            .map(|name| {
                (
                    name.replace('\\', "/")
                        .trim_start_matches('/')
                        .to_lowercase(),
                    name.into_owned(),
                )
            })
            .collect();
        Ok(Self {
            archive: Some(archive),
            names,
            ..Self::default()
        })
    }

    pub fn made(parts: HashMap<String, Vec<u8>>) -> Self {
        Self {
            made: parts
                .into_iter()
                .map(|(name, data)| (name.to_lowercase(), data))
                .collect(),
            ..Self::default()
        }
    }

    pub fn bytes(&mut self, name: &str) -> Result<Option<Vec<u8>>> {
        let key = name.to_lowercase();
        if let Some(data) = self.made.remove(&key) {
            return Ok(Some(data));
        }
        let (Some(stored), Some(archive)) = (self.names.get(&key), &mut self.archive) else {
            return Ok(None);
        };
        let entry = archive
            .by_name(stored)
            .with_context(|| format!("Cannot open {name}"))?;
        let mut data = Vec::with_capacity(entry.size().min(PART) as usize);
        entry
            .take(PART + 1)
            .read_to_end(&mut data)
            .with_context(|| format!("Cannot read {name}"))?;
        if data.len() as u64 > PART {
            bail!("{name} exceeds the limit of 512 MiB");
        }
        Ok(Some(data))
    }

    pub fn stream<T>(
        &mut self,
        name: &str,
        read: impl FnOnce(&mut dyn BufRead) -> Result<T>,
    ) -> Result<Option<T>> {
        let key = name.to_lowercase();
        if let Some(data) = self.made.remove(&key) {
            return read(&mut data.as_slice()).map(Some);
        }
        let stored = self.names.get(&key);
        let (Some(stored), Some(archive)) = (stored, &mut self.archive) else {
            return Ok(None);
        };
        let entry = archive
            .by_name(stored)
            .with_context(|| format!("Cannot open {name}"))?;
        let mut input = BufReader::with_capacity(1 << 16, entry.take(8 * PART));
        read(&mut input).map(Some)
    }

    pub fn text(&mut self, name: &str) -> Result<Option<String>> {
        self.bytes(name)?.map(decoded).transpose()
    }

    pub fn attempt<T>(&mut self, name: &str, found: Result<T>) -> Option<T> {
        match found {
            Ok(value) => Some(value),
            Err(problem) => {
                self.flaws.push(format!(
                    "{name} cannot be read and is left out: {}",
                    problem.root_cause()
                ));
                None
            }
        }
    }

    pub fn found(&mut self, name: &str) -> Option<String> {
        let text = self.text(name);
        let text = self.attempt(name, text)?;
        if text.is_none() {
            self.flaws.push(format!("{name} is missing from the file"));
        }
        text
    }

    pub fn tree<'a>(&mut self, xml: &'a str, name: &str) -> Option<roxmltree::Document<'a>> {
        self.attempt(name, parsed(xml, name))
    }

    pub fn related(&mut self, part: &str) -> Relations {
        let relations = self.relations(part);
        self.attempt(&format!("the list of parts used by {part}"), relations)
            .unwrap_or_default()
    }

    pub fn report(&mut self, out: &mut Builder) {
        for flaw in self.flaws.drain(..) {
            out.finding(flaw);
        }
    }

    pub fn relations(&mut self, part: &str) -> Result<Relations> {
        let (folder, file) = part.rsplit_once('/').unwrap_or(("", part));
        let name = if folder.is_empty() {
            format!("_rels/{file}.rels")
        } else {
            format!("{folder}/_rels/{file}.rels")
        };
        let Some(xml) = self.text(&name)? else {
            return Ok(Relations::new());
        };
        let tree = parsed(&xml, &name)?;
        Ok(tree
            .root_element()
            .children()
            .filter(|n| n.is_element())
            .filter_map(|n| {
                let target = n.attribute("Target")?;
                let external = n.attribute("TargetMode") == Some("External");
                Some((
                    n.attribute("Id")?.to_owned(),
                    Relation {
                        kind: n
                            .attribute("Type")
                            .unwrap_or_default()
                            .rsplit('/')
                            .next()
                            .unwrap_or_default()
                            .to_owned(),
                        target: if external {
                            target.to_owned()
                        } else {
                            joined(folder, target)
                        },
                        external,
                    },
                ))
            })
            .collect())
    }

    pub fn parts(&self, folder: &str) -> Vec<String> {
        let stored = self.names.iter();
        let made = self.made.keys().map(|name| (name, name));
        let mut parts: Vec<String> = stored
            .chain(made)
            .filter(|(name, _)| name.contains(folder) && !name.ends_with('/'))
            .map(|(_, stored)| stored.clone())
            .collect();
        parts.sort();
        parts
    }

    pub fn ending(&mut self) -> &'static str {
        match self.main().unwrap_or_default().split('/').next() {
            Some("word") => "docx",
            Some("ppt") => "pptx",
            Some("xl") => "xlsx",
            _ => "zip",
        }
    }

    pub fn holds(&self, name: &str) -> bool {
        let key = name.to_lowercase();
        self.names.contains_key(&key) || self.made.contains_key(&key)
    }

    pub fn main(&mut self) -> Result<String> {
        let relations = self.relations("")?;
        let named = relations
            .into_values()
            .find(|r| r.kind == "officeDocument")
            .map(|r| r.target);
        let usual = [
            "word/document.xml",
            "ppt/presentation.xml",
            "xl/workbook.xml",
            "xl/workbook.bin",
        ];
        named
            .or_else(|| {
                usual
                    .into_iter()
                    .find(|name| self.holds(name))
                    .map(str::to_owned)
            })
            .context("it is damaged or not a document of the kind its name says")
    }
}

pub fn joined(folder: &str, target: &str) -> String {
    let target = target.replace('\\', "/");
    let mut parts: Vec<&str> = if target.starts_with('/') {
        Vec::new()
    } else {
        folder.split('/').filter(|p| !p.is_empty()).collect()
    };
    for part in target.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            _ => parts.push(part),
        }
    }
    parts.join("/")
}

pub fn decoded(data: Vec<u8>) -> Result<String> {
    let wide = |little: bool| {
        let units: Vec<u16> = data[2..]
            .chunks_exact(2)
            .map(|pair| {
                if little {
                    u16::from_le_bytes([pair[0], pair[1]])
                } else {
                    u16::from_be_bytes([pair[0], pair[1]])
                }
            })
            .collect();
        String::from_utf16_lossy(&units)
    };
    if data.starts_with(&[0xff, 0xfe]) {
        return Ok(wide(true));
    }
    if data.starts_with(&[0xfe, 0xff]) {
        return Ok(wide(false));
    }
    let text =
        String::from_utf8(data).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into());
    Ok(match text.strip_prefix('\u{feff}') {
        Some(rest) => rest.to_owned(),
        None => text,
    })
}

pub fn parsed<'a>(xml: &'a str, name: &str) -> Result<roxmltree::Document<'a>> {
    roxmltree::Document::parse_with_options(
        xml,
        roxmltree::ParsingOptions {
            allow_dtd: true,
            nodes_limit: u32::MAX,
            ..Default::default()
        },
    )
    .with_context(|| format!("{name} is not valid XML"))
}

pub type Xml<'a> = Node<'a, 'a>;

pub trait Reading<'a> {
    fn is(&self, name: &str) -> bool;
    fn value(&self, name: &str) -> Option<&'a str>;
    fn part(&self, name: &str) -> Option<Xml<'a>>;
    fn parts(&self) -> impl Iterator<Item = Xml<'a>>;
    fn on(&self, name: &str) -> Option<bool>;
}

impl<'a> Reading<'a> for Xml<'a> {
    fn is(&self, name: &str) -> bool {
        self.is_element() && self.tag_name().name() == name
    }

    fn value(&self, name: &str) -> Option<&'a str> {
        self.attributes()
            .find(|a| a.name() == name)
            .map(|a| a.value())
    }

    fn part(&self, name: &str) -> Option<Xml<'a>> {
        self.children().find(|n| n.is(name))
    }

    fn parts(&self) -> impl Iterator<Item = Xml<'a>> {
        self.children().filter(|n| n.is_element())
    }

    fn on(&self, name: &str) -> Option<bool> {
        self.part(name)
            .map(|n| !matches!(n.value("val"), Some("0" | "false" | "off" | "none")))
    }
}
