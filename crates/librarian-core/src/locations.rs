//! A physical, source-addressed view of an existing PDF or image parse.
//!
//! The reading order, text, table cells and graphics stay in the original layout.
//! This report references original slots. All indices are local to
//! the exact layout digest. No inferred block authorizes an edit or a disclosure.
use crate::layout::{Document, Element, PageInput, Rect, RegionKind, Role, Tier};
use crate::records;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

mod assignment;
mod registration;
mod tables;
mod targets;

pub use targets::{Hit, Run, TargetPage};

const INVALID: &str = "Inconsistent positioned PDF layout or source ownership";
const REQUIRE: &str = "Locations require a PDF layout from parse --words";
const LIMIT: &str = "Location search exceeds the page comparison limit";

#[derive(Deserialize)]
struct Input {
    source_blake3: String,
    document: Document,
    pages: Vec<PageInput>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Report {
    pub schema: &'static str,
    pub layout_blake3: String,
    pub source_blake3: String,
    pub pages: Vec<Page>,
}

/// Source locations on an oriented image frame. An image layout alone
/// does not establish the original pixel grid, DPI or EXIF orientation.
/// Its display points support an overlay on a matching oriented preview.
#[derive(Debug, Serialize, JsonSchema)]
pub struct ImageReport {
    pub schema: ImageSchema,
    pub layout_blake3: String,
    pub source_blake3: String,
    /// File extension recorded by the parser. No content sniffing.
    pub source_format: String,
    pub coordinate_space: ImageSpace,
    pub pages: Vec<Page>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub enum ImageSchema {
    #[serde(rename = "librarian.image-locations.v1")]
    V1,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ImageSpace {
    OrientedDisplayPoints,
}

impl ImageReport {
    /// Check that a second pass through the image file for display
    /// metadata used the same source bytes.
    pub fn recheck_source(&self, source: impl std::io::Read, len: u64) -> Result<(), &'static str> {
        records::match_source(&self.source_blake3, source, len)
    }
}

/// Image extensions read as oriented frames by the native parser.
pub const FRAME_FORMATS: &[&str] = &["png", "jpg", "jpeg", "tif", "tiff", "bmp", "webp", "gif"];

enum Target {
    Pdf,
    Image,
}

const REQUIRE_IMAGE: &str = "Image locations require a positioned image layout from parse --words";

/// Top-left view coordinates in display points. Word and region indices refer
/// to this page. Element indices address document.elements in the full layout.
#[derive(Debug, Serialize, JsonSchema)]
pub struct Page {
    pub number: u32,
    pub width: f32,
    pub height: f32,
    /// Always null for an image. The original file has no PDF user space.
    pub pdf_to_view: Option<[f32; 6]>,
    pub tier: Tier,
    /// Any stop retains the eligible source groups in place of inferred groups.
    pub stops: BTreeSet<Stop>,
    pub blocks: Vec<Block>,
    /// Corrected printed rectangles for assigned slots, sorted by word.
    /// Otherwise use the clipped layout word box. Omitted when empty.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub word_positions: Vec<WordPosition>,
    /// Optional grouping over blocks, never another copy of their words.
    pub tables: Vec<TableGroup>,
    /// Disjoint from the blocks. Look up an exclusion reason in the source map.
    pub withheld: Vec<Withheld>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Stop {
    UnreadPage,
    BlankPreview,
    HiddenLayer,
    ConflictingOwners,
    UnconfirmedIllustration,
}

#[derive(Debug, Clone, Copy, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    Excluded,
    HiddenElement,
    HiddenLayer,
    Unread,
    Empty,
    OutsidePage,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct WordPosition {
    pub word: u32,
    pub bbox: Rect,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Withheld {
    pub word: u32,
    pub reason: Reason,
}

/// Stable within this layout and page, independent of the display sort.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Anchor {
    Region(u32),
    Element(u32),
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Block {
    pub anchor: Anchor,
    pub kind: RegionKind,
    /// The proposed citation or visual rectangle, clipped to the page.
    pub bbox: Rect,
    /// Hull of owned word boxes, independent of the detector rectangle.
    pub word_bounds: Option<Rect>,
    /// Source rectangle extended to enclose every assigned word.
    pub edit_bounds: Rect,
    /// Eligible slots in the original reading sequence, never geometric reflow.
    pub words: Vec<u32>,
    /// Original reading elements. A wordless detector may have none.
    pub elements: Vec<u32>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct TableGroup {
    pub element: u32,
    /// Zero-based indices into this page's blocks.
    pub children: Vec<u32>,
}

struct Slot {
    id: u32,
    bbox: Rect,
    element: u32,
}

fn clip(b: Rect, p: &PageInput) -> Option<Rect> {
    if !b.finite() || !b.right().is_finite() || !b.bottom().is_finite() {
        return None;
    }
    let r = Rect::from_edges(
        b.x.max(0.),
        b.y.max(0.),
        b.right().min(p.width),
        b.bottom().min(p.height),
    );
    (r.area() > 0. && r.area().is_finite()).then_some(r)
}

impl Page {
    fn new(p: &PageInput, tier: Tier) -> Self {
        let mut stops = BTreeSet::new();
        if p.unopened {
            stops.insert(Stop::UnreadPage);
        }
        if p.blank_text_preview {
            stops.insert(Stop::BlankPreview);
        }
        Self {
            number: p.number,
            width: p.width,
            height: p.height,
            pdf_to_view: p.pdf_to_view,
            tier,
            stops,
            blocks: vec![],
            word_positions: vec![],
            tables: vec![],
            withheld: vec![],
        }
    }

    fn slots(
        &mut self,
        p: &PageInput,
        doc: &Document,
        elements: &[u32],
    ) -> Result<Vec<Slot>, &'static str> {
        let mut slots = Vec::new();
        let indexed = elements.iter().map(|&i| (i, &doc.elements[i as usize]));
        self.withheld = partition(p, indexed, |s| slots.push(s))?;
        if self
            .withheld
            .iter()
            .any(|w| matches!(w.reason, Reason::HiddenLayer))
        {
            self.stops.insert(Stop::HiddenLayer);
        }
        Ok(slots)
    }
}

/// Return the same physical omissions as a positioned layout, from the
/// elements of one captured page. Verify single ownership, including
/// table cells. This does not perform region assignment or clear holds.
pub fn withheld_on_page<'a>(
    page: &PageInput,
    elements: impl IntoIterator<Item = &'a Element>,
) -> Result<Vec<Withheld>, &'static str> {
    partition(page, elements.into_iter().map(|e| (e.order, e)), |_| {})
}

fn partition<'a>(
    p: &PageInput,
    elements: impl IntoIterator<Item = (u32, &'a Element)>,
    mut place: impl FnMut(Slot),
) -> Result<Vec<Withheld>, &'static str> {
    let mut seen = vec![false; p.words.len()];
    let mut withheld = Vec::new();
    for (index, e) in elements {
        if e.page != p.number {
            return Err(INVALID);
        }
        let cells = e.cells.iter().flat_map(|c| &c.words);
        if e.role != Role::Table && (!e.cells.is_empty() || e.rows != 0 || e.cols != 0)
            || !e.cells.is_empty() && !e.words.is_empty() && e.words.iter().ne(cells.clone())
        {
            return Err(INVALID);
        }
        let direct = if e.cells.is_empty() {
            e.words.as_slice()
        } else {
            &[]
        };
        for &id in direct.iter().chain(cells) {
            let i = id as usize;
            let w = p.words.get(i).ok_or(INVALID)?;
            if std::mem::replace(&mut seen[i], true) {
                return Err(INVALID);
            }
            let reason = if w.excluded.is_some() {
                Reason::Excluded
            } else if e.role == Role::Hidden {
                Reason::HiddenElement
            } else if w.hidden {
                Reason::HiddenLayer
            } else if p.unopened || p.blank_text_preview {
                Reason::Unread
            } else if w.text.trim().is_empty() {
                Reason::Empty
            } else if let Some(bbox) = clip(w.bbox, p) {
                place(Slot {
                    id,
                    bbox,
                    element: index,
                });
                continue;
            } else {
                Reason::OutsidePage
            };
            withheld.push(Withheld { word: id, reason });
        }
    }
    if !seen.into_iter().all(|v| v) {
        return Err(INVALID);
    }
    withheld.sort_unstable_by_key(|w| w.word);
    Ok(withheld)
}

/// Verify input identities before interpreting coordinates. Matching digests
/// establish identity only. Use a parse receipt from a trusted run.
pub fn locate(
    bytes: &[u8],
    receipt: &str,
    source: impl std::io::Read,
    len: u64,
) -> Result<Report, &'static str> {
    locate_pdf(bytes, receipt, source, len, None)
}

