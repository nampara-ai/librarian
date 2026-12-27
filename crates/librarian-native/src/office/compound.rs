use anyhow::{Context, Result, ensure};

const FREE: u32 = 0xffff_fffa;
const OWN: u32 = 0xffff_fffd;
const END: u32 = 0xffff_fffe;
const NONE: u32 = 0xffff_ffff;
const SPREAD: u32 = 0xffff_fffc;
const LARGE: usize = 512;
const CUTOFF: usize = 4096;
const TINY: usize = 64;
const TABLES: usize = 109;
const SLOTS: usize = LARGE / 4;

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
    mark: [u8; 16],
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
                mark: raw[80..96].try_into()?,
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
    pub fn extracted(&self, storage: usize) -> Vec<u8> {
        let mut copy = Copy {
            listing: vec![0; 128],
            seen: vec![false; self.entries.len()],
            ..Copy::default()
        };
        copy.seen[storage] = true;
        let child = copy.arranged(self, &self.sorted(storage));
        let small = std::mem::take(&mut copy.small);
        let start = copy.body.add(&small.data);
        let mark = self.entries[storage].mark;
        copy.listing[..128].copy_from_slice(&line(
            "Root Entry",
            5,
            mark,
            [NONE, NONE, child],
            (start, small.data.len()),
        ));
        copy.finished(&small.table)
    }

    fn sorted(&self, storage: usize) -> Vec<usize> {
        let key = |at: usize| {
            let name = self.entries[at].name.to_uppercase();
            (name.encode_utf16().count(), name)
        };
        let mut held = self.within(storage);
        held.retain(|at| matches!(self.entries[*at].kind, 1 | 2));
        held.sort_by_cached_key(|at| key(*at));
        held
    }
}

struct Blocks<const N: usize> {
    data: Vec<u8>,
    table: Vec<u32>,
}

impl<const N: usize> Default for Blocks<N> {
    fn default() -> Self {
        Self {
            data: Vec::new(),
            table: Vec::new(),
        }
    }
}

impl<const N: usize> Blocks<N> {
    fn add(&mut self, data: &[u8]) -> u32 {
        if data.is_empty() {
            return END;
        }
        let start = self.table.len() as u32;
        self.data.extend_from_slice(data);
        let full = self.data.len().next_multiple_of(N);
        self.data.resize(full, 0);
        self.table.extend(start + 1..(full / N) as u32);
        self.table.push(END);
        start
    }
}

#[derive(Default)]
struct Copy {
    listing: Vec<u8>,
    seen: Vec<bool>,
    body: Blocks<LARGE>,
    small: Blocks<TINY>,
}

impl Copy {
    fn arranged(&mut self, from: &Compound, held: &[usize]) -> u32 {
        let Some(&at) = held.get(held.len() / 2) else {
            return NONE;
        };
        let id = self.listing.len();
        self.listing.resize(id + 128, 0);
        let left = self.arranged(from, &held[..held.len() / 2]);
        let right = self.arranged(from, &held[held.len() / 2 + 1..]);
        let entry = &from.entries[at];
        let mut child = NONE;
        let mut place = (0, 0);
        if entry.kind == 2 {
            let data = from.content(entry);
            let start = if data.len() < CUTOFF {
                self.small.add(&data)
            } else {
                self.body.add(&data)
            };
            place = (start, data.len());
        } else if !std::mem::replace(&mut self.seen[at], true) {
            child = self.arranged(from, &from.sorted(at));
        }
        let links = [left, right, child];
        let line = line(&entry.name, entry.kind, entry.mark, links, place);
        self.listing[id..id + 128].copy_from_slice(&line);
        (id / 128) as u32
    }

