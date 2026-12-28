use super::{
    build::{Builder, Grid, GridCell, Rich, Style, letters},
    drawing,
    icon_conflicts::{self, ImageFingerprint, TableIconEntry},
};
use ego_tree::NodeRef;
use librarian_core::layout::Role;
use scraper::{Html, Node, node::Element};
use std::{
    collections::{BTreeMap, HashMap},
    path::Path,
};

const NESTING: u32 = 200;
const DEEPEST: usize = 4000;

type Knot<'a> = NodeRef<'a, Node>;

#[derive(Clone, Default)]
struct Setting {
    style: Style,
    pre: bool,
    furniture: Option<Role>,
    caption: bool,
}

struct List {
    ordered: bool,
    number: i64,
    kind: String,
}

struct Walk<'o> {
    out: &'o mut Builder,
    line: Rich,
    lists: Vec<List>,
    label: Option<String>,
    source: u64,
    hidden: u64,
    depth: u32,
    pages: bool,
    pending_pictures: usize,
    base_dir: Option<&'o Path>,
    icon_cache: HashMap<String, Option<ImageFingerprint>>,
}

fn element<'a>(node: Knot<'a>) -> Option<&'a Element> {
    node.value().as_element()
}

fn named(node: Knot<'_>, name: &str) -> bool {
    element(node).is_some_and(|e| e.name() == name)
}

fn skipped(name: &str) -> bool {
    matches!(
        name,
        "script"
            | "style"
            | "template"
            | "noscript"
            | "head"
            | "title"
            | "svg"
            | "math"
            | "object"
            | "iframe"
            | "canvas"
            | "datalist"
            | "audio"
            | "video"
    )
}

fn block(name: &str) -> bool {
    matches!(
        name,
        "address"
            | "article"
            | "aside"
            | "blockquote"
            | "body"
            | "caption"
            | "center"
            | "dd"
            | "details"
            | "dialog"
            | "dir"
            | "div"
            | "dl"
            | "dt"
            | "fieldset"
            | "figcaption"
            | "figure"
            | "footer"
            | "form"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "header"
            | "hgroup"
            | "hr"
            | "html"
            | "legend"
            | "li"
            | "main"
            | "menu"
            | "nav"
            | "ol"
            | "option"
            | "p"
            | "pre"
            | "section"
            | "summary"
            | "table"
            | "tbody"
            | "td"
            | "tfoot"
            | "th"
            | "thead"
            | "tr"
            | "ul"
    )
}

fn unseen(e: &Element) -> bool {
    e.attr("hidden").is_some()
        || e.attr("style").is_some_and(|style| {
            let style: String = style.to_lowercase().split_whitespace().collect();
            style.contains("display:none")
                || style.contains("visibility:hidden")
                || style.contains("mso-hide:all")
        })
}

fn declared(e: &Element, mut style: Style) -> Style {
    match e.name() {
        "b" | "strong" => style.bold = true,
        "i" | "em" | "cite" | "var" | "dfn" => style.italic = true,
        "u" | "ins" => style.underline = true,
        "s" | "strike" | "del" => style.strikeout = true,
        "mark" => style.highlight = true,
        "sup" => style.superscript = true,
        "sub" => style.subscript = true,
        "code" | "kbd" | "samp" | "tt" => style.code = true,
        _ => {}
    }
    for rule in e.attr("style").unwrap_or_default().split(';') {
        let Some((name, value)) = rule.split_once(':') else {
            continue;
        };
        let value = value.trim().to_lowercase();
        match name.trim().to_lowercase().as_str() {
            "font-weight" => {
                let heavy = value.parse::<f32>().map(|weight| weight >= 600.0);
                style.bold = heavy.unwrap_or(value.starts_with("bold"));
            }
            "font-style" => style.italic = value.starts_with("italic") || value == "oblique",
            "text-decoration" | "text-decoration-line" => {
                style.underline |= value.contains("underline");
                style.strikeout |= value.contains("line-through");
            }
            "vertical-align" => {
                style.superscript |= value == "super";
                style.subscript |= value == "sub";
            }
            _ => {}
        }
    }
    style
}

