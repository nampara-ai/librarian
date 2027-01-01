//! Deterministic projections of the layout model.
mod citations;
use super::text::{list_marker, solid};
use super::*;

// Reuse the source boundary recognized by reconstruction. Escaping or
// closing emphasis at a column break must not turn two Chinese characters
// into two words. Only call this for an established continuation.
pub(crate) fn continuation_space(left: &Element, right: &Element) -> bool {
    !left.tight && !solid(&left.text, &right.text)
}

// A printed run of backticks must stay inside the example in every edition.
pub(crate) fn ticks(text: &str, minimum: usize) -> String {
    let longest = text.split(|c| c != '`').map(str::len).max().unwrap_or(0);
    "`".repeat(minimum.max(longest + 1))
}

pub(crate) mod marks;
pub(crate) fn code_block(element: &Element, styles: bool) -> String {
    if styles && let Some(marked) = marks::marked_code(element) {
        return marked;
    }
    let text = element.text.as_str();
    let fence = ticks(text, 3);
    let language = super::examples::language(text);
    format!("{fence}{language}\n{text}\n{fence}")
}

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
    /// Project grouped column headings and retained illustrations for portable reading.
    pub reading_edition: bool,
}

impl Default for RenderOptions {
    fn default() -> Self {
        Self {
            furniture: false,
            page_markers: false,
            link_labels: false,
            styles: true,
            pictures: true,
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

    // Change printed bytes only at the Markdown boundary. A form field,
    // formula or literal tag can otherwise become markup in the reader.
    fn write(self, text: &str) -> String {
        if self.html() {
            return escape_html(text).replace('\n', "<br>");
        }
        let mut out = String::with_capacity(text.len());
        let mut start = 0;
        let bytes = text.as_bytes();
        for (i, &byte) in bytes.iter().enumerate() {
            match byte {
                b'\\' | b'*' | b'~' | b'`' | b'<' | b'>' => (),
                b'_' if i > 0
                    && i + 1 < bytes.len()
                    && bytes[i - 1].is_ascii_alphanumeric()
                    && bytes[i + 1].is_ascii_alphanumeric() =>
                {
                    continue;
                }
                // A printed definition can silently consume a paragraph
                // and redirect a reference far outside this block.
                b'_' | b'[' | b']' => (),
                b'&' if bytes[i + 1..]
                    .iter()
                    .take(33)
                    .find(|c| !c.is_ascii_alphanumeric() && **c != b'#')
                    == Some(&b';') => {}
                b'|' if self == Self::Cell => (),
                b'\n' if self == Self::Cell => {
                    out.push_str(&text[start..i]);
                    out.push_str("<br>");
                    start = i + 1;
                    continue;
                }
                _ => continue,
            }
            out.push_str(&text[start..i]);
            out.push('\\');
            start = i;
        }
        out.push_str(&text[start..]);
        out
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

// Preserve an explicit target when other emphasis already surrounds
// the address. Underlining alone should not duplicate a printed URI.
fn linked(piece: &str, label: &str, uri: &str, setting: Setting) -> String {
    let printed = || {
        bare(label, uri)
            && (piece == label
                || piece.contains("<u>") && piece.replace("<u>", "").replace("</u>", "") == label)
    };
    // Raw annotations remain in the layout. Promote only document anchors
    // and the address families supported by our office readers. Never let a
    // destination change a pipe-table boundary or close an HTML attribute.
    if uri.chars().any(char::is_control)
        || !(uri.starts_with('#')
            || ["https://", "http://", "mailto:", "ftp://", "tel:"]
                .iter()
                .any(|prefix| {
                    uri.len() > prefix.len()
                        && uri
                            .get(..prefix.len())
                            .is_some_and(|s| s.eq_ignore_ascii_case(prefix))
                }))
    {
        return piece.to_owned();
    }
    if setting.html() {
        let target = escape_html(uri).replace('"', "&quot;");
        format!("<a href=\"{target}\">{piece}</a>")
    } else if setting == Setting::Heading || printed() {
        piece.to_owned()
    } else {
        let mut target = String::with_capacity(uri.len());
        for c in uri.chars() {
            match c {
                '|' => target.push_str("%7C"),
                '\\' => target.push_str("%5C"),
                ' ' => target.push_str("%20"),
                '(' => target.push_str("%28"),
                ')' => target.push_str("%29"),
                '<' => target.push_str("%3C"),
                '>' => target.push_str("%3E"),
                '"' => target.push_str("%22"),
                _ => target.push(c),
            }
        }
        format!("[{piece}]({target})")
    }
}

enum Piece<'a> {
    Printed(&'a str),
    Formatted(&'a str),
}

fn wrapped(span: &Span, piece: Piece<'_>, setting: Setting, tags: bool) -> String {
    let html = setting.html() || tags;
    let (core, printed) = match piece {
        Piece::Printed(text) => (text, true),
        Piece::Formatted(text) => (text, false),
    };
    let core_text = core;
    // Nested content is already escaped. A code span takes its printed
    // contents verbatim except for the enclosing table's separators.
    let core = if !printed {
        core.to_owned()
    } else if span.code && !html {
        if setting == Setting::Cell {
            core.replace('|', "\\|").replace('\n', " ")
        } else {
            core.to_owned()
        }
    } else {
        setting.write(core)
    };
    let enclose = |text: String, tag: &str, mark: &str| {
        if html {
            format!("<{tag}>{text}</{tag}>")
        } else {
            format!("{mark}{text}{mark}")
        }
    };
    // A fixed-width face can still carry a deletion, a link or a script.
    // Put the code delimiters inside the marks so they remain effective.
    let raised = span.superscript && script_text(core_text);
    let lowered = span.subscript && script_text(core_text);
    let core = if span.code && !html {
        let mark = ticks(&core, 1);
        let pad = if core.starts_with('`') || core.ends_with('`') {
            " "
        } else {
            ""
        };
        format!("{mark}{pad}{core}{pad}{mark}")
    } else if span.code {
        format!("<code>{core}</code>")
    } else {
        core
    };
    let mut piece = if raised {
        format!("<sup>{core}</sup>")
    } else if lowered {
        format!("<sub>{core}</sub>")
    } else {
        core
    };
    if span.strikeout {
        piece = enclose(piece, "s", "~~");
    }
    if !raised && !lowered {
        if span.italic {
            piece = enclose(piece, "i", "*");
        }
        if span.bold && setting != Setting::Heading {
            piece = enclose(piece, "b", "**");
        }
    }
    // A URI by itself supplies no underline. Preserve marks established
    // separately from the link annotation, including on a partial label.
    if span.underline {
        piece = format!("<u>{piece}</u>");
    }
    if span.highlight {
        piece = format!("<mark>{piece}</mark>");
    }
    match span.link.as_ref() {
        Some(_) if !core_text.contains(char::is_alphanumeric) => piece,
        Some(uri) => linked(&piece, core_text, uri, setting),
        None => piece,
    }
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

/// Preserve one emphasized phrase around a raised or more strongly
/// emphasized part. Both ends must carry exactly the enclosing marks.
/// Do not join over a link, a retained line break or other styled content.
fn emphasis(text: &str, spans: &[Span], from: usize, setting: Setting) -> usize {
    let first = &spans[0];
    let script = |s: &Span| s.superscript || s.subscript;
    if setting != Setting::Prose
        || (!first.italic && !first.bold)
        || script(first)
        || (first.start as usize) < from
    {
        return 1;
    }
    let mut end = first.start;
    let mut nested = false;
    let mut count = 1;
    for (i, s) in spans.iter().take(48).enumerate() {
        if s.link.is_some()
            || s.code
            || s.underline
            || s.highlight
            || s.strikeout
            || (first.italic && !s.italic)
            || (first.bold && !s.bold)
        {
            break;
        }
        let Some(gap) = text.get(end as usize..s.start as usize) else {
            break;
        };
        let Some(part) = text.get(s.start as usize..s.end as usize) else {
            break;
        };
        if !gap.chars().all(|c| matches!(c, ' ' | '\t' | '\u{a0}'))
            || part.trim().is_empty()
            || part.contains(['\r', '\n', '*', '`', '<', '>'])
        {
            break;
        }
        let inside = script(s) || (first.italic, first.bold) != (s.italic, s.bold);
        nested |= inside;
        if nested && !inside {
            count = i + 1;
        }
        end = s.end;
    }
    count
}

fn dressed(text: &str, spans: &[Span], from: usize, setting: Setting) -> String {
    let mut out = String::with_capacity(text.len() - from + spans.len() * 4);
    let mut cursor = from;
    let mut at = 0;
    while at < spans.len() {
        let span = &spans[at];
        let joined = if span.link.is_some() {
            same_link(text, &spans[at..])
        } else {
            emphasis(text, &spans[at..], cursor, setting)
        };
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
                            ..span.clone()
                        })
                        .collect();
                    let from = start + lead;
                    let whole = &text[..from + core.len()];
                    linked(&dressed(whole, &inner, from, setting), core, uri, setting)
                }
                None if joined > 1 => {
                    let mut inside = spans[at - joined..at].to_vec();
                    for s in &mut inside {
                        s.bold &= !span.bold;
                        s.italic &= !span.italic;
                    }
                    // The first inner span now has no emphasis. Nested
                    // phrases can only use the remaining mark.
                    let from = start + lead;
                    let content = dressed(&text[..from + core.len()], &inside, from, setting);
                    wrapped(
                        span,
                        Piece::Formatted(&content),
                        setting,
                        out.ends_with('*'),
                    )
                }
                None => {
                    let piece = wrapped(span, Piece::Printed(core), setting, false);
                    let clash = piece.starts_with(['*', '~', '`'])
                        && piece.chars().next() == out.chars().last();
                    if clash {
                        wrapped(span, Piece::Printed(core), setting, true)
                    } else {
                        piece
                    }
                }
            };
            // A literal exclamation mark pressed against an annotation
            // must not promote its destination to an image.
            if !setting.html() && piece.starts_with('[') && out.ends_with('!') {
                out.pop();
                out.push_str("\\!");
            }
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
                // Search and speech use only the label and its text emphasis.
                span.underline = false;
            }
        }
        return dressed(text, &labels, from, setting);
    }
    dressed(text, spans, from, setting)
}

