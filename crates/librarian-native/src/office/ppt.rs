use super::{
    build::letters,
    compound::{Compound, half, wide, word},
    draft::{escaped, held},
    drawing,
    escher::{self, Record, property},
    package::{PART, Package},
    pptx,
};
use anyhow::{Context, Result, bail};
use flate2::read::ZlibDecoder;
use librarian_core::layout::Document;
use std::{collections::HashMap, fmt::Write, io::Read};

const UNIT: f64 = 1587.5;
const NESTING: u32 = 30;
const SCHEMES: [&str; 16] = [
    "alphaLcPeriod",
    "alphaUcPeriod",
    "arabicParenR",
    "arabicPeriod",
    "romanLcParenBoth",
    "romanLcParenR",
    "romanLcPeriod",
    "romanUcPeriod",
    "alphaLcParenBoth",
    "alphaLcParenR",
    "alphaUcParenBoth",
    "alphaUcParenR",
    "arabicParenBoth",
    "arabicPlain",
    "romanUcParenBoth",
    "romanUcParenR",
];

#[derive(Clone, Default)]
struct Line {
    count: usize,
    depth: usize,
    bullet: Option<bool>,
}

#[derive(Clone, Default, PartialEq)]
struct Look {
    bold: Option<bool>,
    italic: Option<bool>,
    underline: bool,
    raised: i32,
    extra: usize,
    font: Option<u16>,
}

#[derive(Clone, Default)]
struct Block {
    kind: u32,
    text: Vec<u16>,
    lines: Vec<Line>,
    runs: Vec<(usize, Look)>,
    links: Vec<(usize, usize, u32)>,
    marks: Vec<(usize, bool)>,
}

#[derive(Clone, Copy)]
struct Rect {
    left: f64,
    top: f64,
    right: f64,
    bottom: f64,
}

struct Deck {
    data: Vec<u8>,
    places: HashMap<u32, usize>,
    bullets: HashMap<u32, Vec<Option<bool>>>,
    fonts: Vec<String>,
    links: HashMap<u32, String>,
    number: usize,
}

struct Cursor<'a> {
    data: &'a [u8],
    at: usize,
}

impl Cursor<'_> {
    fn half(&mut self) -> Option<u16> {
        self.at += 2;
        half(self.data, self.at - 2)
    }

    fn word(&mut self) -> Option<u32> {
        self.at += 4;
        word(self.data, self.at - 4)
    }

    fn line(&mut self) -> Option<Option<bool>> {
        let mask = self.word()?;
        let mut bullet = None;
        if mask & 0xf != 0 {
            let flags = self.half()?;
            bullet = (mask & 1 != 0).then_some(flags & 1 != 0);
        }
        for (bit, size) in [
            (0x80, 2),
            (0x10, 2),
            (0x40, 2),
            (0x20, 4),
            (0x800, 2),
            (0x1000, 2),
            (0x2000, 2),
            (0x4000, 2),
            (0x100, 2),
            (0x400, 2),
            (0x8000, 2),
        ] {
            if mask & bit != 0 {
                self.at += size;
            }
        }
        if mask & 0x10_0000 != 0 {
            let count = usize::from(self.half()?);
            self.at += count * 4;
        }
        for bits in [0x1_0000, 0xe_0000, 0x20_0000] {
            if mask & bits != 0 {
                self.at += 2;
            }
        }
        Some(bullet)
    }

    fn look(&mut self) -> Option<Look> {
        let mask = self.word()?;
        let mut look = Look::default();
        if mask & 0xffff != 0 {
            let flags = self.half()?;
            look.bold = (mask & 1 != 0).then_some(flags & 1 != 0);
            look.italic = (mask & 2 != 0).then_some(flags & 2 != 0);
            look.underline = mask & 4 != 0 && flags & 4 != 0;
            look.extra = usize::from(flags >> 10 & 15);
        }
        if mask & 0x1_0000 != 0 {
            look.font = self.half();
        }
        for (bit, size) in [
            (0x20_0000, 2),
            (0x40_0000, 2),
            (0x80_0000, 2),
            (0x2_0000, 2),
            (0x4_0000, 4),
        ] {
            if mask & bit != 0 {
                self.at += size;
            }
        }
        if mask & 0x8_0000 != 0 {
            look.raised = i32::from(self.half()? as i16);
        }
        Some(look)
    }
}

