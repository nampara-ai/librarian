//! A link is only a geometric hint about the original print. Never read a
//! widget value, synthesize a label, or change the role of a printed word.
use super::{Kind, PageInput, Rect, Widget};
use librarian_core::layout::{Origin, Word};
use serde::Serialize;
use std::ops::Range;

#[derive(Serialize, schemars::JsonSchema)]
#[schemars(rename = "Hint")]
pub(super) struct Hint<P> {
    /// Position of the printed words relative to this widget.
    placement: P,
    /// Zero-based source indices on this page in blocks.json, before edits.
    word_indices: Vec<usize>,
}

#[derive(Clone, Copy, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Placement {
    Above,
    Below,
    Left,
}

// Older clients validate the placement against a closed enum. Apply the
// restriction only after all candidates have competed for ownership.
#[derive(Serialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(rename = "Placement")]
pub enum LegacyPlacement {
    Above,
    Left,
}

pub(super) trait Contract: Sized {
    type Version;
    const SCHEMA: Self::Version;
    fn project(placement: Placement) -> Option<Self>;
}

impl Contract for LegacyPlacement {
    type Version = &'static str;
    const SCHEMA: Self::Version = "librarian.forms.v1";

    fn project(placement: Placement) -> Option<Self> {
        match placement {
            Placement::Above => Some(Self::Above),
            Placement::Left => Some(Self::Left),
            Placement::Below => None,
        }
    }
}

impl Contract for Placement {
    type Version = super::Version2;
    const SCHEMA: Self::Version = super::Version2::Extended;

    fn project(placement: Placement) -> Option<Self> {
        Some(placement)
    }
}

struct Label {
    words: Range<usize>,
    rect: Rect,
    em: f32,
    colon: bool,
    below_clear: bool,
}

// Use the complete printed run, including any word that touches a control.
// Filtering first could turn a partially covered name into a different label.
fn adjacent(a: &Word, b: &Word) -> bool {
    let gap = b.bbox.x - a.bbox.right();
    a.line == b.line && (-0.3 * a.size..=1.5 * a.size).contains(&gap)
}

fn label(p: &PageInput, range: Range<usize>, obstacles: &[Rect]) -> Option<Label> {
    if range.len() > 8 {
        return None;
    }
    let words = &p.words[range.clone()];
    let first = words.first()?;
    let last = words.last()?.text.chars().last()?;
    let em = first.size;
    if !(4.0..=36.0).contains(&em)
        || !first.text.starts_with(char::is_alphabetic)
        || matches!(last, '.' | ';' | '?' | '!' | ',')
        || words.iter().any(|w| {
            w.rotated
                || w.leftward
                || w.quarter_turns != 0
                || w.hyphen
                || w.text.is_empty()
                || w.text.len() > 128
                || (w.size - em).abs() > 0.24 * em
                || (w.baseline - first.baseline).abs() > 0.24 * em
        })
    {
        return None;
    }
    let mut depth = 0;
    let mut letters = 0;
    for c in words.iter().flat_map(|w| w.text.chars()) {
        match c {
            '(' => depth += 1,
            ')' if depth == 0 => return None,
            ')' => depth -= 1,
            c if c.is_alphabetic() => letters += 1,
            c if c.is_numeric() || c.is_control() || c == '\u{fffd}' => return None,
            _ => {}
        }
    }
    if letters < 2 || depth != 0 {
        return None;
    }
    let rect = words.iter().fold(first.bbox, |r, w| r.union(&w.bbox));
    if obstacles.iter().any(|r| r.intersection_area(&rect) > 0.) {
        return None;
    }
    // Line identifiers in a PDF may change between adjacent words. A nearby
    // fragment counts even when it was painted out of order or on a widget.
    let guard = Rect::from_edges(
        rect.x - 0.7 * em,
        rect.y - 0.7 * em,
        rect.right() + 0.7 * em,
        rect.bottom(),
    );
    let lower = Rect::from_edges(
        rect.x - 0.7 * em,
        rect.bottom(),
        rect.right() + 0.7 * em,
        rect.bottom() + 0.7 * em,
    );
    let mut below_clear = true;
    if p.words.iter().enumerate().any(|(i, w)| {
        if !range.contains(&i) && w.bbox.intersection_area(&lower) > 0. {
            below_clear = false;
        }
        let gap = 1.5 * w.size.max(em);
        let other = w.bbox;
        !range.contains(&i)
            && (other.intersection_area(&guard) > 0.
                || (other.overlap_y(&rect) > 0.
                    && other.x <= rect.right() + gap
                    && other.right() >= rect.x - gap))
    }) {
        return None;
    }
    // A nearby option can own the label on either side of a small control.
    if p.overlays.as_ref()?.items.iter().any(|item| {
        matches!(item.kind, Kind::Checkbox | Kind::Radio)
            && item.bbox.is_some_and(|r| {
                r.overlap_y(&rect) > 0.
                    && r.x <= rect.right() + 2. * em
                    && r.right() >= rect.x - 2. * em
            })
    }) {
        return None;
    }
    Some(Label {
        words: range,
        rect,
        em,
        below_clear,
        colon: matches!(last, ':' | '：'),
    })
}

