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
mod numbered;
mod openers;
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
mod tracking;
mod variants;

use crate::layout::{
    Document, DocumentInput, Element, Evidence, Origin, PageInput, Rect, Role, Stats,
};
pub use edit::{Change, EditError, Patch, PatchFormat, digest};
pub use reading::{
    Edition, HyphenChange, JoinSide, LineJoin, ReadingRange, hyphen_changes, line_joins, markdown,
    markdown_filtered, markdown_with_cells, page_markdown, page_markdown_ranges, text_markdown,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
pub use signals::{Finding, Reason};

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
    /// Journal evidence that an edited description still uses the automatic crop.
    /// Unknown after deserialization until replay, so edited crops default to strict.
    #[serde(skip)]
    automatic_crop: bool,
    /// Only an inherited description can be omitted beside its identical caption.
    #[serde(skip)]
    inherited_alt: bool,
    /// First table bounds before journal placement. Cell and word boxes stay in source coordinates.
    #[serde(skip)]
    table_source_bbox: Option<Rect>,
    /// First source reading per explicit cell edit. Membership survives equal-text edits.
    #[serde(skip)]
    original_cells: std::collections::BTreeMap<(u32, u32), String>,
}

impl Block {
    /// A description or placement edit does not turn a detected figure into
    /// a manual crop. Never trim a source rectangle chosen by the operator.
    pub fn uses_automatic_crop(&self) -> bool {
        self.element.role == Role::Picture
            && self.element.image_asset.is_none()
            && self.crop.is_some()
            && (!self.edited || self.automatic_crop)
    }

    pub fn visible(&self) -> bool {
        !self.removed
            && matches!(
                self.layer,
                Layer::Content | Layer::Index | Layer::Contents | Layer::Divider
            )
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
            table_source_bbox: None,
            original_cells: Default::default(),
        }
    }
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
    /// Original parser routing, including unexamined raster placements.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub routing: Vec<crate::layout::Route>,
    pub stats: Stats,
    pub blocks: Vec<Block>,
    pub findings: Vec<Finding>,
    /// Reconstructed whole-document hierarchy with uncapped depths, confidence,
    /// uncertainty alternatives, and unmatched bookmark ancestors.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hierarchy: Option<crate::layout::Hierarchy>,
}

