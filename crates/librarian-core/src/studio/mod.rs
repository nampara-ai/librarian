//! Editable, source-backed projections. The raw word map and original PDF
//! remain unchanged. Only the projected blocks participate in editing.
mod axes;
mod axis_legend;
mod cards;
pub mod clean;
mod column_charts;
mod columns;
pub mod compare;
mod contents;
mod covers;
mod disagreements;
mod display;
mod edit;
mod fields;
mod figures;
mod flow;
mod index;
mod initials;
pub mod lists;
mod margins;
pub mod navigation;
mod numbered;
mod openers;
mod origins;
mod outline;
mod posters;
mod project_art;
mod reading;
pub mod search;
mod sections;
mod signals;
mod spelling;
mod subheads;
pub mod table_art;
pub mod targets;
pub mod trace;
mod tracking;
mod variants;

use crate::layout::{
    Document, DocumentInput, Element, Evidence, Origin, PageInput, Rect, Role, Stats,
};
pub use edit::{
    Change, EditError, MAX_CHANGES, Patch, PatchFormat, TextEdit, digest, is_printed_mark,
};
pub use reading::{
    Edition, HyphenChange, JoinSide, LineJoin, ReadingRange, ReferenceCheck, editor_transcript,
    hyphen_changes, line_joins, markdown, markdown_filtered, markdown_with_cells, page_markdown,
    page_markdown_ranges, text_markdown,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
pub use signals::{Finding, FindingTarget, Reason};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema)]
pub enum Format {
    #[serde(rename = "librarian.blocks.v1")]
    V1,
}

/// Immutable source in the root of the project. No external paths are resolved.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct Source {
    pub name: String,
    pub bytes: u64,
    pub blake3: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PageKind {
    Native,
    Mixed,
    EmbeddedOcr,
    LocalOcr,
    ImageOnly,
    VectorOnly,
    Empty,
}

/// Counts cover source annotations, independently of reading-order edits.
/// Signature fields are included in fields. Nothing here validates a signature
/// or proves that a redaction has been applied.
#[derive(Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OverlayCounts {
    pub fields: usize,
    pub signatures: usize,
    pub annotations: usize,
    pub redactions: usize,
    pub complete: bool,
}

