//! Page association and passage alignment are independent. A pagination
//! change must not turn every later paragraph into a deletion and an addition.
use super::order::{self, Order};
use super::{Block, Layer, Link, PageMatch, Role, SourceMap, sequence};
use std::collections::{BTreeMap, HashMap};

type Key = [u8; 32];
type Pair = (usize, usize);

pub(super) struct Index<'a> {
    pub map: &'a SourceMap,
    pub lines: Vec<&'a Block>,
    pub pages: Vec<Vec<usize>>,
    keys: Vec<Key>,
    page_keys: Vec<Option<Key>>,
    // A collision of repeated text is cause to withhold a witness. Compare
    // literal slices, including punctuation and case, before counting a vote.
    unique: HashMap<[u32; 4], Option<usize>>,
    windows: Vec<usize>,
    page_windows: Vec<usize>,
}

pub(super) fn included(b: &Block) -> bool {
    b.visible() || (b.layer == Layer::Running && !b.removed)
}

fn words(block: &Block) -> impl Iterator<Item = &str> {
    let e = &block.element;
    let plain = e.cells.is_empty().then_some(e.text.as_str());
    plain
        .into_iter()
        .chain(e.cells.iter().map(|c| c.text.as_str()))
        .flat_map(str::split_whitespace)
}
fn token(hash: &mut blake3::Hasher, s: &str) {
    hash.update(s.as_bytes());
    // A delimiter that can never collide with a UTF-8 continuation byte.
    hash.update(&[0xff]);
}
pub(super) fn family(b: &Block) -> u8 {
    if b.layer == Layer::Running {
        return 3;
    }
    match b.element.role {
        Role::Table => 1,
        Role::Picture => 2,
        _ => 0,
    }
}

impl<'a> Index<'a> {
    pub fn new(map: &'a SourceMap, vocabulary: &mut HashMap<&'a str, u32>) -> Option<Self> {
        let lines: Vec<_> = map.blocks.iter().filter(|b| included(b)).collect();
        let mut pages = vec![Vec::new(); map.input.pages.len()];
        let mut keys = Vec::with_capacity(lines.len());
        let mut unique = HashMap::new();
        let mut windows = vec![0; lines.len()];
        let mut page_windows = vec![0; pages.len()];
        for (i, &b) in lines.iter().enumerate() {
            pages
                .get_mut(b.element.page.checked_sub(1)? as usize)?
                .push(i);
            let mut h = blake3::Hasher::new();
            h.update(&[family(b)]);
            let mut window = [0u32; 4];
            for (n, w) in words(b).enumerate() {
                token(&mut h, w);
                if family(b) != 0 {
                    continue;
                }
                window.rotate_left(1);
                // Share exact token IDs across the pair. Four string slices
                // per key otherwise outweigh the words in long agreements.
                let id = u32::try_from(vocabulary.len()).ok()?;
                window[3] = *vocabulary.entry(w).or_insert(id);
                if n >= 3 {
                    windows[i] += 1;
                    page_windows[(b.element.page - 1) as usize] += 1;
                    unique
                        .entry(window)
                        .and_modify(|entry| *entry = None)
                        .or_insert(Some(i));
                }
            }
            keys.push(*h.finalize().as_bytes());
        }
        let page_keys = pages
            .iter()
            .map(|ids| {
                let mut h = blake3::Hasher::new();
                let mut count = 0;
                for &i in ids {
                    if lines[i].layer == Layer::Running {
                        continue;
                    }
                    for w in words(lines[i]) {
                        token(&mut h, w);
                        count += 1;
                    }
                }
                // A lone printed number is not an identity for a scanned page.
                (count >= 4).then(|| *h.finalize().as_bytes())
            })
            .collect();
        Some(Self {
            map,
            lines,
            pages,
            keys,
            page_keys,
            unique,
            windows,
            page_windows,
        })
    }
    fn page(&self, i: usize) -> usize {
        (self.lines[i].element.page - 1) as usize
    }
}

