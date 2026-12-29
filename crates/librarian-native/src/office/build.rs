use librarian_core::layout::{
    BAR, Cell, Change, Document, Element, Evidence, Origin, PageSummary, Placed, Rect, Role, Route,
    Span, Stats, Tier, apparent_headings,
};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Style {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strikeout: bool,
    pub highlight: bool,
    pub superscript: bool,
    pub subscript: bool,
    pub code: bool,
    pub link: Option<String>,
    pub change: Option<Change>,
}

#[derive(Clone, Debug, Default)]
pub struct Rich {
    pub text: String,
    pub spans: Vec<Span>,
    pub made: u64,
}

pub fn blackened(count: u64) -> String {
    format!(
        "{count} characters of dark text on a black background were left out; the file still contains them"
    )
}

impl Rich {
    pub fn plain(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            ..Self::default()
        }
    }

    pub fn made(text: impl Into<String>) -> Self {
        let text = text.into();
        Self {
            made: letters(&text),
            text,
            ..Self::default()
        }
    }

    pub fn mark(&mut self, text: &str, style: &Style) {
        self.made += letters(text);
        self.push(text, style);
    }

    pub fn black_out(&mut self, text: &str) {
        let inner = text.trim();
        let lead = &text[..text.len() - text.trim_start().len()];
        if self.text.trim_end().ends_with(BAR) {
            self.text.truncate(self.text.trim_end().len());
        } else {
            self.text.push_str(lead);
            if !inner.is_empty() {
                self.text.push_str(BAR);
                self.made += letters(BAR);
            }
        }
        self.text.push_str(&text[lead.len() + inner.len()..]);
    }

    pub fn push(&mut self, text: &str, style: &Style) {
        if text.is_empty() {
            return;
        }
        let start = self.text.len() as u32;
        self.text.push_str(text);
        let end = self.text.len() as u32;
        if *style == Style::default() {
            return;
        }
        let ordinal = style.superscript
            && matches!(text.trim_end(), "st" | "nd" | "rd" | "th")
            && self.text[..start as usize].ends_with(|c: char| c.is_ascii_digit());
        let span = Span {
            start,
            end,
            bold: style.bold,
            italic: style.italic,
            code: style.code,
            superscript: style.superscript && !ordinal,
            subscript: style.subscript,
            underline: style.underline,
            strikeout: style.strikeout,
            highlight: style.highlight,
            link: style.link.clone(),
            change: style.change.clone(),
        };
        match self.spans.last_mut() {
            Some(last)
                if last.end == start
                    && last.bold == span.bold
                    && last.italic == span.italic
                    && last.code == span.code
                    && last.superscript == span.superscript
                    && last.subscript == span.subscript
                    && last.underline == span.underline
                    && last.strikeout == span.strikeout
                    && last.highlight == span.highlight
                    && last.link == span.link
                    && last.change == span.change =>
            {
                last.end = end;
            }
            _ => self.spans.push(span),
        }
    }

    pub fn append(&mut self, other: &Rich) {
        let base = self.text.len() as u32;
        self.made += other.made;
        self.text.push_str(&other.text);
        self.spans.extend(other.spans.iter().map(|span| Span {
            start: span.start + base,
            end: span.end + base,
            ..span.clone()
        }));
    }

    pub fn is_blank(&self) -> bool {
        self.text.trim().is_empty()
    }

    pub fn trimmed(mut self) -> Self {
        self.text.truncate(self.text.trim_end().len());
        let lead = self.text.len() - self.text.trim_start().len();
        self.text.drain(..lead);
        let length = self.text.len() as u32;
        self.spans.retain_mut(|span| {
            span.start = span.start.saturating_sub(lead as u32).min(length);
            span.end = span.end.saturating_sub(lead as u32).min(length);
            span.start < span.end
        });
        self
    }

    pub fn labelled(self, label: &str) -> Self {
        if label.is_empty() {
            return self;
        }
        let mut whole = Self::made(format!("{label} "));
        whole.append(&self);
        whole
    }

    fn settled(self) -> Self {
        let mut out = Self {
            made: self.made,
            ..Self::default()
        };
        let mut cuts: Vec<(usize, usize, Option<&Span>)> = Vec::new();
        let mut at = 0;
        for span in &self.spans {
            let (start, end) = (span.start as usize, span.end as usize);
            if start > at {
                cuts.push((at, start, None));
            }
            cuts.push((start, end, Some(span)));
            at = end;
        }
        if at < self.text.len() {
            cuts.push((at, self.text.len(), None));
        }
        for (start, end, span) in cuts {
            let from = out.text.len();
            for c in self.text[start..end].chars() {
                match c {
                    '\n' => {
                        out.text.truncate(out.text.trim_end_matches(' ').len());
                        if !out.text.is_empty() {
                            out.text.push('\n');
                        }
                    }
                    '\t' | '\u{a0}' | '\u{2002}'..='\u{200a}' | ' ' => {
                        if !out.text.is_empty() && !out.text.ends_with([' ', '\n']) {
                            out.text.push(' ');
                        }
                    }
                    c if silent(c) => {}
                    c => out.text.push(c),
                }
            }
            let from = from.min(out.text.len());
            if let Some(span) = span
                && from < out.text.len()
            {
                out.spans.push(Span {
                    start: from as u32,
                    end: out.text.len() as u32,
                    ..span.clone()
                });
            }
        }
        out.trimmed()
    }
}