impl From<&crate::layout::Overlays> for OverlayCounts {
    fn from(overlays: &crate::layout::Overlays) -> Self {
        use crate::layout::OverlayKind;
        let mut counts = Self {
            complete: overlays.complete,
            ..Self::default()
        };
        for item in &overlays.items {
            if item.kind.is_field() {
                counts.fields += 1;
                counts.signatures += usize::from(item.kind == OverlayKind::Signature);
            } else {
                counts.annotations += 1;
                counts.redactions += usize::from(item.kind == OverlayKind::Redaction);
            }
        }
        counts
    }
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct Coverage {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overlays: Option<OverlayCounts>,
    pub page: u32,
    pub kind: PageKind,
    pub native: usize,
    pub embedded: usize,
    pub local: usize,
    pub excluded: usize,
    pub images: usize,
    pub unexamined_regions: usize,
    pub index: bool,
    #[serde(default)]
    pub contents: bool,
}

impl Coverage {
    fn classify(p: &PageInput, index: bool) -> Self {
        let (mut native, mut embedded, mut local, mut excluded) = (0, 0, 0, 0);
        for word in &p.words {
            if word.excluded.is_some() {
                excluded += 1;
            } else if word.origin == Origin::Ocr {
                local += 1;
            } else if word.hidden || word.origin == Origin::OcrLayer {
                embedded += 1;
            } else {
                native += 1;
            }
        }
        let kind = match (native > 0, embedded > 0, local > 0) {
            (false, false, false) if !p.images.is_empty() => PageKind::ImageOnly,
            (false, false, false)
                if p.rules.is_empty()
                    && p.drawings.is_empty()
                    && p.fills.is_empty()
                    && p.overlays
                        .as_ref()
                        .is_none_or(|v| v.items.is_empty() && v.complete) =>
            {
                PageKind::Empty
            }
            (false, false, false) => PageKind::VectorOnly,
            (false, true, false) => PageKind::EmbeddedOcr,
            (false, false, true) => PageKind::LocalOcr,
            (true, false, false) if p.raster_regions.is_empty() => PageKind::Native,
            _ => PageKind::Mixed,
        };
        let unexamined_regions = p
            .raster_regions
            .iter()
            .filter(|r| r.status == crate::layout::RasterStatus::Unread)
            .count();
        Self {
            page: p.number,
            kind,
            native,
            embedded,
            local,
            excluded,
            images: p.images.len(),
            unexamined_regions,
            index,
            contents: false,
            overlays: p.overlays.as_ref().map(OverlayCounts::from),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Layer {
    /// Main reading flow, including figures and captions.
    Content,
    /// Headers, footers and page numbers.
    Running,
    /// Page-size image under the text layer. Available for inspection.
    Background,
    /// Original pieces represented by another block, or excluded source words.
    Evidence,
    Index,
    Contents,
    Divider,
}

/// An editable projection. id and words are stable, even after a move.
/// Word and cell references index the original page, not the edited text.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct Block {
    #[serde(flatten)]
    pub element: Element,
    pub layer: Layer,
    /// Stable sibling ID of a caption detected alongside this picture.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caption_id: Option<String>,
    /// Slot consumed by a recovered list marker instead of the body text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub marker: Option<u32>,
    /// Destination box is element.bbox. Source crop stays put on move.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crop: Option<Rect>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub indent: Option<u8>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub removed: bool,
    /// Do not silently send a human revision back through OCR correction.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub edited: bool,
    /// Populated during journal replay. A continuation cannot silently point
    /// at a different paragraph after insertion, deletion or reordering.
    #[serde(skip)]
    pub(super) continuation: Option<String>,
    #[serde(skip)]
    source_position: flow::Position,
    /// Private replay state for original word ownership. This is never a
    /// second text field in the saved project or part of a model request.
    #[serde(skip)]
    origins: origins::Origins,
    /// Derived from the active journal only. Keep the original map and
    /// per-block edit digests compatible with older projects.
    #[serde(skip)]
    legacy_ink: bool,
    /// Journal evidence that an edited description still uses the automatic crop.
    /// Unknown after deserialization until replay, so edited crops default to strict.
    #[serde(skip)]
    automatic_crop: bool,
    /// Only an inherited description can be omitted beside its identical caption.
    #[serde(skip)]
    inherited_alt: bool,
    /// Placement changes only the destination. Reconstruct this from the source map and journal.
    #[serde(skip)]
    footprint: Footprint,
    /// First source reading per explicit cell edit. Membership survives equal-text edits.
    #[serde(skip)]
    original_cells: std::collections::BTreeMap<(u32, u32), origins::CellSource>,
    /// Original spans on the compact, whole-table text. Their byte offsets are
    /// valid again only when every cell has been restored by journal replay.
    #[serde(skip)]
    original_table_spans: Vec<crate::layout::Span>,
}

#[derive(Debug, Clone, Copy, Default)]
enum Footprint {
    #[default]
    InPlace,
    Fixed(Rect),
    Inserted,
}

impl Block {
    fn source_bbox(&self) -> Option<Rect> {
        match self.footprint {
            Footprint::InPlace => Some(self.element.bbox),
            Footprint::Fixed(rect) => Some(rect),
            Footprint::Inserted => None,
        }
    }

    // A journal tracks individual edits. Without that history, treat all
    // cells in an edited table as potentially replaced.
    pub(crate) fn cell_replaced(&self, c: &crate::layout::Cell) -> bool {
        self.edited
            && (self.original_cells.is_empty() || self.original_cells.contains_key(&(c.row, c.col)))
    }

    // Retyping the source reading does not resolve a disputed amount.
    // Keep the edit in the journal, including any style changes. Without
    // the original text we cannot infer which cells still use the source.
    pub(crate) fn uses_cell_reading(&self, cell: &crate::layout::Cell) -> bool {
        !self.edited
            || (!self.original_cells.is_empty()
                && self.source_reading(cell).trim() == cell.text.trim())
    }

    /// A description or placement edit does not turn a detected figure into
    /// a manual crop. Never trim a source rectangle chosen by the operator.
    pub fn uses_automatic_crop(&self) -> bool {
        self.element.role == Role::Picture
            && self.element.image_asset.is_none()
            && self.crop.is_some()
            && (!self.edited || self.automatic_crop)
    }

    /// Source word slots claimed by the text, table cells or a separate
    /// list marker. The same slot can occur in both a cell and the block.
    pub fn source_slots(&self) -> impl Iterator<Item = u32> + '_ {
        self.element
            .words
            .iter()
            .copied()
            .chain(
                self.element
                    .cells
                    .iter()
                    .flat_map(|cell| cell.words.iter().copied()),
            )
            .chain(self.marker)
    }

    /// A changed value invalidates only its own reading. Returning to
    /// the original text makes that source available for checking again.
    /// A table also has
    /// aggregate word claims, which cannot locate the changed cell.
    pub fn unedited_source_slots(&self) -> impl Iterator<Item = u32> + '_ {
        let whole = (!self.edited).then(|| self.source_slots());
        let retained = (self.edited && self.element.role == Role::Table).then(|| {
            self.element
                .cells
                .iter()
                .filter(|c| self.uses_cell_reading(c))
                .flat_map(|c| c.words.iter().copied())
        });
        whole
            .into_iter()
            .flatten()
            .chain(retained.into_iter().flatten())
    }

