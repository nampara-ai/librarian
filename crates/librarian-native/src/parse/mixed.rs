//! Legacy typefaces may map a printed script to unrelated Latin
//! codes. Keep the source layout and replace only matched lexical slots.
use super::{ReadRaster, proof};
use crate::ocr::{Observation, OcrWord, recovery};
use image::DynamicImage;
use librarian_core::layout::{Exclusion, Origin, PageInput, Rect, Word};
use std::collections::{BTreeMap, BTreeSet};
use unicode_normalization::UnicodeNormalization;

fn lexical(w: &Word) -> bool {
    w.origin == Origin::Native
        && w.excluded.is_none()
        && !w.hidden
        && !w.rotated
        && !w.leftward
        && w.bbox.finite()
        && w.scripts.is_empty()
        && !w.has_glyph_readings()
        && w.superscript_start.is_none()
        && !super::decoding::address(&w.text)
        && !w.text.chars().any(char::is_numeric)
        && w.text.chars().any(char::is_alphabetic)
        && w.text
            .chars()
            .filter(|c| c.is_alphabetic())
            .all(|c| u32::from(c) <= 0x24f)
}

fn same_slot(a: Rect, b: Rect) -> bool {
    a.right().min(b.right()) - a.x.max(b.x) > a.w.max(b.w) * 0.5
        && a.bottom().min(b.bottom()) - a.y.max(b.y) > a.h.max(b.h) * 0.5
}

pub(super) fn nominate(page: &PageInput) -> Option<[u32; 2]> {
    let mut faces = BTreeMap::<u32, (proof::Look, usize)>::new();
    for word in page.words.iter().filter(|w| lexical(w)) {
        let (look, n) = faces.entry(word.font).or_default();
        look.add(&word.text);
        *n += word.text.chars().filter(|c| c.is_alphabetic()).count();
    }
    let mut suspects: Vec<_> = faces
        .into_iter()
        .filter(|(_, (look, n))| *n >= 48 && look.strange())
        .map(|(face, (_, n))| (std::cmp::Reverse(n), face))
        .collect();
    suspects.sort_unstable();
    Some([suspects.first()?.1, suspects.get(1)?.1])
}

// A confident dual nomination rules out replacing the entire sheet with a
// single script. Missing packs or unresolved alignment leave the text intact.
pub(super) fn recover(
    page: &mut PageInput,
    image: &DynamicImage,
    faces: [u32; 2],
) -> anyhow::Result<bool> {
    let [a, b] = faces;
    let Some(first) = proof::language(page, a, image) else {
        return Ok(false);
    };
    let Some(second) = proof::language(page, b, image) else {
        return Ok(false);
    };
    if first == second {
        return Ok(false);
    }
    let packs = [first, second];
    if let Some(tokens) = recovery::joint(image, packs)?
        && let Some(mut slots) = propose(page, image, faces, packs, &tokens)
    {
        slots.supplement(page, image, faces, packs);
        slots.apply(page);
    }
    Ok(true)
}

