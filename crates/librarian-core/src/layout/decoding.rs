//! A broken font can emit printable Latin characters for a different script.
//! Share the OCR reader's evidence with the raw page route and Studio.
//! Only a separate optical reading may displace any native source words.
use super::{DocumentInput, Origin, PageInput, Word};

/// A high-confidence OCR token can still mix a digit and a lookalike.
/// Navigate to the source only. Neither a replacement digit nor a numeric
/// value follows from this shape, which can also be an identifier.
pub fn numeric_lookalike(word: &Word) -> bool {
    if word.excluded.is_some()
        || !(word.hidden || matches!(word.origin, Origin::Ocr | Origin::OcrLayer))
    {
        return false;
    }
    let core = word.text.trim_matches(|c: char| {
        c.is_ascii_punctuation()
            || c.is_whitespace()
            || matches!(c, '’' | '‘' | '“' | '”' | '€' | '£' | '−' | '¥')
    });
    if !(2..=24).contains(&core.len()) {
        return false;
    }
    let bytes = core.as_bytes();
    // Dates, section references and page numbers often have two glyphs.
    // Either position can be a letter. A dotted i can also be a unit or an
    // index, so require a longer run of digits before a final dotted i.
    if let [a, b] = bytes {
        let letter = |c: u8| matches!(c, b'l' | b'I' | b'o' | b'O');
        return a.is_ascii_digit() && letter(*b) || letter(*a) && b.is_ascii_digit();
    }
    if let Some(prefix) = bytes.strip_suffix(b"i") {
        return prefix.iter().all(u8::is_ascii_digit);
    }
    let mut glyph = None;
    let mut digits = 0;
    for (i, &b) in bytes.iter().enumerate() {
        match b {
            b'0'..=b'9' => digits += 1,
            b'o' | b'O' | b'I' | b'l' if glyph.is_none() => glyph = Some(i),
            b',' | b'.' | b'/' | b'-' | b':' => {}
            _ => return false,
        }
    }
    // A letter isolated between separators can be a reference section.
    digits >= 2
        && glyph.is_some_and(|i| {
            (i > 0 && bytes[i - 1].is_ascii_digit())
                || bytes.get(i + 1).is_some_and(u8::is_ascii_digit)
        })
}

/// Mark a lone letter only when an optical reader placed it in the digit
/// slot of a measured value. A neighbor must be adjacent in both the
/// source stream and the print. Do not pair across a gap, column or row.
pub fn numeric_lookalike_at(page: &PageInput, i: usize) -> bool {
    let Some(word) = page.words.get(i) else {
        return false;
    };
    if numeric_lookalike(word) {
        return true;
    }
    let live = |w: &Word| {
        w.origin == Origin::Ocr
            && w.excluded.is_none()
            && !w.hidden
            && !w.rotated
            && w.quarter_turns == 0
    };
    if !live(word) {
        return false;
    }
    let joins = |left: &Word, right: &Word| {
        let (l, r) = (left.bbox, right.bbox);
        let h = l.h.max(r.h);
        left.line == right.line
            && h > 0.
            && r.x > l.x
            && (-0.2 * h..=h).contains(&(r.x - l.right()))
            && l.overlap_y(&r) >= 0.25 * l.h.min(r.h)
    };
    let prefix = ['£', '€', '$', '¥', '₹', '±', '∓'];
    let suffix = ['%', '‰'];
    let letter = |s: &str| matches!(s, "I" | "l" | "O" | "o");
    let s = word.text.as_str();
    if !letter(s) {
        return s.strip_prefix(prefix).is_some_and(letter)
            || s.strip_suffix(suffix).is_some_and(letter);
    }
    i.checked_sub(1).is_some_and(|j| {
        let prev = &page.words[j];
        live(prev) && prev.text.strip_prefix(prefix) == Some("") && joins(prev, word)
    }) || page.words.get(i + 1).is_some_and(|next| {
        live(next) && next.text.strip_suffix(suffix) == Some("") && joins(word, next)
    })
}

#[derive(Default, Clone, Copy)]
struct Tally {
    chars: usize,
    lost: usize,
    words: usize,
    vowelless: usize,
    riddled: usize,
    high_latin: usize,
    high_capitals: usize,
    capital_set: u32,
    dense_words: usize,
}

pub fn lost(c: char) -> bool {
    c == char::REPLACEMENT_CHARACTER || matches!(c as u32, 0xe000..=0xf8ff | 0xf0000..=0x10fffd)
}

