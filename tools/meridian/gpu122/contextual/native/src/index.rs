use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    borrow::Cow,
    fs::File,
    io::{Error, ErrorKind::InvalidData, Read, Result, Seek, SeekFrom},
    path::Path,
    sync::{Mutex, OnceLock},
};

const PAGES: usize = 65536;
const WORDNET: &str = "cbda5ea6eef7f36a97a43d4a75f85e07fccbb4f23657d27b4ccbc93e2646ab59";
const GLOVE: &str = "5c55f98957aa9fed8d2ac5fb1dcff57af3b23c5a3ee7af3f7945f8d49198eb24";

#[derive(Deserialize)]
struct Properties {
    folds: Vec<(u32, String)>,
    letters: Vec<(u32, u32)>,
    wordnet: String,
    glove: String,
    compensated: bool,
}

pub struct Language {
    file: Mutex<File>,
    properties: Properties,
    directory: Vec<u8>,
    start: u64,
    pages: Vec<OnceLock<Box<[u8]>>>,
}

#[derive(Clone, Copy)]
pub(crate) struct Entry<'a> {
    pub rank: u32,
    pub lemma: bool,
    vector: &'a [u8],
}

pub(crate) fn invalid(s: &'static str) -> Error {
    Error::new(InvalidData, s)
}

fn number(p: &[u8]) -> u32 {
    u32::from_le_bytes(p[..4].try_into().unwrap())
}

fn bucket(token: &[u8]) -> usize {
    let hash = token.iter().fold(2166136261_u32, |h, &b| {
        (h ^ u32::from(b)).wrapping_mul(16777619)
    });
    ((hash ^ (hash >> 16)) & 65535) as usize
}

pub(crate) fn space(c: char) -> bool {
    c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c)
}

