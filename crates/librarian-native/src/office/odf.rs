use super::{
    build::{Builder, Grid, GridCell, Rich, Style, blackened, letters},
    drawing,
    format::general,
    markup::Markup,
    numbering::{alphabetic, roman, suffixed},
    order::{Area, reading},
    package::{Package, Reading, Xml, joined, parsed},
    sheet::{COLUMNS, Entry, ROWS, Reach, Sheet, unnamed},
    styles::{self, Ground, Look, Shade, heading},
};
use anyhow::{Context, Result, bail};
use librarian_core::layout::{Document, Placed, Role};
use std::{
    collections::{HashMap, HashSet},
    rc::Rc,
};

const NESTING: u32 = 40;
const ICON: f64 = 16.0;
const REPEATS: u32 = 1024;
const CELLS: usize = 5_000_000;

#[derive(Clone, Default)]
struct Named {
    parent: Option<String>,
    name: String,
    look: Look,
    list: Option<String>,
    breaks: bool,
    gone: bool,
    placed: Option<Placed>,
}

#[derive(Clone, Default)]
struct Rung {
    bullet: bool,
    format: String,
    before: String,
    after: String,
    shown: usize,
    start: u32,
    pattern: Option<String>,
    synced: bool,
}

#[derive(Clone, Default)]
struct Styles {
    named: HashMap<(String, String), Named>,
    usual: HashMap<String, Look>,
    lists: HashMap<String, Rc<Vec<Rung>>>,
    outline: Rc<Vec<Rung>>,
}

#[derive(Default)]
struct Settled {
    names: Vec<String>,
    look: Look,
    list: Option<String>,
    breaks: bool,
    gone: bool,
    placed: Option<Placed>,
}

type Numbers = Vec<Option<u32>>;

#[derive(Default)]
struct Listed {
    style: Option<String>,
    depth: usize,
    numbers: Numbers,
    waiting: Option<Option<u32>>,
}

#[derive(Default)]
struct Inline<'a> {
    rich: Rich,
    after: Vec<Xml<'a>>,
    page: Option<u32>,
    sizes: HashMap<u32, u64>,
    bold: u64,
}

struct Note<'a> {
    body: Xml<'a>,
    label: String,
    page: u32,
}

struct Reader<'a> {
    package: Option<Package>,
    styles: Styles,
    out: Builder,
    listed: Option<Listed>,
    last: Option<(Option<String>, Numbers)>,
    counts: HashMap<String, Numbers>,
    headings: Numbers,
    notes: Vec<Note<'a>>,
    ends: u32,
    feet: u32,
    paged: bool,
    furniture: Option<Role>,
    nesting: u32,
    boxed: bool,
    tabled: bool,
    hidden: u64,
    blackened: u64,
    folded: u64,
    embedded: usize,
}

struct Item<'a> {
    node: Xml<'a>,
    area: Area,
    kind: &'a str,
}

fn length(text: Option<&str>) -> Option<f64> {
    let text = text?.trim();
    let cut = text
        .find(|c: char| c.is_ascii_alphabetic() || c == '%')
        .unwrap_or(text.len());
    let value: f64 = text[..cut].trim().parse().ok()?;
    let unit = match &text[cut..] {
        "cm" => 72.0 / 2.54,
        "mm" => 72.0 / 25.4,
        "in" | "inch" => 72.0,
        "pt" | "" => 1.0,
        "pc" => 12.0,
        "px" => 0.75,
        _ => return None,
    };
    Some(value * unit)
}

fn decoded(name: &str) -> String {
    let mut out = String::new();
    let mut rest = name;
    while let Some(at) = rest.find('_') {
        out.push_str(&rest[..at]);
        rest = &rest[at + 1..];
        let code = rest.find('_').and_then(|end| {
            let code = u32::from_str_radix(&rest[..end], 16).ok()?;
            Some((char::from_u32(code)?, end))
        });
        match code {
            Some((c, end)) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => out.push(' '),
        }
    }
    out.push_str(rest);
    out.to_lowercase()
}

fn look(node: Xml<'_>) -> Look {
    let drawn = |names: [&str; 2]| {
        let found: Vec<&str> = names.iter().filter_map(|name| node.value(name)).collect();
        (!found.is_empty()).then(|| found.iter().all(|value| *value != "none"))
    };
    Look {
        bold: node.value("font-weight").map(|weight| {
            weight == "bold" || weight.parse::<u32>().is_ok_and(|weight| weight >= 600)
        }),
        italic: node
            .value("font-style")
            .map(|style| matches!(style, "italic" | "oblique")),
        caps: node
            .value("text-transform")
            .map(|change| change == "uppercase"),
        strike: drawn(["text-line-through-style", "text-line-through-type"]),
        hidden: node.value("display").map(|shown| shown == "none"),
        underline: drawn(["text-underline-style", "text-underline-type"]),
        highlight: node.value("background-color").map(|color| {
            !matches!(
                color.to_lowercase().as_str(),
                "transparent" | "#ffffff" | "white"
            )
        }),
        raised: node
            .value("text-position")
            .map(|place| match place.split_whitespace().next() {
                Some("super") => 1,
                Some("sub") => -1,
                Some(rise) => rise
                    .trim_end_matches('%')
                    .parse::<f64>()
                    .map_or(0, |rise| i8::from(rise > 0.0) - i8::from(rise < 0.0)),
                None => 0,
            }),
        size: length(node.value("font-size").filter(|size| !size.ends_with('%')))
            .map(|size| (size * 2.0).round() as u32),
        font: node.value("font-name").map(str::to_owned),
        ink: match (node.value("use-window-font-color"), node.value("color")) {
            (Some("true"), _) => Some(Shade::Automatic),
            (_, Some(color)) if styles::dark(color.trim_start_matches('#')) => Some(Shade::Dark),
            (_, Some(_)) => Some(Shade::Light),
            _ => None,
        },
        ground: node.value("background-color").map(|color| {
            if styles::dark(color.trim_start_matches('#')) {
                Ground::Shaded
            } else {
                Ground::Light
            }
        }),
    }
}

fn rungs(node: Xml<'_>) -> Vec<Rung> {
    let mut out: Vec<Rung> = Vec::new();
    for child in node.parts() {
        let Some(level) = child
            .value("level")
            .and_then(|v| v.parse::<usize>().ok())
            .filter(|level| (1..=20).contains(level))
        else {
            continue;
        };
        if out.len() < level {
            out.resize(level, Rung::default());
        }
        let text = |name: &str| child.value(name).unwrap_or_default().to_owned();
        out[level - 1] = Rung {
            bullet: child.is("list-level-style-bullet") || child.is("list-level-style-image"),
            format: text("num-format"),
            before: text("num-prefix"),
            after: text("num-suffix"),
            shown: child
                .value("display-levels")
                .and_then(|v| v.parse().ok())
                .unwrap_or(1),
            start: child
                .value("start-value")
                .and_then(|v| v.parse().ok())
                .unwrap_or(1),
            pattern: child.value("num-list-format").map(str::to_owned),
            synced: child.value("num-letter-sync") == Some("true"),
        };
    }
    out
}

