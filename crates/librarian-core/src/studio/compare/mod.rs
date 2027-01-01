//! Read-only comparison of two Studio projections. The caller pins both
//! source files, base maps and revisions. Matching a page never substitutes
//! for comparing its words, crops, annotations and rendered appearance.
mod align;
mod cells;
mod marks;
mod order;
mod passages;
mod sequence;

use super::{Block, Layer, SourceMap};
use crate::layout::{Origin, Rect, Role};
use align::Index;
use schemars::JsonSchema;
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Serialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Link {
    SameSource,
    ExactText,
    SharedPassages,
    Tentative,
    Unpaired,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct PageMatch {
    /// PDF page numbers start at one. A missing side is unpaired.
    pub left: Option<u32>,
    pub right: Option<u32>,
    pub basis: Link,
    pub reordered: bool,
    /// More than one equally supported relative order.
    pub order_uncertain: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    LeftOnly,
    RightOnly,
    Moved,
    Reflow,
    Placement,
    Structure,
    Picture,
    Rewrite,
    Spacing,
    CellValue,
    /// Equal projected text with a changed strikeout, underline or highlight.
    TextMarks,
    TableReview,
    OcrReading,
    OcrEvidence,
    /// Equal visible text with a difference in edits or excluded source words.
    SourceEvidence,
    OrderReview,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct WordRef {
    /// Zero-based index in this source page's word array.
    pub index: u32,
    pub bbox: Rect,
    pub origin: Origin,
    pub hidden: bool,
    pub corroborated: bool,
    /// Older OCR evidence can lack a recorded score. A measured zero is retained.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub confidence: Option<f32>,
}

/// Active marks over one exact interval of the current reading.
#[derive(Clone, Copy, Debug, Serialize, JsonSchema)]
pub struct TextMarks {
    pub strikeout: bool,
    pub underline: bool,
    pub highlight: bool,
}

impl TextMarks {
    fn from_style(style: u8) -> Self {
        use crate::layout::render::marks::{HIGHLIGHT, STRUCK, UNDERLINE};
        Self {
            strikeout: style & STRUCK != 0,
            underline: style & UNDERLINE != 0,
            highlight: style & HIGHLIGHT != 0,
        }
    }
}

/// Nonprinting PDF words are separate evidence. A box intersection cannot
/// establish cell membership and must never supply the missing reading.
#[derive(Debug, Serialize, JsonSchema)]
pub struct HiddenOverlap {
    /// Total invisible word centres in the source cell rectangle.
    pub total: usize,
    /// Up to 48 zero-based source word slots. No excluded text is copied.
    pub slots: Vec<u32>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Passage {
    pub page: u32,
    pub block_id: String,
    pub role: Role,
    pub layer: Layer,
    pub edited: bool,
    /// Zero-based [row, column], if this passage addresses a cell.
    pub cell: Option<[u32; 2]>,
    /// Half-open UTF-8 byte range in the projected block or cell text.
    /// For an insertion one side has an empty range at the insertion point.
    pub bytes: [usize; 2],
    /// The exact projected mark state on each side of a text_marks change.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub marks: Option<TextMarks>,
    pub excerpt: String,
    pub clipped: bool,
    /// Projected block position, independent of where it was originally printed.
    pub placement: Rect,
    /// Original PDF points from the top left. Never inferred from a manual edit.
    pub source_bbox: Option<Rect>,
    /// Original word slots, if the span could be aligned.
    pub words: Vec<WordRef>,
    pub more_words: usize,
    /// Geometry-only warning, independent of the visible reading and words.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hidden_overlap: Option<HiddenOverlap>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Change {
    pub kind: Kind,
    pub left: Option<Passage>,
    pub right: Option<Passage>,
    /// Inspect the source before relying on this pairing or OCR reading.
    pub uncertain: bool,
}

#[derive(Debug, Default, Serialize, JsonSchema)]
pub struct Comparison {
    pub pages: Vec<PageMatch>,
    pub matched_blocks: usize,
    pub counts: BTreeMap<Kind, usize>,
    /// Totals include entries beyond the detail budget.
    pub omitted: usize,
    pub changes: Vec<Change>,
    /// Replace layout and unchanged-reading evidence first, even when a changed word
    /// occurs at the very end of a long document.
    #[serde(skip)]
    secondary_details: Vec<usize>,
}

impl Comparison {
    fn record(
        &mut self,
        kind: Kind,
        uncertain: bool,
        detail: impl FnOnce() -> (Option<Passage>, Option<Passage>),
    ) {
        *self.counts.entry(kind).or_default() += 1;
        let secondary = matches!(
            kind,
            Kind::Placement
                | Kind::Reflow
                | Kind::Structure
                | Kind::OrderReview
                | Kind::OcrEvidence
                | Kind::SourceEvidence
        );
        let slot = if self.changes.len() >= 4096 {
            self.omitted += 1;
            if secondary {
                return;
            }
            let Some(at) = self.secondary_details.pop() else {
                return;
            };
            Some(at)
        } else {
            None
        };
        let (left, right) = detail();
        let change = Change {
            kind,
            left,
            right,
            uncertain,
        };
        if let Some(at) = slot {
            self.changes[at] = change;
        } else {
            if secondary {
                self.secondary_details.push(self.changes.len());
            }
            self.changes.push(change);
        }
    }
}

/// Use stable block identities only when the two verified, immutable base
/// maps are identical. An extraction of the same PDF can segment it differently.
/// Returns None for a projection containing an invalid page address.
pub fn compare(left: &SourceMap, right: &SourceMap, same_base: bool) -> Option<Comparison> {
    compare_with_crops(left, right, same_base, |_| {})
}

/// A matched pair on paired pages with the same original PDF crop.
/// It can contain different ink even if the asset keys match.
pub struct CropPair<'a> {
    pub page: u32,
    pub left: &'a str,
    pub right: &'a str,
    pub crop: Rect,
    pub uncertain: bool,
}

/// Capture source crops before detail limits. This observation has no
/// effect on passage matching, spelling, placement, or edit history.
pub fn compare_with_crops<'a>(
    left: &'a SourceMap,
    right: &'a SourceMap,
    same_base: bool,
    mut observe: impl FnMut(CropPair<'a>),
) -> Option<Comparison> {
    let mut vocabulary = std::collections::HashMap::new();
    let (a, b) = (
        Index::new(left, &mut vocabulary)?,
        Index::new(right, &mut vocabulary)?,
    );
    drop(vocabulary);
    let m = align::match_documents(
        &a,
        &b,
        same_base && left.source.blake3 == right.source.blake3,
    );
    let mut out = Comparison {
        pages: m.pages,
        ..Comparison::default()
    };
    // A wholly unpaired page already has one record. A split page can
    // contain BOTH aligned passages and changes. Keep every leftover.
    let has_pair = |idx: &Index, matches: &[Option<usize>]| {
        idx.pages
            .iter()
            .map(|ids| ids.iter().any(|&i| matches[i].is_some()))
            .collect::<Vec<_>>()
    };
    let hidden = std::cell::OnceCell::new();
    let partial = has_pair(&a, &m.left);
    let mut paired = has_pair(&b, &m.right);
    for (i, x) in a.lines.iter().copied().enumerate() {
        let page = &out.pages[(x.element.page - 1) as usize];
        let Some(j) = m.left[i] else {
            if page.right.is_some() || partial[(x.element.page - 1) as usize] {
                out.record(Kind::LeftOnly, true, || {
                    (Some(passages::whole(left, x)), None)
                });
            }
            continue;
        };
        let y = b.lines[j];
        out.matched_blocks += 1;
        let uncertain = m.uncertain[i] || matches!(page.basis, Link::Tentative | Link::Unpaired);
        let detached = page.right != Some(y.element.page);
        let known = m.witnessed[i] && !uncertain;
        let block = || {
            (
                Some(passages::whole(left, x)),
                Some(passages::whole(right, y)),
            )
        };
        if m.order[i] == order::Order::Ambiguous {
            out.record(Kind::OrderReview, true, block);
        } else if m.order[i] == order::Order::Displaced {
            out.record(
                if known {
                    Kind::Moved
                } else {
                    Kind::OrderReview
                },
                !known,
                block,
            );
        } else if detached {
            out.record(Kind::Reflow, !known, block);
        } else if x.element.bbox != y.element.bbox
            && (same_base || x.element.text == y.element.text)
        {
            out.record(Kind::Placement, uncertain, block);
        }
        let (e, f) = (&x.element, &y.element);
        if (
            x.layer,
            e.role,
            e.level,
            x.indent,
            e.bold,
            e.continues,
            e.tight,
        ) != (
            y.layer,
            f.role,
            f.level,
            y.indent,
            f.bold,
            f.continues,
            f.tight,
        ) {
            out.record(Kind::Structure, uncertain, block);
        }
        if !detached
            && let Some(crop) = x.crop
            && Some(crop) == y.crop
            && e.role == Role::Picture
            && f.role == Role::Picture
        {
            observe(CropPair {
                page: e.page,
                left: &e.id,
                right: &f.id,
                crop,
                uncertain,
            });
        }
        if x.crop != y.crop || e.image_asset != f.image_asset {
            out.record(Kind::Picture, uncertain, block);
        }
        if e.role == Role::Table || f.role == Role::Table {
            if let Some(pairs) = cells::paired(e, f) {
                // Two unrelated grids may occupy the same place and share
                // dimensions. Blank cells do not corroborate a match.
                let stable = e
                    .cells
                    .iter()
                    .filter(|c| !c.text.trim().is_empty())
                    .count()
                    .min(f.cells.iter().filter(|c| !c.text.trim().is_empty()).count());
                let changed = pairs.iter().filter(|(l, r)| l.text != r.text).count();
                let weak_grid = !same_base && changed.saturating_mul(2) > stable;
                let (ha, hb) = hidden
                    .get_or_init(|| (passages::Hidden::new(left), passages::Hidden::new(right)));
                for (u, v) in pairs {
                    if u.text == v.text {
                        passages::marks(&mut out, left, x, right, y, Some((u, v)));
                    }
                    let hu = ha.inside(e.page, u.bbox);
                    let hv = hb.inside(f.page, v.bbox);
                    let (edited_left, edited_right) =
                        (passages::replaced(x, u), passages::replaced(y, v));
                    let projected = edited_left || edited_right;
                    let overlap = hu.clone().next().is_some() || hv.clone().next().is_some();
                    let a = passages::cell_evidence(left, x, u);
                    let b = passages::cell_evidence(right, y, v);
                    let optical =
                        passages::has_optical(a.clone()) || passages::has_optical(b.clone());
                    let kind = if u.text != v.text {
                        Kind::CellValue
                    } else if edited_left != edited_right
                        || (overlap
                            && hu
                                .clone()
                                .map(|(_, w)| &w.text)
                                .ne(hv.clone().map(|(_, w)| &w.text)))
                    {
                        // A source-only dispute can yield its detail slot to a
                        // later value change. An unpairable grid cannot.
                        Kind::SourceEvidence
                    } else if !projected && optical && a.ne(b) {
                        Kind::OcrEvidence
                    } else {
                        continue;
                    };
                    out.record(
                        kind,
                        uncertain
                            || overlap
                            || projected
                            || weak_grid
                            || optical
                            || passages::optical(x)
                            || passages::optical(y),
                        || {
                            (
                                Some(passages::cell(left, x, u, hu)),
                                Some(passages::cell(right, y, v, hv)),
                            )
                        },
                    );
                }
            } else if e.rows != f.rows
                || e.cols != f.cols
                || e.cells.len() != f.cells.len()
                || e.cells.iter().zip(&f.cells).any(|(a, b)| {
                    (a.row, a.col, a.rowspan, a.colspan, a.header, &a.text)
                        != (b.row, b.col, b.rowspan, b.colspan, b.header, &b.text)
                        || (a.spans != b.spans
                            && marks::differences(&a.text, &a.spans, &b.spans)
                                .next()
                                .is_some())
                })
            {
                out.record(Kind::TableReview, true, block);
            } else if e.cells.is_empty() && f.cells.is_empty() {
                passages::diff(&mut out, left, x, right, y, uncertain);
            }
        } else {
            passages::diff(&mut out, left, x, right, y, uncertain);
        }
    }
    for p in &out.pages {
        if let (Some(_), Some(j)) = (p.left, p.right) {
            paired[(j - 1) as usize] = true;
        }
    }
    for (j, y) in b.lines.iter().copied().enumerate() {
        if m.right[j].is_none() && paired[(y.element.page - 1) as usize] {
            out.record(Kind::RightOnly, true, || {
                (None, Some(passages::whole(right, y)))
            });
        }
    }
    Some(out)
}