#[derive(Default)]
pub struct Grid {
    pub rows: u32,
    pub cols: u32,
    pub cells: Vec<GridCell>,
}

impl Grid {
    pub fn lines(mut self) -> Rich {
        self.cells.sort_by_key(|cell| (cell.row, cell.col));
        let mut whole = Rich::default();
        let mut row = None;
        for cell in self.cells {
            let content = cell.content.trimmed();
            if content.is_blank() {
                continue;
            }
            match row {
                Some(last) if last == cell.row => whole.mark(" | ", &Style::default()),
                Some(_) => whole.push("\n", &Style::default()),
                None => {}
            }
            row = Some(cell.row);
            whole.append(&content);
        }
        whole
    }

    pub fn compact(mut self) -> Self {
        let held = |start: u32, count: u32| start..start + count;
        let blank = |cell: &GridCell| cell.content.is_blank();
        let mut wide = vec![false; self.cols as usize];
        let mut tall = vec![false; self.rows as usize];
        for cell in self.cells.iter().filter(|cell| !blank(cell)) {
            wide[cell.col as usize] = true;
            tall[cell.row as usize] = true;
        }
        for cell in self.cells.iter().filter(|cell| !blank(cell)) {
            if !held(cell.col, cell.colspan).any(|at| wide[at as usize]) {
                wide[cell.col as usize] = true;
            }
        }
        let mut starts = vec![false; self.cols as usize];
        for cell in &self.cells {
            let first = held(cell.col, cell.colspan).find(|at| wide[*at as usize]);
            if let Some(first) = first {
                starts[first as usize] = true;
            }
        }
        let rank = |marks: &[bool]| -> Vec<u32> {
            let mut sum = 0;
            let mut ranks = vec![0];
            for mark in marks {
                sum += u32::from(*mark);
                ranks.push(sum);
            }
            ranks
        };
        let (across, down) = (rank(&starts), rank(&tall));
        self.cells.retain_mut(|cell| {
            let (left, right) = (
                across[cell.col as usize],
                across[(cell.col + cell.colspan) as usize],
            );
            let (top, bottom) = (
                down[cell.row as usize],
                down[(cell.row + cell.rowspan) as usize],
            );
            (cell.col, cell.colspan) = (left, right - left);
            (cell.row, cell.rowspan) = (top, bottom - top);
            cell.colspan > 0 && cell.rowspan > 0
        });
        self.cols = across[across.len() - 1];
        self.rows = down[down.len() - 1];
        self
    }
}

pub struct GridCell {
    pub row: u32,
    pub col: u32,
    pub rowspan: u32,
    pub colspan: u32,
    pub header: bool,
    pub content: Rich,
}

#[derive(Default)]
pub struct Builder {
    pub page: u32,
    pub folder: Option<String>,
    elements: Vec<Element>,
    plain: Vec<(usize, Placed)>,
    findings: BTreeMap<u32, Vec<String>>,
    pub source: Option<u64>,
    written: u64,
}

pub(super) fn filed(description: &str) -> bool {
    let text = description.trim();
    let pathed = text.contains(":\\") || text.contains('/') || !text.contains(' ');
    let kind = text.rsplit('.').next().unwrap_or_default().to_lowercase();
    pathed
        && text.contains('.')
        && matches!(
            kind.as_str(),
            "jpg"
                | "jpeg"
                | "png"
                | "gif"
                | "bmp"
                | "tif"
                | "tiff"
                | "wmf"
                | "emf"
                | "svg"
                | "webp"
        )
}

fn silent(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{ad}' | '\u{200b}' | '\u{feff}' | '\u{200e}' | '\u{200f}'
        )
}