fn lettered(mut number: u32) -> String {
    let mut out = Vec::new();
    while number > 0 {
        out.push(b'a' + ((number - 1) % 26) as u8);
        number = (number - 1) / 26;
    }
    out.iter().rev().map(|byte| char::from(*byte)).collect()
}

impl Rung {
    fn written(&self, number: u32) -> String {
        match self.format.as_str() {
            "" => String::new(),
            "a" if self.synced => alphabetic(number),
            "A" if self.synced => alphabetic(number).to_uppercase(),
            "a" => lettered(number),
            "A" => lettered(number).to_uppercase(),
            "i" => roman(number),
            "I" => roman(number).to_uppercase(),
            "1st" | "1st, 2nd, 3rd, ..." => suffixed(number),
            format if format.starts_with("01") => format!("{number:02}"),
            _ => number.to_string(),
        }
    }
}

fn label(rungs: &[Rung], depth: usize, numbers: &[Option<u32>]) -> String {
    let Some(rung) = rungs.get(depth) else {
        return String::new();
    };
    let number = |at: usize| {
        let own = &rungs[at.min(depth)];
        own.written(numbers.get(at).copied().flatten().unwrap_or(own.start))
    };
    if let Some(pattern) = &rung.pattern {
        let mut out = String::new();
        let mut rest = pattern.as_str();
        while let Some(at) = rest.find('%') {
            out.push_str(&rest[..at]);
            rest = &rest[at + 1..];
            let place = rest.find('%').and_then(|end| {
                let level: usize = rest[..end].parse().ok()?;
                (1..=depth + 1).contains(&level).then_some((level - 1, end))
            });
            if let Some((level, end)) = place {
                out.push_str(&number(level));
                rest = &rest[end + 1..];
            } else {
                out.push('%');
            }
        }
        out.push_str(rest);
        return if rung.format.is_empty() {
            String::new()
        } else {
            out.trim().to_owned()
        };
    }
    if rung.format.is_empty() {
        return String::new();
    }
    let first = (depth + 1).saturating_sub(rung.shown.max(1));
    let shown: Vec<String> = (first..=depth)
        .map(number)
        .filter(|text| !text.is_empty())
        .collect();
    format!("{}{}{}", rung.before, shown.join("."), rung.after)
        .trim()
        .to_owned()
}

impl Styles {
    fn take(&mut self, root: Xml<'_>) {
        for node in root.parts() {
            let kind = node.value("family").unwrap_or_default().to_owned();
            let name = node.value("name").unwrap_or_default().to_owned();
            let text = node.part("text-properties").map(look).unwrap_or_default();
            match node.tag_name().name() {
                "default-style" => {
                    self.usual.insert(kind, text);
                }
                "style" => {
                    let shape = node.part("paragraph-properties");
                    let page = node.part("drawing-page-properties");
                    let table = node.part("table-properties");
                    let break_before = shape.and_then(|n| n.value("break-before")) == Some("page");
                    let master = node
                        .value("master-page-name")
                        .is_some_and(|m| !m.is_empty());
                    let placed = shape
                        .and_then(|n| n.value("text-align"))
                        .map(|side| match side {
                            "center" => Placed::Center,
                            "right" | "end" => Placed::End,
                            _ => Placed::Start,
                        });
                    let gone = page.and_then(|n| n.value("visibility")) == Some("hidden")
                        || table.and_then(|n| n.value("display")) == Some("false");
                    let shown = node.value("display-name").map(str::to_lowercase);
                    self.named.insert(
                        (kind, name.clone()),
                        Named {
                            parent: node.value("parent-style-name").map(str::to_owned),
                            name: shown.unwrap_or_else(|| decoded(&name)),
                            look: text,
                            list: node.value("list-style-name").map(str::to_owned),
                            breaks: break_before || master,
                            gone,
                            placed,
                        },
                    );
                }
                "list-style" => {
                    self.lists.insert(name, Rc::new(rungs(node)));
                }
                "outline-style" => {
                    let outline = Rc::new(rungs(node));
                    self.lists.insert(name, outline.clone());
                    self.outline = outline;
                }
                _ => {}
            }
        }
    }

    fn settle(&self, kind: &str, name: Option<&str>) -> Settled {
        let mut out = Settled::default();
        let mut next = name.map(str::to_owned);
        while let Some(name) = next.take() {
            let Some(named) = self.named.get(&(kind.to_owned(), name)) else {
                break;
            };
            if out.names.len() > 30 {
                break;
            }
            if out.names.is_empty() {
                out.breaks = named.breaks;
                out.gone = named.gone;
            }
            out.look = out.look.over(&named.look);
            out.placed = out.placed.or(named.placed);
            out.list = out.list.or_else(|| named.list.clone());
            out.names.push(named.name.clone());
            next = named.parent.clone();
        }
        out
    }

    fn paragraph(&self, name: Option<&str>) -> Settled {
        let mut settled = self.settle("paragraph", name);
        if let Some(usual) = self.usual.get("paragraph") {
            settled.look = settled.look.over(usual);
        }
        settled
    }
}

fn aside(node: &Xml<'_>) -> bool {
    let name = node.tag_name().name();
    matches!(
        name,
        "annotation"
            | "annotation-end"
            | "tracked-changes"
            | "note-citation"
            | "number"
            | "script"
            | "scripts"
            | "event-listeners"
            | "binary-data"
            | "title"
            | "desc"
            | "forms"
            | "object"
            | "object-ole"
            | "notes"
            | "animations"
            | "par"
            | "linenumbering-configuration"
            | "hidden-paragraph"
    ) || name.ends_with("-source")
        || name.ends_with("-decls")
        || name.ends_with("-decl")
        || node.value("is-hidden") == Some("true")
}

fn shaped(name: &str) -> bool {
    matches!(
        name,
        "frame"
            | "custom-shape"
            | "rect"
            | "ellipse"
            | "circle"
            | "line"
            | "connector"
            | "polygon"
            | "polyline"
            | "path"
            | "regular-polygon"
            | "measure"
            | "caption"
            | "g"
            | "page-thumbnail"
            | "control"
    )
}

fn block(name: &str) -> bool {
    matches!(name, "p" | "h")
}

