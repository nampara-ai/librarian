use super::{
    build::{Builder, Grid, GridCell, Rich, Style, blackened, letters},
    drawing,
    math::{equation, latex},
    numbering::{Label, Numbering, alphabetic, roman},
    package::{Package, Reading, Relations, Xml, parsed},
    styles::{Look, Shape, Styles, heading},
};
use crate::parse::symbols;
use anyhow::{Context, Result};
use librarian_core::layout::{Change, Document, Edit, Role};
use std::{
    collections::{HashMap, HashSet},
    fmt::Write,
};

const NESTING: u32 = 40;
const BULLET: &str = "•";
const ICON: u64 = 200_000;
const QUOTE: usize = 200;

#[derive(Default)]
struct Field {
    code: String,
    shown: bool,
    link: Option<String>,
}

enum After<'a> {
    Box(Xml<'a>),
    Picture(String, Option<String>),
    Chart(String),
    Diagram(String),
}

#[derive(Default)]
struct Inline<'a> {
    rich: Rich,
    after: Vec<After<'a>>,
    page: Option<u32>,
    sizes: HashMap<u32, u64>,
    bold: u64,
}

struct Carry {
    rich: Rich,
    label: Option<(u8, String)>,
    page: u32,
    spaced: bool,
}

struct Note {
    end: bool,
    id: String,
    label: String,
    page: u32,
}

struct Reader {
    package: Package,
    styles: Styles,
    numbering: Numbering,
    relations: Relations,
    out: Builder,
    fields: Vec<Field>,
    loose: HashSet<roxmltree::NodeId>,
    carry: Option<Carry>,
    notes: Vec<Note>,
    end_format: String,
    paged: bool,
    furniture: Option<Role>,
    nesting: u32,
    hidden: u64,
    blackened: u64,
    doubtful: u64,
    folded: u64,
    removed: usize,
    added: usize,
    embedded: usize,
    marked: bool,
    change: Option<Change>,
    quoted: Vec<Quoted>,
    remarks: Vec<Remark>,
}

#[derive(Default)]
struct Quoted {
    id: String,
    kept: String,
    gone: String,
}

struct Remark {
    id: String,
    quote: String,
    page: u32,
}

fn wrapper(node: &Xml<'_>) -> bool {
    matches!(
        node.tag_name().name(),
        "ins"
            | "moveTo"
            | "smartTag"
            | "customXml"
            | "sdt"
            | "sdtContent"
            | "dir"
            | "bdo"
            | "sect"
            | "sub-section"
            | "content"
    ) || node.is("annotation") && !aside(node)
}

fn aside(node: &Xml<'_>) -> bool {
    node.is("annotation")
        && matches!(
            node.value("type"),
            Some("Word.Comment" | "Word.Deletion" | "Word.Formatting")
        )
}

fn flat<'a>(node: Xml<'a>, name: &str, out: &mut Vec<Xml<'a>>) {
    for child in node.parts() {
        if child.is(name) {
            out.push(child);
        } else if wrapper(&child) {
            flat(child, name, out);
        }
    }
}

fn mathematical(node: &Xml<'_>) -> bool {
    matches!(node.tag_name().name(), "oMath" | "oMathPara")
}

fn visible(node: Xml<'_>, marked: bool) -> u64 {
    let mut count = 0;
    let mut waiting = vec![node];
    while let Some(node) = waiting.pop() {
        match node.tag_name().name() {
            "del" | "moveFrom" if !marked => {}
            _ if mathematical(&node) || aside(&node) => {}
            "AlternateContent" => waiting.extend(drawing::chosen(node)),
            "t" | "delText" => count += letters(node.text().unwrap_or_default()),
            _ => waiting.extend(node.parts()),
        }
    }
    count
}

fn boxes<'a>(node: Xml<'a>, out: &mut Vec<Xml<'a>>) {
    if node.is("txbxContent") {
        out.push(node);
    } else if node.is("AlternateContent") {
        if let Some(chosen) = drawing::chosen(node) {
            boxes(chosen, out);
        }
    } else {
        for child in node.parts() {
            boxes(child, out);
        }
    }
}

fn loose(node: Xml<'_>) -> HashSet<roxmltree::NodeId> {
    let mut open = Vec::new();
    for mark in node.descendants().filter(|n| n.is("fldChar")) {
        match mark.value("fldCharType") {
            Some("begin") => open.push(mark.id()),
            Some("end") => {
                open.pop();
            }
            _ => {}
        }
    }
    open.into_iter().collect()
}

fn hyperlink(code: &str) -> Option<String> {
    let rest = code.trim();
    let rest = rest
        .get(..9)
        .filter(|head| head.eq_ignore_ascii_case("hyperlink"))
        .map(|_| rest[9..].trim_start())?;
    let target = match rest.strip_prefix('"') {
        Some(quoted) => quoted.split('"').next()?,
        None => rest.split_whitespace().next()?,
    };
    Some(if drawing::address(target) {
        drawing::cleaned(target)
    } else {
        String::new()
    })
}

fn sentence(text: &str) -> bool {
    let words = text.split_whitespace().count();
    words > 30 || (words > 12 && text.trim_end().ends_with(['.', ';', ',', ':']))
}