// In a printed API index a monospace run can include the comma
// separating an identifier from its page number. Do not make that
// separator part of the name a reader copies from the code span.
pub(crate) fn index_labels<'a>(
    elements: impl Iterator<Item = (usize, &'a Element)>,
) -> std::collections::HashMap<usize, String> {
    fn label(e: &Element) -> Option<(&str, &str, &str)> {
        if e.role != Role::Paragraph
            || e.origin != Origin::Native
            || e.continues
            || e.source_figure.is_some()
        {
            return None;
        }
        let [span] = e.spans.as_slice() else {
            return None;
        };
        let (name, page) = e.text.split_once(", ")?;
        let (prefix, _) = name.split_once('.')?;
        if page.is_empty()
            || page.len() > 6
            || page.starts_with('0')
            || !page.bytes().all(|b| b.is_ascii_digit())
            || name.split('.').any(|s| {
                let mut b = s.bytes();
                !b.next()
                    .is_some_and(|v| v.is_ascii_alphabetic() || v == b'_')
                    || !b.all(|v| v.is_ascii_alphanumeric() || v == b'_')
            })
            // Editing the separator can leave the code span ending just
            // before it. A split or a replaced identifier is not evidence.
            || !(name.len()..=name.len() + 1).contains(&(span.end as usize))
            || span
                != &(Span {
                    code: true,
                    end: span.end,
                    ..Span::default()
                })
        {
            return None;
        }
        Some((prefix, name, page))
    }

    let mut labels = std::collections::HashMap::new();
    let mut last = None;
    for (index, e) in elements {
        let Some((prefix, name, folio)) = label(e) else {
            last = None;
            continue;
        };
        if let Some((page, previous, root, prior, number)) = last
            && e.page == page
            && root == prefix
            && name != prior
        {
            labels
                .entry(previous)
                .or_insert_with(|| format!("`{prior}`, {number}"));
            labels.insert(index, format!("`{name}`, {folio}"));
        }
        last = Some((e.page, index, prefix, name, folio));
    }
    labels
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
        return Setting::Prose.write(&text[from..]);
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
        return format!("**{}**", Setting::Prose.write(piece.trim()));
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
    if element.typewritten_prose() {
        let mut prose = element.spans.clone();
        for span in &mut prose {
            span.code = false;
        }
        return projected(text, &prose, from, setting, options);
    }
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
    // For linked legends, a display ordinal addresses the sorted row.
    // Preserve original cell indices when mapping back to the editor.
    let links = element.legend_owners().ok().flatten();
    let key = |c: &Cell| (c.row, if links.is_some() { c.col } else { 0 });
    let order = (!element.cells.is_sorted_by_key(key)).then(|| {
        let mut indices: Vec<_> = (0..element.cells.len()).collect();
        indices.sort_by_key(|&i| key(&element.cells[i]));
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
            let projected = links.as_ref().map_or(source, |v| v[source]);
            place(row, index, projected);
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
            out.push_str(&content(&element.cells[projected]));
            out.push_str(&format!("</{tag}>"));
        }
        out.push_str("</tr>\n");
    }
    out.push_str("</table>");
    out
}

