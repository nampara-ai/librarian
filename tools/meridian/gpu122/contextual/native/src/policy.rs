use crate::{Decision, Language, Word};
use smallvec::{SmallVec, smallvec};
use std::io::Result;

fn upper(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_uppercase())
}
fn title(s: &str) -> bool {
    s.as_bytes().first().is_some_and(u8::is_ascii_uppercase)
        && s.as_bytes()[1..].iter().all(u8::is_ascii_lowercase)
}

fn rect(b: [i32; 4]) -> [i64; 4] {
    b.map(i64::from)
}

pub(super) fn distinct(a: [i32; 4], b: [i32; 4]) -> bool {
    let [x, y, r, s] = rect(a);
    let [l, k, u, v] = rect(b);
    let area = |w: i64, h: i64| w as f64 * h as f64;
    let overlap = area((r.min(u) - x.max(l)).max(0), (s.min(v) - y.max(k)).max(0));
    overlap < 0.2 * area(r - x, s - y).min(area(u - l, v - k))
}

fn aligned(a: [i32; 4], b: [i32; 4]) -> bool {
    let [x, y, r, s] = rect(a);
    let [l, k, u, v] = rect(b);
    !(x < u && l < r)
        && (s.min(v) - y.max(k)) as f64 >= 0.6 * (s - y).max(v - k) as f64
        && (x - u).max(l - r) <= 3 * (s - y).min(v - k)
}

#[derive(Clone, Copy, PartialEq)]
enum Link<'a> {
    None,
    Unique(usize, &'a str, &'a str),
    Ambiguous,
}

impl Link<'_> {
    fn add(&mut self, edge: Self) {
        if *self == Self::None || *self == edge {
            *self = edge
        } else {
            *self = Self::Ambiguous
        }
    }
}

fn bridge(left: &str, right: &str, lang: &Language) -> Result<bool> {
    let mut key = String::with_capacity(left.len() + right.len() + 1);
    key.push_str(left);
    let mut found = false;
    for mid in std::iter::once(None).chain(('a'..='z').map(Some)) {
        key.truncate(left.len());
        if let Some(c) = mid {
            key.push(c)
        }
        key.push_str(right);
        if lang.entry(&key)?.rank != u32::MAX {
            if found {
                return Ok(false);
            }
            found = true;
        }
    }
    Ok(found)
}

pub(super) fn joins<'a>(
    group: &[Word<'a>],
    lang: &Language,
) -> Result<SmallVec<[Option<&'a str>; 5]>> {
    let mut edges: SmallVec<[Link<'a>; 5]> = smallvec![Link::None;group.len()];
    for (i, a) in group.iter().enumerate() {
        let first = a.original;
        if first.len() < 3 || !upper(first) {
            continue;
        }
        for (w, p) in &a.data.beam {
            if *p < 0.30
                || !w.starts_with(first)
                || w.chars().count() != first.len() + 1
                || !lang.alpha(w)
            {
                continue;
            }
            for (j, b) in group.iter().enumerate() {
                let last = b.original;
                if i == j || last.len() < 3 || !upper(last) || !aligned(a.row.bounds, b.row.bounds)
                {
                    continue;
                }
                for (h, q) in &b.data.beam {
                    if *q >= 0.30
                        && h.ends_with(last)
                        && h.chars().count() == last.len() + 1
                        && lang.alpha(h)
                        && bridge(&lang.key(w), &lang.key(h), lang)?
                    {
                        edges[i].add(Link::Unique(j, w, h));
                        edges[j].add(Link::Unique(i, h, w));
                    }
                }
            }
        }
    }
    Ok(edges
        .iter()
        .map(|link| match *link {
            Link::Unique(j, w, _) if matches!(edges[j], Link::Unique(..)) => Some(w),
            _ => None,
        })
        .collect())
}

fn one(a: &str, b: &str) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut seen = false;
    for (x, y) in a.bytes().zip(b.bytes()) {
        if x != y {
            if seen {
                return false;
            }
            seen = true;
        }
    }
    seen
}