    pub fn visible(&self) -> bool {
        !self.removed
            && matches!(
                self.layer,
                Layer::Content | Layer::Index | Layer::Contents | Layer::Divider
            )
    }

    /// This block descends from a marked text or cell edit for which
    /// the active history has no exact selected byte ranges.
    pub fn has_legacy_ink(&self) -> bool {
        self.legacy_ink || self.original_cells.values().any(|c| c.legacy_ink)
    }

    /// Offer restoration only on tables with a complete, unambiguous grid.
    pub fn can_restore_cells(&self) -> bool {
        self.visible()
            && self.edited
            && self.element.role == Role::Table
            && !self.original_cells.is_empty()
            && reading::valid_grid(&self.element)
            && table_art::grid_text_matches(&self.element)
    }

    /// Only a live cell with a recorded first edit can offer restoration.
    pub fn original_cell(&self, row: u32, col: u32) -> Option<(&str, &[crate::layout::Span])> {
        if !self.can_restore_cells() {
            return None;
        }
        self.original_cells
            .get(&(row, col))
            .map(|v| (v.text.as_str(), v.spans.as_slice()))
    }

    fn new(element: Element, layer: Layer) -> Self {
        let crop = (element.role == Role::Picture).then_some(element.bbox);
        Self {
            element,
            layer,
            crop,
            caption_id: None,
            marker: None,
            indent: None,
            removed: false,
            edited: false,
            continuation: None,
            source_position: Default::default(),
            automatic_crop: false,
            inherited_alt: false,
            footprint: Footprint::InPlace,
            origins: Default::default(),
            legacy_ink: false,
            original_cells: Default::default(),
            original_table_spans: Vec::new(),
        }
    }
}

/// An explicit Tesseract language selection. This value travels with
/// copyable reader settings. It never names an executable or data directory.
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(try_from = "String", into = "String")]
#[schemars(with = "String")]
pub struct TesseractLanguages([u8; 64]);

impl TesseractLanguages {
    pub fn as_str(&self) -> &str {
        // Construction accepts only ASCII names. Padding is private.
        std::str::from_utf8(&self.0)
            .expect("ASCII language tags")
            .trim_end_matches('\0')
    }
}

impl std::fmt::Debug for TesseractLanguages {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl std::str::FromStr for TesseractLanguages {
    type Err = &'static str;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let mut buf = [0; 64];
        let mut seen = Vec::new();
        if value.len() > buf.len() {
            return Err("Use at most 64 bytes of language names");
        }
        for name in value.split('+') {
            let pack = name.strip_prefix("script/").unwrap_or(name);
            if !pack
                .as_bytes()
                .first()
                .is_some_and(u8::is_ascii_alphanumeric)
                || !pack
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
                || seen.contains(&name)
            {
                return Err(
                    "Choose distinct installed Tesseract language names such as eng or mar+eng",
                );
            }
            seen.push(name);
        }
        buf[..value.len()].copy_from_slice(value.as_bytes());
        Ok(Self(buf))
    }
}

impl TryFrom<String> for TesseractLanguages {
    type Error = &'static str;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        value.parse()
    }
}

impl From<TesseractLanguages> for String {
    fn from(value: TesseractLanguages) -> String {
        value.as_str().to_owned()
    }
}

/// Last page or region reader used in a successful import or reread.
/// A page may retain earlier words. This does not attribute each word to that reader.
/// Index initials have independent evidence and never change this setting.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema)]
pub struct PageReader {
    pub page: u32,
    pub reader: OpticalReader,
    /// Explicit installed packs in request order. Never used to launch a reader.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub languages: Option<TesseractLanguages>,
}

/// Names describe the resolved reader even on a machine without that engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum OpticalReader {
    Paddle,
    Tesseract,
    Vision,
    VisionFast,
    VisionDetect,
}