fn plain(word: &Word) -> bool {
    word.excluded.is_none() && !word.hidden
}

pub fn address(text: &str) -> bool {
    text.contains("://") || text.contains("www.") || (text.contains('@') && text.contains('.'))
}

impl Tally {
    fn add(&mut self, text: &str) {
        let (mut letters, mut foreign, mut vowel) = (0, false, false);
        let (mut previous, mut between, mut riddled) = (false, false, false);
        let mut high_letters = 0;
        let prior_capitals = self.high_capitals;
        for c in text.chars() {
            self.chars += 1;
            match c {
                'À'..='Ö' | 'Ø'..='Þ' => {
                    self.high_capitals += 1;
                    self.capital_set |= 1 << (c as u32 - 'À' as u32);
                    high_letters += 1;
                }
                'ß'..='ö' | 'ø'..='ÿ' => high_letters += 1,
                _ => {}
            }
            self.lost += usize::from(lost(c));
            let letter = c.is_ascii_alphabetic();
            if letter {
                letters += 1;
                vowel |= "aeiouy".contains(c.to_ascii_lowercase());
                riddled |= between;
            } else {
                foreign |= !c.is_ascii() && c.is_alphabetic();
            }
            between = previous && !letter && "@><§?!#$%=+*;|\\^~{}[]\"".contains(c);
            previous = letter;
        }
        self.high_latin += high_letters;
        self.dense_words += usize::from(high_letters >= 3 && self.high_capitals > prior_capitals);
        if letters >= 4 && !foreign && !address(text) {
            self.words += 1;
            self.vowelless += usize::from(!vowel);
            self.riddled += usize::from(riddled);
        }
    }

    fn scrambled(self) -> bool {
        self.words >= 15 && self.riddled * 12 >= self.words && self.vowelless * 7 >= self.words
    }

    // Some embedded fonts map glyphs to the upper half of Latin-1. Require
    // dense runs, a varied set of capitals and sustained evidence. This can
    // nominate a Studio read, never decide whether to accept its words.
    fn suspect_native(self) -> bool {
        self.scrambled()
            || (self.chars >= 96
                && self.high_latin * 2 >= self.chars
                && self.high_capitals * 6 >= self.chars
                && self.capital_set.count_ones() >= 5
                && self.dense_words >= 8)
    }

    fn missing(self) -> bool {
        self.chars >= 8 && self.lost * 7 > self.chars
    }
}

/// Apply the font loss rule to a bounded group of printed cells, even
/// when compact layout exports no longer carry a per-word font index.
pub(crate) fn severe_glyph_loss<'a>(text: impl Iterator<Item = &'a str>) -> bool {
    let mut tally = Tally::default();
    for part in text {
        tally.add(part);
    }
    tally.missing()
}

fn inspect(input: &DocumentInput, native_only: bool) -> Vec<Tally> {
    let mut tallies = vec![Tally::default(); input.fonts.len()];
    for word in input.pages.iter().flat_map(|page| &page.words) {
        if let Some(tally) = tallies.get_mut(word.font as usize)
            && plain(word)
            && (!native_only || word.origin == Origin::Native)
        {
            tally.add(&word.text);
        }
    }
    tallies
}

/// Preflight for the native OCR reader, before optical confirmation.
pub fn broken_fonts(input: &DocumentInput) -> Vec<bool> {
    inspect(input, false)
        .into_iter()
        .map(|t| t.missing() || t.scrambled())
        .collect()
}

/// Native mappings for an opted-in Studio import. A hidden text layer
/// cannot nominate a visible font for replacement on another page.
pub fn broken_native_fonts(input: &DocumentInput) -> Vec<bool> {
    inspect(input, true)
        .into_iter()
        .map(|t| t.missing() || t.suspect_native())
        .collect()
}

/// Font names can alias unrelated subsets on different pages. Recheck
/// Studio nominations on just this page, without a fonts × pages matrix.
pub fn local_failures(page: &PageInput) -> std::collections::BTreeSet<u32> {
    let mut tallies = std::collections::BTreeMap::<_, Tally>::new();
    for word in &page.words {
        if plain(word) && word.origin == Origin::Native {
            tallies.entry(word.font).or_default().add(&word.text);
        }
    }
    tallies
        .into_iter()
        .filter_map(|(font, t)| (t.missing() || t.suspect_native()).then_some(font))
        .collect()
}