impl Block {
    fn read(&mut self, record: &Record<'_>) {
        match record.kind {
            0x0f9f => {
                self.kind = word(record.body, 0).unwrap_or(4);
            }
            0x0fa0 => {
                self.text = record
                    .body
                    .chunks_exact(2)
                    .map(|b| u16::from_le_bytes([b[0], b[1]]))
                    .collect();
            }
            0x0fa8 => self.text = record.body.iter().map(|b| u16::from(*b)).collect(),
            0x0fa1 => {
                self.styled(record.body);
            }
            0x0ff2 => {
                if let Some(id) = record.part(0x0ff3).and_then(|part| word(part.body, 4)) {
                    self.links.push((0, 0, id));
                }
            }
            kind if mark(kind) => {
                if let Some(at) = word(record.body, 0) {
                    self.marks.push((at as usize, kind == 0x0fd8));
                }
            }
            0x0fdf => {
                if let (Some(link), Some(from), Some(to)) = (
                    self.links.last_mut(),
                    word(record.body, 0),
                    word(record.body, 4),
                ) {
                    (link.0, link.1) = (from as usize, to as usize);
                }
            }
            _ => {}
        }
    }

    fn styled(&mut self, data: &[u8]) -> Option<()> {
        let whole = self.text.len() + 1;
        let mut cursor = Cursor { data, at: 0 };
        let mut total = 0;
        while total < whole {
            let count = cursor.word()? as usize;
            let depth = usize::from(cursor.half()?).min(8);
            let bullet = cursor.line()?;
            total += count.max(1);
            self.lines.push(Line {
                count,
                depth,
                bullet,
            });
        }
        total = 0;
        let mut index = 0;
        while total < whole {
            let count = cursor.word()? as usize;
            let mut look = cursor.look()?;
            index += look.extra.wrapping_sub(index) & 15;
            look.extra = index;
            total += count.max(1);
            self.runs.push((count, look));
        }
        Some(())
    }
}

fn blocks<'a>(records: impl Iterator<Item = Record<'a>>) -> Vec<Block> {
    let mut found: Vec<Block> = Vec::new();
    for record in records {
        if record.kind == 0x0f9f {
            found.push(Block::default());
        }
        if let Some(block) = found.last_mut() {
            block.read(&record);
        }
    }
    found
}

fn mark(kind: u16) -> bool {
    matches!(kind, 0x0fd8 | 0x0ff7..=0x0ffa | 0x1015)
}

fn marks(record: Record<'_>, depth: u32) -> (u64, u64) {
    match record.kind {
        0x0fd8 => (1, 1),
        kind if mark(kind) => (1, 0),
        _ if depth < NESTING => record
            .parts()
            .map(|part| marks(part, depth + 1))
            .fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1)),
        _ => (0, 0),
    }
}

fn spoken(record: Record<'_>, depth: u32) -> u64 {
    match record.kind {
        0x0fa0 => letters(&wide(record.body)),
        0x0fa8 => {
            let text: String = record.body.iter().map(|b| char::from(*b)).collect();
            letters(&text)
        }
        _ if depth < NESTING => record.parts().map(|part| spoken(part, depth + 1)).sum(),
        _ => 0,
    }
}

fn numbered(data: &[u8]) -> Vec<Option<(usize, u16)>> {
    let mut cursor = Cursor { data, at: 0 };
    let mut found = Vec::new();
    let mut entry = || -> Option<Option<(usize, u16)>> {
        let mask = cursor.word()?;
        if mask & 0x80_0000 != 0 {
            cursor.half()?;
        }
        let on = mask & 0x200_0000 != 0 && cursor.half()? != 0;
        let scheme = if mask & 0x100_0000 != 0 {
            Some((usize::from(cursor.half()?), cursor.half()?))
        } else {
            None
        };
        let mask = cursor.word()?;
        if mask & 0x10_0000 != 0 {
            cursor.word()?;
        }
        let mask = cursor.word()?;
        for (bit, size) in [(1, 2), (2, 2), (4, 2), (0x40, 2), (0x20, 4)] {
            if mask & bit != 0 {
                cursor.at += size;
            }
        }
        Some(scheme.filter(|_| on))
    };
    while let Some(scheme) = entry() {
        found.push(scheme);
        if found.len() > 1000 {
            break;
        }
    }
    found
}