// A single broken font can cover most of a page. Select a specialist using
// the original locations, then use the same mapping reader as explicit OCR.
// Replacing only the lexical slots strands encoded decimal points and units.
pub(super) fn dominant(
    page: &mut PageInput,
    image: &DynamicImage,
    unreadable: &[usize],
    font: u32,
) -> bool {
    let Some(&i) = unreadable.first() else {
        return false;
    };
    let face = page.words[i].font;
    if !(8..=20_000).contains(&unreadable.len())
        || !page.rules.is_empty()
        || !page.images.is_empty()
        || !page.covered_text.is_empty()
        || page
            .overlays
            .as_ref()
            .is_some_and(|s| !s.complete || !s.items.is_empty())
        || page.words.iter().any(|w| {
            w.hidden
                || w.rotated
                || w.leftward
                || w.excluded.is_some()
                || w.origin != Origin::Native
        })
        || unreadable.len() * 3 < page.words.len() * 2
        || unreadable.iter().any(|&j| page.words[j].font != face)
    {
        return false;
    }
    let mut look = proof::Look::default();
    let mut letters = 0;
    let mut eligible = 0;
    for &i in unreadable {
        let w = &page.words[i];
        if lexical(w) {
            eligible += 1;
            look.add(&w.text);
            letters += w.text.chars().filter(|c| c.is_alphabetic()).count();
        }
    }
    if eligible * 3 < unreadable.len() * 2 || letters < 48 || !look.strange() {
        return false;
    }
    let mut trial = page.clone();
    let mut candidate = Specialist {
        page,
        face,
        language: None,
        companions: Slots::default(),
    };
    if !matches!(
        super::sheets::whole(
            &mut trial,
            image,
            unreadable,
            &mut candidate,
            font,
            super::RasterPass::Legacy
        ),
        Ok(Some(_))
    ) {
        return false;
    }
    // The page reader suppresses ink over surviving native words. Reuse
    // only independently qualified lexical readings on another damaged
    // face. Never displace a protected word or create a second owner.
    candidate.companions.accepted.retain(|&i, word| {
        let source = &page.words[i];
        source.font != face
            && !super::decoding::protected(source)
            && word.confidence >= 0.8
            && trial.words.get(i).is_some_and(|w| {
                lexical(w)
                    && w.text == source.text
                    && w.font == source.font
                    && w.bbox == source.bbox
            })
            && !trial.words.iter().any(|w| {
                w.origin == Origin::Ocr && w.excluded.is_none() && same_slot(w.bbox, source.bbox)
            })
    });
    std::mem::take(&mut candidate.companions).apply(&mut trial);
    if librarian_core::layout::decoding::unsupported_boxes(&trial)
        .is_none_or(|(lost, weak)| (lost + weak) * 5 > unreadable.len())
        || !candidate.values_match(&trial, image)
    {
        return false;
    }
    *page = trial;
    true
}

// Read the same preprocessed pixels that the explicit mapping pass uses.
// A weak script vote or a different reading in another column is a veto.
struct Specialist<'a> {
    page: &'a PageInput,
    face: u32,
    language: Option<String>,
    companions: Slots,
}

impl ReadRaster for Specialist<'_> {
    fn observe(&mut self, image: &DynamicImage) -> anyhow::Result<Observation> {
        let Some((pack, language, words)) = recovery::typeface(image) else {
            anyhow::bail!("No unique script reader for this page");
        };
        self.companions = propose(self.page, image, [self.face], [pack], &words)
            .ok_or_else(|| anyhow::anyhow!("Script does not match the printed positions"))?;
        self.language = Some(language);
        Ok(words.into())
    }
}

// A failed Latin mapping can use fraction glyphs as alphabetic codes.
// Only discount a compatibility fraction embedded in multiple distinct
// Latin strings on the failed face. Decimal digits in any script, and
// standalone or explicitly formatted values, always need a match.
fn embedded_fraction(word: &Word, face: u32) -> Option<char> {
    if word.font != face
        || word.origin != Origin::Native
        || !word.text.starts_with(char::is_alphabetic)
        || super::decoding::protected(word)
    {
        return None;
    }
    let mut numbers = word.text.chars().filter(|c| c.is_numeric());
    let c = numbers.next()?;
    if numbers.next().is_some() || !std::iter::once(c).nfkd().any(|v| v == '\u{2044}') {
        return None;
    }
    let mut letters = word.text.chars().filter(|c| c.is_alphabetic());
    (letters.clone().count() >= 3 && letters.all(|c| u32::from(c) <= 0x24f)).then_some(c)
}