/// Array order is reading order. Dimensions and rectangles use points from
/// the displayed top-left. Page numbers are one-based. Font, word and cell
/// references are zero-based. Stats describe the underlying extraction.
#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct SourceMap {
    pub schema: Format,
    pub source: Source,
    pub input: DocumentInput,
    pub coverage: Vec<Coverage>,
    /// Sparse, unique, ascending PDF pages. Absence means no reader was recorded.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub page_readers: Vec<PageReader>,
    /// Original parser routing, including unexamined raster placements.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub routing: Vec<crate::layout::Route>,
    pub stats: Stats,
    pub blocks: Vec<Block>,
    pub findings: Vec<Finding>,
}

pub(crate) fn piece(id: String, page: u32, role: Role, bbox: Rect, text: String) -> Element {
    Element {
        id,
        page,
        role,
        text,
        bbox,
        source_figure: None,
        image_asset: None,
        display: false,
        level: None,
        order: 0,
        font_size: 0.,
        bold: false,
        spans: vec![],
        cells: vec![],
        rows: 0,
        cols: 0,
        continues: false,
        tight: false,
        stacked: false,
        origin: Origin::Native,
        evidence: Evidence::Layout,
        confidence: 1.,
        words: vec![],
    }
}

// Use the first center as the row anchor so a chain of overlapping boxes
// cannot bridge two lines.
fn visual_rows(p: &PageInput, mut ids: Vec<u32>) -> Vec<Vec<u32>> {
    let rect = |i: u32| p.words[i as usize].bbox;
    ids.sort_by(|&a, &b| rect(a).cy().total_cmp(&rect(b).cy()));
    let mut lines: Vec<Vec<u32>> = Vec::new();
    for id in ids {
        if let Some(line) = lines.last_mut() {
            let first = rect(line[0]);
            if rect(id).cy() - first.cy() <= 0.55 * first.h.max(rect(id).h) {
                line.push(id);
                continue;
            }
        }
        lines.push(vec![id]);
    }
    for line in &mut lines {
        line.sort_by(|&a, &b| rect(a).x.total_cmp(&rect(b).x));
    }
    lines
}

fn from_words(page: &PageInput, id: String, role: Role, words: Vec<u32>) -> Element {
    let source = |&i: &u32| &page.words[i as usize];
    let bbox = words
        .iter()
        .map(|i| source(i).bbox)
        .reduce(|a, b| a.union(&b))
        .unwrap_or_default();
    let text = words
        .iter()
        .map(|i| source(i).text.trim())
        .collect::<Vec<_>>()
        .join(" ");
    let mut e = piece(id, page.number, role, bbox, text);
    if let Some(w) = words.first().map(source) {
        e.origin = if w.hidden && w.origin == Origin::Native {
            Origin::OcrLayer
        } else {
            w.origin
        };
        e.font_size = w.size;
        e.confidence = words
            .iter()
            .map(|i| source(i).confidence)
            .fold(1., f32::min);
    }
    e.words = words;
    e
}