pub fn read(mut package: Package, main: &str, format: &str, marked: bool) -> Result<Document> {
    let xml = package
        .text(main)?
        .context("The file holds no Word document")?;
    let tree = parsed(&xml, main)?;
    let relations = package.related(main);
    let part = |kind: &str| {
        relations
            .values()
            .find(|r| r.kind == kind && !r.external)
            .map(|r| r.target.clone())
    };
    let load = |package: &mut Package, kind: &str| {
        part(kind)
            .and_then(|name| package.found(&name))
            .unwrap_or_else(|| "<none/>".to_owned())
    };
    let (styled, numbered, set, remarks) = (
        load(&mut package, "styles"),
        load(&mut package, "numbering"),
        load(&mut package, "settings"),
        load(&mut package, "comments"),
    );
    let styles = package
        .tree(&styled, "the list of styles")
        .map(|tree| Styles::read(tree.root_element()))
        .unwrap_or_default();
    let numbering = package
        .tree(&numbered, "the list of numbering schemes")
        .map(|tree| Numbering::read(tree.root_element(), &styles))
        .unwrap_or_default();
    let end_format = package
        .tree(&set, "the list of settings")
        .and_then(|tree| {
            let format = tree.root_element().part("endnotePr")?.part("numFmt")?;
            format.value("val").map(str::to_owned)
        })
        .unwrap_or_else(|| "lowerRoman".to_owned());
    let comments = package
        .tree(&remarks, "the list of comments")
        .map_or(0, |tree| {
            tree.root_element()
                .parts()
                .filter(|n| n.is("comment"))
                .count()
        });
    let remarks_part = part("comments");
    let footnotes = load(&mut package, "footnotes");
    let endnotes = load(&mut package, "endnotes");
    let (foot_part, end_part) = (part("footnotes"), part("endnotes"));
    let body = tree
        .root_element()
        .part("body")
        .context("The Word document has no body")?;
    let mut reader = Reader {
        package,
        styles,
        numbering,
        relations,
        out: Builder::new(),
        fields: Vec::new(),
        loose: loose(body),
        carry: None,
        notes: Vec::new(),
        end_format,
        paged: body.descendants().any(|n| n.is("lastRenderedPageBreak")),
        furniture: None,
        nesting: 0,
        hidden: 0,
        blackened: 0,
        doubtful: 0,
        folded: 0,
        removed: 0,
        added: 0,
        embedded: 0,
        marked,
        change: None,
        quoted: Vec::new(),
        remarks: Vec::new(),
    };
    let sections: Vec<Xml<'_>> = body.descendants().filter(|n| n.is("sectPr")).collect();
    let mut source = reader.margins(&sections, "headerReference", Role::Header)?;
    source += visible(body, marked);
    reader.walk(body)?;
    reader.flush();
    source += reader.margins(&sections, "footerReference", Role::Footer)?;
    source += reader.annotations(&footnotes, foot_part, false)?;
    source += reader.annotations(&endnotes, end_part, true)?;
    source += reader.comments(&remarks, remarks_part)?;
    reader.report(comments);
    reader.out.source =
        Some(source.saturating_sub(reader.hidden + reader.blackened + reader.folded));
    Ok(reader.out.finish(format))
}

impl Reader {
    fn report(&mut self, comments: usize) {
        self.out.page = 1;
        self.package.report(&mut self.out);
        if self.added + self.removed > 0 && !self.marked {
            self.out.finding(format!(
                "tracked changes are shown as accepted: {} insertion(s) kept, {} deletion(s) left out",
                self.added, self.removed
            ));
        }
        if comments > 0 && !self.marked {
            self.out
                .finding(format!("{comments} comment(s) are not part of the text"));
        }
        if self.hidden > 0 {
            self.out.finding(format!(
                "{} characters of hidden text left out",
                self.hidden
            ));
        }
        if self.blackened > 0 {
            self.out.finding(blackened(self.blackened));
        }
        if self.doubtful > 0 {
            self.out.finding(format!(
                "{} characters are highlighted in black and may be meant to be hidden; they are part of the text",
                self.doubtful
            ));
        }
        if self.embedded > 0 {
            self.out.finding(format!(
                "{} embedded document(s) were not read",
                self.embedded
            ));
        }
    }

