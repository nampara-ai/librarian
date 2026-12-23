//! Literal search over a current Studio projection, never the PDF or raw words.
use super::{Block, Layer, Role, SourceMap};
use serde::Serialize;

pub const MAX_QUERY_BYTES: usize = 1024;
pub const MAX_HITS: usize = 200;

#[derive(Debug, Clone, Copy)]
pub struct SearchOptions {
    /// One-based physical page, or all pages.
    pub page: Option<u32>,
    /// Include hidden roles and non-reading layers, but not removed blocks.
    pub include_hidden: bool,
    /// Include removed blocks regardless of their former visibility.
    pub include_removed: bool,
    pub offset: usize,
    /// Clamped to MAX_HITS. Zero requests only the count.
    pub limit: usize,
}

impl Default for SearchOptions {
    fn default() -> Self {
        Self {
            page: None,
            include_hidden: false,
            include_removed: false,
            offset: 0,
            limit: 50,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct SearchResults {
    pub source_blake3: String,
    pub total: usize,
    pub offset: usize,
    pub limit: usize,
    pub hits: Vec<SearchHit>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SearchHit {
    pub block_id: String,
    pub page: u32,
    pub role: Role,
    pub layer: Layer,
    pub removed: bool,
    /// Zero-based top-left cell address, absent for block text.
    pub row: Option<u32>,
    pub col: Option<u32>,
    /// Half-open UTF-8 byte range in the current cell.text or element.text.
    pub start: usize,
    pub end: usize,
    pub snippet: String,
}

/// Count non-overlapping matches in block order, then row/column order.
/// Matches never cross fields. Re-run after edits: source identity is not a revision.
pub fn search(
    map: &SourceMap,
    query: &str,
    options: SearchOptions,
) -> Result<SearchResults, &'static str> {
    let mut matcher = Matcher::new(query)?;
    if options
        .page
        .is_some_and(|n| n == 0 || n as usize > map.input.pages.len())
    {
        return Err("Choose a page in this document");
    }
    let mut results = SearchResults {
        source_blake3: map.source.blake3.clone(),
        total: 0,
        offset: options.offset,
        limit: options.limit.min(MAX_HITS),
        hits: Vec::new(),
    };
    for block in &map.blocks {
        let e = &block.element;
        if options.page.is_some_and(|page| page != e.page) {
            continue;
        }
        let include = if block.removed {
            options.include_removed
        } else {
            options.include_hidden || (block.visible() && e.role != Role::Hidden)
        };
        if !include {
            continue;
        }
        let mut scan = |text: &str, row, col| {
            matcher.scan(text, |start, end| {
                if results.total >= results.offset && results.hits.len() < results.limit {
                    results.hits.push(hit(block, text, row, col, start, end));
                }
                results.total += 1;
            });
        };
        if e.role == Role::Table && !e.cells.is_empty() {
            // The flattened text duplicates these cells and has unrelated offsets.
            if e.cells.is_sorted_by_key(|c| (c.row, c.col)) {
                for cell in &e.cells {
                    scan(&cell.text, Some(cell.row), Some(cell.col));
                }
            } else {
                let mut cells: Vec<_> = e.cells.iter().collect();
                cells.sort_by_key(|c| (c.row, c.col));
                for cell in cells {
                    scan(&cell.text, Some(cell.row), Some(cell.col));
                }
            }
        } else {
            scan(&e.text, None, None);
        }
    }
    Ok(results)
}

/// Query compiled once for a whole project, including in the terminal editor.
pub struct Matcher {
    needle: Vec<char>,
    prefix: Vec<usize>,
    starts: Vec<usize>,
}
impl Matcher {
    pub fn new(query: &str) -> Result<Self, &'static str> {
        if query.len() > MAX_QUERY_BYTES {
            return Err("Search query exceeds 1024 UTF-8 bytes");
        }
        let query = query.trim();
        if query.is_empty() {
            return Err("Enter a nonblank search query");
        }
        let needle: Vec<_> = folded(query).map(|(_, c)| c).collect();
        // KMP failure links and a ring of original byte starts. Neither grows with
        // the field length or hit count, even for a long run of repeated prefixes.
        let mut prefix = vec![0; needle.len()];
        for i in 1..needle.len() {
            prefix[i] = advance(&needle, &prefix, prefix[i - 1], needle[i]);
        }
        let starts = vec![0; needle.len()];

        Ok(Self {
            needle,
            prefix,
            starts,
        })
    }
    /// Non-overlapping matches as byte ranges in the original field.
    pub fn scan(&mut self, text: &str, mut found: impl FnMut(usize, usize)) {
        let Self {
            needle,
            prefix,
            starts,
        } = self;
        let mut matched = 0;
        let mut next = 0;
        for ((start, end), c) in folded(text) {
            starts[next] = start;
            next += 1;
            if next == needle.len() {
                next = 0;
            }
            matched = advance(needle, prefix, matched, c);
            if matched == needle.len() {
                matched = 0;

                found(starts[next], end);
            }
        }
    }
}

fn advance(needle: &[char], prefix: &[usize], mut n: usize, c: char) -> usize {
    while n > 0 && needle[n] != c {
        n = prefix[n - 1];
    }
    n + usize::from(needle[n] == c)
}

// A query starts and ends with non-whitespace, so only the first scalar in
// each whitespace run needs emitting. Interior gaps remain in the byte range.
fn folded(text: &str) -> impl Iterator<Item = ((usize, usize), char)> + '_ {
    let mut space = false;
    text.char_indices()
        .filter_map(move |(i, c)| {
            let previous = space;
            space = c.is_whitespace();
            if space && previous {
                return None;
            }
            let range = (i, i + c.len_utf8());
            let c = match c {
                _ if space => ' ',
                'ς' => 'σ',
                _ => c,
            };
            Some((range, c))
        })
        .flat_map(|(range, c)| c.to_lowercase().map(move |lower| (range, lower)))
}

fn hit(
    block: &Block,
    text: &str,
    row: Option<u32>,
    col: Option<u32>,
    start: usize,
    end: usize,
) -> SearchHit {
    let left = text[..start]
        .char_indices()
        .rev()
        .nth(39)
        .map_or(0, |p| p.0);
    let right = text[end..]
        .char_indices()
        .nth(40)
        .map_or(text.len(), |p| end + p.0);
    let mut snippet = String::new();
    let mut space = false;
    let mut length = 0;
    for c in text[left..right].chars() {
        if c.is_whitespace() || c.is_control() {
            space = !snippet.is_empty();
            continue;
        }
        if length + usize::from(space) >= 159 {
            snippet.push('…');
            break;
        }
        if space {
            snippet.push(' ');
            length += 1;
            space = false;
        }
        snippet.push(c);
        length += 1;
    }
    SearchHit {
        block_id: block.element.id.clone(),
        page: block.element.page,
        role: block.element.role,
        layer: block.layer,
        removed: block.removed,
        row,
        col,
        start,
        end,
        snippet,
    }
}