/// Project a parser result without rewriting source words or reducing them
/// to a flat transcript. Raw parser accounting is checked before this pass.
pub fn project(source: Source, input: DocumentInput, document: Document) -> SourceMap {
    let convention = figures::convention(&input);
    let headings = outline::infer(&input, &document);
    let margins = margins::detect(&input, &document);
    // The parser decides which invisible words are a scan's OCR layer. The
    // directory readers must not reopen the words it kept out of the flow.
    let mut hidden: Vec<Vec<bool>> = input
        .pages
        .iter()
        .map(|p| vec![false; p.words.len()])
        .collect();
    for e in document.elements.iter().filter(|e| e.role == Role::Hidden) {
        for &i in &e.words {
            hidden[e.page as usize - 1][i as usize] = true;
        }
    }
    let mut contents = contents::collect(&input, &hidden);
    let index_titles: Vec<bool> = input
        .pages
        .iter()
        .zip(&hidden)
        .map(|(p, mask)| index::titled(p, mask))
        .collect();
    let mut anchored = std::collections::BTreeSet::new();
    let mut pages = vec![Vec::new(); input.pages.len()];
    for mut element in document.elements {
        element.project_overprints();
        if element.role != Role::Hidden
            && let Some(&role) = margins.get(&element.order)
        {
            element.role = role;
            element.level = None;
        }
        pages[element.page as usize - 1].push(element);
    }
    let mut blocks = Vec::new();
    let mut coverage = Vec::new();
    for ((page, elements), hidden) in input.pages.iter().zip(pages).zip(&hidden) {
        let toc = contents.remove(&page.number);
        // An index projection takes ownership of the whole page. Numbers
        // and cross-references in a ruled question/answer grid can look like
        // locators. Keep the printed rows together instead of reading down
        // the questions first, then down a separate column of answers.
        let ruled = elements.iter().any(|e| {
            e.role == Role::Table
                && e.evidence == Evidence::Ruling
                && e.rows >= 2
                && e.cols >= 2
                && reading::valid_grid(e)
        });
        let index = if toc.is_none() && !ruled {
            let n = page.number as usize - 1;
            let nearby =
                index_titles[n.saturating_sub(1)..(n + 2).min(index_titles.len())].contains(&true);
            index::index_page(page, hidden, nearby)
        } else {
            None
        };
        let directory = match (&toc, &index) {
            (Some(_), _) => Some(Layer::Contents),
            (_, Some(_)) => Some(Layer::Index),
            _ => None,
        };
        // Slots already owned by a contents or index row.
        let mut claimed = if directory.is_some() {
            vec![false; page.words.len()]
        } else {
            Vec::new()
        };
        for &i in toc
            .iter()
            .flatten()
            .flat_map(|e| &e.words)
            .chain(index.iter().flatten().flat_map(|e| &e.words))
        {
            claimed[i as usize] = true;
        }
        let mut labels = Vec::new();
        let mut stats = Coverage::classify(page, index.is_some());
        stats.contents = toc.is_some();
        let pictures = if toc.is_none()
            && index.is_none()
            && (stats.embedded + stats.local > 0)
            && page
                .images
                .iter()
                .any(|r| r.area() >= page.width * page.height * 0.72)
        {
            figures::locate(page, &elements, convention)
        } else {
            vec![]
        };
        let has_text = stats.native + stats.embedded + stats.local > 0;
        let incomplete = page.raster_regions.iter().any(|r| {
            matches!(
                r.status,
                crate::layout::RasterStatus::Unread | crate::layout::RasterStatus::NoText
            ) && r.bbox.area() >= 0.4 * page.width * page.height
                && page.needs_reading(r.bbox)
        });
        let start = blocks.len();
        for mut e in elements {
            if matches!(
                e.role,
                Role::Heading | Role::Paragraph | Role::Hidden | Role::Title
            ) && !(e.role == Role::Hidden
                && e.words
                    .iter()
                    .any(|&i| page.words[i as usize].excluded.is_some()))
            {
                if let Some(level) = headings.get(&e.order) {
                    if e.role != Role::Title {
                        e.role = Role::Heading;
                    }
                    e.level = Some(*level);
                } else if e.role == Role::Heading {
                    e.role = Role::Paragraph;
                    e.level = None;
                }
            }
            if let Some(layer) = directory {
                // The rows own the lettering. Keep the artwork visible without
                // printing it again, and the parser's picture as evidence.
                if e.role == Role::Picture && e.words.iter().any(|&i| claimed[i as usize]) {
                    let mut art = e.clone();
                    art.id = format!("{}-art", e.id);
                    art.words.retain(|&i| {
                        !claimed[i as usize]
                            && !hidden[i as usize]
                            && page.words[i as usize].excluded.is_none()
                    });
                    art.text = art
                        .words
                        .iter()
                        .map(|&i| page.words[i as usize].text.trim())
                        .collect::<Vec<_>>()
                        .join(" ");
                    blocks.push(Block::new(e, Layer::Evidence));
                    blocks.push(Block::new(art, Layer::Content));
                    continue;
                }
                // Vertical labels in a drawn grid are readable cell text, but
                // directory rows hold horizontal words only.
                for (n, cell) in e.cells.iter().enumerate() {
                    let mut words = cell.words.clone();
                    words.retain(|&i| {
                        let w = &page.words[i as usize];
                        w.rotated
                            && !hidden[i as usize]
                            && w.excluded.is_none()
                            && !claimed[i as usize]
                            && !w.text.trim().is_empty()
                    });
                    if !words.is_empty() {
                        for &i in &words {
                            claimed[i as usize] = true;
                        }
                        let id = format!("{}-r{n}", e.id);
                        let label = from_words(page, id, Role::Paragraph, words);
                        labels.push(Block::new(label, layer));
                    }
                }
            }
            let layer = match e.role {
                Role::Picture
                    if e.words.is_empty()
                        && has_text
                        && !incomplete
                        && e.bbox.area() >= page.width * page.height * 0.72 =>
                {
                    Layer::Background
                }
                Role::Picture => Layer::Content,
                Role::Hidden => Layer::Evidence,
                // Directory projections own their margin words too. The
                // parser's copy remains inspectable, outside both editions.
                _ if directory.is_some() => Layer::Evidence,
                r if r.furniture() => Layer::Running,
                _ => Layer::Content,
            };
            blocks.push(Block::new(e, layer));
        }
        if let Some(entries) = toc {
            for (i, entry) in entries.into_iter().enumerate() {
                let mut e = from_words(
                    page,
                    format!("p{}-t{i}", page.number),
                    if entry.heading {
                        Role::Heading
                    } else {
                        Role::ListItem
                    },
                    entry.words,
                );
                if entry.heading {
                    e.level = Some(1);
                }
                if entry.footer {
                    e.role = Role::Footer;
                    blocks.push(Block::new(e, Layer::Running));
                    continue;
                }
                if entry.anchored {
                    anchored.insert(e.id.clone());
                }
                let mut row = Block::new(e, Layer::Contents);
                if !entry.heading {
                    row.indent = Some(entry.depth);
                }
                blocks.push(row);
            }
        } else if index.is_none() {
            project_art::project(page, &mut blocks, start, pictures);
            if stats.local > 0 {
                place_local_pictures(page, &mut blocks[start..]);
            }
            openers::project(page, &mut blocks, start);
            cards::refine(page, &mut blocks, start);
            posters::refine(page, &mut blocks, start);
            if let Some(top) = axes::refine(page, &mut blocks[start..]) {
                display::chart_titles(page, &mut blocks, start, top);
            }
            display::refine(page, &mut blocks[start..]);
            initials::refine(page, &mut blocks, start);
            tracking::refine(page, &mut blocks[start..]);
            column_charts::refine(page, &mut blocks, start);
            axis_legend::refine(page, &mut blocks, start);
            openers::inline(page, &mut blocks, start);
            subheads::refine(page, &mut blocks[start..]);
            columns::order(page, &mut blocks[start..]);
        }
        if let Some(entries) = index {
            let mut ordinary = 0;
            for entry in entries {
                // Recovered separators have their own IDs. When a subsequent
                // reader reprojects these same entries they do not renumber
                // the following rows merely by occupying a new position.
                let id = if entry.divider
                    && let [slot] = entry.words.as_slice()
                    && page
                        .index_letters
                        .binary_search_by_key(slot, |a| a.slot)
                        .is_ok()
                {
                    format!("p{}-divider-{slot}", page.number)
                } else {
                    let id = format!("p{}-i{ordinary}", page.number);
                    ordinary += 1;
                    id
                };
                let mut e = from_words(
                    page,
                    id,
                    if entry.note {
                        Role::Paragraph
                    } else if entry.divider {
                        Role::Heading
                    } else {
                        Role::ListItem
                    },
                    entry.words,
                );
                if entry.running {
                    e.role = if e.bbox.cy() < 0.5 * page.height {
                        Role::Header
                    } else {
                        Role::Footer
                    };
                    blocks.push(Block::new(e, Layer::Running));
                    continue;
                }
                let layer = if entry.divider {
                    e.level = Some(if e.text.chars().count() == 1 { 2 } else { 1 });
                    Layer::Divider
                } else {
                    Layer::Index
                };
                let mut row = Block::new(e, layer);
                if !entry.note && !entry.divider {
                    row.indent = Some(entry.depth);
                }
                blocks.push(row);
            }
        }
        // After the rows, so a label never splits the printed list.
        blocks.extend(labels);
        let survey_unknown = page.overlays.as_ref().is_some_and(|s| !s.complete);
        let needs_view = survey_unknown
            && !blocks[start..].iter().any(|b| {
                b.visible()
                    && b.element.role == Role::Picture
                    && b.crop.is_some_and(|r| {
                        r.x <= 0.
                            && r.y <= 0.
                            && r.right() >= page.width
                            && r.bottom() >= page.height
                    })
            });
        if needs_view
            || (blocks.len() == start && !matches!(stats.kind, PageKind::Empty))
            || (incomplete
                && !blocks[start..].iter().any(|b| {
                    b.visible()
                        && b.element.role == Role::Picture
                        && b.element.bbox.area() >= 0.4 * page.width * page.height
                }))
        {
            let e = piece(
                format!("p{}-view", page.number),
                page.number,
                Role::Picture,
                Rect::new(0., 0., page.width, page.height),
                if survey_unknown {
                    format!("Source page {} with unexamined annotations", page.number)
                } else if page
                    .overlays
                    .as_ref()
                    .is_some_and(|s| s.items.iter().any(|i| !i.hidden && i.kind.is_field()))
                {
                    format!("Form fields as shown on source page {}", page.number)
                } else {
                    String::new()
                },
            );
            blocks.push(Block::new(e, Layer::Content));
        }
        fields::project(page, &mut blocks, start);
        coverage.push(stats);
    }
    covers::project(&input, &mut blocks);
    lists::recover(&input, &mut blocks);
    numbered::recover(&input, &mut blocks);
    sections::promote(&input, &mut blocks, &anchored);
    lists::join_wraps(&input, &mut blocks);
    flow::stitch(&input, &mut blocks);
    // Placement can extend beyond CropBox. Keep the original rectangle and
    // source words as evidence, but never offer an impossible source crop.
    for block in &mut blocks {
        let Some(r) = block.crop else { continue };
        let page = &input.pages[block.element.page as usize - 1];
        let clipped = Rect::from_edges(
            r.x.max(0.),
            r.y.max(0.),
            r.right().min(page.width),
            r.bottom().min(page.height),
        );
        if clipped.finite() && clipped.area() > 0. {
            block.crop = Some(clipped);
        } else {
            block.layer = Layer::Evidence;
            block.crop = None;
        }
    }
    renumber(&mut blocks);
    let findings = signals::assess(&input, &blocks, &coverage);
    SourceMap {
        schema: Format::V1,
        source,
        input,
        coverage,
        page_readers: Vec::new(),
        routing: document.routing,
        stats: document.stats,
        blocks,
        findings,
    }
}

