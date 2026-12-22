use super::{CellMatch, Library, Source, asset_path, folded, matches_literal};
use crate::export::{FileVersion, file_version};
use anyhow::{Context, Result, ensure};
use librarian_core::layout::{Cell, Role, TableProjection};
use serde::{Deserialize, Serialize};
use std::{cell::RefCell, collections::BTreeSet, fs::File, sync::Arc};

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct DisplayCell {
    pub line: usize,
    pub row: u32,
    pub column: u32,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Resolution {
    Exact,
    Combined,
    Candidates,
    Unavailable,
}

#[derive(Deserialize)]
struct SourceLayout {
    schema: String,
    document: TableDocument,
    #[serde(default)]
    source_document: Option<String>,
    #[serde(default)]
    tables: Vec<TableProjection>,
}

#[derive(Deserialize)]
struct TableDocument {
    elements: Vec<TableElement>,
}

#[derive(Deserialize)]
struct TableElement {
    id: String,
    page: u32,
    #[serde(default)]
    text: String,
    order: u32,
    #[serde(default)]
    rows: u32,
    #[serde(default)]
    cols: u32,
    #[serde(default)]
    cells: Vec<Cell>,
}

impl TableElement {
    fn hit(&self, index: usize, unit: &'static str, asset: &str) -> Result<CellMatch> {
        let c = self.cells.get(index).context("Missing original cell")?;
        ensure!(
            c.rowspan > 0
                && c.colspan > 0
                && c.row.checked_add(c.rowspan).is_some_and(|n| n <= self.rows)
                && c.col.checked_add(c.colspan).is_some_and(|n| n <= self.cols),
            "Invalid table span"
        );
        Ok(CellMatch {
            page: self.page,
            element: self.id.clone(),
            row: c.row,
            column: c.col,
            rowspan: c.rowspan,
            colspan: c.colspan,
            text: c.text.clone(),
            region: Some(c.bbox),
            region_unit: Some(unit),
            layout_asset: Some(asset.to_owned()),
            observation: None,
            record: None,
        })
    }
}

struct Cached {
    asset: String,
    version: FileVersion,
    layout: Arc<SourceLayout>,
}

#[derive(Default)]
pub(crate) struct Tables(RefCell<Option<Cached>>);

impl SourceLayout {
    fn check_document(&self, document: &str) -> Result<()> {
        ensure!(
            self.source_document
                .as_deref()
                .is_none_or(|id| id == document),
            "This layout belongs to a different document"
        );
        Ok(())
    }

    fn compact(&mut self) -> usize {
        let mut bytes = self.tables.capacity() * size_of::<TableProjection>()
            + self.document.elements.capacity() * size_of::<TableElement>();
        for table in &self.tables {
            bytes += table.slots.capacity() * size_of::<librarian_core::layout::CellSlot>();
        }
        for el in &mut self.document.elements {
            bytes +=
                el.id.capacity() + el.text.capacity() + el.cells.capacity() * size_of::<Cell>();
            for cell in &mut el.cells {
                cell.words = Vec::new();
                bytes += cell.text.capacity();
            }
        }
        bytes
    }
}

fn load(library: &Library, asset: &str, document: &str) -> Result<Arc<SourceLayout>> {
    let path = asset_path(library, asset)?;
    let mut file = File::open(path)?;
    let version = file_version(&mut file)?;
    let mut cache = library.tables.0.borrow_mut();
    if let Some(cached) = cache.as_ref()
        && cached.asset == asset
        && cached.version == version
    {
        cached.layout.check_document(document)?;
        return Ok(Arc::clone(&cached.layout));
    }
    *cache = None;
    let (mut layout, digest): (SourceLayout, _) = crate::export::read_hashed_json(&mut file)?;
    let stem = asset.strip_suffix(".json").context("Invalid layout name")?;
    let name = stem.split_once('-').map_or(stem, |(d, _)| d);
    ensure!(
        digest.to_hex().as_str() == name && version == file_version(&mut file)?,
        "The retained layout has changed"
    );
    ensure!(
        layout.schema == "librarian-source-layout-v1",
        "Unknown layout format"
    );
    layout.check_document(document)?;
    let bytes = layout.compact();
    let layout = Arc::new(layout);
    if library.gui() && bytes <= 12 * 1024 * 1024 {
        *cache = Some(Cached {
            asset: asset.to_owned(),
            version,
            layout: Arc::clone(&layout),
        });
    }
    Ok(layout)
}

fn table_in_edition(s: &Source, markdown: &str, start: usize) -> bool {
    let Some(raw) = s.excerpt.as_deref().filter(|text| !text.is_empty()) else {
        return false;
    };
    let Some(tail) = markdown.get(start..).and_then(|m| m.strip_prefix(raw)) else {
        return false;
    };
    if !tail.is_empty() && !tail.starts_with('\n') {
        return false;
    }
    let address = &s.address;
    if address.edition_bytes.is_empty() {
        return address.pad_lines.is_none() && start == 0 && tail.trim().is_empty();
    }
    let mut at = start as u64;
    let end = at + raw.len() as u64;
    for &[a, b] in &address.edition_bytes {
        if b <= at {
            continue;
        }
        if a > at
            && !markdown
                .get(at as usize..a as usize)
                .is_some_and(|s| s.trim().is_empty())
        {
            return false;
        }
        at = b;
        if at >= end {
            return true;
        }
    }
    false
}

fn simple_legacy(element: &TableElement, table: &str, slot: DisplayCell) -> Option<usize> {
    let width = element.cols as usize;
    if width == 0
        || element.rows == 0
        || width.checked_mul(element.rows as usize)? != element.cells.len()
    {
        return None;
    }
    let mut rows = table.lines();
    let mut selected = None;
    for (i, row) in element.cells.chunks_exact(width).enumerate() {
        let mut expected = String::from("| ");
        for (j, c) in row.iter().enumerate() {
            if c.row as usize != i
                || c.col as usize != j
                || c.colspan != 1
                || c.rowspan != 1
                || (i > 0 && c.header)
            {
                return None;
            }
            if j > 0 {
                expected.push_str(" | ")
            }
            expected.push_str(&c.text.replace('|', "\\|").replace('\n', "<br>"));
            if c.row == slot.row && c.col == slot.column {
                selected = Some(i * width + j);
            }
        }
        expected.push_str(" |");
        if rows.next()? != expected {
            return None;
        }
        if i == 0 && rows.next()? != format!("|{}", " --- |".repeat(width)) {
            return None;
        }
    }
    if rows.next().is_some() {
        return None;
    }
    selected
}

pub(super) struct Query<'a> {
    pub document: &'a str,
    pub markdown: &'a str,
    pub sources: &'a mut [Source],
    pub unit: &'static str,
    pub needle: Option<&'a str>,
    pub slot: Option<DisplayCell>,
}