fn distance<T: PartialEq>(a: &[T], b: &[T]) -> usize {
    let prefix = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let (a, b) = (&a[prefix..], &b[prefix..]);
    let suffix = a
        .iter()
        .rev()
        .zip(b.iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    let (a, b) = (&a[..a.len() - suffix], &b[..b.len() - suffix]);
    if a.is_empty() || b.is_empty() {
        return a.len() + b.len();
    }
    let mut costs: SmallVec<[usize; 32]> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut diag = i;
        costs[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let above = costs[j + 1];
            costs[j + 1] = (diag + usize::from(x != y)).min(1 + above.min(costs[j]));
            diag = above;
        }
    }
    costs[b.len()]
}

fn close(v: &str, new: &str) -> bool {
    if v.is_ascii() {
        v.len() == new.len() && distance(v.as_bytes(), new.as_bytes()) <= 2
    } else {
        v.chars().count() == new.len()
            && distance(
                &v.chars().collect::<Vec<_>>(),
                &new.chars().collect::<Vec<_>>(),
            ) <= 2
    }
}

fn consensus(w: &Word<'_>, lang: &Language, new: &str) -> bool {
    if w.old.len() != new.len()
        || !one(&w.old, new)
        || !w
            .old
            .bytes()
            .zip(new.bytes())
            .any(|t| matches!(t, (b'i', b'l') | (b'l', b'i')))
    {
        return false;
    }
    let keys: SmallVec<[_; 5]> = w.data.beam.iter().map(|(t, _)| lang.key(t)).collect();
    let mut unique: SmallVec<[&str; 5]> = SmallVec::new();
    for (key, (raw, _)) in keys.iter().zip(&w.data.beam) {
        if !raw.is_empty()
            && raw.bytes().all(|b| b.is_ascii_alphabetic())
            && !unique.contains(&key.as_ref())
        {
            unique.push(key)
        }
    }
    if unique.len() < 3 || unique.iter().all(|x| x.len() == new.len()) {
        return false;
    }
    let mut costs = [0usize; 5];
    for i in 0..unique.len() {
        for j in 0..i {
            let d = distance(unique[i].as_bytes(), unique[j].as_bytes());
            costs[i] += d;
            costs[j] += d;
        }
    }
    let Some(best) = unique.iter().position(|s| *s == new) else {
        return false;
    };
    (0..unique.len()).all(|i| i == best || costs[i] > costs[best])
}

fn unique_lexical(w: &Word<'_>, new: &str, lang: &Language) -> Result<bool> {
    for (raw, p) in &w.data.beam {
        let t = &*lang.key(raw);
        if *p >= 0.5
            && t != new
            && t.is_ascii()
            && raw.chars().count() == w.old.len()
            && distance(t.as_bytes(), w.old.as_bytes()) == 1
            && lang.entry(t)?.lemma
        {
            return Ok(false);
        }
    }
    Ok(true)
}

fn vowel_vote(w: &Word<'_>, new: &str, lang: &Language) -> bool {
    w.support <= 2
        && w.row.views.iter().any(|(raw, _)| {
            let t = &*lang.key(raw);
            t.is_ascii()
                && one(t, new)
                && one(t, &w.old)
                && t.bytes()
                    .zip(new.bytes())
                    .all(|(a, b)| a == b || b"aeiou".contains(&a))
        })
}