/// When requested, append a read-only index built from the same verified parse.
pub fn locate_pdf(
    bytes: &[u8],
    receipt: &str,
    source: impl std::io::Read,
    len: u64,
    index: Option<&mut Vec<TargetPage>>,
) -> Result<Report, &'static str> {
    let view = positioned(bytes, receipt, source, len, Target::Pdf, index)?;
    Ok(Report {
        schema: "librarian.locations.v1",
        source_blake3: view.source_blake3,
        layout_blake3: view.layout_blake3,
        pages: view.pages,
    })
}

/// Use the exact image bytes from the parse receipt. Frames use top-left
/// points after orientation. To draw an overlay, multiply x and y by the
/// matching oriented preview's width/page.width and height/page.height.
/// Do not apply these values directly to raw sensor or encoded pixels.
pub fn locate_image(
    bytes: &[u8],
    receipt: &str,
    source: impl std::io::Read,
    len: u64,
    index: Option<&mut Vec<TargetPage>>,
) -> Result<ImageReport, &'static str> {
    let report = positioned(bytes, receipt, source, len, Target::Image, index)?;
    Ok(ImageReport {
        schema: ImageSchema::V1,
        source_format: report.source_format,
        coordinate_space: ImageSpace::OrientedDisplayPoints,
        source_blake3: report.source_blake3,
        layout_blake3: report.layout_blake3,
        pages: report.pages,
    })
}

