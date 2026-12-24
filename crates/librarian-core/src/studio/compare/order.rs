//! Which matched blocks kept their order, judged over every longest increasing
//! chain. Ties remain ambiguous.
//!
//! O(n log n) time and O(n) memory for n blocks.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Order {
    /// On every longest chain, or unmatched and so without an order to judge.
    Fixed,
    /// On some longest chains but not all.
    Ambiguous,
    /// On no longest chain.
    Displaced,
}

/// `left[i]` is the right position matched to left block `i`. Right positions
/// are unique. The result has one entry per left block.
pub(super) fn classify(left: &[Option<usize>]) -> Vec<Order> {
    let matched: Vec<(usize, usize)> = left
        .iter()
        .enumerate()
        .filter_map(|(i, right)| right.map(|right| (i, right)))
        .collect();
    let before = ranks(matched.iter().map(|&(_, right)| right), |tail, right| {
        tail < right
    });
    let mut after = ranks(
        matched.iter().rev().map(|&(_, right)| right),
        |tail, right| tail > right,
    );
    after.reverse();

    let longest = before.iter().max().map_or(0, |&rank| rank + 1);
    // The best chain through a block joins its best prefix and best suffix.
    let viable = |k: usize| before[k] + 1 + after[k] == longest;

    // A viable block has the same rank on every longest chain, and each such
    // chain has one block per rank. Viable blocks sharing a rank are therefore
    // tied alternatives, while a block alone at its rank is unavoidable.
    let mut choices = vec![0_usize; longest];
    for (k, &rank) in before.iter().enumerate() {
        if viable(k) {
            choices[rank] += 1;
        }
    }

    let mut order = vec![Order::Fixed; left.len()];
    for (k, &(i, _)) in matched.iter().enumerate() {
        if !viable(k) {
            order[i] = Order::Displaced;
        } else if choices[before[k]] > 1 {
            order[i] = Order::Ambiguous;
        }
    }
    order
}

/// For each value, the greatest number of earlier values in a chain ending at
/// it. `extends(tail, value)` is the strict order between chain neighbours.
fn ranks(
    values: impl Iterator<Item = usize>,
    extends: impl Fn(usize, usize) -> bool,
) -> Vec<usize> {
    // tails[k] is the easiest value to extend among chains of length k + 1.
    // Replacing a tail loses nothing: whatever extends the old one extends the
    // new one. Ranks are unaffected by which equally long chain supplied it.
    let mut tails: Vec<usize> = Vec::new();
    values
        .map(|value| {
            let rank = tails.partition_point(|&tail| extends(tail, value));
            if rank == tails.len() {
                tails.push(value);
            } else {
                tails[rank] = value;
            }
            rank
        })
        .collect()
}