impl Query<'_> {
    pub fn resolve(
        &mut self,
        library: &Library,
        content: &librarian_core::corpus::Content,
        id: &str,
        line: Option<usize>,
    ) -> CellResult {
        if let Some(line) = line {
            return self
                .recorded(library, content, id, line)
                .unwrap_or_else(|e| {
                    (
                        vec![],
                        self.slot.map(|_| Resolution::Unavailable),
                        vec![format!("Cannot verify this table: {e}")],
                    )
                });
        }
        let mut candidates = Vec::new();
        let mut projected = Vec::new();
        let mut warnings = Vec::new();
        let needle = self.needle.map(folded).unwrap_or_default();
        let start = self.slot.and_then(|slot| {
            if slot.line == 0 {
                Some(0)
            } else {
                self.markdown
                    .match_indices('\n')
                    .nth(slot.line - 1)
                    .map(|(i, _)| i + 1)
            }
        });
        let relevant = |s: &&Source| s.address.role == Some(Role::Table);
        let assets: BTreeSet<_> = self
            .sources
            .iter()
            .filter(relevant)
            .filter_map(|s| s.address.layout_asset.as_ref().cloned())
            .collect();
        for source in self
            .sources
            .iter_mut()
            .filter(|s| s.joined_table && s.address.layout_asset.is_none())
        {
            source.excerpt = None;
            source.byte_basis = "joined_table";
        }
        for name in assets {
            let asset = name.as_str();
            let mut parts = std::collections::BTreeMap::new();
            let result = (|| -> Result<()> {
                let layout = load(library, asset, self.document)?;
                let sources = self
                    .sources
                    .iter()
                    .filter(relevant)
                    .filter(|s| s.address.layout_asset.as_deref() == Some(asset))
                    .collect::<Vec<_>>();
                let elements: BTreeSet<_> = sources
                    .iter()
                    .filter_map(|s| Some((s.address.page, s.address.element.as_deref()?)))
                    .collect();
                if let (Some(slot), Some(start)) = (self.slot, start) {
                    let contributing: BTreeSet<_> = sources
                        .iter()
                        .filter_map(|s| {
                            let e = &s.address;
                            Some((e.page, e.element.as_deref()?, e.start, e.end))
                        })
                        .collect();
                    let mut seen = BTreeSet::new();
                    for s in sources
                        .iter()
                        .filter(|s| table_in_edition(s, self.markdown, start))
                    {
                        let e = &s.address;
                        let range = e.start as usize..e.end as usize;
                        if !seen.insert((range.start, range.end)) {
                            continue;
                        }
                        if let Some(table) = layout.tables.iter().find(|t| t.range == range) {
                            for item in table
                                .slots
                                .iter()
                                .filter(|p| p.row == slot.row && p.column == slot.column)
                            {
                                let el = layout
                                    .document
                                    .elements
                                    .get(item.element as usize)
                                    .filter(|el| el.order == item.element)
                                    .context("Missing contributing table")?;
                                ensure!(
                                    contributing.contains(&(
                                        el.page,
                                        el.id.as_str(),
                                        e.start,
                                        e.end
                                    )),
                                    "The table is outside this passage"
                                );
                                projected.push(el.hit(item.cell as usize, self.unit, asset)?);
                            }
                        } else if layout.source_document.is_none()
                            && sources.len() == 1
                            && let Some(el) = layout
                                .document
                                .elements
                                .iter()
                                .find(|el| elements.contains(&(el.page, el.id.as_str())))
                            && let Some(index) =
                                simple_legacy(el, s.excerpt.as_deref().unwrap_or_default(), slot)
                        {
                            projected.push(el.hit(index, self.unit, asset)?);
                        }
                    }
                }
                if sources.iter().any(|s| s.joined_table) {
                    for el in &layout.document.elements {
                        if elements.contains(&(el.page, el.id.as_str())) {
                            ensure!(
                                parts
                                    .insert((el.page, el.id.clone()), el.text.clone())
                                    .is_none(),
                                "Ambiguous contributing table"
                            );
                        }
                    }
                }
                if projected.is_empty() && !needle.is_empty() {
                    for el in &layout.document.elements {
                        if !elements.contains(&(el.page, el.id.as_str())) {
                            continue;
                        }
                        for (index, c) in el.cells.iter().enumerate() {
                            if matches_literal(&c.text, &needle) {
                                candidates.push(el.hit(index, self.unit, asset)?);
                            }
                        }
                    }
                }
                Ok(())
            })();
            if let Err(error) = result {
                parts.clear();
                warnings.push(format!("Cannot inspect this table: {error}"))
            }
            for source in self
                .sources
                .iter_mut()
                .filter(|s| s.joined_table && s.address.layout_asset.as_deref() == Some(asset))
            {
                source.byte_basis = "joined_table";
                source.excerpt = source
                    .address
                    .element
                    .as_ref()
                    .and_then(|id| parts.get(&(source.address.page, id.clone())).cloned())
                    .filter(|t| !t.is_empty());
            }
        }
        if !projected.is_empty() && warnings.is_empty() {
            let status = if projected.len() == 1 {
                Resolution::Exact
            } else {
                Resolution::Combined
            };
            return (projected, Some(status), warnings);
        }
        let status = self.slot.map(|_| {
            if candidates.is_empty() {
                Resolution::Unavailable
            } else {
                Resolution::Candidates
            }
        });
        let status = status.or_else(|| (!candidates.is_empty()).then_some(Resolution::Candidates));
        (candidates, status, warnings)
    }
}