impl Specialist<'_> {
    fn values_match(&self, trial: &PageInput, image: &DynamicImage) -> bool {
        let mut contexts = BTreeMap::<char, BTreeSet<&str>>::new();
        for w in &self.page.words {
            if let Some(c) = embedded_fraction(w, self.face) {
                contexts.entry(c).or_default().insert(&w.text);
            }
        }
        let numeric = |w: &&Word| {
            w.excluded.is_none()
                && !w.hidden
                && w.text.chars().any(char::is_numeric)
                && embedded_fraction(w, self.face)
                    .and_then(|c| contexts.get(&c))
                    .is_none_or(|seen| seen.len() < 4)
        };
        let source: Vec<_> = self.page.words.iter().filter(numeric).collect();
        let visible: Vec<_> = trial.words.iter().filter(numeric).collect();
        if source.len() != visible.len() || source.len().saturating_mul(visible.len()) > 4_000_000 {
            return false;
        }
        let mut assigned = BTreeSet::new();
        let mut follow = Vec::new();
        for original in source {
            let mut hits = visible
                .iter()
                .enumerate()
                .filter(|(_, w)| same_slot(original.bbox, w.bbox));
            let Some((j, &active)) = hits.next() else {
                return false;
            };
            if hits.next().is_some() || !assigned.insert(j) {
                return false;
            }
            if original.text == active.text {
                continue;
            }
            // Never rewrite a plain value, a signed amount, or a sound font.
            // An attached encoded suffix can hide decimal and percent glyphs.
            let digits = |c: &char| c.is_numeric();
            if original.font != self.face
                || active.origin != Origin::Ocr
                || !(0.8..=1.0).contains(&active.confidence)
                || !original.text.starts_with(|c: char| c.is_ascii_digit())
                || !active.text.starts_with(|c: char| c.is_ascii_digit())
                || !original.text.chars().any(char::is_alphabetic)
                || !active.text.chars().any(char::is_alphabetic)
                || !original
                    .text
                    .chars()
                    .filter(digits)
                    .eq(active.text.chars().filter(digits))
                || original.text.contains([
                    '+', '-', '−', '–', '—', '(', ')', '$', '€', '£', '¥', '₹', '¢', '/', '%', '‰',
                    ',', '.',
                ])
                || active.text.contains([
                    '+', '-', '−', '–', '—', '(', ')', '$', '€', '£', '¥', '₹', '¢', '/',
                ])
            {
                return false;
            }
            follow.push(active);
        }
        if follow.is_empty() {
            return true;
        }
        // A different scale can refute punctuation. The second observation
        // is never used to fill in a character or treated as independent truth.
        let Some(lang) = &self.language else {
            return false;
        };
        let (w, h) = (image.width(), image.height());
        if u64::from(w) * u64::from(h) > 8_000_000 {
            return false;
        }
        let larger =
            image.resize_exact(w + w / 4, h + h / 4, image::imageops::FilterType::Triangle);
        let mut reader = super::Reader::Tesseract(lang.clone());
        let Ok(tokens) = reader.read(&larger) else {
            return false;
        };
        if follow.len().saturating_mul(tokens.len()) > 4_000_000 {
            return false;
        }
        let sx = self.page.width / larger.width() as f32;
        let sy = self.page.height / larger.height() as f32;
        follow.into_iter().all(|w| {
            let mut hits = tokens.iter().filter(|t| {
                let [x, y, r, b] = t.ink.unwrap_or(t.rect);
                same_slot(w.bbox, Rect::new(x * sx, y * sy, r * sx, b * sy))
            });
            hits.next()
                .is_some_and(|t| t.turn == 0 && t.score >= 0.8 && t.text == w.text)
                && hits.next().is_none()
        })
    }
}

fn classify<const N: usize>(token: &OcrWord, packs: [&str; N]) -> Option<usize> {
    if token.turn != 0
        || token.score < 0.70
        || !token.score.is_finite()
        || token.text.chars().any(char::is_numeric)
        || super::decoding::address(&token.text)
    {
        return None;
    }
    let mut matches = packs.iter().enumerate().filter(|(_, p)| {
        let mut letters = token.text.chars().filter(|c| c.is_alphabetic()).peekable();
        letters.peek().is_some() && letters.all(|c| recovery::supports(p, c))
    });
    let (which, _) = matches.next()?;
    matches.next().is_none().then_some(which)
}

#[derive(Default)]
struct Slots {
    accepted: BTreeMap<usize, Word>,
    weak: BTreeSet<usize>,
}

impl Slots {
    // Script detection cannot distinguish languages that share an alphabet.
    // An alternate is advisory. It cannot change any accepted text or add
    // a word where the first read saw a number or an ambiguous position.
    fn supplement(
        &mut self,
        page: &PageInput,
        image: &DynamicImage,
        faces: [u32; 2],
        packs: [&str; 2],
    ) {
        for (which, face) in faces.into_iter().enumerate() {
            let Some(other) = recovery::alternative(packs[which]) else {
                continue;
            };
            if !self.weak.iter().any(|&i| page.words[i].font == face) {
                continue;
            }
            let mut letters = self
                .accepted
                .values()
                .filter(|v| v.font == face)
                .flat_map(|v| v.text.chars())
                .filter(|c| c.is_alphabetic())
                .peekable();
            if letters.peek().is_none() || !letters.all(|c| recovery::supports(other, c)) {
                continue;
            }
            let mut alternate = packs;
            alternate[which] = other;
            // At most one additional page read. Losing any previously accepted
            // slot, including on the other face, leaves the first plan intact.
            let Ok(Some(tokens)) = recovery::joint(image, alternate) else {
                return;
            };
            let Some(extra) = propose(page, image, faces, alternate, &tokens) else {
                return;
            };
            if !self.accepted.iter().all(|(i, original)| {
                extra
                    .accepted
                    .get(i)
                    .is_some_and(|v| v.text == original.text)
            }) {
                return;
            }
            for (i, word) in extra.accepted {
                if word.font == face && word.confidence >= 0.90 && self.weak.contains(&i) {
                    self.accepted.entry(i).or_insert(word);
                }
            }
            return;
        }
    }