fn held(node: Xml<'_>, inside: bool) -> u64 {
    let mut count = 0;
    let mut waiting = vec![(node, inside)];
    while let Some((node, inside)) = waiting.pop() {
        for child in node.children() {
            if child.is_text() {
                if inside {
                    count += letters(child.text().unwrap_or_default());
                }
            } else if child.is_element() && !aside(&child) {
                let name = child.tag_name().name();
                waiting.push((
                    child,
                    block(name) || inside && !shaped(name) && name != "note",
                ));
            }
        }
    }
    count
}

fn visible(node: Xml<'_>) -> u64 {
    held(node, block(node.tag_name().name()))
}

fn within(node: Xml<'_>) -> u64 {
    let name = node.tag_name().name();
    held(node, !shaped(name) && name != "note")
}

fn small(node: Xml<'_>) -> bool {
    let side = |name: &str| length(node.value(name)).is_some_and(|side| side < ICON);
    side("width") && side("height")
}

fn described(node: Xml<'_>) -> String {
    let text = |name: &str| {
        node.part(name)
            .and_then(|n| n.text())
            .filter(|text| !text.trim().is_empty())
    };
    text("desc")
        .or_else(|| text("title"))
        .unwrap_or_default()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn count(node: Xml<'_>, name: &str) -> u32 {
    node.value(name)
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(1)
        .max(1)
}

fn rows<'a>(node: Xml<'a>, header: bool, out: &mut Vec<(Xml<'a>, bool)>) {
    for child in node.parts() {
        match child.tag_name().name() {
            "table-row" => out.push((child, header)),
            "table-header-rows" => rows(child, true, out),
            "table-rows" | "table-row-group" => rows(child, header, out),
            _ => {}
        }
    }
}

fn cells<'a>(row: Xml<'a>) -> impl Iterator<Item = Xml<'a>> {
    row.children()
        .filter(|n| n.is("table-cell") || n.is("covered-table-cell"))
}

impl<'a> Reader<'a> {
    fn walk(&mut self, node: Xml<'a>) -> Result<()> {
        if self.nesting > NESTING {
            self.embedded += 1;
            self.folded += visible(node);
            return Ok(());
        }
        self.nesting += 1;
        for child in node.parts() {
            if aside(&child) {
                continue;
            }
            match child.tag_name().name() {
                "p" | "h" => self.paragraph(child)?,
                "list" => self.list(child, None, 0, &mut Numbers::new())?,
                "table" => self.table(child)?,
                "soft-page-break" => self.turn(),
                "section" if child.value("display") == Some("none") => {
                    self.hidden += visible(child);
                }
                name if shaped(name) => self.shape(child)?,
                _ => self.walk(child)?,
            }
        }
        self.nesting -= 1;
        Ok(())
    }

    fn turn(&mut self) {
        if self.furniture.is_none() && !self.boxed {
            self.out.page += 1;
        }
    }

    fn list(
        &mut self,
        node: Xml<'a>,
        style: Option<&str>,
        depth: usize,
        numbers: &mut Numbers,
    ) -> Result<()> {
        if self.nesting > NESTING {
            self.embedded += 1;
            self.folded += visible(node);
            return Ok(());
        }
        self.nesting += 1;
        let own = node.value("style-name").or(style).map(str::to_owned);
        let goes_on = node.value("continue-numbering") == Some("true");
        if depth == 0 {
            if let Some(known) = node
                .value("continue-list")
                .and_then(|id| self.counts.get(id))
            {
                numbers.clone_from(known);
            } else if let Some((_, known)) = self
                .last
                .as_ref()
                .filter(|(last, _)| goes_on && (own.is_none() || *last == own))
            {
                numbers.clone_from(known);
            }
        }
        for item in node.parts() {
            let titled = item.is("list-header");
            if !titled && !item.is("list-item") {
                continue;
            }
            let start = item.value("start-value").and_then(|v| v.parse().ok());
            let outer = self.listed.replace(Listed {
                style: own.clone(),
                depth,
                numbers: std::mem::take(numbers),
                waiting: (!titled).then_some(start),
            });
            for child in item.parts() {
                if child.is("list") {
                    let mut held = self
                        .listed
                        .as_mut()
                        .map(|listed| std::mem::take(&mut listed.numbers))
                        .unwrap_or_default();
                    self.list(child, own.as_deref(), depth + 1, &mut held)?;
                    if let Some(listed) = &mut self.listed {
                        listed.numbers = held;
                    }
                } else if block(child.tag_name().name()) {
                    self.paragraph(child)?;
                } else if child.is("soft-page-break") {
                    self.turn();
                } else if child.is("table") {
                    self.table(child)?;
                } else if !aside(&child) {
                    self.walk(child)?;
                }
            }
            if let Some(listed) = std::mem::replace(&mut self.listed, outer) {
                *numbers = listed.numbers;
            }
        }
        if depth == 0 {
            if let Some(id) = node.value("id") {
                self.counts.insert(id.to_owned(), numbers.clone());
            }
            self.last = Some((own, numbers.clone()));
        }
        self.nesting -= 1;
        Ok(())
    }

    fn numbered(&mut self, usual: Option<&str>) -> Option<(u8, String)> {
        let listed = self.listed.as_mut()?;
        let start = listed.waiting.take()?;
        let style = listed.style.as_deref().or(usual).unwrap_or_default();
        let rungs = self.styles.lists.get(style).cloned().unwrap_or_default();
        let depth = listed.depth;
        Some((
            depth as u8,
            tallied(&rungs, depth, start, &mut listed.numbers),
        ))
    }