#[derive(Deserialize)]
struct TableObservation {
    blocks: Vec<librarian_core::corpus::Segment>,
    grid: Option<crate::extract::OriginalGrid>,
}

type CellResult = (Vec<CellMatch>, Option<Resolution>, Vec<String>);

impl Query<'_> {
    fn recorded(
        &self,
        library: &Library,
        content: &librarian_core::corpus::Content,
        id: &str,
        line: usize,
    ) -> Result<CellResult> {
        let [source] = &*self.sources else {
            anyhow::bail!("This edition does not identify a single table observation")
        };
        let address = &source.address;
        let ordinal = address.ordinal.context("No retained table observation")?;
        let raw: String = library.db.query_row(
            "SELECT payload FROM observations WHERE document=? AND ordinal=?",
            rusqlite::params![self.document, i64::try_from(ordinal)?],
            |r| r.get(0),
        )?;
        let obs: TableObservation = serde_json::from_str(&raw)?;
        let mut same = obs.blocks.iter().filter(|b| {
            b.id == id
                && b.evidence.iter().any(|e| {
                    e.observation == address.observation
                        && e.start == address.start
                        && e.end == address.end
                        && e.page == address.page
                })
        });
        let block = same
            .next()
            .context("This block no longer has its original table identity")?;
        ensure!(
            same.next().is_none(),
            "Multiple original blocks carry this table identity"
        );
        let librarian_core::corpus::Content::Table { cells, columns, .. } = &block.content else {
            anyhow::bail!("The observation did not retain a table")
        };
        let padding = |c: &librarian_core::corpus::Cell| {
            obs.grid.as_ref().is_some_and(|g| {
                c.row
                    .checked_mul(*columns)
                    .and_then(|v| v.checked_add(c.column))
                    .is_none_or(|p| g.padding.binary_search(&p).is_ok())
            })
        };
        let hit = |c: &librarian_core::corpus::Cell| CellMatch {
            page: address.page,
            element: block.id.clone(),
            observation: Some(ordinal),
            record: obs
                .grid
                .as_ref()
                .and_then(|g| g.first_record)
                .and_then(|r| r.checked_add(u64::from(c.row))),
            row: c.row,
            column: c.column,
            rowspan: c.row_span,
            colspan: c.column_span,
            text: c.text.clone(),
            region: None,
            region_unit: None,
            layout_asset: None,
        };
        if let Some(slot) = self.slot
            && slot.line == line
            && &block.content == content
        {
            let mut row: Vec<_> = cells.iter().filter(|c| c.row == slot.row).collect();
            row.sort_unstable_by_key(|c| c.column);
            if let Some(c) = row.get(slot.column as usize) {
                if padding(c) {
                    return Ok((vec![],Some(Resolution::Unavailable),vec!["This position fills a gap in a short row. The original has no cell here.".into()]));
                }
                if c.text.is_empty() && obs.grid.is_none() {
                    return Ok((
                        vec![],
                        Some(Resolution::Unavailable),
                        vec!["This older table did not distinguish empty fields from gaps.".into()],
                    ));
                }
                return Ok((vec![hit(c)], Some(Resolution::Exact), vec![]));
            }
        }
        let needle = self.needle.map(folded).unwrap_or_default();
        let mut matches = Vec::new();
        if !needle.is_empty() {
            matches.extend(
                cells
                    .iter()
                    .filter(|c| !padding(c) && matches_literal(&c.text, &needle))
                    .map(hit),
            );
        }
        let disposition = if matches.is_empty() {
            self.slot.map(|_| Resolution::Unavailable)
        } else {
            Some(Resolution::Candidates)
        };
        Ok((matches, disposition, vec![]))
    }
}
