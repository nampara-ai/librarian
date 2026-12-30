//! Competing readings of one horizontal slice, without changing the evidence.
use super::spelling::{glue_word, recognized};
use crate::layout::{DocumentInput, Exclusion, Origin, PageInput, Rect, Word};
use std::cell::LazyCell;
use std::collections::{BTreeSet, HashMap};

#[derive(Debug)]
pub struct Disagreement {
    pub active: Vec<u32>,
    pub displaced: Vec<u32>,
    pub current: String,
    pub alternative: String,
    pub aligned: bool,
    // A tight box inside an expanded scan can be shown for comparison.
    // This alone never authorizes automatic correction.
    pub centered: bool,
    pub spacing: bool,
}

// Count intact forms even when disputed, but never use a disputed reading
// to establish either part. Only the outside punctuation is incidental.
fn bare(s: &str) -> &str {
    s.trim_matches(|c: char| "\"“”‘’()[],.:;!?".contains(c))
}

#[derive(Default)]
struct Vocabulary {
    words: HashMap<String, Attestation>,
}

#[derive(Default)]
struct Attestation {
    count: usize,
    independent: bool,
}

impl Vocabulary {
    fn new(input: &DocumentInput) -> Self {
        let mut vocab = Self::default();
        for page in &input.pages {
            let mut disputed = vec![false; page.words.len()];
            for w in &page.words {
                if let Some(Exclusion::OcrConflict(id)) = w.excluded
                    && let Some(flag) = disputed.get_mut(id as usize)
                {
                    *flag = true;
                }
            }
            for (w, conflict) in page.words.iter().zip(disputed) {
                if w.excluded.is_some() || w.text.len() > 128 || w.origin == Origin::Model {
                    continue;
                }
                let token = bare(&w.text);
                if token.len() < 2
                    || token.len() > 64
                    || !token.bytes().all(|b| b.is_ascii_alphabetic() || b == b'-')
                {
                    continue;
                }
                // Bound the optional English index. A partial count could
                // misclassify a repeated compound as a one-off fusion.
                if vocab.words.len() >= 100_000 {
                    return Self::default();
                }
                let seen = vocab.words.entry(token.to_ascii_lowercase()).or_default();
                seen.count += 1;
                seen.independent |=
                    !conflict && !w.hyphen && (0.8..=1.).contains(&w.confidence) && usable(page, w);
            }
        }
        vocab
    }

    fn supports(&self, left: &str, right: &str) -> bool {
        let (a, b) = (left.to_ascii_lowercase(), right.to_ascii_lowercase());
        let whole = format!("{a}{b}");
        if recognized(&whole) || self.words.get(&whole).is_none_or(|v| v.count != 1) {
            return false;
        }
        let witnessed = |s: &str| self.words.get(s).is_some_and(|v| v.independent);
        let known = |s: &str| {
            witnessed(s)
                || s.split('-').all(recognized)
                // The longer side may itself contain two joined function words.
                // This is evidence only; never insert a second space.
                || (2..s.len() - 1).any(|i| glue_word(&s[..i]) && glue_word(&s[i..]))
        };
        (glue_word(&a) && b.len() >= 4 && known(&b))
            || (glue_word(&b) && a.len() >= 4 && known(&a))
            || (left == a && a.len() >= 4 && b.len() >= 4 && witnessed(&a) && witnessed(&b))
    }
}

fn spacing_pair<'a>(words: &'a [Word], active: &[u32], old: &[u32]) -> Option<(&'a str, &'a str)> {
    let ([id], [i, j]) = (active, old) else {
        return None;
    };
    let (w, a, b) = (
        &words[*id as usize],
        &words[*i as usize],
        &words[*j as usize],
    );
    // Alternate OCR marks a hidden native anchor OcrLayer even on disagreement.
    if !matches!(w.origin, Origin::Native | Origin::OcrLayer)
        || !w.hidden
        || w.corroborated
        || w.hyphen
        || [a, b].iter().any(|p| {
            p.origin != Origin::Ocr
                || p.hyphen
                || !(0.8..=1.).contains(&p.confidence)
                || p.excluded != Some(Exclusion::OcrConflict(*id))
        })
        || a.line != b.line
        || !same_row(a.bbox, b.bbox)
        || b.bbox.x - a.bbox.right() < 0.1 * a.bbox.h.min(b.bbox.h)
        || w.text.strip_prefix(a.text.as_str()) != Some(b.text.as_str())
    {
        return None;
    }
    let (left, right) = (bare(&a.text), bare(&b.text));
    let prose = |s: &str| {
        s.len() <= 32
            && s.split('-').all(|part| {
                part.len() >= 2
                    && part.as_bytes()[0].is_ascii_alphabetic()
                    && part.bytes().skip(1).all(|c| c.is_ascii_lowercase())
            })
    };
    if !a.text.ends_with(left)
        || !b.text.starts_with(right)
        || !prose(left)
        || !prose(right)
        || (right.as_bytes()[0].is_ascii_uppercase() && !glue_word(left))
    {
        return None;
    }
    Some((left, right))
}