fn table(element: &Element, options: RenderOptions, place: impl FnMut(u32, u32, usize)) -> String {
    if element.rows == 0 || element.cols == 0 {
        return prose_lines(Setting::Prose.write(&element.text), None);
    }
    let spanning = element.cells.iter().any(|c| c.rowspan > 1 || c.colspan > 1);
    let header_rows = element
        .cells
        .iter()
        .filter(|c| c.header)
        .map(|c| c.row + 1)
        .max()
        .unwrap_or(0);
    // A Markdown table can express grouped column headings by naming the whole
    // path. A body cell spanning rows or columns still needs the original HTML.
    let written = |cell: &Cell, text: &str, html: bool| {
        // Header status describes a cell's role. Only the recorded spans
        // determine which printed words receive inline emphasis.
        let setting = if html { Setting::Html } else { Setting::Cell };
        let spans = if options.styles { &cell.spans[..] } else { &[] };
        projected(text, spans, 0, setting, options)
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
    // Keep styling separate from a chart's numeric text. Consumers that
    // split pipe tables can otherwise read the emphasis marks as data.
    let styled_values = options.styles
        && !options.reading_edition
        && element.source_figure.is_some()
        && element
            .cells
            .iter()
            .any(|c| !c.header && !c.spans.is_empty() && c.text.contains(char::is_numeric));
    if !project_headers && (spanning || header_rows > 1 || styled_values) {
        return html_table(element, place, |cell| written(cell, &cell.text, true));
    }
    pipe_table(
        element,
        header_rows,
        project_headers,
        place,
        |cell, text| written(cell, text, false),
    )
}

// Share column projection and source placement. The caller knows whether
// a cell contains printed text or a prepared Studio fragment.
pub(crate) fn pipe_table(
    element: &Element,
    header_rows: u32,
    project_headers: bool,
    mut place: impl FnMut(u32, u32, usize),
    written: impl Fn(&Cell, &str) -> String,
) -> String {
    let (rows, cols) = (element.rows as usize, element.cols as usize);
    let collapsed = if project_headers {
        header_rows as usize - 1
    } else {
        0
    };
    // Pipe tables require a heading. Give it no source slot when the
    // document begins with a record. Keep every real row in the body.
    let blank_header = usize::from(header_rows == 0);
    let mut grid = vec![vec![String::new(); cols]; rows - collapsed + blank_header];
    let links = element.legend_owners().ok().flatten();
    for (source, cell) in element.cells.iter().enumerate() {
        let source = links.as_ref().map_or(source, |v| v[source]);
        let label_cell = &element.cells[source];
        if project_headers && cell.header {
            // Spans address the original UTF-8 bytes. Replace line feeds
            // one for one and collapse whitespace only after styling.
            let location = cell;
            let cell = label_cell;
            let flat;
            let text = if cell.text.contains('\n') {
                flat = cell.text.replace('\n', " ");
                &flat
            } else {
                &cell.text
            };
            let label = written(cell, text)
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            for (column, slot) in grid[0]
                .iter_mut()
                .enumerate()
                .skip(location.col as usize)
                .take(location.colspan as usize)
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
        let display_row = cell.row as usize - collapsed + blank_header;
        if let Some(slot) = grid
            .get_mut(display_row)
            .and_then(|r| r.get_mut(cell.col as usize))
        {
            place(display_row as u32, cell.col, source);
            if !slot.is_empty() {
                slot.push(' ');
            }
            slot.push_str(&written(label_cell, &label_cell.text));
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

// A blanket backslash on every printed operator makes worksheets and
// financial prose hard to edit. Try the literal spelling only in a closed
// block. Keep it only if both readers see identical events, including the
// entire text, break kinds, emphasis, links, math and HTML.
fn printed_punctuation(piece: &str) -> Option<String> {
    if piece.len() > 16_384 || !piece.contains('\\') || piece.contains(['`', '[', ']']) {
        return None;
    }
    let bytes = piece.as_bytes();
    let mut start = 0;
    let mut next = 0;
    let mut candidate = String::new();
    while let Some(at) = piece[next..].find('\\') {
        let i = next + at;
        let Some(&mark) = bytes.get(i + 1) else { break };
        // A doubled backslash belongs to the print. Do not revisit it as
        // an escape. Advance only over ASCII between character boundaries.
        next = i + if mark.is_ascii() { 2 } else { 1 };
        let comparison = matches!(mark, b'<' | b'>')
            && bytes
                .get(i + 2)
                .is_some_and(|b| b.is_ascii_digit() || matches!(b, b' ' | b'=' | b'\t'));
        if comparison || matches!(mark, b'_' | b'*' | b'~') {
            if start == 0 {
                candidate.reserve(piece.len());
            }
            candidate.push_str(&piece[start..i]);
            start = i + 1;
        }
    }
    if start == 0 {
        return None;
    }
    candidate.push_str(&piece[start..]);
    same_events(piece, &candidate).then_some(candidate)
}

fn same_events(a: &str, b: &str) -> bool {
    use pulldown_cmark::{Options, Parser, utils::TextMergeStream};
    [Options::empty(), crate::markdown_options()]
        .into_iter()
        .all(|dialect| {
            TextMergeStream::new(Parser::new_ext(a, dialect))
                .eq(TextMergeStream::new(Parser::new_ext(b, dialect)))
        })
}

// A Markdown ordered list numbers its children from just the first label.
// Use this syntax only when every printed ordinal will survive that rule.
fn decimal_prefix(text: &str) -> Option<(&str, u32)> {
    let (digits, rest) = text.split_once(". ")?;
    if digits.is_empty()
        || digits.len() > 9
        || digits.starts_with('0')
        || !digits.bytes().all(|c| c.is_ascii_digit())
        || rest.is_empty()
        || rest.starts_with(char::is_whitespace)
    {
        return None;
    }
    Some((&text[..digits.len() + 2], digits.parse().ok()?))
}

fn omitted_picture(e: &Element, options: RenderOptions) -> bool {
    e.role == Role::Picture
        && e.text.trim().is_empty()
        && if options.reading_edition {
            e.image_asset.is_none()
        } else {
            !options.pictures
        }
}

fn ordered_series(sequence: &[&Element], options: RenderOptions) -> bool {
    let mut prior: Option<u32> = None;
    let mut paired = false;
    for e in sequence {
        if e.role == Role::Hidden
            || (e.role.furniture() && !options.furniture)
            || omitted_picture(e, options)
        {
            continue;
        }
        if e.role != Role::ListItem || (options.page_markers && e.page != sequence[0].page) {
            break;
        }
        let Some((label, n)) = decimal_prefix(&e.text) else {
            return false;
        };
        if e.level.unwrap_or(1) != 1
            || e.continues
            || (options.styles
                && e.spans
                    .iter()
                    .any(|s| s.start < label.len() as u32 && s.end > 0))
        {
            return false;
        }
        if let Some(last) = prior {
            if n != last + 1 {
                return false;
            }
            paired = true;
        }
        prior = Some(n);
    }
    paired
}

fn list_body(element: &Element, body: String, indent: &str, ordered: bool) -> String {
    // Keep styled labels, form choices, leading zeros and closing parentheses
    // inside the item. A child line must clear the entire marker width.
    if ordered
        && indent.is_empty()
        && let Some((label, _)) = decimal_prefix(&element.text)
        && let Some(rest) = body.strip_prefix(label)
        && !rest.trim().is_empty()
    {
        let pad = " ".repeat(label.len() - 2);
        return format!("{label}{}", prose_lines(rest.to_owned(), Some(&pad)));
    }
    format!("{indent}- {}", prose_lines(body, Some(indent)))
}

// A paragraph can begin with the end of a sentence on the preceding
// page. CommonMark consumes a year and period there as a list marker.
// Escape only the punctuation. Real list items have their own emitter.
fn prose_marker(text: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    let first = *bytes.first()?;
    let followed_by_space = |at| matches!(bytes.get(at), None | Some(b' ' | b'\t'));
    if matches!(first, b'-' | b'+' | b'*') && followed_by_space(1) {
        return Some(0);
    }
    if first == b'#' {
        let count = bytes.iter().take(7).take_while(|&&c| c == b'#').count();
        if count <= 6 && followed_by_space(count) {
            return Some(0);
        }
    }
    if first.is_ascii_digit() {
        let n = bytes
            .iter()
            .take(10)
            .take_while(|b| b.is_ascii_digit())
            .count();
        if n < 10 && matches!(bytes.get(n), Some(b'.' | b')')) && followed_by_space(n + 1) {
            return Some(n);
        }
    }
    // A single dash or equals sign can underline a setext heading
    // even after a Markdown hard break.
    ((first == b'-' && bytes.iter().all(|b| matches!(b, b'-' | b' ' | b'\t')))
        || (first == b'=' && text.trim_end().bytes().all(|b| b == b'=')))
    .then_some(0)
}

fn prose_lines(piece: String, list_indent: Option<&str>) -> String {
    if !piece.contains('\n') && prose_marker(piece.trim_start()).is_none() {
        return piece;
    }
    let mut out = String::with_capacity(piece.len());
    for (i, line) in piece.split('\n').enumerate() {
        if i != 0 {
            out.push_str("  \n");
            if let Some(indent) = list_indent {
                out.push_str(indent);
                out.push_str("  ");
            }
        }
        let text = line.trim_start();
        if let Some(at) = prose_marker(text) {
            let (left, right) = line.split_at(line.len() - text.len() + at);
            out.push_str(left);
            out.push('\\');
            out.push_str(right);
        } else {
            out.push_str(line);
        }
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
    record: impl FnMut(std::ops::Range<usize>, &Element),
    tables: Option<&mut Vec<TableProjection>>,
) -> String {
    render(document, options, &[], record, tables)
}

/// Retain the printed break glyph when a visible header or footer interrupts
/// a continued word. Pass the original pages used to reconstruct this document.
pub fn markdown_with_pages(
    document: &Document,
    options: RenderOptions,
    pages: &[PageInput],
) -> String {
    render(document, options, pages, |_, _| {}, None)
}

fn removed_hyphen(element: &Element, pages: &[PageInput]) -> Option<char> {
    let page = pages.get(element.page.checked_sub(1)? as usize)?;
    if page.number != element.page || ends_with_break_hyphen(&element.text) {
        return None;
    }
    let word = page.words.get(*element.words.last()? as usize)?;
    if !ends_with_break_hyphen(&word.text) {
        return None;
    }
    let glyph = word.text.chars().next_back()?;
    let stem = word.text.strip_suffix(glyph)?;
    element.text.ends_with(stem).then_some(glyph)
}

fn render(
    document: &Document,
    options: RenderOptions,
    pages: &[PageInput],
    mut record: impl FnMut(std::ops::Range<usize>, &Element),
    mut tables: Option<&mut Vec<TableProjection>>,
) -> String {
    let mut out = String::new();
    let mut page = 0;
    let mut before: Option<&Element> = None;
    let mut brackets = citations::Brackets::default();
    let mut deferred = Vec::new();
    let first_table = tables.as_deref().map_or(0, Vec::len);
    let mut skip_until = 0usize;
    let mut nest: Vec<u8> = Vec::new();
    let mut ordered = false;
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
    // Retain the source document for layout export and accounting.
    // Stitch tables, compare headers and render using the same projection.
    let projected: Vec<_> = sequence
        .iter()
        .enumerate()
        .filter(|(_, e)| e.has_overprint())
        .map(|(i, e)| {
            let mut shown = (**e).clone();
            shown.project_overprints();
            (i, shown)
        })
        .collect();
    for (i, shown) in &projected {
        sequence[*i] = shown;
    }
    let mut labels = if options.styles {
        index_labels(sequence.iter().copied().enumerate())
    } else {
        Default::default()
    };
    for (index, &element) in sequence.iter().enumerate() {
        if index < skip_until
            || omitted_picture(element, options)
            || element.role == Role::Hidden
            || (element.role.furniture() && !options.furniture)
        {
            continue;
        }
        // Stitch a table that continues over following pages into one.
        let mut stitched: Option<Element> = None;
        let mut joined = Vec::new();
        let mut repeated_cells = std::collections::BTreeMap::<usize, Vec<(u32, u32)>>::new();
        if element.role == Role::Table
            && element.continues
            && !options.page_markers
            && element.source_figure.is_none()
        {
            let mut whole = element.clone();
            let headers = |e: &Element| {
                e.cells
                    .iter()
                    .filter(|c| c.row == 0 || c.header)
                    .map(|c| (c.row, c.col, c.rowspan, c.colspan, c.text.clone()))
                    .collect::<Vec<_>>()
            };
            // Equal labels can carry different redlines or destinations.
            // Such a row is still a header, never the next body record.
            fn header_styles(e: &Element) -> impl Iterator<Item = &[Span]> {
                e.cells
                    .iter()
                    .filter(|c| c.header)
                    .map(|c| c.spans.as_slice())
            }
            let header = headers(element);
            let header_rows = header.iter().map(|c| c.0 + 1).max().unwrap_or(1);
            let mut last = element;
            let mut cursor = index + 1;
            while last.continues && cursor < sequence.len() {
                let next = sequence[cursor];
                cursor += 1;
                if next.role.furniture() {
                    if options.furniture {
                        break;
                    }
                    continue;
                }
                if next.role != Role::Table
                    || next.cols != whole.cols
                    || next.source_figure.is_some()
                {
                    break;
                }
                let repeated = headers(next);
                if repeated != header
                    && (header_rows > 1
                        || repeated.iter().any(|c| c.0 > 0)
                        || reconstruct::incompatible_periods(element, next))
                {
                    break;
                }
                if repeated == header
                    && !(reconstruct::supported_header(element)
                        && reconstruct::supported_header(next))
                {
                    break;
                }
                if repeated == header
                    && options.styles
                    && !header_styles(element).eq(header_styles(next))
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
        let text = element.text.as_str();
        let body = |from: usize| styled(element, from, options);
        let mut slots = Vec::new();
        // Reconstruction links body text across omitted furniture. Printed
        // page numbers and running heads need their own paragraph and marker.
        let previous =
            before.filter(|e| e.continues && e.role != Role::Table && !element.role.furniture());
        // An unindented page comment closes every open list container.
        // Four stale spaces after it would turn a child item into code.
        if options.page_markers && element.page != page && previous.is_none() {
            nest.clear();
        }
        if element.role == Role::ListItem {
            if nest.is_empty() {
                ordered = previous.is_none() && ordered_series(&sequence[index..], options);
            }
            let level = element.level.unwrap_or(1);
            while nest.last().is_some_and(|open| *open >= level) {
                nest.pop();
            }
            nest.push(level);
        } else {
            nest.clear();
        }
        let indent = "  ".repeat(nest.len().saturating_sub(1));
        let piece = match element.role {
            Role::Title => format!("# {}", body(0).trim()),
            Role::Heading => format!(
                "{} {}",
                "#".repeat(element.level.unwrap_or(1).clamp(1, 6) as usize),
                body(0).trim()
            ),
            Role::ListItem => {
                // Keep labels and checkboxes in the styled run. A
                // replacement Markdown bullet consumes only a known bullet.
                // A square, circle, check or private glyph may be an answer.
                let from = if text
                    .starts_with(['•', '‣', '⁃', '*', '·', '➢', '►', '▶', '❖', '➤', '-'])
                {
                    list_marker(text).unwrap_or(0)
                } else {
                    0
                };
                list_body(element, body(from), &indent, ordered)
            }
            Role::Code => code_block(element, options.styles),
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
                if !text.trim().is_empty() {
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
            Role::Paragraph if previous.is_none() => {
                labels.remove(&index).unwrap_or_else(|| body(0))
            }
            _ => body(0),
        };
        let mut piece = match element.role {
            Role::Paragraph | Role::Caption => prose_lines(piece, None),
            _ => piece,
        };
        if element.continues
            && piece.ends_with('!')
            && matches!(element.role, Role::Paragraph | Role::ListItem)
        {
            // A later link can touch this byte across a tight page join.
            // Escape it before recording this block's output interval.
            piece.insert(piece.len() - 1, '\\');
        }
        if let Some(left) = previous {
            if continuation_space(left, element) {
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
        // The previous block ends before the comment. Skipped pictures do
        // not consume a page marker. Keep comments out of source ranges.
        if options.page_markers && element.page != page {
            page = element.page;
            if previous.is_none() {
                out.push_str(&format!("<!-- page {page} -->\n\n"));
            }
        }
        // Adjacent hard breaks and continued paragraphs can match
        // delimiters outside this block. Preserve their original escapes.
        let closed = previous.is_none()
            && !element.continues
            && !element.stacked
            && matches!(
                element.role,
                Role::Title | Role::Heading | Role::Paragraph | Role::ListItem | Role::Caption
            )
            && (element.role != Role::Paragraph
                || !sequence.get(index + 1).is_some_and(|e| {
                    e.stacked
                        || e.role == Role::Hidden
                        || e.role == Role::Picture
                        || e.role.furniture()
                }));
        let literal = if closed {
            printed_punctuation(&piece)
        } else {
            None
        };
        let piece = literal.as_deref().unwrap_or(&piece);
        let start = out.len();
        if closed {
            brackets.observe(start, piece);
        }
        out.push_str(piece);
        if element.tight
            && element.continues
            && options.furniture
            && sequence[index + 1..]
                .iter()
                .find(|e| e.role != Role::Hidden)
                .is_some_and(|e| e.role.furniture())
            && let Some(glyph) = removed_hyphen(element, pages)
        {
            out.push(glyph);
        }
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
                if brackets.pending() {
                    deferred.push((start..out.len(), source));
                } else {
                    record(start..out.len(), source);
                }
            }
        }
        before = Some(sequence[index]);
    }
    out.push('\n');
    brackets.finish(&mut out);
    if brackets.pending()
        && let Some(index) = tables
    {
        for table in &mut index[first_table..] {
            table.range = brackets.translated(table.range.clone());
        }
    }
    for (range, source) in deferred {
        record(brackets.translated(range), source);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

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
