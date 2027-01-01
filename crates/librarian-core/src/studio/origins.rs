//! Track only the relationship between selected bytes and the source.
//! The word list itself is immutable evidence. A changed paragraph may
//! have the same spelling as the source without owning the same words.

use super::MAX_CHANGES;

/// (first source byte, exclusive source end, first surviving byte).
pub(super) type Run = (usize, usize, usize);

#[derive(Debug, Clone, Default)]
pub(super) enum Origins {
    #[default]
    Original,
    /// Range-free journals still use the historical unique-reading check.
    Inferred,
    /// A mixture of ranged and untracked changes, or an overlarge mapping.
    Unknown,
    Exact(Box<Selection>),
}

#[derive(Debug, Clone)]
pub(super) struct Selection {
    source: String,
    kept: Vec<Run>,
}

// Both maps are ordered by construction. Intersect them in the intermediate
// string so a newly inserted byte can never acquire the deleted byte's origin.
fn compose(before: &[Run], changes: &[Run]) -> Option<Vec<Run>> {
    let mut out: Vec<Run> = Vec::new();
    let (mut i, mut j) = (0, 0);
    while let (Some(&(a, b, x)), Some(&(c, d, y))) = (before.get(i), changes.get(j)) {
        let end = x + (b - a);
        let (left, right) = (x.max(c), end.min(d));
        if left < right {
            let (start, stop, at) = (a + (left - x), a + (right - x), y + (left - c));
            if let Some((first, last, dest)) = out.last_mut()
                && *last == start
                && *dest + (start - *first) == at
            {
                *last = stop;
            } else {
                if out.len() > MAX_CHANGES {
                    return None;
                }
                out.push((start, stop, at));
            }
        }
        if end <= d {
            i += 1;
        }
        if d <= end {
            j += 1;
        }
    }
    Some(out)
}

/// An edited grid still needs the first reading for ownership checks.
/// Only a fully ranged journal can locate surviving words within it.
#[derive(Debug, Clone)]
pub(super) struct CellSource {
    pub(super) text: String,
    pub(super) spans: Vec<crate::layout::Span>,
    pub(super) legacy_ink: bool,
    kept: Option<Vec<Run>>,
}

impl CellSource {
    pub(super) fn record(
        entry: std::collections::btree_map::Entry<'_, (u32, u32), Self>,
        text: String,
        spans: Vec<crate::layout::Span>,
        legacy_ink: bool,
        kept: Option<Vec<Run>>,
    ) {
        use std::collections::btree_map::Entry;
        match entry {
            Entry::Vacant(slot) => {
                slot.insert(Self {
                    text,
                    spans,
                    legacy_ink,
                    kept,
                });
            }
            Entry::Occupied(slot) => {
                let old = slot.into_mut();
                old.legacy_ink |= legacy_ink;
                old.kept = old
                    .kept
                    .as_deref()
                    .zip(kept.as_deref())
                    .and_then(|(a, b)| compose(a, b));
            }
        }
    }

    /// A replacement can be byte-identical to the source. Require this
    /// full word, including the base of a raised reference, to survive.
    pub(super) fn position(&self, start: usize, end: usize) -> Option<usize> {
        let kept = self.kept.as_deref()?;
        let i = kept.partition_point(|&(_, b, _)| b <= start);
        let &(a, b, at) = kept.get(i)?;
        (a <= start && end <= b).then(|| at + (start - a))
    }
}

impl Origins {
    pub(super) fn replace(&mut self, before: String, after: &str, kept: Option<Vec<Run>>) {
        let Some(kept) = kept else {
            if before == after {
                return;
            }
            let gap = super::edit::trimmed_edit(&before, after, 0, 0);
            if matches!(self, Self::Original)
                && before[gap.start..gap.end].trim().is_empty()
                && after[gap.start..gap.new_end].trim().is_empty()
            {
                return;
            }
            *self = match self {
                Self::Original | Self::Inferred => Self::Inferred,
                _ => Self::Unknown,
            };
            return;
        };
        match self {
            Self::Original => {
                *self = Self::Exact(Box::new(Selection {
                    source: before,
                    kept,
                }))
            }
            Self::Exact(state) => match compose(&state.kept, &kept) {
                Some(result) => state.kept = result,
                None => *self = Self::Unknown,
            },
            _ => *self = Self::Unknown,
        }
    }

    /// A spatial cut is safe only if all non-whitespace bytes survived.
    /// split_geometry separately checks the ordered page words and bounds.
    pub(super) fn intact(&self, text: &str) -> bool {
        let state = match self {
            Self::Original => return true,
            Self::Exact(state) => state,
            _ => return false,
        };
        let (mut src, mut dst) = (0, 0);
        for &(start, end, at) in &state.kept {
            if !state.source[src..start].trim().is_empty()
                || !text.get(dst..at).is_some_and(|gap| gap.trim().is_empty())
            {
                return false;
            }
            (src, dst) = (end, at + (end - start));
        }
        state.source[src..].trim().is_empty()
            && text.get(dst..).is_some_and(|gap| gap.trim().is_empty())
    }

    /// A recorded correction may reopen other OCR questions only if the
    /// intervening letters still belong to their original positions.
    pub(super) fn confirms(&self, original: &str, unchanged: &[Run]) -> bool {
        match self {
            Self::Original | Self::Inferred => true,
            Self::Unknown => false,
            Self::Exact(state) => {
                state.source == original
                    && unchanged.iter().all(|&(a, b, at)| {
                        let i = state.kept.partition_point(|&(_, end, _)| end <= a);
                        state.kept.get(i).is_some_and(|&(left, right, pos)| {
                            left <= a && b <= right && pos + (a - left) == at
                        })
                    })
            }
        }
    }
}