// A preferred partner must be a clear choice in BOTH directions. A shared
// clause is not evidence for a page when several candidates have similar support.
fn mutual(votes: &BTreeMap<Pair, usize>, na: usize, nb: usize) -> Vec<Pair> {
    #[derive(Default, Clone, Copy)]
    struct Best {
        index: usize,
        score: usize,
        next: usize,
    }
    impl Best {
        fn add(&mut self, i: usize, w: usize) {
            if w > self.score {
                self.next = self.score;
                self.score = w;
                self.index = i
            } else {
                self.next = self.next.max(w)
            }
        }
        fn clear(&self) -> bool {
            self.score >= 2 && self.score > self.next * 2
        }
    }
    let (mut a, mut b) = (vec![Best::default(); na], vec![Best::default(); nb]);
    for (&(i, j), &n) in votes {
        a[i].add(j, n);
        b[j].add(i, n);
    }
    a.iter()
        .enumerate()
        .filter_map(|(i, h)| {
            if !h.clear() {
                return None;
            }
            let r = b[h.index];
            (r.clear() && r.index == i).then_some((i, h.index))
        })
        .collect()
}

// A few unique words in a long, otherwise repetitive agreement are
// enough to suggest a pairing, but not a confident match. Count *all*
// eligible windows in the denominator, including repeated boilerplate.
fn supported(votes: usize, left: usize, right: usize) -> bool {
    votes >= left.max(right).div_ceil(4)
}

struct Pairs {
    left: Vec<Option<usize>>,
    right: Vec<Option<usize>>,
}

impl Pairs {
    fn new(a: usize, b: usize) -> Self {
        Self {
            left: vec![None; a],
            right: vec![None; b],
        }
    }
    fn bind(&mut self, i: usize, j: usize) -> bool {
        if self.left[i].is_some() || self.right[j].is_some() {
            return false;
        }
        self.left[i] = Some(j);
        self.right[j] = Some(i);
        true
    }
    fn selected(&self) -> Vec<Pair> {
        self.left
            .iter()
            .enumerate()
            .filter_map(|(i, j)| Some((i, (*j)?)))
            .collect()
    }
}

// Exact keys are unique over the document, not just over an alignment gap.
fn once(keys: &[Option<Key>]) -> HashMap<Key, Option<usize>> {
    let mut seen = HashMap::new();
    for (i, key) in keys.iter().enumerate() {
        if let Some(k) = key {
            seen.entry(*k).and_modify(|e| *e = None).or_insert(Some(i));
        }
    }
    seen
}

// In a redline, adjacent pages can each contribute half of a split clause.
// Select a maximum-weight ordered subset of the remaining positive votes
// within each gap. Fenwick prefix maxima keep the cost proportional to the
// sparse votes times log(page count), even for a book with no matches.
// Ties are stable, but none of these links is claimed as an exact match.
fn weighted_gap(votes: &BTreeMap<Pair, usize>, left: &[usize], right: &[usize]) -> Vec<Pair> {
    if left.is_empty() || right.is_empty() {
        return vec![];
    }
    #[derive(Clone, Copy, Default)]
    struct Best {
        score: usize,
        prev: Option<usize>,
    }
    let mut tree = vec![Best::default(); right.len() + 1];
    let mut path = Vec::new();
    let mut winner = Best::default();
    let mut pending = Vec::new();
    for &i in left {
        for (&(_, j), &count) in votes.range((i, right[0])..=(i, right[right.len() - 1])) {
            if count < 2 {
                continue;
            }
            let Ok(rank) = right.binary_search(&j) else {
                continue;
            };
            let mut best = Best::default();
            let mut k = rank;
            while k > 0 {
                if tree[k].score > best.score {
                    best = tree[k];
                }
                k &= k - 1;
            }
            let next = Best {
                score: best.score + count,
                prev: Some(path.len()),
            };
            path.push(((i, j), best.prev));
            if next.score > winner.score {
                winner = next;
            }
            pending.push((rank + 1, next));
        }
        // Postpone updates until the complete row has been read. No path
        // can take two edges from the same left page.
        for (mut rank, candidate) in pending.drain(..) {
            while rank < tree.len() {
                if tree[rank].score < candidate.score {
                    tree[rank] = candidate;
                }
                rank += rank & rank.wrapping_neg();
            }
        }
    }
    let mut ordered = Vec::new();
    let mut cursor = winner.prev;
    while let Some(k) = cursor {
        let (pair, parent) = path[k];
        ordered.push(pair);
        cursor = parent;
    }
    ordered.reverse();
    ordered
}

