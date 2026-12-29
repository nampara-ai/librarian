use super::{
    build::letters,
    charset, docx,
    draft::{self, Draft, Merge, Revision, Row, Story, escaped},
    styles::{self, Ground, Look, Shade, Shape},
};
use anyhow::Result;
use encoding_rs::Encoding;
use librarian_core::layout::{Document, Placed};
use std::{collections::HashMap, fmt::Write};

const LEVELS: usize = 9;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Place {
    Text,
    Code,
    Skip,
    Fonts,
    Colors,
    Styles,
    Lists,
    LevelText,
    Uses,
    Name,
    Value,
    Picture,
    Label,
    Entry,
    Formula,
    Gather,
}

#[derive(Clone, Copy, Default, PartialEq)]
struct Ink {
    bold: bool,
    italic: bool,
    underline: bool,
    strike: bool,
    double: bool,
    caps: bool,
    hidden: bool,
    highlight: bool,
    marker: i32,
    backing: i32,
    color: i32,
    raised: i8,
    size: Option<u32>,
    font: Option<i32>,
    style: Option<i32>,
    deleted: bool,
    revised: bool,
    editors: [i32; 2],
    edited: [i32; 2],
}

#[derive(Clone, Copy, Default)]
struct Setting {
    style: Option<i32>,
    outline: Option<u8>,
    list: Option<i32>,
    depth: u8,
    inside: bool,
    nesting: Option<usize>,
    break_before: bool,
    dropped: bool,
    placed: Option<Placed>,
}

#[derive(Clone, Copy)]
struct State {
    place: Place,
    ink: Ink,
    setting: Setting,
    fallback: usize,
    page: &'static Encoding,
    paired: bool,
    outer: Place,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum End {
    None,
    Field,
    Shape,
    Note(bool),
    Margin(bool),
    Picture,
    Style,
    Font,
    Level,
    List,
    Use,
    Label,
    Form,
    Formula,
    Element(bool),
    Editors,
    Author,
    Date,
    Number,
    Edge(bool),
    Remark,
}

#[derive(Default)]
struct Sheet {
    story: Story,
    line: String,
    held: String,
    ink: Ink,
    row: Row,
    down: Merge,
    across: Merge,
    label: String,
    begun: Vec<usize>,
}

#[derive(Clone, Default)]
struct Level {
    format: i32,
    start: i32,
    text: String,
}

#[derive(Default)]
struct List {
    id: i32,
    levels: Vec<Level>,
}

#[derive(Default)]
struct Picture {
    width: i32,
    height: i32,
    description: String,
}

#[derive(Default)]
struct Form {
    kind: i32,
    result: i32,
    usual: i32,
    entries: Vec<String>,
}

struct Reader<'a> {
    data: &'a [u8],
    at: usize,
    states: Vec<(State, End)>,
    now: State,
    end: End,
    sheets: Vec<Sheet>,
    sheet: Sheet,
    raw: Vec<u8>,
    skip: usize,
    starred: bool,
    opened: bool,
    usual: &'static Encoding,
    fonts: HashMap<i32, (String, i32)>,
    colors: Vec<Option<[i32; 3]>>,
    paint: Option<[i32; 3]>,
    font: i32,
    styles: String,
    style: (char, i32, Option<i32>),
    lists: Vec<List>,
    uses: String,
    using: (i32, Vec<(usize, Option<i32>)>),
    buffer: String,
    name: String,
    picture: Picture,
    form: Form,
    labels: Vec<String>,
    formula: String,
    names: Vec<String>,
    draft: Draft,
    fresh: bool,
    editors: Vec<String>,
    author: String,
    date: String,
    number: String,
    count: u64,
}

pub fn sheeted(charset: i32) -> Option<u32> {
    Some(match charset {
        77 => 10000,
        128 => 932,
        129 => 949,
        134 => 936,
        136 => 950,
        161 => 1253,
        162 => 1254,
        163 => 1258,
        177 => 1255,
        178 => 1256,
        186 => 1257,
        204 => 1251,
        222 => 874,
        238 => 1250,
        _ => return None,
    })
}

fn valued(name: &str) -> bool {
    matches!(
        name,
        "chr"
            | "pos"
            | "begChr"
            | "endChr"
            | "sepChr"
            | "degHide"
            | "subHide"
            | "supHide"
            | "type"
            | "limLoc"
            | "grow"
            | "shp"
            | "jc"
            | "vertJc"
            | "baseJc"
            | "count"
            | "mcJc"
            | "sty"
            | "scr"
            | "nor"
            | "maxDist"
            | "objDist"
            | "rSpRule"
            | "rSp"
    )
}

pub fn is(head: &[u8]) -> bool {
    let start = head
        .iter()
        .position(|b| !b.is_ascii_whitespace() && *b != 0xef && *b != 0xbb && *b != 0xbf)
        .unwrap_or(0);
    head[start..].starts_with(b"{\\rtf") || head[start..].starts_with(b"{\\urtf")
}