// Reconstruction emits uncaptioned recognized placements before the flow,
// alongside page scans. Follow their OCR in reading order.
fn place_local_pictures(page: &PageInput, blocks: &mut [Block]) {
    let leading = blocks
        .iter()
        .take_while(|b| b.element.role == Role::Picture && b.element.words.is_empty())
        .count();
    let mut i = 0;
    for _ in 0..leading {
        let picture = &blocks[i];
        let rect = picture.element.bbox;
        if !picture.visible()
            || picture.caption_id.is_some()
            || rect.area() >= 0.72 * page.width * page.height
            || !page.raster_regions.iter().any(|r| {
                r.status == crate::layout::RasterStatus::Recognized && rect.contains_center(&r.bbox)
            })
        {
            i += 1;
            continue;
        }
        let anchor = blocks[i + 1..].iter().position(|b| {
            b.visible()
                && b.element.role != Role::Picture
                && b.element.words.iter().any(|&id| {
                    let w = &page.words[id as usize];
                    w.origin == Origin::Ocr && w.excluded.is_none() && rect.contains_center(&w.bbox)
                })
        });
        if let Some(offset) = anchor {
            // Move only the picture. Its OCR stays owned by the original block.
            blocks[i..=i + offset].rotate_left(1);
        } else {
            i += 1;
        }
    }
}

