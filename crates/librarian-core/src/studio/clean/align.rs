//! Re-anchor a paragraph after a person accepted some of its alternatives.
//! Every byte must be a raw source token, an exact known alternative or a
//! layout separator, and only one complete reading may exist.
use super::{raw_token, source, step};
use crate::layout::PageInput;
use crate::studio::{Block, SourceMap};
use std::ops::Range;

/// Distinct text offsets kept alive at one source slot.
const MAX_FRONTIER: usize = 32;
/// Total offsets explored in one block. Both limits reject, never truncate.
const MAX_NODES: usize = 1 << 18;

/// Consecutive slots of the block that have one eligible alternative.
pub(super) struct Run<'a> {
    pub first: usize,
    pub count: usize,
    pub current: &'a str,
    pub alternative: &'a str,
}

pub(super) struct Trace {
    /// One range per slot. An accepted run belongs to its first slot, and its
    /// other slots are empty at the end of that range.
    pub spans: Vec<Range<usize>>,
    /// For each run, the offset of its accepted alternative.
    pub applied: Vec<Option<usize>>,
    /// The text with every accepted alternative restored to its raw reading.
    pub original: String,
    /// Ends of accepted runs in the present and the original text.
    shifts: Vec<(usize, usize)>,
}

impl Trace {
    /// For an offset outside the accepted runs.
    pub fn original_offset(&self, at: usize) -> usize {
        let n = self.shifts.partition_point(|&(end, _)| end <= at);
        n.checked_sub(1).map_or(at, |i| {
            let (end, original) = self.shifts[i];
            at - end + original
        })
    }
}

struct Node {
    at: usize,
    parent: usize,
    applied: bool,
    unique: bool,
}

fn reach(nodes: &mut Vec<Node>, layer: usize, node: Node) {
    if let Some(seen) = nodes[layer..].iter_mut().find(|n| n.at == node.at) {
        seen.unique = false;
    } else {
        nodes.push(node);
    }
}

// A correction is only ever offered between separators, so its replacement
// must still be delimited by them. A recovered list marker is not in the text.
fn substitute(page: &PageInput, b: &Block, run: &Run<'_>, at: usize) -> Option<usize> {
    let e = &b.element;
    if (run.first == 0 && e.words.first().copied() == b.marker)
        || run.alternative.is_empty()
        || run.alternative.trim() != run.alternative
        || !(at == 0 || e.text.get(..at)?.ends_with([' ', '\n']))
    {
        return None;
    }
    let rest = e.text.get(at..)?.strip_prefix(run.alternative)?;
    let last = run.first + run.count;
    for i in run.first..last {
        raw_token(page, b, i)?;
    }
    let end = at + run.alternative.len();
    if last == e.words.len() {
        Some(end)
    } else {
        rest.starts_with([' ', '\n']).then_some(end + 1)
    }
}

/// Runs must be disjoint and sorted by slot. None unless exactly one reading
/// consumes the whole text and at least one alternative was accepted.
pub(super) fn align(map: &SourceMap, b: &Block, runs: &[Run<'_>]) -> Option<Trace> {
    let e = &b.element;
    let page = source(map, b)?;
    let mut nodes = vec![Node {
        at: 0,
        parent: 0,
        applied: false,
        unique: true,
    }];
    // Each layer holds the offsets reachable at the same slot boundary.
    let mut layer = 0..1;
    let mut slot = 0;
    let mut pending = runs.iter().peekable();
    while slot < e.words.len() {
        let run = pending.next_if(|r| r.first == slot);
        let end = slot
            .checked_add(run.map_or(1, |r| r.count))
            .filter(|&n| n > slot && n <= e.words.len())?;
        let next = nodes.len();
        for parent in layer.clone() {
            let Node { at, unique, .. } = nodes[parent];
            let raw = (slot..end).try_fold(at, |at, i| step(page, b, i, at).map(|(_, next)| next));
            let accepted = run.and_then(|r| substitute(page, b, r, at));
            for (to, applied) in [(raw, false), (accepted, true)] {
                if let Some(at) = to {
                    let node = Node {
                        at,
                        parent,
                        applied,
                        unique,
                    };
                    reach(&mut nodes, next, node);
                }
            }
        }
        let width = nodes.len() - next;
        if width == 0 || width > MAX_FRONTIER || nodes.len() > MAX_NODES {
            return None;
        }
        layer = next..nodes.len();
        slot = end;
    }
    if pending.next().is_some() {
        return None;
    }
    let mut node = layer.find(|&n| nodes[n].at == e.text.len())?;
    if !nodes[node].unique {
        return None;
    }
    let mut path = Vec::new();
    while node != 0 {
        path.push(node);
        node = nodes[node].parent;
    }

    let mut trace = Trace {
        spans: Vec::with_capacity(e.words.len()),
        applied: Vec::with_capacity(runs.len()),
        original: String::with_capacity(e.text.len()),
        shifts: Vec::new(),
    };
    let mut pending = runs.iter().peekable();
    let mut at = 0;
    let mut copied = 0;
    let mut unchanged = Vec::new();
    for &node in path.iter().rev() {
        let node = &nodes[node];
        let first = trace.spans.len();
        let run = pending.next_if(|r| r.first == first);
        let count = run.map_or(1, |r| r.count);
        if let Some(run) = run.filter(|_| node.applied) {
            let end = at + run.alternative.len();
            trace.spans.push(at..end);
            trace.spans.resize(first + count, end..end);
            trace.applied.push(Some(at));
            if copied < at {
                let start = trace.original.len();
                unchanged.push((start, start + (at - copied), copied));
            }
            trace.original.push_str(&e.text[copied..at]);
            trace.original.push_str(run.current);
            trace.shifts.push((end, trace.original.len()));
            copied = end;
        } else {
            for i in first..first + count {
                let (span, next) = step(page, b, i, at)?;
                trace.spans.push(span);
                at = next;
            }
            if run.is_some() {
                trace.applied.push(None);
            }
        }
        at = node.at;
    }
    if copied < e.text.len() {
        let start = trace.original.len();
        unchanged.push((start, start + (e.text.len() - copied), copied));
    }
    trace.original.push_str(&e.text[copied..]);
    (!trace.shifts.is_empty() && b.origins.confirms(&trace.original, &unchanged)).then_some(trace)
}
