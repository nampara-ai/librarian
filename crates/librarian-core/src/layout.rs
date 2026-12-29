//! Format-independent layout model: positioned words in, typed elements out.
//!
//! Miners (PDFium, OCR, Office XML, HTML) emit [`DocumentInput`]. Deterministic
//! reconstruction turns it into a [`Document`] of ordered, typed elements with a
//! per-page routing decision that says where intelligence is actually needed.
//! Coordinates are PDF points with a top-left origin. No I/O happens here.
use serde::{Deserialize, Serialize};

mod apparent;
mod arbiter;
mod aside;
pub mod bidi;
mod blocks;
mod bookmarks;
mod charts;
mod contents;
mod counting;
mod earlier;
pub mod finder;
mod geom;
mod guide;
pub mod hierarchy;
pub mod invoice;
mod judge;
mod labels;
mod lattice;
mod margin;
mod marks;
pub mod math;
mod numbering;
mod outline;
mod panels;
mod panes;
mod reconstruct;
pub mod references;
mod regions;
pub(crate) mod render;
mod resumed;
mod running;
pub mod signature;
pub mod sums;
pub mod tables;
pub mod tags;
#[cfg(test)]
mod tests;
mod text;
pub(crate) mod thousands;
pub mod traits;
mod turns;
mod typewriter;

pub use apparent::{Placed, headings as apparent_headings};
pub use charts::barred;
pub use earlier::{Differs, Earlier, hidden_before};
pub use geom::Rect;
pub use guide::table_extent;
pub use hierarchy::{Hierarchy, HierarchyNode, HierarchySource, ParentAlternative};
pub use judge::{FACE, bold, italic};
pub use marks::mark_words;
pub use math::{EquationLabel, Expr, Formula};
pub(crate) use reconstruct::MarginRow;
pub use reconstruct::{Survey, guarded, observe, plans, reconstruct, survey};
pub use references::{CrossReference, ReferenceKind, ReferenceStatus, ReferenceTarget};
pub use render::{
    CellSlot, RenderOptions, TableProjection, address, markdown, markdown_with_locations,
    markdown_with_sources,
};
pub use turns::Upright;

pub(crate) use text::ends_with_break_hyphen;

pub const SCHEMA: &str = "librarian-layout-v2";

#[derive(Debug, Clone, Default, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Font {
    pub name: String,
    pub bold: bool,
    pub italic: bool,
    pub mono: bool,
    /// Present when the text layer gives wrong characters for this font.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub restored: Option<Restored>,
}

/// What the characters of a font were restored from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Restoration {
    /// The glyph names and the character table inside the font.
    Names,
    /// The shapes of the letters, the letter pairs of the language and the order of the glyphs.
    Shapes,
    /// Another code page, under which the words fit a language.
    CodePage,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Restored {
    pub by: Restoration,
    /// From 0 to 1.
    pub certainty: f32,
    /// How many characters were replaced.
    pub characters: u32,
}