    fn margins(&mut self, sections: &[Xml<'_>], kind: &str, role: Role) -> Result<u64> {
        let mut seen = HashSet::new();
        let mut count = 0;
        for section in sections {
            for reference in section.parts().filter(|n| n.is(kind)) {
                let Some(target) = drawing::target(&self.relations, reference.value("id")) else {
                    continue;
                };
                if !seen.insert(target.clone()) {
                    continue;
                }
                let Some(xml) = self.package.found(&target) else {
                    continue;
                };
                let Some(tree) = self.package.tree(&xml, &target) else {
                    continue;
                };
                let relations = self.package.related(&target);
                let outer = std::mem::replace(&mut self.relations, relations);
                let page = self.out.page;
                self.furniture = Some(role);
                let closed = std::mem::replace(&mut self.loose, loose(tree.root_element()));
                count += visible(tree.root_element(), self.marked);
                self.walk(tree.root_element())?;
                self.flush();
                self.furniture = None;
                self.loose = closed;
                self.out.page = page;
                self.relations = outer;
                self.fields.clear();
            }
        }
        Ok(count)
    }

    fn annotations(&mut self, xml: &str, part: Option<String>, end: bool) -> Result<u64> {
        let Some(part) = part else {
            return Ok(0);
        };
        let Some(tree) = self.package.tree(xml, &part) else {
            return Ok(0);
        };
        self.relations = self.package.related(&part);
        self.fields.clear();
        self.loose = loose(tree.root_element());
        let bodies: HashMap<&str, Xml<'_>> = tree
            .root_element()
            .parts()
            .filter_map(|n| Some((n.value("id")?, n)))
            .collect();
        let mut count = 0;
        let mut at = 0;
        while at < self.notes.len() {
            let note = &self.notes[at];
            at += 1;
            if note.end != end {
                continue;
            }
            let Some(body) = bodies.get(note.id.as_str()) else {
                continue;
            };
            let (label, page) = (format!("[^{}]:", note.label), note.page);
            count += visible(*body, self.marked);
            let content = self.cell(*body)?;
            let now = std::mem::replace(&mut self.out.page, page);
            self.out
                .add(Role::Footnote, content.trimmed().labelled(&label));
            self.out.page = now;
        }
        Ok(count)
    }

    fn remark(&mut self, id: &str) -> String {
        let at = self.remarks.iter().position(|remark| remark.id == id);
        let at = at.unwrap_or_else(|| {
            self.remarks.push(Remark {
                id: id.to_owned(),
                quote: String::new(),
                page: self.out.page,
            });
            self.remarks.len() - 1
        });
        format!("c{}", at + 1)
    }

    fn comments(&mut self, xml: &str, part: Option<String>) -> Result<u64> {
        let Some(part) = part.filter(|_| self.marked) else {
            return Ok(0);
        };
        let Some(tree) = self.package.tree(xml, &part) else {
            return Ok(0);
        };
        self.relations = self.package.related(&part);
        self.fields.clear();
        self.loose = loose(tree.root_element());
        let bodies: Vec<(&str, Xml<'_>)> = tree
            .root_element()
            .parts()
            .filter(|n| n.is("comment"))
            .filter_map(|n| Some((n.value("id")?, n)))
            .collect();
        for (id, _) in &bodies {
            self.remark(id);
        }
        let mut count = 0;
        for (at, remark) in std::mem::take(&mut self.remarks).into_iter().enumerate() {
            let Some((_, body)) = bodies.iter().find(|(id, _)| *id == remark.id) else {
                continue;
            };
            let mut lead = format!("[^c{}]:", at + 1);
            for name in ["author", "date"] {
                let value = body.value(name).unwrap_or_default().trim();
                let value = value
                    .split('T')
                    .next()
                    .filter(|_| name == "date")
                    .unwrap_or(value);
                if !value.is_empty() {
                    let gap = if lead.ends_with(':') { " " } else { ", " };
                    let _ = write!(lead, "{gap}{value}");
                }
            }
            let quote = remark
                .quote
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            if !quote.is_empty() {
                let short: String = quote.chars().take(QUOTE).collect();
                let rest = if short.len() < quote.len() { "…" } else { "" };
                let _ = write!(lead, " on \"{short}{rest}\"");
            }
            if !lead.ends_with(':') {
                lead.push(':');
            }
            count += visible(*body, self.marked);
            let content = self.cell(*body)?;
            let now = std::mem::replace(&mut self.out.page, remark.page);
            self.out
                .add(Role::Footnote, content.trimmed().labelled(&lead));
            self.out.page = now;
        }
        Ok(count)
    }

    fn walk(&mut self, node: Xml<'_>) -> Result<()> {
        if self.nesting > NESTING {
            self.embedded += 1;
            self.folded += visible(node, self.marked);
            return Ok(());
        }
        self.nesting += 1;
        for child in node.parts() {
            match child.tag_name().name() {
                "p" => self.paragraph(child)?,
                "tbl" => self.table(child)?,
                "AlternateContent" => {
                    if let Some(chosen) = drawing::chosen(child) {
                        self.walk(chosen)?;
                    }
                }
                "altChunk" => self.embedded += 1,
                "commentRangeStart" | "commentRangeEnd" => self.quote(child),
                "ins" | "moveTo" if self.marked => {
                    let outer = self.altered(child, Edit::Inserted);
                    self.walk(child)?;
                    self.change = outer;
                }
                "del" | "moveFrom" if self.marked => {
                    let outer = self.altered(child, Edit::Deleted);
                    self.walk(child)?;
                    self.change = outer;
                }
                _ if wrapper(&child) => self.walk(child)?,
                _ if mathematical(&child) => {
                    let mut inline = Inline::default();
                    self.formula(child, &mut inline);
                    self.out.add(Role::Paragraph, inline.rich);
                }
                _ => {}
            }
        }
        self.nesting -= 1;
        Ok(())
    }

    fn flush(&mut self) {
        let Some(carry) = self.carry.take() else {
            return;
        };
        let now = std::mem::replace(&mut self.out.page, carry.page);
        match carry.label {
            Some((depth, label)) => self.out.item(depth, &label, carry.rich),
            None => self
                .out
                .add(self.furniture.unwrap_or(Role::Paragraph), carry.rich),
        };
        self.out.page = now;
    }

    fn numbered(&mut self, shape: &Shape, ids: &[String]) -> Option<(u8, String)> {
        let list = shape.list.as_deref().filter(|id| *id != "0")?;
        let depth = shape
            .depth
            .or_else(|| ids.iter().find_map(|id| self.numbering.depth_of(list, id)))
            .unwrap_or(0);
        Some((
            depth,
            match self.numbering.next(list, depth)? {
                Label::Bullet => BULLET.to_owned(),
                Label::Text(text) => text,
            },
        ))
    }

    fn paragraph(&mut self, node: Xml<'_>) -> Result<()> {
        let properties = node.part("pPr");
        let style = properties
            .and_then(|n| n.part("pStyle"))
            .and_then(|n| n.value("val"));
        let named = self.styles.paragraph(style);
        let shape = properties
            .map(Shape::read)
            .unwrap_or_default()
            .over(named.shape.clone());
        if !self.paged && self.furniture.is_none() && shape.break_before == Some(true) {
            let begun = self.out.last().is_some();
            self.out.page += u32::from(begun);
        }
        let mut inline = Inline::default();
        self.inline(node, &named.look, &mut inline);
        self.parted();
        let mark = properties.and_then(|n| n.part("rPr"));
        let struck = !self.marked
            && mark.is_some_and(|n| n.part("del").is_some() || n.part("moveFrom").is_some());
        let dropped = properties
            .and_then(|n| n.part("framePr"))
            .and_then(|n| n.value("dropCap"))
            .is_some_and(|kind| kind != "none");
        let run_on = mark.is_some_and(|n| n.on("specVanish") == Some(true));
        let joined = run_on || dropped;
        let mut label = if struck {
            None
        } else {
            self.numbered(&shape, &named.ids)
        };
        let mut page = inline.page.unwrap_or(self.out.page);
        let mut run_in = false;
        if let Some(carry) = self.carry.take() {
            let mut whole = carry.rich;
            if carry.spaced {
                whole.push(" ", &Style::default());
                run_in = true;
            }
            whole.append(&inline.rich);
            inline.rich = whole;
            label = carry.label.or(label);
            page = carry.page;
        }
        if struck || joined {
            self.carry = Some(Carry {
                rich: std::mem::take(&mut inline.rich),
                label,
                page,
                spaced: run_on,
            });
            return self.follow(inline.after);
        }
        let now = std::mem::replace(&mut self.out.page, page);
        let total: u64 = inline.sizes.values().sum();
        let size = inline
            .sizes
            .iter()
            .max_by_key(|(size, count)| (**count, **size))
            .map_or(0.0, |(size, _)| *size as f32 / 2.0);
        let is = |wanted: &[&str]| {
            named
                .names
                .iter()
                .any(|name| wanted.contains(&name.as_str()))
        };
        let level = heading(&named.names).or(shape
            .outline
            .filter(|level| *level < 9)
            .map(|level| level + 1));
        let contents = named
            .names
            .iter()
            .find_map(|name| name.strip_prefix("toc "))
            .and_then(|depth| depth.trim().parse::<u8>().ok());
        let rich = inline.rich;
        let caption = is(&["caption"]);
        let element = if let Some(role) = self.furniture {
            self.out.add(role, rich)
        } else if is(&["source code", "html preformatted", "code", "macro text"])
            && rich.spans.iter().all(|span| span.change.is_none())
        {
            self.code(rich);
            None
        } else if level.is_some() && !run_in && !sentence(&rich.text) {
            let label = label.map_or_else(String::new, |(_, label)| label);
            let label = label.trim_start_matches(BULLET);
            if rich.is_blank() {
                None
            } else {
                self.out.heading(level.unwrap_or(1), rich.labelled(label))
            }
        } else if let Some((depth, label)) = label {
            self.out.item(depth, &label, rich)
        } else if is(&["title"]) && !sentence(&rich.text) {
            let mut rich = rich;
            rich.text = rich.text.replace('\n', " ");
            self.out.add(Role::Title, rich)
        } else if caption {
            self.out.add(Role::Caption, rich)
        } else if let Some(depth) = contents {
            self.out.item(depth.saturating_sub(1), "", rich)
        } else {
            self.out.add(Role::Paragraph, rich)
        };
        if let Some(element) = element {
            element.font_size = size;
            element.bold = total > 0 && inline.bold == total;
            if contents.is_none() {
                self.out.ordinary(shape.placed);
            }
        }
        self.out.page = now;
        self.follow(inline.after)?;
        if !self.paged
            && let Some(section) = properties.and_then(|n| n.part("sectPr"))
        {
            let kind = section.part("type").and_then(|n| n.value("val"));
            self.out.page += u32::from(!matches!(kind, Some("continuous" | "nextColumn")));
        }
        Ok(())
    }

    fn code(&mut self, rich: Rich) {
        if let Some(last) = self.out.last()
            && last.role == Role::Code
        {
            let count = letters(&rich.text);
            last.text.push('\n');
            last.text.push_str(&rich.text);
            self.out.credit(count);
            return;
        }
        self.out.add(Role::Code, Rich::plain(rich.text));
    }

    fn follow(&mut self, after: Vec<After<'_>>) -> Result<()> {
        for item in after {
            match item {
                After::Box(node) => {
                    let carry = self.carry.take();
                    self.walk(node)?;
                    self.flush();
                    self.carry = carry;
                }
                _ if self.furniture.is_some() => {}
                After::Picture(description, part) => self.out.picture(&description, part),
                After::Chart(part) => {
                    if let Some(chart) = drawing::chart(&mut self.package, &part) {
                        self.out.add(Role::Caption, Rich::made(chart.title));
                        if let Some(grid) = chart.grid {
                            self.out.table(grid);
                        }
                    }
                }
                After::Diagram(part) => {
                    for (depth, content) in drawing::diagram(&mut self.package, &part) {
                        self.out.item(depth, BULLET, content);
                    }
                }
            }
        }
        Ok(())
    }

    fn inline<'a>(&mut self, node: Xml<'a>, base: &Look, into: &mut Inline<'a>) {
        for child in node.parts() {
            match child.tag_name().name() {
                "r" => self.run(child, base, into),
                "hyperlink" | "hlink" => {
                    let link = drawing::link(&self.relations, child.value("id")).or_else(|| {
                        let target = child.value("dest")?;
                        drawing::address(target).then(|| drawing::cleaned(target))
                    });
                    self.fields.push(Field {
                        shown: true,
                        link: link.or(Some(String::new())),
                        ..Field::default()
                    });
                    self.inline(child, base, into);
                    self.fields.pop();
                }
                "fldSimple" => {
                    self.fields.push(Field {
                        shown: true,
                        link: hyperlink(child.value("instr").unwrap_or_default()),
                        ..Field::default()
                    });
                    self.inline(child, base, into);
                    self.fields.pop();
                }
                "del" | "moveFrom" if self.marked => {
                    let outer = self.altered(child, Edit::Deleted);
                    self.inline(child, base, into);
                    self.change = outer;
                }
                "del" | "moveFrom" => self.removed += 1,
                "commentRangeStart" | "commentRangeEnd" => self.quote(child),
                "br" | "cr" => self.broken(child, into),
                "AlternateContent" => {
                    if let Some(chosen) = drawing::chosen(child) {
                        self.inline(chosen, base, into);
                    }
                }
                name if wrapper(&child) => {
                    let inserted = matches!(name, "ins" | "moveTo");
                    self.added += usize::from(inserted);
                    if inserted && self.marked {
                        let outer = self.altered(child, Edit::Inserted);
                        self.inline(child, base, into);
                        self.change = outer;
                    } else {
                        self.inline(child, base, into);
                    }
                }
                _ if mathematical(&child) => self.formula(child, into),
                _ => {}
            }
        }
    }

    fn altered(&mut self, node: Xml<'_>, edit: Edit) -> Option<Change> {
        let of = |name: &str| node.value(name).unwrap_or_default().trim().to_owned();
        self.change.replace(Change {
            edit,
            author: of("author"),
            date: of("date"),
        })
    }

    fn parted(&mut self) {
        for quoted in &mut self.quoted {
            quoted.kept.push(' ');
            quoted.gone.push(' ');
        }
    }

    fn quote(&mut self, node: Xml<'_>) {
        let Some(id) = node.value("id").filter(|_| self.marked) else {
            return;
        };
        if node.is("commentRangeStart") {
            self.quoted.push(Quoted {
                id: id.to_owned(),
                ..Quoted::default()
            });
        } else if let Some(at) = self.quoted.iter().position(|quoted| quoted.id == id) {
            let Quoted { id, kept, gone } = self.quoted.remove(at);
            self.remarks.push(Remark {
                id,
                quote: if kept.trim().is_empty() { gone } else { kept },
                page: self.out.page,
            });
        }
    }

    fn broken(&mut self, node: Xml<'_>, into: &mut Inline<'_>) {
        let page = node.value("type") == Some("page");
        self.out.page += u32::from(page && !self.paged && self.furniture.is_none());
        into.rich.push("\n", &self.gap());
    }

    fn gap(&self) -> Style {
        Style {
            change: self.change.clone(),
            ..Style::default()
        }
    }

    fn formula(&mut self, node: Xml<'_>, into: &mut Inline<'_>) {
        let text = latex(node);
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        if text.is_empty() {
            return;
        }
        into.page.get_or_insert(self.out.page);
        let fence = if node.is("oMathPara") { "$$" } else { "$" };
        into.rich
            .mark(&format!("{fence}{text}{fence}"), &Style::default());
    }

    fn run<'a>(&mut self, node: Xml<'a>, base: &Look, into: &mut Inline<'a>) {
        let properties = node.part("rPr");
        let character = properties
            .and_then(|n| n.part("rStyle"))
            .and_then(|n| n.value("val"));
        let direct = properties.map(Look::read).unwrap_or_default();
        let look = self.styles.run(base, character, &direct);
        let named = character
            .and_then(|id| self.styles.character_name(id))
            .unwrap_or_default();
        let link = self
            .fields
            .iter()
            .rev()
            .find_map(|field| field.link.clone());
        let on = |flag: Option<bool>| flag == Some(true);
        let raised = look.raised.unwrap_or(0);
        let style = Style {
            bold: on(look.bold),
            italic: on(look.italic),
            underline: on(look.underline)
                && link.is_none()
                && !matches!(
                    named,
                    "hyperlink" | "followedhyperlink" | "followed hyperlink"
                ),
            strikeout: on(look.strike),
            highlight: on(look.highlight),
            superscript: raised > 0,
            subscript: raised < 0,
            code: matches!(named, "verbatim char" | "html code" | "code" | "code char"),
            link: link.filter(|link| !link.is_empty()),
            change: self.change.clone(),
        };
        self.pieces(node, &look, &style, into);
    }