impl Label {
    fn placement(&self, field: Rect) -> Option<Placement> {
        let r = self.rect;
        let em = self.em;
        let centered = (r.cx() - field.cx()).abs() <= 0.13 * field.w;
        let flush = (r.x - field.x).abs() < 0.5 * em;
        if r.x >= field.x - 0.2 * em
            && r.right() <= field.right() + 0.2 * em
            && (0.0..=0.9 * em).contains(&(field.y - r.bottom()))
            && (centered || flush)
        {
            Some(Placement::Above)
        } else if centered
            && r.x >= field.x
            && r.right() <= field.right()
            && (0.0..=0.9 * em).contains(&(r.y - field.bottom()))
        {
            // Count competing owners even if the final evidence for a
            // caption below the blank is too weak to publish a hint.
            Some(Placement::Below)
        } else if self.colon
            && (0.0..=1.5 * em).contains(&(field.x - r.right()))
            && r.y >= field.y - 0.2 * em
            && r.bottom() <= field.bottom() + 0.2 * em
            && (r.cy() - field.cy()).abs() <= 0.55 * em
        {
            Some(Placement::Left)
        } else {
            None
        }
    }
}

// Bound caption work before testing each control for overlap. The caller
// shares overlap results with the independent private value inventory.
pub(super) fn preflight(p: &PageInput, fields: usize, covers: usize) -> Option<&'static str> {
    let survey = p.overlays.as_ref()?;
    let n = p.words.len();
    let obstacles = survey.items.len().saturating_add(covers);
    let work = n
        .saturating_mul(
            n.saturating_add(fields)
                .saturating_add(obstacles)
                .saturating_add(survey.items.len())
                .saturating_add(p.images.len()),
        )
        .saturating_add(fields.saturating_mul(obstacles));
    // The additional check for a shared heading or a printed baseline is
    // performed once per surviving control, never per label-control pair.
    let work = work
        .saturating_add(fields.saturating_mul(fields.saturating_add(p.rules.len())))
        // At most one rule can survive for each distinct word group and field.
        .saturating_add(
            fields
                .min(n)
                .saturating_mul(obstacles.saturating_add(p.images.len())),
        );
    if work > 4_000_000 {
        return Some("limit_reached");
    }
    if !matches!(p.pdf_to_view, Some([a,0.,0.,d,_,_]) if a>0. && d<0.)
        || p.words.iter().any(|w| {
            w.origin != Origin::Native
                || w.hidden
                || w.excluded.is_some()
                || !w.bbox.finite()
                || w.bbox.w <= 0.
                || w.bbox.h <= 0.
        })
        || survey.items.iter().any(|o| o.bbox.is_none())
    {
        return Some("unsupported_page");
    }
    None
}

// A vertical label in a stack of tightly spaced, aligned fields can be a
// column heading. A field-specific association would be misleading.
fn stacked<P>(widgets: &[Widget<P>], index: usize, field: Rect, label: &Label) -> bool {
    // Include the label in the span. A field can be quite far from its
    // neighbor yet have the same centered words just above or below it.
    let top = field.y.min(label.rect.y);
    let bottom = field.bottom().max(label.rect.bottom());
    let em = label.em;
    widgets.iter().enumerate().any(|(j, other)| {
        j != index
            && other.bbox.is_some_and(|r| {
                let gap = r.y.max(top) - r.bottom().min(bottom);
                gap <= em && (r.x - field.x).abs() <= em && (r.right() - field.right()).abs() <= em
            })
    })
}