fn usable(page: &PageInput, w: &Word) -> bool {
    let r = w.bbox;
    !w.rotated
        && r.finite()
        && r.x >= 0.
        && r.y >= 0.
        && r.right() > r.x
        && r.bottom() > r.y
        && r.area().is_finite()
        && r.right() <= page.width
        && r.bottom() <= page.height
}

fn same_row(a: Rect, b: Rect) -> bool {
    let h = a.h.min(b.h);
    let (tight, line) = if a.h < b.h { (a, b) } else { (b, a) };
    // One reader boxes ink and another includes line spacing. Consider the
    // second envelope only for closely coincident horizontal extents. A word
    // cannot acquire a neighbouring line or a lost prefix this way.
    let ink_box = line.h <= 3.2 * h
        && a.overlap_y(&b) >= 0.86 * h
        && (a.cy() - b.cy()).abs() <= 0.32 * line.h
        && tight.w > 2.8 * h
        && a.overlap_x(&b) >= 0.80 * a.w.max(b.w)
        && (a.cx() - b.cx()).abs() <= 0.37 * line.h;
    ink_box || (a.h.max(b.h) <= 2. * h && (a.cy() - b.cy()).abs() <= 0.45 * h)
}

// Components start with the parser's actual edges. The first OCR fragment
// can claim a whole hidden word, leaving later fragments without an edge.
fn root(parent: &mut [usize], mut i: usize) -> usize {
    while parent[i] != i {
        parent[i] = parent[parent[i]];
        i = parent[i];
    }
    i
}

fn fuse(words: &[Word], slots: &[usize], parent: &mut [usize], shaky: &mut [bool]) -> bool {
    let mut ends = slots.to_vec();
    ends.sort_unstable_by(|&a, &b| words[a].bbox.right().total_cmp(&words[b].bbox.right()));
    let key = |i: usize| (words[i].bbox.cy().to_bits(), i);
    let mut open = BTreeSet::new();
    let mut expired = 0;
    for &i in slots {
        let a = words[i].bbox;
        while expired < ends.len() && words[ends[expired]].bbox.right() <= a.x {
            open.remove(&key(ends[expired]));
            expired += 1;
        }
        // Nonnegative finite coordinates sort by their IEEE bits. Only inspect
        // boxes still open at this x with centres inside this vertical band.
        let band = (a.y.abs().to_bits(), 0)..=(a.bottom().to_bits(), usize::MAX);
        for (n, &(_, j)) in open.range(band).enumerate() {
            if n == 96 {
                return false; // Never certify a partially explored neighbourhood.
            }
            let b = words[j].bbox;
            if !same_row(a, b) || a.overlap_x(&b) < 0.45 * a.w.min(b.w) {
                continue;
            }
            let (old, live) = match (words[i].excluded, words[j].excluded) {
                (Some(_), None) => (i, j),
                (None, Some(_)) => (j, i),
                _ => {
                    shaky[i] = true;
                    shaky[j] = true;
                    continue;
                }
            };
            let x = root(parent, old);
            let y = root(parent, live);
            if x == y {
                continue;
            }
            // A retained native or confirmed layer word is not a spare OCR
            // fragment. Do not silently consume it to complete another reading.
            if words[live].origin != Origin::Ocr {
                shaky[old] = true;
                shaky[live] = true;
            } else {
                parent[x] = y;
            }
        }
        open.insert(key(i));
    }
    true
}

