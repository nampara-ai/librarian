//! Deterministic projections of the layout model.
use super::text::{list_marker, solid};
use super::*;
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RenderOptions {
    /// Include running headers, footers and page numbers.
    pub furniture: bool,
    /// Insert an HTML comment at each page boundary.
    pub page_markers: bool,
    /// Emit bold, italic, code and link markup inside text.
    pub styles: bool,
    /// Use printed link labels only in Markdown. Source destinations stay in the layout.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub link_labels: bool,
    /// Mark the position of pictures with an HTML comment.
    pub pictures: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub linked: bool,
    /// Project grouped column headings and retained illustrations for portable reading.
    pub reading_edition: bool,
}

pub fn address(place: &str) -> String {
    place
        .chars()
        .map(|c| match c {
            c if c.is_alphanumeric() || "-._~/".contains(c) => c.to_string(),
            c => c
                .to_string()
                .bytes()
                .map(|byte| format!("%{byte:02X}"))
                .collect(),
        })
        .collect()
}

impl Default for RenderOptions {
    fn default() -> Self {
        Self {
            furniture: false,
            page_markers: false,
            link_labels: false,
            styles: true,
            pictures: true,
            linked: false,
            reading_edition: false,
        }
    }
}

impl RenderOptions {
    /// Text only: no markup beyond headings, lists and tables.
    pub fn plain() -> Self {
        Self {
            furniture: false,
            page_markers: false,
            link_labels: false,
            styles: false,
            pictures: false,
            linked: false,
            reading_edition: false,
        }
    }
}

pub(crate) fn escape_html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn script_text(text: &str) -> bool {
    !text.contains(['<', '>', '`', '\n'])
}

#[derive(Clone, Copy, PartialEq)]
enum Setting {
    Prose,
    Heading,
    Cell,
    Html,
}

impl Setting {
    fn html(self) -> bool {
        matches!(self, Self::Html)
    }

    fn write(self, text: &str) -> String {
        match self {
            Self::Prose | Self::Heading => text.to_owned(),
            Self::Cell => text.replace('|', "\\|").replace('\n', "<br>"),
            Self::Html => escape_html(text).replace('\n', "<br>"),
        }
    }
}

fn bare(piece: &str, uri: &str) -> bool {
    let plain = |text: &str| {
        let text = text.strip_prefix("mailto:").unwrap_or(text);
        text.strip_suffix('/').unwrap_or(text).to_owned()
    };
    let address = plain(uri);
    let short = address
        .strip_prefix("https://")
        .or_else(|| address.strip_prefix("http://"))
        .filter(|short| short.starts_with("www."));
    let shown = plain(piece.trim_matches(['(', ')', '<', '>', '[', ']', ',', ';']));
    let mail = uri.starts_with("mailto:") && shown.contains('@');
    (shown == address && (shown.contains("://") || mail)) || short == Some(shown.as_str())
}

fn target(uri: &str) -> String {
    let mut open = 0i32;
    let balanced = uri.chars().all(|c| {
        open += i32::from(c == '(') - i32::from(c == ')');
        open >= 0
    }) && open == 0;
    let whole = |c: char| match c {
        '(' | ')' => balanced,
        '<' | '>' => false,
        _ => !c.is_whitespace() && !c.is_control(),
    };
    uri.trim()
        .chars()
        .map(|c| {
            if whole(c) {
                c.to_string()
            } else {
                address(&c.to_string())
            }
        })
        .collect()
}

fn linked(piece: &str, shown: &str, uri: &str, setting: Setting) -> String {
    if setting.html() {
        format!("<a href=\"{}\">{piece}</a>", escape_html(uri))
    } else if setting == Setting::Heading || bare(shown, uri) {
        piece.to_owned()
    } else {
        format!("[{piece}]({})", target(uri))
    }
}

fn wrapped(span: &Span, core: &str, setting: Setting, tags: bool) -> String {
    let html = setting.html() || tags;
    let core_text = core;
    // A printed footnote mark can consume an emphasis delimiter, e.g.
    // a bold amount followed by a space and an asterisk. Keep the mark
    // literal in pipe tables. Escape source backslashes before adding
    // either the star escape or the table's pipe escapes. Raised and
    // lowered marks stand in tags of their own, without delimiters.
    let core = if setting == Setting::Cell
        && !(span.code || span.superscript || span.subscript)
        && (span.bold || span.italic)
        && core.contains('*')
    {
        setting.write(&core.replace('\\', "\\\\").replace('*', "\\*"))
    } else {
        setting.write(core)
    };
    // A fixed-width face can still carry a deletion, a link or a script.
    // Put the code delimiters inside the marks so they remain effective.
    let raised = span.superscript && script_text(&core);
    let lowered = span.subscript && script_text(&core);
    let core = if span.code {
        enclosed(core, "code", "`", html)
    } else {
        core
    };
    let script = raised || lowered;
    let piece = if raised {
        format!("<sup>{core}</sup>")
    } else if lowered {
        format!("<sub>{core}</sub>")
    } else {
        core
    };
    let piece = marked(span, piece, setting, html, script);
    match span.link.as_ref() {
        Some(_) if !core_text.contains(char::is_alphanumeric) => piece,
        Some(uri) => linked(&piece, core_text, uri, setting),
        None => piece,
    }
}

fn enclosed(text: String, tag: &str, mark: &str, html: bool) -> String {
    if html {
        format!("<{tag}>{text}</{tag}>")
    } else {
        format!("{mark}{text}{mark}")
    }
}

