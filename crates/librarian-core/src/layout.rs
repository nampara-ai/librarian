//! Format-independent layout model: positioned words in, typed elements out.
//!
//! Miners (PDFium, OCR, Office XML, HTML) emit [`DocumentInput`]. Deterministic
//! reconstruction turns it into a [`Document`] of ordered, typed elements with a
//! per-page routing decision that says where intelligence is actually needed.
//! Coordinates are PDF points with a top-left origin. No I/O happens here.
use serde::{Deserialize, Serialize};

mod arbiter;
mod aside;
pub mod bidi;
mod blocks;
mod bookmarks;
mod examples;
pub mod finder;
mod geom;
mod guide;
mod judge;
mod lattice;
mod legend;
mod marks;
mod numbering;
mod outline;
mod reconstruct;
mod regions;
pub(crate) mod render;
pub mod tables;
#[cfg(test)]
mod tests;
mod text;
pub mod traits;
mod turns;
mod typewriter;

pub use geom::Rect;
pub use guide::table_extent;
pub use judge::{
    FACE as SCAN_FACE_FEATURES, bold as scan_weight_score, italic as scan_slant_score,
};
pub use marks::mark_words;
pub(crate) use reconstruct::MarginRow;
pub use reconstruct::{Survey, observe, plans, reconstruct, survey};
pub use render::{
    CellSlot, RenderOptions, TableProjection, markdown, markdown_with_locations,
    markdown_with_pages, markdown_with_sources,
};

pub(crate) use text::ends_with_break_hyphen;

pub const SCHEMA: &str = "librarian-layout-v2";

#[derive(Debug, Clone, Default, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Font {
    pub name: String,
    pub bold: bool,
    pub italic: bool,
    pub mono: bool,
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
    /// Repeated drawing of glyphs in another native slot on this page.
    /// The argument is the zero-based index of the full reading.
    Coincident(u32),
    /// Nonprinting PDF words without a supported embedded OCR layer.
    Invisible,
    NoContrast,
    /// Unplaced OCR over an already transcribed sheet.
    UnanchoredOcr,
    /// Visible pixels do not support the underlying text in a filled box.
    Covered,
    Undecodable,
    Filled,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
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
    #[serde(default)]
    pub origin: Origin,
    #[serde(default = "full_confidence")]
    pub confidence: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ScriptRun {
    pub start: u32,
    pub end: u32,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub lowered: bool,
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
    /// The slot records a second painting of another word. It is
    /// evidence for that reading, never a second editable reading.
    pub fn repeated_paint(&self) -> bool {
        matches!(self.excluded, Some(Exclusion::Coincident(_)))
    }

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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub table: Option<TableShape>,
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

/// A painted digit recovered from a named, shape-equivalent tabular variant.
/// The index refers to the source PDFium character, independent of word grouping.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct GlyphReading {
    /// UTF-8 start of this digit in its owning word.
    pub byte: u32,
    pub index: u32,
    pub original: u32,
    pub value: char,
    pub bbox: Rect,
    pub font_blake3: String,
}

/// A local reading of one missing ligature. The word keeps its native
/// slot, face and geometry, with optical origin and the reader's score.
/// Both rectangles use displayed page points.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct LigatureReading {
    pub slot: u32,
    pub original: String,
    pub byte: u32,
    pub observed: String,
    pub reader: String,
    pub window: Rect,
    pub optical: Rect,
    pub confidence: f32,
}

impl LigatureReading {
    /// Only the unknown character may expand. Surviving letters, including
    /// case, must agree exactly. Never infer a spelling from a dictionary.
    pub fn replacement(original: &str, observed: &str) -> Option<usize> {
        let (prefix, suffix) = original.split_once(char::REPLACEMENT_CHARACTER)?;
        if !(4..=48).contains(&(prefix.len() + suffix.len()))
            || !prefix
                .bytes()
                .chain(suffix.bytes())
                .all(|b| b.is_ascii_alphabetic())
        {
            return None;
        }
        let inserted = observed.strip_prefix(prefix)?.strip_suffix(suffix)?;
        matches!(inserted, "ff" | "fi" | "fl" | "ffi" | "ffl").then_some(prefix.len())
    }