// An isolated line close to the lower edge must support the full blank.
// A long rule spanning several controls cannot establish ownership.
fn ruled_blank(p: &PageInput, field: Rect, em: f32, top: f32, index: u32, covers: &[Rect]) -> bool {
    let mut found = false;
    for r in &p.rules {
        if !r.finite() {
            return false;
        }
        if r.right() < field.x - em * 0.6
            || r.x > field.right() + em * 0.6
            || r.bottom() < field.bottom() - em * 0.5
            || r.y > field.bottom() + em * 0.5
        {
            continue;
        }
        // A box, grid intersection, double line or continuation to
        // another control cannot establish an isolated underline.
        if found
            || r.h.abs() > em * 0.15
            || r.w < 3.0 * em
            || (r.x - field.x).abs() > em * 0.6
            || (r.right() - field.right()).abs() > em * 0.6
            || (r.cy() - field.bottom()).abs() > em * 0.5
            || r.cy() >= top
        {
            return false;
        }
        // The ink can be in the gap between the annotation and the
        // caption. Test the rule itself, including zero-height strokes.
        let crosses = |b: &Rect| {
            b.x < r.right()
                && b.right() > r.x
                && b.y <= r.bottom().max(r.y)
                && b.bottom() >= r.y.min(r.bottom())
        };
        if covers.iter().chain(&p.images).any(crosses)
            || p.overlays.as_ref().is_none_or(|survey| {
                survey
                    .items
                    .iter()
                    .any(|o| o.index != index && o.bbox.as_ref().is_none_or(crosses))
            })
        {
            return false;
        }
        found = true;
    }
    found
}

pub(super) fn link<P: Contract>(
    p: &PageInput,
    covers: &[Rect],
    eligible: &[usize],
    widgets: &mut [Widget<P>],
) -> &'static str {
    let Some(survey) = &p.overlays else {
        return "missing_survey";
    };
    if eligible.is_empty() {
        return "no_candidates";
    }
    let obstacles: Vec<_> = survey
        .items
        .iter()
        .filter_map(|o| o.bbox)
        .chain(covers.iter().copied())
        .chain(p.images.iter().copied())
        .collect();
    let mut owners: Vec<_> = (0..widgets.len()).map(|_| None).collect();
    let mut ambiguous = vec![false; widgets.len()];
    let n = p.words.len();
    let mut start = 0;
    while start < n {
        let mut end = start + 1;
        while end < n && adjacent(&p.words[end - 1], &p.words[end]) {
            end += 1;
        }
        let group = start..end;
        start = end;
        let Some(label) = label(p, group, &obstacles) else {
            continue;
        };
        let mut owner = None;
        for (i, w) in widgets.iter().enumerate() {
            let Some(place) = w.bbox.and_then(|r| label.placement(r)) else {
                continue;
            };
            // A second control or a second plausible caption disqualifies
            // the whole association, even when one control is ineligible.
            if let Some((other, _)) = owner {
                ambiguous[other] = true;
                ambiguous[i] = true;
            }
            if owners[i].is_some() {
                ambiguous[i] = true;
            }
            owner = Some((i, place));
        }
        if let Some((i, place)) = owner {
            owners[i] = Some((place, label));
        }
    }
    for &i in eligible {
        if ambiguous[i] {
            continue;
        }
        let Some((placement, label)) = owners[i].take() else {
            continue;
        };
        let Some(field) = widgets[i].bbox else {
            continue;
        };
        if !matches!(placement, Placement::Left) && stacked(widgets, i, field, &label) {
            continue;
        }
        if matches!(placement, Placement::Below)
            && (!label.below_clear
                || label.colon
                || !ruled_blank(p, field, label.em, label.rect.y, widgets[i].index, covers))
        {
            continue;
        }
        widgets[i].caption_hint = P::project(placement).map(|placement| Hint {
            placement,
            word_indices: label.words.collect(),
        });
    }
    "inspected"
}
