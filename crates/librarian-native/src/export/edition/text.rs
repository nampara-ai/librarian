use ego_tree::NodeRef;
use pulldown_cmark::{Parser, html};
use scraper::{ElementRef, Html, Node};
use std::collections::{HashMap, HashSet};

mod math;
mod table;

/// Use the same document tree for Markdown and embedded HTML. This keeps
/// headers, captions, alternate descriptions and note targets together.
pub(super) fn listenable(markdown: &str) -> String {
    let mut html = String::new();
    html::push_html(
        &mut html,
        Parser::new_ext(markdown, librarian_core::markdown_options()),
    );
    let document = Html::parse_fragment(&html);
    let root = document.root_element();
    let mut reader = Reader::default();
    for e in root.descendants().filter_map(ElementRef::wrap) {
        if let Some(id) = e.value().id()
            && (class(e, "footnote-definition") || e.attr("role") == Some("doc-endnote"))
            && reader.notes.insert(id, e).is_some()
        {
            reader.conflicts.insert(id);
        }
        if e.value().name() == "a"
            && let Some(id) = e.attr("href").and_then(|s| s.strip_prefix('#'))
        {
            *reader.referenced.entry(id).or_default() += 1;
        }
    }
    reader.notes.retain(|id, _| !reader.conflicts.contains(id));
    let mut text = String::new();
    reader.node(*root, &mut text, 0);
    text.truncate(text.trim_end().len());
    text.push('\n');
    text
}

#[derive(Default)]
struct Reader<'a> {
    notes: HashMap<&'a str, ElementRef<'a>>,
    referenced: HashMap<&'a str, usize>,
    conflicts: HashSet<&'a str>,
    read: HashSet<&'a str>,
}

fn class(e: ElementRef<'_>, name: &str) -> bool {
    e.value().classes().any(|c| c == name)
}

impl<'a> Reader<'a> {
    fn children(&mut self, e: ElementRef<'a>, out: &mut String, depth: usize) {
        for child in e.children() {
            self.node(child, out, depth + 1);
        }
    }

    fn node(&mut self, node: NodeRef<'a, Node>, out: &mut String, depth: usize) {
        if let Some(t) = node.value().as_text() {
            words(out, t);
            return;
        }
        let Some(e) = ElementRef::wrap(node) else {
            return;
        };
        let name = e.value().name();
        if matches!(name, "script" | "style" | "template" | "noscript")
            || class(e, "footnote-definition-label")
            || e.attr("role") == Some("doc-backlink")
        {
            return;
        }
        if e.value()
            .id()
            .is_some_and(|id| self.notes.contains_key(id) && self.referenced.contains_key(id))
        {
            return;
        }
        // Keep pathological nesting or chains of mutually-referencing notes
        // from consuming the call stack. The source text is still included.
        if depth >= 128 {
            for text in e.text() {
                words(out, text);
            }
            return;
        }
        if let Some(id) = e.value().id()
            && self.conflicts.contains(id)
            && (class(e, "footnote-definition") || e.attr("role") == Some("doc-endnote"))
        {
            newline(out, 2);
            words(out, &format!("Note with duplicate label {id}. "));
        }
        if name == "a"
            && let Some(id) = e.attr("href").and_then(|s| s.strip_prefix('#'))
            && let Some(&note) = self.notes.get(id)
        {
            let numbered = e
                .parent()
                .and_then(ElementRef::wrap)
                .is_some_and(|p| class(p, "footnote-reference"));
            if !numbered {
                self.children(e, out, depth);
            }
            let repeated = numbered && self.referenced.get(id).copied().unwrap_or_default() > 1;
            let label = if repeated {
                format!("Note {}", e.text().collect::<String>())
            } else {
                "Note".into()
            };
            if self.read.insert(id) {
                let mut content = String::new();
                self.children(note, &mut content, depth);
                let content = content.split_whitespace().collect::<Vec<_>>().join(" ");
                words(out, &format!(" ({label}. {content})"));
            } else if repeated {
                words(out, &format!(" ({label}.)"));
            }
            return;
        }
        if name == "math"
            || class(e, "math-inline")
            || class(e, "math-display")
            || e.attr("role") == Some("math")
        {
            let description = e
                .attr("alttext")
                .or_else(|| e.attr("aria-label"))
                .filter(|t| !t.trim().is_empty());
            if let Some(description) = description {
                words(out, description);
            } else {
                let annotation = e.descendants().filter_map(ElementRef::wrap).find(|n| {
                    n.value().name() == "annotation"
                        && n.attr("encoding") == Some("application/x-tex")
                });
                let source = annotation.unwrap_or(e);
                if name == "math"
                    && annotation.is_none()
                    && e.children().any(|n| n.value().is_element())
                {
                    // MathML's structure can determine the meaning even when
                    // its concatenated text is identical, e.g. x² versus x2.
                    out.push_str(&format!("Formula in MathML, {}", e.html()));
                } else {
                    out.push_str(&math::speak(&source.text().collect::<String>()));
                }
            }
            return;
        }
        match name {
            "table" => self.table(e, out, depth),
            "pre" => {
                newline(out, 2);
                out.push_str(&e.text().collect::<String>());
                newline(out, 2);
            }
            "code" => out.push_str(&e.text().collect::<String>()),
            "img" => words(out, e.attr("alt").or_else(|| e.attr("title")).unwrap_or("")),
            "br" => newline(out, 1),
            "hr" => newline(out, 2),
            "input" if e.attr("type") == Some("checkbox") => {
                out.push_str(if e.attr("checked").is_some() {
                    "Checked. "
                } else {
                    "Unchecked. "
                })
            }
            "ol" | "ul" => {
                let mut number = e
                    .attr("start")
                    .and_then(|s| s.parse::<i64>().ok())
                    .unwrap_or(1);
                for li in e.child_elements().filter(|li| li.value().name() == "li") {
                    newline(out, 1);
                    if name == "ol" {
                        number = li
                            .attr("value")
                            .and_then(|s| s.parse().ok())
                            .unwrap_or(number);
                        out.push_str(&format!("{number}. "));
                        number = number.saturating_add(1);
                    }
                    self.children(li, out, depth + 1);
                }
                newline(out, 2);
            }
            "p" | "div" | "section" | "blockquote" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6"
            | "figcaption" => {
                newline(out, 2);
                self.children(e, out, depth);
                newline(out, 2);
            }
            _ => self.children(e, out, depth),
        }
    }