    fn paragraph(&mut self, node: Xml<'a>) -> Result<()> {
        let settled = self.styles.paragraph(node.value("style-name"));
        if settled.breaks && !self.paged && self.furniture.is_none() && !self.boxed {
            let begun = self.out.last().is_some();
            self.out.page += u32::from(begun);
        }
        let mut inline = Inline::default();
        let gone = node
            .descendants()
            .any(|n| n.is("hidden-paragraph") && n.value("is-hidden") == Some("true"));
        if gone {
            self.hidden += within(node);
            return Ok(());
        }
        self.inline(node, &settled.look, None, false, &mut inline);
        let label = self.numbered(settled.list.as_deref());
        let page = inline.page.unwrap_or(self.out.page);
        let now = std::mem::replace(&mut self.out.page, page);
        let total: u64 = inline.sizes.values().sum();
        let size = inline
            .sizes
            .iter()
            .max_by_key(|(size, count)| (**count, **size))
            .map_or(0.0, |(size, _)| *size as f32 / 2.0);
        let is = |wanted: &[&str]| {
            settled
                .names
                .iter()
                .any(|name| wanted.contains(&name.as_str()))
        };
        let level = if node.is("h") {
            Some(
                node.value("outline-level")
                    .and_then(|v| v.parse::<u8>().ok())
                    .unwrap_or(1),
            )
        } else {
            heading(&settled.names)
        };
        let contents = settled.names.iter().find_map(|name| {
            ["contents ", "toc "]
                .iter()
                .find_map(|lead| name.strip_prefix(lead))
                .and_then(|depth| depth.trim().parse::<u8>().ok())
        });
        let mut rich = inline.rich;
        let element = if let Some(role) = self.furniture {
            self.out.add(role, rich)
        } else if is(&["preformatted text", "html preformatted", "source code"]) {
            self.code(rich);
            None
        } else if let Some(level) = level {
            let label = match label {
                Some((_, label)) => label,
                None if node.is("h") && node.value("is-list-header") != Some("true") => {
                    let outline = self.styles.outline.clone();
                    let depth = usize::from(level.clamp(1, 20)) - 1;
                    let start = node.value("start-value").and_then(|v| v.parse().ok());
                    tallied(&outline, depth, start, &mut self.headings)
                }
                None => String::new(),
            };
            if rich.is_blank() {
                None
            } else {
                let label = label.trim_start_matches('•');
                self.out.heading(level, rich.labelled(label))
            }
        } else if let Some((depth, label)) = label {
            self.out.item(depth, &label, rich)
        } else if is(&["title"]) {
            rich.text = rich.text.replace('\n', " ");
            self.out.add(Role::Title, rich)
        } else if is(&["caption"]) {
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
                self.out.ordinary(settled.placed);
            }
        }
        self.out.page = now;
        let listed = self.listed.take();
        for shape in inline.after {
            self.shape(shape)?;
        }
        self.listed = listed;
        Ok(())
    }

    fn code(&mut self, rich: Rich) {
        if let Some(last) = self.out.last()
            && last.role == Role::Code
        {
            let count = letters(&rich.text) - rich.made;
            last.text.push('\n');
            last.text.push_str(&rich.text);
            self.out.credit(count);
            return;
        }
        self.out.add(
            Role::Code,
            Rich {
                spans: Vec::new(),
                ..rich
            },
        );
    }

    fn inline(
        &mut self,
        node: Xml<'a>,
        look: &Look,
        link: Option<&str>,
        code: bool,
        into: &mut Inline<'a>,
    ) {
        let on = |flag: Option<bool>| flag == Some(true);
        let raised = look.raised.unwrap_or(0);
        let style = Style {
            bold: on(look.bold),
            italic: on(look.italic),
            underline: on(look.underline) && link.is_none(),
            strikeout: on(look.strike),
            highlight: on(look.highlight),
            superscript: raised > 0,
            subscript: raised < 0,
            code,
            link: link.filter(|link| !link.is_empty()).map(str::to_owned),
            change: None,
        };
        for child in node.children() {
            if child.is_text() {
                let text = child.text().unwrap_or_default();
                let count = letters(text);
                if on(look.hidden) {
                    self.hidden += count;
                    continue;
                }
                if look.blackened() {
                    self.blackened += count;
                    into.rich.black_out(text);
                    continue;
                }
                if count > 0 {
                    into.page.get_or_insert(self.out.page);
                    *into.sizes.entry(look.size.unwrap_or(24)).or_default() += count;
                    into.bold += if style.bold { count } else { 0 };
                }
                let mut held = String::with_capacity(text.len());
                let mut open = into.rich.text.is_empty() || into.rich.text.ends_with([' ', '\n']);
                for c in text.chars() {
                    let blank = matches!(c, ' ' | '\n' | '\r' | '\t');
                    if !(blank && open) {
                        held.push(if blank { ' ' } else { c });
                    }
                    open = blank;
                }
                if on(look.caps) {
                    held = raised_case(&held);
                }
                into.rich.push(&held, &style);
                continue;
            }
            if !child.is_element() || child.is("hidden-paragraph") {
                continue;
            }
            let name = child.tag_name().name();
            match name {
                _ if on(look.hidden) && (name == "note" || shaped(name)) => {
                    self.hidden += within(child);
                }
                "s" | "tab" | "line-break" if on(look.hidden) => {}
                "note" => self.note(child, into),
                "s" => {
                    let count = count(child, "c").min(200) as usize;
                    into.rich.push(&" ".repeat(count), &style);
                }
                "tab" => into.rich.push("\t", &Style::default()),
                "line-break" => into.rich.push("\n", &Style::default()),
                "soft-page-break" => self.turn(),
                _ if aside(&child) => {}
                "span" => {
                    let settled = self.styles.settle("text", child.value("style-name"));
                    let code = code
                        || settled.names.iter().any(|name| {
                            matches!(
                                name.as_str(),
                                "source text" | "teletype" | "verbatim char" | "html code"
                            )
                        });
                    self.inline(child, &settled.look.over(look), link, code, into);
                }
                "a" => {
                    let target = child.value("href").unwrap_or_default();
                    let link = if drawing::address(target) {
                        drawing::cleaned(target)
                    } else {
                        String::new()
                    };
                    self.inline(child, look, Some(&link), code, into);
                }
                "ruby" => {
                    for part in child.parts() {
                        let above = part.is("ruby-text");
                        if above && within(part) > 0 {
                            into.rich.mark("(", &style);
                        }
                        self.inline(part, look, link, code, into);
                        if above && within(part) > 0 {
                            into.rich.mark(")", &style);
                        }
                    }
                }
                name if shaped(name) => {
                    if !self.formula(child, into) {
                        into.after.push(child);
                    }
                }
                _ => self.inline(child, look, link, code, into),
            }
        }
    }

    fn note(&mut self, node: Xml<'a>, into: &mut Inline<'a>) {
        let Some(body) = node.part("note-body") else {
            return;
        };
        let label = if node.value("note-class") == Some("endnote") {
            self.ends += 1;
            roman(self.ends)
        } else {
            self.feet += 1;
            self.feet.to_string()
        };
        into.page.get_or_insert(self.out.page);
        into.rich.mark(&format!("[^{label}]"), &Style::default());
        self.notes.push(Note {
            body,
            label,
            page: self.out.page,
        });
    }

    fn annotations(&mut self) -> Result<()> {
        let mut at = 0;
        while at < self.notes.len() {
            let note = &self.notes[at];
            let (body, page) = (note.body, note.page);
            let label = format!("[^{}]:", note.label);
            at += 1;
            let content = self.cell(body)?;
            let now = std::mem::replace(&mut self.out.page, page);
            self.out
                .add(Role::Footnote, content.trimmed().labelled(&label));
            self.out.page = now;
        }
        Ok(())
    }

    fn cell(&mut self, node: Xml<'a>) -> Result<Rich> {
        let page = self.out.page;
        let outer = std::mem::take(&mut self.out);
        self.out.page = page;
        let boxed = std::mem::replace(&mut self.boxed, true);
        let listed = self.listed.take();
        let furniture = self.furniture.take();
        let result = self.walk(node);
        self.furniture = furniture;
        self.listed = listed;
        self.boxed = boxed;
        let inner = std::mem::replace(&mut self.out, outer);
        result?;
        Ok(inner.joined())
    }

    fn part(&mut self, href: Option<&str>) -> Result<Option<String>> {
        let Some(package) = &mut self.package else {
            return Ok(None);
        };
        let Some(href) = href else {
            return Ok(None);
        };
        package.text(&format!("{}/content.xml", joined("", href)))
    }

    fn formula(&mut self, node: Xml<'a>, into: &mut Inline<'a>) -> bool {
        let Some(object) = node.part("object") else {
            return false;
        };
        let part = self.part(object.value("href")).ok().flatten();
        let tree = part.as_ref().and_then(|xml| parsed(xml, "formula").ok());
        let root = match &tree {
            Some(tree) => Some(tree.root_element()),
            None => object.part("math"),
        };
        let Some(root) = root.filter(|root| root.is("math")) else {
            return false;
        };
        let text = Markup::read(root, 0).latex();
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        if !text.is_empty() {
            into.page.get_or_insert(self.out.page);
            into.rich.mark(&format!("${text}$"), &Style::default());
        }
        true
    }

    fn shape(&mut self, node: Xml<'a>) -> Result<()> {
        match node.tag_name().name() {
            "g" => {
                for child in node.parts().filter(|n| shaped(n.tag_name().name())) {
                    self.shape(child)?;
                }
                Ok(())
            }
            "frame" => self.frame(node),
            "control" | "page-thumbnail" => Ok(()),
            _ => self.walk(node),
        }
    }

    fn frame(&mut self, node: Xml<'a>) -> Result<()> {
        if let Some(table) = node.part("table") {
            return self.table(table);
        }
        if let Some(text) = node.part("text-box") {
            return self.walk(text);
        }
        if let Some(object) = node.part("object") {
            let part = self.part(object.value("href"));
            let part = part.and_then(|part| match part {
                Some(xml) => match parsed(&xml, "the embedded object") {
                    Ok(_) => Ok(Some(xml)),
                    Err(problem) => Err(problem),
                },
                None => Ok(None),
            });
            let part = part.unwrap_or_else(|problem| {
                self.out.finding(format!(
                    "an embedded object cannot be read and is left out: {}",
                    problem.root_cause()
                ));
                None
            });
            let tree = part
                .as_ref()
                .and_then(|xml| parsed(xml, "the embedded object").ok());
            let root = match &tree {
                Some(tree) => Some(tree.root_element()),
                None => object.parts().next(),
            };
            if let Some(root) = root {
                if let Some(chart) = root
                    .descendants()
                    .find(|n| n.is("chart") && n.parent().is_some_and(|up| up.is("chart")))
                {
                    self.chart(chart);
                    return Ok(());
                }
                if root.is("math") {
                    let text = Markup::read(root, 0).latex();
                    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
                    if !text.is_empty() {
                        self.out
                            .add(Role::Paragraph, Rich::made(format!("${text}$")));
                    }
                    return Ok(());
                }
            }
            self.embedded += 1;
        }
        if self.furniture.is_some() {
            return Ok(());
        }
        if node.value("decorative") == Some("true") {
            return Ok(());
        }
        if node.part("image").is_some() || node.part("object-ole").is_some() {
            let label = described(node);
            if small(node) && label.trim().is_empty() {
                return Ok(());
            }
            let part = node
                .part("image")
                .and_then(|n| n.value("href"))
                .filter(|target| !target.contains(':'))
                .map(|target| joined("", target));
            self.out.picture(&label, part);
        }
        Ok(())
    }

    fn chart(&mut self, chart: Xml<'_>) {
        let words = |node: Xml<'_>| {
            node.parts()
                .filter(|n| n.is("p"))
                .flat_map(|n| n.descendants())
                .filter(|n| n.is_text())
                .filter_map(|n| n.text())
                .collect::<Vec<_>>()
                .join(" ")
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
        };
        if let Some(title) = chart.part("title") {
            self.out.add(Role::Caption, Rich::made(words(title)));
        }
        let Some(table) = chart.part("table").filter(|_| !self.tabled) else {
            return;
        };
        let mut held = Vec::new();
        rows(table, false, &mut held);
        let mut grid = Grid::default();
        for (at, (row, header)) in held.iter().enumerate().take(5000) {
            let mut col = 0;
            for cell in cells(*row).take(200) {
                grid.cells.push(GridCell {
                    row: at as u32,
                    col,
                    rowspan: 1,
                    colspan: 1,
                    header: *header,
                    content: Rich::made(drawing::figure(&words(cell))),
                });
                col += 1;
            }
            grid.cols = grid.cols.max(col);
            grid.rows = at as u32 + 1;
        }
        if grid.cells.iter().any(|cell| !cell.content.is_blank()) {
            self.out.table(grid.compact());
        }
    }

    fn table(&mut self, node: Xml<'a>) -> Result<()> {
        let mut held = Vec::new();
        rows(node, false, &mut held);
        let all: Vec<Xml<'a>> = held
            .iter()
            .flat_map(|(row, _)| cells(*row))
            .filter(|cell| cell.is("table-cell"))
            .collect();
        let blocks = |cell: &Xml<'_>| cell.parts().filter(|n| !aside(n) && within(*n) > 0).count();
        let single =
            all.len() == held.len() && (held.len() == 1 || all.iter().any(|cell| blocks(cell) > 1));
        let nested: u64 = all
            .iter()
            .flat_map(|cell| cell.parts().filter(|n| n.is("table")))
            .map(visible)
            .sum();
        if single || nested * 2 > visible(node) || self.furniture.is_some() {
            for cell in all {
                self.walk(cell)?;
            }
            return Ok(());
        }
        let page = self.out.page;
        let grid = self.grid(&held)?.compact();
        let now = std::mem::replace(&mut self.out.page, page);
        if self.boxed {
            self.out.add(Role::Paragraph, grid.lines());
        } else {
            self.out.table(grid);
        }
        self.out.page = now;
        Ok(())
    }

    fn headed(&self, row: Xml<'_>) -> bool {
        let mut any = false;
        cells(row).all(|cell| {
            cell.parts()
                .filter(|n| n.is("p") && within(*n) > 0)
                .all(|line| {
                    any = true;
                    let settled = self.styles.settle("paragraph", line.value("style-name"));
                    settled
                        .names
                        .iter()
                        .any(|name| matches!(name.as_str(), "table heading" | "table header"))
                })
        }) && any
    }

    fn grid(&mut self, held: &[(Xml<'a>, bool)]) -> Result<Grid> {
        let titled = held.iter().take_while(|(_, header)| *header).count();
        let headers = if titled > 0 && titled < held.len() {
            titled
        } else {
            let first = held.first().is_some_and(|(row, _)| self.headed(*row));
            usize::from(titled > 0 || first && held.len() > 1)
        };
        let mut grid = Grid::default();
        for (row, _) in held {
            let copies = count(*row, "number-rows-repeated").min(REPEATS);
            let from = grid.cells.len();
            let at = grid.rows;
            let mut col = 0;
            for cell in cells(*row) {
                let repeated = count(cell, "number-columns-repeated").min(REPEATS);
                let content = self.cell(cell)?;
                if content.is_blank() || cell.is("covered-table-cell") {
                    if let Some(last) = grid.cells.last_mut().filter(|_| !content.is_blank()) {
                        last.content.push("\n", &Style::default());
                        last.content.append(&content);
                    }
                    col += repeated;
                    continue;
                }
                let across = count(cell, "number-columns-spanned").min(REPEATS);
                let down = count(cell, "number-rows-spanned").min(REPEATS);
                for copy in 0..repeated {
                    let mut content = content.clone();
                    if copy > 0 {
                        content.made = letters(&content.text);
                    }
                    grid.cells.push(GridCell {
                        row: at,
                        col,
                        rowspan: down,
                        colspan: across,
                        header: (at as usize) < headers,
                        content,
                    });
                    col += 1;
                }
            }
            grid.cols = grid.cols.max(col);
            grid.rows += 1;
            if grid.cells.len() > from {
                for copy in 1..copies {
                    for index in from..grid.cells.len().min(from + (col as usize)) {
                        let own = &grid.cells[index];
                        if own.row != at {
                            break;
                        }
                        let mut content = own.content.clone();
                        content.made = letters(&content.text);
                        let (col, colspan, header) = (own.col, own.colspan, own.header);
                        grid.cells.push(GridCell {
                            row: at + copy,
                            col,
                            rowspan: 1,
                            colspan,
                            header,
                            content,
                        });
                    }
                    grid.rows += 1;
                }
            }
        }
        for cell in &mut grid.cells {
            cell.rowspan = cell.rowspan.min(grid.rows - cell.row);
            cell.colspan = cell.colspan.min(grid.cols - cell.col).max(1);
        }
        Ok(grid)
    }

    fn gather(&mut self, node: Xml<'a>, out: &mut Vec<Item<'a>>) {
        for child in node.parts() {
            let name = child.tag_name().name();
            if name == "g" || name == "a" {
                self.gather(child, out);
                continue;
            }
            if !shaped(name) {
                continue;
            }
            let side = |name: &str| length(child.value(name));
            let mut area = Area {
                x: side("x").or_else(|| side("x1")).unwrap_or(0.0),
                y: side("y").or_else(|| side("y1")).unwrap_or(0.0),
                w: side("width").unwrap_or(0.0),
                h: side("height").unwrap_or(0.0),
            };
            if let Some(moved) = child
                .value("transform")
                .and_then(|text| text.split("translate").nth(1))
                .and_then(|text| text.split(['(', ')']).nth(1))
            {
                let mut sides = moved.split([' ', ',']).filter(|part| !part.is_empty());
                area.x += length(sides.next()).unwrap_or(0.0);
                area.y += length(sides.next()).unwrap_or(0.0);
            }
            out.push(Item {
                node: child,
                area,
                kind: child.value("class").unwrap_or_default(),
            });
        }
    }

    fn page(&mut self, node: Xml<'a>, size: (f64, f64)) -> Result<()> {
        let first = self.out.page == 1;
        if self
            .styles
            .settle("drawing-page", node.value("style-name"))
            .gone
        {
            self.out.finding("this slide is hidden in the presentation");
        }
        let comments = node.parts().filter(|n| n.is("annotation")).count();
        if comments > 0 {
            self.out
                .finding("comments on this slide are not part of the text");
        }
        let mut items = Vec::new();
        self.gather(node, &mut items);
        let opening = items.iter().any(|item| item.kind == "subtitle");
        let (mut leading, rest): (Vec<Item<'_>>, Vec<Item<'_>>) =
            items.into_iter().partition(|item| item.kind == "title");
        let (mut behind, mut front): (Vec<Item<'_>>, Vec<Item<'_>>) = rest
            .into_iter()
            .partition(|item| item.area.w * item.area.h > 0.8 * size.0 * size.1);
        let areas: Vec<Area> = front.iter().map(|item| item.area).collect();
        let mut ranks = vec![0; front.len()];
        for (rank, at) in reading(&areas).into_iter().enumerate() {
            ranks[at] = rank;
        }
        let mut ranks = ranks.into_iter();
        front.sort_by_cached_key(|_| ranks.next());
        leading.append(&mut behind);
        leading.append(&mut front);
        for item in leading {
            match item.kind {
                "title" => {
                    let mut content = self.cell(item.node)?.trimmed();
                    content.text = content.text.replace('\n', " ");
                    if first && opening {
                        self.out.add(Role::Title, content);
                    } else {
                        self.out.heading(2, content);
                    }
                }
                "header" | "footer" | "date-time" | "page-number" => {
                    self.furniture = Some(match item.kind {
                        "header" => Role::Header,
                        "page-number" => Role::PageNumber,
                        _ => Role::Footer,
                    });
                    self.shape(item.node)?;
                    self.furniture = None;
                }
                _ => self.shape(item.node)?,
            }
        }
        let spoken: Vec<Xml<'a>> = node
            .parts()
            .filter(|n| n.is("notes"))
            .flat_map(|n| n.children())
            .filter(|n| n.is("frame") && n.value("class") == Some("notes") && visible(*n) > 0)
            .collect();
        if !spoken.is_empty() {
            self.out.heading(3, Rich::made("Notes"));
        }
        for frame in spoken {
            self.shape(frame)?;
        }
        Ok(())
    }

    fn edges(
        &mut self,
        pages: &[Xml<'a>],
        kind: &str,
        role: Role,
        styles: &mut Styles,
    ) -> Result<u64> {
        std::mem::swap(&mut self.styles, styles);
        let mut seen = HashSet::new();
        let mut count = 0;
        for margin in pages.iter().flat_map(|page| page.children()) {
            let name = margin.tag_name().name();
            if !margin.is_element()
                || name
                    .strip_suffix("-first")
                    .or(name.strip_suffix("-left"))
                    .unwrap_or(name)
                    != kind
                || margin.value("display") == Some("false")
            {
                continue;
            }
            let text: String = margin
                .descendants()
                .filter(|n| n.is_text())
                .filter_map(|n| n.text())
                .collect();
            if !seen.insert(text) {
                continue;
            }
            let page = self.out.page;
            self.furniture = Some(role);
            count += visible(margin);
            self.walk(margin)?;
            self.furniture = None;
            self.out.page = page;
        }
        std::mem::swap(&mut self.styles, styles);
        Ok(count)
    }

    fn sheets(&mut self, body: Xml<'a>) -> Result<u64> {
        let tables: Vec<Xml<'a>> = body.parts().filter(|n| n.is("table")).collect();
        let many = tables.len() > 1;
        let mut source = 0;
        for (at, table) in tables.into_iter().enumerate() {
            self.out.page = at as u32 + 1;
            if self.styles.settle("table", table.value("style-name")).gone {
                self.out.finding("this sheet is hidden in the workbook");
            }
            let (sheet, frames) = self.sheet(table)?;
            source += sheet.letters();
            let named = many || !unnamed(&sheet.name);
            self.tabled = !sheet.entries.is_empty();
            if !sheet.entries.is_empty() {
                sheet.write(named, &mut self.out);
            }
            for frame in frames {
                source += visible(frame);
                self.shape(frame)?;
            }
            self.tabled = false;
        }
        Ok(source)
    }

    fn report(&mut self, body: Xml<'_>, slides: bool) {
        self.out.page = 1;
        let mut kept = 0;
        let mut dropped = 0;
        let mut comments = 0;
        for node in body.descendants().filter(|n| n.is_element()) {
            match node.tag_name().name() {
                "insertion" => kept += 1,
                "deletion" => dropped += 1,
                "annotation" => comments += 1,
                _ => {}
            }
        }
        if kept + dropped > 0 {
            self.out.finding(format!(
                "tracked changes are shown as accepted: {kept} insertion(s) kept, {dropped} deletion(s) left out"
            ));
        }
        if comments > 0 && !slides {
            self.out
                .finding(format!("{comments} comment(s) are not part of the text"));
        }
        if self.blackened > 0 {
            self.out.finding(blackened(self.blackened));
        }
        if self.hidden > 0 {
            self.out.finding(format!(
                "{} characters of hidden text left out",
                self.hidden
            ));
        }
        if self.embedded > 0 {
            self.out.finding(format!(
                "{} embedded document(s) were not read",
                self.embedded
            ));
        }
    }

    fn sheet(&mut self, table: Xml<'a>) -> Result<(Sheet, Vec<Xml<'a>>)> {
        let mut sheet = Sheet {
            name: table.value("name").unwrap_or_default().to_owned(),
            ..Sheet::default()
        };
        let mut columns: Vec<(u32, Option<&str>)> = Vec::new();
        let mut waiting: Vec<Xml<'_>> = vec![table];
        while let Some(node) = waiting.pop() {
            for child in node.parts() {
                match child.tag_name().name() {
                    "table-column" => columns.push((
                        count(child, "number-columns-repeated"),
                        child.value("default-cell-style-name"),
                    )),
                    "table-columns" | "table-header-columns" | "table-column-group" => {
                        waiting.push(child);
                    }
                    _ => {}
                }
            }
        }
        let usual = |col: u32| {
            let mut end = 0;
            columns
                .iter()
                .find(|(count, _)| {
                    end += count;
                    col < end
                })
                .and_then(|(_, style)| *style)
        };
        let mut held = Vec::new();
        rows(table, false, &mut held);
        let mut frames: Vec<Xml<'a>> = table
            .parts()
            .filter(|n| n.is("shapes"))
            .flat_map(|n| n.children())
            .collect();
        let mut looks: HashMap<String, Look> = HashMap::new();
        let mut at: u32 = 0;
        let mut strayed = 0;
        for (row, _) in held {
            let copies = count(row, "number-rows-repeated");
            let from = sheet.entries.len();
            let mut col = 0;
            for cell in cells(row) {
                let repeated = count(cell, "number-columns-repeated");
                frames.extend(
                    cell.children()
                        .filter(|n| n.is("a") || n.is_element() && shaped(n.tag_name().name())),
                );
                let (across, down) = (
                    count(cell, "number-columns-spanned"),
                    count(cell, "number-rows-spanned"),
                );
                if across > 1 || down > 1 {
                    sheet.merges.push(Reach {
                        top: at,
                        left: col,
                        bottom: at.saturating_add(down - 1),
                        right: col.saturating_add(across - 1),
                    });
                }
                let kind = cell.value("value-type").unwrap_or_default();
                if !kind.is_empty() || cell.part("p").is_some() {
                    let style = cell
                        .value("style-name")
                        .or_else(|| row.value("default-cell-style-name"))
                        .or_else(|| usual(col))
                        .unwrap_or_default();
                    if !looks.contains_key(style) {
                        let settled = self.styles.settle("table-cell", Some(style));
                        looks.insert(style.to_owned(), settled.look);
                    }
                    let look = &looks[style];
                    let mut whole = Inline::default();
                    for line in cell.parts().filter(|n| n.is("p")) {
                        if !whole.rich.is_blank() {
                            whole.rich.push("\n", &Style::default());
                        }
                        self.inline(line, look, None, false, &mut whole);
                    }
                    frames.append(&mut whole.after);
                    let mut content = whole.rich.trimmed();
                    if content.is_blank() {
                        let shown = |name: &str| cell.value(name).unwrap_or_default().to_owned();
                        let text = match kind {
                            "float" | "percentage" | "currency" => shown("value")
                                .parse::<f64>()
                                .map_or_else(|_| shown("value"), general),
                            "boolean" => shown("boolean-value").to_uppercase(),
                            "date" => shown("date-value"),
                            "time" => shown("time-value"),
                            "string" => shown("string-value"),
                            _ => String::new(),
                        };
                        content = Rich::plain(text);
                    }
                    if !content.is_blank() {
                        let number =
                            matches!(kind, "float" | "percentage" | "currency" | "date" | "time");
                        if col >= COLUMNS {
                            strayed += 1;
                        }
                        for copy in 0..repeated.min(REPEATS).min(COLUMNS.saturating_sub(col)) {
                            sheet.entries.push(Entry {
                                row: at,
                                col: col + copy,
                                content: content.clone(),
                                number,
                                bold: look.bold == Some(true),
                            });
                        }
                    }
                }
                col = col.saturating_add(repeated);
            }
            let until = sheet.entries.len();
            if at >= ROWS {
                sheet.entries.truncate(from);
                strayed += until - from;
            } else if until > from {
                for copy in 1..copies.min(REPEATS) {
                    for index in from..until {
                        let own = &sheet.entries[index];
                        let (col, content) = (own.col, own.content.clone());
                        let (number, bold) = (own.number, own.bold);
                        sheet.entries.push(Entry {
                            row: at + copy,
                            col,
                            content,
                            number,
                            bold,
                        });
                    }
                }
                anyhow::ensure!(
                    sheet.entries.len() <= CELLS,
                    "The workbook holds more than {CELLS} cells"
                );
            }
            at = at.saturating_add(copies);
        }
        if strayed > 0 {
            self.out.finding(format!(
                "{strayed} cell(s) lie outside the limits of a sheet and are left out"
            ));
        }
        Ok((sheet, frames))
    }
}

fn margins<'a>(content: Xml<'a>, styles: Xml<'a>) -> Vec<Xml<'a>> {
    let Some(masters) = styles.part("master-styles") else {
        return Vec::new();
    };
    let pages: Vec<Xml<'a>> = masters.parts().filter(|n| n.is("master-page")).collect();
    let find = |name: &str| {
        pages
            .iter()
            .find(|n| n.value("name") == Some(name))
            .copied()
    };
    let mut waiting: Vec<Xml<'a>> = find("Standard")
        .or_else(|| pages.first().copied())
        .into_iter()
        .collect();
    waiting.extend(
        content
            .part("automatic-styles")
            .into_iter()
            .flat_map(|n| n.children())
            .filter_map(|n| find(n.value("master-page-name")?)),
    );
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    while let Some(page) = waiting.pop() {
        if seen.insert(page.id()) {
            out.push(page);
            waiting.extend(page.value("next-style-name").and_then(find));
        }
    }
    out
}

pub fn read(mut package: Package) -> Result<Document> {
    if package
        .text("META-INF/manifest.xml")?
        .is_some_and(|text| text.contains("encryption-data"))
    {
        bail!("it is password-protected; supply an unlocked copy");
    }
    let content = package
        .text("content.xml")?
        .context("The file holds no document")?;
    let styles = package
        .text("styles.xml")?
        .unwrap_or_else(|| "<document-styles/>".to_owned());
    let (content, styles) = (
        parsed(&content, "content.xml")?,
        parsed(&styles, "styles.xml")?,
    );
    built(Some(package), content.root_element(), styles.root_element())
}

pub fn is(head: &[u8]) -> bool {
    let head = String::from_utf8_lossy(head);
    head.trim_start_matches('\u{feff}')
        .trim_start()
        .starts_with('<')
        && head.contains("<office:document")
}

pub fn flat(text: &str) -> Result<Document> {
    let tree = parsed(text, "The file")?;
    built(None, tree.root_element(), tree.root_element())
}

fn built<'a>(package: Option<Package>, content: Xml<'a>, other: Xml<'a>) -> Result<Document> {
    let mut common = Styles::default();
    for part in other.parts().filter(|n| n.is("styles")) {
        common.take(part);
    }
    let mut own = common.clone();
    for part in content.parts().filter(|n| n.is("automatic-styles")) {
        own.take(part);
    }
    for part in other.parts().filter(|n| n.is("automatic-styles")) {
        common.take(part);
    }
    let body = content
        .part("body")
        .and_then(|n| {
            n.parts().find(|n| {
                ["text", "presentation", "drawing", "spreadsheet"].contains(&n.tag_name().name())
            })
        })
        .context("The file holds no document")?;
    let mut reader = Reader {
        package,
        styles: own,
        out: Builder::new(),
        listed: None,
        last: None,
        counts: HashMap::new(),
        headings: Numbers::new(),
        notes: Vec::new(),
        ends: 0,
        feet: 0,
        paged: body.descendants().any(|n| n.is("soft-page-break")),
        furniture: None,
        nesting: 0,
        boxed: false,
        tabled: false,
        hidden: 0,
        blackened: 0,
        folded: 0,
        embedded: 0,
    };
    let mut source = 0;
    let format = match body.tag_name().name() {
        "text" => {
            let pages = margins(content, other);
            source += reader.edges(&pages, "header", Role::Header, &mut common)?;
            source += visible(body);
            reader.walk(body)?;
            source += reader.edges(&pages, "footer", Role::Footer, &mut common)?;
            "odt"
        }
        "spreadsheet" => {
            source += reader.sheets(body)?;
            "ods"
        }
        kind => {
            let size = other
                .descendants()
                .filter(|n| n.is("page-layout-properties"))
                .find_map(|n| {
                    Some((
                        length(n.value("page-width"))?,
                        length(n.value("page-height"))?,
                    ))
                })
                .unwrap_or((720.0, 540.0));
            for (at, page) in body.parts().filter(|n| n.is("page")).enumerate() {
                reader.out.page = at as u32 + 1;
                source += visible(page);
                source += page
                    .parts()
                    .filter(|n| n.is("notes"))
                    .flat_map(|n| n.children())
                    .filter(|n| n.is("frame") && n.value("class") == Some("notes"))
                    .map(visible)
                    .sum::<u64>();
                reader.page(page, size)?;
            }
            reader.out.presented();
            if kind == "drawing" { "odg" } else { "odp" }
        }
    };
    reader.annotations()?;
    reader.report(body, matches!(format, "odp" | "odg"));
    reader.out.source =
        Some(source.saturating_sub(reader.hidden + reader.blackened + reader.folded));
    Ok(reader.out.finish(format))
}

fn tallied(rungs: &[Rung], depth: usize, start: Option<u32>, numbers: &mut Numbers) -> String {
    if numbers.len() <= depth {
        numbers.resize(depth + 1, None);
    }
    let first = rungs.get(depth).map_or(1, |rung| rung.start);
    numbers[depth] = Some(match (start, numbers[depth]) {
        (Some(start), _) => start,
        (None, Some(number)) => number.saturating_add(1),
        (None, None) => first,
    });
    numbers.truncate(depth + 1);
    match rungs.get(depth) {
        Some(rung) if !rung.bullet => label(rungs, depth, numbers),
        _ => "•".to_owned(),
    }
}

fn raised_case(text: &str) -> String {
    text.chars()
        .map(|c| {
            let mut upper = c.to_uppercase();
            match (upper.next(), upper.next()) {
                (Some(upper), None) => upper,
                _ => c,
            }
        })
        .collect()
}