fn extent(words: &[Word], ids: &[u32]) -> Rect {
    let mut span = words[ids[0] as usize].bbox;
    for &id in &ids[1..] {
        span = span.union(&words[id as usize].bbox);
    }
    span
}

fn aligned(words: &[Word], active: &[u32], displaced: &[u32]) -> bool {
    let a = extent(words, active);
    let b = extent(words, displaced);
    let h = a.h.min(b.h);
    let span = if active.len() == 1 && displaced.len() == 1 {
        ((a.h + b.h) * 0.5).min(h * 2.)
    } else {
        h
    };
    // Some line recognizers pad both ends of a long word by half a
    // glyph. Allow this only for a single centered token, never a prefix.
    let padded = active.len() == 1
        && displaced.len() == 1
        && a.w.min(b.w) >= 4.0 * span
        && (a.cx() - b.cx()).abs() <= 0.18 * span;
    let tolerance = ((if padded { 0.62 } else { 0.55 }) * span).min(0.25 * a.w.min(b.w));
    if !same_row(a, b)
        || (a.x - b.x).abs() > tolerance
        || (a.right() - b.right()).abs() > tolerance
        || a.overlap_x(&b) < 0.8 * a.w.max(b.w)
    {
        return false;
    }
    // The outer edges alone cannot justify an extra token in a gutter or
    // beyond the other reading. Require local support in both directions.
    for (side, other) in [(active, displaced), (displaced, active)] {
        let rect = |id: u32| words[id as usize].bbox;
        if side.windows(2).any(|pair| {
            let left = rect(pair[0]);
            let right = rect(pair[1]);
            right.x - left.right() > 0.9 * h || left.overlap_x(&right) > 0.25 * left.w.min(right.w)
        }) {
            return false;
        }
        for &id in side {
            let r = rect(id);
            if !same_row(r, a)
                || !same_row(r, b)
                || !other.iter().any(|&j| {
                    let s = rect(j);
                    same_row(r, s) && r.overlap_x(&s) >= 0.6 * r.w.min(s.w)
                })
            {
                return false;
            }
        }
    }
    true
}

/// Page-local word slots in left-to-right order. `aligned` concerns only
/// geometry and slice completeness, never which transcription to prefer.
pub fn collect(input: &DocumentInput) -> impl Iterator<Item = (u32, Vec<Disagreement>)> + '_ {
    let vocab = LazyCell::new(|| Vocabulary::new(input));
    input
        .pages
        .iter()
        .map(move |page| (page.number, readings(page, &vocab)))
}