fn page_links(a: &Index, b: &Index, shared: &BTreeMap<Pair, usize>) -> (Pairs, Vec<PageMatch>) {
    let mut pairs = Pairs::new(a.pages.len(), b.pages.len());
    let mut methods = vec![Link::Unpaired; a.pages.len()];
    if a.map.source.blake3 == b.map.source.blake3 && a.pages.len() == b.pages.len() {
        for (i, m) in methods.iter_mut().enumerate() {
            pairs.bind(i, i);
            *m = Link::SameSource;
        }
    } else {
        let (x, y) = (once(&a.page_keys), once(&b.page_keys));
        for (key, idx) in x {
            if let (Some(i), Some(&Some(j))) = (idx, y.get(&key)) {
                pairs.bind(i, j);
                methods[i] = Link::ExactText;
            }
        }
        let mut votes = BTreeMap::new();
        for (&(i, j), n) in shared {
            *votes.entry((a.page(i), b.page(j))).or_default() += n;
        }
        for (i, j) in mutual(&votes, a.pages.len(), b.pages.len()) {
            if supported(votes[&(i, j)], a.page_windows[i], b.page_windows[j]) && pairs.bind(i, j) {
                methods[i] = Link::SharedPassages;
            }
        }
        let (mut l, mut r) = (0, 0);
        for (end_l, end_r) in sequence::longest_chain(&pairs.selected())
            .into_iter()
            .chain([(a.pages.len(), b.pages.len())])
        {
            let left: Vec<_> = (l..end_l).filter(|&i| pairs.left[i].is_none()).collect();
            let right: Vec<_> = (r..end_r).filter(|&j| pairs.right[j].is_none()).collect();
            for (i, j) in weighted_gap(&votes, &left, &right) {
                if pairs.bind(i, j) {
                    methods[i] = Link::Tentative;
                }
            }
            l = end_l + 1;
            r = end_r + 1;
        }
        // Bounded, equal-size gaps are candidates for visual review. Never
        // imply that identical blanks or ordinal neighbours proved a match.
        let (mut l, mut r) = (0, 0);
        for (end_l, end_r) in sequence::longest_chain(&pairs.selected())
            .into_iter()
            .chain([(a.pages.len(), b.pages.len())])
        {
            let left: Vec<_> = (l..end_l).filter(|&i| pairs.left[i].is_none()).collect();
            let right: Vec<_> = (r..end_r).filter(|&j| pairs.right[j].is_none()).collect();
            if left.len() == right.len() {
                for (i, j) in left.into_iter().zip(right) {
                    if pairs.bind(i, j) {
                        methods[i] = Link::Tentative;
                    }
                }
            }
            l = end_l + 1;
            r = end_r + 1;
        }
    }
    let order = order::classify(&pairs.left);
    let mut report: Vec<_> = pairs
        .left
        .iter()
        .enumerate()
        .map(|(i, j)| PageMatch {
            left: Some(i as u32 + 1),
            right: j.map(|x| x as u32 + 1),
            basis: methods[i],
            reordered: order[i] == Order::Displaced,
            order_uncertain: order[i] == Order::Ambiguous,
        })
        .collect();
    report.extend(
        pairs
            .right
            .iter()
            .enumerate()
            .filter(|(_, v)| v.is_none())
            .map(|(j, _)| PageMatch {
                left: None,
                right: Some(j as u32 + 1),
                basis: Link::Unpaired,
                reordered: false,
                order_uncertain: false,
            }),
    );
    (pairs, report)
}

