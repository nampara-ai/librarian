//! Local OCR evidence can rule out an amount without supplying its value.
//! Never decode a broken font here. The same damaged bytes can identify a
//! disagreement, and a raised run can explain a spurious leading digit.
mod support;
use super::{LIMIT, Row, charge};
use crate::layout::{Cell, Exclusion, Origin, Rect, Word};
use schemars::JsonSchema;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
pub use support::{OpticalCheck, Witness};

/// The damaged font supplied no name. Three measured descending marks,
/// corroborated digits and three column examples suggest a grouping comma.
/// Only positions are emitted. This evidence cannot resolve a hold.
#[derive(Clone, Serialize, JsonSchema)]
pub struct CommaEvidence {
    pub witnesses: Vec<Witness>,
    pub grouped_rows: Vec<u32>,
}

/// Physical addresses of a disputed reading. Word indices are page local.
#[derive(Clone, Serialize, JsonSchema)]
pub struct AmountHold {
    pub row: u32,
    pub col: u32,
    pub word: u32,
    pub source_word: u32,
    pub reason: AmountReason,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub comma_evidence: Option<Box<CommaEvidence>>,
}

#[derive(Clone, Copy, Serialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AmountReason {
    /// An uncorroborated visible number in a damaged native font.
    /// No separate OCR owner exists. Both addresses refer to that number.
    DamagedEncoding,
    /// A supported optical number differs from a damaged source token.
    /// Never count the original mapping as an independent witness.
    DigitMapping,
    ConflictingDigits,
    GroupSeparator,
    RaisedPrefix,
    SignConflict {
        other_word: u32,
        other_source_word: u32,
    },
}

pub(super) const MAX_PAIRS: usize = 8_000_000;

#[derive(Default)]
pub(super) struct Index {
    pub(super) leaders: super::leaders::Index,
    disputes: BTreeMap<u32, (u32, AmountReason)>,
    // Only for two adjacent OCR owners accepted by joined().
    pub(super) joins: BTreeSet<u32>,
    pub(super) checks: BTreeMap<u32, OpticalCheck>,
}
impl Index {
    pub(super) fn is_empty(&self) -> bool {
        self.disputes.is_empty()
    }
}

fn upright(w: &Word) -> bool {
    !w.hidden
        && !w.rotated
        && !w.leftward
        && w.quarter_turns == 0
        && w.bbox.finite()
        && w.bbox.w > 0.
        && w.bbox.h > 0.
}

// Both centers must agree. Do not pair one long strip with many small
// observations. Words are indexed vertically to avoid a whole-page scan per cell.
fn aligned(a: Rect, b: Rect) -> bool {
    a.contains_center(&b)
        && b.contains_center(&a)
        && a.w.min(b.w) * 2. >= a.w.max(b.w)
        && a.h.min(b.h) * 2. >= a.h.max(b.h)
}

fn raised(word: &Word) -> bool {
    word.measured_runs().iter().any(|s| {
        !s.lowered
            && s.start == 0
            && s.end > 0
            && (s.end as usize) < word.text.len()
            && word.text.is_char_boundary(s.end as usize)
    })
}

// The layout composer can join “11” and “,250” inside one cell. Only
// match the union after seeing the exact composed text and both owners.
fn joined<'a>((cell, text): (&Cell, &'a str), words: &[Word]) -> Option<(usize, (&'a str, Rect))> {
    let &[a, b] = cell.words.as_slice() else {
        return None;
    };
    if a.checked_add(1)? != b || text.len() > 48 {
        return None;
    }
    let left = words.get(a as usize)?;
    let right = words.get(b as usize)?;
    if ![left, right]
        .iter()
        .all(|w| w.origin == Origin::Ocr && w.excluded.is_none() && upright(w))
        || !(1..=3).contains(&left.text.len())
        || !left.text.bytes().all(|b| b.is_ascii_digit())
        || !right.text.starts_with(',')
        || text.strip_prefix(&left.text) != Some(right.text.as_str())
    {
        return None;
    }
    Some((
        a as usize,
        (text, left.scan_bounds().union(&right.scan_bounds())),
    ))
}

// Compare exact magnitudes only to find contrary signs. No normalized
// value can enter a cell, a glyph vote or an arithmetic result here.
fn signed(text: &str) -> Option<(u128, Option<char>, bool)> {
    let text = text.trim();
    let (value, symbol) = if let Some(rate) = text.strip_suffix('%') {
        let (amount, None) = super::amounts::amount(rate)? else {
            return None;
        };
        (amount, Some('%'))
    } else {
        super::amounts::amount(text)?
    };
    Some((value.unsigned_abs(), symbol, value < 0))
}

// For a veto only, compare a possible grouping dot with its comma
// spelling. This never supplies an amount, even if both words agree.
fn for_conflict(text: &str) -> Option<(u128, Option<char>, bool)> {
    if let Some(key) = signed(text) {
        return Some(key);
    }
    let (left, right) = text.split_once('.')?;
    if !left.ends_with(|c: char| c.is_ascii_digit())
        || right.bytes().take_while(u8::is_ascii_digit).count() != 3
        || right.contains('.')
    {
        return None;
    }
    signed(&text.replacen('.', ",", 1))
}

pub(super) fn examine<'a>(
    words: &[Word],
    cells: impl IntoIterator<Item = (&'a Cell, &'a str)>,
    discarded: &BTreeSet<u32>,
    remaining: &mut usize,
) -> Result<Index, &'static str> {
    let mut result = optical_evidence(words, cells, discarded, remaining, &BTreeSet::new())?;
    // Ambiguous alignments never entered the positive evidence pass.
    // Requiring a hold here also covers a lost or merged reading on reopen.
    for (id, w) in words.iter().enumerate() {
        if let Some(n) = w.digit_source {
            if !w.valid_digit_source(words) {
                return Err(super::SOURCE);
            }
            result
                .disputes
                .entry(id as u32)
                .or_insert((n, AmountReason::DigitMapping));
        }
    }
    // A protected native word can survive an otherwise successful optical
    // pass. It must never serve as its own independent OCR witness.
    for i in crate::layout::decoding::damaged_number_slots(words) {
        result
            .disputes
            .insert(i, (i, AmountReason::DamagedEncoding));
    }
    Ok(result)
}