fn anchor(record: &Record<'_>) -> Option<Rect> {
    let small = |at: usize| half(record.body, at).map(|v| f64::from(v as i16) * UNIT);
    let large = |at: usize| word(record.body, at).map(|v| f64::from(v as i32) * UNIT);
    match record.kind {
        0xf010 if record.body.len() >= 16 => Some(Rect {
            top: large(0)?,
            left: large(4)?,
            right: large(8)?,
            bottom: large(12)?,
        }),
        0xf010 => Some(Rect {
            top: small(0)?,
            left: small(2)?,
            right: small(4)?,
            bottom: small(6)?,
        }),
        0xf00f | 0xf009 => Some(Rect {
            left: large(0)?,
            top: large(4)?,
            right: large(8)?,
            bottom: large(12)?,
        }),
        _ => None,
    }
}

fn frame(name: &str, rect: Rect, inner: Option<Rect>) -> String {
    let side = |off: &str, ext: &str, r: Rect| {
        format!(
            "<{off} x=\"{:.0}\" y=\"{:.0}\"/><{ext} cx=\"{:.0}\" cy=\"{:.0}\"/>",
            r.left,
            r.top,
            r.right - r.left,
            r.bottom - r.top
        )
    };
    let inner = inner.map_or_else(String::new, |r| side("chOff", "chExt", r));
    format!(
        "<{name}><xfrm>{}{inner}</xfrm></{name}>",
        side("off", "ext", rect)
    )
}

fn columns(mut edges: Vec<f64>) -> Vec<f64> {
    edges.sort_by(f64::total_cmp);
    edges.dedup_by(|b, a| *b - *a < 0.5 * UNIT);
    edges
}