fn visible(node: Knot<'_>) -> u64 {
    let mut count = 0;
    let mut waiting = vec![node];
    while let Some(node) = waiting.pop() {
        match node.value() {
            Node::Text(text) => count += letters(text),
            Node::Element(e) if skipped(e.name()) => {}
            _ => waiting.extend(node.children()),
        }
    }
    count
}

fn holds(node: Knot<'_>, test: impl Fn(&Element) -> bool) -> bool {
    node.descendants()
        .skip(1)
        .any(|n| element(n).is_some_and(&test))
}

fn spanned(e: &Element, name: &str) -> u32 {
    e.attr(name)
        .and_then(|v| v.trim().parse::<u32>().ok())
        .unwrap_or(1)
        .clamp(1, 1000)
}

pub fn is(head: &[u8]) -> bool {
    let head = String::from_utf8_lossy(head).to_lowercase();
    head.contains("<html") || head.contains("<!doctype html") || head.contains("<table")
}

fn deep(text: &str) -> bool {
    let (mut depth, mut most) = (0usize, 0);
    let mut rest = text;
    while let Some(at) = rest.find('<') {
        rest = &rest[at + 1..];
        if rest.starts_with('/') {
            depth = depth.saturating_sub(1);
        } else if rest.starts_with(|c: char| c.is_ascii_alphabetic()) {
            let end = rest
                .find(|c: char| !c.is_ascii_alphanumeric())
                .unwrap_or(rest.len());
            let name = rest[..end].to_ascii_lowercase();
            let lone = matches!(
                name.as_str(),
                "area"
                    | "base"
                    | "br"
                    | "col"
                    | "embed"
                    | "hr"
                    | "img"
                    | "input"
                    | "link"
                    | "meta"
                    | "p"
                    | "li"
                    | "td"
                    | "tr"
                    | "th"
                    | "dt"
                    | "dd"
                    | "option"
                    | "source"
                    | "wbr"
            );
            if !lone {
                depth += 1;
                most = most.max(depth);
            }
        }
    }
    most > DEEPEST
}

fn stripped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('<') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let tag = rest[1..]
            .starts_with(|c: char| c.is_ascii_alphabetic() || matches!(c, '/' | '!' | '?'));
        let Some(end) = rest.find('>').filter(|_| tag) else {
            out.push('<');
            rest = &rest[1..];
            continue;
        };
        let name: String = rest[1..end]
            .trim_start_matches('/')
            .chars()
            .take_while(char::is_ascii_alphanumeric)
            .collect::<String>()
            .to_ascii_lowercase();
        let opened = !rest[1..].starts_with('/');
        rest = &rest[end + 1..];
        if opened && matches!(name.as_str(), "script" | "style" | "head") {
            let close = format!("</{name}");
            rest = rest.find(&close).map_or("", |at| &rest[at..]);
        } else if block(&name) || name == "br" {
            out.push_str("<br>");
        }
    }
    out.push_str(rest);
    out
}

pub fn write(text: &str, out: &mut Builder) -> u64 {
    write_with_base(text, None, out)
}

pub fn write_with_base(text: &str, base_dir: Option<&Path>, out: &mut Builder) -> u64 {
    if deep(text) {
        out.finding("the elements are nested too deeply; the text is read without its structure");
        return write_with_base(&stripped(text), base_dir, out);
    }
    let tree = Html::parse_document(text);
    let mut walk = Walk {
        out,
        line: Rich::default(),
        lists: Vec::new(),
        label: None,
        source: 0,
        hidden: 0,
        depth: 0,
        pages: false,
        pending_pictures: 0,
        base_dir,
        icon_cache: HashMap::new(),
    };
    walk.source = visible(tree.tree.root());
    walk.children(tree.tree.root(), &Setting::default());
    walk.close(&Setting::default());
    walk.flush_pictures();
    let (source, hidden) = (walk.source, walk.hidden);
    if hidden > 0 {
        out.finding(format!("{hidden} characters of hidden text left out"));
    }
    source - hidden
}