    /// A matching word alone cannot authenticate a detached observation.
    pub fn matches(&self, slot: u32, w: &Word) -> bool {
        let a = w.bbox;
        let b = self.optical;
        let area = a.intersection_area(&b);
        let within = |r: Rect| {
            r.x >= self.window.x - 0.01
                && r.y >= self.window.y - 0.01
                && r.right() <= self.window.right() + 0.01
                && r.bottom() <= self.window.bottom() + 0.01
        };
        self.slot == slot
            && self.observed == w.text
            && self.confidence == w.confidence
            && (0.99..=1.).contains(&self.confidence)
            && !self.reader.trim().is_empty()
            && Self::replacement(&self.original, &w.text) == Some(self.byte as usize)
            && w.origin == Origin::Ocr
            && w.excluded.is_none()
            && !w.hidden
            && !w.rotated
            && !w.leftward
            && w.quarter_turns == 0
            && !w.hyphen
            && w.scripts.is_empty()
            && w.superscript_start.is_none()
            && w.tabular_digits.is_empty()
            && w.marks.is_empty()
            && a.finite()
            && b.finite()
            && self.window.finite()
            && a.area() > 0.
            && b.area() > 0.
            && a.contains_center(&b)
            && b.contains_center(&a)
            && within(a)
            && within(b)
            && area >= 0.90 * a.area()
            && area * 3. >= 2. * b.area()
    }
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

/// One opaque rectangular subpath in displayed page coordinates. Only kept on
/// pages with repeated colors and potential legend keys. A drawing, on its
/// own, never supplies a number.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ColorBox {
    pub bbox: Rect,
    pub rgb: [u8; 3],
}
/// Evidence for one rectangular subpath under the page's compositing rules.
/// The declared ink is not proof that a segment reaches both its endpoints.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct PaintObservation {
    /// Zero-based page object ordinal followed by ordinals in nested forms.
    pub object_path: Vec<u32>,
    pub subpath: u32,
    pub declared: ColorBox,
    pub outcome: PaintOutcome,
    pub measured: Option<[u8; 3]>,
    pub samples: u32,
    pub matching: u32,
    pub rows: u32,
    /// Matching rows in the better of the first two interior pixel columns at each end.
    pub left: u32,
    pub right: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PaintOutcome {
    Observed,
    NoFrame,
    OutsidePage,
    InsufficientPixels,
    NonOpaque,
    Mixed,
    Pale,
    ObscuredEnd,
}

impl ColorBox {
    pub fn swatch(&self) -> bool {
        (2.5..=18.).contains(&self.bbox.h)
            && (self.bbox.w - self.bbox.h).abs() <= 0.18 * self.bbox.h
    }
}

/// Verified against the restored source. These are zero-based original
/// PDFium indices, not word offsets in reconstructed text.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ClipReading {
    pub trigger: u32,
    pub objects: Vec<u32>,
    pub characters: Vec<u32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, schemars::JsonSchema)]
pub struct PageInput {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clip_reading: Option<ClipReading>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ligature: Option<LigatureReading>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub color_boxes: Vec<ColorBox>,
    /// Interior colors measured on the composite page at closed path
    /// locations. Includes neutral fills. These are never redaction masks.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rendered_boxes: Vec<ColorBox>,
    /// Composite observations including failed samples, in source color group order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paint_observations: Vec<PaintObservation>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub covered_text: Vec<CoveredText>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub index_letters: Vec<DividerEvidence>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overlays: Option<Overlays>,
    /// Positive count from the printable form survey. Studio inspects overlays separately.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub omitted_printable_widgets: Option<u32>,
    /// Text objects removed from the extraction view because their complete
    /// bounds fall outside their own verified clipping paths.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub omitted_clipped_runs: Option<u32>,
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
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub raster_regions: Vec<RasterRegion>,
    /// Rejections from an accepted whole-page font recovery, in source
    /// coordinates. The rendered page is not a placed image in the PDF.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recovery_rejected_strips: Option<Vec<Rect>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub regions: Option<Vec<ModelRegion>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub list_markers: Vec<ListMarker>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub markers_checked: bool,
    /// Axis-aligned line segments: horizontal when `h` is ~0, vertical when `w` is ~0.
    pub rules: Vec<Rect>,
    /// Filled rectangles (cell shading, callout boxes).
    #[serde(default)]
    pub fills: Vec<Rect>,
    /// Bounds of vector artwork that is not a rule or a plain fill.
    #[serde(default)]
    pub drawings: Vec<Rect>,
    #[serde(skip)]
    pub outlined: Vec<Rect>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub residue: Option<Vec<Rect>>,
    #[serde(skip)]
    pub frames: Vec<Rect>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unopened: bool,
    /// The contrast pass saw a blank rendering despite ordinary text in
    /// the file. False also covers pages that needed no contrast pass.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub blank_text_preview: bool,
    #[serde(default)]
    pub links: Vec<Link>,
    /// Characters in the native text layer, and how many were undecodable.
    pub text_chars: u32,
    pub bad_chars: u32,
}