fn renumber(blocks: &mut [Block]) {
    for (n, b) in blocks.iter_mut().enumerate() {
        b.element.order = n as u32;
    }
}

// A reread can renumber the same paragraph. Compare its placement and
// opening word, independently of its ID, order and later text.
fn same_successor(expected: Option<&Block>, actual: Option<&Block>) -> bool {
    match (expected, actual) {
        (None, None) => true,
        (Some(a), Some(b)) => {
            let (x, y) = (&a.element, &b.element);
            if std::ptr::eq(a, b) {
                return true;
            }
            if a.layer != b.layer || x.role != y.role || x.page != y.page || x.bbox != y.bbox {
                return false;
            }
            match x.role {
                Role::Paragraph => {
                    !x.words.is_empty()
                        && x.words.first() == y.words.first()
                        && !x.text.trim_start().is_empty()
                        && x.text.split_whitespace().next() == y.text.split_whitespace().next()
                }
                // Header continuation depends on the grid, including which
                // cells are column labels. Keep only an unchanged grid.
                Role::Table => {
                    x.cols == y.cols
                        && x.rows == y.rows
                        && !x.cells.is_empty()
                        && x.cells == y.cells
                }
                _ => false,
            }
        }
        _ => false,
    }
}

impl SourceMap {
    /// Add freshly read single-letter headings before their exact source
    /// entries. Preserve existing block IDs, word groups and row order. Keys
    /// are (PDF page, first entry slot), values are appended OCR slots.
    pub fn place_index_dividers(
        &mut self,
        anchors: &std::collections::BTreeMap<(u32, u32), u32>,
    ) -> bool {
        let mut inserts = std::collections::BTreeMap::new();
        let mut previous_continues = false;
        let mut added = std::collections::BTreeSet::new();
        for (i, b) in self.blocks.iter().enumerate().filter(|(_, b)| b.visible()) {
            let e = &b.element;
            if b.layer == Layer::Index
                && b.indent == Some(0)
                && let Some(&before) = e.words.first()
                && let Some(&slot) = anchors.get(&(e.page, before))
            {
                if previous_continues || !added.insert((e.page, slot)) {
                    return false;
                }
                let Some(page) = e
                    .page
                    .checked_sub(1)
                    .and_then(|n| self.input.pages.get(n as usize))
                else {
                    return false;
                };
                let Some(w) = page.words.get(slot as usize) else {
                    return false;
                };
                if w.origin != Origin::Ocr
                    || w.excluded.is_some()
                    || w.text.len() != 1
                    || !w.text.as_bytes()[0].is_ascii_uppercase()
                    || !page.words.get(before as usize).is_some_and(|a| {
                        a.text
                            .trim_start()
                            .as_bytes()
                            .first()
                            .is_some_and(|c| c.eq_ignore_ascii_case(&w.text.as_bytes()[0]))
                    })
                {
                    return false;
                }
                let mut heading = from_words(
                    page,
                    format!("p{}-divider-{slot}", e.page),
                    Role::Heading,
                    vec![slot],
                );
                heading.level = Some(2);
                inserts.insert(i, Block::new(heading, Layer::Divider));
            }
            previous_continues = e.continues;
        }
        if inserts.len() != anchors.len()
            || self.blocks.iter().any(|b| {
                b.element
                    .words
                    .iter()
                    .any(|slot| added.contains(&(b.element.page, *slot)))
            })
        {
            return false;
        }
        let mut blocks = Vec::with_capacity(self.blocks.len() + anchors.len());
        for (i, b) in self.blocks.drain(..).enumerate() {
            if let Some(heading) = inserts.remove(&i) {
                blocks.push(heading);
            }
            blocks.push(b);
        }
        renumber(&mut blocks);
        self.blocks = blocks;
        // Capture may have screened invisible text on older projects.
        // Retain each page's classification flags while recounting words.
        for (page, c) in self.input.pages.iter().zip(&mut self.coverage) {
            let mut next = Coverage::classify(page, c.index);
            next.contents = c.contents;
            *c = next;
        }
        self.findings = signals::assess(&self.input, &self.blocks, &self.coverage);
        true
    }

