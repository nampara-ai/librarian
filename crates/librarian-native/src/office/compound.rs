use anyhow::{Context, Result, ensure};

const FREE: u32 = 0xffff_fffa;

pub struct Compound {
    data: Vec<u8>,
    sector: usize,
    table: Vec<u32>,
    small_table: Vec<u32>,
    small: Vec<u8>,
    limit: u64,
    entries: Vec<Entry>,
}

#[derive(Clone, Debug)]
struct Entry {
    name: String,
    kind: u8,
    left: u32,
    right: u32,
    child: u32,
    start: u32,
    size: u64,
}

pub fn half(data: &[u8], at: usize) -> Option<u16> {
    data.get(at..at + 2)
        .map(|b| u16::from_le_bytes([b[0], b[1]]))
}

pub fn word(data: &[u8], at: usize) -> Option<u32> {
    data.get(at..at + 4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

pub fn double(data: &[u8], at: usize) -> Option<f64> {
    let bytes: [u8; 8] = data.get(at..at + 8)?.try_into().ok()?;
    Some(f64::from_le_bytes(bytes))
}

pub fn wide(data: &[u8]) -> String {
    let units: Vec<u16> = data
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect();
    String::from_utf16_lossy(&units)
}

pub fn is(data: &[u8]) -> bool {
    data.starts_with(&[0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1])
}

impl Compound {
    pub fn new(data: Vec<u8>) -> Result<Self> {
        ensure!(is(&data) && data.len() >= 512, "The file is damaged");
        let sector = 1usize << half(&data, 30).unwrap_or(9).clamp(7, 16);
        let mut compound = Self {
            sector,
            limit: u64::from(word(&data, 56).unwrap_or(4096)),
            data,
            table: Vec::new(),
            small_table: Vec::new(),
            small: Vec::new(),
            entries: Vec::new(),
        };
        let mut parts: Vec<u32> = (0..109)
            .filter_map(|at| word(&compound.data, 76 + at * 4))
            .filter(|id| *id < FREE)
            .collect();
        let mut next = word(&compound.data, 68).unwrap_or(FREE);
        let most = compound.data.len() / sector + 1;
        let mut count = 0;
        while next < FREE && count < most {
            count += 1;
            let Some(block) = compound.block(next) else {
                break;
            };
            let slots = sector / 4 - 1;
            parts.extend(
                (0..slots)
                    .filter_map(|at| word(block, at * 4))
                    .filter(|id| *id < FREE),
            );
            next = word(block, slots * 4).unwrap_or(FREE);
        }
        parts.truncate(most);
        let mut table = Vec::new();
        for part in parts {
            if let Some(block) = compound.block(part) {
                table.extend((0..sector / 4).filter_map(|at| word(block, at * 4)));
            }
        }
        compound.table = table;
        let listing = compound.chain(word(&compound.data, 48).unwrap_or(FREE));
        for raw in listing.chunks_exact(128) {
            let length = usize::from(half(raw, 64).unwrap_or(0)).clamp(2, 64) - 2;
            let field = |at: usize| word(raw, at).unwrap_or(FREE);
            compound.entries.push(Entry {
                name: wide(&raw[..length]),
                kind: raw[66],
                left: field(68),
                right: field(72),
                child: field(76),
                start: field(116),
                size: if sector == 512 {
                    u64::from(field(120))
                } else {
                    u64::from(field(120)) | u64::from(field(124)) << 32
                },
            });
        }
        let small_start = word(&compound.data, 60).unwrap_or(FREE);
        compound.small_table = compound
            .chain(small_start)
            .chunks_exact(4)
            .filter_map(|b| word(b, 0))
            .collect();
        let root = compound
            .entries
            .first()
            .context("The file is damaged")?
            .start;
        compound.small = compound.chain(root);
        Ok(compound)
    }

    fn block(&self, id: u32) -> Option<&[u8]> {
        let from = (id as usize).checked_add(1)?.checked_mul(self.sector)?;
        let to = (from + self.sector).min(self.data.len());
        self.data.get(from..to)
    }

    fn chain(&self, start: u32) -> Vec<u8> {
        let mut out = Vec::new();
        let mut next = start;
        let mut count = 0;
        while next < FREE && count <= self.table.len() {
            count += 1;
            let Some(block) = self.block(next) else {
                break;
            };
            out.extend_from_slice(block);
            next = self.table.get(next as usize).copied().unwrap_or(FREE);
        }
        out
    }

    fn content(&self, entry: &Entry) -> Vec<u8> {
        let size = usize::try_from(entry.size).unwrap_or(usize::MAX);
        let mut out = if entry.size >= self.limit {
            self.chain(entry.start)
        } else {
            let mut out = Vec::with_capacity(size.min(1 << 16));
            let mut next = entry.start;
            let mut count = 0;
            while next < FREE && count <= self.small_table.len() {
                count += 1;
                let from = next as usize * 64;
                let Some(block) = self.small.get(from..(from + 64).min(self.small.len())) else {
                    break;
                };
                out.extend_from_slice(block);
                next = self.small_table.get(next as usize).copied().unwrap_or(FREE);
            }
            out
        };
        out.truncate(size);
        out
    }

    fn within(&self, storage: usize) -> Vec<usize> {
        let mut found = Vec::new();
        let mut seen = vec![false; self.entries.len()];
        let mut waiting: Vec<u32> = self
            .entries
            .get(storage)
            .map(|entry| entry.child)
            .into_iter()
            .collect();
        while let Some(id) = waiting.pop() {
            let at = id as usize;
            if seen.get(at) != Some(&false) {
                continue;
            }
            seen[at] = true;
            found.push(at);
            waiting.push(self.entries[at].left);
            waiting.push(self.entries[at].right);
        }
        found.sort_by(|a, b| self.entries[*a].name.cmp(&self.entries[*b].name));
        found
    }

    fn held(&self, storage: usize, kind: u8) -> Vec<(String, usize)> {
        self.within(storage)
            .into_iter()
            .filter(|at| self.entries[*at].kind == kind)
            .map(|at| (self.entries[at].name.clone(), at))
            .collect()
    }

    pub fn storages(&self, storage: usize) -> Vec<(String, usize)> {
        self.held(storage, 1)
    }

    pub fn streams(&self, storage: usize) -> Vec<String> {
        self.held(storage, 2)
            .into_iter()
            .map(|(name, _)| name)
            .collect()
    }

    pub fn names(&self) -> Vec<&str> {
        self.within(0)
            .into_iter()
            .map(|at| self.entries[at].name.as_str())
            .collect()
    }

    pub fn stream(&self, storage: usize, name: &str) -> Option<Vec<u8>> {
        self.within(storage)
            .into_iter()
            .find(|at| {
                self.entries[*at].kind == 2 && self.entries[*at].name.eq_ignore_ascii_case(name)
            })
            .map(|at| self.content(&self.entries[at]))
    }
}