impl Walk<'_> {
    fn children(&mut self, node: Knot<'_>, setting: &Setting) {
        for child in node.children() {
            self.node(child, setting);
        }
    }

    fn text(&mut self, text: &str, setting: &Setting) {
        if setting.pre {
            self.line.push(text, &setting.style);
            return;
        }
        let mut plain = String::with_capacity(text.len());
        for c in text.chars() {
            if c.is_ascii_whitespace() {
                if !plain.ends_with(' ') {
                    plain.push(' ');
                }
            } else {
                plain.push(c);
            }
        }
        self.line.push(&plain, &setting.style);
    }

    fn flat(&mut self, node: Knot<'_>, setting: &Setting) {
        let mut waiting = vec![node];
        while let Some(node) = waiting.pop() {
            match node.value() {
                Node::Text(text) => self.text(text, setting),
                Node::Element(e) if skipped(e.name()) => {}
                Node::Element(e) if unseen(e) => self.hidden += visible(node),
                value => {
                    let parted = value
                        .as_element()
                        .is_some_and(|e| block(e.name()) || e.name() == "br");
                    if parted {
                        self.line.push("\n", &Style::default());
                    }
                    waiting.extend(node.children().rev());
                }
            }
        }
    }

    fn flush_pictures(&mut self) {
        let count = std::mem::take(&mut self.pending_pictures);
        for _ in 0..count {
            self.out.picture("");
        }
    }

    fn close(&mut self, setting: &Setting) {
        let line = std::mem::take(&mut self.line);
        if line.is_blank() {
            if setting.furniture.is_none() {
                self.flush_pictures();
            }
            return;
        }
        if let Some(role) = setting.furniture {
            self.label = None;
            self.pending_pictures = 0;
            self.out.add(role, line);
            return;
        }
        if let Some(label) = self.label.take() {
            let depth = self.lists.len().saturating_sub(1).min(20) as u8;
            self.out.item(depth, &label, line);
        } else if setting.caption {
            self.out.add(Role::Caption, line);
        } else {
            self.out.add(Role::Paragraph, line);
        }
        self.flush_pictures();
    }

    fn node(&mut self, node: Knot<'_>, setting: &Setting) {
        match node.value() {
            Node::Text(text) => self.text(text, setting),
            Node::Element(e) if skipped(e.name()) => {}
            Node::Element(e) => {
                if unseen(e) {
                    self.hidden += visible(node);
                    return;
                }
                if self.depth > NESTING {
                    self.flat(node, setting);
                    return;
                }
                self.depth += 1;
                self.element(node, e, setting);
                self.depth -= 1;
            }
            _ => self.children(node, setting),
        }
    }

    fn element(&mut self, node: Knot<'_>, e: &Element, setting: &Setting) {
        let name = e.name();
        let mut inner = Setting {
            style: declared(e, setting.style.clone()),
            ..setting.clone()
        };
        if !block(name) {
            match name {
                "br" => self.line.push("\n", &Style::default()),
                "img" => self.image(e, setting),
                "input" => self.input(e, &inner.style),
                "a" => {
                    inner.style.link = e
                        .attr("href")
                        .filter(|target| drawing::address(target))
                        .map(drawing::cleaned)
                        .or(inner.style.link);
                    self.children(node, &inner);
                }
                "q" => {
                    self.line.mark("“", &inner.style);
                    self.children(node, &inner);
                    self.line.mark("”", &inner.style);
                }
                _ => self.children(node, &inner),
            }
            return;
        }
        self.close(setting);
        if self.pages {
            self.out.page += 1;
            self.pages = false;
        }
        match name {
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" if setting.furniture.is_none() => {
                self.children(node, &inner);
                if self.label.is_some() {
                    self.close(&inner);
                } else {
                    let line = std::mem::take(&mut self.line);
                    self.out.heading(name.as_bytes()[1] - b'0', line);
                }
            }
            "nav" => {
                inner.furniture = Some(Role::Header);
                self.children(node, &inner);
            }
            "header" | "footer" if !within(node, &["article", "main", "section"]) => {
                let titled = holds(node, |e| e.name() == "h1");
                if !titled {
                    inner.furniture = Some(if name == "header" {
                        Role::Header
                    } else {
                        Role::Footer
                    });
                }
                self.children(node, &inner);
            }
            "pre" => {
                inner.pre = true;
                self.children(node, &inner);
                let line = std::mem::take(&mut self.line);
                let text = line.text.trim_matches('\n').to_owned();
                if setting.furniture.is_none() && self.label.is_none() {
                    self.out.add(Role::Code, Rich::plain(text));
                } else {
                    self.line = line;
                    self.close(setting);
                }
                return;
            }
            "ul" | "ol" | "menu" | "dir" => {
                self.lists.push(List {
                    ordered: name == "ol",
                    number: e
                        .attr("start")
                        .and_then(|v| v.trim().parse().ok())
                        .unwrap_or(1),
                    kind: e.attr("type").unwrap_or_default().to_owned(),
                });
                self.children(node, &inner);
                self.close(&inner);
                self.lists.pop();
                self.label = None;
                return;
            }
            "li" => {
                self.label = Some(self.next(e));
                self.children(node, &inner);
            }
            "dt" => {
                inner.style.bold = true;
                self.children(node, &inner);
            }
            "figcaption" | "caption" => {
                inner.caption = true;
                self.children(node, &inner);
                self.close(&inner);
                return;
            }
            "table" => {
                self.table(node, &inner);
                return;
            }
            "option" => {
                if e.attr("selected").is_some() {
                    self.children(node, &inner);
                } else {
                    self.hidden += visible(node);
                }
            }
            _ => self.children(node, &inner),
        }
        self.close(&inner);
    }

    fn next(&mut self, e: &Element) -> String {
        let Some(list) = self.lists.last_mut().filter(|list| list.ordered) else {
            return "•".to_owned();
        };
        if let Some(value) = e.attr("value").and_then(|v| v.trim().parse().ok()) {
            list.number = value;
        }
        let number = list.number;
        list.number += 1;
        let count = u32::try_from(number).unwrap_or(0);
        let sign = match list.kind.as_str() {
            "a" => super::numbering::alphabetic(count),
            "A" => super::numbering::alphabetic(count).to_uppercase(),
            "i" => super::numbering::roman(count),
            "I" => super::numbering::roman(count).to_uppercase(),
            _ => number.to_string(),
        };
        format!("{sign}.")
    }

    fn image(&mut self, e: &Element, setting: &Setting) {
        if setting.furniture.is_some() {
            return;
        }
        let decorative = e.attr("alt") == Some("")
            || matches!(e.attr("role"), Some("presentation" | "none"))
            || e.attr("aria-hidden") == Some("true");
        if decorative {
            return;
        }
        let side = |name: &str| {
            e.attr(name)
                .and_then(|v| v.trim().trim_end_matches("px").parse::<f32>().ok())
        };
        let small =
            side("width").is_some_and(|w| w <= 24.0) || side("height").is_some_and(|h| h <= 24.0);
        let described = e
            .attr("alt")
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .or_else(|| {
                e.attr("aria-label")
                    .map(str::trim)
                    .filter(|v| !v.is_empty())
            })
            .or_else(|| {
                if e.attr("alt").is_none() {
                    e.attr("title").map(str::trim).filter(|v| !v.is_empty())
                } else {
                    None
                }
            })
            .unwrap_or_default();
        // Keep explicit descriptions even on small icons (such as status lamps
        // beside table records), while still suppressing undescribed <=24px UI chrome.
        if small && described.is_empty() {
            return;
        }
        if self.line.is_blank() && self.label.is_none() {
            self.out.picture(described);
        } else if !described.is_empty() {
            self.line.mark(described, &setting.style);
        } else {
            self.pending_pictures += 1;
        }
    }

    fn input(&mut self, e: &Element, style: &Style) {
        match e.attr("type").unwrap_or("text") {
            "checkbox" => {
                let sign = if e.attr("checked").is_some() {
                    "☒"
                } else {
                    "☐"
                };
                self.line.mark(sign, style);
            }
            "text" | "number" | "date" | "email" | "tel" => {
                self.line.mark(e.attr("value").unwrap_or_default(), style);
            }
            _ => {}
        }
    }

    fn rows<'a>(&self, node: Knot<'a>) -> Vec<(Knot<'a>, bool)> {
        let mut rows = Vec::new();
        for child in node.children() {
            match element(child).map(Element::name) {
                Some("tr") => rows.push((child, false)),
                Some(part @ ("thead" | "tbody" | "tfoot")) => rows.extend(
                    child
                        .children()
                        .filter(|n| named(*n, "tr"))
                        .map(|row| (row, part == "thead")),
                ),
                _ => {}
            }
        }
        rows
    }

    fn table(&mut self, node: Knot<'_>, setting: &Setting) {
        let rows = self.rows(node);
        let cells = |row: &Knot<'_>| {
            row.children()
                .filter(|n| named(*n, "td") || named(*n, "th"))
                .filter(|cell| {
                    cell.descendants()
                        .filter_map(|n| n.value().as_text())
                        .any(|text| !text.trim().is_empty())
                        || cell.descendants().filter_map(element).any(|e| {
                            e.name() == "img"
                                && e.attr("alt") != Some("")
                                && !matches!(e.attr("role"), Some("presentation" | "none"))
                                && e.attr("aria-hidden") != Some("true")
                                && e.attr("alt")
                                    .or_else(|| e.attr("aria-label"))
                                    .is_some_and(|v| !v.trim().is_empty())
                        })
                })
                .count()
        };
        let widest = rows.iter().map(|(row, _)| cells(row)).max().unwrap_or(0);
        let arranged =
            element(node).is_some_and(|e| matches!(e.attr("role"), Some("presentation" | "none")));
        let nested = holds(node, |e| e.name() == "table");
        let titled = holds(node, |e| {
            matches!(e.name(), "h1" | "h2" | "h3" | "h4" | "h5" | "h6")
        });
        if widest < 2
            || nested
            || titled
            || setting.furniture.is_some()
            || arranged && !holds(node, |e| e.name() == "th")
        {
            for child in node.children() {
                self.node(child, setting);
            }
            self.close(setting);
            return;
        }
        let label = self.label.take();
        let mut grid = Grid {
            rows: rows.len() as u32,
            ..Grid::default()
        };
        let mut taken: Vec<u32> = Vec::new();
        let mut head = true;
        let mut col_headers: BTreeMap<u32, String> = BTreeMap::new();
        let mut icon_entries: Vec<TableIconEntry> = Vec::new();
        for (at, (row, heading)) in rows.iter().enumerate() {
            let at = at as u32;
            let own: Vec<(Knot<'_>, &Element)> = row
                .children()
                .filter_map(|n| Some((n, element(n)?)))
                .filter(|(_, e)| matches!(e.name(), "td" | "th"))
                .collect();
            head &= *heading || own.iter().all(|(_, e)| e.name() == "th");
            let mut col = 0usize;
            for (cell, e) in own {
                while taken.get(col).is_some_and(|until| *until > at) {
                    col += 1;
                }
                let across = spanned(e, "colspan");
                let down = match e.attr("rowspan").map(str::trim) {
                    Some("0") => grid.rows - at,
                    _ => spanned(e, "rowspan").min(grid.rows - at),
                };
                taken.resize(taken.len().max(col + across as usize), 0);
                for slot in &mut taken[col..col + across as usize] {
                    *slot = at + down;
                }
                let content = self.cell(cell, setting);
                if (head || e.name() == "th") && across == 1 {
                    col_headers
                        .entry(col as u32)
                        .or_insert_with(|| content.text.trim().to_owned());
                } else if !head && across == 1 {
                    let described_imgs: Vec<(&str, &str)> = cell
                        .descendants()
                        .filter_map(element)
                        .filter(|el| el.name() == "img")
                        .filter(|el| {
                            el.attr("alt") != Some("")
                                && !matches!(el.attr("role"), Some("presentation" | "none"))
                                && el.attr("aria-hidden") != Some("true")
                        })
                        .filter_map(|el| {
                            let label = el
                                .attr("alt")
                                .map(str::trim)
                                .filter(|v| !v.is_empty())
                                .or_else(|| {
                                    el.attr("aria-label")
                                        .map(str::trim)
                                        .filter(|v| !v.is_empty())
                                })
                                .or_else(|| {
                                    if el.attr("alt").is_none() {
                                        el.attr("title").map(str::trim).filter(|v| !v.is_empty())
                                    } else {
                                        None
                                    }
                                })?;
                            let src = el.attr("src").or_else(|| el.attr("data-src"))?;
                            Some((src, label))
                        })
                        .collect();
                    if described_imgs.len() == 1
                        && let Some(fp) = icon_conflicts::fingerprint_html_src(
                            self.base_dir,
                            described_imgs[0].0,
                            &mut self.icon_cache,
                        )
                    {
                        icon_entries.push(TableIconEntry {
                            row: at,
                            col: col as u32,
                            label: described_imgs[0].1.to_owned(),
                            fingerprint: fp,
                        });
                    }
                }
                grid.cells.push(GridCell {
                    row: at,
                    col: col as u32,
                    rowspan: down,
                    colspan: across,
                    header: head,
                    content,
                });
                col += across as usize;
                grid.cols = grid.cols.max(col as u32);
            }
        }
        if head {
            for cell in &mut grid.cells {
                cell.header = cell.row == 0;
            }
        }
        for finding in icon_conflicts::detect_table_conflicts(&icon_entries, &col_headers) {
            self.out.finding(finding);
        }
        for child in node.children() {
            if !matches!(
                element(child).map(Element::name),
                Some("tr" | "thead" | "tbody" | "tfoot")
            ) {
                self.node(child, setting);
            }
        }
        self.close(setting);
        self.out.table(grid.compact());
        self.flush_pictures();
        self.label = label;
    }

    fn cell(&mut self, node: Knot<'_>, setting: &Setting) -> Rich {
        let mut held = Builder::new();
        let mut walk = Walk {
            out: &mut held,
            line: Rich::default(),
            lists: Vec::new(),
            label: None,
            source: 0,
            hidden: 0,
            depth: self.depth + 1,
            pages: false,
            pending_pictures: 0,
            base_dir: self.base_dir,
            icon_cache: HashMap::new(),
        };
        let inner = Setting {
            style: element(node)
                .map_or_else(Style::default, |e| declared(e, setting.style.clone())),
            ..setting.clone()
        };
        if element(node).is_some_and(unseen) {
            self.hidden += visible(node);
            return Rich::default();
        }
        if self.depth > NESTING {
            walk.flat(node, &inner);
        } else {
            walk.children(node, &inner);
        }
        walk.close(&inner);
        self.hidden += walk.hidden;
        let pending = walk.pending_pictures;
        let undescribed = held.elements_undescribed_pictures();
        self.pending_pictures += pending + undescribed;
        held.joined()
    }
}