// Probe the observed words once, before the ordinary visible-text merger
// would discard overlapping OCR. The same pairing, byte conflicts and proof
// limits apply again to the actual stored slots. No model or OCR calls here.
// Keys are indices into readings, values are positions on the original page.
pub fn corroborated_numbers(
    page: &crate::layout::PageInput,
    readings: impl ExactSizeIterator<Item = Word>,
) -> BTreeMap<usize, usize> {
    let start = page.words.len();
    if readings.len() > 4096 || start.saturating_add(readings.len()) > 8192 {
        return BTreeMap::new();
    }
    let suspects: BTreeSet<u32> = crate::layout::decoding::damaged_numbers(page)
        .into_iter()
        .filter(|&i| {
            let s = &page.words[i as usize];
            upright(s)
                && !s.hyphen
                && s.marks.is_empty()
                && s.measured_runs().is_empty()
                && crate::layout::decoding::digit_candidate(&s.text)
        })
        .collect();
    if suspects.is_empty() {
        return BTreeMap::new();
    }
    let mut probe = page.words.clone();
    for &n in &suspects {
        probe[n as usize].excluded = Some(Exclusion::Undecodable);
    }
    probe.extend(readings);
    let mut remaining = MAX_PAIRS;
    let Ok(index) = optical_evidence(
        &probe,
        std::iter::empty(),
        &BTreeSet::new(),
        &mut remaining,
        &suspects,
    ) else {
        return BTreeMap::new();
    };
    index
        .checks
        .into_values()
        .filter_map(|proof| {
            let slot = proof.reading.word as usize;
            let source = proof.reading.source_word;
            (matches!(proof.reason, AmountReason::DigitMapping) && suspects.contains(&source))
                .then_some((slot.checked_sub(start)?, source as usize))
        })
        .collect()
}