pub(crate) fn piece(id: String, page: u32, role: Role, bbox: Rect, text: String) -> Element {
    Element {
        id,
        page,
        role,
        text,
        bbox,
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
    let base_hierarchy = document.hierarchy;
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
    let mut anchored = std::collections::BTreeSet::new();
    let mut pages = vec![Vec::new(); input.pages.len()];
    for mut element in document.elements {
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
        let index = if toc.is_none() {
            index::index_page(page, hidden)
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
                    if e.role == Role::Title {
                        // Document titles stay level-free (consistent with parser & studio::edit)
                        // so a cover title never acts as a section parent when headings shift.
                        e.level = None;
                    } else {
                        e.role = Role::Heading;
                        e.level = Some(*level);
                    }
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
            for (i, entry) in entries.into_iter().enumerate() {
                let mut e = from_words(
                    page,
                    format!("p{}-i{i}", page.number),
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
    let visible: Vec<Element> = blocks
        .iter()
        .filter(|b| b.visible())
        .map(|b| b.element.clone())
        .collect();
    let empty_edits = std::collections::HashSet::new();
    let mut projected_h =
        crate::layout::hierarchy::reconcile_live(base_hierarchy.as_ref(), &visible, &empty_edits);
    crate::layout::hierarchy::stamp_projected_levels(&mut projected_h, &visible);
    let findings = signals::assess(&input, &blocks, &coverage);
    SourceMap {
        schema: Format::V1,
        source,
        input,
        coverage,
        routing: document.routing,
        stats: document.stats,
        blocks,
        findings,
        hierarchy: (!projected_h.nodes.is_empty()).then_some(projected_h),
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
        let mut merged_nodes = Vec::new();
        if let Some(prev_h) = &previous.hierarchy {
            merged_nodes.extend(
                prev_h
                    .nodes
                    .iter()
                    .filter(|n| !rebuild.contains(&n.page))
                    .cloned(),
            );
        }
        if let Some(new_h) = &self.hierarchy {
            merged_nodes.extend(
                new_h
                    .nodes
                    .iter()
                    .filter(|n| rebuild.contains(&n.page))
                    .cloned(),
            );
        }
        merged_nodes.sort_by_key(|n| (n.page, n.order));
        let merged_base = (!merged_nodes.is_empty()).then_some(crate::layout::Hierarchy {
            title_order: None,
            nodes: merged_nodes,
        });
        let visible: Vec<Element> = self
            .blocks
            .iter()
            .filter(|b| b.visible())
            .map(|b| b.element.clone())
            .collect();
        let empty_edits = std::collections::HashSet::new();
        let mut reconciled =
            crate::layout::hierarchy::reconcile_live(merged_base.as_ref(), &visible, &empty_edits);
        crate::layout::hierarchy::stamp_projected_levels(&mut reconciled, &visible);
        self.hierarchy = (!reconciled.nodes.is_empty()).then_some(reconciled);
        self.findings = signals::assess(&self.input, &self.blocks, &self.coverage);
        detached
    }
}

/// Project the live document hierarchy and governed passage extents from the
/// current visible editable blocks in `map`, reconciling against persisted parser
/// evidence so uncapped depths (`> 6`), uncertainty/alternatives, and unmatched
/// bookmark ancestors survive clean projection and unrelated edits while manual
/// heading edits, level changes, splits, and deletions update the tree immediately.
pub fn hierarchy(map: &SourceMap) -> crate::layout::Hierarchy {
    let visible: Vec<Element> = map
        .blocks
        .iter()
        .filter(|b| b.visible())
        .map(|b| b.element.clone())
        .collect();
    let edited_ids: std::collections::HashSet<String> = map
        .blocks
        .iter()
        .filter(|b| b.visible() && b.edited)
        .map(|b| b.element.id.clone())
        .collect();
    crate::layout::hierarchy::reconcile_live(map.hierarchy.as_ref(), &visible, &edited_ids)
}

/// Resolve cross-references against the current visible blocks, live hierarchy,
/// and running-layer printed folios in `map`.
pub fn references(map: &SourceMap) -> Vec<crate::layout::CrossReference> {
    let elements: Vec<Element> = map
        .blocks
        .iter()
        .filter(|b| !b.removed && (b.visible() || b.layer == Layer::Running))
        .map(|b| b.element.clone())
        .collect();
    let h = hierarchy(map);
    crate::layout::references::resolve(&map.input, &elements, &h)
}

#[cfg(test)]
mod hierarchy_tests {
    use super::*;
    use crate::layout::{HierarchySource, OutlineItem, ReferenceStatus};

    fn make_doc_and_project(mut input: DocumentInput, mut elements: Vec<Element>) -> SourceMap {
        for (i, e) in elements.iter_mut().enumerate() {
            e.order = i as u32;
            if e.words.is_empty() && !e.text.trim().is_empty() {
                let page = &mut input.pages[e.page as usize - 1];
                let mut x = e.bbox.x;
                for tok in e.text.split_whitespace() {
                    let wid = page.words.len() as u32;
                    let w = (tok.len() as f32 * e.font_size.max(8.0) * 0.55).max(6.0);
                    page.words.push(crate::layout::Word {
                        text: tok.to_owned(),
                        bbox: Rect::new(x, e.bbox.y, w, e.font_size.max(8.0)),
                        size: e.font_size.max(8.0),
                        origin: Origin::Native,
                        ..Default::default()
                    });
                    e.words.push(wid);
                    x += w + 3.0;
                }
            }
        }
        let hierarchy = crate::layout::hierarchy::resolve(&input, &mut elements, None);
        let references = crate::layout::references::resolve(&input, &elements, &hierarchy);
        let document = Document {
            schema: crate::layout::SCHEMA.to_owned(),
            format: input.format.clone(),
            stats: Stats {
                pages: input.pages.len() as u32,
                elements: elements.len() as u32,
                body_font_size: 10.0,
                ..Stats::default()
            },
            pages: Vec::new(),
            routing: Vec::new(),
            elements,
            reading_figures: Vec::new(),
            hierarchy: (!hierarchy.nodes.is_empty()).then_some(hierarchy),
            references,
        };
        project(
            Source {
                name: "test.pdf".into(),
                bytes: 1,
                blake3: "0".into(),
            },
            input,
            document,
        )
    }

    #[test]
    fn live_studio_hierarchy_and_references_follow_manual_level_edits() {
        let mut h1 = piece(
            "b1".into(),
            1,
            Role::Heading,
            Rect {
                x: 54.,
                y: 50.,
                w: 200.,
                h: 14.,
            },
            "1. Scope".into(),
        );
        h1.level = Some(2);
        h1.order = 0;
        let mut h2 = piece(
            "b2".into(),
            1,
            Role::Heading,
            Rect {
                x: 54.,
                y: 90.,
                w: 200.,
                h: 12.,
            },
            "1.1 Details".into(),
        );
        h2.level = Some(3);
        h2.order = 1;
        let mut p1 = piece(
            "b3".into(),
            1,
            Role::Paragraph,
            Rect {
                x: 54.,
                y: 120.,
                w: 300.,
                h: 10.,
            },
            "See Section 1.1 for limits.".into(),
        );
        p1.order = 2;

        let mut map = SourceMap {
            schema: Format::V1,
            source: Source {
                name: "test.pdf".into(),
                bytes: 1,
                blake3: "0".into(),
            },
            input: DocumentInput {
                format: "pdf".into(),
                pages: vec![PageInput {
                    number: 1,
                    width: 612.,
                    height: 792.,
                    ..Default::default()
                }],
                fonts: vec![],
                outline: vec![],
            },
            coverage: vec![],
            routing: vec![],
            stats: Stats::default(),
            blocks: vec![
                Block::new(h1, Layer::Content),
                Block::new(h2, Layer::Content),
                Block::new(p1, Layer::Content),
            ],
            findings: vec![],
            hierarchy: None,
        };

        let before = hierarchy(&map);
        let n2 = before.nodes.iter().find(|n| n.element_id == "b2").unwrap();
        assert_eq!(n2.parent_id.as_deref(), Some("b1"));
        let refs = references(&map);
        assert_eq!(refs.len(), 1);
        assert_eq!(refs[0].targets[0].element_id.as_deref(), Some("b2"));

        // Promote b2 to level 2 manually — live hierarchy immediately detaches it to root.
        map.blocks[1].element.level = Some(2);
        map.blocks[1].edited = true;
        let after = hierarchy(&map);
        let n2_after = after.nodes.iter().find(|n| n.element_id == "b2").unwrap();
        assert_eq!(n2_after.parent_id, None);
    }

    #[test]
    fn depth_7_preserves_parentage_through_projection_unrelated_edit_and_structural_edit() {
        let titles = [
            "Manual",
            "Part I",
            "Chapter 1",
            "Section 1.1",
            "Test method",
            "Inspection",
            "Rejection criteria",
        ];
        let input = DocumentInput {
            format: "pdf".into(),
            pages: vec![PageInput {
                number: 1,
                width: 612.,
                height: 792.,
                ..Default::default()
            }],
            fonts: vec![],
            outline: titles
                .iter()
                .enumerate()
                .map(|(i, t)| OutlineItem {
                    level: (i + 1) as u8,
                    title: (*t).into(),
                    page: 1,
                    y: Some(50.0 + i as f32 * 40.0),
                })
                .collect(),
        };
        let mut elems = Vec::new();
        for (i, t) in titles.iter().enumerate() {
            let mut h = piece(
                format!("h{i}"),
                1,
                Role::Heading,
                Rect::new(54., 50. + i as f32 * 40., 250., 12.),
                (*t).into(),
            );
            h.evidence = Evidence::Declared;
            h.level = Some((i + 1) as u8);
            h.font_size = 16.0 - i as f32;
            h.bold = true;
            elems.push(h);
        }
        let mut body = piece(
            "p_body".into(),
            1,
            Role::Paragraph,
            Rect::new(54., 360., 400., 10.),
            "Reject units exceeding tolerance.".into(),
        );
        body.font_size = 10.0;
        elems.push(body);

        let mut map = make_doc_and_project(input, elems);

        // 1. Clean projection: Inspection (depth 6) governs Rejection criteria (depth 7) even though both clamp to L=6!
        let h_clean = hierarchy(&map);
        let rej = h_clean
            .nodes
            .iter()
            .find(|n| n.title == "Rejection criteria")
            .unwrap();
        let insp = h_clean
            .nodes
            .iter()
            .find(|n| n.title == "Inspection")
            .unwrap();
        assert_eq!(rej.depth, 7);
        assert_eq!(rej.parent_id.as_deref(), Some(insp.element_id.as_str()));
        assert!(insp.start_order <= rej.order && rej.order <= insp.end_order);

        // 2. Unrelated body edit: depth 7 and Inspection parentage stay intact.
        let body_blk = map
            .blocks
            .iter_mut()
            .find(|b| b.element.id == "p_body")
            .unwrap();
        body_blk.element.text = "Reject units exceeding revised tolerance.".into();
        body_blk.edited = true;
        let h_unrel = hierarchy(&map);
        let rej2 = h_unrel
            .nodes
            .iter()
            .find(|n| n.title == "Rejection criteria")
            .unwrap();
        assert_eq!(rej2.depth, 7);
        assert_eq!(rej2.parent_id.as_deref(), Some(insp.element_id.as_str()));

        // 3. Deliberate structural edit: promote Rejection criteria to level 2.
        let rej_blk = map
            .blocks
            .iter_mut()
            .find(|b| b.element.id == "h6")
            .unwrap();
        rej_blk.element.level = Some(2);
        rej_blk.edited = true;
        let h_struct = hierarchy(&map);
        let rej3 = h_struct
            .nodes
            .iter()
            .find(|n| n.title == "Rejection criteria")
            .unwrap();
        assert_eq!(rej3.depth, 2);
        assert_eq!(rej3.source, HierarchySource::ManualEdit);
        assert_eq!(rej3.parent_id.as_deref(), Some("h0"));
    }

    #[test]
    fn uncertainty_and_alternatives_survive_unrelated_edit_and_clear_on_structural_edit() {
        let input = DocumentInput {
            format: "pdf".into(),
            pages: vec![
                PageInput {
                    number: 1,
                    width: 612.,
                    height: 792.,
                    ..Default::default()
                },
                PageInput {
                    number: 2,
                    width: 612.,
                    height: 792.,
                    ..Default::default()
                },
            ],
            fonts: vec![],
            outline: vec![],
        };
        let mut h1 = piece(
            "h_excl".into(),
            1,
            Role::Heading,
            Rect::new(54., 60., 220., 14.),
            "B. Exclusions".into(),
        );
        h1.font_size = 14.0;
        h1.bold = true;
        let mut h2 = piece(
            "h_lim".into(),
            1,
            Role::Heading,
            Rect::new(54., 120., 220., 12.),
            "1. Ordinance Or Law".into(),
        );
        h2.font_size = 12.0;
        h2.bold = true;
        let mut h3 = piece(
            "h_loss".into(),
            2,
            Role::Heading,
            Rect::new(54., 80., 260., 10.5),
            "Loss Or Damage To Products".into(),
        );
        h3.font_size = 10.5;
        h3.bold = true;
        let mut p = piece(
            "p_note".into(),
            2,
            Role::Paragraph,
            Rect::new(54., 120., 400., 10.),
            "We will not pay for loss or damage to products.".into(),
        );
        p.font_size = 10.0;

        let mut map = make_doc_and_project(input, vec![h1, h2, h3, p]);

        // 1. Clean projection preserves parser uncertainty, confidence, and alternative parent.
        let h_clean = hierarchy(&map);
        let loss = h_clean
            .nodes
            .iter()
            .find(|n| n.element_id == "h_loss")
            .unwrap();
        assert!(
            loss.uncertain,
            "parser uncertainty must survive Studio projection"
        );
        assert!(loss.confidence < 0.75);
        assert!(!loss.alternatives.is_empty());
        let orig_conf = loss.confidence;
        let orig_alts = loss.alternatives.clone();

        // 2. Unrelated paragraph edit preserves exact confidence, uncertainty, and alternatives.
        let p_blk = map
            .blocks
            .iter_mut()
            .find(|b| b.element.id == "p_note")
            .unwrap();
        p_blk.element.text = "We will not pay for direct loss or damage to products.".into();
        p_blk.edited = true;
        let h_unrel = hierarchy(&map);
        let loss2 = h_unrel
            .nodes
            .iter()
            .find(|n| n.element_id == "h_loss")
            .unwrap();
        assert!(loss2.uncertain);
        assert_eq!(loss2.confidence, orig_conf);
        assert_eq!(loss2.alternatives, orig_alts);

        // 3. Deliberate structural edit resolves ambiguity and records ManualEdit.
        let loss_blk = map
            .blocks
            .iter_mut()
            .find(|b| b.element.id == "h_loss")
            .unwrap();
        loss_blk.element.level = Some(2);
        loss_blk.edited = true;
        let h_struct = hierarchy(&map);
        let loss3 = h_struct
            .nodes
            .iter()
            .find(|n| n.element_id == "h_loss")
            .unwrap();
        assert!(!loss3.uncertain);
        assert_eq!(loss3.source, HierarchySource::ManualEdit);
        assert!(loss3.alternatives.is_empty());
        assert_eq!(loss3.parent_id.as_deref(), Some("h_excl"));
    }

    #[test]
    fn studio_references_preserve_roman_and_arabic_folios_across_edits() {
        let input = DocumentInput {
            format: "pdf".into(),
            pages: (1..=6)
                .map(|n| PageInput {
                    number: n,
                    width: 612.,
                    height: 792.,
                    ..Default::default()
                })
                .collect(),
            fonts: vec![],
            outline: vec![],
        };
        let mk = |id: &str, page: u32, role: Role, text: &str, fs: f32, bold: bool| {
            let mut e = piece(
                id.into(),
                page,
                role,
                Rect::new(54., if role == Role::Footer { 740. } else { 80. }, 300., fs),
                text.into(),
            );
            e.font_size = fs;
            e.bold = bold;
            e
        };
        let elems = vec![
            mk("f1", 1, Role::Footer, "i", 9., false),
            mk("f2", 2, Role::Footer, "ii", 9., false),
            mk("h1", 3, Role::Heading, "A. COVERAGE", 14., true),
            mk("f3", 3, Role::Footer, "1", 9., false),
            mk("h2", 4, Role::Heading, "B. EXCLUSIONS", 14., true),
            mk("f4", 4, Role::Footer, "2", 9., false),
            mk("h3", 5, Role::Heading, "C. CONDITIONS", 14., true),
            mk(
                "p1",
                5,
                Role::Paragraph,
                "See page 2 for exclusions.",
                10.,
                false,
            ),
            mk("f5", 5, Role::Footer, "3", 9., false),
            mk("h4", 6, Role::Heading, "D. LIMITS", 14., true),
            mk("f6", 6, Role::Footer, "4", 9., false),
        ];

        let mut map = make_doc_and_project(input, elems);

        // Verify footers landed on Layer::Running AND studio::references still resolves "page 2" -> PDF page 4!
        assert!(
            map.blocks
                .iter()
                .any(|b| b.element.id == "f4" && b.layer == Layer::Running)
        );
        let refs_clean = references(&map);
        let pg = refs_clean
            .iter()
            .find(|r| r.mention.to_ascii_lowercase().ends_with("page 2"))
            .unwrap();
        assert_eq!(pg.status, ReferenceStatus::Resolved);
        assert_eq!(pg.targets[0].page, 4);
        assert_eq!(pg.targets[0].printed_folio.as_deref(), Some("2"));

        // Unrelated body edit preserves folio resolution.
        let p_blk = map
            .blocks
            .iter_mut()
            .find(|b| b.element.id == "p1")
            .unwrap();
        p_blk.element.text = "Please see page 2 for full exclusions.".into();
        p_blk.edited = true;
        let refs_unrel = references(&map);
        let pg2 = refs_unrel
            .iter()
            .find(|r| r.mention.to_ascii_lowercase().ends_with("page 2"))
            .unwrap();
        assert_eq!(pg2.status, ReferenceStatus::Resolved);
        assert_eq!(pg2.targets[0].page, 4);

        // Deliberate structural edit (removing page 4's footer) still resolves via corroborated Arabic offset (+2).
        let f4_blk = map
            .blocks
            .iter_mut()
            .find(|b| b.element.id == "f4")
            .unwrap();
        f4_blk.removed = true;
        let refs_after = references(&map);
        let pg3 = refs_after
            .iter()
            .find(|r| r.mention.to_ascii_lowercase().ends_with("page 2"))
            .unwrap();
        assert_eq!(pg3.status, ReferenceStatus::Resolved);
        assert_eq!(pg3.targets[0].page, 4);
    }
}