// A tight hidden token and a padded OCR line can cover the same ink even
// when their heights differ. Confine this to direct, isolated conflicts.
// The ordinary block owner, text binding and review checks still apply.
fn centered_reading(words: &[Word], active: &[u32], other: &[u32]) -> bool {
    let [slot] = active else { return false };
    let src = &words[*slot as usize];
    if words.len() > 512
        || !src.hidden
        || src.origin != Origin::OcrLayer
        || src.leftward
        || !src.scripts.is_empty()
        || src.superscript_start.is_some()
        || src.text.len() > 64
        || !(1..=2).contains(&other.len())
        || other.iter().any(|&j| {
            let v = &words[j as usize];
            v.origin != Origin::Ocr
                || v.hidden
                || v.excluded != Some(Exclusion::OcrConflict(*slot))
                || v.leftward
                || !v.scripts.is_empty()
                || v.superscript_start.is_some()
        })
    {
        return false;
    }
    let a = src.bbox;
    let b = extent(words, other);
    if b.h < a.h
        || b.h > 3. * a.h
        || b.w < a.w
        || b.w > 2.1 * a.w
        || (a.cx() - b.cx()).abs() > 0.14 * b.h
        || (a.cy() - b.cy()).abs() > 0.15 * b.h
        || (a.x - b.x).abs() > 0.48 * b.h
        || (a.right() - b.right()).abs() > 0.48 * b.h
        || a.intersection_area(&b) < 0.95 * a.area()
    {
        return false;
    }
    let current = &src.text;
    let first = &words[other[0] as usize];
    let letters = |s: &str| s.bytes().all(|b| b.is_ascii_alphabetic());
    if let [_, second] = other {
        let next = &words[*second as usize];
        // One fused word versus two adjacent, independently covered words.
        // Their ordinary letters must agree except for a single glyph.
        if current.len() != first.text.len() + next.text.len()
            || !letters(current)
            || first.text.len() < 3
            || next.text.len() < 3
            || !letters(&first.text)
            || !letters(&next.text)
            || first.line != next.line
            || a.w < 3. * b.h
            || !(0.0..=0.4 * b.h).contains(&(next.bbox.x - first.bbox.right()))
            || !same_row(first.bbox, next.bbox)
            || [first, next].iter().any(|part| {
                part.bbox.overlap_x(&a) < 0.7 * part.bbox.w || part.bbox.overlap_y(&a) < 0.85 * a.h
            })
            || current
                .bytes()
                .zip(first.text.bytes().chain(next.text.bytes()))
                .filter(|(l, r)| l != r)
                .count()
                != 1
        {
            return false;
        }
    } else {
        let case =
            letters(current) && current.len() >= 2 && current.eq_ignore_ascii_case(&first.text);
        let initial = current.strip_suffix(',').is_some_and(|letter| {
            letter.len() == 1
                && letter.as_bytes()[0].is_ascii_uppercase()
                && first.text.strip_suffix(".,") == Some(letter)
        });
        if !case && !initial {
            return false;
        }
    }
    // A competing letter, punctuation mark or prefix cannot be borrowed
    // from a neighbour, even if it occupies a different line of the scan.
    !words.iter().enumerate().any(|(i, w)| {
        i != *slot as usize
            && (w.excluded.is_none() || matches!(w.excluded, Some(Exclusion::OcrConflict(_))))
            && !other.contains(&(i as u32))
            && (w.bbox.intersection_area(&b) > 0. || w.bbox.intersection_area(&a) > 0.)
    })
}

