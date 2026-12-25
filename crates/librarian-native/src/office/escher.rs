use super::compound::{half, wide, word};

const NESTING: u32 = 30;

#[derive(Clone, Copy)]
pub struct Record<'a> {
    pub kind: u16,
    pub instance: u16,
    pub nested: bool,
    pub body: &'a [u8],
}

pub struct Records<'a> {
    data: &'a [u8],
    at: usize,
}

pub fn records(data: &[u8]) -> Records<'_> {
    Records { data, at: 0 }
}

impl Records<'_> {
    pub fn pass(&mut self, count: usize) {
        self.at += count;
    }
}

impl<'a> Iterator for Records<'a> {
    type Item = Record<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        let head = half(self.data, self.at)?;
        let kind = half(self.data, self.at + 2)?;
        let size = word(self.data, self.at + 4)? as usize;
        let from = self.at + 8;
        let to = from.checked_add(size)?.min(self.data.len());
        let body = self.data.get(from..to)?;
        self.at = to;
        Some(Record {
            kind,
            instance: head >> 4,
            nested: head & 15 == 15,
            body,
        })
    }
}

impl<'a> Record<'a> {
    pub fn parts(&self) -> Records<'a> {
        records(if self.nested { self.body } else { &[] })
    }

    pub fn part(&self, kind: u16) -> Option<Record<'a>> {
        self.parts().find(|record| record.kind == kind)
    }
}

#[derive(Clone, Debug, Default)]
pub struct Figure {
    pub members: Vec<u32>,
    pub picture: bool,
    pub description: String,
}

pub fn property(record: &Record<'_>, wanted: u16) -> Option<(u32, String)> {
    let count = usize::from(record.instance);
    let mut from = count * 6;
    for at in 0..count {
        let id = half(record.body, at * 6)?;
        let value = word(record.body, at * 6 + 2)?;
        let size = if id & 0x8000 != 0 { value as usize } else { 0 };
        if id & 0x3fff == wanted {
            let text = record
                .body
                .get(from..from.checked_add(size)?)
                .map(wide)
                .unwrap_or_default();
            return Some((value, text.trim_end_matches('\0').to_owned()));
        }
        from = from.checked_add(size)?;
    }
    None
}

impl Figure {
    pub fn shape(&mut self, record: Record<'_>) {
        self.add(record, 0);
    }

    pub fn add(&mut self, record: Record<'_>, depth: u32) {
        if depth > NESTING {
            return;
        }
        for part in record.parts() {
            match part.kind {
                0xf003 | 0xf004 => self.add(part, depth + 1),
                0xf00a => self.members.extend(word(part.body, 0)),
                0xf00b => {
                    self.picture |= property(&part, 0x0104).is_some_and(|(value, _)| value != 0);
                    if let Some((_, text)) = property(&part, 0x0381)
                        && self.description.is_empty()
                    {
                        self.description = text;
                    }
                }
                _ => {}
            }
        }
    }
}