    fn table(&mut self, table: ElementRef<'a>, out: &mut String, depth: usize) {
        newline(out, 2);
        if let Some(caption) = table
            .child_elements()
            .find(|e| e.value().name() == "caption")
        {
            self.children(caption, out, depth);
            newline(out, 2);
        }
        let notes = table::PrintedNotes::following(table);
        let mut headers = Vec::new();
        // Columns occupied by a cell carried from an earlier row.
        let mut carried: Vec<(std::ops::Range<usize>, usize)> = Vec::new();
        let mut had_values = false;
        for (index, row) in table
            .descendants()
            .filter_map(ElementRef::wrap)
            .filter(|r| {
                r.value().name() == "tr"
                    && r.ancestors()
                        .filter_map(ElementRef::wrap)
                        .find(|e| e.value().name() == "table")
                        == Some(table)
            })
            .enumerate()
        {
            let cells: Vec<_> = row
                .child_elements()
                .filter(|c| matches!(c.value().name(), "td" | "th"))
                .collect();
            if cells.is_empty() {
                continue;
            }
            let heading = row
                .parent()
                .and_then(ElementRef::wrap)
                .is_some_and(|p| p.value().name() == "thead")
                || cells
                    .iter()
                    .all(|c| c.value().name() == "th" && c.attr("scope") != Some("row"));
            carried.retain(|(_, until)| *until > index);
            let mut col = 0usize;
            for cell in cells {
                while let Some((range, _)) = carried.iter().find(|(range, _)| range.contains(&col))
                {
                    col = range.end;
                }
                let span = |key| {
                    cell.attr(key)
                        .and_then(|s| s.parse::<usize>().ok())
                        .unwrap_or(1)
                        .clamp(1, 65534)
                };
                let end = col.saturating_add(span("colspan"));
                let range = col..end;
                let until = index.saturating_add(span("rowspan"));
                if until > index + 1 {
                    carried.push((range.clone(), until));
                }
                let read_before = self.read.len();
                let mut value = String::new();
                self.children(cell, &mut value, depth + 1);
                if heading && self.read.len() != read_before {
                    // Read the note at this header, then reuse only its label
                    // for the values that follow in the same column.
                    out.push_str(value.trim());
                    newline(out, 2);
                    value.clear();
                    self.children(cell, &mut value, depth + 1);
                }
                let value = value.split_whitespace().collect::<Vec<_>>().join(" ");
                if heading {
                    if !value.is_empty() {
                        let header = table::Header::new(range, cell, &value, &notes);
                        if let Some(marker) = &header.marker {
                            out.push_str(&format!("{}, {marker}.", header.name));
                            newline(out, 1);
                        }
                        headers.push(header);
                    }
                } else {
                    // Printed tables use long runs of dots to connect a row
                    // label to its value. They have no audible counterpart.
                    let value = value
                        .rsplit_once(' ')
                        .and_then(|(label, tail)| {
                            (label.chars().any(char::is_alphabetic)
                                && tail.len() >= 4
                                && tail.bytes().all(|b| b == b'.'))
                            .then_some(label)
                        })
                        .unwrap_or(&value);
                    if !out.ends_with(char::is_whitespace) && !out.is_empty() {
                        out.push(' ');
                    }
                    table::read_value(&headers, range, value, out);
                    had_values = true;
                }
                col = end;
            }
            if !heading {
                newline(out, 2);
            }
        }
        if !had_values {
            out.push_str(
                &headers
                    .into_iter()
                    .map(|header| header.original)
                    .collect::<Vec<_>>()
                    .join(", "),
            );
            newline(out, 2);
        }
    }
}

fn words(out: &mut String, s: &str) {
    let mut space = false;
    for c in s.chars() {
        if c.is_ascii_whitespace() {
            space = true;
        } else {
            if space && !out.is_empty() && !out.ends_with(char::is_whitespace) {
                out.push(' ');
            }
            out.push(c);
            space = false;
        }
    }
    if space && !out.is_empty() && !out.ends_with(char::is_whitespace) {
        out.push(' ');
    }
}

fn newline(out: &mut String, count: usize) {
    while out.ends_with(' ') {
        out.pop();
    }
    if !out.is_empty() {
        let have = out.bytes().rev().take_while(|&b| b == b'\n').count();
        for _ in have..count {
            out.push('\n');
        }
    }
}