/// Numerals from a damaged native encoding can look valid even when a
/// renderer paints other digits. Count the original undecodable layer
/// when reopening an optical derivative, but offer only live word slots.
/// Never apply a broken subset on one page to a font on another.
pub fn damaged_numbers(page: &PageInput) -> Vec<u32> {
    damaged_number_slots(&page.words)
}

// The record reader gets positioned words without the Studio page wrapper.
// Keep the font population and exclusions identical in both paths.
pub(crate) fn damaged_number_slots(words: &[Word]) -> Vec<u32> {
    let relevant = |w: &Word| {
        w.origin == Origin::Native
            && !w.hidden
            && matches!(w.excluded, None | Some(super::Exclusion::Undecodable))
    };
    if !words
        .iter()
        .any(|w| relevant(w) && w.text.chars().any(lost))
    {
        return Vec::new();
    }
    let mut by_font = std::collections::BTreeMap::<_, Tally>::new();
    for word in words.iter().filter(|w| relevant(w)) {
        by_font.entry(word.font).or_default().add(&word.text);
    }
    words
        .iter()
        .enumerate()
        .filter_map(|(i, w)| {
            (plain(w)
                && w.origin == Origin::Native
                && !w.reread
                && !w.corroborated
                && !w.has_glyph_readings()
                && by_font.get(&w.font).is_some_and(|t| t.missing())
                && w.text.chars().any(char::is_numeric))
            .then_some(i as u32)
        })
        .collect()
}

// This is a nomination only, on an already failed font. Keep explicit
// signs, decimals, attached currency symbols and reference marks protected.
pub(crate) fn digit_candidate(s: &str) -> bool {
    (1..=32).contains(&s.len())
        && s.bytes().any(|b| b.is_ascii_digit())
        && s.bytes()
            .all(|b| b.is_ascii_digit() || b.is_ascii_uppercase() || b == b':')
}

// Count supporting lines per character. For the less regular shapes insist
// on a changed *digit* at the same address, even in a mixed source token.
// Do not strip suffixes, infer punctuation or change any OCR character.
pub(crate) fn digit_support(s: &str, seen: &str) -> Option<usize> {
    if !digit_candidate(s) || s.len() != seen.len() || s == seen {
        return None;
    }
    let digits = |t: &str| t.bytes().all(|b| b.is_ascii_digit());
    if s.len() > 1 && digits(s) && digits(seen) {
        return Some(3);
    }
    if !digits(seen) {
        let (left, right) = seen.split_once(',')?;
        if !(1..=3).contains(&left.len())
            || left.starts_with('0')
            || right.len() != 3
            || !digits(left)
            || !digits(right)
        {
            return None;
        }
    }
    s.bytes()
        .zip(seen.bytes())
        .any(|(a, b)| a.is_ascii_digit() && b.is_ascii_digit() && a != b)
        .then_some(4)
}

/// Original native slots displaced by a whole-page optical pass. A
/// measured overlap says where to inspect, never whether a word is true.
/// An absent measurement is different from two empty lists.
#[derive(serde::Serialize)]
pub struct OpticalRecovery {
    pub displaced: usize,
    pub coverage: Option<CoverageGaps>,
}

#[derive(serde::Serialize)]
pub struct CoverageGaps {
    /// Page-local displaced slots without a unique interval covering 65%.
    pub missing: Vec<u32>,
    /// Coverage passes only when lower-confidence readings count.
    pub weak: Vec<u32>,
}

pub fn recovery(page: &PageInput) -> Option<OpticalRecovery> {
    bounded_recovery(page, &mut 8_000_000)
}

/// One entry per original page, including None where nothing was displaced.
/// Bound total work when opening a long document. Inspection of one page
/// retains its own independent budget even if the overview ran out.
pub fn recovery_review(
    input: &DocumentInput,
) -> impl Iterator<Item = Option<OpticalRecovery>> + '_ {
    let mut remaining = 32_000_000;
    input
        .pages
        .iter()
        .map(move |p| bounded_recovery(p, &mut remaining))
}

fn bounded_recovery(page: &PageInput, remaining: &mut usize) -> Option<OpticalRecovery> {
    let displaced = page
        .words
        .iter()
        .filter(|w| w.excluded == Some(super::Exclusion::Undecodable))
        .count();
    (displaced > 0).then(|| OpticalRecovery {
        displaced,
        coverage: measure(page, displaced, remaining),
    })
}