pub fn letters(text: &str) -> u64 {
    text.chars()
        .filter(|c| !c.is_whitespace() && !silent(*c))
        .count() as u64
}

impl Builder {
    pub fn new() -> Self {
        Self {
            page: 1,
            ..Self::default()
        }
    }

    pub fn finding(&mut self, text: impl Into<String>) {
        self.findings
            .entry(self.page)
            .or_default()
            .push(text.into());
    }

    pub fn credit(&mut self, count: u64) {
        self.written += count;
    }

    pub fn last(&mut self) -> Option<&mut Element> {
        self.elements.last_mut()
    }

    pub fn presented(&mut self) {
        self.plain.clear();
    }

    pub fn ordinary(&mut self, placed: Option<Placed>) {
        if let Some(last) = self.elements.last()
            && matches!(last.role, Role::Paragraph | Role::ListItem)
        {
            let at = self.elements.len() - 1;
            self.plain.push((at, placed.unwrap_or_default()));
        }
    }

    pub fn add(&mut self, role: Role, content: Rich) -> Option<&mut Element> {
        let content = if role == Role::Code {
            content
        } else {
            content.settled()
        };
        if content.is_blank() {
            return None;
        }
        self.written += letters(&content.text).saturating_sub(content.made);
        let order = self.elements.len() as u32;
        self.elements.push(Element {
            image_asset: None,
            display: false,
            id: format!("e{order}"),
            page: self.page,
            role,
            level: None,
            text: content.text,
            bbox: Rect::default(),
            order,
            font_size: 0.0,
            bold: false,
            spans: content.spans,
            cells: Vec::new(),
            formula: None,
            rows: 0,
            cols: 0,
            chart: None,
            continues: false,
            tight: false,
            stacked: false,
            contents: false,
            repeated: false,
            origin: Origin::Native,
            evidence: Evidence::Declared,
            confidence: 1.0,
            words: Vec::new(),
        });
        self.elements.last_mut()
    }

    pub fn heading(&mut self, level: u8, content: Rich) -> Option<&mut Element> {
        let mut content = content;
        content.text = content.text.replace('\n', " ");
        let element = self.add(Role::Heading, content)?;
        element.level = Some(level.clamp(1, 6));
        Some(element)
    }

    pub fn item(&mut self, level: u8, label: &str, content: Rich) -> Option<&mut Element> {
        if content.is_blank() {
            return None;
        }
        let element = self.add(Role::ListItem, content.labelled(label))?;
        element.level = (level > 0).then_some(level + 1);
        Some(element)
    }

    pub fn table(&mut self, grid: Grid) -> Option<&mut Element> {
        let mut made = 0;
        let cells: Vec<Cell> = grid
            .cells
            .into_iter()
            .map(|cell| {
                let content = cell.content.settled();
                made += content.made;
                Cell {
                    row: cell.row,
                    col: cell.col,
                    rowspan: cell.rowspan,
                    colspan: cell.colspan,
                    header: cell.header,
                    text: content.text,
                    bbox: Rect::default(),
                    words: Vec::new(),
                    spans: content.spans,
                }
            })
            .collect();
        let text = cells
            .iter()
            .map(|cell| cell.text.as_str())
            .filter(|text| !text.is_empty())
            .collect::<Vec<_>>()
            .join("\n");
        let content = Rich {
            made,
            ..Rich::plain(text)
        };
        let element = self.add(Role::Table, content)?;
        element.rows = grid.rows;
        element.cols = grid.cols;
        element.cells = cells;
        Some(element)
    }

    pub fn absorb(&mut self, document: Document) {
        let base = self.elements.len() as u32;
        let page = self.page;
        for mut element in document.elements {
            element.page += page - 1;
            element.order += base;
            element.id = format!("e{}", element.order);
            self.elements.push(element);
        }
        for route in document.routing {
            if route.tier == Tier::Review {
                self.findings
                    .entry(page + route.page - 1)
                    .or_default()
                    .extend(route.reasons);
            }
        }
        self.page += document.stats.pages.max(1) - 1;
        self.written += document.stats.chars_out;
    }

