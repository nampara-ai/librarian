use super::{
    build::{Builder, Grid, GridCell, Rich, Style, letters},
    drawing,
    math::latex,
    numbering::{alphabetic, roman},
    order::{Area, reading},
    package::{Package, Reading, Relations, Xml, parsed},
};
use crate::parse::symbols;
use anyhow::{Context, Result};
use librarian_core::layout::{Document, Role};
use std::{collections::HashMap, rc::Rc};

const DEPTH: usize = 9;

#[derive(Clone, Debug)]
enum Bullet {
    Absent,
    Sign,
    Count(String, u32),
}

#[derive(Clone, Default, Debug)]
struct Level {
    bullet: Option<Bullet>,
    bold: Option<bool>,
    italic: Option<bool>,
}

type Levels = [Level; DEPTH];

#[derive(Clone, Default, Debug)]
struct Place {
    kind: String,
    index: Option<String>,
    area: Option<Area>,
    levels: Levels,
}

#[derive(Default)]
struct Model {
    kind: String,
    places: Vec<Place>,
    title: Levels,
    body: Levels,
    other: Levels,
    master: Option<Rc<Model>>,
}

#[derive(Clone, Copy)]
struct Frame {
    scale: (f64, f64),
    shift: (f64, f64),
}

struct Item<'a> {
    node: Xml<'a>,
    area: Area,
    place: Option<Place>,
}

struct Reader {
    package: Package,
    models: HashMap<String, Rc<Model>>,
    relations: Relations,
    out: Builder,
    source: u64,
    hidden: u64,
    size: (f64, f64),
}

fn flag(node: Xml<'_>, name: &str) -> Option<bool> {
    node.value(name).map(|v| matches!(v, "1" | "true" | "on"))
}

fn level(node: Xml<'_>) -> Level {
    let bullet = node.parts().find_map(|n| match n.tag_name().name() {
        "buNone" => Some(Bullet::Absent),
        "buChar" | "buBlip" => Some(Bullet::Sign),
        "buAutoNum" => Some(Bullet::Count(
            n.value("type").unwrap_or("arabicPeriod").to_owned(),
            n.value("startAt").and_then(|v| v.parse().ok()).unwrap_or(1),
        )),
        _ => None,
    });
    let run = node.part("defRPr");
    Level {
        bullet,
        bold: run.and_then(|n| flag(n, "b")),
        italic: run.and_then(|n| flag(n, "i")),
    }
}

fn levels(node: Option<Xml<'_>>) -> Levels {
    let mut found = Levels::default();
    let Some(node) = node else {
        return found;
    };
    for child in node.parts() {
        let name = child.tag_name().name();
        let depth = name
            .strip_prefix("lvl")
            .and_then(|rest| rest.strip_suffix("pPr"))
            .and_then(|depth| depth.parse::<usize>().ok());
        if let Some(depth) = depth.filter(|depth| (1..=DEPTH).contains(depth)) {
            found[depth - 1] = level(child);
        }
    }
    found
}

fn area(node: Xml<'_>) -> Option<Area> {
    let transform = node
        .parts()
        .find(|n| matches!(n.tag_name().name(), "spPr" | "grpSpPr"))
        .and_then(|n| n.part("xfrm"))
        .or_else(|| node.part("xfrm"))?;
    let number = |part: &str, name: &str| transform.part(part)?.value(name)?.parse::<f64>().ok();
    Some(Area {
        x: number("off", "x")?,
        y: number("off", "y")?,
        w: number("ext", "cx")?,
        h: number("ext", "cy")?,
    })
}

fn inner(node: Xml<'_>) -> Option<(Area, Area)> {
    let outer = area(node)?;
    let transform = node.part("grpSpPr")?.part("xfrm")?;
    let number = |part: &str, name: &str| transform.part(part)?.value(name)?.parse::<f64>().ok();
    Some((
        outer,
        Area {
            x: number("chOff", "x")?,
            y: number("chOff", "y")?,
            w: number("chExt", "cx")?,
            h: number("chExt", "cy")?,
        },
    ))
}