fn marked(span: &Span, mut piece: String, setting: Setting, html: bool, script: bool) -> String {
    if span.strikeout {
        piece = enclosed(piece, "s", "~~", html);
    }
    if !script {
        if span.italic {
            piece = enclosed(piece, "i", "*", html);
        }
        if span.bold && setting != Setting::Heading {
            piece = enclosed(piece, "b", "**", html);
        }
    }
    if span.underline && span.link.is_none() {
        piece = format!("<u>{piece}</u>");
    }
    if span.highlight {
        piece = format!("<mark>{piece}</mark>");
    }
    piece
}

type Marks = [bool; 5];

fn marks(span: &Span) -> Marks {
    let line = (span.underline, span.strikeout, span.highlight);
    [span.bold, span.italic, line.0, line.1, line.2]
}

/// Whether Markdown takes the signs around a piece for marks. It wants a blank or
/// a sign outside of marks that touch a sign, and a printed asterisk or tilde
/// inside them can be taken for the end.
fn recognized_marks(piece: &str, core: &str, before: Option<char>, after: Option<char>) -> bool {
    let signs = ['*', '~'];
    let (opens, closes) = (piece.starts_with(signs), piece.ends_with(signs));
    let letter = |c: Option<char>| c.is_some_and(|c| !c.is_whitespace() && !sign(c));
    let inner = piece.trim_matches(signs);
    let outside = |edge: Option<char>, next: Option<char>| !edge.is_some_and(sign) || !letter(next);
    !(opens || closes)
        || !core.contains(signs)
            && (!opens || outside(inner.chars().next(), before))
            && (!closes || outside(inner.chars().next_back(), after))
}

fn sign(c: char) -> bool {
    !c.is_alphanumeric() && !c.is_whitespace()
}

/// The span with those of its marks that are chosen.
fn with_marks(span: &Span, chosen: impl Fn(usize) -> bool) -> Span {
    let own = marks(span);
    let on = |mark: usize| own[mark] && chosen(mark);
    Span {
        bold: on(0),
        italic: on(1),
        underline: on(2),
        strikeout: on(3),
        highlight: on(4),
        ..span.clone()
    }
}

/// How many spans are one phrase, and the marks that all of them have. Parts with
/// further marks and raised or lowered parts stand inside. A phrase ends with its line
/// where the line break is kept.
fn same_marks(text: &str, spans: &[Span]) -> (usize, Marks) {
    let script = |span: &Span| span.superscript || span.subscript;
    let plain = |span: &Span| span.link.is_none() && span.change.is_none() && !span.code;
    let own = marks(&spans[0]);
    if !plain(&spans[0]) || script(&spans[0]) {
        return (1, own);
    }
    let run = |mark: usize| {
        let run = spans.windows(2).take_while(|pair| {
            let gap = text.get(pair[0].end as usize..pair[1].start as usize);
            let blank = gap.is_some_and(|gap| gap.trim().is_empty() && !gap.contains('\n'));
            blank && plain(&pair[1]) && marks(&pair[1])[mark]
        });
        1 + run.count()
    };
    let longest = (0..own.len()).filter(|mark| own[*mark]).map(run).max();
    let phrase = &spans[..longest.unwrap_or(1)];
    let end = phrase.iter().rposition(|span| !script(span)).unwrap_or(0);
    let shared = |mark: usize| phrase[..=end].iter().all(|span| marks(span)[mark]);
    (end + 1, std::array::from_fn(shared))
}

fn same_link(text: &str, spans: &[Span]) -> usize {
    let Some(first) = spans.first().filter(|span| span.link.is_some()) else {
        return 1;
    };
    1 + spans
        .windows(2)
        .take_while(|pair| {
            pair[1].link == first.link
                && text
                    .get(pair[0].end as usize..pair[1].start as usize)
                    .is_some_and(|gap| gap.trim().is_empty())
        })
        .count()
}

fn anchor<'a>(text: &'a str, uri: Option<&str>) -> &'a str {
    let Some(uri) = uri else {
        return text;
    };
    let end = text.trim_end_matches(['.', ',', ';', ':']);
    if end.is_empty() || uri.ends_with(&text[end.len()..]) {
        text
    } else {
        end
    }
}

fn same_edit(spans: &[Span]) -> usize {
    let edit = |span: &Span| span.change.as_ref().map(|change| change.edit);
    1 + spans
        .windows(2)
        .take_while(|pair| pair[0].end == pair[1].start && edit(&pair[0]) == edit(&pair[1]))
        .count()
}

fn edited(text: &str, spans: &[Span], start: usize, end: usize, setting: Setting) -> String {
    let inner: Vec<Span> = spans
        .iter()
        .map(|span| Span {
            change: None,
            ..span.clone()
        })
        .collect();
    let piece = dressed(&text[..end], &inner, start, setting);
    let tag = match spans[0].change.as_ref().map(|change| change.edit) {
        Some(Edit::Deleted) => "del",
        _ => "ins",
    };
    if text[start..end].trim().is_empty() {
        piece
    } else {
        format!("<{tag}>{piece}</{tag}>")
    }
}

fn changes(spans: &[Span]) -> Vec<Span> {
    spans
        .iter()
        .filter(|span| span.change.is_some())
        .map(|span| Span {
            start: span.start,
            end: span.end,
            change: span.change.clone(),
            ..Span::default()
        })
        .collect()
}