pub(super) struct Alignment {
    pub pages: Vec<PageMatch>,
    pub left: Vec<Option<usize>>,
    pub right: Vec<Option<usize>>,
    pub order: Vec<Order>,
    pub witnessed: Vec<bool>,
    pub uncertain: Vec<bool>,
}

// Most extracted pictures have an empty text key. Align unique source
// crops on linked pages before a repeated empty key can claim a neighbour.
// This is evidence of position only. It is never a vote for a page link,
// a witness of identical artwork or a reason to ignore edited placement.
fn picture_sites(idx: &Index, page: usize) -> HashMap<[u32; 4], Option<usize>> {
    let mut sites = HashMap::new();
    for &i in &idx.pages[page] {
        let b = idx.lines[i];
        if b.element.role != Role::Picture {
            continue;
        }
        let Some(r) = b.crop else {
            continue;
        };
        if !r.finite() || r.w <= 0. || r.h <= 0. {
            continue;
        }
        let key = [r.x, r.y, r.w, r.h].map(|v| if v == 0. { 0 } else { v.to_bits() });
        sites
            .entry(key)
            .and_modify(|v| *v = None)
            .or_insert(Some(i));
    }
    sites
}

pub(super) fn match_documents(a: &Index, b: &Index, same_map: bool) -> Alignment {
    let mut shared = BTreeMap::new();
    for (key, entry) in &a.unique {
        if let (Some(i), Some(Some(j))) = (entry, b.unique.get(key)) {
            *shared.entry((*i, *j)).or_insert(0usize) += 1;
        }
    }
    let (pp, pages) = page_links(a, b, &shared);
    let mut pairs = Pairs::new(a.lines.len(), b.lines.len());
    let mut uncertain = vec![false; a.lines.len()];
    if same_map {
        let ids: HashMap<_, _> = b
            .lines
            .iter()
            .enumerate()
            .map(|(i, l)| (l.element.id.as_str(), i))
            .collect();
        for (i, line) in a.lines.iter().enumerate() {
            if let Some(&j) = ids.get(line.element.id.as_str()) {
                pairs.bind(i, j);
            }
        }
    } else {
        for (l, r) in pp.selected() {
            let (left, right) = (&a.map.input.pages[l], &b.map.input.pages[r]);
            if (left.width, left.height) != (right.width, right.height) {
                continue;
            }
            let sites = picture_sites(a, l);
            if sites.is_empty() {
                continue;
            }
            for (k, entry) in picture_sites(b, r) {
                if let (Some(&Some(i)), Some(j)) = (sites.get(&k), entry)
                    && a.lines[i].element.text.is_empty()
                    && b.lines[j].element.text.is_empty()
                {
                    pairs.bind(i, j);
                }
            }
        }
        // First align paragraphs across page breaks. A repeated line cannot
        // cross a page boundary solely because it completed a longest chain.
        for (i, j) in sequence::anchors(&a.keys, &b.keys) {
            if pp.left[a.page(i)] == Some(b.page(j)) || shared.contains_key(&(i, j)) {
                pairs.bind(i, j);
            }
        }
        // Reordered paragraphs can fall on either side of the chosen chain.
        for &(i, j) in shared.keys() {
            if a.keys[i] == b.keys[j] {
                pairs.bind(i, j);
            }
        }
        for (i, j) in mutual(&shared, a.lines.len(), b.lines.len()) {
            // Page breaks may split a changed clause away from the page
            // that shared the most text. Keep both readings under review.
            if pairs.bind(i, j)
                && (pp.left[a.page(i)] != Some(b.page(j))
                    || !supported(shared[&(i, j)], a.windows[i], b.windows[j]))
            {
                uncertain[i] = true;
            }
        }
        for (l, r) in pp.selected() {
            let (x, y) = (&a.pages[l], &b.pages[r]);
            let k =
                |idx: &Index, ids: &[usize]| ids.iter().map(|&i| idx.keys[i]).collect::<Vec<_>>();
            for (i, j) in sequence::anchors(&k(a, x), &k(b, y)) {
                pairs.bind(x[i], y[j]);
            }
            // A page number can be classified as a footnote in a different
            // extraction. An identical, unambiguous printed position still
            // points to the same text. Report the structural change once.
            let printed = |idx: &Index, ids: &[usize]| {
                let mut found = HashMap::new();
                for &i in ids {
                    let e = &idx.lines[i].element;
                    if e.text.is_empty() || matches!(e.role, Role::Table | Role::Picture) {
                        continue;
                    }
                    let r = e.bbox;
                    let key = (
                        blake3::hash(e.text.as_bytes()),
                        [r.x, r.y, r.w, r.h].map(f32::to_bits),
                    );
                    found
                        .entry(key)
                        .and_modify(|v| *v = None)
                        .or_insert(Some(i));
                }
                found
            };
            let locations = printed(b, y);
            for (k, v) in printed(a, x) {
                if let (Some(i), Some(&Some(j))) = (v, locations.get(&k)) {
                    pairs.bind(i, j);
                }
            }
            // Pair remaining substitutions only between ordered neighbours.
            let boundaries: Vec<_> = x
                .iter()
                .enumerate()
                .filter_map(|(i, &n)| {
                    let j = pairs.left[n]?;
                    y.binary_search(&j).ok().map(|p| (i, p))
                })
                .collect();
            let (mut start, mut other) = (0, 0);
            for (end, last) in sequence::longest_chain(&boundaries)
                .into_iter()
                .chain([(x.len(), y.len())])
            {
                let u: Vec<_> = x[start..end]
                    .iter()
                    .copied()
                    .filter(|&i| pairs.left[i].is_none())
                    .collect();
                let v: Vec<_> = y[other..last]
                    .iter()
                    .copied()
                    .filter(|&j| pairs.right[j].is_none())
                    .collect();
                if u.len() == v.len() {
                    let multi = u.len() > 1;
                    for (i, j) in u.into_iter().zip(v) {
                        let (one, two) = (a.lines[i], b.lines[j]);
                        if family(one) != family(two) {
                            continue;
                        }
                        pairs.bind(i, j);
                        uncertain[i] = multi
                            || (family(one) == 0
                                && a.keys[i] != b.keys[j]
                                && a.windows[i].max(b.windows[j]) > 0
                                && !supported(
                                    shared.get(&(i, j)).copied().unwrap_or(0),
                                    a.windows[i],
                                    b.windows[j],
                                ))
                            || pages[l].basis == Link::Tentative
                            || (one.element.bbox.overlap_y(&two.element.bbox)
                                < 0.3 * one.element.bbox.h.min(two.element.bbox.h)
                                && !shared.contains_key(&(i, j)));
                    }
                }
                start = end + 1;
                other = last + 1;
            }
        }
    }
    let witnessed = pairs
        .left
        .iter()
        .enumerate()
        .map(|(i, j)| {
            same_map
                || j.is_some_and(|v| {
                    shared.get(&(i, v)).is_some_and(|&n| {
                        a.keys[i] == b.keys[v] || supported(n, a.windows[i], b.windows[v])
                    })
                })
        })
        .collect();
    let order = order::classify(&pairs.left);
    Alignment {
        pages,
        left: pairs.left,
        right: pairs.right,
        order,
        witnessed,
        uncertain,
    }
}
