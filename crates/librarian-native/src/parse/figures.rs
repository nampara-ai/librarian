//! Identify tabular digits from a single name-keyed CFF1 program. The caller
//! checks embedding and removes the page transform and glyph origin.

use std::collections::{HashMap, HashSet};
use ttf_parser::{GlyphId, OutlineBuilder, cff};

const DIGITS: [&str; 10] = [
    "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine",
];
const ROUNDING: f32 = 1.1; // Per measured edge in units of 1/1000 em.
const MAX_FONT_BYTES: usize = 1 << 20;
const MAX_FONT_TOKENS: usize = 1 << 20;
const MAX_GLYPH_TOKENS: usize = 8192;
type Bounds = [f32; 4];

pub(super) struct Tabular {
    digits: Vec<Bounds>,
    catalog: Vec<(Option<usize>, Bounds)>,
}

fn near(a: Bounds, b: Bounds, limit: f32) -> bool {
    a.into_iter().zip(b).all(|(x, y)| (x - y).abs() <= limit)
}

impl Tabular {
    pub(super) fn read(data: &[u8]) -> Option<Self> {
        if data.len() > MAX_FONT_BYTES || !matches!(data, [1, 0, 4..=255, 1..=4, ..]) {
            return None;
        }
        let table = cff::Table::parse(data)?;
        let count = table.number_of_glyphs();
        let m = table.matrix();
        if !(21..=1024).contains(&count)
            || table.glyph_cid(GlyphId(1)).is_some()
            || [m.sx, m.ky, m.kx, m.sy, m.tx, m.ty] != [0.001, 0.0, 0.0, 0.001, 0.0, 0.0]
        {
            return None;
        }
        table.glyph_index_by_name("zero.tnum")?;
        let programs = Programs::read(data)?;
        if programs.glyphs.len() != usize::from(count) {
            return None;
        }

        let mut names = HashSet::new();
        let mut pairs: [[Option<Outline>; 2]; 10] = Default::default();
        let mut catalog = Vec::new();
        let mut budget = MAX_FONT_TOKENS;
        for gid in 0..count {
            let id = GlyphId(gid);
            // GID zero is implicit in a CFF charset. Its ink can still collide.
            let name = if gid == 0 {
                ".notdef"
            } else {
                table.glyph_name(id)?
            };
            if !(1..=127).contains(&name.len())
                || !name.bytes().all(|b| b.is_ascii_graphic())
                || !names.insert(name)
            {
                return None;
            }
            let tabular = name.strip_suffix(".tnum");
            let digit = DIGITS.iter().position(|&s| s == tabular.unwrap_or(name));
            if programs.is_blank(usize::from(gid), &mut budget)? {
                continue;
            }
            let mut outline = Outline::default();
            table.outline(id, &mut outline).ok()?;
            catalog.push((digit, outline.bounds));
            if let Some(i) = digit {
                let [left, bottom, right, top] = outline.bounds;
                if !outline.drawn || left >= right || bottom >= top {
                    return None;
                }
                pairs[i][usize::from(tabular.is_some())] = Some(outline);
            }
        }

        let mut paths = Vec::new();
        let mut digits = Vec::new();
        for pair in pairs {
            let [Some(base), Some(tab)] = pair else {
                return None;
            };
            if base.path != tab.path || paths.contains(&base.path) {
                return None;
            }
            paths.push(base.path);
            digits.push(tab.bounds);
        }
        Some(Self { digits, catalog })
    }

    /// Origin-relative `[xmin, ymin, xmax, ymax]` in units of 1/1000 em.
    pub(super) fn digit(&self, bounds: [f32; 4]) -> Option<char> {
        if bounds[0] >= bounds[2] || bounds[1] >= bounds[3] {
            return None;
        }
        // Two fonts can have narrow but distinct digits. Test the actual
        // measured edges against *every* outline. A midpoint inside two
        // windows is ambiguous even if one center happens to be closer.
        let i = self
            .digits
            .iter()
            .position(|&target| near(bounds, target, ROUNDING))?;
        if self
            .catalog
            .iter()
            .any(|&(other, rect)| other != Some(i) && near(bounds, rect, ROUNDING))
        {
            return None;
        }
        Some(char::from(b'0' + i as u8))
    }
}

#[derive(Default)]
struct Outline {
    bounds: Bounds,
    origin: [f64; 2],
    path: Vec<(u8, f64, f64)>,
    drawn: bool,
}