/// Return the numbers of missing and weakly supported original boxes.
/// Spatial agreement cannot prove spelling. The same bounded comparison
/// drives Studio's acceptance gate and the page review note.
pub fn unsupported_boxes(page: &PageInput) -> Option<(usize, usize)> {
    let gaps = recovery(page)?.coverage?;
    Some((gaps.missing.len(), gaps.weak.len()))
}

fn measure(page: &PageInput, count: usize, remaining: &mut usize) -> Option<CoverageGaps> {
    let lost = page
        .words
        .iter()
        .enumerate()
        .filter(|(_, w)| w.excluded == Some(super::Exclusion::Undecodable));
    let visible = page
        .words
        .iter()
        .filter(|w| w.origin == Origin::Ocr && w.excluded.is_none());
    let readings = visible.clone().count();
    if readings == 0
        || count.saturating_mul(readings) > 8_000_000
        || readings > 100_000
        || count > 100_000
    {
        return None;
    }
    *remaining = remaining.checked_sub(count.checked_mul(readings)?)?;
    // An optical token must belong to one original box. Never give the same
    // broad token credit for several adjacent values or both lines of a title.
    let source: Vec<_> = lost.map(|(index, w)| (index, w.bbox)).collect();
    let mut spans = vec![Vec::new(); source.len()];
    for w in visible {
        let b = w.bbox;
        if !b.finite() || b.w <= 0. || b.h <= 0. || w.text.trim().is_empty() {
            continue;
        }
        let mut matches = source.iter().enumerate().filter(|(_, (_, r))| {
            b.overlap_x(r) >= 0.55 * b.w && b.overlap_y(r) >= 0.45 * b.h.max(r.h)
        });
        if let Some((i, _)) = matches.next()
            && matches.next().is_none()
        {
            spans[i].push((b, w.confidence));
        }
    }
    let mut gaps = CoverageGaps {
        missing: Vec::new(),
        weak: Vec::new(),
    };
    for ((index, r), mut hits) in source.into_iter().zip(spans) {
        let slot = u32::try_from(index).ok()?;
        if !r.finite() || r.h <= 0. || r.w <= 0. || hits.is_empty() {
            gaps.missing.push(slot);
            continue;
        }
        hits.sort_unstable_by(|a, b| a.0.x.total_cmp(&b.0.x));
        let cover = |require_score: bool| {
            covered_width(
                r,
                hits.iter().filter_map(|&(b, score)| {
                    (!require_score || (0.75..=1.).contains(&score)).then_some(b)
                }),
            )
        };
        if cover(false) < 0.65 * r.w {
            gaps.missing.push(slot);
        } else if cover(true) < 0.65 * r.w {
            gaps.weak.push(slot);
        }
    }
    Some(gaps)
}

/// Union of left-to-right intervals clipped to the original word's extent.
/// Exclude gaps between split readings and never count an overlap twice.
pub fn covered_width(r: super::Rect, ordered: impl Iterator<Item = super::Rect>) -> f32 {
    let mut right = r.x;
    let mut width = 0.;
    for b in ordered {
        let edge = r.right().min(b.right());
        width += (edge - right.max(b.x)).max(0.);
        right = right.max(edge);
    }
    width
}

/// Visible native words only. A local reading cannot contaminate a different
/// page that happens to reuse the font index. Missing glyphs have their own
/// diagnostic, including symbol fonts with no recoverable word shapes.
pub(crate) fn suspect_fonts(input: &DocumentInput) -> Vec<bool> {
    if input.format != "pdf" {
        return Vec::new();
    }
    let flags: Vec<_> = inspect(input, true)
        .into_iter()
        .map(|t| t.suspect_native() && !t.missing())
        .collect();
    if flags.contains(&true) {
        flags
    } else {
        Vec::new()
    }
}

/// Use the reader's twelve-alphanumeric floor for a definite font match.
/// A small footer in a font diagnosed elsewhere is not a page of evidence.
pub(crate) fn suspect_slots(page: &PageInput, fonts: &[bool]) -> Vec<u32> {
    if fonts.is_empty() {
        return Vec::new();
    }
    let mut chars = 0;
    let mut words = Vec::new();
    for (i, w) in page.words.iter().enumerate() {
        if w.origin == Origin::Native && plain(w) && fonts.get(w.font as usize) == Some(&true) {
            chars += w.text.chars().filter(|c| c.is_alphanumeric()).count();
            words.push(i as u32);
        }
    }
    if chars >= 12 { words } else { Vec::new() }
}