pub fn read(data: &[u8], marked: bool) -> Result<Document> {
    let usual = charset::page(1252);
    let mut reader = Reader {
        data,
        at: 0,
        states: Vec::new(),
        now: State {
            place: Place::Text,
            ink: Ink::default(),
            setting: Setting::default(),
            fallback: 1,
            page: usual,
            paired: false,
            outer: Place::Text,
        },
        end: End::None,
        sheets: Vec::new(),
        sheet: Sheet::default(),
        raw: Vec::new(),
        skip: 0,
        starred: false,
        opened: false,
        usual,
        fonts: HashMap::new(),
        colors: Vec::new(),
        paint: None,
        font: 0,
        styles: String::new(),
        style: ('s', 0, None),
        lists: Vec::new(),
        uses: String::new(),
        using: (0, Vec::new()),
        buffer: String::new(),
        name: String::new(),
        picture: Picture::default(),
        form: Form::default(),
        labels: Vec::new(),
        formula: String::new(),
        names: Vec::new(),
        draft: Draft::default(),
        fresh: true,
        editors: Vec::new(),
        author: String::new(),
        date: String::new(),
        number: String::new(),
        count: 0,
    };
    reader.walk();
    reader.finish(marked)
}

impl Reader<'_> {
    fn finish(mut self, marked: bool) -> Result<Document> {
        self.settle();
        while !self.states.is_empty() {
            self.close();
        }
        self.settle();
        if !self.sheet.line.is_empty() || !self.sheet.held.is_empty() {
            self.paragraph("");
        }
        let mut numbering = String::new();
        for list in &self.lists {
            let _ = write!(numbering, "<abstractNum abstractNumId=\"{}\">", list.id);
            for (depth, level) in list.levels.iter().enumerate() {
                let _ = write!(
                    numbering,
                    "<lvl ilvl=\"{depth}\"><start val=\"{}\"/><numFmt val=\"{}\"/><lvlText val=\"{}\"/></lvl>",
                    level.start,
                    match level.format {
                        1 => "upperRoman",
                        2 => "lowerRoman",
                        3 => "upperLetter",
                        4 => "lowerLetter",
                        5 => "ordinal",
                        6 => "cardinalText",
                        7 => "ordinalText",
                        22 => "decimalZero",
                        23 => "bullet",
                        255 => "none",
                        _ => "decimal",
                    },
                    escaped(&level.text)
                );
            }
            numbering.push_str("</abstractNum>");
        }
        numbering.push_str(&self.uses);
        for (at, label) in self.labels.iter().enumerate() {
            let bullet = !label.contains(|c: char| c.is_alphanumeric());
            let _ = write!(
                numbering,
                "<abstractNum abstractNumId=\"label{at}\"><lvl ilvl=\"0\"><numFmt val=\"{}\"/><lvlText val=\"{}\"/></lvl></abstractNum><num numId=\"label{at}\"><abstractNumId val=\"label{at}\"/></num>",
                if bullet { "bullet" } else { "none" },
                escaped(label)
            );
        }
        let mut draft = self.draft;
        draft.body = std::mem::take(&mut self.sheet.story).finish();
        draft.styles = self.styles;
        draft.numbering = numbering;
        draft.expected = Some(self.count);
        let question = draft.doubt();
        let mut document = docx::read(draft.package(), "word/document.xml", "rtf", marked)?;
        if let Some(text) = question {
            document.doubt(0, text);
        }
        Ok(document)
    }

    fn walk(&mut self) {
        while let Some(byte) = self.data.get(self.at).copied() {
            self.at += 1;
            match byte {
                b'{' => self.open(),
                b'}' => {
                    self.settle();
                    if self.states.is_empty() {
                        break;
                    }
                    self.close();
                    if self.states.is_empty() {
                        break;
                    }
                }
                b'\\' => self.control(),
                b'\r' | b'\n' => {}
                0 => {}
                byte => self.byte(byte),
            }
        }
    }

    fn open(&mut self) {
        self.settle();
        self.skip = 0;
        self.states.push((self.now, self.end));
        self.end = End::None;
        if self.now.place == Place::Skip {
            self.now.outer = Place::Skip;
        }
        if self.now.paired {
            self.now.paired = false;
            self.now.outer = self.now.place;
            self.now.place = Place::Skip;
        }
        self.opened = true;
        self.starred = false;
        if self.now.place == Place::Formula {
            self.names.push(String::new());
            self.end = End::Element(false);
        }
    }

    fn close(&mut self) {
        let Some((state, end)) = self.states.pop() else {
            return;
        };
        let ended = std::mem::replace(&mut self.end, end);
        self.finished(ended);
        self.now = state;
        self.skip = 0;
        self.opened = false;
        self.starred = false;
    }

    fn finished(&mut self, end: End) {
        match end {
            End::None => {}
            End::Field => {
                self.pour();
                self.sheet
                    .line
                    .push_str("<r><fldChar fldCharType=\"end\"/></r>");
                self.sheet.begun.pop();
            }
            End::Shape => {
                let inner = self.leave();
                let _ = write!(
                    self.sheet.line,
                    "<r><pict><txbxContent>{inner}</txbxContent></pict></r>"
                );
            }
            End::Note(ending) => {
                let inner = self.leave();
                let (notes, name) = if ending {
                    (&mut self.draft.end_notes, "endnote")
                } else {
                    (&mut self.draft.notes, "footnote")
                };
                let _ = write!(
                    self.sheet.line,
                    "<r><{name}Reference id=\"{}\"/></r>",
                    notes.len()
                );
                notes.push(inner);
            }
            End::Margin(head) => {
                let inner = self.leave();
                let place = if head {
                    &mut self.draft.headers
                } else {
                    &mut self.draft.footers
                };
                if place.contains(&inner) {
                    self.count -= draft::held(&inner);
                } else {
                    place.push(inner);
                }
            }
            End::Picture => {
                let picture = std::mem::take(&mut self.picture);
                if self.text_like() {
                    self.pour();
                    let _ = write!(
                        self.sheet.line,
                        "<r><drawing><extent cx=\"{}\" cy=\"{}\"/><docPr descr=\"{}\"/><blip/></drawing></r>",
                        i64::from(picture.width) * 635,
                        i64::from(picture.height) * 635,
                        escaped(&picture.description)
                    );
                }
            }
            End::Editors => {
                let names = std::mem::take(&mut self.buffer);
                self.editors = names
                    .split(';')
                    .map(|name| name.trim().to_owned())
                    .collect();
            }
            End::Author => self.author = std::mem::take(&mut self.buffer).trim().to_owned(),
            End::Date => {
                let stamp = std::mem::take(&mut self.buffer);
                let stamp = stamp.trim().parse::<i32>().unwrap_or(0);
                self.date = draft::moment(stamp as u32);
            }
            End::Number => self.number = std::mem::take(&mut self.buffer).trim().to_owned(),
            End::Edge(end) => {
                self.pour();
                let name = if end { "End" } else { "Start" };
                let id = std::mem::take(&mut self.buffer);
                let id = escaped(id.trim());
                let _ = write!(self.sheet.line, "<commentRange{name} id=\"{id}\"/>");
            }
            End::Remark => {
                let inner = self.leave();
                let mut id = std::mem::take(&mut self.number);
                if id.is_empty() {
                    id = format!("n{}", self.draft.comments.len());
                }
                let (author, date) = (&self.author, &self.date);
                self.draft
                    .comments
                    .push(draft::comment(&id, author, date, &inner));
                self.author.clear();
                self.date.clear();
                let mark = format!("<commentReference id=\"{}\"/>", escaped(&id));
                draft::run(&mut self.sheet.line, None, &mark);
            }
            End::Font => {
                let name = std::mem::take(&mut self.buffer);
                let name = name.trim().trim_end_matches(';').to_owned();
                if let Some(font) = self.fonts.get_mut(&self.font)
                    && !name.is_empty()
                {
                    font.0 = name;
                }
            }
            End::Style => self.styled(),
            End::Level => {
                let raw = std::mem::take(&mut self.buffer);
                let mut signs = raw.chars();
                let count = signs.next().map_or(0, |c| c as usize);
                let text = signs
                    .take(count)
                    .map(|c| match c as u32 {
                        place @ 0..=8 => format!("%{}", place + 1),
                        _ => c.to_string(),
                    })
                    .collect();
                if let Some(level) = self.level() {
                    level.text = text;
                }
            }
            End::List => {}
            End::Use => {
                let (id, levels) = std::mem::take(&mut self.using);
                let _ = write!(
                    self.uses,
                    "<num numId=\"{}\"><abstractNumId val=\"{id}\"/>",
                    self.font
                );
                for (depth, start) in levels {
                    if let Some(start) = start {
                        let _ = write!(
                            self.uses,
                            "<lvlOverride ilvl=\"{depth}\"><startOverride val=\"{start}\"/></lvlOverride>"
                        );
                    }
                }
                self.uses.push_str("</num>");
            }
            End::Label => {
                self.sheet.label = std::mem::take(&mut self.buffer).trim().to_owned();
            }
            End::Form => self.formed(),
            End::Formula => {
                let formula = std::mem::take(&mut self.formula);
                self.pour();
                let _ = write!(self.sheet.line, "<oMath>{formula}</oMath>");
            }
            End::Element(_) => {
                let name = self.names.pop().unwrap_or_default();
                if valued(&name) {
                    let text = std::mem::take(&mut self.buffer);
                    let _ = write!(self.formula, "<{name} val=\"{}\"/>", escaped(text.trim()));
                } else if !name.is_empty() {
                    let _ = write!(self.formula, "</{name}>");
                }
            }
        }
    }

    fn text_like(&self) -> bool {
        matches!(self.now.outer, Place::Text)
    }

    fn formed(&mut self) {
        let form = std::mem::take(&mut self.form);
        let result = if form.result == 25 {
            form.usual
        } else {
            form.result
        };
        let xml = match form.kind {
            1 => format!(
                "<ffData><checkBox><checked val=\"{}\"/></checkBox></ffData>",
                u8::from(result != 0)
            ),
            2 => {
                let entries: String = form
                    .entries
                    .iter()
                    .map(|entry| format!("<listEntry val=\"{}\"/>", escaped(entry)))
                    .collect();
                format!("<ffData><ddList><result val=\"{result}\"/>{entries}</ddList></ffData>")
            }
            _ => return,
        };
        if let Some(at) = self.sheet.begun.last().copied()
            && at <= self.sheet.line.len()
        {
            self.sheet.line.insert_str(at, &xml);
        }
    }

    fn enter(&mut self, end: End) {
        self.pour();
        self.sheets.push(std::mem::take(&mut self.sheet));
        self.end = end;
        self.now.place = Place::Text;
        self.now.outer = Place::Text;
        self.now.ink = Ink::default();
        self.now.setting = Setting::default();
    }

    fn leave(&mut self) -> String {
        self.pour();
        if !self.sheet.line.is_empty() {
            self.paragraph("");
        }
        let outer = self.sheets.pop().unwrap_or_default();
        std::mem::replace(&mut self.sheet, outer).story.finish()
    }

    fn styled(&mut self) {
        let name = std::mem::take(&mut self.buffer);
        let name = name.trim().trim_end_matches(';').trim();
        if name.is_empty() {
            return;
        }
        let (kind, id, based) = self.style;
        let _ = write!(
            self.styles,
            "<style type=\"{}\" default=\"{}\" styleId=\"{kind}{id}\"><name val=\"{}\"/>",
            if kind == 's' {
                "paragraph"
            } else {
                "character"
            },
            u8::from(kind == 's' && id == 0),
            escaped(name.split(',').next().unwrap_or(name))
        );
        if let Some(based) = based.filter(|based| *based != 222 && *based != id) {
            let _ = write!(self.styles, "<basedOn val=\"{kind}{based}\"/>");
        }
        self.styles.push_str("</style>");
    }

    fn level(&mut self) -> Option<&mut Level> {
        self.lists.last_mut()?.levels.last_mut()
    }

    fn byte(&mut self, byte: u8) {
        self.opened = false;
        self.starred = false;
        if self.skip > 0 {
            self.skip -= 1;
            return;
        }
        if !matches!(self.now.place, Place::Skip | Place::Picture | Place::Uses) {
            self.raw.push(byte);
        }
    }

    fn settle(&mut self) {
        if self.raw.is_empty() {
            return;
        }
        let raw = std::mem::take(&mut self.raw);
        let symbolic = self
            .now
            .ink
            .font
            .and_then(|font| self.fonts.get(&font))
            .is_some_and(|font| font.1 == 2);
        if symbolic && matches!(self.now.place, Place::Text | Place::Label) {
            let text: String = raw
                .iter()
                .map(|b| match b {
                    0..=0x20 => char::from(*b),
                    b => char::from_u32(0xf000 + u32::from(*b)).unwrap_or(' '),
                })
                .collect();
            self.text(&text);
            return;
        }
        let page = self.now.page;
        let text = page.decode_without_bom_handling(&raw).0;
        self.text(&text);
    }

    fn text(&mut self, text: &str) {
        match self.now.place {
            Place::Text => {
                let count = letters(text);
                if self.now.ink != self.sheet.ink {
                    self.pour();
                    self.sheet.ink = self.now.ink;
                }
                self.count += count;
                self.sheet.held.push_str(text);
            }
            Place::Code => {
                let _ = write!(
                    self.sheet.line,
                    "<r><instrText>{}</instrText></r>",
                    escaped(text)
                );
            }
            Place::Name => self.name.push_str(text),
            Place::Value if self.name.trim() == "wzDescription" => {
                self.picture.description.push_str(text);
            }
            Place::Entry => {
                if let Some(entry) = self.form.entries.last_mut() {
                    entry.push_str(text);
                }
            }
            Place::Formula => {
                let name = self.names.last().map_or("", String::as_str);
                if valued(name) {
                    self.buffer.push_str(text);
                } else if name == "r" {
                    let _ = write!(self.formula, "<t>{}</t>", escaped(text));
                }
            }
            Place::Colors => {
                for _ in text.matches(';') {
                    self.colors.push(self.paint.take());
                }
            }
            Place::Fonts | Place::Styles | Place::Label | Place::LevelText | Place::Gather => {
                self.buffer.push_str(text);
            }
            _ => {}
        }
    }

    fn pour(&mut self) {
        self.settle();
        if self.sheet.held.is_empty() {
            return;
        }
        let ink = self.sheet.ink;
        let dark = |at: i32| {
            let at = usize::try_from(at).ok().filter(|at| *at > 0)?;
            let parts = self.colors.get(at).copied().flatten()?;
            Some(parts.iter().all(|part| *part <= styles::DARK))
        };
        let look = Look {
            bold: ink.bold.then_some(true),
            italic: ink.italic.then_some(true),
            caps: ink.caps.then_some(true),
            strike: (ink.strike || ink.double).then_some(true),
            hidden: ink.hidden.then_some(true),
            underline: ink.underline.then_some(true),
            highlight: ink.highlight.then_some(true),
            raised: (ink.raised != 0).then_some(ink.raised),
            size: ink.size,
            font: ink
                .font
                .and_then(|font| self.fonts.get(&font))
                .map(|font| font.0.clone()),
            ink: dark(ink.color).map(|dark| if dark { Shade::Dark } else { Shade::Light }),
            ground: if dark(ink.marker) == Some(true) {
                Some(Ground::Highlighted)
            } else if ink.marker == 0 && dark(ink.backing) == Some(true) {
                Some(Ground::Shaded)
            } else {
                None
            },
        };
        let style = ink.style.map(|id| format!("c{id}"));
        let properties = draft::look(&look, style.as_deref());
        let revision = self.revision(ink);
        draft::text(
            &mut self.sheet.line,
            &mut self.sheet.held,
            &properties,
            revision.as_ref(),
        );
    }

    fn mark(&mut self, xml: &str) {
        if self.now.place != Place::Text {
            return;
        }
        self.pour();
        let revision = self.revision(self.now.ink);
        draft::run(&mut self.sheet.line, revision.as_ref(), xml);
    }

    fn revision(&self, ink: Ink) -> Option<Revision> {
        let side = usize::from(ink.deleted);
        (ink.deleted || ink.revised).then(|| Revision {
            gone: ink.deleted,
            author: usize::try_from(ink.editors[side])
                .ok()
                .and_then(|at| self.editors.get(at))
                .cloned()
                .unwrap_or_default(),
            date: draft::moment(ink.edited[side] as u32),
        })
    }

    fn gather(&mut self, end: End) {
        self.now.place = Place::Gather;
        self.buffer.clear();
        self.end = end;
    }

    fn deep(&self) -> usize {
        let setting = self.now.setting;
        match setting.nesting {
            Some(depth) if setting.inside || depth > 0 => depth.min(20),
            _ => usize::from(setting.inside),
        }
    }

    fn paragraph(&mut self, extra: &str) {
        let depth = self.deep();
        self.placed(depth, extra);
    }

    fn placed(&mut self, depth: usize, extra: &str) {
        self.pour();
        let setting = self.now.setting;
        let label = std::mem::take(&mut self.sheet.label);
        let mut list = setting
            .list
            .filter(|list| *list != 0 || label.is_empty())
            .map(|list| list.to_string());
        if list.is_none() && !label.is_empty() {
            let at = self
                .labels
                .iter()
                .position(|known| *known == label)
                .unwrap_or_else(|| {
                    self.labels.push(label);
                    self.labels.len() - 1
                });
            list = Some(format!("label{at}"));
        }
        let shape = Shape {
            outline: setting.outline,
            depth: list.is_some().then_some(setting.depth),
            list,
            break_before: setting.break_before.then_some(true),
            placed: setting.placed,
        };
        let mut properties = String::new();
        if let Some(style) = setting.style {
            let _ = write!(properties, "<pStyle val=\"s{style}\"/>");
        }
        properties.push_str(&draft::shape(&shape));
        if setting.dropped {
            properties.push_str("<framePr dropCap=\"drop\"/>");
        }
        properties.push_str(extra);
        if self.now.ink.deleted && extra.is_empty() {
            properties.push_str("<rPr><del/></rPr>");
        }
        let line = std::mem::take(&mut self.sheet.line);
        self.sheet.begun.clear();
        self.sheet.story.paragraph(depth, &properties, &line);
    }

    fn sign(&mut self, c: char) {
        self.opened = false;
        if self.skip > 0 {
            self.skip -= 1;
            return;
        }
        self.settle();
        self.text(c.encode_utf8(&mut [0; 4]));
    }

    fn control(&mut self) {
        let Some(first) = self.data.get(self.at).copied() else {
            return;
        };
        if !first.is_ascii_alphabetic() {
            self.at += 1;
            match first {
                b'\'' => {
                    let code = self
                        .data
                        .get(self.at..self.at + 2)
                        .and_then(|code| std::str::from_utf8(code).ok())
                        .and_then(|code| u8::from_str_radix(code, 16).ok());
                    if let Some(code) = code {
                        self.at += 2;
                        self.byte(code);
                    }
                }
                b'*' => self.starred = self.opened,
                b'~' => self.sign('\u{a0}'),
                b'_' => {
                    self.settle();
                    if self.skip > 0 {
                        self.skip -= 1;
                    } else {
                        self.mark("<noBreakHyphen/>");
                    }
                }
                b'-' | b'|' | b':' => {}
                b'\r' | b'\n' => self.word("par", None),
                b'\t' => self.word("tab", None),
                byte => self.byte(byte),
            }
            return;
        }
        let from = self.at;
        while self.data.get(self.at).is_some_and(u8::is_ascii_alphabetic) {
            self.at += 1;
        }
        let name = std::str::from_utf8(&self.data[from..self.at]).unwrap_or_default();
        let start = self.at;
        if self.data.get(self.at) == Some(&b'-') {
            self.at += 1;
        }
        while self.data.get(self.at).is_some_and(u8::is_ascii_digit) {
            self.at += 1;
        }
        let number = std::str::from_utf8(&self.data[start..self.at])
            .ok()
            .and_then(|text| text.parse::<i64>().ok())
            .map(|value| value.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32);
        if self.data.get(self.at) == Some(&b' ') {
            self.at += 1;
        }
        if name == "bin" {
            let count = number.unwrap_or(0).max(0) as usize;
            self.at = self.at.saturating_add(count).min(self.data.len());
            return;
        }
        let name = name.to_owned();
        if self.skip > 0 && name != "u" {
            self.skip -= 1;
            return;
        }
        self.word(&name, number);
    }

    fn word(&mut self, name: &str, number: Option<i32>) {
        let starred = std::mem::take(&mut self.starred);
        let opened = std::mem::take(&mut self.opened);
        if name == "u" {
            self.unicode(number.unwrap_or(0));
            return;
        }
        if name == "ud" && self.now.place == Place::Skip {
            self.now.place = self.now.outer;
            return;
        }
        if self.now.place == Place::Skip {
            return;
        }
        self.settle();
        if self.now.place == Place::Formula {
            if opened && let Some(name) = name.strip_prefix('m') {
                if !valued(name) {
                    let _ = write!(self.formula, "<{name}>");
                }
                if let Some(last) = self.names.last_mut() {
                    name.clone_into(last);
                }
            }
            return;
        }
        if self.destination(name, starred) {
            return;
        }
        if starred {
            self.now.place = Place::Skip;
            return;
        }
        match self.now.place {
            Place::Fonts => self.font_word(name, number),
            Place::Colors => {
                let part = ["red", "green", "blue"]
                    .iter()
                    .position(|part| *part == name);
                if let Some(part) = part {
                    self.paint.get_or_insert_default()[part] = number.unwrap_or(0);
                }
            }
            Place::Styles => self.style_word(name, number),
            Place::Lists | Place::Uses => self.list_word(name, number),
            Place::Picture => match name {
                "picwgoal" => self.picture.width = number.unwrap_or(0),
                "pichgoal" => self.picture.height = number.unwrap_or(0),
                "picscalex" => {
                    self.picture.width = self.picture.width * number.unwrap_or(100) / 100;
                }
                "picscaley" => {
                    self.picture.height = self.picture.height * number.unwrap_or(100) / 100;
                }
                _ => {}
            },
            Place::Name | Place::Value | Place::Entry => {
                if name.starts_with("ff") {
                    self.special(name, number);
                }
            }
            _ => {
                if !self.look(name, number) && !self.shape(name, number) {
                    self.special(name, number);
                }
            }
        }
    }

    fn unicode(&mut self, number: i32) {
        self.opened = false;
        self.settle();
        self.skip = 0;
        if self.now.place == Place::Skip {
            return;
        }
        let unit = number as u16;
        let mut sign = char::from_u32(u32::from(unit));
        if (0xd800..0xdc00).contains(&unit) {
            let mut at = self.at;
            let mut passed = 0;
            while passed < 12 {
                match self.data.get(at..) {
                    Some([b'\\', b'u', rest @ ..])
                        if rest
                            .first()
                            .is_some_and(|b| *b == b'-' || b.is_ascii_digit()) =>
                    {
                        let end = rest
                            .iter()
                            .skip(1)
                            .position(|b| !b.is_ascii_digit())
                            .map_or(rest.len(), |end| end + 1);
                        let low = std::str::from_utf8(&rest[..end])
                            .ok()
                            .and_then(|text| text.parse::<i32>().ok())
                            .map(|low| low as u16);
                        if let Some(low) = low {
                            sign = char::decode_utf16([unit, low]).next().and_then(Result::ok);
                            self.at = at + 2 + end;
                            if self.data.get(self.at) == Some(&b' ') {
                                self.at += 1;
                            }
                        }
                        break;
                    }
                    Some(_) => at += 1,
                    None => break,
                }
                passed += 1;
            }
        }
        let sign = sign.unwrap_or('\u{fffd}');
        self.text(sign.encode_utf8(&mut [0; 4]));
        self.skip = self.now.fallback;
    }

    fn destination(&mut self, name: &str, starred: bool) -> bool {
        match name {
            "fonttbl" => self.now.place = Place::Fonts,
            "colortbl" => self.now.place = Place::Colors,
            "stylesheet" => self.now.place = Place::Styles,
            "listtable" => self.now.place = Place::Lists,
            "listoverridetable" => self.now.place = Place::Uses,
            "list" if self.now.place == Place::Lists => {
                self.lists.push(List::default());
                self.end = End::List;
            }
            "listlevel" if self.now.place == Place::Lists => {
                if let Some(list) = self.lists.last_mut()
                    && list.levels.len() < LEVELS
                {
                    list.levels.push(Level {
                        start: 1,
                        ..Level::default()
                    });
                }
            }
            "leveltext" if self.now.place == Place::Lists => {
                self.now.place = Place::LevelText;
                self.buffer.clear();
                self.end = End::Level;
            }
            "listoverride" if self.now.place == Place::Uses => {
                self.using = (0, Vec::new());
                self.end = End::Use;
            }
            "lfolevel" if self.now.place == Place::Uses => {
                let depth = self.using.1.len();
                self.using.1.push((depth, None));
            }
            "info" | "filetbl" | "nonshppict" | "nonesttables" | "objdata" | "shprslt"
            | "levelnumbers" | "listname" | "liststylename" | "panose" | "falt" | "datafield"
            | "bkmkstart" | "bkmkend" | "xe" | "tc" | "rxe" | "txe" | "listpicture" | "atnid"
            | "atnparent" | "atntime" | "pn" | "ftnsep" | "ftnsepc" | "ftncn" | "aftnsep"
            | "aftnsepc" | "aftncn" | "mmathPict" | "generator" => self.now.place = Place::Skip,
            "revtbl" => self.gather(End::Editors),
            "atnauthor" => self.gather(End::Author),
            "atndate" => self.gather(End::Date),
            "atnref" => self.gather(End::Number),
            "atrfstart" => self.gather(End::Edge(false)),
            "atrfend" => self.gather(End::Edge(true)),
            "annotation" => self.enter(End::Remark),
            "listtext" => {
                self.now.place = Place::Label;
                self.buffer.clear();
                self.end = End::Label;
            }
            "pntext" => {
                self.now.place = Place::Label;
                self.buffer.clear();
                self.end = End::Label;
            }
            "upr" => self.now.paired = true,
            "field" => {
                self.pour();
                self.sheet
                    .line
                    .push_str("<r><fldChar fldCharType=\"begin\">");
                self.sheet.begun.push(self.sheet.line.len());
                self.sheet.line.push_str("</fldChar></r>");
                self.end = End::Field;
            }
            "fldinst" => {
                self.pour();
                self.now.place = Place::Code;
            }
            "fldrslt" => {
                self.mark("<fldChar fldCharType=\"separate\"/>");
            }
            "formfield" => {
                self.form = Form::default();
                self.now.place = Place::Name;
                self.now.outer = Place::Entry;
                self.end = End::Form;
            }
            "fftype" | "ffres" | "ffdefres" => return false,
            "ffl" => {
                self.form.entries.push(String::new());
                self.now.place = Place::Entry;
            }
            "footnote" => self.enter(End::Note(false)),
            "header" | "headerl" | "headerr" | "headerf" => self.enter(End::Margin(true)),
            "footer" | "footerl" | "footerr" | "footerf" => self.enter(End::Margin(false)),
            "shptxt" | "dptxbxtext" => self.enter(End::Shape),
            "pict" => {
                self.now.outer = match self.now.place {
                    Place::Value => Place::Text,
                    place => place,
                };
                self.now.place = Place::Picture;
                self.picture = Picture::default();
                self.end = End::Picture;
            }
            "sn" => {
                self.name.clear();
                self.now.place = Place::Name;
            }
            "sv" => self.now.place = Place::Value,
            "moMath" => {
                self.now.place = Place::Formula;
                self.formula.clear();
                self.names.clear();
                self.end = End::Formula;
            }
            "shpinst" | "shp" | "picprop" | "shppict" | "nesttableprops" | "do" | "result"
            | "object" | "sp" | "mmath" | "moMathPara" | "ud" => {}
            _ if starred && matches!(self.now.place, Place::Styles) => return false,
            _ => return false,
        }
        true
    }

    fn font_word(&mut self, name: &str, number: Option<i32>) {
        match name {
            "f" => {
                self.font = number.unwrap_or(0);
                self.fonts.insert(self.font, (String::new(), 0));
                self.buffer.clear();
                self.end = End::Font;
            }
            "fcharset" => {
                let charset = number.unwrap_or(0);
                if let Some(font) = self.fonts.get_mut(&self.font) {
                    font.1 = charset;
                }
                self.now.page = sheeted(charset).map_or(self.usual, charset::page);
            }
            _ => {}
        }
    }

    fn style_word(&mut self, name: &str, number: Option<i32>) {
        match name {
            "s" | "cs" => {
                let kind = if name == "s" { 's' } else { 'c' };
                self.style = (kind, number.unwrap_or(0), None);
                self.end = End::Style;
            }
            "ts" | "ds" => self.now.place = Place::Skip,
            "sbasedon" => self.style.2 = number,
            _ => {
                if self.end == End::None && self.states.len() > 2 {
                    self.style = ('s', 0, None);
                    self.end = End::Style;
                }
            }
        }
    }

    fn list_word(&mut self, name: &str, number: Option<i32>) {
        let value = number.unwrap_or(0);
        match name {
            "listid" if self.now.place == Place::Lists => {
                if let Some(list) = self.lists.last_mut() {
                    list.id = value;
                }
            }
            "listid" => self.using.0 = value,
            "levelnfc" | "levelnfcn" => {
                if let Some(level) = self.level() {
                    level.format = value;
                }
            }
            "levelstartat" if self.now.place == Place::Uses => {
                if let Some(last) = self.using.1.last_mut() {
                    last.1 = Some(value);
                }
            }
            "levelstartat" => {
                if let Some(level) = self.level() {
                    level.start = value;
                }
            }
            "ls" => self.font = value,
            _ => {}
        }
    }

    fn look(&mut self, name: &str, number: Option<i32>) -> bool {
        let on = number != Some(0);
        let ink = &mut self.now.ink;
        match name {
            "plain" => {
                *ink = Ink::default();
                self.now.page = self.usual;
            }
            "b" => ink.bold = on,
            "i" => ink.italic = on,
            "ul" | "uldb" | "ulwave" | "uld" | "uldash" | "uldashd" | "uldashdd" | "ulth"
            | "ulw" | "ulhwave" | "ulldash" => ink.underline = on,
            "ulnone" => ink.underline = false,
            "strike" => ink.strike = on,
            "striked" => ink.double = on,
            "caps" => ink.caps = on,
            "v" => ink.hidden = on,
            "highlight" => {
                ink.marker = number.unwrap_or(0);
                ink.highlight = ink.marker != 0;
            }
            "cf" => ink.color = number.unwrap_or(0),
            "chcbpat" => ink.backing = number.unwrap_or(0),
            "super" => ink.raised = i8::from(on),
            "sub" => ink.raised = -i8::from(on),
            "nosupersub" => ink.raised = 0,
            "up" => ink.raised = i8::from(number.unwrap_or(6) > 0),
            "dn" => ink.raised = -i8::from(number.unwrap_or(6) > 0),
            "fs" => ink.size = number.and_then(|size| u32::try_from(size).ok()),
            "cs" => ink.style = number,
            "deleted" => ink.deleted = on,
            "revised" => ink.revised = on,
            "revauth" => ink.editors[0] = number.unwrap_or(0),
            "revauthdel" => ink.editors[1] = number.unwrap_or(0),
            "revdttm" => ink.edited[0] = number.unwrap_or(0),
            "revdttmdel" => ink.edited[1] = number.unwrap_or(0),
            "f" => {
                ink.font = number;
                let charset = number
                    .and_then(|font| self.fonts.get(&font))
                    .map_or(0, |font| font.1);
                self.now.page = sheeted(charset).map_or(self.usual, charset::page);
            }
            _ => return false,
        }
        true
    }

    fn shape(&mut self, name: &str, number: Option<i32>) -> bool {
        let setting = &mut self.now.setting;
        let value = number.unwrap_or(0);
        match name {
            "pard" => *setting = Setting::default(),
            "s" => setting.style = number,
            "outlinelevel" => setting.outline = u8::try_from(value).ok(),
            "ls" => setting.list = number,
            "ilvl" => setting.depth = value.clamp(0, 8) as u8,
            "intbl" => setting.inside = true,
            "itap" => setting.nesting = usize::try_from(value).ok(),
            "ql" | "qj" | "qd" => setting.placed = Some(Placed::Start),
            "qc" => setting.placed = Some(Placed::Center),
            "qr" => setting.placed = Some(Placed::End),
            "pagebb" => setting.break_before = number != Some(0),
            "dropcapli" => setting.dropped = true,
            "trowd" => {
                self.sheet.row = Row::default();
                (self.sheet.down, self.sheet.across) = (Merge::None, Merge::None);
            }
            "trleft" => {
                let row = &mut self.sheet.row;
                if row.down.is_empty() {
                    row.edges = vec![value];
                }
            }
            "trhdr" => self.sheet.row.header = true,
            "trqc" => self.sheet.row.side = 1,
            "trqr" => self.sheet.row.side = 2,
            "clvmgf" => self.sheet.down = Merge::Start,
            "clvmrg" => self.sheet.down = Merge::Continue,
            "clmgf" => self.sheet.across = Merge::Start,
            "clmrg" => self.sheet.across = Merge::Continue,
            "cellx" => {
                let row = &mut self.sheet.row;
                if row.edges.is_empty() {
                    row.edges.push(0);
                }
                row.edges.push(value);
                row.down.push(std::mem::take(&mut self.sheet.down));
                row.across.push(std::mem::take(&mut self.sheet.across));
            }
            _ => return false,
        }
        true
    }

    fn special(&mut self, name: &str, number: Option<i32>) {
        match name {
            "ansicpg" => {
                self.usual = charset::page(number.unwrap_or(1252).max(0) as u32);
                self.now.page = self.usual;
            }
            "mac" => {
                self.usual = charset::page(10000);
                self.now.page = self.usual;
            }
            "uc" => self.now.fallback = number.unwrap_or(1).clamp(0, 100) as usize,
            "par" if self.now.place == Place::Text => self.paragraph(""),
            "sect" if self.now.place == Place::Text => {
                let kind = if self.fresh { "nextPage" } else { "continuous" };
                self.paragraph(&format!("<sectPr><type val=\"{kind}\"/></sectPr>"));
            }
            "sectd" => self.fresh = true,
            "sbknone" | "sbkcol" => self.fresh = false,
            "sbkpage" | "sbkeven" | "sbkodd" => self.fresh = true,
            "cell" | "nestcell" if self.now.place == Place::Text => {
                let depth = if name == "cell" {
                    1
                } else {
                    self.deep().max(2)
                };
                self.placed(depth, "");
                self.sheet.story.cell();
            }
            "row" | "nestrow" if self.now.place == Place::Text => {
                let depth = if name == "row" { 1 } else { self.deep().max(2) };
                self.pour();
                if !self.sheet.line.is_empty() {
                    self.placed(depth, "");
                }
                let row = self.sheet.row.clone();
                self.sheet.story.row(depth, row);
            }
            "ftnalt" => {
                if self.end == End::Note(false) {
                    self.end = End::Note(true);
                }
            }
            "fftype" => self.form.kind = number.unwrap_or(0),
            "ffres" => self.form.result = number.unwrap_or(25),
            "ffdefres" => self.form.usual = number.unwrap_or(0),
            "tab" => match self.now.place {
                Place::Text => self.mark("<tab/>"),
                _ => self.text(" "),
            },
            "line" | "softline" | "lbr" => self.mark("<br/>"),
            "page" => self.mark("<br type=\"page\"/>"),
            "emdash" => self.sign('—'),
            "endash" => self.sign('–'),
            "lquote" => self.sign('‘'),
            "rquote" => self.sign('’'),
            "ldblquote" => self.sign('“'),
            "rdblquote" => self.sign('”'),
            "bullet" => self.sign('•'),
            "emspace" | "enspace" | "qmspace" => self.sign(' '),
            _ => {}
        }
    }
}