    fn apply(self, page: &mut PageInput) {
        for (i, reading) in self.accepted {
            let mut evidence = std::mem::replace(&mut page.words[i], reading);
            evidence.excluded = Some(Exclusion::Undecodable);
            page.words.push(evidence);
        }
    }
}

fn propose<const N: usize>(
    page: &PageInput,
    image: &DynamicImage,
    faces: [u32; N],
    packs: [&str; N],
    tokens: &[OcrWord],
) -> Option<Slots> {
    if !(1..=2).contains(&N) || tokens.len().checked_mul(page.words.len())? > 4_000_000 {
        return None;
    }
    let sx = page.width / image.width() as f32;
    let sy = page.height / image.height() as f32;
    let boxes: Vec<_> = tokens
        .iter()
        .map(|token| {
            let [x, y, w, h] = token.ink.unwrap_or(token.rect);
            Rect::new(x * sx, y * sy, w * sx, h * sy)
        })
        .collect();
    let mut claims = vec![0usize; tokens.len()];
    let mut counts = BTreeMap::<u32, [usize; 3]>::new();
    let mut pairs = Vec::new();
    let mut weak = Vec::new();
    let mut looks = BTreeMap::<u32, proof::Look>::new();
    for (i, w) in page
        .words
        .iter()
        .enumerate()
        .filter(|(_, w)| w.excluded.is_none() && !w.hidden)
    {
        let mut slot = None;
        let mut overlaps = 0;
        for (j, _) in boxes
            .iter()
            .enumerate()
            .filter(|(_, b)| same_slot(w.bbox, **b))
        {
            claims[j] += 1;
            overlaps += 1;
            slot = Some(j);
        }
        if lexical(w) {
            counts.entry(w.font).or_default()[2] += 1;
            looks.entry(w.font).or_default().add(&w.text);
            if let Some(j) = slot.filter(|_| overlaps == 1) {
                let token = &tokens[j];
                if let Some(which) = classify(token, packs) {
                    pairs.push((i, j, which));
                } else if (0.0..0.80).contains(&token.score)
                    && token.turn == 0
                    && !super::decoding::address(&token.text)
                    && !token.text.chars().any(char::is_numeric)
                    && token.text.chars().any(char::is_alphabetic)
                {
                    weak.push((i, j));
                }
            }
        }
    }
    pairs.retain(|&(i, j, which)| {
        if claims[j] != 1 {
            return false;
        }
        counts.entry(page.words[i].font).or_default()[which] += 1;
        true
    });
    // Each main face must independently validate its own script. A
    // shorter heading face can qualify only on the same sheet and only
    // when its words also agree on a single script.
    for (which, face) in faces.iter().enumerate() {
        let tally = counts.get(face)?;
        if tally[which] < 8 || tally[which] * 4 < tally[2] * 3 {
            return None;
        }
    }
    let mut slots = Slots::default();
    for (i, j, which) in pairs {
        let source = &page.words[i];
        let tally = &counts[&source.font];
        if !looks[&source.font].strange() || tally[which] < 4 || tally[which] * 4 < tally[2] * 3 {
            continue;
        }
        let reading = Word {
            text: tokens[j].text.clone(),
            bbox: source.bbox,
            font: source.font,
            size: source.size,
            line: source.line,
            baseline: source.baseline,
            marks: source.marks,
            origin: Origin::Ocr,
            confidence: tokens[j].score,
            ..Default::default()
        };
        slots.accepted.insert(i, reading);
    }
    slots.weak.extend(
        weak.into_iter()
            .filter_map(|(i, j)| (claims[j] == 1).then_some(i)),
    );
    (!slots.accepted.is_empty()).then_some(slots)
}