struct Positioned {
    source_format: String,
    layout_blake3: String,
    source_blake3: String,
    pages: Vec<Page>,
}

fn positioned(
    bytes: &[u8],
    receipt: &str,
    source: impl std::io::Read,
    len: u64,
    target: Target,
    mut index: Option<&mut Vec<TargetPage>>,
) -> Result<Positioned, &'static str> {
    let require = match target {
        Target::Pdf => REQUIRE,
        Target::Image => REQUIRE_IMAGE,
    };
    let layout_blake3 = records::layout_digest(bytes, Some(receipt))?;
    let Input {
        source_blake3,
        document: doc,
        pages,
    } = serde_json::from_slice(bytes).map_err(|_| require)?;
    let supported = match target {
        Target::Pdf => doc.format == "pdf",
        Target::Image => FRAME_FORMATS.contains(&doc.format.as_str()),
    };
    if !supported || pages.is_empty() || pages.len() != doc.pages.len() {
        return Err(require);
    }
    records::validate_document(&doc, &source_blake3, true)?;
    let map = records::index_pages(&doc.pages)?;
    records::match_source(&source_blake3, source, len)?;
    let mut grouped = BTreeMap::<u32, Vec<u32>>::new();
    let mut names = BTreeSet::new();
    for (i, e) in doc.elements.iter().enumerate() {
        if !map.contains_key(&e.page) || e.id.trim().is_empty() || !names.insert(&e.id) {
            return Err(INVALID);
        }
        grouped.entry(e.page).or_default().push(i as u32);
    }
    let mut seen = BTreeSet::new();
    let mut output = Vec::with_capacity(pages.len());
    for p in pages {
        let row = map.get(&p.number).ok_or(INVALID)?;
        if !seen.insert(p.number)
            || p.words.len() != row.words as usize
            || row.width != p.width
            || row.height != p.height
            || p.width <= 0.
            || p.height <= 0.
            || !(p.width * p.height).is_finite()
            || p.pdf_to_view
                .is_some_and(|m| m.iter().any(|x| !x.is_finite()))
        {
            return Err(INVALID);
        }
        let mut elements = grouped.remove(&p.number).unwrap_or_default();
        elements.sort_by_key(|&i| doc.elements[i as usize].order);
        let mut page = Page::new(&p, row.tier);
        let slots = page.slots(&p, &doc, &elements)?;
        assignment::place(&p, &doc, &elements, &slots, &mut page)?;
        if page.stops.is_empty() {
            page.tables = tables::groups(&doc, &p, &page.blocks);
        }
        registration::restore(&p, &doc, &mut page)?;
        if matches!(target, Target::Image) {
            // The frame reader's intermediate PDF is private to ingestion.
            page.pdf_to_view = None;
        }
        if let Some(list) = index.as_deref_mut() {
            list.push(TargetPage::build(&p, &doc, &elements, &page)?);
        }
        output.push(page);
    }
    Ok(Positioned {
        source_format: doc.format,
        source_blake3,
        layout_blake3,
        pages: output,
    })
}