fn optical_evidence<'a>(
    words: &[Word],
    cells: impl IntoIterator<Item = (&'a Cell, &'a str)>,
    discarded: &BTreeSet<u32>,
    remaining: &mut usize,
    probing: &BTreeSet<u32>,
) -> Result<Index, &'static str> {
    let mut result = Index::default();
    if !words.iter().any(|w| w.origin == Origin::Ocr) {
        return Ok(result);
    }
    let mut sources: Vec<_> = words
        .iter()
        .enumerate()
        .filter(|(_, w)| {
            w.origin == Origin::Native && w.excluded == Some(Exclusion::Undecodable) && upright(w)
        })
        .collect();
    if sources.is_empty() {
        return Ok(result);
    }
    sources.sort_unstable_by(|(_, a), (_, b)| a.bbox.cy().total_cmp(&b.bbox.cy()));
    let joined: BTreeMap<_, _> = cells.into_iter().filter_map(|c| joined(c, words)).collect();
    let mut paired = BTreeMap::new();
    for (i, w) in words.iter().enumerate() {
        if w.origin != Origin::Ocr || w.excluded.is_some() || !upright(w) {
            continue;
        }
        if i > 0 && joined.contains_key(&(i - 1)) {
            continue;
        }
        let (text, bounds) = joined
            .get(&i)
            .copied()
            .unwrap_or((w.text.as_str(), w.scan_bounds()));
        if !bounds.finite() {
            continue;
        }
        let start = sources.partition_point(|(_, s)| s.bbox.cy() < bounds.y);
        let end = sources.partition_point(|(_, s)| s.bbox.cy() <= bounds.bottom());
        charge(remaining, end - start)?;
        let mut hits = sources[start..end]
            .iter()
            .filter(|(_, s)| aligned(bounds, s.bbox));
        let Some(&(n, _)) = hits.next() else { continue };
        if let Some(&(second, _)) = hits.next() {
            paired.insert(n, None);
            paired.insert(second, None);
            for &(extra, _) in hits {
                paired.insert(extra, None);
            }
            continue;
        }
        paired
            .entry(n)
            .and_modify(|v| *v = None)
            .or_insert(Some((i, text)));
    }

    let mut signs = BTreeMap::new();
    let mut candidates = Vec::new();
    for (n, slot) in paired {
        let Some((i, text)) = slot else { continue };
        let s = &words[n];
        if text.len() > 48 || !text.bytes().any(|b| b.is_ascii_digit()) {
            continue;
        }
        let id = u32::try_from(i).map_err(|_| LIMIT)?;
        let native = u32::try_from(n).map_err(|_| LIMIT)?;
        if probing.contains(&native) || words[i].digit_source == Some(native) {
            result
                .disputes
                .insert(id, (native, AmountReason::DigitMapping));
        }
        if text == words[i].text {
            candidates.push(Witness {
                word: id,
                source_word: native,
            });
        }
        if joined.contains_key(&i) {
            result.joins.insert(id);
        }
        let parsed = for_conflict(text);
        if raised(s)
            && (parsed.is_some()
                || text
                    .chars()
                    .all(|c| c.is_ascii_digit() || ".,-−()*+%$£€¥".contains(c)))
        {
            result
                .disputes
                .insert(id, (native, AmountReason::RaisedPrefix));
            continue;
        }
        let Some((unsigned, symbol, negative)) = parsed else {
            continue;
        };
        if s.text.len() > 64
            || !s.text.chars().any(|c| c != '�' && !c.is_whitespace())
            || s.size <= 0.
            || !s.size.is_finite()
            || !s.measured_runs().is_empty()
        {
            continue;
        }
        if support::repeated(&s.text, text) {
            result
                .disputes
                .insert(id, (native, AmountReason::ConflictingDigits));
        }
        let key = (
            s.font,
            s.size.to_bits(),
            (s.bbox.w * 2.).round() as u32,
            s.text.as_str(),
            unsigned,
            symbol,
        );
        let group = signs.entry(key).or_insert_with(|| [Vec::new(), Vec::new()]);
        group[usize::from(negative)].push((id, native));
    }
    for group in signs.values() {
        for (side, items) in group.iter().enumerate() {
            let Some(&(other_word, other_source_word)) = group[1 - side].first() else {
                continue;
            };
            for &(id, source) in items {
                result.disputes.insert(
                    id,
                    (
                        source,
                        AmountReason::SignConflict {
                            other_word,
                            other_source_word,
                        },
                    ),
                );
            }
        }
    }
    // Resolve conflicts on the original page. Deleting an observation must
    // never remove a veto or change which lines supply the original proof.
    support::verify(words, &candidates, &mut result);
    // Missing scores do not clear conflicts. They do rule out using the
    // page as a complete record of corroborating observations.
    if !result.checks.is_empty()
        && words
            .iter()
            .any(|w| w.origin == Origin::Ocr && w.recorded_confidence().is_none())
    {
        result.checks.clear();
    }
    if !discarded.is_empty() {
        let intact =
            |w: &Witness| !discarded.contains(&w.word) && !discarded.contains(&w.source_word);
        result
            .checks
            .retain(|_, proof| intact(&proof.reading) && proof.witnesses.iter().all(intact));
    }
    Ok(result)
}

pub(super) fn holds(rows: &[Row], index: Option<&Index>) -> Vec<AmountHold> {
    let mut out = Vec::new();
    let Some(index) = index.filter(|v| !v.is_empty()) else {
        return out;
    };
    for row in rows {
        for cell in &row.cells {
            if row.role == super::Kind::Header || Some(cell.col) == row.label_col {
                continue;
            }
            for &word in &cell.words {
                if let Some(&(source_word, reason)) = index.disputes.get(&word) {
                    out.push(AmountHold {
                        row: row.row,
                        col: cell.col,
                        word,
                        source_word,
                        reason,
                        comma_evidence: None,
                    });
                }
            }
        }
    }
    out
}

pub(super) fn withhold(rows: &mut [Row], holds: &[AmountHold]) {
    if holds.is_empty() {
        return;
    }
    let blocked: BTreeSet<_> = holds.iter().map(|h| (h.row, h.col)).collect();
    for row in rows {
        if !row
            .cells
            .iter()
            .any(|c| blocked.contains(&(row.row, c.col)))
        {
            continue;
        }
        row.figures
            .retain(|v| !v.parts.iter().any(|c| blocked.contains(&(row.row, *c))));
        row.complete_figures = false;
    }
}