fn named(node: Xml<'_>) -> Option<Xml<'_>> {
    node.parts()
        .find(|n| n.tag_name().name().starts_with("nv"))
        .and_then(|n| n.part("cNvPr"))
}

fn place(node: Xml<'_>) -> Option<Place> {
    let holder = node
        .parts()
        .find(|n| n.tag_name().name().starts_with("nv"))?
        .part("nvPr")?
        .part("ph")?;
    Some(Place {
        kind: holder.value("type").unwrap_or("obj").to_owned(),
        index: holder.value("idx").map(str::to_owned),
        area: area(node),
        levels: levels(node.part("txBody").and_then(|n| n.part("lstStyle"))),
    })
}

fn visible(node: Xml<'_>) -> u64 {
    let mut count = 0;
    let mut waiting = vec![node];
    while let Some(node) = waiting.pop() {
        match node.tag_name().name() {
            "oMath" | "oMathPara" => {}
            "AlternateContent" => waiting.extend(drawing::chosen(node)),
            "t" => count += letters(node.text().unwrap_or_default()),
            _ => waiting.extend(node.parts()),
        }
    }
    count
}

fn counted(number: u32, kind: &str) -> String {
    let sign = if kind.starts_with("alphaLc") {
        alphabetic(number)
    } else if kind.starts_with("alphaUc") {
        alphabetic(number).to_uppercase()
    } else if kind.starts_with("romanLc") {
        roman(number)
    } else if kind.starts_with("romanUc") {
        roman(number).to_uppercase()
    } else {
        number.to_string()
    };
    if kind.ends_with("ParenBoth") {
        format!("({sign})")
    } else if kind.ends_with("ParenR") {
        format!("{sign})")
    } else if kind.ends_with("Plain") {
        sign
    } else {
        format!("{sign}.")
    }
}

pub fn read(mut package: Package, main: &str, format: &str) -> Result<Document> {
    let xml = package
        .text(main)?
        .context("The file holds no presentation")?;
    let tree = parsed(&xml, main)?;
    let relations = package.relations(main)?;
    let root = tree.root_element();
    let side = |name: &str| {
        root.part("sldSz")
            .and_then(|n| n.value(name))
            .and_then(|v| v.parse::<f64>().ok())
    };
    let slides: Vec<String> = root
        .part("sldIdLst")
        .into_iter()
        .flat_map(|n| n.children())
        .filter_map(|n| {
            let id = n
                .attributes()
                .find(|a| a.name() == "id" && a.namespace().is_some())?
                .value();
            drawing::target(&relations, Some(id))
        })
        .collect();
    let mut reader = Reader {
        package,
        models: HashMap::new(),
        relations: Relations::new(),
        out: Builder::new(),
        source: 0,
        hidden: 0,
        size: (
            side("cx").unwrap_or(12_192_000.0),
            side("cy").unwrap_or(6_858_000.0),
        ),
    };
    for (at, part) in slides.iter().enumerate() {
        reader.out.page = at as u32 + 1;
        reader.slide(part, at == 0)?;
        reader.package.report(&mut reader.out);
    }
    if reader.hidden > 0 {
        reader.out.page = 1;
        reader.out.finding(format!(
            "{} characters in hidden shapes left out",
            reader.hidden
        ));
    }
    reader.out.page = slides.len().max(1) as u32;
    reader.out.source = Some(reader.source);
    Ok(reader.out.finish(format))
}

impl Reader {
    fn model(&mut self, part: &str) -> Result<Rc<Model>> {
        if let Some(known) = self.models.get(part) {
            return Ok(known.clone());
        }
        self.models.insert(part.to_owned(), Rc::default());
        let Some(xml) = self.package.found(part) else {
            return Ok(Rc::default());
        };
        let Some(tree) = self.package.tree(&xml, part) else {
            return Ok(Rc::default());
        };
        let root = tree.root_element();
        let relations = self.package.related(part);
        let above = relations
            .values()
            .find(|r| r.kind == "slideMaster" && !root.is("sldMaster"))
            .map(|r| r.target.clone());
        let master = match above {
            Some(part) => Some(self.model(&part)?),
            None => None,
        };
        let styles = root.part("txStyles");
        let style = |name: &str| levels(styles.and_then(|n| n.part(name)));
        let model = Rc::new(Model {
            kind: root.value("type").unwrap_or_default().to_owned(),
            places: root
                .descendants()
                .filter(|n| n.is("sp") || n.is("pic") || n.is("graphicFrame"))
                .filter_map(place)
                .collect(),
            title: style("titleStyle"),
            body: style("bodyStyle"),
            other: style("otherStyle"),
            master,
        });
        self.models.insert(part.to_owned(), model.clone());
        Ok(model)
    }

    fn slide(&mut self, part: &str, first: bool) -> Result<()> {
        let Some(xml) = self.package.found(part) else {
            return Ok(());
        };
        let Some(tree) = self.package.tree(&xml, part) else {
            return Ok(());
        };
        self.relations = self.package.related(part);
        let root = tree.root_element();
        if flag(root, "show") == Some(false) {
            self.out.finding("this slide is hidden in the presentation");
        }
        let target = |kind: &str, relations: &Relations| {
            relations
                .values()
                .find(|r| r.kind == kind)
                .map(|r| r.target.clone())
        };
        let notes = target("notesSlide", &self.relations);
        if target("comments", &self.relations).is_some() {
            self.out
                .finding("comments on this slide are not part of the text");
        }
        let model = match target("slideLayout", &self.relations) {
            Some(part) => self.model(&part)?,
            None => Rc::default(),
        };
        let shapes = root
            .part("cSld")
            .and_then(|n| n.part("spTree"))
            .with_context(|| format!("The slide {part} has no content"))?;
        self.source += visible(shapes);
        let mut items = Vec::new();
        let whole = Frame {
            scale: (1.0, 1.0),
            shift: (0.0, 0.0),
        };
        self.gather(shapes, whole, &model, &mut items);
        let (mut leading, rest): (Vec<Item<'_>>, Vec<Item<'_>>) =
            items.into_iter().partition(|item| {
                item.place
                    .as_ref()
                    .is_some_and(|place| matches!(place.kind.as_str(), "title" | "ctrTitle"))
            });
        let (width, height) = self.size;
        let (mut behind, mut front): (Vec<Item<'_>>, Vec<Item<'_>>) = rest
            .into_iter()
            .partition(|item| item.area.w * item.area.h > 0.8 * width * height);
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
            self.item(item, &model, first)?;
        }
        if let Some(part) = notes {
            self.notes(&part)?;
        }
        Ok(())
    }

    fn gather<'a>(&mut self, node: Xml<'a>, frame: Frame, model: &Model, out: &mut Vec<Item<'a>>) {
        for child in node.parts() {
            if child.is("AlternateContent") {
                if let Some(chosen) = drawing::chosen(child) {
                    self.gather(chosen, frame, model, out);
                }
                continue;
            }
            if !matches!(
                child.tag_name().name(),
                "sp" | "pic" | "graphicFrame" | "grpSp" | "cxnSp"
            ) {
                continue;
            }
            if named(child).and_then(|n| flag(n, "hidden")) == Some(true) {
                self.hidden += visible(child);
                self.source -= visible(child);
                continue;
            }
            let settle = |area: Area| Area {
                x: area.x * frame.scale.0 + frame.shift.0,
                y: area.y * frame.scale.1 + frame.shift.1,
                w: area.w * frame.scale.0,
                h: area.h * frame.scale.1,
            };
            if child.is("grpSp") {
                let within = inner(child).map_or(frame, |(outer, inner)| {
                    let outer = settle(outer);
                    let ratio = |a: f64, b: f64| if b > 0.0 { a / b } else { 1.0 };
                    let scale = (ratio(outer.w, inner.w), ratio(outer.h, inner.h));
                    Frame {
                        scale,
                        shift: (outer.x - inner.x * scale.0, outer.y - inner.y * scale.1),
                    }
                });
                self.gather(child, within, model, out);
                continue;
            }
            let own = place(child);
            let place = own.map(|own| model.inherited(own));
            let area = area(child)
                .map(settle)
                .or_else(|| place.as_ref()?.area)
                .unwrap_or_default();
            out.push(Item {
                node: child,
                area,
                place,
            });
        }
    }

    fn item(&mut self, item: Item<'_>, model: &Model, first: bool) -> Result<()> {
        let node = item.node;
        let kind = item.place.as_ref().map_or("", |place| place.kind.as_str());
        if node.is("graphicFrame") {
            return self.frame(node);
        }
        if node.is("pic") {
            let small = item.area.w < 200_000.0 && item.area.h < 200_000.0;
            let plain = node
                .descendants()
                .any(|n| n.is("decorative") && n.value("val") == Some("1"));
            if !plain {
                let described = named(node)
                    .and_then(|n| n.value("descr"))
                    .unwrap_or_default()
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ");
                if !small || !described.is_empty() {
                    let blip = node.descendants().find(|n| n.is("blip"));
                    let part =
                        drawing::target(&self.relations, blip.and_then(|n| n.value("embed")));
                    self.out.picture(&described, part);
                }
            }
        }
        let Some(body) = node.part("txBody") else {
            return Ok(());
        };
        let furniture = match kind {
            "dt" | "ftr" => Some(Role::Footer),
            "hdr" => Some(Role::Header),
            "sldNum" => Some(Role::PageNumber),
            _ => None,
        };
        if let Some(role) = furniture {
            for paragraph in body.parts().filter(|n| n.is("p")) {
                let rich = self.line(paragraph, &Level::default());
                self.out.add(role, rich);
            }
            return Ok(());
        }
        if matches!(kind, "title" | "ctrTitle") {
            let mut whole = Rich::default();
            for paragraph in body.parts().filter(|n| n.is("p")) {
                let line = self.line(paragraph, &Level::default());
                if !whole.is_blank() && !line.is_blank() {
                    whole.push(" ", &Style::default());
                }
                whole.append(&line);
            }
            if first && (kind == "ctrTitle" || model.kind == "title") {
                whole.text = whole.text.replace('\n', " ");
                self.out.add(Role::Title, whole);
            } else {
                let level = if model.kind == "secHead" { 1 } else { 2 };
                self.out.heading(level, whole);
            }
            return Ok(());
        }
        let own = levels(body.part("lstStyle"));
        let styles = model.styles(kind, item.place.is_some());
        let chain: Vec<&Levels> = std::iter::once(&own)
            .chain(item.place.as_ref().map(|place| &place.levels))
            .chain(styles)
            .collect();
        self.body(body, &chain);
        Ok(())
    }

    fn body(&mut self, body: Xml<'_>, chain: &[&Levels]) {
        let mut counters: [Option<(String, u32)>; DEPTH] = Default::default();
        for paragraph in body.parts().filter(|n| n.is("p")) {
            let properties = paragraph.part("pPr");
            let depth = properties
                .and_then(|n| n.value("lvl"))
                .and_then(|v| v.parse::<usize>().ok())
                .unwrap_or(0)
                .min(DEPTH - 1);
            let own = properties.map(level).unwrap_or_default();
            let look = Level {
                bullet: own
                    .bullet
                    .or_else(|| chain.iter().find_map(|l| l[depth].bullet.clone())),
                bold: own
                    .bold
                    .or_else(|| chain.iter().find_map(|l| l[depth].bold)),
                italic: own
                    .italic
                    .or_else(|| chain.iter().find_map(|l| l[depth].italic)),
            };
            let rich = self.line(paragraph, &look);
            if rich.is_blank() {
                continue;
            }
            for counter in counters.iter_mut().skip(depth + 1) {
                *counter = None;
            }
            match look.bullet {
                Some(Bullet::Sign) => {
                    counters[depth] = None;
                    self.out.item(depth as u8, "•", rich);
                }
                Some(Bullet::Count(kind, start)) => {
                    let number = match &counters[depth] {
                        Some((last, number)) if *last == kind => number + 1,
                        _ => start,
                    };
                    self.out.item(depth as u8, &counted(number, &kind), rich);
                    counters[depth] = Some((kind, number));
                }
                _ => {
                    counters[depth] = None;
                    self.out.add(Role::Paragraph, rich);
                }
            }
        }
    }

    fn line(&mut self, paragraph: Xml<'_>, look: &Level) -> Rich {
        let mut rich = Rich::default();
        self.runs(paragraph, look, &mut rich);
        rich
    }

    fn runs(&mut self, node: Xml<'_>, look: &Level, rich: &mut Rich) {
        for child in node.parts() {
            match child.tag_name().name() {
                "r" | "fld" => {
                    let properties = child.part("rPr");
                    let on = |name: &str| properties.and_then(|n| flag(n, name));
                    let raised = properties
                        .and_then(|n| n.value("baseline"))
                        .and_then(|v| v.trim_end_matches('%').parse::<f64>().ok())
                        .unwrap_or(0.0);
                    let link = properties
                        .and_then(|n| n.part("hlinkClick"))
                        .and_then(|n| drawing::link(&self.relations, n.value("id")));
                    let style = Style {
                        bold: on("b").or(look.bold).unwrap_or(false),
                        italic: on("i").or(look.italic).unwrap_or(false),
                        underline: link.is_none()
                            && properties
                                .and_then(|n| n.value("u"))
                                .is_some_and(|kind| kind != "none"),
                        strikeout: properties
                            .and_then(|n| n.value("strike"))
                            .is_some_and(|kind| kind != "noStrike"),
                        highlight: properties.is_some_and(|n| n.part("highlight").is_some()),
                        superscript: raised > 0.0,
                        subscript: raised < 0.0,
                        link,
                        ..Style::default()
                    };
                    let font = properties
                        .and_then(|n| n.part("sym").or_else(|| n.part("latin")))
                        .and_then(|n| n.value("typeface"))
                        .unwrap_or_default();
                    let text: String = child
                        .part("t")
                        .and_then(|n| n.text())
                        .unwrap_or_default()
                        .chars()
                        .map(|c| match c {
                            '\u{b}' => '\n',
                            c => symbols::decoded(font, c).unwrap_or(c),
                        })
                        .collect();
                    rich.push(&text, &style);
                }
                "br" => rich.push("\n", &Style::default()),
                "AlternateContent" => {
                    if let Some(chosen) = drawing::chosen(child) {
                        self.runs(chosen, look, rich);
                    }
                }
                "m" => self.runs(child, look, rich),
                "oMath" | "oMathPara" => {
                    let text = latex(child);
                    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
                    if !text.is_empty() {
                        let fence = if child.is("oMathPara") { "$$" } else { "$" };
                        rich.mark(&format!("{fence}{text}{fence}"), &Style::default());
                    }
                }
                _ => {}
            }
        }
    }

    fn frame(&mut self, node: Xml<'_>) -> Result<()> {
        let Some(data) = node.part("graphic").and_then(|n| n.part("graphicData")) else {
            return Ok(());
        };
        for part in data.descendants().filter(|n| n.is_element()) {
            match part.tag_name().name() {
                "tbl" => {
                    let grid = self.grid(part).compact();
                    self.out.table(grid);
                    return Ok(());
                }
                "chart" => {
                    if let Some(target) = drawing::target(&self.relations, part.value("id"))
                        && let Some(chart) = drawing::chart(&mut self.package, &target)
                    {
                        self.out.add(Role::Caption, Rich::made(chart.title));
                        if let Some(grid) = chart.grid {
                            self.out.table(grid);
                        }
                    }
                    return Ok(());
                }
                "relIds" => {
                    if let Some(target) = drawing::target(&self.relations, part.value("dm")) {
                        for (depth, content) in drawing::diagram(&mut self.package, &target) {
                            self.out.item(depth, "•", content);
                        }
                    }
                    return Ok(());
                }
                _ => {}
            }
        }
        let described = named(node)
            .and_then(|n| n.value("descr"))
            .unwrap_or_default();
        let blip = node.descendants().find(|n| n.is("blip"));
        let part = drawing::target(&self.relations, blip.and_then(|n| n.value("embed")));
        self.out.picture(described, part);
        Ok(())
    }

    fn grid(&mut self, table: Xml<'_>) -> Grid {
        let rows: Vec<Xml<'_>> = table.parts().filter(|n| n.is("tr")).collect();
        let titled = table
            .part("tblPr")
            .and_then(|n| flag(n, "firstRow"))
            .unwrap_or(false)
            && rows.len() > 1;
        let mut grid = Grid {
            rows: rows.len() as u32,
            ..Grid::default()
        };
        for (at, row) in rows.iter().enumerate() {
            let mut col = 0;
            for cell in row.parts().filter(|n| n.is("tc")) {
                let mut content = Rich::default();
                for paragraph in cell
                    .part("txBody")
                    .into_iter()
                    .flat_map(|n| n.children())
                    .filter(|n| n.is("p"))
                {
                    let line = self.line(paragraph, &Level::default()).trimmed();
                    if line.is_blank() {
                        continue;
                    }
                    if !content.is_blank() {
                        content.push("\n", &Style::default());
                    }
                    content.append(&line);
                }
                let merged =
                    flag(cell, "hMerge") == Some(true) || flag(cell, "vMerge") == Some(true);
                let span = |name: &str| {
                    cell.value(name)
                        .and_then(|v| v.parse::<u32>().ok())
                        .unwrap_or(1)
                        .max(1)
                };
                if !merged || !content.is_blank() {
                    grid.cells.push(GridCell {
                        row: at as u32,
                        col,
                        rowspan: span("rowSpan").min(rows.len() as u32 - at as u32),
                        colspan: if merged { 1 } else { span("gridSpan") },
                        header: titled && at == 0,
                        content,
                    });
                }
                col += 1;
            }
            grid.cols = grid.cols.max(col);
        }
        for cell in &mut grid.cells {
            cell.colspan = cell.colspan.min(grid.cols - cell.col);
        }
        grid
    }

    fn notes(&mut self, part: &str) -> Result<()> {
        let Some(xml) = self.package.found(part) else {
            return Ok(());
        };
        let Some(tree) = self.package.tree(&xml, part) else {
            return Ok(());
        };
        let relations = self.package.related(part);
        let outer = std::mem::replace(&mut self.relations, relations);
        let bodies: Vec<Xml<'_>> = tree
            .root_element()
            .descendants()
            .filter(|n| n.is("sp"))
            .filter(|n| place(*n).is_none_or(|place| place.kind == "body"))
            .filter_map(|n| n.part("txBody"))
            .filter(|n| visible(*n) > 0)
            .collect();
        if !bodies.is_empty() {
            self.out.heading(3, Rich::made("Notes"));
        }
        for body in bodies {
            self.source += visible(body);
            let own = levels(body.part("lstStyle"));
            self.body(body, &[&own]);
        }
        self.relations = outer;
        Ok(())
    }
}