impl PageInput {
    pub fn source_notices(&self) -> impl Iterator<Item = String> {
        self.widget_notice().into_iter()
        .chain(self.omitted_clipped_runs.filter(|&n| n>0).map(|n|format!("Excluded fully clipped text objects ({n}). Check the visible reading against the original page.")))
        .chain(self.blank_text_preview.then(|| {
            "The text layer contains words, but the preview was blank. Compare this page in a second viewer before relying on it.".to_owned()
        }))
    }

    pub fn widget_notice(&self) -> Option<String> {
        let count = self.omitted_printable_widgets.filter(|&n| n > 0)?;
        let noun = if count == 1 { "widget" } else { "widgets" };
        Some(format!(
            "Skipped {count} printable {noun}. Check the original PDF for text or graphics."
        ))
    }

    pub fn next_line(&self) -> u32 {
        let last = self.words.iter().map(|word| word.line).max();
        last.map_or(0, |line| line.saturating_add(1))
    }

    fn insets(&self) -> Vec<Rect> {
        let typed = self
            .words
            .iter()
            .filter(|w| w.origin == Origin::Native && w.excluded.is_none() && !w.hidden)
            .count();
        if typed < 8 {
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

    /// Includes evidence retained outside the reading, even after local OCR.
    pub fn has_covered_text(&self) -> bool {
        self.words
            .iter()
            .any(|w| w.excluded == Some(Exclusion::Covered))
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
        // A ligature observation occupies an original embedded slot.
        // It must not change the fraction of invisible embedded text.
        let mut hidden = 0usize;
        let mut total = 0usize;
        if self.images.is_empty() {
            return false;
        }
        for (i, w) in self.words.iter().enumerate() {
            if w.origin != Origin::Ocr
                || self
                    .ligature
                    .as_ref()
                    .is_some_and(|v| v.slot as usize == i && v.matches(v.slot, w))
            {
                total += 1;
                hidden += usize::from(w.hidden);
            }
        }
        total >= 8 && hidden * 5 >= total * 4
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
    /// A repeated chart key is a reference to a printed header in this row.
    /// The referenced column alone owns the words, text and styling.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub legend_col: Option<u32>,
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
    /// Declared by the author in the file's bookmarks.
    Declared,
    Model,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Element {
    /// ID of the picture owning these color-keyed labels. Each word still
    /// belongs to exactly one element.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_figure: Option<String>,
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
    #[serde(default, skip_serializing_if = "is_zero")]
    pub rows: u32,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub cols: u32,
    /// The element continues in the next body element (often across a page break).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub continues: bool,
    /// When continuing, the next element completes a word: join without a space.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub tight: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stacked: bool,
    pub origin: Origin,
    #[serde(default)]
    pub evidence: Evidence,
    pub confidence: f32,
    /// Indices into the page's word list. Omitted from compact output.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub words: Vec<u32>,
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
    pub routing: Vec<Route>,
    pub stats: Stats,
}

impl Document {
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
            // Do not let removal of illegal word references turn an invalid
            // grid into an apparently valid projection.
            let valid = element.legend_owners().is_ok();
            element.words.clear();
            for cell in &mut element.cells {
                if !valid {
                    cell.legend_col = None;
                }
                cell.words.clear();
            }
        }
        self
    }
}