    /// The file of each picture without a description.
    pub fn undescribed_pictures(&self) -> impl Iterator<Item = Option<String>> + '_ {
        self.elements
            .iter()
            .filter(|e| e.role == Role::Picture && e.text.is_empty())
            .map(|e| e.image_asset.clone())
    }

    pub fn joined(self) -> Rich {
        let mut whole = Rich::default();
        let count: u64 = self
            .elements
            .iter()
            .map(|element| letters(&element.text))
            .sum();
        for element in self.elements {
            if element.text.is_empty() {
                continue;
            }
            if !whole.text.is_empty() {
                whole.push("\n", &Style::default());
            }
            whole.append(&Rich {
                text: element.text,
                spans: element.spans,
                made: 0,
            });
        }
        whole.made = count.saturating_sub(self.written);
        whole
    }

    pub fn picture(&mut self, description: &str, part: Option<String>) {
        let description = if filed(description) { "" } else { description };
        let order = self.elements.len() as u32;
        if let Some(element) = self.add(Role::Picture, Rich::made(description)) {
            element.image_asset = part;
        } else {
            self.elements.push(Element {
                image_asset: part,
                display: false,
                id: format!("e{order}"),
                page: self.page,
                role: Role::Picture,
                level: None,
                text: String::new(),
                bbox: Rect::default(),
                order,
                font_size: 0.0,
                bold: false,
                spans: Vec::new(),
                cells: Vec::new(),
                formula: None,
                rows: 0,
                cols: 0,
                chart: None,
                continues: false,
                tight: false,
                stacked: false,
                contents: false,
                repeated: false,
                origin: Origin::Native,
                evidence: Evidence::Declared,
                confidence: 1.0,
                words: Vec::new(),
            });
        }
    }

    pub fn finish(mut self, format: &str) -> Document {
        let source = self.source.unwrap_or(self.written);
        if source != self.written {
            self.page = 1;
            self.finding(format!(
                "{source} characters in the file and {} in the result; compare with the original",
                self.written
            ));
        }
        let pages = self
            .elements
            .iter()
            .map(|e| e.page)
            .chain(self.findings.keys().copied())
            .max()
            .unwrap_or(1)
            .max(self.page);
        apparent_headings(&mut self.elements, &self.plain, pages as usize);
        let mut words = vec![0u32; pages as usize + 1];
        let mut roles: BTreeMap<String, u32> = BTreeMap::new();
        let mut pictures = vec![0u32; pages as usize + 1];
        for element in &self.elements {
            words[element.page as usize] += element.text.split_whitespace().count() as u32;
            *roles.entry(element.role.name().to_owned()).or_default() += 1;
            pictures[element.page as usize] +=
                u32::from(element.role == Role::Picture && element.text.is_empty());
        }
        let mut tiers: BTreeMap<String, u32> = BTreeMap::new();
        let mut summaries = Vec::new();
        let mut routing = Vec::new();
        for number in 1..=pages {
            let mut reasons = self.findings.get(&number).cloned().unwrap_or_default();
            let undescribed = pictures[number as usize];
            let tier = if !reasons.is_empty() {
                Tier::Review
            } else if undescribed > 0 {
                Tier::Vision
            } else {
                Tier::Deterministic
            };
            if undescribed > 0 {
                reasons.push(format!(
                    "{undescribed} picture(s) without a description may carry information not in the text"
                ));
            }
            if reasons.is_empty() {
                reasons.push("text and structure read from the file".to_owned());
            }
            *tiers.entry(tier.name().to_owned()).or_default() += 1;
            summaries.push(PageSummary {
                number,
                width: 0.0,
                height: 0.0,
                words: words[number as usize],
                tier,
            });
            routing.push(Route {
                page: number,
                tier,
                reasons,
                regions: Vec::new(),
            });
        }
        let mut document = Document {
            schema: librarian_core::layout::SCHEMA.to_owned(),
            format: format.to_owned(),
            pages: summaries,
            stats: Stats {
                pages,
                words: words.iter().sum(),
                elements: self.elements.len() as u32,
                chars_in: source,
                chars_out: self.written,
                roles,
                tiers,
                ..Stats::default()
            },
            elements: self.elements,
            reading_figures: Vec::new(),
            hierarchy: None,
            references: Vec::new(),
            sums: Vec::new(),
            invoice: None,
            signatures: Vec::new(),
            earlier: Vec::new(),
            routing,
        };
        librarian_core::layout::sums::prove(&mut document);
        document
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blackened_runs_become_one_bar_and_are_counted_once() {
        let mut rich = Rich::default();
        rich.push("by ", &Style::default());
        for text in ["Mary ", "R", " Example "] {
            rich.black_out(text);
        }
        rich.push("of Springfield", &Style::default());
        assert_eq!(rich.text, "by █████ of Springfield");
        assert_eq!(rich.made, letters(BAR));
    }
}