impl Language {
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let mut f = File::open(path)?;
        let mut prefix = [0; 12];
        f.read_exact(&mut prefix)?;
        let size = number(&prefix[8..]) as usize;
        if &prefix[..8] != b"MERIDN01" || size > 1 << 20 {
            return Err(invalid("Unknown index version or invalid header"));
        }
        let mut meta = vec![0; size];
        let mut directory = vec![0; PAGES * 36];
        let mut checksum = [0; 32];
        f.read_exact(&mut meta)?;
        f.read_exact(&mut directory)?;
        f.read_exact(&mut checksum)?;
        let digest = Sha256::new()
            .chain_update(prefix)
            .chain_update(&meta)
            .chain_update(&directory)
            .finalize();
        let start = f.stream_position()?;
        if digest[..] != checksum
            || start + u64::from(number(&directory[(PAGES - 1) * 36..])) != f.metadata()?.len()
        {
            return Err(invalid(
                "Corrupt language directory or incorrect index size",
            ));
        }
        let properties: Properties = serde_json::from_slice(&meta)?;
        if properties.wordnet != WORDNET || properties.glove != GLOVE {
            return Err(invalid("Unexpected language sources"));
        }
        Ok(Self {
            file: Mutex::new(f),
            properties,
            directory,
            start,
            pages: (0..PAGES).map(|_| OnceLock::new()).collect(),
        })
    }

    #[cold]
    fn load(&self, index: usize) -> Result<&[u8]> {
        let slot = &self.pages[index];
        let mut file = self
            .file
            .lock()
            .map_err(|_| invalid("Reader lock poisoned"))?;
        if let Some(page) = slot.get() {
            return Ok(page);
        }
        let off = index * 36;
        let begin = if index == 0 {
            0
        } else {
            number(&self.directory[off - 36..])
        };
        let end = number(&self.directory[off..]);
        if end < begin || end - begin > 1 << 20 {
            return Err(invalid("Invalid page size"));
        }
        let mut page = vec![0; (end - begin) as usize].into_boxed_slice();
        file.seek(SeekFrom::Start(self.start + u64::from(begin)))?;
        file.read_exact(&mut page)?;
        if Sha256::digest(&page)[..] != self.directory[off + 4..off + 36] {
            return Err(invalid("Corrupt language page"));
        }
        let mut rest = &page[..];
        while !rest.is_empty() {
            if rest.len() < 7 {
                return Err(invalid("Short index record"));
            }
            let n = u16::from_le_bytes([rest[0], rest[1]]) as usize;
            let rank = number(&rest[3..]);
            let next = 7 + n + if rank == u32::MAX { 0 } else { 400 };
            if next > rest.len() || bucket(&rest[7..7 + n]) != index {
                return Err(invalid("Invalid index record"));
            }
            rest = &rest[next..];
        }
        Ok(slot.get_or_init(|| page))
    }

    pub fn verify_all(&self) -> Result<()> {
        for i in 0..PAGES {
            self.load(i)?;
        }
        Ok(())
    }

    #[inline]
    pub(crate) fn entry(&self, name: &str) -> Result<Entry<'_>> {
        let token = name.as_bytes();
        let index = bucket(token);
        let mut data = match self.pages[index].get() {
            Some(b) => &b[..],
            None => self.load(index)?,
        };
        while !data.is_empty() {
            let n = u16::from_le_bytes([data[0], data[1]]) as usize;
            let rank = number(&data[3..]);
            let end = 7 + n + if rank == u32::MAX { 0 } else { 400 };
            if &data[7..7 + n] == token {
                return Ok(Entry {
                    rank,
                    lemma: data[2] == 1,
                    vector: &data[7 + n..end],
                });
            }
            data = &data[end..];
        }
        Ok(Entry {
            rank: u32::MAX,
            lemma: false,
            vector: &[],
        })
    }

    pub(crate) fn known(&self, word: &str, e: Entry<'_>) -> Result<bool> {
        if e.lemma {
            return Ok(true);
        }
        for (suffix, tail) in [
            ("s", ""),
            ("es", ""),
            ("ies", "y"),
            ("ing", ""),
            ("ing", "e"),
            ("ed", ""),
            ("ed", "e"),
        ] {
            if let Some(stem) = word.strip_suffix(suffix) {
                if if tail.is_empty() {
                    self.entry(stem)?.lemma
                } else {
                    self.entry(&[stem, tail].concat())?.lemma
                } {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    pub(crate) fn cosine(&self, a: Entry<'_>, b: Entry<'_>) -> f64 {
        let mut sum = 0.0_f64;
        let mut low = 0.0;
        for (x, y) in a.vector.chunks_exact(8).zip(b.vector.chunks_exact(8)) {
            let product = f64::from_le_bytes(x.try_into().unwrap())
                * f64::from_le_bytes(y.try_into().unwrap());
            let next = sum + product;
            if self.properties.compensated {
                low += if sum.abs() >= product.abs() {
                    (sum - next) + product
                } else {
                    (product - next) + sum
                };
            }
            sum = next;
        }
        sum + low
    }

    pub(crate) fn alpha(&self, s: &str) -> bool {
        !s.is_empty()
            && s.chars().all(|c| {
                if c.is_ascii() {
                    return c.is_ascii_alphabetic();
                }
                let n = c as u32;
                let i = self
                    .properties
                    .letters
                    .partition_point(|&(_, last)| last < n);
                self.properties
                    .letters
                    .get(i)
                    .is_some_and(|&(first, _)| first <= n)
            })
    }

    pub(crate) fn key<'a>(&self, s: &'a str) -> Cow<'a, str> {
        if s.as_bytes().iter().all(|&b| b > 32 && b < 128) {
            return if s.bytes().any(|b| b.is_ascii_uppercase()) {
                Cow::Owned(s.to_ascii_lowercase())
            } else {
                Cow::Borrowed(s)
            };
        }
        let mut out = String::with_capacity(s.len());
        for token in s.split(space).filter(|t| !t.is_empty()) {
            if !out.is_empty() {
                out.push(' ')
            }
            for c in token.chars() {
                if c.is_ascii() {
                    out.push(c.to_ascii_lowercase())
                } else if let Ok(i) = self
                    .properties
                    .folds
                    .binary_search_by_key(&(c as u32), |v| v.0)
                {
                    out.push_str(&self.properties.folds[i].1);
                } else {
                    out.push(c)
                }
            }
        }
        Cow::Owned(out)
    }
}