fn readings(
    page: &PageInput,
    vocab: &LazyCell<Vocabulary, impl FnOnce() -> Vocabulary>,
) -> Vec<Disagreement> {
    let words = &page.words;
    if !page.width.is_finite() || !page.height.is_finite() || words.len() > u32::MAX as usize {
        return Vec::new();
    }
    let mut parent: Vec<_> = (0..words.len()).collect();
    let mut shaky = vec![false; words.len()];
    let mut off_row = vec![false; words.len()];
    let mut slots = Vec::new();
    let mut conflicts = 0;
    for (i, w) in words.iter().enumerate() {
        match w.excluded {
            Some(
                Exclusion::Invisible
                | Exclusion::NoContrast
                | Exclusion::UnanchoredOcr
                | Exclusion::Covered
                | Exclusion::Undecodable
                | Exclusion::Coincident(_)
                | Exclusion::Filled,
            ) => continue,
            Some(Exclusion::OcrConflict(slot)) => {
                let j = slot as usize;
                let Some(target) = words.get(j) else { continue };
                if target.excluded.is_some() || !usable(page, target) || !usable(page, w) {
                    shaky[j] = true;
                    continue;
                }
                let (a, b) = (w.bbox, target.bbox);
                if a.overlap_y(&b) == 0. || a.x.max(b.x) - a.right().min(b.right()) > a.h.min(b.h) {
                    shaky[j] = true;
                    continue;
                }
                parent[i] = j;
                off_row[i] = !same_row(a, b);
                shaky[i] |= a.overlap_x(&b) < 0.4 * a.w.min(b.w);
                conflicts += 1;
            }
            None if !usable(page, w) => continue,
            None => {}
        }
        slots.push(i);
    }
    if conflicts == 0 {
        return Vec::new();
    }
    slots.sort_by(|&i, &j| words[i].bbox.x.total_cmp(&words[j].bbox.x));
    let complete = fuse(words, &slots, &mut parent, &mut shaky);
    for &i in &slots {
        parent[i] = root(&mut parent, i);
    }
    slots.sort_by_key(|&i| parent[i]);
    let mut out = Vec::new();
    for group in slots.chunk_by(|&i, &j| parent[i] == parent[j]) {
        // Never truncate either side to fit a question.
        if group.len() < 2 || group.len() > 32 || group.iter().any(|&i| words[i].text.len() > 512) {
            continue;
        }
        let (mut active, displaced): (Vec<_>, Vec<_>) = group
            .iter()
            .map(|&i| i as u32)
            .partition(|&i| words[i as usize].excluded.is_none());
        if displaced.is_empty() || active.is_empty() {
            continue;
        }
        let join = |ids: &[u32]| {
            ids.iter()
                .map(|&i| words[i as usize].text.as_str())
                .collect::<Vec<_>>()
                .join(" ")
        };
        let mut current = join(&active);
        let alternative = join(&displaced);
        let ink = |c: &char| !c.is_whitespace();
        let spacing = current
            .chars()
            .filter(ink)
            .eq(alternative.chars().filter(ink));
        let intact = complete
            && group
                .iter()
                .all(|&i| !shaky[i] && !words[i].text.trim().is_empty())
            && current.chars().any(char::is_alphanumeric)
            && alternative.chars().any(char::is_alphanumeric);
        // A competing registration mark can cover two hidden source words.
        // Offering the base alone would duplicate the mark after approval.
        // Hold the pair when the second slot has independent claims or the
        // optical reading does not cover the raised glyph.
        let positioned = if let ([host], [rival]) = (active.as_slice(), displaced.as_slice())
            && matches!(alternative.strip_prefix(current.as_str()), Some("®" | "™"))
            && let Some(mark) = super::covers::raised_after(page, *host)
        {
            let i = mark as usize;
            let glyph = &words[i];
            let reading = &words[*rival as usize];
            // The printed superscript contributes to the right edge.
            // Compare the complete ink envelope, then require support
            // for each constituent. Never relax ordinary word alignment.
            let base = words[*host as usize].bbox;
            let both = base.union(&glyph.bbox);
            let ink = reading.bbox;
            let tolerance = 0.25 * both.h.min(ink.h);
            let supported = reading.origin == Origin::Ocr
                && reading.excluded == Some(Exclusion::OcrConflict(*host))
                && !glyph.corroborated
                && !shaky[i]
                && parent[i] == i
                && !parent.iter().enumerate().any(|(j, &p)| j != i && p == i)
                && same_row(both, ink)
                && (both.x - ink.x).abs() <= tolerance
                && (both.right() - ink.right()).abs() <= tolerance
                && [base, glyph.bbox]
                    .iter()
                    .all(|r| ink.intersection_area(r) >= 0.8 * r.area());
            active.push(mark);
            current.push(' ');
            current.push_str(&glyph.text);
            supported
        } else {
            aligned(words, &active, &displaced)
        };
        // Even if the raised mark fails the ordering test (for example
        // at a line end), never append a symbol over a separate live slot.
        // The inspection is bounded, so hold the case on very dense pages.
        // A comma or period after the symbol must not bypass the overlap check.
        let adds_mark = ['®', '™'].into_iter().any(|symbol| {
            alternative.contains(symbol)
                && alternative.matches(symbol).count() > current.matches(symbol).count()
        });
        let positioned = positioned && group.iter().all(|&i| !off_row[i]);
        let centered = intact
            && !positioned
            && !spacing
            && !adds_mark
            && centered_reading(words, &active, &displaced);
        let aligned = intact
            && positioned
            && (!adds_mark || {
                words.len() <= 512
                    && !words.iter().enumerate().any(|(j, w)| {
                        w.excluded.is_none()
                            && !active.contains(&(j as u32))
                            && w.bbox.area() > 0.
                            && displaced.iter().any(|&id| {
                                let overlap = words[id as usize].bbox.intersection_area(&w.bbox);
                                let text = w.text.trim();
                                let single_mark = text == "*"
                                    || (text.len() == 1 && text.as_bytes()[0].is_ascii_digit());
                                overlap >= 0.5 * w.bbox.area() || (single_mark && overlap > 0.)
                            })
                    })
            });
        if spacing
            && !(aligned
                && spacing_pair(words, &active, &displaced)
                    .is_some_and(|(a, b)| vocab.supports(a, b)))
        {
            continue;
        }
        out.push(Disagreement {
            active,
            displaced,
            current,
            alternative,
            aligned,
            centered,
            spacing,
        });
    }
    out.sort_unstable_by_key(|d| d.active[0]);
    out
}