fn dressed(text: &str, spans: &[Span], from: usize, setting: Setting) -> String {
    let mut out = String::with_capacity(text.len() - from + spans.len() * 4);
    let mut cursor = from;
    let mut at = 0;
    while at < spans.len() {
        let span = &spans[at];
        if span.change.is_some() {
            let count = same_edit(&spans[at..]);
            let run = &spans[at..at + count];
            at += count;
            let start = (span.start as usize).max(from);
            let end = (run[count - 1].end as usize).min(text.len());
            if start < end && start >= cursor && text.get(start..end).is_some() {
                out.push_str(&setting.write(&text[cursor..start]));
                out.push_str(&edited(text, run, start, end, setting));
                cursor = end;
            }
            continue;
        }
        let (marks, shared) = same_marks(text, &spans[at..]);
        let joined = same_link(text, &spans[at..]).max(marks);
        let last = &spans[at + joined - 1];
        at += joined;
        let (start, end) = (
            (span.start as usize).max(from),
            (last.end as usize).min(text.len()),
        );
        if start >= end
            || start < cursor
            || !text.is_char_boundary(start)
            || !text.is_char_boundary(end)
        {
            continue;
        }
        out.push_str(&setting.write(&text[cursor..start]));
        let inner = &text[start..end];
        let trimmed = inner.trim_start();
        let core = anchor(trimmed.trim_end(), last.link.as_deref());
        let lead = inner.len() - trimmed.len();
        let trail = trimmed.len() - core.len();
        out.push_str(&setting.write(&inner[..lead]));
        if !core.is_empty() {
            let piece = match span.link.as_deref().filter(|_| joined > 1) {
                Some(uri) => {
                    let inner: Vec<Span> = spans[at - joined..at]
                        .iter()
                        .map(|span| Span {
                            link: None,
                            underline: false,
                            ..span.clone()
                        })
                        .collect();
                    let from = start + lead;
                    let whole = &text[..from + core.len()];
                    linked(&dressed(whole, &inner, from, setting), core, uri, setting)
                }
                None => {
                    let whole = |html: bool| {
                        if marks == 1 {
                            return wrapped(span, core, setting, html);
                        }
                        let inner: Vec<Span> = spans[at - marks..at]
                            .iter()
                            .map(|span| with_marks(span, |mark| !shared[mark]))
                            .collect();
                        let from = start + lead;
                        let inner = dressed(&text[..from + core.len()], &inner, from, setting);
                        let outer = with_marks(span, |mark| shared[mark]);
                        marked(&outer, inner, setting, setting.html() || html, false)
                    };
                    let piece = whole(false);
                    let before = out.chars().last();
                    let after = text[start + lead + core.len()..].chars().next();
                    let clash =
                        piece.starts_with(['*', '~', '`']) && piece.chars().next() == before;
                    if clash || !recognized_marks(&piece, core, before, after) {
                        whole(true)
                    } else {
                        piece
                    }
                }
            };
            out.push_str(&piece);
        }
        out.push_str(&setting.write(&inner[inner.len() - trail..]));
        cursor = end;
    }
    out.push_str(&setting.write(&text[cursor..]));
    out
}

// For search and speech, a destination that was never printed should not
// be read aloud or indexed as body text. Keep all source spans untouched.
fn projected(
    text: &str,
    spans: &[Span],
    from: usize,
    setting: Setting,
    options: RenderOptions,
) -> String {
    if options.link_labels && spans.iter().any(|s| s.link.is_some()) {
        let mut labels = spans.to_vec();
        for span in &mut labels {
            if span.link.take().is_some() {
                // Link underlines are suppressed in the ordinary projection too.
                span.underline = false;
            }
        }
        return dressed(text, &labels, from, setting);
    }
    dressed(text, spans, from, setting)
}

fn styled(element: &Element, from: usize, options: RenderOptions) -> String {
    let text = element.text.as_str();
    // Letter-spaced headings can arrive as one source word per
    // capital. Keep those source words and their positions intact.
    if element.role == Role::Heading
        && from == 0
        && element.spans.is_empty()
        && text.split_whitespace().take(5).count() == 5
        && text
            .split_whitespace()
            .all(|s| s.len() == 1 && s.starts_with(char::is_uppercase))
    {
        let joined: String = text.split_whitespace().collect();
        if crate::lexicon::recognized(&joined.to_ascii_lowercase()) {
            return joined;
        }
    }
    if !options.styles {
        return dressed(text, &changes(&element.spans), from, Setting::Prose);
    }
    if element.display
        && element.origin == super::Origin::Ocr
        && element.spans.is_empty()
        && !element.continues
        && matches!(element.role, Role::Paragraph | Role::ListItem)
        && let Some(piece) = text.get(from..)
        && !piece.trim().is_empty()
        && !piece.contains('*')
    {
        return format!("**{}**", piece.trim());
    }
    // Some academic styles set a numbered subsection title in bold on
    // the same line as its opening sentence. Preserve the title boundary.
    if element.role == Role::Paragraph
        && from == 0
        && let Some(span) = element
            .spans
            .first()
            .filter(|s| s.bold && s.start == 0 && !s.code && !s.strikeout && s.link.is_none())
        && let Some((title, body)) = text.split_at_checked(span.end as usize)
        && title.ends_with('.')
        && super::text::section_number(title)
        && title
            .split_whitespace()
            .next()
            .is_some_and(|n| n.trim_end_matches('.').contains('.'))
        && body.starts_with(' ')
        && body.trim_start().starts_with(char::is_uppercase)
    {
        let head = projected(
            title,
            std::slice::from_ref(span),
            0,
            Setting::Prose,
            options,
        );
        let rest = projected(
            text,
            &element.spans[1..],
            title.len(),
            Setting::Prose,
            options,
        );
        return format!("{head}\n{}", rest.trim_start());
    }
    let setting = if matches!(element.role, Role::Title | Role::Heading) {
        Setting::Heading
    } else {
        Setting::Prose
    };
    // Monospaced display faces also occur in prose section titles.
    // Retain the font evidence in JSON and reserve inline backticks for
    // actual fragments or identifiers inside such headings.
    if setting == Setting::Heading
        && let [span] = element.spans.as_slice()
        && span.code
        && span.start == 0
        && span.end as usize == text.len()
        && text.split_whitespace().count() >= 2
        && text.chars().all(|c| c.is_alphabetic() || c.is_whitespace())
    {
        let prose = Span {
            code: false,
            ..span.clone()
        };
        return projected(text, &[prose], from, setting, options);
    }
    projected(text, &element.spans, from, setting, options)
}