/// How a word was obtained. Native text is decoded from the source file itself.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    #[default]
    Native,
    /// Invisible text laid over a page image by an earlier OCR pass.
    OcrLayer,
    Ocr,
    Model,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Exclusion {
    OcrConflict(u32),
    /// Nonprinting PDF words without a supported embedded OCR layer.
    Invisible,
    NoContrast,
    /// Unplaced OCR over an already transcribed sheet.
    UnanchoredOcr,
    /// Visible pixels do not support the underlying text in a filled box.
    Covered,
    /// The lower one of two copies of a word in one place.
    Repeated,
    Undecodable,
    Filled,
    /// A single character of East Asia on a page in an alphabet, read without certainty.
    Doubtful,
    /// A sign of musical notation.
    Notation,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Word {
    /// Exceptions to the PDF text mapping. Verify these values against the print.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tabular_digits: Vec<GlyphReading>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub excluded: Option<Exclusion>,
    pub text: String,
    pub bbox: Rect,
    /// Index into [`DocumentInput::fonts`].
    pub font: u32,
    /// Face inferred from visible strokes behind a hidden transcript.
    /// The source font index remains unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ink_font: Option<u32>,
    /// Effective font size in points.
    pub size: f32,
    /// Source line identifier from the miner; used only to break ties.
    pub line: u32,
    /// Baseline y (top-left origin). Zero when the miner cannot report it.
    #[serde(default)]
    pub baseline: f32,
    /// A discretionary hyphen in native text, or a line-ending hyphen
    /// observed by OCR. For OCR the mark may be part of an identifier.
    #[serde(default)]
    pub hyphen: bool,
    /// Drawn with an invisible render mode.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
    /// Not horizontal (axis labels, margin stamps, watermarks).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub rotated: bool,
    /// Text direction in clockwise quarter turns in displayed coordinates.
    /// Omitted when upright or when no cardinal direction is available.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub quarter_turns: u32,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub leftward: bool,
    /// First UTF-8 byte of a terminal raised digit run measured in the PDF.
    /// The source text and word index are preserved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub superscript_start: Option<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scripts: Vec<ScriptRun>,
    #[serde(default, skip_serializing_if = "Marks::is_empty")]
    pub marks: Marks,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reread: bool,
    /// A local reader returned this exact word at the same source position.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub corroborated: bool,
    /// Digits that the reader of the image could also have read otherwise.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub doubts: Vec<Doubt>,
    /// What was read before the sums of its table settled a digit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub misread: Option<String>,
    #[serde(default)]
    pub origin: Origin,
    #[serde(default = "full_confidence")]
    pub confidence: f32,
    /// Index into [`PageInput::tags`] of the innermost element that holds the word.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tag: Option<u32>,
    /// Colour of the first glyph.
    #[serde(skip)]
    pub ink: Option<[u8; 3]>,
    /// Text direction in degrees clockwise from upright.
    #[serde(skip)]
    pub angle: f32,
}

/// A digit and the next likely reading of it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Doubt {
    /// The place of the character in the word.
    pub at: u32,
    pub read: char,
    pub other: char,
    /// How much likelier the first is, as a natural logarithm.
    pub lead: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ScriptRun {
    pub start: u32,
    pub end: u32,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub lowered: bool,
    /// Set where the run belongs to the one before it, and whether it is raised against
    /// that one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inner: Option<bool>,
    /// Whether the run stands behind the one before it, which points the other way, and
    /// not over or under it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub behind: bool,
}

#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
pub struct Marks {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub underline: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub strikeout: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub highlight: bool,
}

impl Marks {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

impl Word {
    /// Exclusion for lack of visible support is different from a competing
    /// optical observation, which may still be useful for comparison.
    pub fn lacks_visible_support(&self) -> bool {
        matches!(
            self.excluded,
            Some(Exclusion::Invisible | Exclusion::NoContrast | Exclusion::Covered)
        )
    }

    fn ocr_typography(&self) -> bool {
        self.hidden || matches!(self.origin, Origin::OcrLayer | Origin::Ocr)
    }
}

fn full_confidence() -> f32 {
    1.0
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Link {
    pub rect: Rect,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uri: Option<String>,
    /// One-based target page of an internal link.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<u32>,
}

/// Local reading of one displayed raster placement. Bounds are in page coordinates.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct RasterRegion {
    pub bbox: Rect,
    /// Rejected detector strips in page coordinates. Omitted when no
    /// detector evidence is available. These can include non-text marks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rejected_strips: Option<Vec<Rect>>,
    pub status: RasterStatus,
    pub ruled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RegionKind {
    Caption,
    Footnote,
    Formula,
    ListItem,
    PageFooter,
    PageHeader,
    Picture,
    SectionHeader,
    Table,
    Text,
    Title,
    DocumentIndex,
    Code,
    CheckboxSelected,
    CheckboxUnselected,
    Form,
    KeyValueRegion,
    Chart,
    Seal,
    PageNumber,
    /// Text beside the reading flow, such as a margin note.
    Aside,
    /// One entry of a bibliography.
    Reference,
    FormulaNumber,
}

impl RegionKind {
    /// Whether the region is drawn, not written.
    pub fn pictorial(self) -> bool {
        matches!(self, Self::Picture | Self::Chart | Self::Seal)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ShapeCell {
    pub row: u32,
    pub col: u32,
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub rowspan: u32,
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub colspan: u32,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub header: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub empty: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub words: Vec<u32>,
    pub bbox: Rect,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, schemars::JsonSchema)]
pub struct TableShape {
    pub rows: u32,
    pub cols: u32,
    pub cells: Vec<ShapeCell>,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ModelRegion {
    pub kind: RegionKind,
    pub bbox: Rect,
    pub score: f32,
    /// Rank in the reading order of the page, when the model gave one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order: Option<u32>,
    /// What else the model took the same place for, with a lower score.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub also: Vec<Rival>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub table: Option<TableShape>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Rival {
    pub kind: RegionKind,
    pub score: f32,
}

impl ModelRegion {
    pub fn tabular(&self) -> bool {
        self.kind == RegionKind::Table
    }

    pub fn spelled(&self) -> bool {
        self.table
            .as_ref()
            .is_some_and(|shape| shape.cells.iter().any(|cell| !cell.words.is_empty()))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RasterStatus {
    Unread,
    NoText,
    NativeCovered,
    Recognized,
}

/// A list marker located in the source image. Both indices are word slots
/// on this page. A missing OCR marker has first == body and consumes no word.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ListMarker {
    pub first: u32,
    pub body: u32,
    pub bbox: Rect,
}

/// Studio records the position and category of PDF overlays. The rendered
/// appearance stays in the source. Never copy a value, note body, password,
/// signature payload or attachment into a text field here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum OverlayKind {
    Checkbox,
    Radio,
    TextField,
    Choice,
    Signature,
    Widget,
    Note,
    Markup,
    Redaction,
    Attachment,
    Other,
}

pub const BAR: &str = "█████";

pub const MAX_OVERLAY_ITEMS: usize = 2048;
/// Bound traversal separately. Links occupy PDF annotation slots.
pub const MAX_ANNOTATION_SLOTS: usize = 16_384;

impl OverlayKind {
    pub fn is_field(self) -> bool {
        matches!(
            self,
            Self::Checkbox
                | Self::Radio
                | Self::TextField
                | Self::Choice
                | Self::Signature
                | Self::Widget
        )
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct PageOverlay {
    /// Original zero-based PDF annotation position, including skipped links.
    pub index: u32,
    pub kind: OverlayKind,
    pub bbox: Option<Rect>,
    /// PDF flags request that the viewer omit the annotation.
    pub hidden: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Overlays {
    /// False when the inspection hit its limit or geometry could not be read.
    pub complete: bool,
    pub items: Vec<PageOverlay>,
}

/// One element of a PDF structure tree. A parent comes before its children.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Tag {
    /// Standard structure type, for example `P`, `H1`, `LI` or `TD`.
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<u32>,
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub rowspan: u32,
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub colspan: u32,
}

/// A painted digit recovered from a named, shape-equivalent tabular variant.
/// The index refers to the source PDFium character, independent of word grouping.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct GlyphReading {
    /// UTF-8 start of this digit in its owning word.
    pub byte: u32,
    pub index: u32,
    pub original: u32,
    pub value: char,
    pub bbox: Rect,
    pub font_blake3: String,
}

/// Optical evidence retained with a recovered alphabetical heading, even
/// if a later reread uses a different engine. Slot indices are page-local.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct DividerEvidence {
    pub slot: u32,
    pub before: u32,
    pub optical: char,
    pub reader: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reader_id: Option<String>,
}

/// A direct page text object hidden by a later fill, and the native word
/// slots with ink from it. Indices refer only to this source PDF page.
/// An empty slot list means the object could not be assigned. Its page
/// requires an incomplete survey even if other objects were identified.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct CoveredText {
    pub object: u32,
    pub slots: Vec<u32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, schemars::JsonSchema)]
pub struct PageInput {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub covered_text: Vec<CoveredText>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub index_letters: Vec<DividerEvidence>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overlays: Option<Overlays>,
    /// Positive count from the printable form survey. Studio inspects overlays separately.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub omitted_printable_widgets: Option<u32>,
    pub number: u32,
    /// Affine transform from original PDF user space to top-left display points.
    /// [a,b,c,d,e,f] maps (x,y) to (a*x+c*y+e, b*x+d*y+f).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pdf_to_view: Option<[f32; 6]>,
    pub width: f32,
    pub height: f32,
    /// Words in source content order.
    pub words: Vec<Word>,
    /// Raster image placements.
    pub images: Vec<Rect>,
    /// A mark of what the file stores for each of `images`. Equal marks are the
    /// same picture. Empty when the pictures were not compared.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub seals: Vec<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub raster_regions: Vec<RasterRegion>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub regions: Option<Vec<ModelRegion>>,
    /// Structure that the author of a tagged PDF declared for this page.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<Tag>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub list_markers: Vec<ListMarker>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub markers_checked: bool,
    /// Axis-aligned line segments: horizontal when `h` is ~0, vertical when `w` is ~0.
    pub rules: Vec<Rect>,
    /// Filled rectangles (cell shading, callout boxes).
    #[serde(default)]
    pub fills: Vec<Rect>,
    /// The colour of each filled rectangle on white paper, `0xRRGGBB`, in the order of `fills`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tones: Vec<u32>,
    /// Bounds of vector artwork that is not a rule or a plain fill.
    #[serde(default)]
    pub drawings: Vec<Rect>,
    #[serde(skip)]
    pub outlined: Vec<Rect>,
    /// Everything painted on the page, for the chart reader. `None` when the
    /// page has no charts to look for or too many shapes.
    #[serde(skip)]
    pub shapes: Option<Vec<librarian_charts::Shape>>,
    /// Charts read from the drawing, with word indices of this page.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub charts: Vec<librarian_charts::Chart>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub residue: Option<Vec<Rect>>,
    #[serde(skip)]
    pub frames: Vec<Rect>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unopened: bool,
    #[serde(skip)]
    pub enclosed: u32,
    /// Letters printed on different letters.
    #[serde(skip)]
    pub mixed: u32,
    /// Hidden words whose letters are drawn once more as shapes.
    #[serde(skip)]
    pub overdrawn: u32,
    /// How many words stand in a font that spells no language.
    #[serde(skip)]
    pub doubtful: u32,
    /// How many lines in images local OCR could not read.
    #[serde(skip)]
    pub missed: u32,
    #[serde(default)]
    pub links: Vec<Link>,
    /// Characters in the native text layer, and how many were undecodable.
    pub text_chars: u32,
    pub bad_chars: u32,
}

impl PageInput {
    pub fn widget_notice(&self) -> Option<String> {
        let count = self.omitted_printable_widgets.filter(|&n| n > 0)?;
        let noun = if count == 1 { "widget" } else { "widgets" };
        Some(format!(
            "Skipped {count} printable {noun}. Check the original PDF for text or graphics."
        ))
    }

    /// What to check where one thing is painted over another.
    pub fn cover_notices(&self) -> Vec<String> {
        let covered = |w: &&Word| {
            let letters = w.text.chars().filter(|c| c.is_alphanumeric()).count();
            w.excluded == Some(Exclusion::Covered)
                && w.origin != Origin::Ocr
                && letters > usize::from(w.hidden)
        };
        let mut notices = Vec::new();
        match self.words.iter().filter(covered).count() {
            0 => {}
            count => notices.push(format!(
                "{count} word(s) lie under a box painted over them and were left out of the text; the file still contains them"
            )),
        }
        if self.mixed > 0 {
            notices.push(format!(
                "{} letter(s) are printed on other letters; a word or number there may be a mixture of two",
                self.mixed
            ));
        }
        if self.overdrawn > 0 {
            notices.push(format!(
                "{} hidden word(s) are drawn once more as shapes and were left in the text; compare them with the page",
                self.overdrawn
            ));
        }
        notices
    }

    pub fn next_line(&self) -> u32 {
        let last = self.words.iter().map(|word| word.line).max();
        last.map_or(0, |line| line.saturating_add(1))
    }

    /// Whether the file states a text of the page, more than a stamp or a page
    /// number on a scan.
    fn typed(&self) -> bool {
        let mut typed = (self.words.iter())
            .filter(|w| w.origin == Origin::Native && w.excluded.is_none() && !w.hidden);
        typed.nth(7).is_some()
    }

    fn insets(&self) -> Vec<Rect> {
        if !self.typed() {
            return Vec::new();
        }
        self.raster_regions
            .iter()
            .map(|region| region.bbox)
            .filter(|bbox| bbox.area() < 0.4 * self.width * self.height)
            .collect()
    }

    /// Decide on the original placement, not on the output of earlier crops.
    /// Count vertical support independently of PDF line ids (often one per run).
    pub fn needs_reading(&self, region: Rect) -> bool {
        if !(region.finite() && region.area() > 0. && region.area().is_finite()) {
            return false;
        }
        let sheet = region.area() >= 0.4 * self.width * self.height;
        let mut rows = Vec::new();
        for w in &self.words {
            if w.excluded.is_none()
                && matches!(w.origin, Origin::Native | Origin::OcrLayer)
                && w.bbox.finite()
                && w.bbox.area() > 0.
                && !w.rotated
                && region.contains_center(&w.bbox)
                // An inferred digit alone cannot establish raster coverage.
                && (w.tabular_digits.is_empty() || w.corroborated)
                && !w.text.contains('\u{fffd}')
                && w.text.contains(char::is_alphanumeric)
            {
                // Visible text can be answers typed on top of a scanned
                // form. It supplies no evidence that the form was read.
                if !sheet || w.hidden || w.origin == Origin::OcrLayer {
                    rows.push(w.bbox);
                }
            }
        }
        if rows.is_empty() {
            return true;
        }
        // A compact label can fill a small placement, but neither a stamp nor a
        // long connected title establishes coverage of a sheet.
        if !sheet && rows.iter().any(|r| r.h >= 0.35 * region.h) {
            return false;
        }
        rows.sort_unstable_by(|a, b| a.cy().total_cmp(&b.cy()));
        let mut last = rows[0];
        let mut lines = 1;
        let mut interior = 0;
        for &r in &rows {
            let y = (r.cy() - region.y) / region.h;
            if (0.1..0.9).contains(&y) {
                interior += 1;
            }
            if r.cy() - last.cy() >= 0.75 * r.h.max(last.h) {
                lines += 1;
                last = r;
            }
        }
        if sheet {
            lines < 3 || interior < 4 || rows.len() < 8
        } else {
            lines < 2 || interior == 0
        }
    }

    /// Scope native hidden text once, before OCR can mistake proximity for
    /// confirmation. Preserve every original slot, including any more specific
    /// exclusion. Legacy extraction outside Studio keeps its own policy.
    pub fn screen_invisible(&mut self) {
        let layer = self.has_hidden_ocr_layer();
        for word in &mut self.words {
            if word.hidden
                && word.origin == Origin::Native
                && word.excluded.is_none()
                && !(layer
                    && word.bbox.finite()
                    && word.bbox.w > 0.0
                    && word.bbox.h > 0.0
                    && (0.0..self.width).contains(&word.bbox.cx())
                    && (0.0..self.height).contains(&word.bbox.cy())
                    && self.images.iter().any(|r| r.contains_center(&word.bbox)))
            {
                word.excluded = Some(Exclusion::Invisible);
            }
        }
    }

    /// Older miners marked an embedded OCR layer only as invisible text.
    pub fn has_hidden_ocr_layer(&self) -> bool {
        let embedded = self.words.iter().filter(|w| w.origin != Origin::Ocr);
        let total = embedded.clone().count();
        !self.images.is_empty()
            && total >= 8
            && embedded.filter(|w| w.hidden).count() * 5 >= total * 4
    }

    pub fn readable(&self, w: &Word, layer: bool) -> bool {
        w.excluded.is_none()
            && (!w.hidden
                || w.origin == Origin::OcrLayer
                || layer && self.images.iter().any(|i| i.contains_center(&w.bbox)))
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, schemars::JsonSchema)]
pub struct OutlineItem {
    pub level: u8,
    pub title: String,
    /// One-based page.
    pub page: u32,
    /// Target y on the page (top-left origin), when the destination has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y: Option<f32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, schemars::JsonSchema)]
pub struct DocumentInput {
    pub format: String,
    pub fonts: Vec<Font>,
    pub pages: Vec<PageInput>,
    /// The author's own bookmarks: declared headings with levels.
    #[serde(default)]
    pub outline: Vec<OutlineItem>,
}

#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    PartialOrd,
    Ord,
    Serialize,
    Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Title,
    Heading,
    Paragraph,
    ListItem,
    Table,
    Formula,
    Code,
    Caption,
    Footnote,
    Picture,
    Header,
    Footer,
    PageNumber,
    /// Text that is not visible on the page or not part of the reading flow.
    Hidden,
}

impl Role {
    /// Retained in the model but omitted from reader output.
    pub fn furniture(self) -> bool {
        matches!(
            self,
            Role::Header | Role::Footer | Role::PageNumber | Role::Hidden
        )
    }

    pub fn name(self) -> &'static str {
        match self {
            Role::Title => "title",
            Role::Heading => "heading",
            Role::Paragraph => "paragraph",
            Role::ListItem => "list_item",
            Role::Table => "table",
            Role::Formula => "formula",
            Role::Code => "code",
            Role::Caption => "caption",
            Role::Footnote => "footnote",
            Role::Picture => "picture",
            Role::Header => "header",
            Role::Footer => "footer",
            Role::PageNumber => "page_number",
            Role::Hidden => "hidden",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Cell {
    pub row: u32,
    pub col: u32,
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub rowspan: u32,
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub colspan: u32,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub header: bool,
    pub text: String,
    pub bbox: Rect,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub words: Vec<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub spans: Vec<Span>,
}

fn one() -> u32 {
    1
}

fn is_one(value: &u32) -> bool {
    *value == 1
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Edit {
    Inserted,
    Deleted,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Change {
    pub edit: Edit,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub author: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub date: String,
}

/// Inline styling over a byte range of an element's text.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Span {
    pub start: u32,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub superscript: bool,
    pub end: u32,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub bold: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub italic: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub code: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub subscript: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub underline: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub strikeout: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub highlight: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub change: Option<Change>,
}

/// Where the evidence for an element's role came from.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Evidence {
    /// Geometry and typography measured on the document.
    #[default]
    Layout,
    /// Lines drawn in the file (table grids).
    Ruling,
    /// Declared by the author in the file's bookmarks or structure tags.
    Declared,
    /// Worked out from the drawing of a chart.
    Geometry,
    Model,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Element {
    /// Retained crop of this picture when the library publishes a reading edition.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_asset: Option<String>,
    pub id: String,
    pub page: u32,
    pub role: Role,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<u8>,
    pub text: String,
    pub bbox: Rect,
    /// Document-wide reading order.
    pub order: u32,
    /// An OCR display line demoted by the heading classifier. The measured
    /// font weight stays independent of emphasis in the Markdown projection.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub display: bool,
    pub font_size: f32,
    #[serde(default)]
    pub bold: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub spans: Vec<Span>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cells: Vec<Cell>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub formula: Option<Formula>,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub rows: u32,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub cols: u32,
    /// The data of a drawn chart. `text` keeps the printed words of the drawing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chart: Option<Box<librarian_charts::Chart>>,
    /// The element continues in the next body element (often across a page break).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub continues: bool,
    /// When continuing, the next element completes a word: join without a space.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub tight: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stacked: bool,
    /// An entry of a printed list of contents: a title and the page it stands on.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub contents: bool,
    /// A picture that an earlier page shows at the same place, such as a logo.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub repeated: bool,
    pub origin: Origin,
    #[serde(default)]
    pub evidence: Evidence,
    pub confidence: f32,
    /// Indices into the page's word list. Omitted from compact output.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub words: Vec<u32>,
}

impl Element {
    /// Whether the text runs past the element: it belongs to the pages, not to
    /// what they say.
    pub fn aside(&self) -> bool {
        self.role.furniture() || self.repeated
    }
}

fn is_zero(value: &u32) -> bool {
    *value == 0
}

/// Processing depth a page needs after deterministic reconstruction.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    PartialOrd,
    Ord,
    Serialize,
    Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Tier {
    /// Native text and layout were reconstructed with confidence; no model needed.
    Deterministic,
    /// Structure is uncertain; a model should choose between explicit candidates.
    Review,
    /// Meaningful visual content needs a description from a vision model.
    Vision,
    /// No usable text layer; local OCR is required.
    Ocr,
}

impl Tier {
    pub fn name(self) -> &'static str {
        match self {
            Tier::Deterministic => "deterministic",
            Tier::Review => "review",
            Tier::Vision => "vision",
            Tier::Ocr => "ocr",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Route {
    pub page: u32,
    pub tier: Tier,
    pub reasons: Vec<String>,
    /// Regions that need the tier's attention; empty means the whole page.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub regions: Vec<Rect>,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct PageSummary {
    pub number: u32,
    pub width: f32,
    pub height: f32,
    pub words: u32,
    pub tier: Tier,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Stats {
    pub pages: u32,
    pub words: u32,
    pub elements: u32,
    pub body_font_size: f32,
    /// Typical baseline pitch as a multiple of font size.
    pub line_pitch: f32,
    /// Words not represented by any element. Must be zero.
    pub unassigned_words: u32,
    /// Words represented more than once. Must be zero.
    pub duplicated_words: u32,
    /// Non-space characters in the source words and in the element texts.
    /// `chars_out + hyphens_removed` must equal `chars_in`.
    pub chars_in: u64,
    pub chars_out: u64,
    pub hyphens_removed: u32,
    pub hyphens_kept: u32,
    pub roles: std::collections::BTreeMap<String, u32>,
    pub tiers: std::collections::BTreeMap<String, u32>,
    /// Pages laid out from their words alone because the first layout failed,
    /// lost a word or doubled one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub simplified_pages: Vec<u32>,
}

impl Stats {
    /// Every word and every character of the source is accounted for exactly once.
    pub fn accounted(&self) -> bool {
        self.unassigned_words == 0
            && self.duplicated_words == 0
            && self.chars_in == self.chars_out + self.hyphens_removed as u64
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ReadingFigure {
    pub caption_order: u32,
    /// Measured source elements represented by the printed illustration.
    pub source_orders: Vec<u32>,
    /// Retained composite image followed by its native, selectable callouts.
    pub parts: Vec<Element>,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Document {
    pub schema: String,
    pub format: String,
    pub pages: Vec<PageSummary>,
    pub elements: Vec<Element>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reading_figures: Vec<ReadingFigure>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hierarchy: Option<Hierarchy>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub references: Vec<CrossReference>,
    /// The sums that the numbers of the tables obey.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sums: Vec<sums::TableSums>,
    /// Invoice data that the file carries beside its pages.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub invoice: Option<Box<invoice::Invoice>>,
    /// The digital signatures of the file, in the order in which they were made.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub signatures: Vec<signature::Signature>,
    /// Earlier states of a PDF whose text differs, the latest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub earlier: Vec<Earlier>,
    pub routing: Vec<Route>,
    pub stats: Stats,
}

impl Document {
    pub fn doubt(&mut self, page: usize, reason: String) {
        let Some(route) = self.routing.get_mut(page) else {
            return;
        };
        if route.tier == Tier::Deterministic {
            route.reasons.clear();
        }
        route.reasons.insert(0, reason);
        if let Some(count) = self.stats.tiers.get_mut(route.tier.name()) {
            *count = count.saturating_sub(1);
        }
        route.tier = Tier::Review;
        let tiers = &mut self.stats.tiers;
        *tiers.entry(route.tier.name().into()).or_default() += 1;
        tiers.retain(|_, count| *count > 0);
        if let Some(summary) = self.pages.get_mut(page) {
            summary.tier = route.tier;
        }
    }

    pub fn source_element(&self, order: u32) -> Option<&Element> {
        self.elements.get(order as usize).or_else(|| {
            self.reading_figures
                .iter()
                .flat_map(|figure| &figure.parts)
                .find(|part| part.order == order)
        })
    }

    /// Drop word indices for compact serialization.
    pub fn without_word_refs(mut self) -> Self {
        for element in self.elements.iter_mut().chain(
            self.reading_figures
                .iter_mut()
                .flat_map(|figure| &mut figure.parts),
        ) {
            element.words.clear();
            for cell in &mut element.cells {
                cell.words.clear();
            }
            if let Some(chart) = &mut element.chart {
                chart.revise(Vec::clear);
            }
        }
        self
    }
}