impl Model {
    fn find(&self, wanted: &Place) -> Option<&Place> {
        let alike = |a: &str, b: &str| {
            let plain = |kind: &str| match kind {
                "ctrTitle" => "title".to_owned(),
                "obj" | "subTitle" | "tbl" | "chart" | "dgm" | "media" | "pic" | "clipArt" => {
                    "body".to_owned()
                }
                other => other.to_owned(),
            };
            plain(a) == plain(b)
        };
        self.places
            .iter()
            .find(|place| wanted.index.is_some() && place.index == wanted.index)
            .or_else(|| {
                self.places
                    .iter()
                    .find(|place| alike(&place.kind, &wanted.kind))
            })
    }

    fn inherited(&self, own: Place) -> Place {
        let near = self.find(&own);
        let mut place = own.clone();
        if let Some(near) = near {
            if place.kind == "obj" {
                place.kind.clone_from(&near.kind);
            }
            place.area = place.area.or(near.area);
        }
        let far = self
            .master
            .as_ref()
            .and_then(|master| master.find(near.unwrap_or(&own)));
        if let Some(far) = far {
            place.area = place.area.or(far.area);
        }
        for depth in 0..DEPTH {
            let level = &mut place.levels[depth];
            for above in [near, far].into_iter().flatten() {
                let above = &above.levels[depth];
                level.bullet = level.bullet.take().or_else(|| above.bullet.clone());
                level.bold = level.bold.or(above.bold);
                level.italic = level.italic.or(above.italic);
            }
        }
        place
    }

    fn styles(&self, kind: &str, placed: bool) -> Option<&Levels> {
        let master = self.master.as_deref().unwrap_or(self);
        match kind {
            "title" | "ctrTitle" => Some(&master.title),
            _ if placed => Some(&master.body),
            _ => Some(&master.other),
        }
    }
}