#[derive(Debug, Serialize, Deserialize)]
pub struct TableProjection {
    pub range: std::ops::Range<usize>,
    pub slots: Vec<CellSlot>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct CellSlot {
    pub row: u32,
    pub column: u32,
    pub element: u32,
    pub cell: u32,
}

pub(crate) fn html_table(
    element: &Element,
    mut place: impl FnMut(u32, u32, usize),
    content: impl Fn(&Cell) -> String,
) -> String {
    // HTML preserves merged cells and multiple semantic header bands.
    let mut out = String::from("<table>\n");
    // Stitched tables normally arrive in row order. Traverse them once.
    // Unordered inputs keep their original within-row order and addresses.
    let order = (!element.cells.is_sorted_by_key(|cell| cell.row)).then(|| {
        let mut indices: Vec<_> = (0..element.cells.len()).collect();
        indices.sort_by_key(|&i| element.cells[i].row);
        indices
    });
    let mut entries = (0..element.cells.len())
        .map(|i| {
            let source = order.as_ref().map_or(i, |indices| indices[i]);
            (source, &element.cells[source])
        })
        .peekable();
    for row in 0..element.rows {
        out.push_str("<tr>");
        let mut index = 0;
        while let Some((source, cell)) = entries.next_if(|(_, cell)| cell.row == row) {
            place(row, index, source);
            index += 1;
            let tag = if cell.header { "th" } else { "td" };
            out.push('<');
            out.push_str(tag);
            if cell.rowspan > 1 {
                out.push_str(&format!(" rowspan=\"{}\"", cell.rowspan));
            }
            if cell.colspan > 1 {
                out.push_str(&format!(" colspan=\"{}\"", cell.colspan));
            }
            out.push('>');
            out.push_str(&content(cell));
            out.push_str(&format!("</{tag}>"));
        }
        out.push_str("</tr>\n");
    }
    out.push_str("</table>");
    out
}

/// The header rows whose every filled cell is set in one kind of type
/// throughout. The header mark already sets such a row apart. Type that
/// distinguishes some of its cells or words is worth writing.
fn shared_type(element: &Element, set: fn(&Span) -> bool) -> HashSet<u32> {
    let whole = |cell: &Cell| {
        let mut at = 0;
        for span in cell.spans.iter().filter(|span| set(span)) {
            let gap = cell.text.get(at..span.start as usize);
            if gap.is_none_or(|gap| gap.contains(char::is_alphanumeric)) {
                return false;
            }
            at = span.end as usize;
        }
        let rest = cell.text.get(at..).unwrap_or_default();
        !rest.contains(char::is_alphanumeric)
    };
    let filled = || element.cells.iter().filter(|c| !c.text.trim().is_empty());
    let mut rows: HashSet<u32> = filled().map(|cell| cell.row).collect();
    for cell in filled().filter(|cell| !cell.header || !whole(cell)) {
        rows.remove(&cell.row);
    }
    rows
}

pub(crate) fn table(
    element: &Element,
    options: RenderOptions,
    mut place: impl FnMut(u32, u32, usize),
) -> String {
    let (rows, cols) = (element.rows as usize, element.cols as usize);
    if rows == 0 || cols == 0 {
        return element.text.clone();
    }
    let spanning = element.cells.iter().any(|c| c.rowspan > 1 || c.colspan > 1);
    let header_rows = element
        .cells
        .iter()
        .filter(|c| c.header)
        .map(|c| c.row + 1)
        .max()
        .unwrap_or(0);
    let bold = shared_type(element, |span| span.bold);
    let italic = shared_type(element, |span| span.italic);
    // A Markdown table can express grouped column headings by naming the whole
    // path. A body cell spanning rows or columns still needs the original HTML.
    let written = |cell: &Cell, html: bool| {
        let setting = if html { Setting::Html } else { Setting::Cell };
        if options.styles && (bold.contains(&cell.row) || italic.contains(&cell.row)) {
            let mut spans = cell.spans.clone();
            for span in &mut spans {
                span.bold &= !bold.contains(&cell.row);
                span.italic &= !italic.contains(&cell.row);
            }
            projected(&cell.text, &spans, 0, setting, options)
        } else if options.styles {
            projected(&cell.text, &cell.spans, 0, setting, options)
        } else {
            dressed(&cell.text, &changes(&cell.spans), 0, setting)
        }
    };
    let project_headers = options.reading_edition
        && header_rows > 0
        && header_rows < element.rows
        && element.cells.iter().all(|c| {
            if c.row < header_rows {
                c.header && c.row + c.rowspan <= header_rows
            } else {
                c.rowspan == 1 && c.colspan == 1
            }
        });
    if !project_headers && (spanning || header_rows > 1) {
        return html_table(element, place, |cell| written(cell, true));
    }
    let collapsed = if project_headers {
        header_rows as usize - 1
    } else {
        0
    };
    let mut grid = vec![vec![String::new(); cols]; rows - collapsed];
    for (source, cell) in element.cells.iter().enumerate() {
        if project_headers && cell.header {
            let label = cell
                .text
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .replace('|', "\\|");
            for (column, slot) in grid[0]
                .iter_mut()
                .enumerate()
                .skip(cell.col as usize)
                .take(cell.colspan as usize)
            {
                place(0, column as u32, source);
                if !label.is_empty() {
                    if !slot.is_empty() {
                        slot.push_str(" · ");
                    }
                    slot.push_str(&label);
                }
            }
            continue;
        }
        if let Some(slot) = grid
            .get_mut(cell.row as usize - collapsed)
            .and_then(|r| r.get_mut(cell.col as usize))
        {
            place(cell.row - collapsed as u32, cell.col, source);
            if !slot.is_empty() {
                slot.push(' ');
            }
            slot.push_str(&written(cell, false));
        }
    }
    let mut out = String::new();
    for (index, row) in grid.iter().enumerate() {
        out.push_str("| ");
        out.push_str(&row.join(" | "));
        out.push_str(" |\n");
        if index == 0 {
            out.push('|');
            out.push_str(&" --- |".repeat(cols));
            out.push('\n');
        }
    }
    out.trim_end().to_owned()
}

/// A chart as its title, the data it shows and the remarks printed in it.
fn chart_table(chart: &librarian_charts::Chart, headed: bool) -> String {
    use std::fmt::Write as _;
    let lines = |labels: &mut dyn Iterator<Item = &librarian_charts::Label>| -> Vec<String> {
        labels.map(|l| escape_html(&l.text)).collect()
    };
    let rows = chart.table();
    let shown =
        |label: &&librarian_charts::Label| !rows.iter().flatten().any(|c| c.text == label.text);
    let mut out = String::new();
    let names = lines(
        &mut chart
            .axes
            .iter()
            .filter_map(|a| a.title.as_ref())
            .filter(shown),
    );
    if !names.is_empty() {
        out.push_str(&names.join("  \n"));
        out.push_str("\n\n");
    }
    out.push_str("<table>\n");
    if let Some(title) = chart.title.as_ref().filter(|_| !headed) {
        let _ = writeln!(out, "<caption>{}</caption>", escape_html(&title.text));
    }
    for row in &rows {
        out.push_str("<tr>");
        for cell in row {
            let tag = if cell.header { "th" } else { "td" };
            let _ = write!(out, "<{tag}");
            if cell.rows > 1 {
                let _ = write!(out, " rowspan=\"{}\"", cell.rows);
            }
            if cell.columns > 1 {
                let _ = write!(out, " colspan=\"{}\"", cell.columns);
            }
            let _ = write!(out, ">{}</{tag}>", escape_html(&cell.text));
        }
        out.push_str("</tr>\n");
    }
    out.push_str("</table>");
    if chart.sources().1 > 0 {
        // A table cell has "~" before such a value.
        out.push_str("\n\n~ measured from the drawing");
    }
    let notes = lines(&mut chart.notes.iter());
    if !notes.is_empty() {
        out.push_str("\n\n");
        out.push_str(&notes.join("  \n"));
    }
    out
}

/// Reader Markdown. Every body element appears exactly once, in reading order.
pub fn markdown(document: &Document, options: RenderOptions) -> String {
    markdown_with_sources(document, options, |_, _| {})
}

#[test]
fn list_labels_keep_their_printed_styles() {
    let item = |text: &str| {
        serde_json::from_value(serde_json::json!({
            "id":text,"page":1,"role":"list_item","text":text,"bbox":{"x":0,"y":0,"w":50,"h":12},
            "order":0,"font_size":12,"origin":"native","confidence":1.0,
            "spans":[{"start":0,"end":text.len(),"bold":true}]
        }))
        .unwrap()
    };
    let doc = Document {
        schema: String::new(),
        format: String::new(),
        pages: vec![],
        elements: vec![item("II. Appeals"), item("• Notice")],
        reading_figures: vec![],
        hierarchy: None,
        references: vec![],
        sums: vec![],
        invoice: None,
        signatures: Vec::new(),
        earlier: Vec::new(),
        routing: vec![],
        stats: Stats::default(),
    };
    assert_eq!(
        markdown(&doc, RenderOptions::default()),
        "- **II. Appeals**\n\n- **Notice**\n"
    );
    assert_eq!(
        markdown(&doc, RenderOptions::plain()),
        "- II. Appeals\n\n- Notice\n"
    );
}

/// Report which source elements contributed to each emitted Markdown byte span.
/// A stitched table has one span and a reference to each of its source tables.
pub fn markdown_with_sources(
    document: &Document,
    options: RenderOptions,
    record: impl FnMut(std::ops::Range<usize>, &Element),
) -> String {
    markdown_with_locations(document, options, record, None)
}

pub fn markdown_with_locations(
    document: &Document,
    options: RenderOptions,
    mut record: impl FnMut(std::ops::Range<usize>, &Element),
    mut tables: Option<&mut Vec<TableProjection>>,
) -> String {
    let mut out = String::new();
    let mut page = 0;
    let mut joining = false;
    let mut tight = false;
    let mut before: Option<&Element> = None;
    let mut skip_until = 0usize;
    let mut nest: Vec<Item> = Vec::new();
    let mut sequence = Vec::with_capacity(document.elements.len());
    let figures = if options.reading_edition {
        &document.reading_figures[..]
    } else {
        &[]
    };
    let covered: std::collections::HashSet<_> =
        figures.iter().flat_map(|f| &f.source_orders).collect();
    let captions: std::collections::HashMap<_, _> =
        figures.iter().map(|f| (f.caption_order, f)).collect();
    for element in &document.elements {
        if !covered.contains(&element.order) {
            sequence.push(element);
        }
        if let Some(figure) = captions.get(&element.order) {
            sequence.extend(&figure.parts);
        }
    }
    for (index, &element) in sequence.iter().enumerate() {
        if index < skip_until
            || element.role == Role::Hidden
            || (element.aside() && !options.furniture)
        {
            continue;
        }
        // The title of a chart is written into the table of its data.
        if super::charts::titles(element, sequence.get(index + 1).copied()) {
            continue;
        }
        // Stitch a table that continues over following pages into one.
        let mut stitched: Option<Element> = None;
        let mut joined = Vec::new();
        let mut repeated_cells = std::collections::BTreeMap::<usize, Vec<(u32, u32)>>::new();
        if element.role == Role::Table && element.continues && !options.page_markers {
            let mut whole = element.clone();
            let headers = |e: &Element| {
                e.cells
                    .iter()
                    .filter(|c| c.row == 0 || c.header)
                    .map(|c| (c.row, c.col, c.rowspan, c.colspan, c.text.clone()))
                    .collect::<Vec<_>>()
            };
            let header = headers(element);
            let header_rows = header.iter().map(|c| c.0 + 1).max().unwrap_or(1);
            let mut last = element;
            let mut cursor = index + 1;
            while last.continues && cursor < sequence.len() {
                let next = sequence[cursor];
                cursor += 1;
                if next.aside() {
                    if options.furniture {
                        break;
                    }
                    continue;
                }
                if next.role != Role::Table || next.cols != whole.cols {
                    break;
                }
                let repeated = headers(next);
                if repeated != header && (header_rows > 1 || repeated.iter().any(|c| c.0 > 0)) {
                    break;
                }
                if repeated == header
                    && !(reconstruct::supported_header(element)
                        && reconstruct::supported_header(next))
                {
                    break;
                }
                let dropped = if repeated == header { header_rows } else { 0 };
                if dropped > 0
                    && next
                        .cells
                        .iter()
                        .any(|c| c.row < dropped && c.row + c.rowspan > dropped)
                {
                    break;
                }
                if dropped > 0 && tables.is_some() {
                    let originals = element
                        .cells
                        .iter()
                        .enumerate()
                        .filter(|(_, c)| c.row == 0 || c.header);
                    let copies = next
                        .cells
                        .iter()
                        .enumerate()
                        .filter(|(_, c)| c.row == 0 || c.header);
                    for ((first, _), (other, _)) in originals.zip(copies) {
                        repeated_cells
                            .entry(first)
                            .or_default()
                            .push((next.order, other as u32));
                    }
                }
                let offset = whole.rows;
                for (source, cell) in next
                    .cells
                    .iter()
                    .enumerate()
                    .filter(|(_, c)| c.row >= dropped)
                {
                    if tables.is_some() {
                        joined.push((next.order, source as u32));
                    }
                    let mut cell = cell.clone();
                    cell.row = cell.row + offset - dropped;
                    cell.header = false;
                    whole.cells.push(cell);
                }
                whole.rows += next.rows - dropped;
                skip_until = cursor;
                last = next;
            }
            whole.continues = false;
            stitched = Some(whole);
        }
        let element = stitched.as_ref().unwrap_or(element);
        if options.page_markers && element.page != page {
            page = element.page;
            if !joining {
                out.push_str(&format!("<!-- page {page} -->\n\n"));
            }
        }
        let text = element.text.as_str();
        let body = |from: usize| styled(element, from, options);
        let mut slots = Vec::new();
        let mut indent = String::new();
        if element.role == Role::ListItem {
            let item = Item::after(&mut nest, element.level.unwrap_or(1), text);
            indent = " ".repeat(nest.iter().map(Item::width).sum());
            nest.push(item);
        } else {
            nest.clear();
        }
        let piece = match element.role {
            Role::Title => format!("# {}", body(0).trim()),
            Role::Heading => format!(
                "{} {}",
                "#".repeat(element.level.unwrap_or(1).clamp(1, 6) as usize),
                body(0).trim()
            ),
            Role::ListItem => {
                // Keep labels and checkboxes in the styled run. A
                // replacement Markdown bullet consumes only a printed bullet.
                let from = if text
                    .starts_with(|c: char| c.is_alphanumeric() || "(（☐☑☒".contains(c))
                {
                    0
                } else {
                    list_marker(text).unwrap_or(0)
                };
                let item = match nest.last().and_then(|item| item.label.as_ref()) {
                    Some(label) => {
                        format!("{indent}{label} {}", body(list_marker(text).unwrap_or(0)))
                    }
                    None => format!("{indent}- {}", body(from)),
                };
                if element.contents {
                    super::contents::shortened(&item)
                } else {
                    item
                }
            }
            Role::Code => format!("```\n{text}\n```"),
            Role::Formula => match &element.formula {
                Some(formula) => super::math::format_markdown(formula, !options.styles),
                None => body(0),
            },
            Role::Table => table(element, options, |row, column, cell_index| {
                if tables.is_some() {
                    let first = sequence[index];
                    let (order, cell) = if cell_index < first.cells.len() {
                        (first.order, cell_index as u32)
                    } else {
                        joined[cell_index - first.cells.len()]
                    };
                    slots.push(CellSlot {
                        row,
                        column,
                        element: order,
                        cell,
                    });
                    if let Some(copies) = repeated_cells.get(&cell_index) {
                        slots.extend(copies.iter().map(|&(element, cell)| CellSlot {
                            row,
                            column,
                            element,
                            cell,
                        }));
                    }
                }
            }),
            Role::Picture => {
                let mut piece = String::new();
                if options.reading_edition {
                    if let Some(asset) = &element.image_asset {
                        piece = format!("![Illustration on page {}](assets/{asset})", element.page);
                    }
                } else if let Some(place) = element.image_asset.as_ref().filter(|_| options.linked)
                {
                    piece = format!("![Picture on page {}]({})", element.page, address(place));
                } else if options.pictures && element.bbox == Rect::default() {
                    piece = format!("<!-- picture: page {} -->", element.page);
                } else if options.pictures {
                    piece = format!(
                        "<!-- picture: page {}, x {:.0} y {:.0} w {:.0} h {:.0} -->",
                        element.page,
                        element.bbox.x,
                        element.bbox.y,
                        element.bbox.w,
                        element.bbox.h
                    );
                }
                if let Some(chart) = &element.chart {
                    if !piece.is_empty() {
                        piece.push_str("\n\n");
                    }
                    // A printed title in front was left out above, so the table
                    // has to show it, whatever other lines say.
                    let before = &sequence[..index];
                    let left_out = before
                        .last()
                        .is_some_and(|e| super::charts::titles(e, Some(element)));
                    let page = before.iter().rev().take_while(|e| e.page == element.page);
                    let headed = !left_out && super::charts::headed(chart, page.copied());
                    piece.push_str(&chart_table(chart, headed));
                } else if !text.trim().is_empty() {
                    if !piece.is_empty() {
                        piece.push_str("\n\n");
                    }
                    piece.push_str(&body(0).replace('\n', "  \n"));
                }
                if piece.is_empty() {
                    continue;
                }
                piece
            }
            _ => body(0),
        };
        let piece = match element.role {
            Role::ListItem => {
                let width = nest.last().map_or(2, Item::width);
                piece.replace('\n', &format!("  \n{indent}{}", " ".repeat(width)))
            }
            Role::Paragraph | Role::Caption | Role::Footer => piece.replace('\n', "  \n"),
            _ => piece,
        };
        if joining {
            if !tight && !solid(&out, &piece) {
                out.push(' ');
            }
        } else {
            let lines = element.stacked
                && element.role == Role::Paragraph
                && before.is_some_and(|above| {
                    above.role == Role::Paragraph && above.page == element.page
                });
            if !out.is_empty() {
                out.push_str(if lines { "  \n" } else { "\n\n" });
            }
        }
        let start = out.len();
        out.push_str(&piece);
        if !slots.is_empty()
            && let Some(index) = tables.as_deref_mut()
        {
            index.push(TableProjection {
                range: start..out.len(),
                slots,
            });
        }
        for &source in &sequence[index..skip_until.max(index + 1)] {
            if source.id == sequence[index].id || source.role == Role::Table {
                record(start..out.len(), source);
            }
        }
        if let Some(title) = index.checked_sub(1).map(|at| sequence[at])
            && super::charts::titles(title, Some(sequence[index]))
        {
            record(start..out.len(), title);
        }
        joining = element.continues && element.role != Role::Table;
        tight = element.tight;
        before = Some(sequence[index]);
    }
    out.push('\n');
    out
}

/// An open item of a list and the items it stands in.
struct Item {
    level: u8,
    /// The printed number with its sign, when Markdown counts to the same number.
    label: Option<String>,
}

impl Item {
    /// The item that follows the open ones, which it closes down to its level.
    fn after(open: &mut Vec<Item>, level: u8, text: &str) -> Self {
        let mut last = None;
        while open.last().is_some_and(|item| item.level >= level) {
            last = open.pop().filter(|item| item.level == level);
        }
        let digits = text.bytes().take_while(u8::is_ascii_digit).count();
        let number = |label: &str| label[..label.len() - 1].parse::<u32>().ok();
        let label = text.get(..digits + 1).filter(|label| {
            let counted = last.as_ref().and_then(|item| item.label.as_deref());
            digits > 0
                && (digits == 1 || !label.starts_with('0'))
                && label.ends_with(['.', ')'])
                && list_marker(text).is_some()
                && counted.is_none_or(|before| {
                    before[before.len() - 1..] != label[digits..]
                        || number(label) == number(before).map(|n| n + 1)
                })
        });
        Self {
            level,
            label: label.map(str::to_owned),
        }
    }

