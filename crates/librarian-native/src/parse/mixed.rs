//! Legacy typefaces may map two scripts on one page to unrelated Latin
//! codes. Keep the source layout and replace only matched lexical slots.
use super::proof;
use crate::ocr::{OcrWord, recovery};
use image::DynamicImage;
use librarian_core::layout::{Exclusion, Origin, PageInput, Rect, Word};
use std::collections::BTreeMap;

fn lexical(w: &Word) -> bool {
    w.origin == Origin::Native
        && w.excluded.is_none()
        && !w.hidden
        && !w.rotated
        && !w.leftward
        && w.bbox.finite()
        && w.scripts.is_empty()
        && w.tabular_digits.is_empty()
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
    if let Some(tokens) = recovery::joint(image, packs)? {
        let _ = apply(page, image, faces, packs, &tokens);
    }
    Ok(true)
}

fn classify(token: &OcrWord, packs: [&str; 2]) -> Option<usize> {
    if token.score < 0.70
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

fn apply(
    page: &mut PageInput,
    image: &DynamicImage,
    faces: [u32; 2],
    packs: [&str; 2],
    tokens: &[OcrWord],
) -> Option<()> {
    if tokens.len().checked_mul(page.words.len())? > 4_000_000 {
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
            if let Some(j) = slot.filter(|_| overlaps == 1)
                && let Some(which) = classify(&tokens[j], packs)
            {
                pairs.push((i, j, which));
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
    // Both main faces must independently validate their own script. A
    // shorter heading face can qualify only on the same sheet and only
    // when its words also agree on a single script.
    for (which, face) in faces.iter().enumerate() {
        let tally = counts.get(face)?;
        if tally[which] < 8 || tally[which] * 4 < tally[2] * 3 {
            return None;
        }
    }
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
        let mut evidence = std::mem::replace(&mut page.words[i], reading);
        evidence.excluded = Some(Exclusion::Undecodable);
        page.words.push(evidence);
    }
    Some(())
}