impl Outline {
    fn point(&mut self, op: u8, x: f32, y: f32) {
        // Keep the control box before translation. The returned CFF Rect has
        // integer coordinates. Widen before subtracting the one path origin.
        if self.path.is_empty() {
            self.origin = [f64::from(x), f64::from(y)];
            self.bounds = [x, y, x, y];
        }
        self.bounds[0] = self.bounds[0].min(x);
        self.bounds[1] = self.bounds[1].min(y);
        self.bounds[2] = self.bounds[2].max(x);
        self.bounds[3] = self.bounds[3].max(y);
        let dx = f64::from(x) - self.origin[0];
        let dy = f64::from(y) - self.origin[1];
        self.path.push((op, dx, dy));
    }
}

impl OutlineBuilder for Outline {
    fn move_to(&mut self, x: f32, y: f32) {
        self.point(b'M', x, y);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.drawn = true;
        self.point(b'L', x, y);
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.drawn = true;
        self.point(b'Q', x1, y1);
        self.point(b'P', x, y);
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.drawn = true;
        self.point(b'C', x1, y1);
        self.point(b'P', x2, y2);
        self.point(b'P', x, y);
    }

    fn close(&mut self) {
        self.path.push((b'Z', 0.0, 0.0));
    }
}

// The CFF reader limits call depth, but even a shallow subroutine can be
// called many times without emitting a point. Bound expanded Type 2 work
// before entering outline(). Leave all drawing to ttf-parser.
struct Programs<'a> {
    glyphs: Vec<&'a [u8]>,
    local: Vec<&'a [u8]>,
    global: Vec<&'a [u8]>,
}

impl<'a> Programs<'a> {
    fn read(data: &'a [u8]) -> Option<Self> {
        let mut rest = data.get(usize::from(data[2])..)?;
        let names = index(&mut rest)?;
        let top = index(&mut rest)?;
        if names.len() != 1 || names[0].is_empty() || top.len() != 1 {
            return None;
        }
        let top = dictionary(top[0])?;
        index(&mut rest)?; // String INDEX
        let global = index(&mut rest)?;
        let &[offset] = top.get(&17)?.as_slice() else {
            return None;
        };
        let glyphs = index(&mut data.get(offset as usize..)?)?;
        let mut local = Vec::new();
        if let Some(private) = top.get(&18) {
            let &[size, start] = private.as_slice() else {
                return None;
            };
            let tail = data.get(start as usize..)?;
            let private = dictionary(tail.get(..size as usize)?)?;
            if let Some(subrs) = private.get(&19) {
                let &[offset] = subrs.as_slice() else {
                    return None;
                };
                local = index(&mut tail.get(offset as usize..)?)?;
            }
        }
        Some(Self {
            glyphs,
            local,
            global,
        })
    }

    // Check the entire expanded program, even for space and .notdef.
    fn is_blank(&self, gid: usize, budget: &mut usize) -> Option<bool> {
        let mut code = self.glyphs.get(gid).copied()?;
        let mut callers = Vec::new();
        let mut args = Vec::new();
        let mut stems = 0usize;
        let mut blank = true;
        for _ in 0..MAX_GLYPH_TOKENS {
            *budget = budget.checked_sub(1)?;
            let op = byte(&mut code)?;
            match op {
                28 | 32..=254 => args.push(integer(op, &mut code)? << 16),
                255 => args.push(i32::from_be_bytes(take(&mut code)?)),
                10 | 29 if callers.len() < 10 => {
                    let arg = args.pop()?;
                    if arg & 0xffff != 0 {
                        return None;
                    }
                    let subrs = if op == 10 { &self.local } else { &self.global };
                    // INDEX counts are capped below the third bias range.
                    let bias = if subrs.len() < 1240 { 107 } else { 1131 };
                    callers.push(code);
                    code = subrs.get(((arg >> 16) + bias) as usize).copied()?;
                }
                11 if code.is_empty() => code = callers.pop()?,
                // Exclude composite endchar (seac). A blank may have hints
                // or a width but must reach a complete endchar without ink.
                14 if code.is_empty() && callers.iter().all(|s| s.is_empty()) => {
                    let width = blank && stems == 0 && args.len() == 1;
                    return (args.is_empty() || width).then_some(blank);
                }
                1 | 3 | 18..=20 | 23 => {
                    let mask = matches!(op, 19 | 20);
                    if (!mask && args.len() < 2) || (args.len() % 2 == 1 && (!blank || stems != 0))
                    {
                        return None;
                    }
                    stems += args.len() / 2;
                    if !(1..=96).contains(&stems) {
                        return None;
                    }
                    if mask {
                        code = code.get(stems.div_ceil(8)..)?;
                    }
                    args.clear();
                }
                4..=8 | 12 | 21 | 22 | 24..=27 | 30 | 31 => {
                    if op == 12 && !matches!(byte(&mut code)?, 34..=37) {
                        return None;
                    }
                    // Keep 16.16 deltas exactly representable by f32 across
                    // the reader's i16 box range. Ignore optional move widths.
                    let coords = match op {
                        4 | 22 => 1,
                        21 => 2,
                        _ => args.len(),
                    };
                    if args.iter().rev().take(coords).any(|&n| n & 0xff != 0) {
                        return None;
                    }
                    blank = false;
                    args.clear();
                }
                _ => return None,
            }
            if args.len() > 48 {
                return None;
            }
        }
        None
    }
}