    fn pieces<'a>(&mut self, node: Xml<'a>, look: &Look, style: &Style, into: &mut Inline<'a>) {
        let hidden = look.hidden == Some(true);
        for child in node.parts() {
            let shown = !hidden && self.fields.iter().all(|field| field.shown);
            match child.tag_name().name() {
                "t" | "delText" => {
                    let text = child.text().unwrap_or_default();
                    let count = letters(text);
                    if hidden {
                        self.hidden += count;
                    } else if !shown {
                        self.folded += count;
                    } else if look.blackened() {
                        self.blackened += count;
                        if count > 0 {
                            into.page.get_or_insert(self.out.page);
                        }
                        into.rich.black_out(text);
                    } else {
                        self.doubtful += if look.doubtful() { count } else { 0 };
                        if count > 0 {
                            into.page.get_or_insert(self.out.page);
                            *into.sizes.entry(look.size.unwrap_or(20)).or_default() += count;
                            into.bold += if style.bold { count } else { 0 };
                        }
                        let text = self.spelled(text, look);
                        let gone = matches!(&style.change, Some(c) if c.edit == Edit::Deleted);
                        for quoted in &mut self.quoted {
                            let part = if gone {
                                &mut quoted.gone
                            } else {
                                &mut quoted.kept
                            };
                            part.push_str(&text);
                        }
                        into.rich.push(&text, style);
                    }
                }
                "fldChar" => self.field(child, style, hidden, into),
                "instrText" | "delInstrText" => {
                    if let Some(field) = self.fields.last_mut().filter(|field| !field.shown) {
                        field.code.push_str(child.text().unwrap_or_default());
                    }
                }
                "lastRenderedPageBreak" if self.furniture.is_none() => self.out.page += 1,
                "AlternateContent" => {
                    if let Some(chosen) = drawing::chosen(child) {
                        self.pieces(chosen, look, style, into);
                    }
                }
                "drawing" | "pict" | "object" => self.graphic(child, into),
                _ if !shown => {}
                "tab" | "ptab" => into.rich.push("\t", &self.gap()),
                "br" | "cr" => self.broken(child, into),
                "noBreakHyphen" => into.rich.mark("-", style),
                "sym" => {
                    let code = child
                        .value("char")
                        .and_then(|v| u32::from_str_radix(v, 16).ok())
                        .and_then(char::from_u32);
                    if let Some(code) = code {
                        let font = child.value("font").unwrap_or_default();
                        let sign = symbols::decoded(font, code).unwrap_or(code);
                        into.page.get_or_insert(self.out.page);
                        into.rich.mark(&sign.to_string(), style);
                    }
                }
                "footnoteReference" | "endnoteReference" => {
                    let end = child.is("endnoteReference");
                    if let Some(id) = child.value("id") {
                        let label = self.note(id, end);
                        into.page.get_or_insert(self.out.page);
                        into.rich.mark(&format!("[^{label}]"), &Style::default());
                    }
                }
                "commentReference" if self.marked => {
                    if let Some(id) = child.value("id") {
                        let label = self.remark(id);
                        into.page.get_or_insert(self.out.page);
                        into.rich.mark(&format!("[^{label}]"), &Style::default());
                    }
                }
                "ruby" => {
                    for (name, open, close) in [("rubyBase", "", ""), ("rt", "(", ")")] {
                        if let Some(part) = child.part(name) {
                            into.rich.mark(open, style);
                            for run in part.parts().filter(|n| n.is("r")) {
                                self.pieces(run, look, style, into);
                            }
                            into.rich.mark(close, style);
                        }
                    }
                }
                _ => {}
            }
        }
    }

    fn spelled(&self, text: &str, look: &Look) -> String {
        let caps = look.caps == Some(true);
        let font = look.font.as_deref().unwrap_or_default();
        text.chars()
            .map(|c| {
                if symbols::private(c) {
                    return symbols::decoded(font, c).unwrap_or(c);
                }
                let mut upper = c.to_uppercase();
                match (caps, upper.next(), upper.next()) {
                    (true, Some(upper), None) => upper,
                    _ => c,
                }
            })
            .collect()
    }

    fn field(&mut self, node: Xml<'_>, style: &Style, hidden: bool, into: &mut Inline<'_>) {
        match node.value("fldCharType") {
            Some("begin") if self.loose.contains(&node.id()) => {}
            Some("begin") => {
                let shown = !hidden && self.fields.iter().all(|field| field.shown);
                self.fields.push(Field::default());
                let form = node.part("ffData");
                if let Some(check) = form.and_then(|n| n.part("checkBox")).filter(|_| shown) {
                    let set = check
                        .on("checked")
                        .or_else(|| check.on("default"))
                        .unwrap_or(false);
                    into.page.get_or_insert(self.out.page);
                    into.rich.mark(if set { "☒" } else { "☐" }, style);
                }
                if let Some(list) = form.and_then(|n| n.part("ddList")).filter(|_| shown) {
                    let at = list
                        .part("result")
                        .or_else(|| list.part("default"))
                        .and_then(|n| n.value("val"))
                        .and_then(|v| v.parse::<usize>().ok())
                        .unwrap_or(0);
                    let entry = list
                        .parts()
                        .filter(|n| n.is("listEntry"))
                        .nth(at)
                        .and_then(|n| n.value("val"));
                    if let Some(entry) = entry {
                        into.page.get_or_insert(self.out.page);
                        into.rich.mark(entry, style);
                    }
                }
            }
            Some("separate") => {
                if let Some(field) = self.fields.last_mut() {
                    field.link = hyperlink(&field.code);
                    field.shown = true;
                }
            }
            Some("end") => {
                let drawn = self
                    .fields
                    .pop()
                    .filter(|field| !field.shown)
                    .and_then(|field| equation(&field.code))
                    .filter(|_| !hidden && self.fields.iter().all(|field| field.shown));
                if let Some(drawn) = drawn {
                    into.page.get_or_insert(self.out.page);
                    into.rich.mark(&drawn, style);
                }
            }
            _ => {}
        }
    }

    fn note(&mut self, id: &str, end: bool) -> String {
        if let Some(known) = self
            .notes
            .iter()
            .find(|note| note.end == end && note.id == id)
        {
            return known.label.clone();
        }
        let count = self.notes.iter().filter(|note| note.end == end).count() as u32 + 1;
        let label = if end {
            match self.end_format.as_str() {
                "lowerLetter" => alphabetic(count),
                "upperRoman" => roman(count).to_uppercase(),
                "lowerRoman" => roman(count),
                _ => format!("e{count}"),
            }
        } else {
            count.to_string()
        };
        self.notes.push(Note {
            end,
            id: id.to_owned(),
            label: label.clone(),
            page: self.out.page,
        });
        label
    }

    fn graphic<'a>(&mut self, node: Xml<'a>, into: &mut Inline<'a>) {
        let mut held = Vec::new();
        boxes(node, &mut held);
        let boxed = !held.is_empty();
        into.after.extend(held.into_iter().map(After::Box));
        let mut pictured = false;
        let mut media = None;
        for part in node.descendants().filter(|n| n.is_element()) {
            match part.tag_name().name() {
                "chart" => {
                    if let Some(target) = drawing::target(&self.relations, part.value("id")) {
                        into.after.push(After::Chart(target));
                        return;
                    }
                }
                "relIds" => {
                    if let Some(target) = drawing::target(&self.relations, part.value("dm")) {
                        into.after.push(After::Diagram(target));
                        return;
                    }
                }
                "blip" | "imagedata" => {
                    pictured = true;
                    let id = part.value("embed").or_else(|| part.value("id"));
                    media = media.or_else(|| drawing::target(&self.relations, id));
                }
                "decorative" if part.value("val") == Some("1") => return,
                _ => {}
            }
        }
        if !pictured || boxed {
            return;
        }
        let described = node
            .descendants()
            .find(|n| n.is("docPr"))
            .and_then(|n| {
                n.value("descr")
                    .filter(|text| !text.trim().is_empty())
                    .or_else(|| n.value("title"))
            })
            .or_else(|| {
                node.descendants()
                    .find(|n| n.is("shape"))
                    .and_then(|n| n.value("alt"))
            })
            .unwrap_or_default()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let small = node
            .descendants()
            .find(|n| n.is("extent"))
            .and_then(|n| {
                let side = |name: &str| n.value(name)?.parse::<u64>().ok();
                Some(side("cx")? < ICON && side("cy")? < ICON)
            })
            .unwrap_or(false);
        if small && described.is_empty() {
            return;
        }
        into.after.push(After::Picture(described, media));
    }

    fn cell(&mut self, node: Xml<'_>) -> Result<Rich> {
        let mut whole = Rich::default();
        if self.nesting > NESTING {
            self.embedded += 1;
            self.folded += visible(node, self.marked);
            return Ok(whole);
        }
        self.nesting += 1;
        let separate = |part: Rich, whole: &mut Rich| {
            let part = part.trimmed();
            if !part.is_blank() {
                if !whole.is_blank() {
                    whole.push("\n", &Style::default());
                }
                whole.append(&part);
            }
        };
        for child in node.parts() {
            match child.tag_name().name() {
                "p" => {
                    let properties = child.part("pPr");
                    let style = properties
                        .and_then(|n| n.part("pStyle"))
                        .and_then(|n| n.value("val"));
                    let named = self.styles.paragraph(style);
                    let shape = properties
                        .map(Shape::read)
                        .unwrap_or_default()
                        .over(named.shape.clone());
                    let mut inline = Inline::default();
                    self.inline(child, &named.look, &mut inline);
                    self.parted();
                    let label = self.numbered(&shape, &named.ids);
                    let mut part = inline.rich;
                    if let Some((_, label)) =
                        label.filter(|(_, label)| label != BULLET || !part.is_blank())
                    {
                        part = part.trimmed().labelled(&label);
                    }
                    separate(part, &mut whole);
                    for item in inline.after {
                        match item {
                            After::Box(node) => {
                                let part = self.cell(node)?;
                                separate(part, &mut whole);
                            }
                            After::Picture(text, _) => separate(Rich::made(text), &mut whole),
                            After::Chart(part) => {
                                if let Some(chart) = drawing::chart(&mut self.package, &part) {
                                    separate(Rich::made(chart.title), &mut whole);
                                    if let Some(grid) = chart.grid {
                                        separate(grid.lines(), &mut whole);
                                    }
                                }
                            }
                            After::Diagram(part) => {
                                for (_, text) in drawing::diagram(&mut self.package, &part) {
                                    separate(text, &mut whole);
                                }
                            }
                        }
                    }
                }
                "tbl" => {
                    let grid = self.grid(child)?;
                    separate(grid.lines(), &mut whole);
                }
                "AlternateContent" => {
                    if let Some(chosen) = drawing::chosen(child) {
                        let part = self.cell(chosen)?;
                        separate(part, &mut whole);
                    }
                }
                _ if wrapper(&child) => {
                    let part = self.cell(child)?;
                    separate(part, &mut whole);
                }
                _ => {}
            }
        }
        self.nesting -= 1;
        Ok(whole)
    }

    fn table(&mut self, node: Xml<'_>) -> Result<()> {
        self.flush();
        let mut rows = Vec::new();
        flat(node, "tr", &mut rows);
        let mut held = Vec::new();
        for row in &rows {
            flat(*row, "tc", &mut held);
        }
        let blocks = |cell: &Xml<'_>| {
            let mut found = Vec::new();
            flat(*cell, "p", &mut found);
            flat(*cell, "tbl", &mut found);
            found
                .iter()
                .filter(|n| visible(**n, self.marked) > 0)
                .count()
        };
        let single = held.len() == rows.len()
            && (rows.len() == 1 || held.iter().any(|cell| blocks(cell) > 1));
        let mut inner = Vec::new();
        for cell in &held {
            flat(*cell, "tbl", &mut inner);
        }
        let nested: u64 = inner.iter().map(|table| visible(*table, self.marked)).sum();
        let nests = nested * 2 > visible(node, self.marked);
        if single || nests || self.furniture.is_some() {
            for cell in held {
                self.walk(cell)?;
                self.flush();
            }
            return Ok(());
        }
        let page = self.out.page;
        let grid = self.grid(node)?.compact();
        let now = std::mem::replace(&mut self.out.page, page);
        self.out.table(grid);
        self.out.page = now;
        Ok(())
    }

    fn grid(&mut self, node: Xml<'_>) -> Result<Grid> {
        let mut rows = Vec::new();
        flat(node, "tr", &mut rows);
        rows.retain(|row| {
            let gone = !self.marked && row.part("trPr").is_some_and(|n| n.part("del").is_some());
            if gone {
                self.removed += 1;
                self.folded += visible(*row, self.marked);
            }
            !gone
        });
        let banded = node
            .part("tblPr")
            .and_then(|n| n.part("tblLook"))
            .is_some_and(|look| {
                matches!(look.value("firstRow"), Some("1" | "true" | "on"))
                    || look
                        .value("val")
                        .and_then(|v| u32::from_str_radix(v, 16).ok())
                        .is_some_and(|bits| bits & 0x20 != 0)
            });
        let titled = rows
            .iter()
            .take_while(|row| {
                row.part("trPr")
                    .is_some_and(|n| n.on("tblHeader") == Some(true))
            })
            .count();
        let headers = match titled {
            0 => usize::from(banded && rows.len() > 1),
            count if count < rows.len() => count,
            _ => 1,
        };
        let mut grid = Grid {
            rows: rows.len() as u32,
            ..Grid::default()
        };
        let mut open: HashMap<u32, usize> = HashMap::new();
        for (at, row) in rows.iter().enumerate() {
            let skipped = |name: &str| {
                row.part("trPr")
                    .and_then(|n| n.part(name))
                    .and_then(|n| n.value("val"))
                    .and_then(|v| v.parse::<u32>().ok())
                    .unwrap_or(0)
                    .min(63)
            };
            let mut col = skipped("gridBefore");
            let mut cells = Vec::new();
            flat(*row, "tc", &mut cells);
            let mut merged: Option<usize> = None;
            for cell in cells {
                let properties = cell.part("tcPr");
                let setting = |name: &str| properties.and_then(|n| n.part(name));
                let span = setting("gridSpan")
                    .and_then(|n| n.value("val"))
                    .and_then(|v| v.parse::<u32>().ok())
                    .unwrap_or(1)
                    .clamp(1, 1024);
                let content = self.cell(cell)?;
                let across = setting("hMerge").map(|n| n.value("val") == Some("restart"));
                if across == Some(false)
                    && let Some(first) = merged
                {
                    grid.cells[first].colspan += span;
                    grid.cells[first].content.append(&content);
                    col += span;
                    continue;
                }
                let down = setting("vMerge").map(|n| n.value("val") == Some("restart"));
                if down == Some(false)
                    && let Some(above) = open.get(&col).copied()
                    && grid.cells[above].row + grid.cells[above].rowspan == at as u32
                {
                    grid.cells[above].rowspan += 1;
                    if !content.is_blank() {
                        grid.cells[above].content.push("\n", &Style::default());
                        grid.cells[above].content.append(&content);
                    }
                    col += span;
                    continue;
                }
                let index = grid.cells.len();
                grid.cells.push(GridCell {
                    row: at as u32,
                    col,
                    rowspan: 1,
                    colspan: span,
                    header: at < headers,
                    content,
                });
                merged = (across == Some(true)).then_some(index);
                if down.is_some() {
                    open.insert(col, index);
                } else {
                    open.remove(&col);
                }
                col += span;
            }
            grid.cols = grid.cols.max(col);
        }
        Ok(grid)
    }
}