impl Deck {
    fn record(&self, at: usize) -> Option<Record<'_>> {
        escher::records(self.data.get(at..)?).next()
    }

    fn persisted(&self, id: u32) -> Option<Record<'_>> {
        self.record(*self.places.get(&id)?)
    }

    fn body(&self, block: &Block, schemes: &[Option<(usize, u16)>]) -> String {
        let mut out = String::from("<txBody>");
        let whole = block.text.len();
        let end = whole - block.text.iter().rev().take_while(|c| **c == 0x0d).count();
        let kinds = match block.kind {
            kind @ (5 | 7 | 8) => [kind, 1],
            6 => [6, 0],
            kind => [kind, kind],
        };
        let mut from = 0;
        while from < end {
            let to = block.text[from..end]
                .iter()
                .position(|c| *c == 0x0d)
                .map_or(end, |at| from + at);
            let mut reach = 0;
            let line = block.lines.iter().find(|line| {
                reach += line.count;
                from < reach
            });
            let line = line.or(block.lines.last()).cloned().unwrap_or_default();
            let bullet = line.bullet.unwrap_or_else(|| {
                kinds
                    .iter()
                    .find_map(|kind| *self.bullets.get(kind)?.get(line.depth)?)
                    .unwrap_or(false)
            });
            let scheme = schemes
                .get(self.look(block, from).0.extra)
                .copied()
                .flatten();
            let _ = write!(out, "<p><pPr lvl=\"{}\">", line.depth);
            match scheme.filter(|_| bullet) {
                Some((kind, start)) => {
                    let _ = write!(
                        out,
                        "<buAutoNum type=\"{}\" startAt=\"{start}\"/>",
                        SCHEMES.get(kind).unwrap_or(&"arabicPeriod")
                    );
                }
                None if bullet => out.push_str("<buChar char=\"•\"/>"),
                None => out.push_str("<buNone/>"),
            }
            out.push_str("</pPr>");
            self.runs(block, from, to, &mut out);
            out.push_str("</p>");
            from = to + 1;
        }
        out.push_str("</txBody>");
        out
    }

    fn look(&self, block: &Block, at: usize) -> (Look, usize) {
        let mut reach = 0;
        for (count, look) in &block.runs {
            reach += count;
            if at < reach {
                return (look.clone(), reach);
            }
        }
        (Look::default(), usize::MAX)
    }

    fn runs(&self, block: &Block, from: usize, to: usize, out: &mut String) {
        let mut at = from;
        while at < to {
            let (look, reach) = self.look(block, at);
            let mut end = reach.min(to);
            if let Some((_, counts)) = block.marks.iter().find(|mark| mark.0 == at) {
                if *counts {
                    let _ = write!(out, "<r><t>{}</t></r>", self.number);
                }
                at += 1;
                continue;
            }
            if let Some(next) = block
                .marks
                .iter()
                .map(|mark| mark.0)
                .find(|next| *next > at)
            {
                end = end.min(next);
            }
            let mut link = None;
            for (start, stop, id) in &block.links {
                if (*start..*stop).contains(&at) {
                    link = self.links.contains_key(id).then_some(*id);
                    end = end.min(*stop);
                } else if *start > at {
                    end = end.min(*start);
                }
            }
            let flag = |name: &str, value: Option<bool>| {
                value.map_or_else(String::new, |on| format!(" {name}=\"{}\"", u8::from(on)))
            };
            let mut properties = format!("<rPr{}{}", flag("b", look.bold), flag("i", look.italic));
            if look.underline {
                properties.push_str(" u=\"sng\"");
            }
            if look.raised != 0 {
                let _ = write!(properties, " baseline=\"{}\"", look.raised * 1000);
            }
            properties.push('>');
            if let Some(font) = look.font.and_then(|font| self.fonts.get(usize::from(font))) {
                let _ = write!(properties, "<latin typeface=\"{}\"/>", escaped(font));
            }
            if let Some(id) = link {
                let _ = write!(properties, "<hlinkClick id=\"l{id}\"/>");
            }
            properties.push_str("</rPr>");
            for (index, part) in block.text[at..end].split(|c| *c == 0x0b).enumerate() {
                if index > 0 {
                    out.push_str("<br/>");
                }
                if !part.is_empty() {
                    let _ = write!(
                        out,
                        "<r>{properties}<t>{}</t></r>",
                        escaped(&String::from_utf16_lossy(part))
                    );
                }
            }
            at = end;
        }
    }

    fn shape(&self, record: Record<'_>, outline: &[Block]) -> String {
        let mut rect = None;
        let mut block = None;
        let mut picture = false;
        let mut hidden = false;
        let mut described = String::new();
        let mut place = 0;
        let mut schemes = Vec::new();
        for part in record.parts() {
            match part.kind {
                0xf00a => {
                    hidden |= word(part.body, 4).is_some_and(|flags| flags & 8 != 0);
                    picture |= part.instance == 75;
                }
                0xf00f | 0xf010 => rect = anchor(&part),
                0xf00b => {
                    picture |= property(&part, 0x0104).is_some_and(|(value, _)| value != 0);
                    if let Some((_, text)) = property(&part, 0x0381) {
                        described = text;
                    }
                    hidden |= property(&part, 0x03bf)
                        .is_some_and(|(value, _)| value & 0x2_0002 == 0x2_0002);
                }
                0xf011 => {
                    for inner in part.parts() {
                        if inner.kind == 0x0bc3 {
                            place = inner.body.get(4).copied().unwrap_or(0);
                        }
                        for tag in inner.parts().filter(|r| r.kind == 0x138a) {
                            if let Some(atom) = tag.part(0x138b).and_then(|data| {
                                escher::records(data.body).find(|r| r.kind == 0x0fac)
                            }) {
                                schemes = numbered(atom.body);
                            }
                        }
                    }
                }
                0xf00d => {
                    let parts: Vec<Record<'_>> = escher::records(part.body).collect();
                    block = blocks(parts.iter().copied()).into_iter().next();
                    let index = parts
                        .iter()
                        .find(|r| r.kind == 0x0f9e)
                        .and_then(|r| word(r.body, 0));
                    if let Some(index) = index {
                        block = outline.get(index as usize).cloned();
                        if let Some(block) = &mut block {
                            for part in &parts {
                                if matches!(part.kind, 0x0ff2 | 0x0fdf) || mark(part.kind) {
                                    block.read(part);
                                }
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        let kind = match (place, block.as_ref().map(|block| block.kind)) {
            (_, Some(6)) | (3 | 15, _) => "ctrTitle",
            (_, Some(0)) | (1 | 13 | 17, _) => "title",
            (7, _) => "dt",
            (8, _) => "sldNum",
            (9, _) => "ftr",
            (10, _) => "hdr",
            (0, _) => "",
            (5 | 11, _) => return String::new(),
            _ => "body",
        };
        let name = if picture { "pic" } else { "sp" };
        let holder = if kind.is_empty() {
            String::new()
        } else {
            format!("<ph type=\"{kind}\"/>")
        };
        let body = block.map_or_else(String::new, |block| self.body(&block, &schemes));
        if body.is_empty() && !picture {
            return String::new();
        }
        let area = rect.map_or_else(String::new, |rect| frame("spPr", rect, None));
        format!(
            "<{name}><nvSpPr><cNvPr descr=\"{}\" hidden=\"{}\"/><nvPr>{holder}</nvPr></nvSpPr>{area}{body}</{name}>",
            escaped(&described),
            u8::from(hidden)
        )
    }

    fn group(&self, record: Record<'_>, outline: &[Block], depth: u32) -> String {
        if depth > NESTING {
            return String::new();
        }
        let mut parts = record.parts();
        let head = parts.next();
        let own = |kind: u16| head.and_then(|head| head.part(kind));
        let rect = own(0xf010)
            .or_else(|| own(0xf00f))
            .and_then(|part| anchor(&part));
        let inner = own(0xf009).and_then(|part| anchor(&part));
        let table = own(0xf122)
            .and_then(|part| property(&part, 0x039f))
            .is_some_and(|(value, _)| value & 1 != 0);
        if table && let Some(rect) = rect {
            return self.table(parts, rect, outline);
        }
        let mut body = String::new();
        for part in parts {
            match part.kind {
                0xf003 => body.push_str(&self.group(part, outline, depth + 1)),
                0xf004 => body.push_str(&self.shape(part, outline)),
                _ => {}
            }
        }
        match rect.filter(|_| depth > 0) {
            Some(rect) => format!("<grpSp>{}{body}</grpSp>", frame("grpSpPr", rect, inner)),
            None => body,
        }
    }

    fn table<'a>(
        &self,
        parts: impl Iterator<Item = Record<'a>>,
        rect: Rect,
        outline: &[Block],
    ) -> String {
        let mut cells = Vec::new();
        for part in parts.filter(|part| part.kind == 0xf004) {
            let line = part.part(0xf00a).is_some_and(|r| r.instance == 20);
            let Some(area) = part.part(0xf00f).and_then(|r| anchor(&r)).filter(|_| !line) else {
                continue;
            };
            let xml = self.shape(part, outline);
            let body = xml
                .find("<txBody>")
                .zip(xml.rfind("</txBody>"))
                .map_or("", |(from, to)| &xml[from..to + 9])
                .to_owned();
            cells.push((area, body));
        }
        let across = columns(cells.iter().flat_map(|(r, _)| [r.left, r.right]).collect());
        let down = columns(cells.iter().flat_map(|(r, _)| [r.top, r.bottom]).collect());
        let at = |edges: &[f64], edge: f64| {
            edges
                .partition_point(|own| *own <= edge + 0.5)
                .saturating_sub(1)
        };
        let (cols, rows) = (across.len().saturating_sub(1), down.len().saturating_sub(1));
        let mut slots = vec![vec![None; cols]; rows];
        for (index, (area, _)) in cells.iter().enumerate() {
            for (y, row) in slots
                .iter_mut()
                .enumerate()
                .take(at(&down, area.bottom))
                .skip(at(&down, area.top))
            {
                for slot in row
                    .iter_mut()
                    .take(at(&across, area.right))
                    .skip(at(&across, area.left))
                {
                    slot.get_or_insert((index, y));
                }
            }
        }
        let mut out = format!(
            "<graphicFrame>{}<graphic><graphicData><tbl><tblPr firstRow=\"1\"/>",
            frame("spPr", rect, None)
        );
        let mut shown = vec![false; cells.len()];
        for row in &slots {
            out.push_str("<tr>");
            for slot in row {
                let fresh = slot
                    .map(|(index, _)| index)
                    .filter(|index| !std::mem::replace(&mut shown[*index], true));
                match (fresh, slot) {
                    (Some(index), _) => {
                        let (area, body) = &cells[index];
                        let _ = write!(
                            out,
                            "<tc gridSpan=\"{}\" rowSpan=\"{}\">{body}</tc>",
                            at(&across, area.right) - at(&across, area.left),
                            at(&down, area.bottom) - at(&down, area.top)
                        );
                    }
                    (None, Some(_)) => out.push_str("<tc hMerge=\"1\"/>"),
                    (None, None) => out.push_str("<tc/>"),
                }
            }
            out.push_str("</tr>");
        }
        out.push_str("</tbl></graphicData></graphic></graphicFrame>");
        out
    }

    fn page(&self, slide: Record<'_>, outline: &[Block]) -> String {
        slide
            .part(0x040c)
            .and_then(|drawing| drawing.part(0xf002))
            .map(|drawing| {
                drawing
                    .parts()
                    .map(|part| match part.kind {
                        0xf003 => self.group(part, outline, 0),
                        0xf004 => self.shape(part, outline),
                        _ => String::new(),
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    fn master(&mut self, document: &Record<'_>) {
        let mut found: Vec<(u32, Vec<Option<bool>>)> = Vec::new();
        let mut take = |record: Record<'_>| {
            let mut cursor = Cursor {
                data: record.body,
                at: 0,
            };
            let count = cursor.half().unwrap_or(0).min(9);
            let mut levels: Vec<Option<bool>> = Vec::new();
            for _ in 0..count {
                if record.instance >= 5 {
                    cursor.half();
                }
                let above = levels.last().copied().flatten();
                let Some(bullet) = cursor.line() else {
                    break;
                };
                levels.push(bullet.or(above));
                if cursor.look().is_none() {
                    break;
                }
            }
            found.push((u32::from(record.instance), levels));
        };
        for list in document
            .parts()
            .filter(|r| r.kind == 0x0ff0 && r.instance == 1)
        {
            for id in list.parts().filter(|r| r.kind == 0x03f3) {
                let master = word(id.body, 0).and_then(|id| self.persisted(id));
                for part in master.into_iter().flat_map(|master| master.parts()) {
                    if part.kind == 0x0fa3 {
                        take(part);
                    }
                }
            }
        }
        for part in document
            .part(0x03f2)
            .into_iter()
            .flat_map(|environment| environment.parts())
            .filter(|part| part.kind == 0x0fa3)
        {
            take(part);
        }
        for (kind, levels) in found {
            self.bullets.entry(kind).or_insert(levels);
        }
    }
}

struct Listed {
    place: u32,
    id: u32,
    outline: Vec<Block>,
    count: u64,
    numbers: u64,
}

fn listed(document: &Record<'_>, instance: u16) -> Vec<Listed> {
    let mut found: Vec<Listed> = Vec::new();
    let mut held: Vec<Record<'_>> = Vec::new();
    let settle = |held: &mut Vec<Record<'_>>, found: &mut Vec<Listed>| {
        if let Some(last) = found.last_mut() {
            last.count = held.iter().map(|record| spoken(*record, 0)).sum();
            for record in held.iter() {
                let (gone, numbers) = marks(*record, 0);
                last.count = last.count.saturating_sub(gone);
                last.numbers += numbers;
            }
            last.outline = blocks(held.drain(..));
        }
        held.clear();
    };
    for list in document
        .parts()
        .filter(|r| r.kind == 0x0ff0 && r.instance == instance)
    {
        for record in list.parts() {
            if record.kind == 0x03f3 {
                settle(&mut held, &mut found);
                found.push(Listed {
                    place: word(record.body, 0).unwrap_or(0),
                    id: word(record.body, 12).unwrap_or(0),
                    outline: Vec::new(),
                    count: 0,
                    numbers: 0,
                });
            } else {
                held.push(record);
            }
        }
    }
    settle(&mut held, &mut found);
    found
}

fn opened(compound: &Compound) -> Result<(Deck, usize)> {
    let data = compound
        .stream(0, "PowerPoint Document")
        .context("The file holds no presentation")?;
    let user = compound.stream(0, "Current User").unwrap_or_default();
    if word(&user, 12) == Some(0xf3d1_c4df) {
        bail!("it is password-protected; supply an unlocked copy");
    }
    let mut deck = Deck {
        data,
        places: HashMap::new(),
        bullets: HashMap::new(),
        fonts: Vec::new(),
        links: HashMap::new(),
        number: 0,
    };
    let mut edit = word(&user, 16).unwrap_or(0) as usize;
    let mut main = None;
    let mut count = 0;
    while let Some(record) = deck.record(edit).filter(|r| r.kind == 0x0ff5) {
        count += 1;
        let before = word(record.body, 8).unwrap_or(0) as usize;
        let list = word(record.body, 12).unwrap_or(0) as usize;
        main = main.or(word(record.body, 16));
        let mut places = Vec::new();
        if let Some(list) = deck.record(list).filter(|r| r.kind == 0x1772) {
            let mut at = 0;
            while let Some(head) = word(list.body, at) {
                at += 4;
                for offset in 0..head >> 20 {
                    if let Some(place) = word(list.body, at) {
                        places.push(((head & 0xf_ffff) + offset, place as usize));
                    }
                    at += 4;
                }
            }
        }
        for (id, place) in places {
            deck.places.entry(id).or_insert(place);
        }
        if before == 0 || before >= edit || count > 10_000 {
            break;
        }
        edit = before;
    }
    let start = main
        .and_then(|id| deck.places.get(&id).copied())
        .context("the file is damaged")?;
    Ok((deck, start))
}

pub fn embedded(compound: &Compound) -> Vec<Vec<u8>> {
    let Ok((deck, start)) = opened(compound) else {
        return Vec::new();
    };
    let Some(list) = deck.record(start).and_then(|own| own.part(0x0409)) else {
        return Vec::new();
    };
    list.parts()
        .filter(|record| record.kind == 0x0fcc)
        .filter_map(|record| {
            let id = word(record.part(0x0fc3)?.body, 16)?;
            let stored = deck.persisted(id).filter(|own| own.kind == 0x1011)?;
            if stored.instance == 0 {
                return Some(stored.body.to_vec());
            }
            let size = word(stored.body, 0)? as usize;
            let packed = stored.body.get(4..)?;
            let mut data = Vec::with_capacity(size.min(packed.len().saturating_mul(32)));
            ZlibDecoder::new(packed)
                .take(PART)
                .read_to_end(&mut data)
                .ok()?;
            Some(data)
        })
        .collect()
}

pub fn read(compound: &Compound) -> Result<Document> {
    let (mut deck, start) = opened(compound)?;
    let held_data = deck.data.clone();
    let document = escher::records(held_data.get(start..).unwrap_or_default())
        .next()
        .filter(|r| r.kind == 0x03e8)
        .context("the file is damaged")?;
    deck.master(&document);
    deck.fonts = document
        .part(0x03f2)
        .and_then(|environment| environment.part(0x07d5))
        .into_iter()
        .flat_map(|fonts| fonts.parts())
        .filter(|font| font.kind == 0x0fb7)
        .map(|font| {
            let name = wide(font.body.get(..64).unwrap_or(font.body));
            name.split('\0').next().unwrap_or_default().to_owned()
        })
        .collect();
    for link in document
        .part(0x0409)
        .into_iter()
        .flat_map(|list| list.parts())
        .filter(|record| record.kind == 0x0fd7)
    {
        let id = link.part(0x0fd3).and_then(|atom| word(atom.body, 0));
        let target = link
            .parts()
            .find(|part| part.kind == 0x0fba && part.instance == 1)
            .map(|part| wide(part.body));
        if let (Some(id), Some(target)) = (id, target)
            && drawing::address(&target)
        {
            deck.links.insert(id, target);
        }
    }
    let size = |at: usize| {
        document
            .part(0x03e9)
            .and_then(|atom| word(atom.body, at))
            .map_or(0.0, |side| f64::from(side) * UNIT)
    };
    let links: String = deck
        .links
        .iter()
        .map(|(id, target)| {
            format!(
                "<Relationship Id=\"l{id}\" Type=\"/hyperlink\" TargetMode=\"External\" Target=\"{}\"/>",
                escaped(target)
            )
        })
        .collect();
    let notes = listed(&document, 2);
    let mut parts: HashMap<String, Vec<u8>> = HashMap::new();
    let (mut list, mut relations) = (String::new(), String::new());
    let mut doubts = Vec::new();
    for (at, slide) in listed(&document, 0).into_iter().enumerate() {
        let number = at + 1;
        let _ = write!(list, "<sldId r:id=\"s{number}\"/>");
        let _ = write!(
            relations,
            "<Relationship Id=\"s{number}\" Type=\"/slide\" Target=\"slides/slide{number}.xml\"/>"
        );
        deck.number = number;
        let Some(record) = deck.persisted(slide.place) else {
            doubts.push((number, slide.count, 0));
            continue;
        };
        let footer = record
            .part(0x0fd9)
            .or_else(|| {
                document
                    .parts()
                    .find(|part| part.kind == 0x0fd9 && part.instance == 3)
            })
            .filter(|list| {
                list.part(0x0fda)
                    .and_then(|atom| half(atom.body, 2))
                    .is_some_and(|flags| flags & 0x20 != 0)
            })
            .and_then(|list| {
                list.parts()
                    .find(|part| part.kind == 0x0fba && part.instance == 2)
            })
            .map(|part| wide(part.body))
            .unwrap_or_default();
        let mut shapes = deck.page(record, &slide.outline);
        if !footer.trim().is_empty() {
            let _ = write!(
                shapes,
                "<sp><nvSpPr><nvPr><ph type=\"ftr\"/></nvPr></nvSpPr><txBody><p><r><t>{}</t></r></p></txBody></sp>",
                escaped(&footer)
            );
        }
        let drawing = record.part(0x040c);
        let (gone, numbers) = drawing.map_or((0, 0), |r| marks(r, 0));
        let expected = (slide.count + drawing.map_or(0, |r| spoken(r, 0))).saturating_sub(gone)
            + (numbers + slide.numbers) * number.to_string().len() as u64
            + letters(&footer);
        let count = held(&shapes);
        if count != expected {
            doubts.push((number, expected, count));
        }
        let hidden = record
            .part(0x03f9)
            .and_then(|atom| half(atom.body, 10))
            .is_some_and(|flags| flags & 4 != 0);
        let xml = format!(
            "<sld show=\"{}\"><cSld><spTree>{shapes}</spTree></cSld></sld>",
            u8::from(!hidden)
        );
        parts.insert(format!("ppt/slides/slide{number}.xml"), xml.into_bytes());
        let mut own = links.clone();
        let note = record
            .part(0x03ef)
            .and_then(|atom| word(atom.body, 16))
            .filter(|id| *id != 0)
            .and_then(|id| notes.iter().find(|note| note.id == id))
            .and_then(|note| Some((deck.persisted(note.place)?, note)));
        if let Some((record, note)) = note {
            let shapes = deck.page(record, &note.outline);
            let xml = format!("<notes><cSld><spTree>{shapes}</spTree></cSld></notes>");
            parts.insert(
                format!("ppt/notesSlides/notesSlide{number}.xml"),
                xml.into_bytes(),
            );
            let _ = write!(
                own,
                "<Relationship Id=\"notes\" Type=\"/notesSlide\" Target=\"../notesSlides/notesSlide{number}.xml\"/>"
            );
        }
        parts.insert(
            format!("ppt/slides/_rels/slide{number}.xml.rels"),
            format!("<Relationships>{own}</Relationships>").into_bytes(),
        );
    }
    let whole = format!(
        "<presentation xmlns:r=\"r\"><sldSz cx=\"{:.0}\" cy=\"{:.0}\"/><sldIdLst>{list}</sldIdLst></presentation>",
        size(0),
        size(4)
    );
    parts.insert("ppt/presentation.xml".to_owned(), whole.into_bytes());
    parts.insert(
        "ppt/_rels/presentation.xml.rels".to_owned(),
        format!("<Relationships>{relations}</Relationships>").into_bytes(),
    );
    let mut document = pptx::read(Package::made(parts), "ppt/presentation.xml", "ppt")?;
    for (page, expected, count) in doubts {
        document.doubt(
            page - 1,
            format!("{expected} characters in the file and {count} after reading"),
        );
    }
    Ok(document)
}
