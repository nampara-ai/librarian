//! Ordered one-to-one alignment of two token slices.
//!
//! Ambiguity rules:
//! - A gap (the whole input, or what lies between neighbouring anchors) that is
//!   equal on both sides is paired in full, repeats included.
//! - In any other gap, only a token occurring once on each side can anchor. A
//!   repeated token stays unpaired unless a smaller gap makes it unique.
//! - Reordered unique tokens keep a longest increasing chain. Among equally
//!   long chains, reading back from the end, each right position is the
//!   smallest available. Tokens off the chain stay unpaired.
//! - `word_pairs` also aligns repeats in short gaps. Those pairs are a display
//!   alignment, not evidence of a unique match or a move.
//!
//! Costs, for n tokens in total: each token is hashed once by `anchors`. Gaps
//! within a round are disjoint, so all rounds visit O(ROUNDS * n) integer IDs,
//! plus O(ROUNDS * n log n) for chains, in O(n) memory. `word_pairs` adds at
//! most CELLS table entries per gap, O(n * sqrt(CELLS)) time overall.

use std::{collections::HashMap, hash::Hash, iter::successors, ops::Range};

/// Nesting limit for unique subranges. Deeper gaps stay unpaired.
const ROUNDS: usize = 32;
/// LCS table limit, 128 KiB of u16. Larger gaps keep only their anchors.
const CELLS: usize = 1 << 16;

type Pair = (usize, usize);
type Gap = (Range<usize>, Range<usize>);

#[derive(Clone, Copy, Default)]
struct Seen {
    left: usize,
    right: usize,
    /// Last right position, meaningful when `right` is one.
    at: usize,
}

/// Patience anchors, strictly increasing on both sides.
pub(super) fn anchors<T: Eq + Hash>(left: &[T], right: &[T]) -> Vec<(usize, usize)> {
    let (a, b, distinct) = intern(left, right);
    ordered(&a, &b, distinct)
}

fn ordered(a: &[usize], b: &[usize], distinct: usize) -> Vec<Pair> {
    let mut seen = vec![Seen::default(); distinct];
    let mut pairs = Vec::new();
    let mut open: Vec<Gap> = vec![(0..a.len(), 0..b.len())];
    for _ in 0..ROUNDS {
        if open.is_empty() {
            break;
        }
        for (l, r) in std::mem::take(&mut open) {
            if a[l.clone()] == b[r.clone()] {
                pairs.extend(l.zip(r));
                continue;
            }
            for i in l.clone() {
                seen[a[i]].left += 1;
            }
            for j in r.clone() {
                let entry = &mut seen[b[j]];
                entry.right += 1;
                entry.at = j;
            }
            let unique: Vec<Pair> = l
                .clone()
                .filter_map(|i| {
                    let entry = seen[a[i]];
                    (entry.left == 1 && entry.right == 1).then_some((i, entry.at))
                })
                .collect();
            // Reset only what this gap touched.
            for &id in a[l.clone()].iter().chain(&b[r.clone()]) {
                seen[id] = Seen::default();
            }
            let chain = longest_chain(&unique);
            if !chain.is_empty() {
                open.extend(gaps(&chain, (l, r)));
                pairs.extend(chain);
            }
        }
    }
    pairs.sort_unstable();
    pairs
}

/// Anchors, then an exact LCS inside each remaining gap that fits in CELLS.
/// The result is not necessarily an LCS of the complete input.
pub(super) fn word_pairs(left: &[&str], right: &[&str]) -> Vec<(usize, usize)> {
    // Compare integers, not strings, in the quadratic table.
    let (a, b, distinct) = intern(left, right);
    let mut pairs = ordered(&a, &b, distinct);
    let mut found = Vec::new();
    for (l, r) in gaps(&pairs, (0..a.len(), 0..b.len())) {
        if (l.len() + 1).saturating_mul(r.len() + 1) <= CELLS {
            let (i, j) = (l.start, r.start);
            found.extend(lcs(&a[l], &b[r]).into_iter().map(|(x, y)| (i + x, j + y)));
        }
    }
    pairs.extend(found);
    pairs.sort_unstable();
    pairs
}

/// Number tokens by first appearance. Equal IDs mean equal tokens. Map
/// iteration order is never observed, so random hashing cannot affect output.
fn intern<'t, T: Eq + Hash>(left: &'t [T], right: &'t [T]) -> (Vec<usize>, Vec<usize>, usize) {
    let mut ids: HashMap<&'t T, usize> = HashMap::new();
    let mut number = |tokens: &'t [T]| -> Vec<usize> {
        tokens
            .iter()
            .map(|token| {
                let next = ids.len();
                *ids.entry(token).or_insert(next)
            })
            .collect()
    };
    let (a, b) = (number(left), number(right));
    (a, b, ids.len())
}

/// Ranges between consecutive pairs and the outer bounds, nonempty on both sides.
fn gaps(chain: &[Pair], (left, right): Gap) -> impl Iterator<Item = Gap> {
    let mut start = (left.start, right.start);
    chain
        .iter()
        .copied()
        .chain([(left.end, right.end)])
        .filter_map(move |(l, r)| {
            let gap = (start.0..l, start.1..r);
            start = (l + 1, r + 1);
            (!gap.0.is_empty() && !gap.1.is_empty()).then_some(gap)
        })
}

/// Longest chain increasing on the right. Input is ordered by left position,
/// with distinct right positions.
pub(super) fn longest_chain(pairs: &[Pair]) -> Vec<Pair> {
    // tails[k] ends the chain of length k + 1 with the smallest right position.
    let mut tails: Vec<usize> = Vec::new();
    let mut back: Vec<Option<usize>> = Vec::with_capacity(pairs.len());
    for (i, &(_, right)) in pairs.iter().enumerate() {
        let at = tails.partition_point(|&t| pairs[t].1 < right);
        back.push(at.checked_sub(1).map(|p| tails[p]));
        if at == tails.len() {
            tails.push(i);
        } else {
            tails[at] = i;
        }
    }
    let mut chain: Vec<Pair> = successors(tails.last().copied(), |&i| back[i])
        .map(|i| pairs[i])
        .collect();
    chain.reverse();
    chain
}

/// Exact LCS. Takes a match as soon as both heads agree. On equal scores the
/// left token is skipped first. The caller enforces CELLS, which also keeps
/// every score at or below 255.
fn lcs(a: &[usize], b: &[usize]) -> Vec<Pair> {
    let width = b.len() + 1;
    // table[i * width + j] scores the suffixes a[i..] and b[j..].
    let mut table = vec![0u16; (a.len() + 1) * width];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            let at = i * width + j;
            table[at] = if a[i] == b[j] {
                table[at + width + 1] + 1
            } else {
                table[at + width].max(table[at + 1])
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    let mut pairs = Vec::new();
    while i < a.len() && j < b.len() {
        let at = i * width + j;
        if a[i] == b[j] {
            pairs.push((i, j));
            i += 1;
            j += 1;
        } else if table[at + width] >= table[at + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    pairs
}