    /// How far the text of the item is set in.
    fn width(&self) -> usize {
        self.label.as_ref().map_or(2, |label| label.len() + 1)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_numbered_item_is_ordered_when_markdown_counts_to_its_number() {
        let mut open = Vec::new();
        let mut labels = Vec::new();
        for (level, text) in [
            (1, "3. Safety"),
            (2, "a. Gloves"),
            (1, "4. Storage"),
            (1, "7. Disposal"),
            (1, "8. Contact"),
            (1, "2019. A year"),
        ] {
            let item = super::Item::after(&mut open, level, text);
            labels.push(item.label.clone());
            open.push(item);
        }
        let known = |label: &str| Some(label.to_owned());
        assert_eq!(
            labels,
            [known("3."), None, known("4."), None, known("8."), None]
        );
    }

    use super::*;

    /// A title was left out of the text for the caption of the table, and out of
    /// the table because an earlier line had the same word in it.
    #[test]
    fn a_chart_title_is_written_once_when_another_line_repeats_it() {
        let element = |id: &str, role: &str, text: &str, chart: serde_json::Value| {
            let mut element = serde_json::json!({
                "id": id, "page": 1, "role": role, "text": text, "order": 0,
                "bbox": {"x": 0.0, "y": 0.0, "w": 9.0, "h": 9.0},
                "font_size": 8.0, "bold": false,
                "origin": "native", "evidence": "layout", "confidence": 1.0,
            });
            if !chart.is_null() {
                element["chart"] = chart;
            }
            element
        };
        let chart = serde_json::json!({
            "frame": {"x0": 0.0, "y0": 0.0, "x1": 9.0, "y1": 9.0},
            "title": {"text": "Germany"}, "axes": [], "confidence": 1.0,
            "categories": [{"label": {"text": "2022"}}],
            "series": [{"kind": "line", "values": [
                {"text": "57%", "number": 57.0, "source": "measured"}]}],
        });
        let read = |lines: &[(&str, &str)]| {
            let mut elements: Vec<_> = lines
                .iter()
                .enumerate()
                .map(|(i, (role, text))| {
                    element(&format!("e{i}"), role, text, serde_json::Value::Null)
                })
                .collect();
            elements.push(element("chart", "picture", "", chart.clone()));
            let document = Document {
                schema: String::new(),
                format: "pdf".into(),
                pages: Vec::new(),
                elements: serde_json::from_value(elements.into()).unwrap(),
                reading_figures: Vec::new(),
                routing: Vec::new(),
                stats: Default::default(),
                hierarchy: None,
                references: Vec::new(),
                sums: Vec::new(),
                invoice: None,
                signatures: Vec::new(),
                earlier: Vec::new(),
            };
            markdown(&document, RenderOptions::default())
        };
        let caption = "<caption>Germany</caption>";
        let repeated = read(&[("paragraph", "News in GERMANY"), ("caption", "Germany")]);
        assert_eq!(repeated.matches(caption).count(), 1, "{repeated}");
        assert_eq!(repeated.matches("Germany").count(), 1, "{repeated}");
        assert!(repeated.contains("<td>~57%</td>"), "{repeated}");
        assert!(!read(&[("heading", "Germany"), ("paragraph", "Text")]).contains(caption));
    }

    #[test]
    fn a_header_row_in_one_type_keeps_only_type_that_sets_cells_apart() {
        let cell = |row, col, text: &str, bold: &[(u32, u32)]| Cell {
            row,
            col,
            rowspan: 1,
            colspan: 1,
            header: row < 2,
            text: text.into(),
            spans: bold
                .iter()
                .map(|&(start, end)| Span {
                    start,
                    end,
                    bold: true,
                    ..Span::default()
                })
                .collect(),
            words: Vec::new(),
            bbox: Rect::new(0.0, 0.0, 1.0, 1.0),
        };
        let cells = vec![
            cell(0, 0, "Net sales", &[(0, 3), (4, 9)]),
            cell(0, 1, "2026", &[(0, 4)]),
            cell(1, 0, "Unit", &[]),
            cell(1, 1, "EUR", &[(0, 3)]),
            cell(2, 0, "Total", &[(0, 5)]),
            cell(2, 1, "17", &[(0, 2)]),
        ];
        let element: Element = serde_json::from_value(serde_json::json!({
            "id": "e1", "page": 1, "role": "table", "text": "", "order": 0, "font_size": 9.0,
            "bbox": Rect::new(0.0, 0.0, 1.0, 1.0), "origin": "native", "confidence": 1.0,
            "rows": 3, "cols": 2, "cells": cells
        }))
        .unwrap();
        let text = table(&element, RenderOptions::default(), |_, _, _| {});
        for kept in [
            "<th>Net sales</th><th>2026</th>",
            "<th>Unit</th><th><b>EUR</b></th>",
            "<td><b>Total</b></td><td><b>17</b></td>",
        ] {
            assert!(text.contains(kept), "{text}");
        }
    }

    #[test]
    fn a_raised_part_does_not_end_the_marks_around_it() {
        let span = |start, end, superscript| Span {
            start,
            end,
            italic: true,
            superscript,
            ..Span::default()
        };
        let spans = [span(0, 2, false), span(2, 4, true), span(5, 13, false)];
        assert_eq!(
            dressed("(1st Request)", &spans, 0, Setting::Prose),
            "*(1<sup>st</sup> Request)*"
        );
        assert_eq!(
            dressed(
                "word1 plain",
                &[span(0, 4, false), span(4, 5, true)],
                0,
                Setting::Prose
            ),
            "*word*<sup>1</sup> plain"
        );
        let lines = dressed(
            "one\ntwo",
            &[span(0, 3, false), span(4, 7, false)],
            0,
            Setting::Prose,
        );
        assert!(lines.starts_with("*one*") && lines.ends_with("*two*"));
        let mut parts = [span(0, 3, false), span(4, 7, false), span(8, 13, false)];
        parts[1].bold = true;
        assert_eq!(
            dressed("one two three", &parts, 0, Setting::Prose),
            "*one **two** three*"
        );
        assert_eq!(
            dressed("one two three", &parts, 0, Setting::Html),
            "<i>one <b>two</b> three</i>"
        );
    }

    #[test]
    fn marks_that_markdown_would_not_recognize_become_tags() {
        let bold = |text: &str, end: u32| {
            let span = Span {
                end,
                bold: true,
                ..Span::default()
            };
            dressed(text, &[span], 0, Setting::Prose)
        };
        assert_eq!(bold("費用：每位", 9), "<b>費用：</b>每位");
        assert_eq!(bold("Fee: 5 EUR", 4), "**Fee:** 5 EUR");
        assert_eq!(bold("Fees 5 EUR", 3), "**Fee**s 5 EUR");
        assert_eq!(bold("* A note", 8), "<b>* A note</b>");
    }

    #[test]
    fn visible_links_keep_emphasis_and_uri_in_the_source() {
        let span = Span {
            start: 0,
            end: 4,
            bold: true,
            underline: true,
            link: Some("https://example.org/invoice/42".into()),
            ..Span::default()
        };
        let opts = RenderOptions {
            link_labels: true,
            ..Default::default()
        };
        let text = "Bill https://example.org";
        for (setting, expected) in [
            (Setting::Prose, "**Bill** https://example.org"),
            (Setting::Cell, "**Bill** https://example.org"),
            (Setting::Html, "<b>Bill</b> https://example.org"),
        ] {
            assert_eq!(
                projected(text, std::slice::from_ref(&span), 0, setting, opts),
                expected
            );
        }
        assert_eq!(span.link.as_deref(), Some("https://example.org/invoice/42"));
        assert!(
            projected(text, &[span], 0, Setting::Prose, RenderOptions::default())
                .contains("](https://example.org/invoice/42)")
        );
    }

    #[test]
    fn a_struck_code_price_keeps_its_deletion_and_link() {
        let span = Span {
            start: 0,
            end: 4,
            code: true,
            strikeout: true,
            link: Some("https://example.org/quote".into()),
            ..Span::default()
        };
        assert_eq!(
            dressed("$129", std::slice::from_ref(&span), 0, Setting::Prose),
            "[~~`$129`~~](https://example.org/quote)"
        );
        assert_eq!(
            dressed("$129", &[span], 0, Setting::Html),
            r#"<a href="https://example.org/quote"><s><code>$129</code></s></a>"#
        );
    }
}
