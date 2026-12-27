//! Deterministic projections of the layout model.
use super::text::list_marker;
use super::*;

#[derive(Debug, Clone, Copy)]
pub struct RenderOptions {
    /// Include running headers, footers and page numbers.
    pub furniture: bool,
    /// Insert an HTML comment at each page boundary.
    pub page_markers: bool,
    /// Emit bold, italic, code and link markup inside text.
    pub styles: bool,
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

/// Apply inline spans to `text[from..]`. A span that covers the whole text
/// carries no information beyond the element's role and is dropped.
fn styled(element: &Element, from: usize, options: RenderOptions) -> String {
    let text = element.text.as_str();
    let spans = &element.spans;
    if !options.styles || spans.is_empty() {
        return text[from..].to_owned();
    }
    let whole = spans.len() == 1
        && spans[0].start as usize <= from
        && spans[0].end as usize >= text.len()
        && spans[0].link.is_none();
    if whole {
        return text[from..].to_owned();
    }
    let mut out = String::with_capacity(text.len() - from + spans.len() * 4);
    let mut cursor = from;
    for span in spans {
        let (start, end) = (
            (span.start as usize).max(from),
            (span.end as usize).min(text.len()),
        );
        if start >= end
            || start < cursor
            || !text.is_char_boundary(start)
            || !text.is_char_boundary(end)
        {
            continue;
        }
        out.push_str(&text[cursor..start]);
        let inner = &text[start..end];
        // Never promote a clipped range or source markup to HTML.
        if span.superscript
            && element.origin == Origin::Native
            && !span.code
            && span.link.is_none()
            && start > from
            && end == span.end as usize
            && inner.bytes().all(|b| b.is_ascii_digit())
        {
            out.push_str("<sup>");
            out.push_str(inner);
            out.push_str("</sup>");
            cursor = end;
            continue;
        }
        // Markers must hug the text they wrap.
        let trimmed = inner.trim_start();
        let core = trimmed.trim_end();
        let lead = inner.len() - trimmed.len();
        let trail = trimmed.len() - core.len();
        if core.is_empty() {
            out.push_str(inner);
            cursor = end;
            continue;
        }
        let mut piece = if span.code {
            format!("`{core}`")
        } else {
            match (span.bold, span.italic) {
                (true, true) => format!("***{core}***"),
                (true, false) => format!("**{core}**"),
                (false, true) => format!("*{core}*"),
                (false, false) => core.to_owned(),
            }
        };
        if let Some(uri) = &span.link {
            piece = format!("[{piece}]({uri})");
        }
        out.push_str(&inner[..lead]);
        out.push_str(&piece);
        out.push_str(&inner[inner.len() - trail..]);
        cursor = end;
    }
    out.push_str(&text[cursor..]);
    out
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
    for row in 0..element.rows {
        out.push_str("<tr>");
        for (index, (source, cell)) in element
            .cells
            .iter()
            .enumerate()
            .filter(|(_, c)| c.row == row)
            .enumerate()
        {
            place(row, index as u32, source);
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

pub(crate) fn table(
    element: &Element,
    reading_edition: bool,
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
    // A Markdown table can express grouped column headings by naming the whole
    // path. A body cell spanning rows or columns still needs the original HTML.
    let project_headers = reading_edition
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
        return html_table(element, place, |cell| {
            escape_html(&cell.text).replace('\n', "<br>")
        });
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
            slot.push_str(&cell.text.replace('|', "\\|").replace('\n', "<br>"));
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

/// Reader Markdown. Every body element appears exactly once, in reading order.
pub fn markdown(document: &Document, options: RenderOptions) -> String {
    markdown_with_sources(document, options, |_, _| {})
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
    let mut skip_until = 0usize;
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
            || (element.role.furniture() && !options.furniture)
        {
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
                if next.role.furniture() {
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
        let piece = match element.role {
            Role::Title => format!("# {}", text.trim()),
            Role::Heading => format!(
                "{} {}",
                "#".repeat(element.level.unwrap_or(1).clamp(1, 6) as usize),
                text.trim()
            ),
            Role::ListItem => match list_marker(text) {
                Some(marker) => {
                    let head = text[..marker].trim();
                    if head
                        .chars()
                        .next()
                        .is_some_and(|c| c.is_alphanumeric() || c == '(')
                    {
                        // Markdown renumbers "1." lists; keep the printed label.
                        format!("- {head} {}", body(marker))
                    } else {
                        format!("- {}", body(marker))
                    }
                }
                None => format!("- {}", body(0)),
            },
            Role::Code => format!("```\n{text}\n```"),
            Role::Table => table(
                element,
                options.reading_edition,
                |row, column, cell_index| {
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
                },
            ),
            Role::Picture => {
                let mut piece = String::new();
                if options.reading_edition {
                    if let Some(asset) = &element.image_asset {
                        piece = format!("![Illustration on page {}](assets/{asset})", element.page);
                    }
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
                // Labels inside a figure are worth reading; thumbnail-sized
                // type is not.
                let readable = element.font_size >= 0.55 * document.stats.body_font_size;
                if readable && !text.trim().is_empty() {
                    if !piece.is_empty() {
                        piece.push_str("\n\n");
                    }
                    piece.push_str(&text.replace('\n', "  \n"));
                }
                if piece.is_empty() {
                    continue;
                }
                piece
            }
            _ => body(0),
        };
        if joining {
            if !tight {
                out.push(' ');
            }
        } else {
            if !out.is_empty() {
                out.push_str("\n\n");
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
        joining = element.continues && element.role != Role::Table;
        tight = element.tight;
    }
    out.push('\n');
    out
}