fn take<const N: usize>(input: &mut &[u8]) -> Option<[u8; N]> {
    let (head, rest) = input.split_first_chunk()?;
    *input = rest;
    Some(*head)
}

fn byte(input: &mut &[u8]) -> Option<u8> {
    Some(take::<1>(input)?[0])
}

fn index<'a>(input: &mut &'a [u8]) -> Option<Vec<&'a [u8]>> {
    let count = usize::from(u16::from_be_bytes(take(input)?));
    if count == 0 {
        return Some(Vec::new());
    }
    let width = usize::from(byte(input)?);
    if count > 4096 || !(1..=4).contains(&width) {
        return None;
    }
    let (offsets, body) = input.split_at_checked((count + 1) * width)?;
    let mut offsets = offsets
        .chunks_exact(width)
        .map(|bytes| bytes.iter().fold(0usize, |n, &b| (n << 8) | usize::from(b)));
    if offsets.next()? != 1 {
        return None;
    }
    let mut result = Vec::with_capacity(count);
    let mut start = 0;
    for offset in offsets {
        let end = offset.checked_sub(1)?;
        result.push(body.get(start..end)?);
        start = end;
    }
    *input = body.get(start..)?;
    Some(result)
}

fn integer(op: u8, input: &mut &[u8]) -> Option<i32> {
    Some(match op {
        28 => i32::from(i16::from_be_bytes(take(input)?)),
        32..=246 => i32::from(op) - 139,
        247..=250 => i32::from(op - 247) * 256 + i32::from(byte(input)?) + 108,
        251..=254 => -i32::from(op - 251) * 256 - i32::from(byte(input)?) - 108,
        _ => return None,
    })
}

fn dictionary(mut input: &[u8]) -> Option<HashMap<u16, Vec<i32>>> {
    let mut entries = HashMap::new();
    let mut args = Vec::new();
    while !input.is_empty() {
        let op = byte(&mut input)?;
        match op {
            28 | 32..=254 => args.push(integer(op, &mut input)?),
            29 => args.push(i32::from_be_bytes(take(&mut input)?)),
            30 => {
                // Skip a packed real. Reject reserved nibbles or an ambiguous
                // terminator so both readers start the next token together.
                loop {
                    let b = byte(&mut input)?;
                    match (b >> 4, b & 15) {
                        (13, _) | (_, 13) => return None,
                        (_, 15) => break,
                        (15, _) => return None,
                        _ => {}
                    }
                }
                args.push(i32::MIN);
            }
            0..=21 => {
                let key = if op == 12 {
                    1200 + u16::from(byte(&mut input)?)
                } else {
                    u16::from(op)
                };
                match key {
                    1202 | 1205 if args != [0] => return None, // ItalicAngle, PaintType
                    1206 if args != [2] => return None,        // CharstringType
                    1207 if args.len() != 6 => return None,    // FontMatrix
                    1230..=1238 => return None,                // CID operators
                    _ => {}
                }
                if entries.insert(key, std::mem::take(&mut args)).is_some() {
                    return None;
                }
            }
            _ => return None,
        }
        if args.len() > 48 {
            return None;
        }
    }
    args.is_empty().then_some(entries)
}