fn reason<'a>(
    w: &Word<'a>,
    group: &[Word<'a>],
    link: Option<&str>,
    lang: &Language,
    i: usize,
    why: &mut Vec<&'static str>,
) -> Result<()> {
    let original = w.original;
    let old = &*w.old;
    let (word, p) = &w.data.beam[i];
    let p = *p;
    if (p < 0.30 && link != Some(word.as_str()))
        || word.is_empty()
        || !word.bytes().all(|c| c.is_ascii_alphabetic())
        || word.eq_ignore_ascii_case(old)
    {
        return Ok(());
    }
    let new = &*lang.key(word);
    if Some(word.as_str()) == link {
        why.push("paired_fragments")
    }
    if i < 2
        && original.len() == 2
        && original.as_bytes()[0].is_ascii_alphabetic()
        && original.ends_with('.')
        && word == &original[..1]
        && p >= 0.30
        && w.support <= 2
        && w.neighbors(group, 2).any(|s| s == new)
    {
        why.push("repeated_initial");
    }
    if original.is_empty() || !original.bytes().all(|c| c.is_ascii_alphabetic()) {
        return Ok(());
    }
    if p >= 0.5 && w.support <= 2 && consensus(w, lang, new) {
        why.push("stroke_consensus")
    }
    if i < 2
        && (2..=4).contains(&old.len())
        && upper(original)
        && word.len() == original.len() + 1
        && word.starts_with(original)
        && word.as_bytes().last() == original.as_bytes().last()
        && w.support <= 3
        && p >= 0.6
        && w.data.contrast.0 == *word
    {
        why.push("repeated_stroke");
    }
    if old.len() == 2
        && new.len() == 3
        && upper(original)
        && upper(word)
        && new.as_bytes()[0] == old.as_bytes()[0]
        && new.as_bytes()[2] == old.as_bytes()[1]
        && w.support <= 3
        && i < 2
        && p >= 0.6
    {
        let e = lang.entry(new)?;
        if e.lemma
            && e.rank < 10000
            && w.neighbors(group, 3)
                .any(|s| s == &new[1..] || s == &new[..2])
        {
            why.push("overlapping_fragments")
        }
    }
    if old.len() == 2
        && new.len() == 2
        && original == old
        && upper(word)
        && new.as_bytes()[0] == old.as_bytes()[0]
        && p >= 0.30
        && w.neighbors(group, 3).next().is_some()
        && w.extra.iter().filter(|(s, _)| s == word).take(2).count() == 2
    {
        let [x, y, r, s] = rect(w.row.bounds);
        if (r - x).max(s - y) < 16 {
            why.push("expanded_crop")
        }
    }
    let lexical = old.len() >= 5
        && i < 2
        && p >= 0.6
        && w.locked < 0.97
        && upper(original) == upper(word)
        && one(old, new);
    let cluster = new.len() >= 3
        && old.len() >= 6
        && w.support <= 1
        && p >= 0.6
        && i < 3
        && title(original)
        && title(word);
    let semantic =
        i < 4 && p >= 0.38 && new.len() >= 3 && upper(original) && upper(word) && one(old, new);
    if !(lexical || cluster || semantic) {
        return Ok(());
    }
    let e = lang.entry(new)?;
    if !(lexical && e.lemma) && e.rank >= 10000 {
        return Ok(());
    }
    let prev = lang.entry(old)?;
    let known = lang.known(old, prev)?;
    if lexical && e.lemma && !known && unique_lexical(w, new, lang)? {
        why.push("single_lexical_neighbor")
    }
    if e.rank >= 10000 || !lang.known(new, e)? {
        return Ok(());
    }
    if cluster && !known {
        let mut found = None;
        for (raw, _) in &w.row.views {
            let t = lang.key(raw);
            if t != old && close(&t, new) {
                if found.as_ref().is_some_and(|s| *s != t) {
                    why.push("reader_cluster");
                    break;
                }
                found = Some(t);
            }
        }
    }
    if semantic && (!known || vowel_vote(w, new, lang)) {
        for other in w.neighbors(group, 3).filter(|s| s.chars().count() >= 3) {
            let near = lang.entry(other)?;
            let score = lang.cosine(e, near);
            if score > 0.28 && score - lang.cosine(prev, near) > 0.23 {
                why.push("semantic_neighbor");
                break;
            }
        }
    }
    Ok(())
}

pub(super) fn decide<'a>(
    w: &Word<'a>,
    group: &[Word<'a>],
    link: Option<&str>,
    lang: &Language,
) -> Result<Decision<'a>> {
    let original = w.original;
    let prior = w.prior;
    let mut selected = prior;
    let mut reasons = Vec::new();
    if prior != original {
        reasons.push("prior_disagreement")
    } else {
        for i in 0..w.data.beam.len() {
            let before = reasons.len();
            reason(w, group, link, lang, i, &mut reasons)?;
            if reasons.len() != before {
                let word = &w.data.beam[i].0;
                if before > 0 && selected != word {
                    selected = original;
                    reasons.clear();
                    reasons.push("conflict_keep");
                    break;
                }
                selected = word;
            }
        }
    }
    let rank = w
        .data
        .beam
        .iter()
        .position(|(s, _)| s == selected)
        .map(|x| x + 1);
    Ok(Decision {
        original,
        prior,
        selected,
        rank,
        reasons,
    })
}