    fn finished(mut self, small: &[u32]) -> Vec<u8> {
        while !self.listing.len().is_multiple_of(LARGE) {
            let empty = line("", 0, [0; 16], [NONE; 3], (0, 0));
            self.listing.extend_from_slice(&empty);
        }
        let listed = self.body.add(&self.listing);
        let small: Vec<u8> = small
            .iter()
            .copied()
            .chain(std::iter::repeat_n(
                NONE,
                small.len().next_multiple_of(SLOTS) - small.len(),
            ))
            .flat_map(u32::to_le_bytes)
            .collect();
        let smalls = self.body.add(&small);
        let used = self.body.table.len();
        let (mut tables, mut lists) = (0usize, 0usize);
        while used + tables + lists > tables * SLOTS {
            tables += 1;
            lists = tables.saturating_sub(TABLES).div_ceil(SLOTS - 1);
        }
        let first = used as u32;
        let list = first + tables as u32;
        let mut table = self.body.table;
        table.resize(used + tables, OWN);
        table.resize(used + tables + lists, SPREAD);
        table.resize(tables * SLOTS, NONE);
        let mut places: Vec<u32> = (first..list).collect();
        let rest = places.split_off(tables.min(TABLES));
        places.resize(TABLES, NONE);
        let mut out = vec![0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1];
        out.resize(24, 0);
        for part in [0x3e, 3, 0xfffe, 9, 6, 0, 0, 0u16] {
            out.extend(part.to_le_bytes());
        }
        for part in [
            0,
            tables as u32,
            listed,
            0,
            CUTOFF as u32,
            smalls,
            (small.len() / LARGE) as u32,
            if lists > 0 { list } else { END },
            lists as u32,
        ] {
            out.extend(part.to_le_bytes());
        }
        out.extend(places.into_iter().flat_map(u32::to_le_bytes));
        out.extend(self.body.data);
        out.extend(table.into_iter().flat_map(u32::to_le_bytes));
        for (at, part) in rest.chunks(SLOTS - 1).enumerate() {
            let mut part = part.to_vec();
            part.resize(SLOTS - 1, NONE);
            let next = at + 1;
            part.push(if next < lists {
                list + next as u32
            } else {
                END
            });
            out.extend(part.into_iter().flat_map(u32::to_le_bytes));
        }
        out
    }
}

fn line(name: &str, kind: u8, mark: [u8; 16], links: [u32; 3], place: (u32, usize)) -> [u8; 128] {
    let mut out = [0; 128];
    let units: Vec<u16> = name.encode_utf16().take(31).collect();
    for (slot, unit) in out.chunks_exact_mut(2).zip(&units) {
        slot.copy_from_slice(&unit.to_le_bytes());
    }
    if kind > 0 {
        out[64] = (units.len() * 2 + 2) as u8;
    }
    out[66] = kind;
    out[67] = 1;
    for (at, link) in links.into_iter().enumerate() {
        out[68 + at * 4..72 + at * 4].copy_from_slice(&link.to_le_bytes());
    }
    out[80..96].copy_from_slice(&mark);
    out[116..120].copy_from_slice(&place.0.to_le_bytes());
    out[120..].copy_from_slice(&(place.1 as u64).to_le_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_extracted_storage_holds_the_same_streams_at_every_size() {
        let sizes = [0, 1, 63, 64, 65, 4095, 4096, 4097, 9_000_000];
        let mut body = Blocks::<LARGE>::default();
        let entry = |name: &str, kind, right, child, place: (u32, usize)| Entry {
            name: name.to_owned(),
            kind,
            mark: [7; 16],
            left: NONE,
            right,
            child,
            start: place.0,
            size: place.1 as u64,
        };
        let mut entries = vec![
            entry("Root Entry", 5, NONE, 1, (END, 0)),
            entry("Inner", 1, 2, 2, (END, 0)),
        ];
        for (at, size) in sizes.into_iter().enumerate() {
            let data: Vec<u8> = (0..size).map(|byte| (byte * 31 + at) as u8).collect();
            let next = if at + 1 < sizes.len() {
                at as u32 + 3
            } else {
                NONE
            };
            entries.push(entry(
                &format!("Stream {at}"),
                2,
                next,
                NONE,
                (body.add(&data), size),
            ));
        }
        let made = Compound {
            data: [vec![0; LARGE], body.data].concat(),
            sector: LARGE,
            table: body.table,
            small_table: Vec::new(),
            small: Vec::new(),
            limit: 0,
            entries,
        };
        let copy = Compound::new(made.extracted(0)).unwrap();
        let inner = copy.storages(0)[0].1;
        for (at, size) in sizes.into_iter().enumerate() {
            let name = format!("Stream {at}");
            let data = copy.stream(0, &name).unwrap();
            assert_eq!(data.len(), size);
            assert_eq!(made.stream(0, &name).unwrap(), data);
            assert_eq!(copy.stream(inner, &name).unwrap(), data);
        }
    }
}