    /// Reprojection can change running matter detection even on distant
    /// pages. A partial read must leave every untouched block addressable.
    /// A detached paragraph can recover its printed line-end hyphen.
    /// Return the pages where a cross-page continuation was removed.
    pub fn keep_layout(
        &mut self,
        previous: &mut Self,
        rebuild: &std::collections::BTreeSet<u32>,
    ) -> std::collections::BTreeSet<u32> {
        let mut detached = std::collections::BTreeSet::new();
        // Replay binds links to the next visible block in the child. Compare
        // that target with each original before splicing, even across blank pages.
        let mut sources = [&mut previous.blocks, &mut self.blocks]
            .map(|blocks| blocks.iter_mut().rev().filter(|b| b.visible()).peekable());
        let mut next = [None; 2];
        let mut kept = None;
        for page in self.input.pages.iter().rev() {
            let selected = usize::from(rebuild.contains(&page.number));
            for (i, blocks) in sources.iter_mut().enumerate() {
                while let Some(b) = blocks.next_if(|b| b.element.page == page.number) {
                    if i == selected {
                        if b.element.continues && !same_successor(next[i], kept) {
                            b.detach_continuation(page);
                            detached.insert(page.number);
                        }
                        kept = Some(&*b);
                    }
                    next[i] = Some(&*b);
                }
            }
        }
        self.blocks.retain(|b| rebuild.contains(&b.element.page));
        self.blocks.extend(
            previous
                .blocks
                .drain(..)
                .filter(|b| !rebuild.contains(&b.element.page)),
        );
        self.blocks.sort_by_key(|b| b.element.page);
        renumber(&mut self.blocks);
        for ((page, next), old) in self
            .input
            .pages
            .iter()
            .zip(&mut self.coverage)
            .zip(&previous.coverage)
        {
            if !rebuild.contains(&page.number) {
                *next = Coverage::classify(page, old.index);
                next.contents = old.contents;
            }
        }
        self.findings = signals::assess(&self.input, &self.blocks, &self.coverage);
        detached
    }
}