fn within(node: Knot<'_>, names: &[&str]) -> bool {
    node.ancestors()
        .any(|n| element(n).is_some_and(|e| names.contains(&e.name())))
}

#[cfg(test)]
mod tests {
    use super::*;
    use librarian_core::layout::Tier;

    #[test]
    fn preserves_small_status_alt_suppresses_ornaments_and_flags_inline_unlabelled() {
        let html = r#"<!doctype html><html><body>
            <p><img src="o.png" width="16" height="16" alt="">Intro.</p>
            <p><img src="o.png" width="16" height="16" role="presentation" alt="Skip">Next.</p>
            <table>
              <tr><th>Pump</th><th>Status</th></tr>
              <tr><td>A</td><td><img src="r.png" width="16" height="16" alt="Failed"></td></tr>
              <tr><td>B</td><td><img src="g.png" width="16" height="16" alt="Operational"></td></tr>
            </table>
            <p>Inline diagram: <img src="chart.png" width="400" height="240"></p>
        </body></html>"#;
        let mut builder = Builder::new();
        let source = write(html, &mut builder);
        builder.source = Some(source);
        let doc = builder.finish("html");
        assert_eq!(doc.pages[0].tier, Tier::Vision);
        let table = doc
            .elements
            .iter()
            .find(|e| e.role == Role::Table)
            .expect("table");
        let cell_texts: Vec<&str> = table.cells.iter().map(|c| c.text.as_str()).collect();
        assert!(cell_texts.contains(&"Failed"), "cells: {cell_texts:?}");
        assert!(cell_texts.contains(&"Operational"), "cells: {cell_texts:?}");
        assert!(
            doc.elements.iter().all(|e| !e.text.contains("Skip")),
            "role=presentation icon must be omitted"
        );
        let undescribed = doc
            .elements
            .iter()
            .filter(|e| e.role == Role::Picture && e.text.is_empty())
            .count();
        assert_eq!(undescribed, 1, "inline unlabelled diagram must be emitted");
    }
}
